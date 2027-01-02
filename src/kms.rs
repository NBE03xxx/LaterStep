//! Single-GPU KMS backend for a dedicated Linux seat. GBM/GLES or Pixman.
use super::*;
pub mod bench;
mod cursor;
pub mod dmabuf;
pub mod sticks;
use std::cell::RefCell;
mod render;
pub mod screenshot;
use render::{Gpu, Scene, Target};

use outputs::{Area, Backend, Result};
use smithay::{
    backend::{
        input::{
            AbsolutePositionEvent, Axis, Event as InputTime, InputEvent, KeyState,
            KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent, PointerMotionEvent,
        },
        libinput::{LibinputInputBackend, LibinputSessionInterface},
        renderer::{
            element::solid::{SolidColorBuffer, SolidColorRenderElement},
            pixman::PixmanRenderer,
            Bind, Offscreen,
        },
        session::{libseat::LibSeatSession, Event, Session},
        udev::UdevBackend,
    },
    reexports::{
        calloop::LoopHandle,
        drm::{
            self,
            buffer::{Buffer, DrmFourcc},
            control::{self, connector, crtc, dumbbuffer::DumbBuffer, framebuffer, Device},
        },
        input::Libinput,
        pixman::Image,
        rustix::fs::OFlags,
        wayland_server::backend::GlobalId,
    },
    utils::Physical,
};
use std::{cell::Cell, os::fd::BorrowedFd, rc::Rc};
struct Card(OwnedFd);
impl AsFd for Card {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}
impl drm::Device for Card {}
impl Device for Card {}
fn mode_id(mode: &control::Mode) -> String {
    let m = Mode::from(*mode);
    format!("{}x{}@{}", m.size.w, m.size.h, m.refresh)
}
struct Head {
    transform: Transform,
    // Index 0 is scanned out. Index 1 is writable only before a flip is queued.
    pages: [Page; 2],
    off: bool,
    pending: bool,
    deferred: bool,
    input: Option<PointerSample>,
    next_input: Option<PointerSample>,
    tracker: OutputDamageTracker,
    output: Output,
    global: GlobalId,
    scale: f64,
    connector: connector::Handle,
    crtc: crtc::Handle,
    mode: control::Mode,
}
#[derive(Clone, Copy)]
struct PointerSample {
    kind: &'static str,
    us: u64,
    pos: Point<f64, Logical>,
    timing: Option<ButtonTiming>,
}

#[derive(Clone, Copy, Default)]
struct ButtonTiming {
    action: &'static str,
    received: u64,
    handled: u64,
    draw: u64,
    submit: u64,
}

fn now_us() -> u64 {
    use smithay::reexports::rustix::time::{clock_gettime, ClockId};
    let ts = clock_gettime(ClockId::Monotonic);
    ts.tv_sec as u64 * 1_000_000 + ts.tv_nsec as u64 / 1000
}

impl PointerSample {
    fn record(self, output: &str, flip: u64) {
        let Some(dt) = flip.checked_sub(self.us) else {
            return;
        };
        println!("input={} output={output} latency_us={dt}", self.kind);
        if let Some(t) = self.timing {
            let stages = [self.us, t.received, t.handled, t.draw, t.submit, flip];
            if stages.is_sorted() {
                println!(
                    "button={} output={output} dispatch_us={} handler_us={} queue_us={} \
                     render_us={} present_us={} total_us={dt}",
                    t.action,
                    t.received - self.us,
                    t.handled - t.received,
                    t.draw - t.handled,
                    t.submit - t.draw,
                    flip - t.submit
                );
            }
        }
    }
    // A later motion in the same batch must not erase a button press.
    fn merge(self, old: Option<Self>) -> Self {
        old.filter(|p| p.timing.is_some() && self.timing.is_none())
            .unwrap_or(self)
    }
}
#[test]
fn motion_keeps_pending_button() {
    let motion = PointerSample {
        kind: "motion",
        us: 3,
        pos: (0., 0.).into(),
        timing: None,
    };
    let button = PointerSample {
        kind: "button",
        us: 2,
        timing: Some(ButtonTiming::default()),
        ..motion
    };
    assert_eq!(motion.merge(Some(button)).us, 2);
    assert_eq!(button.merge(Some(motion)).us, 2);
    assert_eq!(motion.merge(Some(PointerSample { us: 1, ..motion })).us, 3);
}

struct Page {
    locked: bool,
    sleeping: bool,
    buffer: Option<DumbBuffer>,
    fb: framebuffer::Handle,
    target: Target,
}
impl Page {
    fn release(self, card: &Card) {
        let _ = card.destroy_framebuffer(self.fb);
        if let Some(buffer) = self.buffer {
            let _ = card.destroy_dumb_buffer(buffer);
        }
    }
}
pub struct Kms {
    readable: Rc<Cell<bool>>,
    sample: Rc<Cell<Option<PointerSample>>>,
    discard_samples: Rc<Cell<bool>>,
    revoked: Rc<Cell<bool>>,
    trace: bool,
    session: LibSeatSession,
    card: Card,
    heads: Vec<Head>,
    saved: Vec<(crtc::Info, Vec<connector::Handle>)>,
    renderer: PixmanRenderer,
    gpu: Rc<RefCell<Option<Gpu>>>,
    require_gpu: bool,
    parked_gpu: bool,
    rescan: Rc<Cell<bool>>,
    online: Rc<Cell<bool>>,
    quit: Rc<Cell<bool>>,
    cursor: Rc<Cell<Point<f64, Logical>>>,
    pointers: Vec<cursor::Pointer>,
}
// logind can revoke DRM master before calloop dispatches the libseat pause.
// Consult the kernel on rescan, sleep handoff or shutdown, never per frame.
fn on_other_vt() -> bool {
    let Ok(vt) = std::env::var("XDG_VTNR") else {
        return false;
    };
    let Ok(active) = std::fs::read_to_string("/sys/class/tty/tty0/active") else {
        return false;
    };
    different_vt(&vt, active.trim())
}

fn different_vt(vt: &str, active: &str) -> bool {
    match (
        vt.parse::<u32>(),
        active
            .strip_prefix("tty")
            .and_then(|n| n.parse::<u32>().ok()),
    ) {
        (Ok(n), Some(m)) => n > 0 && m > 0 && n != m,
        _ => false,
    }
}

#[test]
fn vt_ownership() {
    assert!(different_vt("3", "tty2"));
    assert!(!different_vt("3", "tty3"));
    assert!(!different_vt("0", "tty2"));
    assert!(!different_vt("3", "console"));
}

impl Kms {
    pub fn new(handle: LoopHandle<'static, App>) -> Result<Self> {
        if ["DISPLAY", "WAYLAND_DISPLAY"]
            .iter()
            .any(|k| std::env::var_os(k).is_some())
        {
            return Err(
                "Run --drm from a dedicated text console, outside the desktop session".into(),
            );
        }
        let (mut session, notifier) = LibSeatSession::new()?;
        let seat = session.seat();
        let monitor = UdevBackend::new(&seat)?;
        let path = smithay::backend::udev::primary_gpu(&seat)?
            .or_else(|| monitor.device_list().next().map(|(_, p)| p.to_owned()))
            .ok_or("No DRM card on this seat")?;
        let card = Card(session.open(&path, OFlags::RDWR | OFlags::CLOEXEC)?);
        let readable = Rc::new(Cell::new(false));
        let ready = readable.clone();
        handle.insert_source(
            Generic::new(
                card.as_fd().try_clone_to_owned()?,
                Interest::READ,
                smithay::reexports::calloop::Mode::Level,
            ),
            move |_, _, _| {
                ready.set(true);
                Ok(PostAction::Continue)
            },
        )?;
        let trace = std::env::var_os("LATERSTEP_LATENCY").is_some();
        let measure = trace
            && drm::Device::get_driver_capability(&card, drm::DriverCapability::MonotonicTimestamp)
                .ok()
                == Some(1);
        let sample = Rc::new(Cell::new(None));
        let last = sample.clone();
        let policy = std::env::var("LATERSTEP_RENDERER").unwrap_or_else(|_| "auto".into());
        let gpu = match policy.as_str() {
            "pixman" => None,
            "gpu" => Some(Gpu::new(card.as_fd())?),
            "auto" => match Gpu::new(card.as_fd()) {
                Ok(g) => Some(g),
                Err(e) => {
                    eprintln!("GPU unavailable: {e}; using Pixman");
                    None
                }
            },
            _ => return Err("LATERSTEP_RENDERER must be auto, gpu or pixman".into()),
        };
        let res = card.resource_handles()?;
        let saved = res
            .crtcs()
            .iter()
            .map(|id| {
                let info = card.get_crtc(*id)?;
                let attached = res
                    .connectors()
                    .iter()
                    .copied()
                    .filter(|c| {
                        card.get_connector(*c, false)
                            .ok()
                            .and_then(|c| c.current_encoder())
                            .and_then(|e| card.get_encoder(e).ok()?.crtc())
                            == Some(*id)
                    })
                    .collect();
                Ok((info, attached))
            })
            .collect::<Result<Vec<_>>>()?;
        let rescan = Rc::new(Cell::new(true));
        let changed = rescan.clone();
        handle.insert_source(monitor, move |_, _, app| {
            changed.set(true);
            app.dirty = true;
        })?;
        let mut input = Libinput::new_with_udev(LibinputSessionInterface::from(session.clone()));
        input
            .udev_assign_seat(&seat)
            .map_err(|_| "libinput seat unavailable")?;
        let events = LibinputInputBackend::new(input.clone());
        let changed = rescan.clone();
        let quit = Rc::new(Cell::new(false));
        let exit = quit.clone();
        let mut vt = session.clone();
        let discard_samples = Rc::new(Cell::new(false));
        let paused = discard_samples.clone();
        let revoked = Rc::new(Cell::new(false));
        let seat_revoked = revoked.clone();
        handle.insert_source(notifier, move |event, _, app| match event {
            Event::PauseSession => {
                app.picker = None;
                app.switching = None;
                app.scroll = Default::default();
                if trace {
                    println!("session=pause");
                }
                app.reset_reveal();
                app.screenshot.cancel();
                app.cast.paused = true;
                app.stop_cast("session paused");
                paused.set(true);
                input.suspend();
                for key in app.seat.get_keyboard().unwrap().pressed_keys() {
                    app.key(key, KeyState::Released, 0);
                }
                app.shell.pressed = None;
                app.finish_drag(0);
                app.shell.gesture = None;
                app.placement = Default::default();
            }
            Event::ActivateSession => {
                if trace {
                    println!("session=resume");
                }
                seat_revoked.set(false);
                app.idle.activity();
                app.cast.paused = false;
                if input.resume().is_err() {
                    eprintln!("libinput resume failed");
                }
                changed.set(true);
                app.dirty = true;
            }
        })?;
        let cursor = Rc::new(Cell::new(Point::from((100., 100.))));
        let online = Rc::new(Cell::new(false));
        let visible = online.clone();
        let pointer = cursor.clone();
        let input_revoked = revoked.clone();
        handle.insert_source(events, move |event, _, app| {
            // Device notifications may precede the first visible frame or
            // arrive while switching VTs. Process them before input gating.
            match event {
                InputEvent::DeviceAdded { device } => {
                    app.preferences.sticks.add(device, &app.preferences.input);
                    return;
                }
                InputEvent::DeviceRemoved { device } => {
                    app.preferences.sticks.remove(&device);
                    return;
                }
                _ => (),
            }
            if input_revoked.get() || !vt.is_active() {
                return;
            }
            // Consume a wake press, while still forwarding releases for held keys.
            let consume = match &event {
                InputEvent::Keyboard { event } => Some(event.state() == KeyState::Pressed),
                InputEvent::PointerButton { event } => Some(event.state() == ButtonState::Pressed),
                InputEvent::PointerAxis { .. } => Some(true),
                InputEvent::PointerMotion { .. } | InputEvent::PointerMotionAbsolute { .. } => {
                    Some(false)
                }
                _ => None,
            };
            #[cfg(feature = "remote-preview")]
            if app.cast.input.is_some() && consume == Some(true) {
                #[cfg(feature = "remote-session")]
                if app.cast.session.is_some() && !matches!(event, InputEvent::Keyboard { .. }) {
                    app.stop_cast("local pointer");
                    app.idle.activity();
                    return;
                }
                app.stop_cast(if matches!(event, InputEvent::Keyboard { .. }) {
                    "local keyboard"
                } else {
                    "local pointer"
                });
            }
            if let Some(consume) = consume {
                let wake = app.idle.blank();
                app.idle.activity();
                if wake {
                    app.dirty = true;
                    if consume {
                        return;
                    }
                }
            }
            if !visible.get() && !matches!(event, InputEvent::Keyboard { .. }) {
                return;
            }
            let input = if measure {
                match &event {
                    InputEvent::PointerMotion { event } => Some(("motion", event.time())),
                    InputEvent::PointerMotionAbsolute { event } => Some(("motion", event.time())),
                    InputEvent::PointerButton { event }
                        if event.state() == ButtonState::Pressed =>
                    {
                        Some(("button", event.time()))
                    }
                    _ => None,
                }
            } else {
                None
            };
            let timing =
                matches!(input, Some(("button", _))).then(|| (now_us(), app.shell.menu.is_some()));
            match event {
                InputEvent::Keyboard { event } => {
                    let mods = app.seat.get_keyboard().unwrap().modifier_state();
                    let key = event.key_code();
                    if event.state() == KeyState::Pressed && mods.ctrl && mods.alt {
                        match key.raw() {
                            9 if !app.lock.active => {
                                exit.set(true);
                                return;
                            }
                            67..=76 | 95..=96 => {
                                let n = key.raw() as i32;
                                let dest = if n <= 76 { n - 66 } else { n - 84 };
                                if trace {
                                    println!("session=request vt={dest}");
                                }
                                if let Err(e) = vt.change_vt(dest) {
                                    eprintln!("VT change: {e}");
                                }
                                return;
                            }
                            _ => (),
                        }
                    }
                    if visible.get()
                        || matches!(key.raw(), 37 | 105 | 64 | 108)
                        || event.state() == KeyState::Released
                    {
                        app.key(key, event.state(), event.time_msec());
                    }
                }
                InputEvent::PointerAxis { event } => {
                    let axes = [Axis::Horizontal, Axis::Vertical];
                    if measure && !app.lock.active {
                        use smithay::backend::input::AxisSource;
                        match (event.source(), event.amount(Axis::Vertical)) {
                            (AxisSource::Wheel, Some(_)) => println!("scroll=wheel"),
                            (AxisSource::Finger, Some(0.)) => println!("scroll=stop"),
                            (AxisSource::Finger, Some(_)) => println!("scroll=finger"),
                            _ => (),
                        }
                    }
                    let stick = app
                        .preferences
                        .input
                        .stick
                        .as_ref()
                        .filter(|_| app.preferences.sticks.contains(&event.device()));
                    app.scroll_scaled(
                        stick.map(equipment::Stick::scroll_factor),
                        event.time_msec(),
                        event.source(),
                        axes.map(|a| event.amount(a)),
                        axes.map(|a| event.amount_v120(a)),
                    );
                }
                InputEvent::PointerMotion { event } => {
                    let prefs = &app.preferences.input;
                    let stick = prefs
                        .stick
                        .as_ref()
                        .filter(|_| app.preferences.sticks.contains(&event.device()));
                    let (delta, factor) = if let Some(s) = stick {
                        let raw = event.delta_unaccel();
                        (
                            if s.accel { event.delta() } else { raw },
                            s.gain(raw.x.hypot(raw.y)),
                        )
                    } else {
                        (
                            if prefs.accel {
                                event.delta()
                            } else {
                                event.delta_unaccel()
                            },
                            prefs.speed as f64 / 100.,
                        )
                    };
                    let delta = Point::from((delta.x * factor, delta.y * factor));
                    move_pointer(
                        app,
                        &pointer,
                        pointer.get() + delta,
                        Some(delta),
                        event.time_msec(),
                    );
                }
                InputEvent::PointerMotionAbsolute { event } => move_pointer(
                    app,
                    &pointer,
                    event.position_transformed(app.shell.size),
                    None,
                    event.time_msec(),
                ),
                InputEvent::PointerButton { event } if !app.areas.is_empty() => app.button(
                    pointer.get(),
                    app.preferences.input.button(event.button_code()),
                    event.state(),
                    event.time_msec(),
                ),
                _ => (),
            }
            if let Some((kind, us)) = input.filter(|_| app.dirty) {
                let timing = timing.map(|(received, was_open)| ButtonTiming {
                    received,
                    handled: now_us(),
                    action: match (was_open, app.shell.menu.is_some()) {
                        (false, true) => "open",
                        (true, false) => "close",
                        (true, true) => "navigate",
                        _ => "other",
                    },
                    ..Default::default()
                });
                last.set(Some(
                    PointerSample {
                        timing,
                        kind,
                        us,
                        pos: pointer.get(),
                    }
                    .merge(last.get()),
                ));
            }
        })?;
        println!("DRM card={} seat={seat}", path.display());
        Ok(Self {
            readable,
            sample,
            discard_samples,
            revoked,
            trace,
            session,
            card,
            heads: vec![],
            saved,
            renderer: PixmanRenderer::new()?,
            gpu: Rc::new(RefCell::new(gpu)),
            parked_gpu: false,
            require_gpu: policy == "gpu",
            rescan,
            online,
            quit,
            cursor,
            pointers: cursor::pointers()?,
        })
    }
    fn page(&mut self, w: u16, h: u16, hardware: bool) -> Result<Page> {
        if hardware {
            let target = self
                .gpu
                .borrow_mut()
                .as_mut()
                .unwrap()
                .target(w.into(), h.into())?;
            let Target::Gpu { bo, .. } = &target else {
                unreachable!()
            };
            let fb = self.card.add_framebuffer(bo, 24, 32)?;
            return Ok(Page {
                locked: false,
                sleeping: false,
                target,
                fb,
                buffer: None,
            });
        }
        let image = self
            .renderer
            .create_buffer(DrmFourcc::Xrgb8888, (w as i32, h as i32).into())?;
        let buffer = self
            .card
            .create_dumb_buffer((w.into(), h.into()), DrmFourcc::Xrgb8888, 32)?;
        match self.card.add_framebuffer(&buffer, 24, 32) {
            Ok(fb) => Ok(Page {
                locked: false,
                sleeping: false,
                target: Target::Cpu(image),
                fb,
                buffer: Some(buffer),
            }),
            Err(e) => {
                let _ = self.card.destroy_dumb_buffer(buffer);
                Err(e.into())
            }
        }
    }
    fn allocate_pages(&mut self, mode: control::Mode, hardware: bool) -> Result<[Page; 2]> {
        let (w, h) = mode.size();
        let front = self.page(w, h, hardware)?;
        let back = match self.page(w, h, hardware) {
            Ok(page) => page,
            Err(e) => {
                front.release(&self.card);
                return Err(e);
            }
        };
        Ok([front, back])
    }
    fn pages(
        &mut self,
        con: connector::Handle,
        crtc: crtc::Handle,
        mode: control::Mode,
        hardware: bool,
    ) -> Result<[Page; 2]> {
        let [front, back] = self.allocate_pages(mode, hardware)?;
        if let Err(e) = self
            .card
            .set_crtc(crtc, Some(front.fb), (0, 0), &[con], Some(mode))
        {
            front.release(&self.card);
            back.release(&self.card);
            return Err(e.into());
        }
        Ok([front, back])
    }
    fn attach(
        &mut self,
        app: &App,
        con: &connector::Info,
        crtc: crtc::Handle,
        mode: control::Mode,
    ) -> Result<Head> {
        let (w, h) = mode.size();
        let pages = if self.gpu.borrow().is_some() {
            match self.pages(con.handle(), crtc, mode, true) {
                Ok(p) => p,
                Err(e) if self.require_gpu => return Err(e),
                Err(e) => {
                    eprintln!("GPU scanout unavailable on {con}: {e}; using Pixman");
                    self.pages(con.handle(), crtc, mode, false)?
                }
            }
        } else {
            self.pages(con.handle(), crtc, mode, false)?
        };
        println!(
            "output={con} renderer={} refresh_hz={}",
            if pages[0].buffer.is_some() {
                "pixman"
            } else {
                "gpu"
            },
            mode.vrefresh()
        );
        let name = con.to_string();
        let scale = appearance::get().scale_for(&name, 1.);
        let (mw, mh) = con.size().unwrap_or_default();
        let output = Output::new(
            name.clone(),
            PhysicalProperties {
                size: (mw as i32, mh as i32).into(),
                subpixel: Subpixel::Unknown,
                make: "DRM".into(),
                model: name.clone(),
            },
        );
        let global = output.create_global::<App>(&app.dh);
        println!("DRM connected {name} {w}x{h} scale={scale}");
        Ok(Head {
            transform: Transform::Normal,
            connector: con.handle(),
            crtc,
            mode,
            pages,
            off: false,
            pending: false,
            deferred: false,
            input: None,
            next_input: None,
            output,
            global,
            scale,
            tracker: OutputDamageTracker::new((w as i32, h as i32), scale, Transform::Normal),
        })
    }
    // Virgl can lose its 3D context across S3. Release it while still awake,
    // without removing the wl_output globals or changing the layout.
    fn lock_renderer(&mut self, app: &mut App) -> Result<()> {
        if self.heads.iter().any(|h| h.pending) {
            return Ok(());
        }
        if !app.lock.active || !self.gpu.borrow().as_ref().is_some_and(|g| g.virgl) {
            return Ok(());
        }
        for i in 0..self.heads.len() {
            let h = &self.heads[i];
            if h.pages[0].buffer.is_some() {
                continue;
            }
            let replacement = if h.off {
                self.allocate_pages(h.mode, false)
            } else {
                self.pages(h.connector, h.crtc, h.mode, false)
            };
            let pages = match replacement {
                Ok(pages) => pages,
                Err(e) => {
                    eprintln!("virgl: could not switch to Pixman: {e}");
                    return Ok(());
                }
            };
            let h = &mut self.heads[i];
            for page in std::mem::replace(&mut h.pages, pages) {
                page.release(&self.card);
            }
            h.tracker = OutputDamageTracker::new(Mode::from(h.mode).size, h.scale, h.transform);
        }
        // Drop imported textures and their fences before suspending virtio.
        self.pointers.clear();
        app.shell.clear_render_cache();
        app.backdrop = None;
        self.gpu.borrow_mut().take().unwrap().retire();
        self.pointers = cursor::pointers()?;
        self.parked_gpu = true;
        println!("virgl suspended: using Pixman");
        app.dirty = true;
        Ok(())
    }
    fn scan(&mut self, app: &mut App) -> Result<()> {
        let res = self.card.resource_handles()?;
        let displays = &app.preferences.displays;
        let profiles = displays.trial.as_ref().unwrap_or(&displays.saved).clone();
        let mut monitors = vec![];
        let mut desired_preferred = std::collections::HashMap::new();
        let mut desired = vec![];
        for id in res.connectors() {
            let c = match self.card.get_connector(*id, true) {
                Ok(c) => c,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e.into()),
            };
            if c.state() != connector::State::Connected
                || c.interface() == connector::Interface::Writeback
            {
                continue;
            }
            let Some(&preferred) = c
                .modes()
                .iter()
                .find(|m| m.mode_type().contains(control::ModeTypeFlags::PREFERRED))
                .or(c.modes().first())
            else {
                continue;
            };
            desired_preferred.insert(c.handle(), preferred);
            let name = c.to_string();
            let profile = profiles
                .iter()
                .find(|p| p.name == name && c.modes().iter().any(|m| mode_id(m) == p.mode));
            let mode = profile
                .and_then(|p| c.modes().iter().find(|m| mode_id(m) == p.mode))
                .copied()
                .unwrap_or(preferred);
            let scale = profile.map_or_else(
                || (appearance::get().scale_for(&name, 1.) * 120.).round() as u32,
                |p| p.scale,
            );
            let turn = profile.map_or(0, |p| p.turn);
            monitors.push(equipment::Monitor {
                current: equipment::Profile {
                    name,
                    mode: mode_id(&mode),
                    scale,
                    turn,
                },
                preferred: mode_id(&preferred),
                modes: c.modes().iter().map(mode_id).collect(),
            });
            let possible = c
                .encoders()
                .iter()
                .filter_map(|id| self.card.get_encoder(*id).ok())
                .flat_map(|e| res.filter_crtcs(e.possible_crtcs()))
                .collect::<Vec<_>>();
            desired.push((c, mode, possible));
        }
        if let Some(name) = app
            .cast
            .output
            .as_deref()
            .filter(|_| app.cast.active || app.cast.asking())
        {
            if !desired.iter().any(|(c, m, _)| {
                c.to_string() == name
                    && self
                        .heads
                        .iter()
                        .filter(|h| h.output.name() == name)
                        .all(|h| h.mode == *m)
            }) {
                app.stop_cast("output removed or changed");
            }
        }
        // Allocate and modeset before releasing the previous scanout. On a
        // rejected mode the old pages remain valid and the trial is cancelled.
        for (c, mode, possible) in &mut desired {
            let Some(i) = self
                .heads
                .iter()
                .position(|h| h.connector == c.handle() && possible.contains(&h.crtc))
            else {
                continue;
            };
            let h = &self.heads[i];
            if h.mode == *mode {
                continue;
            }
            let pages = self.pages(h.connector, h.crtc, *mode, h.pages[0].buffer.is_none());
            let h = &mut self.heads[i];
            match pages {
                Ok(pages) => {
                    for page in std::mem::replace(&mut h.pages, pages) {
                        page.release(&self.card)
                    }
                    h.mode = *mode;
                }
                Err(e) => {
                    eprintln!("DRM {c}: keeping previous mode: {e}");
                    *mode = h.mode;
                }
            }
        }
        let mut keep = vec![];
        for head in self.heads.drain(..) {
            if desired.iter().any(|(c, m, p)| {
                c.handle() == head.connector && *m == head.mode && p.contains(&head.crtc)
            }) {
                keep.push(head);
            } else {
                println!("DRM disconnected {}", head.output.name());
                for v in app.views.iter().chain(
                    app.parked
                        .iter()
                        .flatten()
                        .chain(app.minimized.iter().flatten()),
                ) {
                    v.window.with_surfaces(|s, _| head.output.leave(s));
                }
                app.remove_lock_output(&head.output);
                app.dh.remove_global::<App>(head.global);
                if self
                    .card
                    .get_crtc(head.crtc)
                    .is_ok_and(|c| head.pages.iter().any(|p| Some(p.fb) == c.framebuffer()))
                {
                    let _ = self.card.set_crtc(head.crtc, None, (0, 0), &[], None);
                }
                for page in head.pages {
                    page.release(&self.card);
                }
            }
        }
        self.heads = keep;
        desired.sort_by_key(|(_, _, p)| p.len());
        let connected = !desired.is_empty();
        for (c, mode, possible) in desired {
            if self.heads.iter().any(|h| h.connector == c.handle()) {
                continue;
            }
            for crtc in possible {
                if self.heads.iter().any(|h| h.crtc == crtc) {
                    continue;
                }
                let preferred = c
                    .modes()
                    .iter()
                    .find(|m| m.mode_type().contains(control::ModeTypeFlags::PREFERRED))
                    .unwrap_or(&c.modes()[0]);
                let mut result = self.attach(app, &c, crtc, mode);
                if result.is_err() && mode != *preferred {
                    result = self.attach(app, &c, crtc, *preferred)
                }
                match result {
                    Ok(head) => {
                        self.heads.push(head);
                        break;
                    }
                    Err(e) => eprintln!("DRM {c}: {e}"),
                }
            }
            if !self.heads.iter().any(|h| h.connector == c.handle()) {
                eprintln!("DRM {c}: no usable scanout");
            }
        }
        if connected && self.heads.is_empty() && self.require_gpu && !self.parked_gpu {
            return Err("no connected output accepted a GPU buffer".into());
        }
        self.heads.sort_by_key(|h| {
            (
                profiles
                    .iter()
                    .position(|p| p.name == h.output.name())
                    .unwrap_or(usize::MAX),
                res.connectors().iter().position(|id| *id == h.connector),
            )
        });
        app.preferences.displays.connected.clear();
        let mut layout = vec![];
        let mut x = 0;
        for h in &mut self.heads {
            // Another VT can have replaced our scanout while libseat was paused.
            // If locked while away, the saved front may still contain the
            // desktop. Let draw() modeset the freshly rendered shield instead.
            h.off = app.lock.active && !h.pages[0].locked;
            if !h.off && self.card.get_crtc(h.crtc)?.framebuffer() != Some(h.pages[0].fb) {
                self.card.set_crtc(
                    h.crtc,
                    Some(h.pages[0].fb),
                    (0, 0),
                    &[h.connector],
                    Some(h.mode),
                )?;
            }
            // We composite the pointer ourselves. A legacy modeset may
            // leave the previous VT's independent cursor plane visible.
            #[allow(deprecated)]
            if let Err(e) = self.card.set_cursor::<DumbBuffer>(h.crtc, None) {
                eprintln!("{}: hiding hardware cursor: {e}", h.output.name());
            }
            let mut monitor = monitors
                .iter()
                .find(|m| m.current.name == h.output.name())
                .unwrap()
                .clone();
            monitor.current.mode = mode_id(&h.mode);
            h.scale = monitor.current.scale as f64 / 120.;
            h.transform = [
                Transform::Normal,
                Transform::_90,
                Transform::_180,
                Transform::_270,
            ][monitor.current.turn as usize];
            app.preferences.displays.connected.push(monitor);
            let mode = Mode::from(h.mode);
            let pos = (x, 0).into();
            h.output.change_current_state(
                Some(mode),
                Some(h.transform),
                Some(smithay::output::Scale::Fractional(h.scale)),
                Some(pos),
            );
            if let Some(preferred) = desired_preferred.get(&h.connector) {
                h.output.set_preferred(Mode::from(*preferred));
            }
            let size = h
                .transform
                .transform_size(mode.size)
                .to_f64()
                .to_logical(h.scale)
                .to_i32_round();
            #[cfg(feature = "remote-session")]
            if layout.is_empty() {
                app.set_rdp_source((mode.size.w, mode.size.h));
            }
            layout.push((h.output.name(), h.scale, Area::new(pos, size)));
            x += size.w;
            h.tracker = OutputDamageTracker::new(mode.size, h.scale, h.transform);
        }
        self.online.set(!self.heads.is_empty());
        app.layout_outputs(layout);
        if !self.heads.is_empty() {
            self.cursor.set(clamp(app, self.cursor.get()));
            app.motion(self.cursor.get(), 0);
        } else {
            app.finish_drag(0);
            app.shell.gesture = None;
            app.placement = Default::default();
            app.shell.dismiss_menu();
            println!("DRM waiting for a connected output");
        }
        app.dirty = true;
        Ok(())
    }
}
fn clamp(app: &App, mut p: Point<f64, Logical>) -> Point<f64, Logical> {
    p.x = p.x.clamp(0., (app.shell.size.w - 1).max(0) as f64);
    if let Some(a) = app.areas.iter().rfind(|a| a.loc.x as f64 <= p.x) {
        p.y = p.y.clamp(0., (a.size.h - 1).max(0) as f64);
    }
    p
}
fn move_pointer(
    app: &mut App,
    cursor: &Cell<Point<f64, Logical>>,
    p: Point<f64, Logical>,
    delta: Option<Point<f64, Logical>>,
    time: u32,
) {
    if app.areas.is_empty() {
        return;
    }
    #[cfg(feature = "remote-preview")]
    if app.cast.desktop.is_some() {
        return;
    }
    let pos = clamp(app, p);
    if app.lock.active {
        return;
    }
    app.edge_motion(pos, delta.map(|d| (cursor.get(), d)), time);
    cursor.set(pos);
    app.pointer_motion(pos, time);
    app.dirty = true;
}
impl Backend for Kms {
    fn inactive_vt(&self) -> bool {
        // DRM errors or a missing VT number alone do not establish a VT switch.
        !self.session.is_active() && on_other_vt()
    }

    fn lock_presented(&self, sleeping: bool) -> bool {
        let matches = |page: &Page| page.locked && page.sleeping == sleeping;
        !self.revoked.get()
            && self.session.is_active()
            && self
                .heads
                .iter()
                .all(|h| matches(&h.pages[0]) && (!h.pending || matches(&h.pages[1])))
    }
    fn input(
        &mut self,
        _: &mut App,
        _: Vec<(
            smithay::reexports::winit::window::WindowId,
            smithay::reexports::winit::event::WindowEvent,
        )>,
        _: u32,
    ) -> bool {
        !self.quit.get()
    }
    fn update(&mut self, app: &mut App) -> Result<Size<i32, Physical>> {
        // Never attribute time spent on another VT to a pending pointer event.
        if self.discard_samples.replace(false) {
            self.sample.set(None);
            for h in &mut self.heads {
                h.input = None;
                h.next_input = None;
            }
        }
        if self.readable.replace(false) {
            for event in self.card.receive_events()? {
                let control::Event::PageFlip(flip) = event else {
                    continue;
                };
                if let Some(h) = self
                    .heads
                    .iter_mut()
                    .find(|h| h.crtc == flip.crtc && h.pending)
                {
                    h.pages.swap(0, 1);
                    h.pending = false;
                    app.dirty |= std::mem::take(&mut h.deferred);
                    if self.trace {
                        println!(
                            "flip={} sequence={} timestamp_us={}",
                            h.output.name(),
                            flip.frame,
                            flip.duration.as_micros()
                        );
                        if let Some(input) = h.input.take() {
                            input.record(&h.output.name(), flip.duration.as_micros() as u64);
                        }
                    }
                }
            }
        }
        // Drain flips before disconnecting the CRTC. Never reattach an old
        // desktop frame on wake: draw() modesets a freshly composited page.
        if !self.revoked.get() && self.session.is_active() && !app.cast.paused {
            if self.rescan.get() {
                app.idle.activity();
            }
            let blank = app.idle.blank()
                && !app.lock.requested
                && (!app.lock.active
                    || (self.lock_presented(app.lock.sleeping) && app.lock.ready(&app.layout)));
            if blank && self.heads.iter().all(|h| !h.pending) && !on_other_vt() {
                for h in self.heads.iter_mut().filter(|h| !h.off) {
                    match self.card.set_crtc(h.crtc, None, (0, 0), &[], None) {
                        Ok(()) => {
                            h.off = true;
                            println!("idle=off {}", h.output.name());
                        }
                        Err(e) => {
                            eprintln!("idle display off: {e}");
                            app.idle.activity();
                            app.dirty = true;
                            break;
                        }
                    }
                }
            } else if !blank && self.heads.iter().any(|h| h.off) {
                app.dirty = true;
            }
        }
        let displays = &mut app.preferences.displays;
        if displays.trial.is_some()
            && (displays.timeout().is_some_and(|d| d.is_zero())
                || self.rescan.get()
                || self.revoked.get()
                || app.lock.active
                || app.lock.requested
                || app.cast.active
                || app.cast.asking())
        {
            displays.cancel();
        }
        if !self.revoked.get()
            && self.session.is_active()
            && !self.heads.iter().any(|h| h.pending)
            && (self.rescan.get() || displays.changed)
            && !on_other_vt()
        {
            self.rescan.set(false);
            displays.changed = false;
            self.scan(app)?;
            let d = &mut app.preferences.displays;
            if let Some(tx) = d.reply.take() {
                if d.trial
                    .as_ref()
                    .is_some_and(|trial| trial.iter().eq(d.connected.iter().map(|m| &m.current)))
                {
                    d.deadline =
                        Some(std::time::Instant::now() + std::time::Duration::from_secs(15));
                    if tx.send("test".into()).is_err() {
                        d.cancel();
                    }
                } else {
                    d.cancel();
                    let _ = tx.send("error".into());
                }
                if d.changed {
                    d.changed = false;
                    self.scan(app)?;
                }
            }
        }
        Ok(self
            .heads
            .first()
            .map_or((0, 0).into(), |h| Mode::from(h.mode).size))
    }
    fn defer_frame_callbacks(&self) -> bool {
        !self.heads.is_empty() && self.heads.iter().all(|h| h.deferred)
    }
    fn draw(&mut self, app: &mut App) -> Result<bool> {
        if self.revoked.get() || !self.session.is_active() {
            return Ok(false);
        }
        if app.idle.blank()
            && !self.heads.is_empty()
            && self.heads.iter().all(|h| h.off)
            && (!app.lock.active
                || (self.lock_presented(app.lock.sleeping) && app.lock.ready(&app.layout)))
        {
            return Ok(false);
        }
        self.lock_renderer(app)?;
        let mut submitted = false;
        let input = self.sample.take();

        for (i, h) in self.heads.iter_mut().enumerate() {
            app.sync_output(&h.output, i);
            let area = app.areas[i];
            if let Some(sample) = input.filter(|s| area.contains(s.pos.to_i32_floor())) {
                h.next_input = Some(sample.merge(h.next_input));
            }
            if h.pending {
                h.deferred = true;
                continue;
            }
            h.input = h.next_input.take();
            if let Some(t) = h.input.as_mut().and_then(|s| s.timing.as_mut()) {
                t.draw = now_us();
            }
            let selected = app.cast.target() == Some(&h.output.name());
            let (w, height) = h.mode.size();
            let pick = app.picker.as_ref().and_then(|p| p.request(area, h.scale));
            let snapshot = !app.lock.active && app.screenshot.selected(&h.output.name());
            let fresh = selected && app.begin_cast(w.into(), height.into());
            let page = &mut h.pages[1];
            let transition = page.locked != app.lock.active || page.sleeping != app.lock.sleeping;
            let damage = page.target.draw(
                &mut self.renderer,
                self.gpu.borrow_mut().as_mut(),
                &mut h.tracker,
                Scene {
                    app,
                    offset: area.loc,
                    scale: h.scale,
                    cursor: self.cursor.get(),
                    marker: render::Marker::Pointer(&self.pointers),
                    sample: None,
                    // Include damage from the previous frame in this alternating pair.
                    age: if pick.is_some() || h.off || fresh || snapshot || transition {
                        0
                    } else {
                        2
                    },
                },
            )?;
            if damage.is_empty() {
                continue;
            }
            if let Some(pick) = pick {
                app.picked(
                    page.target
                        .sample_color(self.gpu.borrow_mut().as_mut(), pick),
                );
            }
            if snapshot {
                if let Err(e) = app
                    .screenshot
                    .capture(&mut page.target, self.gpu.borrow_mut().as_mut())
                {
                    eprintln!("screenshot readback: {e}");
                }
            }
            if let Some(stream) = app.cast.stream.as_mut().filter(|_| selected) {
                if let Err(e) = page.target.capture(self.gpu.borrow_mut().as_mut(), stream) {
                    app.stop_cast(&e.to_string());
                }
            }
            if let (Target::Cpu(image), Some(buffer)) = (&page.target, &mut page.buffer) {
                // Damage coordinates are logical-output oriented. Copy the whole
                // scanout on rotated Pixman heads (including non-square ones).
                let full = [smithay::utils::Rectangle::from_size(
                    Mode::from(h.mode).size,
                )];
                let rects = if h.transform == Transform::Normal {
                    damage.as_slice()
                } else {
                    &full
                };
                let clips = copy_damage(&self.card, buffer, image, rects)?;
                let _ = self.card.dirty_framebuffer(page.fb, &clips);
            }
            if let Some(t) = h.input.as_mut().and_then(|s| s.timing.as_mut()) {
                t.submit = now_us();
            }
            // With scanout disabled, stage the shield without lighting the
            // monitor. Any subsequent modeset can only pick a protected front.
            if h.off && app.idle.blank() && app.lock.active {
                page.locked = true;
                page.sleeping = app.lock.sleeping;
                h.pages.swap(0, 1);
                continue;
            }
            let result = if h.off {
                self.card
                    .set_crtc(h.crtc, Some(page.fb), (0, 0), &[h.connector], Some(h.mode))
            } else {
                self.card
                    .page_flip(h.crtc, page.fb, control::PageFlipFlags::EVENT, None)
            };
            if let Err(err) = result {
                // On S3 wake the kernel may already show our VT while seatd
                // still owns the transition. Wait for ActivateSession before
                // touching scanout again, including during shutdown.
                if err.kind() == std::io::ErrorKind::PermissionDenied {
                    self.revoked.set(true);
                    app.screenshot.cancel();
                    app.cast.paused = true;
                    app.stop_cast("DRM access revoked");
                    if self.trace {
                        println!("session=flip-revoked");
                    }
                    self.rescan.set(true);
                    return Ok(submitted);
                }
                return Err(err.into());
            }
            submitted = true;
            page.locked = app.lock.active;
            page.sleeping = app.lock.sleeping;
            if h.off {
                h.off = false;
                h.pages.swap(0, 1);
                println!("idle=on {}", h.output.name());
            } else {
                h.pending = true;
            }
        }
        Ok(submitted)
    }
}
impl Drop for Kms {
    fn drop(&mut self) {
        if !self.revoked.get() && self.session.is_active() && !on_other_vt() {
            for (info, cons) in &self.saved {
                if self.heads.iter().any(|h| h.crtc == info.handle()) {
                    if let Err(e) = self.card.set_crtc(
                        info.handle(),
                        info.framebuffer(),
                        info.position(),
                        cons,
                        info.mode(),
                    ) {
                        eprintln!("DRM restore: {e}");
                    }
                }
            }
        }
        for h in self.heads.drain(..) {
            for page in h.pages {
                page.release(&self.card);
            }
        }
    }
}

fn copy_damage(
    card: &Card,
    buffer: &mut DumbBuffer,
    image: &Image<'static, 'static>,
    damage: &[smithay::utils::Rectangle<i32, Physical>],
) -> Result<Vec<control::ClipRect>> {
    let stride = image.stride();
    let pitch = buffer.pitch() as usize;
    // SAFETY: the initialized Pixman image owns stride * height bytes and no render target is bound.
    let bytes =
        unsafe { std::slice::from_raw_parts(image.data().cast::<u8>(), stride * image.height()) };
    let mut map = card.map_dumb_buffer(buffer)?;
    let mut clips = Vec::new();
    for r in damage {
        let x = r.loc.x as usize * 4;
        let len = r.size.w as usize * 4;
        for row in r.loc.y..r.loc.y + r.size.h {
            let d = row as usize * pitch + x;
            let s = row as usize * stride + x;
            map[d..d + len].copy_from_slice(&bytes[s..s + len]);
        }
        clips.push(control::ClipRect::new(
            r.loc.x as u16,
            r.loc.y as u16,
            (r.loc.x + r.size.w) as u16,
            (r.loc.y + r.size.h) as u16,
        ));
    }
    drop(map);
    Ok(clips)
}
