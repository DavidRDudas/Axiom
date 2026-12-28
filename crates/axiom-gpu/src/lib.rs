//! Native GPU renderer. The CPU renderer supplies geometry and camera conventions.
use axiom_geometry::{Palette, Part};
use axiom_render::{Pass, Settings, packed::Scene};
use std::time::Instant;
use wgpu as w;
use wgpu::util::DeviceExt;
mod window;
pub use window::{interactive, play};

#[derive(serde::Serialize, Clone)]
pub struct Report {
    pub adapter: String,
    pub backend: String,
    pub device_type: String,
    pub frames: u32,
    pub seconds: f64,
    pub setup_seconds: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub framing: Option<axiom_motion::Framing>,
    pub framing_seconds: f64,
}
struct Gpu {
    device: w::Device,
    queue: w::Queue,
    pipeline: w::RenderPipeline,
    bind: w::BindGroup,
    uniform: w::Buffer,
    scene: Scene,
    nodes: w::Buffer,
    triangles: w::Buffer,
    format: w::TextureFormat,
    report: Report,
}
fn validate(o: &Settings) -> Result<(), String> {
    o.validate()?;
    if !matches!(o.samples, 1 | 4) || o.denoise || o.adaptive != 0. || o.aperture != 0. {
        return Err(
            "preview supports 1 or 4 samples, pinhole camera, no adaptive sampling or denoising"
                .into(),
        );
    }
    Ok(())
}
impl Gpu {
    async fn new(
        instance: &w::Instance,
        surface: Option<&w::Surface<'_>>,
        scene: Scene,
    ) -> Result<Self, String> {
        let start = Instant::now();
        let adapter = instance
            .request_adapter(&w::RequestAdapterOptions {
                power_preference: w::PowerPreference::HighPerformance,
                compatible_surface: surface,
                ..Default::default()
            })
            .await
            .map_err(|e| format!("no compatible GPU: {e}"))?;
        let info = adapter.get_info();
        let format = if let Some(s) = surface {
            let caps = s.get_capabilities(&adapter);
            caps.formats
                .iter()
                .copied()
                .find(|f| !f.is_srgb())
                .or(caps.formats.first().copied())
                .ok_or("no surface format")?
        } else {
            w::TextureFormat::Rgba8Unorm
        };
        let (device, queue) = adapter
            .request_device(&w::DeviceDescriptor::default())
            .await
            .map_err(|e| e.to_string())?;
        device.push_error_scope(w::ErrorFilter::Validation);
        let module = device.create_shader_module(w::ShaderModuleDescriptor {
            label: Some("Axiom BVH preview"),
            source: w::ShaderSource::Wgsl(include_str!("preview.wgsl").into()),
        });
        let pipeline = device.create_render_pipeline(&w::RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: w::VertexState {
                module: &module,
                entry_point: Some("vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(w::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                targets: &[Some(format.into())],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        if let Some(e) = device.pop_error_scope().await {
            return Err(e.to_string());
        }
        let uniform = device.create_buffer(&w::BufferDescriptor {
            label: None,
            size: 320,
            usage: w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let storage = |v: Vec<[f32; 4]>| {
            device.create_buffer_init(&w::util::BufferInitDescriptor {
                label: None,
                contents: bytemuck::cast_slice(&v),
                usage: w::BufferUsages::STORAGE | w::BufferUsages::COPY_DST,
            })
        };
        let nodes = storage(scene.nodes());
        let triangles = storage(scene.triangles());
        let bind = device.create_bind_group(&w::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                w::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                w::BindGroupEntry {
                    binding: 1,
                    resource: nodes.as_entire_binding(),
                },
                w::BindGroupEntry {
                    binding: 2,
                    resource: triangles.as_entire_binding(),
                },
            ],
        });
        let report = Report {
            adapter: info.name,
            backend: format!("{:?}", info.backend),
            device_type: format!("{:?}", info.device_type),
            frames: 0,
            seconds: 0.,
            setup_seconds: start.elapsed().as_secs_f64(),
            framing: None,
            framing_seconds: 0.,
        };
        Ok(Self {
            device,
            queue,
            pipeline,
            nodes,
            triangles,
            bind,
            uniform,
            scene,
            format,
            report,
        })
    }
    fn update(&self, tl: &axiom_motion::Timeline<'_>, time: f64) -> Result<(), String> {
        let (nodes, tris) = if tl.has_skins() {
            self.scene.deformed_buffers(&tl.pose(time)?)?
        } else {
            self.scene.pose_buffers(&tl.transforms(time)?)?
        };
        self.queue
            .write_buffer(&self.nodes, 0, bytemuck::cast_slice(&nodes));
        self.queue
            .write_buffer(&self.triangles, 0, bytemuck::cast_slice(&tris));
        Ok(())
    }
    fn draw(
        &self,
        view: &w::TextureView,
        opts: &Settings,
        zoom: f32,
        pan: [f32; 2],
        wire: bool,
    ) -> w::CommandEncoder {
        let data = self
            .scene
            .camera(opts, zoom, pan, wire, self.format.is_srgb());
        self.queue
            .write_buffer(&self.uniform, 0, bytemuck::cast_slice(&data));
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&w::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(w::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: w::Operations {
                        load: w::LoadOp::Clear(w::Color::BLACK),
                        store: w::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind, &[]);
            pass.draw(0..3, 0..1);
        }
        encoder
    }
}

pub fn preview(
    parts: &[Part],
    palette: &Palette,
    opts: &Settings,
) -> Result<(Vec<u8>, Report), String> {
    preview_framed(parts, palette, opts, None)
}
/// Rebuild a snapshot at the identical fit used by a captured sequence.
pub fn preview_framed(
    parts: &[Part],
    palette: &Palette,
    opts: &Settings,
    fit: Option<axiom_motion::Framing>,
) -> Result<(Vec<u8>, Report), String> {
    let mut png = vec![];
    let report = capture(parts, palette, opts, None, fit, 1, |_, rgb| {
        png = encode(opts, rgb)?;
        Ok(())
    })?;
    Ok((png, report))
}
/// Stream a deterministic, fixed-camera sequence. Frame i samples i*duration/count.
pub fn sequence(
    timeline: &axiom_motion::Timeline<'_>,
    palette: &Palette,
    opts: &Settings,
    count: u32,
    mut emit: impl FnMut(u32, &[u8]) -> Result<(), String>,
) -> Result<Report, String> {
    validate(opts)?;
    let triangles: usize = timeline
        .parts()
        .iter()
        .map(|p| p.mesh.triangles().len())
        .sum();
    if !(2..=4096).contains(&count)
        || opts.width as u64 * opts.height as u64 * count as u64 > 1 << 29
        || triangles as u64 * count as u64 > 100_000_000
    {
        return Err(
            "sequence needs 2..4096 frames, <= 2^29 pixels and <= 100M triangle frames".into(),
        );
    }
    capture(
        timeline.parts(),
        palette,
        opts,
        Some(timeline),
        None,
        count,
        |i, rgb| emit(i, &encode(opts, rgb)?),
    )
}
fn capture(
    parts: &[Part],
    palette: &Palette,
    opts: &Settings,
    tl: Option<&axiom_motion::Timeline<'_>>,
    fit: Option<axiom_motion::Framing>,
    count: u32,
    mut emit: impl FnMut(u32, &[u8]) -> Result<(), String>,
) -> Result<Report, String> {
    validate(opts)?;
    let instance = w::Instance::default();
    let before = Instant::now();
    let fit = if let Some(tl) = tl {
        Some(tl.framing(Some(count))?)
    } else {
        fit
    };
    let elapsed = before.elapsed().as_secs_f64();
    let scene = Scene::with_framing(parts, palette, opts, fit.map(|f| f.bounds))?;
    let mut gpu = pollster::block_on(Gpu::new(&instance, None, scene))?;
    gpu.report.framing = fit;
    if tl.is_some() {
        gpu.report.framing_seconds = elapsed;
    }
    let start = Instant::now();
    let (width, height) = (opts.width as u32, opts.height as u32);
    let size = w::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let image = gpu.device.create_texture(&w::TextureDescriptor {
        label: None,
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: w::TextureDimension::D2,
        format: gpu.format,
        usage: w::TextureUsages::RENDER_ATTACHMENT | w::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let stride = (4 * width).next_multiple_of(w::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = gpu.device.create_buffer(&w::BufferDescriptor {
        label: None,
        size: u64::from(stride) * u64::from(height),
        usage: w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut pixels = Vec::with_capacity((width * height * 3) as usize);
    let mut seconds = 0.;
    for i in 0..count {
        let frame_start = if i == 0 { start } else { Instant::now() };
        if let Some(tl) = tl {
            gpu.update(tl, tl.duration() * (i as f64 / count as f64))?;
        }
        let mut encoder = gpu.draw(
            &image.create_view(&Default::default()),
            opts,
            1.,
            [0.; 2],
            false,
        );
        encoder.copy_texture_to_buffer(
            image.as_image_copy(),
            w::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: w::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: None,
                },
            },
            size,
        );
        gpu.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buffer.slice(..).map_async(w::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        gpu.device
            .poll(w::PollType::Wait)
            .map_err(|e| e.to_string())?;
        rx.recv()
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        let raw = buffer.slice(..).get_mapped_range();
        pixels.clear();
        for row in raw.chunks_exact(stride as usize) {
            for pixel in row[..4 * width as usize].as_chunks::<4>().0 {
                pixels.extend_from_slice(&pixel[..3]);
            }
        }
        drop(raw);
        buffer.unmap();
        seconds += frame_start.elapsed().as_secs_f64();
        emit(i, &pixels)?;
    }
    gpu.report.frames = count;
    gpu.report.seconds = seconds;
    Ok(gpu.report)
}
fn encode(opts: &Settings, pixels: &[u8]) -> Result<Vec<u8>, String> {
    let (width, height) = (opts.width as u32, opts.height as u32);
    let mut png = vec![];
    {
        let mut encoder = png::Encoder::new(&mut png, width, height);
        encoder.set_color(png::ColorType::Rgb);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(pixels).map_err(|e| e.to_string())?;
        writer.finish().map_err(|e| e.to_string())?;
    }
    Ok(png)
}
