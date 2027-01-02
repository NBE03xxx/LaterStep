// Nested EGL setup adapted from Smithay 0.7.0 backend/winit (MIT).
use super::*;
use smithay::{
    backend::{
        egl::{
            context::{GlAttributes, PixelFormatRequirements},
            native, EGLContext, EGLDisplay, EGLSurface,
        },
        renderer::Bind,
    },
    reexports::winit::{
        dpi::LogicalSize,
        event::{ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent},
        event_loop::EventLoop,
        platform::{pump_events::EventLoopExtPumpEvents, scancode::PhysicalKeyExtScancode},
        raw_window_handle::{HasWindowHandle, RawWindowHandle},
        window::{Window as HostWindow, WindowId},
    },
    utils::{Physical, Rectangle},
};
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub type Area = Rectangle<i32, Logical>;
pub struct Screen {
    // Drop the EGL surface before the window it borrows.
    surface: EGLSurface,
    window: Arc<HostWindow>,
    output: Output,
    tracker: OutputDamageTracker,
    previous: Option<(Size<i32, Physical>, f64, Pos)>,
    cursor: (f64, f64),
}
pub struct Host {
    screens: Vec<Screen>,
    renderer: GlesRenderer,
    events: EventLoop<()>,
}
impl Host {
    #[allow(deprecated)]
    pub fn new(
        dh: &smithay::reexports::wayland_server::DisplayHandle,
        count: usize,
    ) -> Result<Self> {
        let events = EventLoop::new()?;
        let mut screens = vec![];
        let mut renderer: Option<GlesRenderer> = None;
        for i in 0..count {
            let window = Arc::new(
                events.create_window(
                    HostWindow::default_attributes()
                        .with_title("LaterStep")
                        .with_inner_size(LogicalSize::new(1280., 800.)),
                )?,
            );
            let size = window.inner_size();
            if renderer.is_none() {
                // SAFETY: display retains the first window. All windows belong to the same event loop and display.
                let display = unsafe { EGLDisplay::new(window.clone())? };
                let attrs = GlAttributes {
                    version: (3, 0),
                    profile: None,
                    debug: cfg!(debug_assertions),
                    vsync: false,
                };
                let ctx = EGLContext::new_with_config(
                    &display,
                    attrs,
                    PixelFormatRequirements::_8_bit(),
                )?;
                // SAFETY: this context has no other renderer and stays on this thread.
                renderer = Some(unsafe { GlesRenderer::new(ctx)? });
            }
            let ctx = renderer.as_ref().unwrap().egl_context();
            let fmt = ctx.pixel_format().ok_or("missing EGL pixel format")?;
            // SAFETY: one surface per live host window, sharing the renderer's display and config.
            let surface = unsafe {
                match window.window_handle()?.as_raw() {
                    RawWindowHandle::Wayland(w) => {
                        let wl = wayland_egl::WlEglSurface::new_from_raw(
                            w.surface.as_ptr().cast(),
                            size.width as i32,
                            size.height as i32,
                        )?;
                        EGLSurface::new(ctx.display(), fmt, ctx.config_id(), wl)?
                    }
                    RawWindowHandle::Xlib(w) => EGLSurface::new(
                        ctx.display(),
                        fmt,
                        ctx.config_id(),
                        native::XlibWindow(w.window),
                    )?,
                    _ => return Err("unsupported host window".into()),
                }
            };
            let output = Output::new(
                format!("Nested-{}", i + 1),
                PhysicalProperties {
                    size: (0, 0).into(),
                    subpixel: Subpixel::Unknown,
                    make: "LaterStep".into(),
                    model: "Nested".into(),
                },
            );
            output.create_global::<App>(dh);
            screens.push(Screen {
                surface,
                window,
                output,
                previous: None,
                cursor: (0., 0.),
                tracker: OutputDamageTracker::new((1, 1), 1., Transform::Flipped180),
            });
        }
        Ok(Self {
            screens,
            renderer: renderer.ok_or("no screens")?,
            events,
        })
    }
}
pub trait Backend {
    fn inactive_vt(&self) -> bool {
        false
    }
    fn lock_presented(&self, _sleeping: bool) -> bool {
        true
    }
    fn defer_frame_callbacks(&self) -> bool {
        false
    }
    fn fd(&self) -> Option<std::os::fd::BorrowedFd<'_>> {
        None
    }
    fn title(&self, _: usize, _: Option<&str>) {}
    fn pump(&mut self) -> Vec<(WindowId, WindowEvent)> {
        vec![]
    }
    fn input(&mut self, _: &mut App, _: Vec<(WindowId, WindowEvent)>, _: u32) -> bool {
        true
    }
    fn update(&mut self, app: &mut App) -> Result<Size<i32, Physical>>;
    fn draw(&mut self, app: &mut App) -> Result<bool>;
}
impl Backend for Host {
    fn fd(&self) -> Option<std::os::fd::BorrowedFd<'_>> {
        Some(self.events.as_fd())
    }
    fn title(&self, n: usize, share: Option<&str>) {
        for (i, s) in self.screens.iter().enumerate() {
            s.window.set_title(&format!(
                "LaterStep  ·  {} / {}  ·  Output {}{}",
                n + 1,
                workspace::count(),
                i + 1,
                if share == Some(s.output.name().as_str()) {
                    crate::i18n::tr("  ·  画面共有中")
                } else {
                    ""
                }
            ));
        }
    }
    fn pump(&mut self) -> Vec<(WindowId, WindowEvent)> {
        use smithay::reexports::winit::event::Event;
        let mut queue = vec![];
        #[allow(deprecated)]
        self.events
            .pump_events(Some(std::time::Duration::ZERO), |event, _| {
                if let Event::WindowEvent { window_id, event } = event {
                    queue.push((window_id, event))
                }
            });
        queue
    }
    fn update(&mut self, app: &mut App) -> Result<Size<i32, Physical>> {
        let mut x = 0;
        let mut layout = Vec::new();
        for s in &mut self.screens {
            let name = s.output.name();
            let scale = appearance::get().scale_for(&name, s.window.scale_factor());
            let inner = s.window.inner_size();
            let size: Size<i32, Physical> =
                (inner.width.max(1) as i32, inner.height.max(1) as i32).into();
            let logical = size.to_f64().to_logical(scale).to_i32_round();
            let pos = (x, 0).into();
            if s.previous != Some((size, scale, pos)) {
                if app.cast.target() == Some(&name) && s.previous.is_some_and(|old| old.0 != size) {
                    app.stop_cast("output resized");
                }
                s.surface.resize(size.w, size.h, 0, 0);
                s.tracker = OutputDamageTracker::new(size, scale, Transform::Flipped180);
                let mode = Mode {
                    size,
                    refresh: 60000,
                };
                s.output.change_current_state(
                    Some(mode),
                    None,
                    Some(smithay::output::Scale::Fractional(scale)),
                    Some(pos),
                );
                s.output.set_preferred(mode);
                s.previous = Some((size, scale, pos));
                println!(
                    "output={}x{} scale={scale} logical={}x{} x={x}",
                    size.w, size.h, logical.w, logical.h
                );
                app.dirty = true;
            }
            #[cfg(feature = "remote-session")]
            if layout.is_empty() {
                app.set_rdp_source((size.w, size.h));
            }
            layout.push((name, scale, Area::new(pos, logical)));
            x += logical.w;
        }
        app.layout_outputs(layout);
        Ok(self.screens[0].previous.unwrap().0)
    }
    fn input(&mut self, app: &mut App, events: Vec<(WindowId, WindowEvent)>, time: u32) -> bool {
        use smithay::backend::input::KeyState;
        for (id, e) in events {
            let Some(i) = self.screens.iter().position(|s| s.window.id() == id) else {
                continue;
            };
            let s = &mut self.screens[i];
            let offset = app.areas[i].loc.to_f64();
            let scale = app.layout[i].1;
            #[cfg(feature = "remote-preview")]
            if app.cast.input.is_some()
                && matches!(
                    &e,
                    WindowEvent::MouseInput {
                        state: ElementState::Pressed,
                        ..
                    } | WindowEvent::MouseWheel { .. }
                )
            {
                #[cfg(feature = "remote-session")]
                let consume_stop = app.cast.session.is_some();
                app.stop_cast("local pointer");
                #[cfg(feature = "remote-session")]
                if consume_stop {
                    continue;
                }
            }
            match e {
                WindowEvent::CursorLeft { .. } => app.reset_reveal(),
                WindowEvent::Focused(false) => {
                    app.picker = None;
                    app.switching = None;
                    // A nested window can lose focus before key-up, e.g.
                    // when switching to the RDP viewer after approval.
                    // Do not release keys held by an active remote seat.
                    #[cfg(feature = "remote-preview")]
                    let local_keys = !app.cast.input.as_ref().is_some_and(|i| i.started);
                    #[cfg(not(feature = "remote-preview"))]
                    let local_keys = true;
                    if local_keys {
                        app.shell.super_tap = None;
                        for key in app.seat.get_keyboard().unwrap().pressed_keys() {
                            app.key(key, KeyState::Released, time);
                        }
                    }
                    app.scroll = Default::default();
                    app.reset_reveal();
                    app.shell.gesture = None;
                    app.placement = Default::default();
                    app.shell.pressed = None;
                    app.finish_drag(0);
                    app.shell.hover = None;
                    app.dirty = true;
                }
                WindowEvent::CloseRequested => return false,
                WindowEvent::RedrawRequested => {
                    let (size, scale, _) = s.previous.unwrap();
                    s.tracker = OutputDamageTracker::new(size, scale, Transform::Flipped180);
                    app.dirty = true;
                }
                WindowEvent::KeyboardInput {
                    event,
                    is_synthetic: false,
                    ..
                } if !event.repeat => {
                    if let Some(code) = event.physical_key.to_scancode() {
                        app.key(
                            (code + 8).into(),
                            if event.state == ElementState::Pressed {
                                KeyState::Pressed
                            } else {
                                KeyState::Released
                            },
                            time,
                        );
                    }
                }
                WindowEvent::CursorMoved { position, .. } => {
                    s.cursor = (position.x, position.y);
                    #[cfg(feature = "remote-preview")]
                    if app.cast.desktop.is_some() {
                        continue;
                    }
                    let p = offset + pointer_position(s.cursor, scale);
                    if !app.lock.active {
                        app.edge_motion(p, None, time);
                    }
                    app.pointer_motion(p, time);
                }
                WindowEvent::MouseWheel { delta, phase, .. } => {
                    use smithay::backend::input::AxisSource;
                    match delta {
                        MouseScrollDelta::LineDelta(x, y) => {
                            let lines = [-f64::from(x), -f64::from(y)];
                            app.scroll(
                                time,
                                AxisSource::Wheel,
                                lines.map(|n| Some(n * 15.)),
                                lines.map(|n| Some(n * 120.)),
                            );
                        }
                        MouseScrollDelta::PixelDelta(p) => {
                            let end = matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled);
                            app.scroll(
                                time,
                                AxisSource::Finger,
                                [-p.x, -p.y].map(|v| {
                                    if end {
                                        Some(0.)
                                    } else {
                                        (v != 0.).then_some(v / scale)
                                    }
                                }),
                                [None; 2],
                            );
                        }
                    }
                }
                WindowEvent::MouseInput { state, button, .. } => {
                    let code = match button {
                        MouseButton::Left => LEFT,
                        MouseButton::Right => RIGHT,
                        MouseButton::Middle => 0x112,
                        MouseButton::Back => 0x113,
                        MouseButton::Forward => 0x114,
                        MouseButton::Other(n) => n as u32,
                    };
                    app.button(
                        offset + pointer_position(s.cursor, scale),
                        app.preferences.input.button(code),
                        if state == ElementState::Pressed {
                            ButtonState::Pressed
                        } else {
                            ButtonState::Released
                        },
                        time,
                    );
                }
                _ => (),
            }
        }
        true
    }
    fn draw(&mut self, app: &mut App) -> Result<bool> {
        let mut submitted = false;
        for (s, area) in self.screens.iter_mut().zip(app.areas.clone()) {
            s.window.set_cursor(if app.picker.is_some() {
                smithay::reexports::winit::window::CursorIcon::Crosshair
            } else if app.moving_cursor() {
                smithay::reexports::winit::window::CursorIcon::Move
            } else {
                resize::cursor(app.resize_edge())
            });
            let index = screen_at(&app.areas, area.loc);
            app.sync_output(&s.output, index);
            let renderer = &mut self.renderer;
            let selected = app.cast.target() == Some(&s.output.name());
            let size = s.previous.unwrap().0;
            let fresh = selected && app.begin_cast(size.w, size.h);
            let pick = app
                .picker
                .as_ref()
                .and_then(|p| p.request(area, app.layout[index].1));
            let age = if fresh || pick.is_some() {
                0
            } else {
                s.surface.buffer_age().unwrap_or(0) as usize
            };
            let mut fb = renderer.bind(&mut s.surface)?;
            let mut scene = app.scene(renderer, area.loc, app.layout[index].1);
            app.menu_backdrop(renderer, &mut scene, area.loc, app.layout[index].1);
            let damage = s
                .tracker
                .render_output(renderer, &mut fb, age, &scene, app.desktop_color())?
                .damage;
            if damage.is_some() {
                let capture = app
                    .cast
                    .stream
                    .as_mut()
                    .filter(|_| selected)
                    .map(|stream| stream.copy(renderer, &fb));
                let region = pick.map(|p| p.copy(renderer, &fb, true));
                drop(fb);
                s.window.pre_present_notify();
                s.surface.swap_buffers(None)?;
                // map_texture detaches the EGL window, so map only after presentation.
                if let (Some(frame), Some(stream)) = (capture, &app.cast.stream) {
                    let result = frame.and_then(|pixels| stream.submit(renderer, pixels, true));
                    if let Err(e) = result {
                        app.stop_cast(&e.to_string());
                    }
                }
                if let Some(region) = region {
                    app.picked(region.and_then(|r| r.map(renderer)));
                }
                submitted = true;
            }
        }
        Ok(submitted)
    }
}

fn screen_at(areas: &[Area], p: Pos) -> usize {
    areas.iter().rposition(|a| p.x >= a.loc.x).unwrap_or(0)
}
fn place(p: Pos, from: Area, to: Area) -> Pos {
    let local = p - from.loc;
    to.loc
        + Pos::from((
            local.x.clamp(0, (to.size.w - 100).max(0)),
            local.y.clamp(32, (to.size.h - 50).max(32)),
        ))
}
impl View {
    pub fn relocate(&mut self, p: Pos) {
        self.anchor = None;
        self.origin = p;
        if let Some(x) = self.window.x11_surface() {
            let mut r = x.geometry();
            r.loc = p;
            let _ = x.configure(r);
        }
    }
}
impl App {
    pub fn adjacent_output(&mut self, right: bool) {
        if self.areas.len() < 2 {
            return;
        }
        let reserve = self.reservations(&self.areas);
        if let Some(v) = self.views.last_mut() {
            let i = screen_at(&self.areas, v.origin);
            let n = self.areas.len();
            let dest = if right { (i + 1) % n } else { (i + n - 1) % n };
            if v.fullscreen() {
                v.apply_geometry(self.areas[dest], v.saved.is_some());
            } else if let Some(saved) = &mut v.saved {
                saved.loc = place(saved.loc, self.areas[i], self.areas[dest]);
                v.maximize(&self.areas, dest, true, reserve);
            } else {
                v.relocate(place(v.origin, self.areas[i], self.areas[dest]));
            }
            self.dirty = true;
        }
    }
}
#[test]
fn monitor_boundaries() {
    let a = Area::new((0, 0).into(), (1024, 640).into());
    let b = Area::new((1024, 0).into(), (640, 400).into());
    assert_eq!(screen_at(&[a, b], (1024, 0).into()), 1);
    assert_eq!(place((50, 80).into(), a, b), Pos::from((1074, 80)));
    assert!(b.contains(place((980, 600).into(), a, b)));
}

pub fn dominant(areas: &[Area], bounds: Area) -> usize {
    areas
        .iter()
        .enumerate()
        .max_by_key(|(i, a)| {
            (
                a.intersection(bounds)
                    .map_or(0, |r| i64::from(r.size.w) * i64::from(r.size.h)),
                std::cmp::Reverse(*i),
            )
        })
        .map_or(0, |(i, _)| i)
}
impl App {
    pub fn sync_output(&self, output: &Output, index: usize) {
        // Disconnected clients disappear from the view lists before leave().
        // We manage outputs directly, so Space::refresh never prunes them.
        output.cleanup();
        let area = self.areas[index];
        for (v, active) in self.views.iter().map(|v| (v, true)).chain(
            self.parked
                .iter()
                .flatten()
                .chain(self.minimized.iter().flatten())
                .map(|v| (v, false)),
        ) {
            let mut bounds = v.window.bbox();
            bounds.loc += v.origin;
            let primary = dominant(&self.areas, bounds);
            let visible = active && area.overlaps(bounds);
            // The tree traversal already holds each surface lock. Reuse its data.
            v.window.with_surfaces(|surface, data| {
                if visible {
                    if primary == index {
                        prefer_scale(surface, data, self.layout[index].1);
                    }
                    output.enter(surface)
                } else {
                    output.leave(surface)
                }
            });
        }
    }
    pub fn layout_outputs(&mut self, new: Vec<(String, f64, Area)>) {
        #[cfg(feature = "kms")]
        self.screenshot.cancel();
        if new.is_empty() {
            return;
        }
        let areas: Vec<_> = new.iter().map(|n| n.2).collect();
        let names: Vec<_> = new
            .into_iter()
            .map(|(name, scale, _)| (name, scale))
            .collect();
        if self.areas == areas && self.layout == names {
            return;
        }
        #[cfg(feature = "remote-session")]
        if self.cast.session.is_some() {
            self.stop_cast("layout changed");
        }
        if self.cast.request.as_ref().is_some_and(|r| r.devices != 0) {
            self.stop_cast("layout changed");
        }
        self.picker = None;
        shell::fit_icons(self.preferences.design.style.icon_size, &areas);
        self.placement = Default::default();
        if !self.areas.is_empty() {
            let reserve = self.reservations(&areas);
            for v in self
                .views
                .iter_mut()
                .chain(self.parked.iter_mut().flatten())
                .chain(self.minimized.iter_mut().flatten())
            {
                let i = screen_at(&self.areas, v.origin);
                let dest = names
                    .iter()
                    .position(|n| n.0 == self.layout[i].0)
                    .unwrap_or_else(|| i.min(areas.len() - 1));
                let origin = place(v.origin, self.areas[i], areas[dest]);
                if v.fullscreen() {
                    for rect in v.before_fullscreen.iter_mut().chain(v.saved.iter_mut()) {
                        let old = dominant(&self.areas, *rect);
                        let new = names
                            .iter()
                            .position(|n| n.0 == self.layout[old].0)
                            .unwrap_or(dest);
                        rect.loc = place(rect.loc, self.areas[old], areas[new]);
                    }
                    v.apply_geometry(areas[dest], v.saved.is_some());
                } else if let Some(saved) = &mut v.saved {
                    saved.loc = place(saved.loc, self.areas[i], areas[dest]);
                    v.maximize(&areas, dest, true, reserve);
                } else if origin != v.origin {
                    v.relocate(origin);
                }
            }
        }
        self.reset_reveal();
        self.finish_drag(0);
        self.shell.dismiss_menu();
        self.shell.gesture = None;
        self.shell.hover = None;
        self.shell.rescale(names[0].1);
        self.shell.size = (
            areas.iter().map(|a| a.size.w).sum::<i32>(),
            areas.iter().map(|a| a.size.h).max().unwrap(),
        )
            .into();
        self.lock.configure(&names, &areas);
        self.areas = areas;
        self.layout = names;
        self.dirty = true;
    }
}

#[test]
fn prefer_larger_overlap() {
    let screens = [
        Area::new((0, 0).into(), (800, 600).into()),
        Area::new((800, 0).into(), (640, 480).into()),
    ];
    assert_eq!(
        dominant(&screens, Area::new((700, 40).into(), (200, 200).into())),
        0
    );
    assert_eq!(
        dominant(&screens, Area::new((701, 40).into(), (200, 200).into())),
        1
    );
}
