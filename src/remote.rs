//! Opt-in remote input. Each approved session owns a distinct EIS context.
use super::*;
use shell::Control;
use smithay::backend::input::{AxisSource, KeyState};
use std::{
    collections::BTreeSet, ffi::c_void, os::fd::FromRawFd, ptr::NonNull, sync::atomic::Ordering,
};

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Sample {
    kind: i32,
    code: u32,
    x: f64,
    y: f64,
}
extern "C" {
    fn ls_eis_open(devices: u32, w: i32, h: i32, fd: *mut i32) -> *mut c_void;
    fn ls_eis_read(server: *mut c_void, out: *mut Sample, limit: i32) -> i32;
    fn ls_eis_close(server: *mut c_void);
}
pub struct Input {
    server: NonNull<c_void>,
    area: outputs::Area,
    keys: BTreeSet<u32>,
    buttons: BTreeSet<u32>,
    consumed: BTreeSet<u32>,
    pub(crate) started: bool,
    used_ime: bool,
    shell_button: Option<u32>,
    super_tap: Option<u32>,
}
impl Drop for Input {
    fn drop(&mut self) {
        // The context never leaves the compositor thread and has one owner.
        unsafe { ls_eis_close(self.server.as_ptr()) }
    }
}
impl Input {
    pub fn open(area: outputs::Area, devices: u32) -> Option<(Self, OwnedFd)> {
        let mut fd = -1;
        // On success the C adapter transfers the peer descriptor to us.
        let server =
            NonNull::new(unsafe { ls_eis_open(devices, area.size.w, area.size.h, &mut fd) })?;
        Some((
            Self {
                server,
                area,
                keys: Default::default(),
                buttons: Default::default(),
                consumed: Default::default(),
                started: false,
                used_ime: false,
                shell_button: None,
                super_tap: None,
            },
            unsafe { OwnedFd::from_raw_fd(fd) },
        ))
    }
}

fn point(
    area: outputs::Area,
    x: f64,
    y: f64,
    relative: Option<Point<f64, Logical>>,
) -> Option<Point<f64, Logical>> {
    if !x.is_finite() || !y.is_finite() {
        return None;
    }
    let origin = area.loc.to_f64();
    let (w, h) = (area.size.w as f64, area.size.h as f64);
    if w < 1. || h < 1. {
        return None;
    }
    if let Some(p) = relative {
        let p = p - origin;
        return Some(
            origin + Point::from(((p.x + x).clamp(0., w - 1.), (p.y + y).clamp(0., h - 1.))),
        );
    }
    ((0.0..w).contains(&x) && (0.0..h).contains(&y)).then(|| origin + Point::from((x, y)))
}

pub(crate) fn desktop_action(c: Control) -> bool {
    use shell::{devices::Action as DeviceAction, status::Item, WindowAction};
    use Control::*;
    matches!(
        c,
        Menu | Spaces
            | More
            | SystemMenu
            | SearchApps
            | Applications(_)
            | Categories
            | Group(_)
            | Launch(_)
            | Terminal
            | Editor
            | Help
            | RefreshApps
            | Clip
            | ClipMenu
            | Switch(_)
            | Page(_)
            | Raise(..)
            | Pin(..)
            | DrawerPage
            | Desktop
            | ExpandDock
            | Center
            | Preferences
            | SelectSection(_)
            | Readout
            | ToggleMode
            | Adjust(_)
            | Devices
            | RetryDevices
            | ImeMenu
            | SetIme(_)
            | Status(Item::Volume | Item::Clock | Item::Battery | Item::Network | Item::Bluetooth)
            | Month(_)
            | ThisMonth
            | Device(DeviceAction::Volume(_) | DeviceAction::Brightness(_) | DeviceAction::Mute)
            | Move(_)
            | Resize(..)
            | Maximize(_)
            | Minimize(_)
            | Close(_)
            | WindowMenu(_)
            | Window(WindowAction::Minimize | WindowAction::Maximize | WindowAction::Close)
            | Dismiss
            | Cancel
    )
}

// Clamp the client rectangle, reserving space above it for a server title.
fn move_origin(area: outputs::Area, rect: outputs::Area, title: i32, wanted: Pos) -> Pos {
    let max = area.loc + Pos::from((area.size.w - rect.size.w, area.size.h - rect.size.h));
    Pos::from((
        wanted.x.clamp(area.loc.x, max.x.max(area.loc.x)),
        wanted
            .y
            .clamp(area.loc.y + title, max.y.max(area.loc.y + title)),
    ))
}

impl App {
    pub(crate) fn remote_allowed(&self, c: Control, area: outputs::Area) -> bool {
        let inside = |v: &View| v.managed() && area.contains_rect(v.rect());
        if !desktop_action(c) {
            return false;
        }
        match c {
            Control::Resize(i, edge) => self
                .views
                .get(i)
                .is_some_and(|v| inside(v) && !v.folded() && v.allowed(edge) == Some(edge)),
            Control::Move(i)
            | Control::Maximize(i)
            | Control::Minimize(i)
            | Control::Close(i)
            | Control::WindowMenu(i) => self.views.get(i).is_some_and(inside),
            Control::Window(_) => self
                .views
                .iter()
                .any(|v| self.shell.window_target.as_ref() == Some(&v.surface) && inside(v)),
            Control::Raise(n, i) => {
                let stack = self.stack(n);
                stack
                    .get(i)
                    .or_else(|| self.minimized[n].get(i.saturating_sub(stack.len())))
                    .is_some_and(inside)
            }
            Control::Pin(n, i) => {
                let id = &self.shell.pins.0[n][i];
                let option = self.options.get(n, id);
                // No arbitrary pin command, picker, or external widget input.
                pins::drawer(id) || (!option.dockapp && option.command.is_empty())
            }
            _ => true,
        }
    }

    pub(crate) fn remote_drag(&mut self, area: outputs::Area, p: Pos) {
        let Some(d) = self.drag.as_mut() else { return };
        let Some(v) = self.views.iter_mut().find(|v| v.window == d.target) else {
            return;
        };
        if !area.contains(p) || !area.contains_rect(v.rect()) {
            return;
        }
        d.last_pointer = p;
        let delta = p - d.start;
        if delta.x.abs().max(delta.y.abs()) >= 4 {
            self.last_title = None;
        }
        let offset = v.window.geometry().loc;
        let title = if v.decorated() {
            shell::row_height()
        } else {
            0
        };
        if let Some(edge) = d.edge {
            if !v.folded() && v.allowed(edge) == Some(edge) {
                v.resize_shared(area, title, delta);
            }
        } else {
            let origin = move_origin(area, v.rect(), title, d.origin + offset + delta);
            v.relocate(origin - offset);
        }
        self.dirty = true;
    }

    // Remote presses never enter button(), which owns local approval and
    // placement gestures. A release belongs to the same path as its press.
    fn desktop_press(&mut self, p: Pos, button: u32, time: u32) -> bool {
        let control = self.control(p);
        if self.shell.launcher.is_some() {
            if button == LEFT {
                if let Some(Control::Launch(i)) = control {
                    self.launcher_activate(i);
                } else {
                    self.launcher_click(p, button);
                    self.shell.pressed = None;
                }
            }
            return true;
        }
        self.outside_drawer(control);
        let action = match (button, control) {
            (LEFT, Some(c)) => c,
            (RIGHT, None) if self.hit(p.to_f64()).is_none() => Control::Menu,
            // Only the mixer opens the system menu. Generic secondary()
            // may also change the pin layout, which is local-only.
            (RIGHT, Some(Control::Pin(pins::GLOBAL, i)))
                if self.shell.pins.0[pins::GLOBAL]
                    .get(i)
                    .is_some_and(|id| id == pins::CENTER) =>
            {
                Control::SystemMenu
            }
            (RIGHT, Some(Control::Clip)) => Control::ClipMenu,
            (RIGHT, Some(Control::Move(i))) => Control::WindowMenu(i),
            (_, Some(_)) => Control::Dismiss,
            _ => return false,
        };
        if !self.start_slider(action, p) {
            self.activate(action, p, time);
        }
        true
    }
}

impl App {
    pub fn release_remote(&mut self) {
        let Some(mut input) = self.cast.input.take() else {
            return;
        };
        input.super_tap = None;
        if self.cast.desktop.take().is_some() {
            self.shell.dismiss_menu();
            self.close_launcher(true);
            self.shell.drawer = None;
            self.shell.hover = None;
            self.shell.pressed = None;
            self.last_title = None;
            self.reset_reveal();
            self.scroll = Default::default();
            if self.drag.is_some() {
                input.buttons.remove(&LEFT);
                self.finish_drag(0);
            }
            self.dirty = true;
        }
        // Invalidate pending text-input replies before the local seat takes over.
        if input.used_ime {
            if let Some(surface) = self.text_input.focused_surface().cloned() {
                self.text_focus(None);
                self.text_focus(Some(&surface));
            }
        }
        // Local presses revoke the grant before entering Smithay. These sets
        // therefore never contain a key/button owned by the local user.
        for key in std::mem::take(&mut input.keys) {
            self.remote_key(&mut input, key, false, 0);
        }
        for button in input.buttons.iter().copied() {
            self.remote_button(button, false, 0);
        }
    }
    fn remote_key(&mut self, input: &mut Input, code: u32, down: bool, time: u32) {
        let keyboard = self.seat.get_keyboard().unwrap();
        let raw = code + 8;
        enum KeyAction {
            Launcher(smithay::input::keyboard::Keysym, bool),
            Menu,
            Window(Control),
            Toggle,
        }
        let mut action = None;
        let desktop = self.cast.desktop.is_some();
        let focus = keyboard.current_focus();
        let focused = self.views.last().is_some_and(|v| {
            !v.folded()
                && input.area.contains_rect(v.rect())
                && focus.as_ref().is_some_and(|f| f.0 == v.surface)
        });
        keyboard.input::<(), _>(
            self,
            raw.into(),
            if down {
                KeyState::Pressed
            } else {
                KeyState::Released
            },
            SERIAL_COUNTER.next_serial(),
            time,
            |app, mods, sym| {
                // Run only explicitly supported shortcuts, outside the keyboard lock.
                if !down && input.consumed.remove(&code) {
                    if desktop && input.super_tap == Some(code) {
                        input.super_tap = None;
                        action = Some(KeyAction::Toggle);
                    }
                    return FilterResult::Intercept(());
                }
                if desktop && down {
                    input.super_tap = None;
                    // The local seat owns approval, lock, stop and session shortcuts.
                    if mods.alt
                        && ((mods.shift && matches!(raw, 27 | 29 | 39 | 46 | 74))
                            || (mods.ctrl && raw == 9))
                    {
                        input.consumed.insert(code);
                        return FilterResult::Intercept(());
                    }
                    let plain = !mods.ctrl && !mods.alt && !mods.logo;
                    let idle = input.buttons.is_empty()
                        && input.shell_button.is_none()
                        && app.drag.is_none();
                    let overlay = app.shell.menu.is_some() || app.shell.launcher.is_some();
                    let super_key = matches!(code, 125 | 126);
                    if idle && super_key && input.keys.len() == 1 {
                        input.super_tap = Some(code);
                    } else if idle && plain && !sym.modified_sym().is_modifier_key() {
                        if app.shell.launcher.is_some() {
                            action = Some(KeyAction::Launcher(sym.modified_sym(), mods.shift));
                        } else if app.shell.menu.is_some() {
                            action = Some(KeyAction::Menu);
                        }
                    } else if idle
                        && !overlay
                        && focused
                        && mods.alt
                        && !mods.ctrl
                        && !mods.shift
                        && !mods.logo
                    {
                        let i = app.views.len() - 1;
                        action = match raw {
                            75 => Some(KeyAction::Window(Control::Minimize(i))),
                            76 => Some(KeyAction::Window(Control::Maximize(i))),
                            _ => None,
                        };
                    }
                    if super_key || mods.logo || overlay || action.is_some() || !focused {
                        input.consumed.insert(code);
                        return FilterResult::Intercept(());
                    }
                }
                if down && !mods.ctrl && !mods.logo && !mods.shift {
                    app.shell
                        .ime
                        .watch_mode_key(raw, mods.alt, sym.modified_sym());
                    if app.shell.ime.shortcut(raw, mods.alt, sym.modified_sym()) {
                        input.consumed.insert(code);
                        return FilterResult::Intercept(());
                    }
                }
                if !mods.ctrl
                    && !mods.alt
                    && !mods.logo
                    && !sym.modified_sym().is_modifier_key()
                    && app.text_key(
                        raw.into(),
                        if down {
                            KeyState::Pressed
                        } else {
                            KeyState::Released
                        },
                        time,
                        sym.modified_sym().raw(),
                        mods.shift,
                    )
                {
                    input.used_ime = true;
                    return FilterResult::Intercept(());
                }
                FilterResult::Forward
            },
        );
        match action {
            Some(KeyAction::Toggle) => {
                let p = self
                    .seat
                    .get_pointer()
                    .unwrap()
                    .current_location()
                    .to_i32_floor();
                if input.area.contains(p) {
                    self.toggle_launcher();
                }
            }
            Some(KeyAction::Launcher(sym, shift)) => self.launcher_key(raw, sym, shift),
            Some(KeyAction::Menu) => self.menu_key(raw, time),
            Some(KeyAction::Window(c)) => self.activate(c, input.area.loc, time),
            None => {}
        }
    }
    fn remote_button(&mut self, button: u32, down: bool, time: u32) {
        let ptr = self.seat.get_pointer().unwrap();
        ptr.button(
            self,
            &ButtonEvent {
                button,
                state: if down {
                    ButtonState::Pressed
                } else {
                    ButtonState::Released
                },
                time,
                serial: SERIAL_COUNTER.next_serial(),
            },
        );
        ptr.frame(self);
    }
    fn remote_event(&mut self, input: &mut Input, e: Sample, time: u32) {
        let ptr = self.seat.get_pointer().unwrap();
        let p = ptr.current_location();
        let area = input.area;
        let desktop = self.cast.desktop == Some(area);
        if !e.x.is_finite() || !e.y.is_finite() {
            return;
        }
        let target = |app: &mut Self, p: Point<f64, Logical>| {
            if !area.contains(p.to_i32_floor())
                || app.panel_hit(p.to_i32_floor(), &mut false).is_some()
            {
                return None;
            }
            app.hit(p)
                .filter(|(i, _, _)| area.contains_rect(app.views[*i].rect()))
        };
        match e.kind {
            1 | 2 => {
                let Some(to) = point(area, e.x, e.y, (e.kind == 1).then_some(p)) else {
                    return;
                };
                if desktop {
                    if self.drag.is_none() && input.shell_button.is_none() {
                        self.edge_motion(to, None, time);
                    }
                    self.motion(to, time);
                    self.dirty = true;
                    return;
                }
                let focus = target(self, to).map(|(_, s, o)| (s, o.to_f64()));
                ptr.motion(
                    self,
                    focus,
                    &MotionEvent {
                        location: to,
                        time,
                        serial: SERIAL_COUNTER.next_serial(),
                    },
                );
                ptr.frame(self);
                self.dirty = true;
            }
            3 if matches!(e.code, 0x110..=0x112) => {
                let down = e.x != 0.;
                if desktop {
                    input.super_tap = None;
                    if !down
                        && (input.shell_button == Some(e.code)
                            || (self.drag.is_some() && e.code == LEFT))
                    {
                        input.shell_button = None;
                        input.buttons.remove(&e.code);
                        let at = self.drag.as_ref().map_or(p, |d| d.last_pointer.to_f64());
                        if e.code == LEFT {
                            self.slide(at.to_i32_floor(), true);
                            self.finish_drag(time);
                        }
                        self.motion(at, time);
                        return;
                    }
                    if down {
                        if !area.contains(p.to_i32_floor())
                            || input.shell_button.is_some()
                            || self.drag.is_some()
                        {
                            return;
                        }
                        if input.buttons.is_empty()
                            && !ptr.is_grabbed()
                            && self.desktop_press(p.to_i32_floor(), e.code, time)
                        {
                            input.shell_button = Some(e.code);
                            return;
                        }
                    }
                }
                if down {
                    let Some((i, s, _)) = target(self, p) else {
                        return;
                    };
                    if ptr.current_focus() != Some(s) || !input.buttons.insert(e.code) {
                        return;
                    }
                    if !ptr.is_grabbed() {
                        self.focus(i);
                    }
                } else if !input.buttons.remove(&e.code) {
                    return;
                }
                self.remote_button(e.code, down, time);
            }
            4 if (1..=127).contains(&e.code) => {
                let down = e.x != 0.;
                if down {
                    let focus = self.seat.get_keyboard().unwrap().current_focus();
                    if (!desktop
                        && !self.views.last().is_some_and(|v| {
                            !v.folded()
                                && area.contains_rect(v.rect())
                                && focus.as_ref().is_some_and(|f| f.0 == v.surface)
                        }))
                        || !input.keys.insert(e.code)
                    {
                        return;
                    }
                } else if !input.keys.remove(&e.code) {
                    return;
                }
                self.remote_key(input, e.code, down, time);
            }
            5 | 6
                if e.x.abs() <= 12000.
                    && e.y.abs() <= 12000.
                    && ((desktop
                        && area.contains(p.to_i32_floor())
                        && (self.shell.menu.is_some()
                            || self.shell.launcher.is_some()
                            || matches!(
                                self.control(p.to_i32_floor()),
                                Some(Control::Clip | Control::Switch(_))
                            )))
                        || target(self, p)
                            .is_some_and(|(_, s, _)| ptr.current_focus() == Some(s))) =>
            {
                let deltas = [e.x, e.y].map(|v| (v != 0.).then_some(v));
                let discrete = e.kind == 6;
                self.scroll(
                    time,
                    if discrete {
                        AxisSource::Wheel
                    } else {
                        AxisSource::Continuous
                    },
                    if discrete {
                        deltas.map(|v| v.map(|n| n / 8.))
                    } else {
                        deltas
                    },
                    if discrete { deltas } else { [None; 2] },
                );
            }
            _ => {}
        }
    }
    pub fn pump_remote(&mut self, time: u32) {
        if self.cast.request.is_some() && cancelled() {
            self.stop_cast("revoked");
            return;
        }
        if self
            .cast
            .request
            .as_ref()
            .is_some_and(|r| r.revoked.load(Ordering::Acquire))
        {
            self.stop_cast("revoked");
            return;
        }
        let Some(mut input) = self.cast.input.take() else {
            return;
        };
        let mut events = [Sample::default(); 64];
        // The adapter writes at most the supplied capacity and retains no buffer.
        let count = unsafe {
            ls_eis_read(
                input.server.as_ptr(),
                events.as_mut_ptr(),
                events.len() as i32,
            )
        };
        if count < 0
            || !self.cast.active
            || !self.areas.contains(&input.area)
            || self.lock.active
            || self.lock.requested
            || self.lock.sleeping
            || self.cast.paused
            || self.shell.reboot_reply.is_some()
            || self.placement.drag.is_some()
            || self.shell.gesture.is_some()
            || (self.cast.desktop.is_none()
                && (self.shell.menu.is_some()
                    || self.shell.launcher.is_some()
                    || self.drag.is_some()))
            || self.picker.is_some()
        {
            self.cast.input = Some(input);
            self.stop_cast("input disconnected");
            return;
        }
        if !input.started
            && self.seat.get_keyboard().unwrap().pressed_keys().is_empty()
            && !self.seat.get_pointer().unwrap().is_grabbed()
        {
            input.started = true;
        }
        if input.started {
            for e in events.into_iter().take(count as usize) {
                if !self
                    .cast
                    .request
                    .as_ref()
                    .is_some_and(|r| r.control && !r.revoked.load(Ordering::Acquire))
                {
                    break;
                }
                self.remote_event(&mut input, e, time);
                if self.lock.active || self.lock.requested || self.lock.sleeping || self.cast.paused
                {
                    self.cast.input = Some(input);
                    self.stop_cast("lock");
                    return;
                }
            }
        }
        self.cast.input = Some(input);
    }
}

#[test]
fn remote_coordinates_are_local_to_selected_logical_output() {
    let a = outputs::Area::new((1280, 20).into(), (800, 600).into());
    assert_eq!(point(a, 0., 0., None), Some((1280., 20.).into()));
    assert_eq!(point(a, 799.5, 599., None), Some((2079.5, 619.).into()));
    for x in [-1., 800., f64::NAN, f64::INFINITY] {
        assert!(point(a, x, 0., None).is_none());
    }
    assert_eq!(
        point(a, 900., -30., Some((1400., 40.).into())),
        Some((2079., 20.).into())
    );
}

fn preview_stop() -> Option<std::path::PathBuf> {
    if std::env::var("LATERSTEP_RDP_PREVIEW").as_deref() != Ok("1") {
        return None;
    }
    let dir = std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    if Some(dir.as_os_str()) != std::env::var_os("HOME").as_deref() {
        return None;
    }
    Some(dir.join("rdp-stop"))
}

pub fn cancelled() -> bool {
    preview_stop().is_some_and(|p| p.try_exists().unwrap_or(true))
}

pub fn cancel_wait() {
    if let Some(path) = preview_stop() {
        let _ = std::fs::File::create_new(path);
    }
}

#[test]
fn desktop_control_never_grants_session_actions() {
    use Control::*;
    for a in [
        power::Action::Suspend,
        power::Action::Logout,
        power::Action::Reboot,
        power::Action::PowerOff,
    ] {
        assert!(!desktop_action(AskPower(a)));
        assert!(!desktop_action(ConfirmPower(a)));
    }
    for c in [
        LockScreen,
        PowerMenu,
        StopCast,
        EditPin,
        AddLogin,
        Unpin,
        TrayRun(1, 2),
    ] {
        assert!(!desktop_action(c), "{c:?}");
    }
    #[cfg(feature = "remote-session")]
    for c in [RemoteGrant(true), RemoteGrant(false), RemoteHide] {
        assert!(!desktop_action(c));
    }
    for c in [
        Menu,
        SearchApps,
        Applications(0),
        Launch(1),
        Pin(0, 0),
        Clip,
        Raise(0, 1),
        Center,
        SystemMenu,
        Move(0),
        Resize(0, resize::Edge::BottomRight),
        Maximize(0),
        Minimize(0),
        Close(0),
        Window(shell::WindowAction::Close),
    ] {
        assert!(desktop_action(c), "{c:?}");
    }
}

#[test]
fn remote_drag_keeps_title_and_window_in_selected_output() {
    let area = outputs::Area::new((-800, 40).into(), (800, 600).into());
    let r = outputs::Area::new((-640, 100).into(), (300, 200).into());
    assert_eq!(
        move_origin(area, r, 30, (-900, 10).into()),
        (-800, 70).into()
    );
    assert_eq!(
        move_origin(area, r, 0, (20, 900).into()),
        (-300, 440).into()
    );
    assert_eq!(move_origin(area, r, 30, r.loc), r.loc);
}
