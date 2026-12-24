//! Wayland text-input-v3 to the private IBus helper. No public IME keyboard grab.
use super::*;
use smithay::{
    backend::input::{KeyState, Keycode},
    reexports::{
        wayland_protocols::wp::text_input::zv3::server::{
            zwp_text_input_manager_v3::{self as manager, ZwpTextInputManagerV3 as Manager},
            zwp_text_input_v3::{self as input, ZwpTextInputV3 as Input},
        },
        wayland_server::{DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum},
    },
};
use std::collections::VecDeque;

#[derive(Default)]
struct Field {
    enabled: bool,
    protected: bool,
    surrounding: Option<(String, i32, i32)>,
    caret: Option<(i32, i32, i32, i32)>,
}
struct Entry {
    input: Input,
    serial: u32,
    field: Field,
    restart: bool,
}
#[derive(Default)]
pub struct Bridge {
    focus: Option<WlSurface>,
    entries: Vec<Entry>,
    active: Option<Input>,
    preediting: bool,
    copy_requested: Option<std::time::Instant>,
    fresh_copy: Option<(std::time::Instant, String)>,
    primary_mime: Option<String>,
    read_generation: u64,
    epoch: u64,
    context: Option<Context>,
    keys: VecDeque<(Keycode, KeyState, u32)>,
}
impl Bridge {
    pub fn focused_surface(&self) -> Option<&WlSurface> {
        self.focus.as_ref().filter(|_| self.active.is_some())
    }
    pub fn cancel_read(&mut self) {
        self.read_generation = self.read_generation.wrapping_add(1);
    }
    pub fn cancel_copy(&mut self) {
        self.copy_requested = None;
        self.fresh_copy = None;
    }
    pub fn expect_copy(&mut self) {
        if self.needs_selection() {
            self.copy_requested = Some(std::time::Instant::now());
        }
    }
    pub fn copied(&mut self, app: &str, types: &[String]) {
        self.cancel_read();
        self.fresh_copy = None;
        let Some(start) = self.copy_requested.take() else {
            return;
        };
        if start.elapsed() < std::time::Duration::from_secs(1) && self.needs_selection() {
            if let Some(mime) =
                clipboard::eligible(app, types).filter(|s| s.starts_with("text/plain"))
            {
                self.fresh_copy = Some((start, mime));
            }
        }
    }
    pub fn primary_offer(&mut self, app: &str, types: &[String]) {
        self.cancel_read();
        #[cfg(feature = "smoke-test")]
        if std::env::var_os("LATERSTEP_RECONVERT_TEST").is_some() {
            println!(
                "PRIMARY offered={} active={}",
                !types.is_empty(),
                self.active.is_some()
            );
        }
        self.primary_mime = if self.active.is_some() {
            clipboard::eligible(app, types).filter(|s| s.starts_with("text/plain"))
        } else {
            None
        };
    }
    fn needs_selection(&self) -> bool {
        self.active.is_some()
            && !self.preediting
            && self.keys.is_empty()
            && self.context.as_ref().is_none_or(|c| c.cursor == c.anchor)
    }

    #[cfg(feature = "smoke-test")]
    pub fn selection_state(&self) -> &'static str {
        match &self.context {
            None => "unknown",
            Some(c) if c.offsets.len() == 1 => "empty",
            Some(c) if c.cursor == c.anchor => "caret",
            Some(_) => "selection",
        }
    }
    #[cfg(feature = "smoke-test")]
    pub fn enabled(&self) -> bool {
        self.active.is_some()
    }
}
fn protected(hint: WEnum<input::ContentHint>, purpose: WEnum<input::ContentPurpose>) -> bool {
    let private = input::ContentHint::HiddenText | input::ContentHint::SensitiveData;
    !matches!(hint, WEnum::Value(h) if !h.intersects(private))
        || matches!(
            purpose,
            WEnum::Unknown(_)
                | WEnum::Value(input::ContentPurpose::Password | input::ContentPurpose::Pin)
        )
}
// Wayland offsets are UTF-8 bytes. IBus counts Unicode characters.
fn surrounding(text: &str, cursor: i32, anchor: i32) -> Option<String> {
    if text.len() > 4000 || text.contains('\0') {
        return None;
    }
    let cursor = text.get(..usize::try_from(cursor).ok()?)?.chars().count();
    let anchor = text.get(..usize::try_from(anchor).ok()?)?.chars().count();
    Some(format!(
        "around {cursor} {anchor} {}",
        gio::glib::base64_encode(text.as_bytes())
    ))
}
// Retain byte boundaries only. A delete must match the surrounding-text
// revision supplied to IBus, and must be contiguous with the selection.
struct Context {
    serial: u32,
    offsets: Vec<u32>,
    cursor: usize,
    anchor: usize,
}
impl Context {
    fn new(serial: u32, text: &str, cursor: i32, anchor: i32) -> Option<Self> {
        let offsets: Vec<_> = text
            .char_indices()
            .map(|(n, _)| n as u32)
            .chain([text.len() as u32])
            .collect();
        Some(Self {
            serial,
            cursor: offsets.binary_search(&(cursor as u32)).ok()?,
            anchor: offsets.binary_search(&(anchor as u32)).ok()?,
            offsets,
        })
    }
    fn delete(&self, serial: u32, delta: i32, count: usize) -> Option<(u32, u32)> {
        if serial != self.serial || count == 0 {
            return None;
        }
        let start = self.cursor.checked_add_signed(delta as isize)?;
        let end = start.checked_add(count)?;
        let left = self.cursor.min(self.anchor);
        let right = self.cursor.max(self.anchor);
        if start > left || end < right {
            return None;
        }
        Some((
            self.offsets[left] - self.offsets[start],
            self.offsets.get(end)? - self.offsets[right],
        ))
    }
}

fn selection_command(data: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(data).ok()?;
    if text.is_empty() || text.len() > 4000 || text.chars().any(char::is_control) {
        return None;
    }
    Some(format!("reconvert {}", gio::glib::base64_encode(data)))
}

fn owns(input: &Input, surface: &WlSurface) -> bool {
    input.id().same_client_as(&surface.id())
}
impl App {
    // GTK 3 can report a collapsed cursor even with selected text. Only ask
    // the focused client on explicit Henkan. A fresh Ctrl+C in the same
    // field can substitute for PRIMARY on clients that omit both signals.
    pub fn try_reconvert(&mut self) -> bool {
        use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
        use smithay::wayland::selection::primary_selection::request_primary_client_selection;
        use std::{
            io::{ErrorKind, Read},
            os::unix::net::UnixStream,
            time::{Duration, Instant},
        };
        let b = &mut self.text_input;
        let copied = b
            .fresh_copy
            .take()
            .filter(|(t, _)| t.elapsed() < Duration::from_secs(5));
        b.copy_requested = None;
        #[cfg(feature = "smoke-test")]
        if std::env::var_os("LATERSTEP_RECONVERT_TEST").is_some() {
            println!(
                "PRIMARY text={} eligible={} mode={}",
                b.primary_mime.is_some(),
                b.needs_selection(),
                self.shell.ime.can_reconvert()
            );
        }

        if self.lock.active
            || !b.needs_selection()
            || !self.shell.ime.can_reconvert()
            || (copied.is_none() && b.primary_mime.is_none())
        {
            return false;
        }
        let Ok((mut reader, writer)) = UnixStream::pair() else {
            return false;
        };
        if reader.set_nonblocking(true).is_err() {
            return false;
        }
        let sent = if let Some((_, mime)) = copied {
            #[cfg(feature = "smoke-test")]
            println!("Reconversion using explicit copy");
            smithay::wayland::selection::data_device::request_data_device_client_selection(
                &self.seat,
                mime,
                writer.into(),
            )
            .is_ok()
        } else if let Some(mime) = &b.primary_mime {
            request_primary_client_selection(&self.seat, mime.clone(), writer.into()).is_ok()
        } else {
            return false;
        };
        if !sent {
            return false;
        }
        let generation = b.read_generation;
        let deadline = Instant::now() + Duration::from_millis(300);
        let tick = Duration::from_millis(5);
        let mut data = Vec::new();
        self.x11
            .handle
            .insert_source(Timer::from_duration(tick), move |_, _, app| {
                let b = &mut app.text_input;
                if app.lock.active
                    || !app.shell.ime.can_reconvert()
                    || generation != b.read_generation
                    || !b.needs_selection()
                    || Instant::now() >= deadline
                {
                    return TimeoutAction::Drop;
                }
                match (&mut reader)
                    .take(4001 - data.len() as u64)
                    .read_to_end(&mut data)
                {
                    Err(e) if e.kind() == ErrorKind::WouldBlock => {
                        return TimeoutAction::ToDuration(tick)
                    }
                    Ok(_) => {
                        if let Some(command) = selection_command(&data) {
                            b.context = None;
                            #[cfg(feature = "smoke-test")]
                            println!("Selection reconversion requested");
                            app.shell.ime.command(command);
                        }
                    }
                    _ => {}
                }
                TimeoutAction::Drop
            })
            .is_ok()
    }
    fn end_input(&mut self) {
        let b = &mut self.text_input;
        if b.active.take().is_some() {
            b.epoch = b.epoch.wrapping_add(1);
            b.keys.clear();
            b.cancel_read();
            b.cancel_copy();
            b.primary_mime = None;
            b.preediting = false;
            b.context = None;
            self.shell.ime.command("end".into());
            self.shell.ime.reset_focus();
            self.dirty = true;
        }
    }
    pub fn text_focus(&mut self, surface: Option<&WlSurface>) {
        if self.text_input.focus.as_ref() == surface {
            return;
        }
        self.end_input();
        let b = &mut self.text_input;
        for e in &mut b.entries {
            if let Some(old) = b
                .focus
                .as_ref()
                .filter(|s| s.is_alive() && owns(&e.input, s))
            {
                e.input.leave(old);
            }
            e.field = Field::default();
            e.restart = false;
            if let Some(new) = surface.filter(|s| owns(&e.input, s)) {
                e.input.enter(new)
            }
        }
        b.focus = surface.cloned();
    }
    fn apply_input(&mut self, id: &Input) {
        let b = &mut self.text_input;
        let e = b.entries.iter_mut().find(|e| &e.input == id).unwrap();
        let restart = std::mem::take(&mut e.restart);
        let around = e.field.surrounding.take();
        if !e.field.enabled || e.field.protected || self.lock.active {
            if b.active.as_ref() == Some(id) {
                self.end_input()
            }
            return;
        }
        let serial = e.serial;
        let caret = e.field.caret;
        if restart || b.active.as_ref() != Some(id) {
            self.end_input();
            let b = &mut self.text_input;
            b.epoch = b.epoch.wrapping_add(1);
            if !self.shell.ime.command(format!("begin {}", b.epoch)) {
                return;
            }
            b.active = Some(id.clone());
        }
        if let Some((text, cursor, anchor)) = around {
            self.text_input.cancel_read();
            self.text_input.context = None;
            if let Some(command) = surrounding(&text, cursor, anchor) {
                if self.shell.ime.command(format!("{command} {serial}")) {
                    self.text_input.context = Context::new(serial, &text, cursor, anchor);
                }
            }
        }
        if let Some((x, y, w, h)) = caret {
            self.shell.ime.command(format!("rect {x} {y} {w} {h}"));
        }
    }
    pub fn text_key(
        &mut self,
        key: Keycode,
        state: KeyState,
        time: u32,
        sym: u32,
        shift: bool,
    ) -> bool {
        let b = &mut self.text_input;
        if b.active.is_none() || self.lock.active || b.keys.len() >= 256 {
            return false;
        }
        let mask = u32::from(shift)
            | if state == KeyState::Released {
                1 << 30
            } else {
                0
            };
        if !self
            .shell
            .ime
            .command(format!("key {sym} {} {mask}", key.raw().saturating_sub(8)))
        {
            return false;
        }
        b.keys.push_back((key, state, time));
        true
    }
    pub fn input_reply(&mut self, line: &str) {
        let mut parts = line.splitn(4, ' ');
        let b = &mut self.text_input;
        if self.lock.active || parts.next().and_then(|s| s.parse().ok()) != Some(b.epoch) {
            return;
        }
        let Some(e) = b
            .entries
            .iter()
            .find(|e| Some(&e.input) == b.active.as_ref())
        else {
            return;
        };
        let Some(op) = parts.next() else { return };
        let arg = parts.next().unwrap_or("");
        if op == "ack" {
            if let Some((key, state, time)) = b.keys.pop_front() {
                if arg == "0" {
                    self.seat.get_keyboard().unwrap().input_forward(
                        self,
                        key,
                        state,
                        SERIAL_COUNTER.next_serial(),
                        time,
                        false,
                    );
                }
            }
            return;
        }
        if op == "delete" {
            let Some(context) = b.context.take() else {
                return;
            };
            let Some((offset, count)) = parts.next().and_then(|p| p.split_once(' ')) else {
                return;
            };
            let (Ok(serial), Ok(offset), Ok(count)) = (arg.parse(), offset.parse(), count.parse())
            else {
                return;
            };
            if let Some((before, after)) = context.delete(serial, offset, count) {
                e.input.delete_surrounding_text(before, after);
                e.input.done(e.serial);
            }
            return;
        }
        let Some(data) = parts.next() else { return };
        let bytes = gio::glib::base64_decode(data);
        let Ok(text) = String::from_utf8(bytes) else {
            return;
        };
        if text.len() > 4000 || text.contains('\0') {
            return;
        }
        if op == "commit" {
            b.context = None;
            b.fresh_copy = None;
            b.copy_requested = None;
            b.primary_mime = None;
            e.input.preedit_string(None, 0, 0);
            b.preediting = false;
            e.input.commit_string(Some(text));
        } else if op == "preedit" {
            let pos = text
                .chars()
                .take(arg.parse().unwrap_or(0))
                .map(char::len_utf8)
                .sum::<usize>() as i32;
            // Mozc may hide the preedit again immediately after committing.
            // Do not start another empty composition in the client.
            if text.is_empty() && !b.preediting {
                return;
            }
            b.preediting = !text.is_empty();
            e.input
                .preedit_string(b.preediting.then_some(text), pos, pos);
        } else {
            return;
        }
        e.input.done(e.serial);
    }
}

impl GlobalDispatch<Manager, ()> for App {
    fn bind(
        _: &mut App,
        _: &DisplayHandle,
        _: &Client,
        r: New<Manager>,
        _: &(),
        init: &mut DataInit<'_, App>,
    ) {
        init.init(r, ());
    }
}
impl Dispatch<Manager, ()> for App {
    fn request(
        app: &mut App,
        _: &Client,
        _: &Manager,
        req: manager::Request,
        _: &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, App>,
    ) {
        if let manager::Request::GetTextInput { id, seat } = req {
            let input = init.init(id, ());
            if Seat::<App>::from_resource(&seat).as_ref() != Some(&app.seat) {
                return;
            }
            let b = &mut app.text_input;
            if let Some(s) = b.focus.as_ref().filter(|s| owns(&input, s)) {
                input.enter(s)
            }
            b.entries.push(Entry {
                input,
                serial: 0,
                field: Field::default(),
                restart: false,
            });
        }
    }
}
impl Dispatch<Input, ()> for App {
    fn request(
        app: &mut App,
        _: &Client,
        id: &Input,
        req: input::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, App>,
    ) {
        use input::Request::*;
        let b = &mut app.text_input;
        let Some(e) = b.entries.iter_mut().find(|e| &e.input == id) else {
            return;
        };
        if matches!(req, Commit) {
            e.serial = e.serial.wrapping_add(1)
        }
        if !b.focus.as_ref().is_some_and(|s| owns(id, s)) || app.lock.active {
            return;
        }
        match req {
            Enable => {
                e.field = Field {
                    enabled: true,
                    ..Default::default()
                };
                e.restart = true
            }
            Disable => e.field = Field::default(),
            SetSurroundingText {
                text,
                cursor,
                anchor,
            } => {
                e.field.surrounding = Some(if text.len() <= 4000 {
                    (text, cursor, anchor)
                } else {
                    (String::new(), 0, 0)
                });
            }
            SetContentType { hint, purpose } => e.field.protected = protected(hint, purpose),
            SetCursorRectangle {
                x,
                y,
                width,
                height,
            } => {
                e.field.caret = Some((
                    x.clamp(-100000, 100000),
                    y.clamp(-100000, 100000),
                    width.clamp(1, 2048),
                    height.clamp(1, 2048),
                ))
            }
            Commit => app.apply_input(id),
            _ => {}
        }
    }
    fn destroyed(app: &mut App, _: ClientId, id: &Input, _: &()) {
        if app.text_input.active.as_ref() == Some(id) {
            app.end_input()
        }
        app.text_input.entries.retain(|e| &e.input != id);
    }
}
pub fn register(dh: &DisplayHandle) {
    dh.create_global::<App, Manager, _>(1, ());
}

#[test]
fn skip_private_input() {
    use input::{ContentHint as Hint, ContentPurpose as Purpose};
    use WEnum::Value;
    assert!(!protected(Value(Hint::Completion), Value(Purpose::Normal)));
    for purpose in [Purpose::Password, Purpose::Pin] {
        assert!(protected(Value(Hint::empty()), Value(purpose)));
    }
    for hint in [Hint::HiddenText, Hint::SensitiveData] {
        assert!(protected(Value(hint), Value(Purpose::Normal)));
    }
    assert!(protected(WEnum::Unknown(9999), Value(Purpose::Normal)));
}

#[test]
fn surrounding_offsets() {
    assert!(surrounding("日本語", 6, 3)
        .unwrap()
        .starts_with("around 2 1 "));
    assert!(surrounding("日本語", 1, 0).is_none());
    assert!(surrounding("abc", 4, 0).is_none());
    assert!(surrounding("abc", 0, -1).is_none());
    assert!(surrounding(&"a".repeat(4001), 0, 0).is_none());
}

#[test]
fn reconversion_uses_utf8_boundaries_and_current_context() {
    let ctx = Context::new(7, "a日本語🦀", 10, 10).unwrap();
    assert_eq!(ctx.delete(7, -3, 3), Some((9, 0)));
    assert_eq!(ctx.delete(7, -1, 2), Some((3, 4)));
    assert_eq!(ctx.delete(6, -1, 1), None);
    assert_eq!(ctx.delete(7, -3, 2), None);
    assert_eq!(ctx.delete(7, -8, 9), None);
    assert_eq!(ctx.delete(7, 0, usize::MAX), None);
    let selection = Context::new(8, "a日本語", 1, 7).unwrap();
    assert_eq!(selection.delete(8, 0, 2), Some((0, 0)));
    assert_eq!(selection.delete(8, -1, 4), Some((1, 3)));
}

#[test]
fn primary_reconversion_requires_bounded_single_line_utf8() {
    assert_eq!(
        selection_command("日本語".as_bytes()).as_deref(),
        Some("reconvert 5pel5pys6Kqe")
    );
    for data in [b"".as_slice(), b"\xff", b"a\0b", b"a\nb", &[b'a'; 4001]] {
        assert!(selection_command(data).is_none());
    }
    let mut b = Bridge::default();
    b.primary_offer("firefox", &["text/plain".into()]);
    assert!(b.primary_mime.is_none() && !b.needs_selection());
}
