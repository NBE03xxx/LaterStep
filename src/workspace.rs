use super::*;
use smithay::backend::input::{KeyState, Keycode};

pub const COUNT: usize = 9;
pub fn count() -> usize {
    appearance::desktop().count
}
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Action {
    Switch(usize),
    Send(usize),
    Output(bool),
    Cycle,
    Preview(bool),
    Maximize,
    WindowMenu,
    Panels,
    Desktop,
    KeepCopy,
    ClearCopy,
    Minimize,
    Restore,
    Close,
}

fn shortcut(key: u32, shift: bool) -> Option<Action> {
    // Winit Linux keycodes are evdev codes with the XKB offset of 8.
    match key {
        10..=18 if key - 10 < count() as u32 => {
            let n = (key - 10) as usize;
            Some(if shift {
                Action::Send(n)
            } else {
                Action::Switch(n)
            })
        }
        113 | 114 if shift => Some(Action::Output(key == 114)),
        65 if shift => Some(Action::Panels),
        65 => Some(Action::WindowMenu),
        76 => Some(Action::Maximize),
        75 => Some(Action::Minimize),
        71 => Some(Action::Restore),
        23 => Some(Action::Preview(shift)),
        44 if shift => Some(Action::Cycle),
        70 if !shift => Some(Action::Close),
        24 if shift => Some(Action::Close),
        _ => None,
    }
}

impl App {
    pub fn key(&mut self, key: Keycode, state: KeyState, time: u32) {
        if state == KeyState::Pressed {
            #[cfg(feature = "remote-preview")]
            if self.cast.input.is_some() {
                self.stop_cast("local keyboard");
            }
            self.text_input.cancel_read();
        }
        let keyboard = self.seat.get_keyboard().unwrap();
        let was_ctrl = self.drag.is_some() && keyboard.modifier_state().ctrl;
        let mut toggle = false;
        let mut launcher_key = None;
        let mut menu_key = None;
        let mut desktop_menu = false;
        let alone = state == KeyState::Pressed
            && matches!(key.raw(), 133 | 134)
            && keyboard.pressed_keys().is_empty();
        #[cfg(feature = "remote-session")]
        let mut listen = false;
        let mut stop = false;
        let action = keyboard.input(
            self,
            key,
            state,
            SERIAL_COUNTER.next_serial(),
            time,
            |app, mods, symbol| {
                if state == KeyState::Pressed
                    && symbol.modified_sym() != smithay::input::keyboard::Keysym::Henkan
                {
                    app.text_input.cancel_copy();
                }
                if !app.lock.active
                    && (app.lock.failed || app.power.failed.is_some())
                    && state == KeyState::Pressed
                    && key.raw() == 9
                {
                    app.power.failed = None;
                    app.lock.failed = false;
                    app.dirty = true;
                    app.consumed.insert(key);
                    return FilterResult::Intercept(None);
                }
                if app.picker.is_some()
                    && state == KeyState::Pressed
                    && !(mods.alt && mods.shift && !mods.ctrl && !mods.logo && key.raw() == 46)
                {
                    if key.raw() == 9 {
                        app.picker = None;
                        app.dirty = true;
                    }
                    app.consumed.insert(key);
                    return FilterResult::Intercept(None);
                }
                let sym = symbol.modified_sym();
                if state == KeyState::Pressed {
                    app.shell.super_tap = None;
                    if alone
                        && !app.lock.active
                        && !app.lock.sleeping
                        && matches!(
                            sym,
                            smithay::input::keyboard::Keysym::Super_L
                                | smithay::input::keyboard::Keysym::Super_R
                        )
                    {
                        app.shell.super_tap = Some(key.raw());
                    }
                } else if app.shell.super_tap == Some(key.raw()) {
                    app.shell.super_tap = None;
                    toggle = true;
                }
                if state == KeyState::Released && app.consumed.remove(&key) {
                    return FilterResult::Intercept(None);
                }
                // VT switching is handled by the KMS backend. Do not submit
                // credentials before logind has announced return from sleep.
                if app.lock.sleeping && state == KeyState::Pressed {
                    app.consumed.insert(key);
                    return FilterResult::Intercept(None);
                }
                if state == KeyState::Pressed
                    && mods.alt
                    && mods.shift
                    && !mods.ctrl
                    && !mods.logo
                    && key.raw() == 46
                {
                    app.lock.requested = true;
                    app.consumed.insert(key);
                    return FilterResult::Intercept(None);
                }
                if app.lock.active {
                    if app.lock.input_blocked() {
                        if state == KeyState::Pressed {
                            app.consumed.insert(key);
                        }
                        return FilterResult::Intercept(None);
                    }
                    return FilterResult::Forward;
                }
                #[cfg(feature = "remote-session")]
                if app.cast.allow_session
                    && state == KeyState::Pressed
                    && mods.alt
                    && mods.shift
                    && !mods.ctrl
                    && !mods.logo
                {
                    if key.raw() == 74 && !app.cast.asking() && !app.cast.active {
                        listen = true;
                    } else if key.raw() == 39 && app.cast.session.is_some() {
                        stop = true;
                    }
                    if listen || stop {
                        app.consumed.insert(key);
                        return FilterResult::Intercept(None);
                    }
                }
                if state == KeyState::Pressed
                    && !mods.shift
                    && !mods.ctrl
                    && !mods.logo
                    && app.shell.menu.is_none()
                    && !app.cast.asking()
                    && app.switching.is_none()
                {
                    app.shell.ime.watch_mode_key(key.raw(), mods.alt, sym);
                }
                if app.shell.launcher.is_some() && !app.cast.asking() {
                    if state == KeyState::Pressed
                        && mods.logo
                        && !mods.ctrl
                        && !mods.alt
                        && !mods.shift
                    {
                        if let Some(a) = app.preferences.input.shortcut(key.raw()) {
                            app.consumed.insert(key);
                            return FilterResult::Intercept(Some(a));
                        }
                    }
                    if state == KeyState::Pressed {
                        if !mods.ctrl && !mods.alt && !mods.logo && !sym.is_modifier_key() {
                            launcher_key = Some((key.raw(), sym, mods.shift));
                        }
                        app.consumed.insert(key);
                    }
                    return FilterResult::Intercept(None);
                }
                if state == KeyState::Pressed
                    && !mods.shift
                    && !mods.ctrl
                    && !mods.logo
                    && app.shell.menu.is_none()
                    && app.switching.is_none()
                    && !app.cast.asking()
                    && app
                        .shell
                        .ime
                        .shortcut(key.raw(), mods.alt, symbol.modified_sym())
                {
                    app.consumed.insert(key);
                    return FilterResult::Intercept(None);
                }
                if app.switching.is_some()
                    && state == KeyState::Pressed
                    && !matches!(key.raw(), 23 | 50 | 62 | 64 | 108)
                {
                    app.switching = None;
                    app.dirty = true;
                    if key.raw() == 9 {
                        app.consumed.insert(key);
                        return FilterResult::Intercept(None);
                    }
                }
                if state == KeyState::Pressed
                    && !mods.alt
                    && !mods.ctrl
                    && !mods.logo
                    && !app.cast.asking()
                    && ((!mods.shift && app.media_key(key.raw())) || app.volume_key(key.raw()))
                {
                    app.consumed.insert(key);
                    return FilterResult::Intercept(None);
                }
                if state == KeyState::Pressed
                    && app.shell.menu.is_some()
                    && !app.cast.asking()
                    && !mods.alt
                    && !mods.ctrl
                    && !mods.logo
                    && !mods.shift
                    && (matches!(key.raw(), 9 | 36 | 104 | 110 | 111 | 113..=116)
                        || key.raw() == 71 && app.shell.app_page.is_some())
                {
                    menu_key = Some(key.raw());
                    app.consumed.insert(key);
                    return FilterResult::Intercept(None);
                }
                if state == KeyState::Pressed && (app.cast.asking() || app.cast.active) {
                    let combo = mods.alt && mods.shift && !mods.ctrl && !mods.logo;
                    if combo && key.raw() == 39 || app.cast.asking() && key.raw() == 9 {
                        stop = true;
                    } else if app.cast.asking()
                        && combo
                        && (key.raw() == 29
                            || key.raw() == 27
                                && app.cast.request.as_ref().is_some_and(|r| r.devices != 0))
                    {
                        if let Some(r) = &mut app.cast.request {
                            r.control = key.raw() == 27;
                        }
                        app.cast.active = true;
                        app.dirty = true;
                    } else {
                        return FilterResult::Forward;
                    }
                    app.consumed.insert(key);
                    return FilterResult::Intercept(None);
                }
                if state == KeyState::Pressed
                    && key.raw() == 9
                    && (app.placement.editing || app.placement.drag.is_some())
                {
                    if app.placement.drag.is_some() {
                        app.shell.pressed = Some(LEFT)
                    }
                    app.placement = Default::default();
                    app.consumed.insert(key);
                    app.dirty = true;
                    return FilterResult::Intercept(None);
                }
                if state == KeyState::Pressed
                    && key.raw() == 9
                    && app.shell.gesture.is_none()
                    && app.shell.menu.is_none()
                    && app.shell.drawer.is_none()
                    && (app.reveal.shown.is_some() || app.reveal.all)
                {
                    app.reset_reveal();
                    app.consumed.insert(key);
                    return FilterResult::Intercept(None);
                }
                if state == KeyState::Pressed
                    && key.raw() == 9
                    && (app.shell.dismiss_menu()
                        || app.shell.gesture.is_some()
                        || app.shell.drawer.take().is_some())
                {
                    if app.shell.gesture.take().is_some() {
                        app.shell.pressed = Some(LEFT);
                    }
                    app.consumed.insert(key);
                    app.dirty = true;
                    return FilterResult::Intercept(None);
                }
                if state == KeyState::Pressed
                    && mods.logo
                    && mods.shift
                    && !mods.alt
                    && !mods.ctrl
                    && matches!(key.raw(), 53 | 54)
                {
                    app.consumed.insert(key);
                    return FilterResult::Intercept(Some(if key.raw() == 54 {
                        Action::KeepCopy
                    } else {
                        Action::ClearCopy
                    }));
                }
                if state == KeyState::Pressed && mods.logo && !mods.alt && !mods.ctrl && !mods.shift
                {
                    if let Some(a) = app.preferences.input.shortcut(key.raw()) {
                        app.consumed.insert(key);
                        return FilterResult::Intercept(Some(a));
                    }
                }
                if state == KeyState::Pressed
                    && mods.logo
                    && !mods.ctrl
                    && !mods.alt
                    && !mods.shift
                    && key.raw() == 76
                    && !app.lock.requested
                    && !app.cast.asking()
                {
                    desktop_menu = true;
                    app.consumed.insert(key);
                    return FilterResult::Intercept(None);
                }
                if state == KeyState::Pressed && mods.alt && !mods.ctrl && !mods.logo {
                    if let Some(a) = shortcut(key.raw(), mods.shift) {
                        app.consumed.insert(key);
                        return FilterResult::Intercept(Some(a));
                    }
                }
                if state == KeyState::Pressed
                    && !mods.ctrl
                    && !mods.alt
                    && !mods.logo
                    && !mods.shift
                    && symbol.modified_sym() == smithay::input::keyboard::Keysym::Henkan
                    && app.try_reconvert()
                {
                    app.consumed.insert(key);
                    return FilterResult::Intercept(None);
                }
                if state == KeyState::Pressed
                    && mods.ctrl
                    && !mods.alt
                    && !mods.logo
                    && !mods.shift
                    && symbol.modified_sym() == smithay::input::keyboard::Keysym::c
                    && app.shell.ime.can_reconvert()
                {
                    app.text_input.expect_copy();
                }
                if !mods.ctrl
                    && !mods.alt
                    && !mods.logo
                    && !symbol.modified_sym().is_modifier_key()
                    && app.text_key(key, state, time, symbol.modified_sym().raw(), mods.shift)
                {
                    return FilterResult::Intercept(None);
                }
                FilterResult::Forward
            },
        );
        #[cfg(feature = "remote-session")]
        if listen {
            self.start_session_rdp();
            return;
        }
        if stop {
            self.stop_cast("requested");
            return;
        }
        // A stationary pointer can switch layouts without another motion event.
        if let Some(d) = &mut self.drag {
            if was_ctrl != keyboard.modifier_state().ctrl {
                d.selector = Default::default();
                let p = d.last_pointer;
                let preview = self.preview_snap(p);
                self.drag.as_mut().unwrap().preview = preview;
                self.dirty = true;
            }
        }
        if desktop_menu {
            let ptr = self.seat.get_pointer().unwrap();
            if !ptr.is_grabbed()
                && !keyboard.is_grabbed()
                && self.drag.is_none()
                && self.placement.drag.is_none()
                && self.shell.gesture.is_none()
                && self.shell.reboot_reply.is_none()
            {
                if self.shell.dismiss_menu() {
                    self.dirty = true;
                } else {
                    self.activate(
                        shell::Control::Menu,
                        ptr.current_location().to_i32_floor(),
                        time,
                    );
                    self.menu_key(110, time);
                }
            }
            return;
        }
        if let Some(key) = menu_key {
            self.menu_key(key, time);
            return;
        }
        if toggle && !self.lock.active {
            self.toggle_launcher();
            return;
        }
        if let Some((key, sym, shift)) = launcher_key {
            self.launcher_key(key, sym, shift);
            return;
        }
        // Focus changes must run after KeyboardHandle::input releases its lock.
        if state == KeyState::Released
            && matches!(key.raw(), 64 | 108)
            && !keyboard.modifier_state().alt
        {
            if let Some(target) = self.switching.take() {
                self.dirty = true;
                if let Some(i) = self.views.iter().position(|v| v.surface == target) {
                    self.focus(i);
                    self.motion(self.seat.get_pointer().unwrap().current_location(), time);
                }
            }
        }
        if let Some(Some(a)) = action {
            self.close_launcher(true);
            self.perform(a, time)
        }
    }
    pub fn perform(&mut self, a: Action, time: u32) {
        if self.popup_grab.is_some() {
            self.cleanup_popups(time, true);
        }
        let ptr = self.seat.get_pointer().unwrap();
        if self.drag.is_some()
            || self.shell.gesture.is_some()
            || self.placement.drag.is_some()
            || ptr.is_grabbed()
        {
            return;
        }
        match a {
            Action::KeepCopy => self.keep_copy(),
            Action::ClearCopy => {
                self.clear_copy();
                self.clipboard_notice("保持を解除しました");
            }
            Action::Desktop => self.toggle_desktop(),
            Action::Panels => {
                let show = !self.reveal.all;
                self.reset_reveal();
                self.reveal.all = show;
                self.dirty = true;
            }
            Action::WindowMenu => {
                if let Some((i, v)) = self.views.iter().enumerate().next_back() {
                    let rect = v.rect();
                    let p = rect.loc + Pos::from((12, 0));
                    let anchor = if self.areas.iter().any(|a| a.contains(p)) {
                        p
                    } else {
                        ptr.current_location().to_i32_floor()
                    };
                    self.window_menu(i, anchor);
                }
            }
            Action::Maximize => {
                if let Some(i) = self.views.len().checked_sub(1) {
                    self.toggle_maximize(i)
                }
            }
            Action::Minimize => {
                if let Some(v) = self.views.last() {
                    self.minimize_window(&v.surface.clone())
                }
            }
            Action::Restore => {
                if let Some(i) = self.minimized[self.workspace].len().checked_sub(1) {
                    self.unminimize(self.workspace, i)
                }
            }
            Action::Close => {
                if let Some(v) = self.views.last() {
                    v.close()
                }
                return;
            }
            Action::Output(right) => self.adjacent_output(right),
            Action::Preview(reverse) => {
                let n = self.views.len();
                if n < 2 || self.cast.asking() {
                    return;
                }
                self.shell.dismiss_menu();
                let i = self
                    .views
                    .iter()
                    .position(|v| Some(&v.surface) == self.switching.as_ref())
                    .unwrap_or(n - 1);
                let next = if reverse {
                    (i + 1) % n
                } else {
                    (i + n - 1) % n
                };
                self.switching = Some(self.views[next].surface.clone());
                self.dirty = true;
                return;
            }
            Action::Cycle => {
                if self.views.len() < 2 {
                    return;
                }
                self.focus(0);
            }
            Action::Switch(n) | Action::Send(n) => {
                if n >= count() || n == self.workspace {
                    return;
                }
                if let Some(v) = self.views.last() {
                    if v.window.set_activated(false) {
                        v.configure();
                    }
                }
                if matches!(a, Action::Send(_)) {
                    if let Some(mut v) = self.views.pop() {
                        v.sticky = false;
                        self.parked[n].push(v)
                    }
                } else {
                    self.shell.dismiss_menu();
                    // Keep desktop-show batches local. Individually minimized
                    // sticky windows can be restored on the destination workspace.
                    let mut hidden = std::mem::take(&mut self.minimized[n]);
                    hidden.extend(
                        self.minimized[self.workspace]
                            .extract_if(.., |v| v.sticky && !v.desktop_hidden),
                    );
                    self.minimized[n] = hidden;
                    let mut next = std::mem::take(&mut self.parked[n]);
                    next.extend(self.views.extract_if(.., |v| v.sticky));
                    std::mem::swap(&mut next, &mut self.views);
                    self.parked[self.workspace] = next;
                    self.shell.drawer = None;
                    self.workspace = n;
                    self.reflow_maximized();
                }
                self.restore_focus();
            }
        }
        self.motion(ptr.current_location(), time);
    }
    pub fn restore_focus(&mut self) {
        self.switching = None;
        if self.lock.active {
            return;
        }
        self.reset_reveal();
        self.dirty = true;
        if self.views.is_empty() {
            self.seat
                .get_keyboard()
                .unwrap()
                .set_focus(self, None, SERIAL_COUNTER.next_serial());
        } else {
            self.focus(self.views.len() - 1);
        }
    }
}

#[test]
fn bindings() {
    for n in 0..count() {
        assert_eq!(shortcut(10 + n as u32, false), Some(Action::Switch(n)));
        assert_eq!(shortcut(10 + n as u32, true), Some(Action::Send(n)));
    }
    assert_eq!(shortcut(65, false), Some(Action::WindowMenu));
    assert_eq!(shortcut(65, true), Some(Action::Panels));
    assert_eq!(shortcut(14, false), None);
    assert_eq!(shortcut(70, true), None);
    assert_eq!(shortcut(70, false), Some(Action::Close));
    assert_eq!(shortcut(24, true), Some(Action::Close));
}
