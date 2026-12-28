//! Fixed motion framing, independent of the preview implementation.
use super::*;
use axiom_geometry::Bounds;

/// World-space fit shared by the camera and studio floor.
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct Framing {
    pub bounds: Bounds,
    pub samples: usize,
    pub max_padding_m: f64,
    pub sampled_frames_only: bool,
}

impl Timeline<'_> {
    /// Some(n) fits exactly the n emitted poses at i * duration / n.
    /// Live playback may seek anywhere, so pad a uniform grid by speed * half-step.
    pub fn framing(&self, count: Option<u32>) -> Result<Framing> {
        if count.is_some_and(|n| !(2..=4096).contains(&n)) {
            return Err("motion fit needs 2..4096 sequence frames".into());
        }
        let mut lo = V::INFINITY;
        let mut hi = V::NEG_INFINITY;
        let mut moving = Vec::new();
        let mut vertices = 0;
        for (i, part) in self.parts.iter().enumerate() {
            let skin = self.skin(&part.name);
            if self.owner[i].is_none() && skin.is_none() {
                if let Some(b) = part.mesh.bounds() {
                    lo = lo.min(b.min);
                    hi = hi.max(b.max);
                }
                continue;
            }
            vertices += part.mesh.positions().len();
            moving.push((i, skin));
        }
        let cap = 100_000_000 / vertices.max(1);
        if cap < 2 {
            return Err("motion framing exceeds 100 million vertex visits".into());
        }
        let exact = count.is_some_and(|n| n as usize <= cap);
        let samples = if exact {
            count.unwrap() as usize
        } else {
            cap.min(513)
        };
        let steps = if exact { samples } else { samples - 1 };
        let mut max_padding_m = 0_f64;
        let mut radii = Vec::new();
        for &(i, skin) in &moving {
            let speed = if exact {
                0.
            } else if let Some(binding) = skin {
                // A skinned position is a fixed convex blend of two bone images.
                binding
                    .joints()
                    .iter()
                    .map(|&j| self.chain_speed(i, Some(j)))
                    .fold(0., f64::max)
            } else {
                self.speed_bound(i)
            };
            let pad = speed * (self.duration / (2. * steps as f64));
            max_padding_m = max_padding_m.max(pad);
            radii.push(V::splat(pad));
        }
        for k in 0..samples {
            let frames = self.frames(self.duration * (k as f64 / steps as f64))?;
            for (&(i, skin), &pad) in moving.iter().zip(&radii) {
                let x = self.owner[i].map(|j| frames[j]);
                for &p in self.parts[i].mesh.positions() {
                    let q = if let Some(s) = skin {
                        s.point(p, &frames)
                    } else {
                        x.unwrap().transform_point3(p)
                    };
                    if !q.is_finite() {
                        return Err("non-finite vertex in motion framing".into());
                    }
                    lo = lo.min(q - pad);
                    hi = hi.max(q + pad);
                }
            }
        }
        if !lo.is_finite() || !hi.is_finite() || !(hi - lo).is_finite() {
            return Err("unrepresentable motion bounds".into());
        }
        Ok(Framing {
            bounds: Bounds { min: lo, max: hi },
            samples,
            max_padding_m,
            sampled_frames_only: exact,
        })
    }
}
