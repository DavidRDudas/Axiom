use super::*;
use axiom_motion::Timeline;
use std::sync::Arc;
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{Key, NamedKey},
    window::{Window, WindowId},
};

struct View {
    window: Arc<Window>,
    surface: w::Surface<'static>,
    gpu: Gpu,
    config: w::SurfaceConfiguration,
}
impl View {
    fn open(events: &ActiveEventLoop, scene: Scene, o: &Settings) -> Result<Self, String> {
        let window=Arc::new(events.create_window(Window::default_attributes()
            .with_inner_size(PhysicalSize::new(o.width as u32,o.height as u32))
            .with_title("Axiom  •  Drag to orbit   |   Right drag to pan   |   Wheel to zoom   |   0–9 passes   |   W wire   |   R reset   |   Space pause   |   ← → step   |   Home restart")
        ).map_err(|e|e.to_string())?);
        let instance = w::Instance::default();
        let surface = instance
            .create_surface(window.clone())
            .map_err(|e| e.to_string())?;
        let gpu = pollster::block_on(Gpu::new(&instance, Some(&surface), scene))?;
        let config = w::SurfaceConfiguration {
            usage: w::TextureUsages::RENDER_ATTACHMENT,
            format: gpu.format,
            width: o.width as u32,
            height: o.height as u32,
            present_mode: w::PresentMode::AutoVsync,
            desired_maximum_frame_latency: 2,
            alpha_mode: w::CompositeAlphaMode::Auto,
            view_formats: vec![],
        };
        surface.configure(&gpu.device, &config);
        Ok(Self {
            window,
            surface,
            gpu,
            config,
        })
    }
}

struct Player<'a> {
    timeline: &'a Timeline<'a>,
    time: f64,
    playing: bool,
    last: Option<Instant>,
}
impl Player<'_> {
    fn tick(&mut self, frame: u32, limit: Option<u32>) -> f64 {
        let duration = self.timeline.duration();
        if let Some(n) = limit {
            self.time = duration * (frame as f64 / (n - 1).max(1) as f64);
        } else {
            let now = Instant::now();
            if let Some(last) = self.last.replace(now)
                && self.playing
            {
                self.time =
                    (self.time + now.duration_since(last).as_secs_f64()).rem_euclid(duration);
            }
        }
        self.time
    }
}

struct App<'a> {
    player: Option<Player<'a>>,
    scene: Option<Scene>,
    view: Option<View>,
    initial: Settings,
    opts: Settings,
    pan: [f32; 2],
    zoom: f32,
    wire: bool,
    drag: Option<MouseButton>,
    cursor: [f64; 2],
    limit: Option<u32>,
    error: Option<String>,
    start: Instant,
}
impl ApplicationHandler for App<'_> {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if let Some(scene) = self.scene.take() {
            match View::open(events, scene, &self.opts) {
                Ok(view) => {
                    view.window.request_redraw();
                    self.view = Some(view);
                    self.start = Instant::now();
                }
                Err(e) => {
                    self.error = Some(e);
                    events.exit();
                }
            }
        }
    }
    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(v) = &mut self.view else { return };
        let o = &mut self.opts;
        match event {
            WindowEvent::CloseRequested => {
                events.exit();
                return;
            }
            WindowEvent::Resized(size) => {
                if size.width == 0 || size.height == 0 {
                    return;
                }
                let max = v.gpu.device.limits().max_texture_dimension_2d;
                v.config.width = size.width.min(max);
                v.config.height = size.height.min(max);
                o.width = v.config.width as usize;
                o.height = v.config.height as usize;
                v.surface.configure(&v.gpu.device, &v.config);
            }
            WindowEvent::Focused(false) => self.drag = None,
            WindowEvent::MouseInput { state, button, .. } => {
                self.drag = state.is_pressed().then_some(button)
            }
            WindowEvent::CursorMoved { position, .. } => {
                let [x, y] = self.cursor;
                let (dx, dy) = (position.x - x, position.y - y);
                self.cursor = [position.x, position.y];
                match self.drag {
                    Some(MouseButton::Left) => {
                        o.azimuth -= dx * 0.32;
                        o.elevation = (o.elevation + dy * 0.32).clamp(-90., 90.);
                    }
                    Some(MouseButton::Right) => {
                        let k = 2. / (o.height as f32 * self.zoom);
                        self.pan[0] -= k * dx as f32;
                        self.pan[1] += k * dy as f32;
                    }
                    _ => return,
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 80.,
                };
                self.zoom = (self.zoom * 1.14f32.powf(lines)).clamp(0.15, 100.);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() => {
                match event.logical_key.as_ref() {
                    Key::Named(
                        k @ (NamedKey::Space
                        | NamedKey::ArrowLeft
                        | NamedKey::ArrowRight
                        | NamedKey::Home),
                    ) if self.limit.is_none() && self.player.is_some() => {
                        let p = self.player.as_mut().unwrap();
                        p.last = None;
                        match k {
                            NamedKey::Space => p.playing = !p.playing,
                            NamedKey::Home => p.time = 0.,
                            _ => {
                                p.playing = false;
                                let sign = if k == NamedKey::ArrowLeft { -1. } else { 1. };
                                p.time = (p.time + sign / 24.).clamp(0., p.timeline.duration());
                            }
                        }
                    }
                    Key::Named(NamedKey::Escape) => {
                        events.exit();
                        return;
                    }
                    Key::Character("r" | "R") => {
                        *o = Settings {
                            width: o.width,
                            height: o.height,
                            ..self.initial.clone()
                        };
                        self.pan = [0.; 2];
                        self.zoom = 1.;
                        self.wire = false;
                    }
                    Key::Character("w" | "W") => {
                        o.pass = Pass::Beauty;
                        self.wire = !self.wire;
                    }
                    Key::Character("q" | "Q") => o.quad = !o.quad,
                    Key::Character(key) => {
                        let passes = [
                            Pass::Beauty,
                            Pass::Normals,
                            Pass::Albedo,
                            Pass::Depth,
                            Pass::Silhouette,
                            Pass::Object,
                            Pass::Material,
                            Pass::Roughness,
                            Pass::Position,
                            Pass::Ao,
                        ];
                        if let Ok(i @ 0..=9) = key.parse::<usize>() {
                            o.pass = passes[i];
                            self.wire = false;
                        }
                    }
                    _ => return,
                }
            }
            WindowEvent::RedrawRequested => {
                let frame = match v.surface.get_current_texture() {
                    Ok(f) => f,
                    Err(w::SurfaceError::Lost | w::SurfaceError::Outdated) => {
                        v.surface.configure(&v.gpu.device, &v.config);
                        v.window.request_redraw();
                        return;
                    }
                    Err(w::SurfaceError::Timeout) => {
                        v.window.request_redraw();
                        return;
                    }
                    Err(e) => {
                        self.error = Some(e.to_string());
                        events.exit();
                        return;
                    }
                };
                if let Some(player) = &mut self.player {
                    let t = player.tick(v.gpu.report.frames, self.limit);
                    if let Err(e) = v.gpu.update(player.timeline, t) {
                        self.error = Some(e);
                        events.exit();
                        return;
                    }
                }
                let encoder = v.gpu.draw(
                    &frame.texture.create_view(&Default::default()),
                    o,
                    self.zoom,
                    self.pan,
                    self.wire,
                );
                v.gpu.queue.submit([encoder.finish()]);
                v.window.pre_present_notify();
                frame.present();
                v.gpu.report.frames += 1;
                if let Some(limit) = self.limit {
                    if v.gpu.report.frames >= limit {
                        events.exit();
                        return;
                    }
                    if self.player.is_none() {
                        o.azimuth += 360. / f64::from(limit);
                    }
                } else if self.player.as_ref().is_none_or(|p| !p.playing) {
                    return;
                }
            }
            _ => return,
        }
        v.window.request_redraw();
    }
}

pub fn interactive(
    parts: &[Part],
    palette: &Palette,
    opts: &Settings,
    frames: Option<u32>,
) -> Result<Report, String> {
    open(parts, palette, opts, frames, None)
}

pub fn play(
    timeline: &Timeline<'_>,
    palette: &Palette,
    opts: &Settings,
    frames: Option<u32>,
) -> Result<Report, String> {
    open(
        timeline.parts(),
        palette,
        opts,
        frames,
        Some(Player {
            timeline,
            time: 0.,
            playing: true,
            last: None,
        }),
    )
}

fn open(
    parts: &[Part],
    palette: &Palette,
    opts: &Settings,
    frames: Option<u32>,
    player: Option<Player<'_>>,
) -> Result<Report, String> {
    validate(opts)?;
    if frames == Some(0) {
        return Err("positive frame count required".into());
    }
    let before = Instant::now();
    let fit = player
        .as_ref()
        .map(|p| p.timeline.framing(None))
        .transpose()?;
    let elapsed = before.elapsed().as_secs_f64();
    let scene = Scene::with_framing(parts, palette, opts, fit.map(|f| f.bounds))?;
    let mut app = App {
        player,
        scene: Some(scene),
        view: None,
        initial: opts.clone(),
        opts: opts.clone(),
        pan: [0.; 2],
        zoom: 1.,
        wire: false,
        drag: None,
        cursor: [0.; 2],
        limit: frames,
        error: None,
        start: Instant::now(),
    };
    EventLoop::new()
        .map_err(|e| e.to_string())?
        .run_app(&mut app)
        .map_err(|e| e.to_string())?;
    if let Some(e) = app.error {
        return Err(e);
    }
    let view = app.view.ok_or("no window")?;
    view.gpu
        .device
        .poll(w::PollType::Wait)
        .map_err(|e| e.to_string())?;
    let mut report = view.gpu.report;
    report.framing = fit;
    if fit.is_some() {
        report.framing_seconds = elapsed;
    }
    report.seconds = app.start.elapsed().as_secs_f64();
    Ok(report)
}
