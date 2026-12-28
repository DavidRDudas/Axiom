use super::*;

/// Returns unpolarized Fresnel reflectance and the refracted direction when it exists.
/// The input normal points toward the incident medium. eta = n_incident / n_transmitted.
pub(super) fn interface(d: V, n: V, eta: f64) -> (f64, Option<V>) {
    if eta == 1. {
        return (0., Some(d));
    }
    let c = (-d.dot(n)).clamp(0., 1.);
    let k = 1. - eta * eta * (1. - c * c);
    if k <= 0. {
        return (1., None);
    }
    let t = k.sqrt();
    let rs = (eta * c - t) / (eta * c + t);
    let rp = (c - eta * t) / (c + eta * t);
    (
        0.5 * (rs * rs + rp * rp),
        Some((d * eta + n * (eta * c - t)).normalize()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normal_incidence_and_internal_reflection() {
        let (f, d) = interface(-V::Y, V::Y, 1. / 1.5);
        assert!((f - 0.04).abs() < 1e-12);
        assert_eq!(d, Some(-V::Y));
        assert_eq!(interface((V::X - V::Y).normalize(), V::Y, 1.5), (1., None));
        let glass = axiom_geometry::Glass {
            ior: 1.5,
            tint: V::splat(0.5),
            distance_m: 0.01,
        };
        assert_eq!(glass.attenuation(0.02), V::splat(0.25));
    }
}
