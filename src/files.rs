//! Client file drags are independent of Dock pin drags. Wayland peers
//! negotiate directly. XWayland targets need an Xdnd selection owner.
use super::*;
use smithay::{
    reexports::wayland_server::{
        protocol::{wl_data_device_manager::DndAction, wl_data_source::WlDataSource},
        Resource,
    },
    wayland::selection::data_device::with_source_metadata,
};
use std::{
    io::Read,
    os::unix::net::UnixStream,
    time::{Duration, Instant},
};
const URI: &str = "text/uri-list";
const MAX_LIST: u64 = 128 * 1024;

#[derive(Default)]
pub struct Drag {
    pub probe: Option<Arc<()>>,
    incoming: Option<Incoming>,
    pub icon: Option<WlSurface>,
    source: Option<WlDataSource>,
    pending: std::sync::Weak<()>,
}
impl ClientDndGrabHandler for App {
    fn started(&mut self, source: Option<WlDataSource>, icon: Option<WlSurface>, _: Seat<Self>) {
        self.files.icon = icon;
        self.files.source = source.filter(|s| {
            with_source_metadata(s, |m| {
                (s.version() < 3 || m.dnd_action.contains(DndAction::Copy))
                    && m.mime_types.iter().any(|t| t == URI)
            })
            .unwrap_or(false)
        });
        self.dirty = true;
    }
    fn dropped(&mut self, _target: Option<WlSurface>, _validated: bool, _: Seat<Self>) {
        self.files.icon = None;
        self.files.source = None;
        self.dirty = true;
    }
}
impl App {
    fn receive_media_drop(&mut self, id: u32, p: Point<i32, Logical>, source: WlDataSource) {
        use smithay::reexports::calloop::channel;
        let Ok((rx, tx)) = UnixStream::pair() else {
            return;
        };
        let (send, recv) = channel::channel::<Vec<u8>>();
        if self
            .x11
            .handle
            .clone()
            .insert_source(recv, move |event, _, app| {
                if let channel::Event::Msg(bytes) = event {
                    app.media_drop(id, p, bytes);
                }
            })
            .is_err()
        {
            return;
        }
        let guard = Arc::new(());
        self.files.pending = Arc::downgrade(&guard);
        source.send(URI.into(), tx.as_fd());
        let _ = std::thread::Builder::new()
            .name("media-drop".into())
            .spawn(move || {
                let _guard = guard;
                let mut data = Vec::new();
                if rx.set_read_timeout(Some(Duration::from_secs(2))).is_err()
                    || rx.take(16385).read_to_end(&mut data).is_err()
                    || !local_uris(&data)
                {
                    data.clear();
                }
                let _ = send.send(data);
            });
    }
    // Request only the URI list, only on a physical left release over a
    // managed X11 client. Never perform a move or open the source files.
    pub fn drop_x11_files(&mut self, p: Point<f64, Logical>) {
        let Some(source) = self.files.source.as_ref() else {
            return;
        };
        if let Some(shell::Control::Media(id, shell::media::Op::Open)) =
            self.control(p.to_i32_floor())
        {
            if !self.lock.active && self.files.pending.upgrade().is_none() {
                self.receive_media_drop(id, p.to_i32_floor(), source.clone());
            }
            return;
        }
        if self.files.pending.upgrade().is_some()
            || self.control(p.to_i32_floor()).is_some()
            || !source.is_alive()
        {
            return;
        }
        let Some((i, _, _)) = self.hit(p) else { return };
        let Some(x) = self.views[i]
            .window
            .x11_surface()
            .filter(|x| !x.is_override_redirect())
        else {
            return;
        };
        let Some(endpoint) = self.x11.display.clone() else {
            return;
        };
        let Ok((rx, tx)) = UnixStream::pair() else {
            return;
        };
        let target = x.window_id();
        let pos = p.to_i32_floor() - self.views[i].origin + x.geometry().loc;
        source.send(URI.into(), tx.as_fd());
        self.focus(i);
        self.dirty = true;
        let guard = Arc::new(());
        self.files.pending = Arc::downgrade(&guard);
        let _ = std::thread::Builder::new()
            .name("file-drop".into())
            .spawn(move || {
                let _guard = guard;
                if let Err(e) = send_drop(rx, endpoint, target, pos) {
                    eprintln!("X11 file drop: {e}");
                }
            });
    }
}

fn send_drop(rx: UnixStream, endpoint: x11::Endpoint, target: u32, p: Pos) -> outputs::Result<()> {
    use smithay::reexports::x11rb::{
        connection::Connection,
        protocol::{xproto::*, Event},
        wrapper::ConnectionExt as _,
    };
    let mut list = Vec::new();
    rx.set_read_timeout(Some(Duration::from_secs(2)))?;
    rx.take(MAX_LIST + 1).read_to_end(&mut list)?;
    if !local_uris(&list) {
        return Ok(());
    }
    let c = connect_x(endpoint)?;
    let atom = |name: &str| -> outputs::Result<u32> {
        Ok(c.intern_atom(false, name.as_bytes())?.reply()?.atom)
    };
    let proxy = atom("XdndProxy")?;
    let query = |win| -> outputs::Result<Option<u32>> {
        Ok(c.get_property(false, win, proxy, AtomEnum::WINDOW, 0, 1)?
            .reply()?
            .value32()
            .and_then(|mut v| v.next()))
    };
    let destination = match query(target)? {
        Some(id) if id != 0 && query(id)? == Some(id) => id,
        _ => target,
    };
    let version = c
        .get_property(false, destination, atom("XdndAware")?, AtomEnum::ANY, 0, 1)?
        .reply()?
        .value32()
        .and_then(|mut v| v.next())
        .unwrap_or(0)
        .min(5);
    if version < 3 {
        return Ok(());
    }
    let source = c.generate_id()?;
    c.create_window(
        0,
        source,
        c.setup().roots[0].root,
        0,
        0,
        1,
        1,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::default().event_mask(EventMask::PROPERTY_CHANGE),
    )?;
    let selection = atom("XdndSelection")?;
    let uri = atom(URI)?;
    let copy = atom("XdndActionCopy")?;
    let status = atom("XdndStatus")?;
    let finish = atom("XdndFinished")?;
    let targets = atom("TARGETS")?;
    let message = |kind: &str, parts: [u32; 5]| -> outputs::Result<()> {
        c.send_event(
            false,
            destination,
            EventMask::NO_EVENT,
            ClientMessageEvent::new(32, target, atom(kind)?, parts),
        )?;
        c.flush()?;
        Ok(())
    };
    c.change_property32(
        PropMode::REPLACE,
        source,
        atom("XdndActionList")?,
        AtomEnum::ATOM,
        &[copy],
    )?;
    c.flush()?;
    let stamp = match c.wait_for_event()? {
        Event::PropertyNotify(e) => e.time,
        _ => return Ok(()),
    };
    c.set_selection_owner(source, selection, stamp)?;
    if c.get_selection_owner(selection)?.reply()?.owner != source {
        return Ok(());
    }
    c.change_property32(
        PropMode::REPLACE,
        source,
        atom("XdndTypeList")?,
        AtomEnum::ATOM,
        &[uri],
    )?;
    message("XdndEnter", [source, (version << 24) | 1, uri, 0, 0])?;

    let position = || {
        message(
            "XdndPosition",
            [
                source,
                0,
                ((p.x as u32) << 16) | (p.y as u16 as u32),
                stamp,
                copy,
            ],
        )
    };
    position()?;
    let mut attempts = 1;
    let end = Instant::now() + Duration::from_secs(3);
    let mut accepted = false;

    while Instant::now() < end {
        match c.poll_for_event()? {
            Some(Event::ClientMessage(m))
                if m.window == source && m.data.as_data32()[0] == target =>
            {
                if m.type_ == finish {
                    break;
                }
                if m.type_ == status && !accepted {
                    let d = m.data.as_data32();
                    if d[1] & 1 == 0 || d[4] != copy {
                        // Chromium delegates dragover to its renderer. The first
                        // status may arrive before that process has accepted.
                        if attempts < 5 {
                            std::thread::sleep(Duration::from_millis(70));
                            attempts += 1;
                            position()?;
                            continue;
                        }
                        message("XdndLeave", [source, 0, 0, 0, 0])?;
                        break;
                    }
                    accepted = true;
                    message("XdndDrop", [source, 0, stamp, 0, 0])?;
                }
            }
            Some(Event::SelectionRequest(r)) if r.selection == selection && r.owner == source => {
                let mut prop = if r.property == 0 {
                    r.target
                } else {
                    r.property
                };
                if r.target == targets {
                    c.change_property32(
                        PropMode::REPLACE,
                        r.requestor,
                        prop,
                        AtomEnum::ATOM,
                        &[uri, targets],
                    )?;
                } else if r.target == uri && (accepted || r.requestor == target) {
                    c.change_property8(PropMode::REPLACE, r.requestor, prop, uri, &list)?;
                } else {
                    prop = 0
                }
                c.send_event(
                    false,
                    r.requestor,
                    EventMask::NO_EVENT,
                    SelectionNotifyEvent {
                        response_type: SELECTION_NOTIFY_EVENT,
                        sequence: 0,
                        time: r.time,
                        requestor: r.requestor,
                        selection,
                        target: r.target,
                        property: prop,
                    },
                )?;
                c.flush()?;
            }
            Some(Event::SelectionClear(_)) => break,
            None => std::thread::sleep(Duration::from_millis(5)),
            _ => (),
        }
    }
    Ok(())
}

fn connect_x(
    endpoint: x11::Endpoint,
) -> outputs::Result<smithay::reexports::x11rb::rust_connection::RustConnection> {
    use smithay::reexports::x11rb::rust_connection::{DefaultStream, RustConnection};
    let socket = UnixStream::connect(format!(
        "/tmp/.X11-unix/X{}",
        endpoint.name.trim_start_matches(':')
    ))?;
    let (stream, _) = DefaultStream::from_unix_stream(socket)?;
    let (name, key) = endpoint
        .cookie
        .map(|k| (b"MIT-MAGIC-COOKIE-1".to_vec(), k.to_vec()))
        .unwrap_or_default();
    let c = RustConnection::connect_to_stream_with_auth_info(stream, 0, name, key)?;
    Ok(c)
}

// X clients own XdndSelection during a drag. Fetch only the copy payload on a
// worker, and bind its lifetime to this press, not the clipboard or next drag.
struct Incoming {
    source: Option<WlSurface>,
    bytes: Vec<u8>,
    released: bool,
    icons: Vec<u32>,
}
impl App {
    pub fn import_icons(&self) -> &[u32] {
        self.files
            .incoming
            .as_ref()
            .filter(|d| !d.released)
            .map_or(&[], |d| d.icons.as_slice())
    }
    pub fn maybe_import_drag(&mut self, target: &WlSurface, time: u32) {
        use smithay::reexports::calloop::channel;
        if self.files.probe.is_some()
            || self.files.incoming.is_some()
            || self.files.source.is_some()
        {
            return;
        }
        let ptr = self.seat.get_pointer().unwrap();
        let Some(start) = ptr.grab_start_data() else {
            return;
        };
        let Some((source, _)) = start.focus.as_ref() else {
            return;
        };
        if start.button != LEFT
            || source.id().same_client_as(&target.id())
            || !self
                .views
                .iter()
                .any(|v| &v.surface == source && v.window.x11_surface().is_some())
        {
            return;
        }
        let Some(endpoint) = self.x11.display.clone() else {
            return;
        };
        let token = Arc::new(());
        self.files.probe = Some(token.clone());
        let watch = Arc::downgrade(&token);
        let (tx, rx) = channel::channel::<(Vec<u8>, Vec<u32>)>();
        let handle = self.x11.handle.clone();
        if handle
            .insert_source(rx, move |event, _, app| {
                let channel::Event::Msg((bytes, icons)) = event else {
                    return;
                };
                if app.lock.active
                    || !app
                        .files
                        .probe
                        .as_ref()
                        .is_some_and(|p| Arc::ptr_eq(p, &token))
                {
                    return;
                }
                let ptr = app.seat.get_pointer().unwrap();
                let Some(current) = ptr.grab_start_data() else {
                    return;
                };
                let p = ptr.current_location();
                let Some((i, _, _)) = app.hit_excluding_icons(p, &icons) else {
                    return;
                };
                if current.focus != start.focus
                    || current.button != LEFT
                    || app.views[i].window.x11_surface().is_some()
                    || app.control(p.to_i32_floor()).is_some()
                {
                    return;
                }
                app.files.incoming = Some(Incoming {
                    source: start.focus.as_ref().map(|v| v.0.clone()),
                    bytes,
                    released: false,
                    icons,
                });
                use smithay::wayland::selection::data_device::{start_dnd, SourceMetadata};
                start_dnd(
                    &app.dh.clone(),
                    &app.seat.clone(),
                    app,
                    SERIAL_COUNTER.next_serial(),
                    Some(current),
                    None,
                    SourceMetadata {
                        mime_types: vec![URI.into()],
                        dnd_action: DndAction::Copy,
                    },
                );
                app.motion(p, time);
            })
            .is_err()
        {
            return;
        }
        let _ = std::thread::Builder::new()
            .name("xdnd-import".into())
            .spawn(move || {
                if let Ok(Some(list)) = read_selection(endpoint, watch) {
                    let _ = tx.send(list);
                }
            });
    }
    pub fn cancel_import(&mut self) {
        self.files.probe = None;
        if let Some(incoming) = &mut self.files.incoming {
            incoming.bytes.clear();
        }
    }
    pub fn release_import(&mut self, time: u32) {
        use smithay::input::pointer::PointerTarget;
        if let Some(d) = self.files.incoming.as_mut() {
            if let Some(s) = d.source.take() {
                d.released = true;
                let seat = self.seat.clone();
                s.button(
                    &seat,
                    self,
                    &ButtonEvent {
                        button: LEFT,
                        state: ButtonState::Released,
                        serial: SERIAL_COUNTER.next_serial(),
                        time,
                    },
                );
                s.frame(&seat, self);
            }
        }
    }
}
impl ServerDndGrabHandler for App {
    fn send(&mut self, mime: String, fd: OwnedFd, _: Seat<Self>) {
        if self.lock.active || mime != URI {
            return;
        }
        if let Some(d) = &mut self.files.incoming {
            if !d.released {
                return;
            }
            let bytes = std::mem::take(&mut d.bytes);
            if bytes.is_empty() {
                return;
            }
            let _ = std::thread::Builder::new()
                .name("xdnd-write".into())
                .spawn(move || {
                    let _ = crate::clipboard::write_bytes(fd, &bytes);
                });
        }
    }
    fn cancelled(&mut self, _: Seat<Self>) {
        self.files.incoming = None;
    }
    fn finished(&mut self, _: Seat<Self>) {
        self.files.incoming = None;
    }
}
fn read_selection(
    endpoint: x11::Endpoint,
    watch: std::sync::Weak<()>,
) -> outputs::Result<Option<(Vec<u8>, Vec<u32>)>> {
    use smithay::reexports::x11rb::{
        connection::Connection,
        protocol::{xproto::*, Event},
    };
    let c = connect_x(endpoint)?;
    let atom =
        |s: &str| -> outputs::Result<u32> { Ok(c.intern_atom(false, s.as_bytes())?.reply()?.atom) };
    let selection = atom("XdndSelection")?;
    let owner = c.get_selection_owner(selection)?.reply()?.owner;
    if owner == 0 {
        return Ok(None);
    }
    let uri = atom(URI)?;
    let win = c.generate_id()?;
    use smithay::reexports::x11rb::wrapper::ConnectionExt as _;
    let root = c.setup().roots[0].root;
    let pos = c.query_pointer(root)?.reply()?;
    c.create_window(
        0,
        win,
        root,
        pos.root_x.saturating_sub(32),
        pos.root_y.saturating_sub(32),
        64,
        64,
        0,
        WindowClass::INPUT_ONLY,
        0,
        &CreateWindowAux::default().override_redirect(1),
    )?;
    c.change_property32(
        PropMode::REPLACE,
        win,
        atom("XdndAware")?,
        AtomEnum::ATOM,
        &[5],
    )?;
    c.map_window(win)?;
    let position = atom("XdndPosition")?;
    let status = atom("XdndStatus")?;
    let copy = atom("XdndActionCopy")?;
    let mut requested = false;
    c.flush()?;
    let end = Instant::now() + Duration::from_secs(1);
    while Instant::now() < end && watch.strong_count() > 1 {
        // Drain queued Xdnd messages before sleeping. A fast release may
        // follow the first position by only one frame.
        let Some(event) = c.poll_for_event()? else {
            std::thread::sleep(Duration::from_millis(1));
            continue;
        };
        if let Event::ClientMessage(m) = &event {
            let d = m.data.as_data32();
            if m.type_ == position && m.window == win && d[0] == owner && d[4] == copy {
                c.send_event(
                    false,
                    d[0],
                    EventMask::NO_EVENT,
                    ClientMessageEvent::new(32, d[0], status, [win, 3, 0, 0, copy]),
                )?;
                if !requested {
                    requested = true;
                    c.convert_selection(win, selection, uri, uri, d[3])?;
                }
                c.flush()?;
            }
        }
        if let Event::SelectionNotify(e) = event {
            if e.property != uri
                || e.selection != selection
                || e.target != uri
                || e.requestor != win
                || c.get_selection_owner(selection)?.reply()?.owner != owner
            {
                return Ok(None);
            }
            let value = c
                .get_property(true, win, uri, uri, 0, (MAX_LIST / 4) as u32)?
                .reply()?;
            if value.format == 8
                && value.type_ == uri
                && value.bytes_after == 0
                && local_uris(&value.value)
            {
                // GTK 3 puts an override-redirect drag icon directly under
                // the pointer. Smithay 0.7 does not expose the DND type.
                // Query only the topmost root children, off the main loop.
                let kind = atom("_NET_WM_WINDOW_TYPE")?;
                let dnd = atom("_NET_WM_WINDOW_TYPE_DND")?;
                let queries: Vec<_> = c
                    .query_tree(root)?
                    .reply()?
                    .children
                    .into_iter()
                    .rev()
                    .take(32)
                    .filter_map(|id| {
                        c.get_property(false, id, kind, AtomEnum::ATOM, 0, 16)
                            .ok()
                            .map(|cookie| (id, cookie))
                    })
                    .collect();
                let icons = queries
                    .into_iter()
                    .filter_map(|(id, cookie)| {
                        cookie
                            .reply()
                            .ok()?
                            .value32()?
                            .any(|t| t == dnd)
                            .then_some(id)
                    })
                    .collect();
                return Ok(Some((value.value, icons)));
            }
            break;
        }
    }
    Ok(None)
}
fn local_uris(data: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(data) else {
        return false;
    };
    let mut files = text
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .peekable();
    data.len() <= MAX_LIST as usize
        && !text.contains('\0')
        && files.peek().is_some()
        && files.all(|l| l.starts_with("file:///") && !l.contains('\r'))
}

#[test]
fn local_drop_requires_files() {
    assert!(local_uris(
        b"# comment\r\nfile:///tmp/a%20b\r\nfile:///tmp/b\r\n"
    ));
    for bad in [
        "",
        "# comment",
        "file://remote/path",
        "file:///ok\nhttps://example.org",
        "file:///bad\0",
    ] {
        assert!(!local_uris(bad.as_bytes()));
    }
    assert!(!local_uris(&vec![b'a'; MAX_LIST as usize + 1]));
}
