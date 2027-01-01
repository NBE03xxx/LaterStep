//! Opt-in remote input. Each approved session owns a distinct EIS context.
use super::*;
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
    started: bool,
    used_ime: bool,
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

impl App {
    pub fn release_remote(&mut self) {
        let Some(mut input) = self.cast.input.take() else {
            return;
        };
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
                // Never enter LaterStep's local shortcuts, confirmation or power menu.
                if down && !mods.ctrl && !mods.logo && !mods.shift {
                    app.shell
                        .ime
                        .watch_mode_key(raw, mods.alt, sym.modified_sym());
                    if app.shell.ime.shortcut(raw, mods.alt, sym.modified_sym()) {
                        input.consumed.insert(code);
                        return FilterResult::Intercept(());
                    }
                }
                if !down && input.consumed.remove(&code) {
                    return FilterResult::Intercept(());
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
                    if !self.views.last().is_some_and(|v| {
                        !v.folded()
                            && area.contains_rect(v.rect())
                            && focus.as_ref().is_some_and(|f| f.0 == v.surface)
                    }) || !input.keys.insert(e.code)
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
                    && target(self, p).is_some_and(|(_, s, _)| ptr.current_focus() == Some(s)) =>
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
            || self.lock.active
            || self.lock.requested
            || self.lock.sleeping
            || self.cast.paused
            || self.shell.menu.is_some()
            || self.shell.launcher.is_some()
            || self.drag.is_some()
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
