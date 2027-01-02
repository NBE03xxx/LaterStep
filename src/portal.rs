//! Single-monitor, non-persistent ScreenCast backend. GDBus runs off the render thread.
use crate::{outputs::Result, App};
use gio::{
    glib::{self, Variant},
    prelude::*,
    DBusConnection, DBusMethodInvocation, DBusNodeInfo,
};
use smithay::reexports::calloop::{channel, LoopHandle};
use std::{
    cell::RefCell,
    collections::HashMap,
    rc::Rc,
    sync::mpsc,
    time::{Duration, Instant},
};
const BUS: &str = "org.freedesktop.DBus";
const SERVICE: &str = "org.freedesktop.impl.portal.desktop.laterstep";
const SESSION: &str = "org.freedesktop.impl.portal.Session";
type Dict = HashMap<String, Variant>;
pub struct Grant {
    pub size: (i32, i32),
    pub input: Option<std::os::fd::OwnedFd>,
}
pub struct Request {
    pub devices: u32,
    pub control: bool,
    pub revoked: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub app: String,
    pub ready: Option<mpsc::Sender<Grant>>,
    serial: u64,
}
// A private preview hands a fresh capability to the compositor on stdin.
// Only the authenticated helper receives the other copy, for one opt-in session.
fn preview_token(remote: bool) -> Option<String> {
    use std::io::Read;
    use std::os::unix::fs::FileTypeExt;
    if !remote
        || std::env::var("LATERSTEP_RDP_PREVIEW").as_deref() != Ok("1")
        || !std::fs::metadata("/proc/self/fd/0")
            .ok()?
            .file_type()
            .is_fifo()
    {
        return None;
    }
    let mut bytes = [0; 33];
    std::io::stdin().read_exact(&mut bytes).ok()?;
    (bytes[32] == b'\n' && bytes[..32].iter().all(u8::is_ascii_hexdigit))
        .then(|| format!("ls{}", String::from_utf8_lossy(&bytes[..32])))
}

fn claim(token: &mut Option<String>, path: &str) -> bool {
    if token
        .as_deref()
        .is_some_and(|t| path.rsplit_once('/').is_some_and(|(_, v)| v == t))
    {
        token.take();
        true
    } else {
        false
    }
}

#[cfg(feature = "remote-session")]
impl Request {
    pub fn local_rdp() -> Self {
        Self {
            devices: 3,
            control: false,
            revoked: Default::default(),
            app: "LaterStep RDP".into(),
            ready: None,
            serial: 0,
        }
    }
}

enum Event {
    Ask(Request),
    Close(u64),
}
pub fn start(handle: LoopHandle<'static, App>, direct: bool) -> Result<()> {
    let (tx, rx) = channel::channel();
    handle.insert_source(rx, move |event, _, app| match event {
        channel::Event::Msg(Event::Ask(r)) => {
            #[cfg(feature = "remote-session")]
            if app.cast.session.is_some() {
                return;
            }
            if direct && !app.cast.active && !app.cast.asking() && app.cast.automatic() {
                app.cast.output = app.layout.first().map(|(name, _)| name.clone());
            }
            if !r.revoked.load(std::sync::atomic::Ordering::Acquire)
                && !app.lock.active
                && !app.lock.requested
                && !app.lock.sleeping
                && !app.cast.paused
                && !app.cast.active
                && app.cast.request.is_none()
                && app
                    .layout
                    .iter()
                    .any(|(name, _)| Some(name) == app.cast.output.as_ref())
            {
                #[cfg(feature = "remote-preview")]
                if crate::remote::cancelled() {
                    return;
                }
                #[cfg(feature = "remote-session")]
                if !app.cast.acquire_share() {
                    return;
                }
                app.cast.active = r.control;
                println!(
                    "portal={}",
                    if r.control {
                        "unattended"
                    } else {
                        "permission"
                    }
                );
                app.cast.request = Some(r);
                app.dirty = true;
            }
        }
        channel::Event::Msg(Event::Close(n)) => {
            if app.cast.request.as_ref().is_some_and(|r| r.serial == n) {
                app.stop_cast("portal closed");
            }
        }
        channel::Event::Closed => app.stop_cast("portal disconnected"),
    })?;
    let (ready, wait) = mpsc::channel();
    std::thread::Builder::new()
        .name("portal".into())
        .spawn(move || {
            let ctx = glib::MainContext::new();
            let _ = ctx.with_thread_default(|| {
                if let Err(e) = serve(tx, direct, ready) {
                    eprintln!("portal: {e}")
                }
            });
        })?;
    wait.recv_timeout(Duration::from_secs(5))?;
    Ok(())
}
fn owner(c: &DBusConnection) -> Option<String> {
    c.call_sync(
        Some(BUS),
        "/org/freedesktop/DBus",
        BUS,
        "GetNameOwner",
        Some(&("org.freedesktop.portal.Desktop",).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        1000,
        gio::Cancellable::NONE,
    )
    .ok()?
    .child_value(0)
    .get()
}
fn reply(inv: DBusMethodInvocation, code: u32, data: Dict) {
    inv.return_value(Some(&(code, data).to_variant()))
}
struct Session {
    unattended: bool,
    path: String,
    app: String,
    sender: String,
    serial: u64,
    selected: bool,
    remote: bool,
    devices: u32,
    input: Option<std::os::fd::OwnedFd>,
    revoked: std::sync::Arc<std::sync::atomic::AtomicBool>,
    object: gio::RegistrationId,
    cancel: Option<gio::RegistrationId>,
    pending: Option<DBusMethodInvocation>,
    ready: Option<mpsc::Receiver<Grant>>,
    size: Option<(i32, i32)>,
    deadline: Instant,
}
type State = Rc<RefCell<Option<Session>>>;
fn finish(c: &DBusConnection, tx: &channel::Sender<Event>, state: &State, notify: bool) {
    if let Some(s) = state.borrow_mut().take() {
        s.revoked.store(true, std::sync::atomic::Ordering::Release);
        let _ = tx.send(Event::Close(s.serial));
        if let Some(inv) = s.pending {
            reply(inv, 1, Dict::new());
        }
        if let Some(obj) = s.cancel {
            let _ = c.unregister_object(obj);
        }
        if notify {
            let _ = c.emit_signal(Some(&s.sender), &s.path, SESSION, "Closed", None);
        }
        if notify && s.ready.is_some() && s.size.is_none() {
            // The front end answers a cancelled Start with Session.Close.
            let c = c.clone();
            glib::MainContext::ref_thread_default().spawn_local(async move {
                glib::timeout_future(Duration::from_secs(1)).await;
                let _ = c.unregister_object(s.object);
            });
        } else {
            let _ = c.unregister_object(s.object);
        }
    }
}
fn closer(
    c: &DBusConnection,
    path: &str,
    iface: &str,
    tx: channel::Sender<Event>,
    state: State,
) -> Result<gio::RegistrationId> {
    let info = DBusNodeInfo::for_xml(include_str!("../portal/backend.xml"))?
        .lookup_interface(iface)
        .unwrap();
    Ok(c.register_object(path, &info)
        .method_call(move |c, sender, path, _, _, _, inv| {
            if path.starts_with("/org/freedesktop/portal/desktop/session/")
                && !state.borrow().as_ref().is_some_and(|s| s.path == path)
            {
                return inv.return_value(None);
            }
            if !state
                .borrow()
                .as_ref()
                .is_some_and(|s| Some(s.sender.as_str()) == sender)
            {
                return inv.return_dbus_error(
                    "org.freedesktop.DBus.Error.AccessDenied",
                    "Not the portal",
                );
            }
            inv.return_value(None);
            finish(&c, &tx, &state, false);
        })
        .build()?)
}
fn node() -> Option<u32> {
    let out = std::process::Command::new("timeout")
        .args([
            "1",
            "pw-cli",
            "info",
            &format!("LaterStep-{}", std::process::id()),
        ])
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    String::from_utf8(out.stdout)
        .ok()?
        .lines()
        .find_map(|line| line.trim().strip_prefix("id: ")?.parse().ok())
}
const DESKTOP_PATH: &str = "/org/freedesktop/portal/desktop";
const APPEARANCE: &str = "org.freedesktop.appearance";
const SCHEME: &str = "color-scheme";
static SETTINGS_BUS: std::sync::OnceLock<DBusConnection> = std::sync::OnceLock::new();
fn scheme() -> Variant {
    if crate::appearance::is_dark() {
        1u32
    } else {
        2u32
    }
    .to_variant()
}
pub fn color_changed() {
    if let Some(bus) = SETTINGS_BUS.get() {
        let _ = bus.emit_signal(
            None,
            DESKTOP_PATH,
            "org.freedesktop.impl.portal.Settings",
            "SettingChanged",
            Some(&(APPEARANCE, SCHEME, scheme()).to_variant()),
        );
    }
}
const GTK_NAMESPACE: &str = "org.gnome.desktop.interface";
const TEXT_SCALE_KEY: &str = "text-scaling-factor";

fn register_settings(c: &DBusConnection, scale: f64) -> Result<()> {
    let info = DBusNodeInfo::for_xml(include_str!("../portal/backend.xml"))?
        .lookup_interface("org.freedesktop.impl.portal.Settings")
        .unwrap();
    c.register_object(DESKTOP_PATH, &info)
        .property(|_, _, _, _, _| 1u32.to_variant())
        .method_call(move |_, _, _, _, method, args, inv| match method {
            "ReadAll" => {
                let namespaces = args.child_get::<Vec<String>>(0);
                let mut settings: HashMap<String, Dict> = HashMap::new();
                let requested = |name: &str| {
                    namespaces.is_empty()
                        || namespaces.iter().any(|s| {
                            s == name || s.strip_suffix('*').is_some_and(|p| name.starts_with(p))
                        })
                };
                if requested(APPEARANCE) {
                    settings.insert(APPEARANCE.into(), Dict::from([(SCHEME.into(), scheme())]));
                }
                if requested(GTK_NAMESPACE) {
                    settings.insert(
                        GTK_NAMESPACE.into(),
                        Dict::from([(TEXT_SCALE_KEY.into(), scale.to_variant())]),
                    );
                }
                inv.return_value(Some(&(settings,).to_variant()));
            }
            "Read"
                if args
                    .get::<(String, String)>()
                    .is_some_and(|(n, k)| n == APPEARANCE && k == SCHEME) =>
            {
                inv.return_value(Some(&(scheme(),).to_variant()));
            }
            "Read"
                if args
                    .get::<(String, String)>()
                    .is_some_and(|(n, k)| n == GTK_NAMESPACE && k == TEXT_SCALE_KEY) =>
            {
                inv.return_value(Some(&(scale.to_variant(),).to_variant()));
            }
            _ => {
                inv.return_dbus_error("org.freedesktop.portal.Error.NotFound", "Setting not found")
            }
        })
        .build()?;
    Ok(())
}

fn serve(tx: channel::Sender<Event>, direct: bool, ready: mpsc::Sender<()>) -> Result<()> {
    let c = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)?;
    c.set_exit_on_close(false);
    let state: State = Default::default();
    let ids = Rc::new(std::cell::Cell::new(0u64));
    for remote in [false, true] {
        if remote
            && !(cfg!(feature = "remote-preview")
                && !direct
                && std::env::var("LATERSTEP_REMOTE_PREVIEW").as_deref() == Ok("1"))
        {
            continue;
        }
        let name = if remote {
            "org.freedesktop.impl.portal.RemoteDesktop"
        } else {
            "org.freedesktop.impl.portal.ScreenCast"
        };
        let info = DBusNodeInfo::for_xml(include_str!("../portal/backend.xml"))?
            .lookup_interface(name)
            .unwrap();
        let current = state.clone();
        let send = tx.clone();
        let serial = ids.clone();
        let capability = RefCell::new(preview_token(remote && !direct));
        let cursor = if direct { 2u32 } else { 1u32 };
        c.register_object("/org/freedesktop/portal/desktop", &info)
            .property(move |_, _, _, _, name| {
                match name {
                    "version" if remote => 2u32,
                    "AvailableDeviceTypes" => 3u32,
                    "version" => 3u32,
                    "AvailableCursorModes" => cursor,
                    _ => 1u32,
                }
                .to_variant()
            })
            .method_call(move |c, sender, _, _, method, args, inv| {
                if sender.is_none() || sender != owner(&c).as_deref() {
                    return inv.return_dbus_error(
                        "org.freedesktop.DBus.Error.AccessDenied",
                        "Only xdg-desktop-portal can request a stream",
                    );
                }
                if method == "ConnectToEIS" {
                    let path = args.child_value(0);
                    let app = args.child_value(1);
                    let mut guard = current.borrow_mut();
                    if let Some(fd) = guard
                        .as_mut()
                        .filter(|s| {
                            s.remote
                                && Some(s.sender.as_str()) == sender
                                && path.str() == Some(s.path.as_str())
                                && app.str() == Some(s.app.as_str())
                                && s.pending.is_none()
                                && !s.revoked.load(std::sync::atomic::Ordering::Acquire)
                        })
                        .and_then(|s| s.input.take())
                    {
                        let fds = gio::UnixFDList::from_array([fd]);
                        return inv.return_value_with_unix_fd_list(
                            Some(&(glib::variant::Handle(0),).to_variant()),
                            Some(&fds),
                        );
                    }
                    return inv.return_dbus_error(
                        "org.freedesktop.DBus.Error.AccessDenied",
                        "No input grant",
                    );
                }
                let path = args.child_value(1).str().unwrap().to_owned();
                let app = args.child_value(2).str().unwrap().to_owned();
                let mut guard = current.borrow_mut();
                if method == "CreateSession" && guard.is_none() {
                    if let Ok(object) = closer(&c, &path, SESSION, send.clone(), current.clone()) {
                        serial.set(serial.get() + 1);
                        *guard = Some(Session {
                            unattended: remote && claim(&mut capability.borrow_mut(), &path),
                            object,
                            path,
                            app,
                            sender: sender.unwrap().to_owned(),
                            serial: serial.get(),
                            selected: false,
                            remote,
                            devices: 0,
                            input: None,
                            revoked: Default::default(),
                            cancel: None,
                            pending: None,
                            ready: None,
                            size: None,
                            deadline: Instant::now() + Duration::from_secs(60),
                        });
                        return reply(inv, 0, Dict::new());
                    }
                } else if let Some(s) = guard.as_mut().filter(|s| {
                    s.path == path
                        && s.app == app
                        && Some(s.sender.as_str()) == sender
                        && s.ready.is_none()
                }) {
                    if method == "SelectDevices" && s.remote && s.devices == 0 {
                        let opts = args.child_value(3).get::<Dict>().unwrap();
                        let devices = opts.get("types").map_or(3, |v| v.get::<u32>().unwrap_or(0));
                        if matches!(devices, 1..=3) {
                            s.devices = devices;
                            return reply(inv, 0, Dict::new());
                        }
                    } else if method == "SelectSources" && !s.selected {
                        let opts = args.child_value(3).get::<Dict>().unwrap();
                        if opts.get("types").and_then(Variant::get::<u32>).unwrap_or(1) & 1 != 0
                            && opts
                                .get("cursor_mode")
                                .and_then(Variant::get::<u32>)
                                .unwrap_or(1)
                                == cursor
                        {
                            s.selected = true;
                            return reply(inv, 0, Dict::new());
                        }
                    } else if method == "Start"
                        && s.selected
                        && remote == s.remote
                        && (!remote || s.devices != 0)
                    {
                        let handle = args.child_value(0);
                        if let Ok(cancel) = closer(
                            &c,
                            handle.str().unwrap(),
                            "org.freedesktop.impl.portal.Request",
                            send.clone(),
                            current.clone(),
                        ) {
                            let (ready, rx) = mpsc::channel();
                            s.cancel = Some(cancel);
                            s.pending = Some(inv);
                            s.ready = Some(rx);
                            s.deadline = Instant::now() + Duration::from_secs(30);
                            let _ = send.send(Event::Ask(Request {
                                app,
                                devices: s.devices,
                                control: remote && s.unattended && s.devices == 3,
                                revoked: s.revoked.clone(),
                                ready: Some(ready),
                                serial: s.serial,
                            }));
                            return;
                        }
                    }
                }
                reply(inv, 2, Dict::new());
            })
            .build()?;
    }
    register_settings(
        &c,
        f64::from(crate::appearance::get().design.style.text_scale) / 100.,
    )?;
    let result = c.call_sync(
        Some(BUS),
        "/org/freedesktop/DBus",
        BUS,
        "RequestName",
        Some(&(SERVICE, 4u32).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        1500,
        gio::Cancellable::NONE,
    )?;
    if result.child_value(0).get::<u32>() != Some(1) {
        return Err("portal name busy".into());
    }
    let _ = SETTINGS_BUS.set(c.clone());
    ready.send(())?;
    let ctx = glib::MainContext::ref_thread_default();
    let mut last = Instant::now();
    while !c.is_closed() {
        if state.borrow().is_none() {
            ctx.iteration(true);
            continue;
        }
        ctx.block_on(glib::timeout_future(Duration::from_millis(100)));
        let mut guard = state.borrow_mut();
        let Some(s) = guard.as_mut() else { continue };
        let mut close = s.revoked.load(std::sync::atomic::Ordering::Acquire);
        if last.elapsed() >= Duration::from_secs(1) {
            last = Instant::now();
            close |= owner(&c).as_ref() != Some(&s.sender);
        }
        if let Some(rx) = &s.ready {
            match rx.try_recv() {
                Ok(grant) => {
                    s.size = Some(grant.size);
                    s.input = grant.input;
                }
                Err(mpsc::TryRecvError::Disconnected) => close = true,
                _ => {}
            }
        }
        if s.pending.is_some() || s.ready.is_none() {
            close |= Instant::now() > s.deadline;
        }
        if close {
            drop(guard);
            finish(&c, &tx, &state, true);
            continue;
        }
        if let (Some(size), true) = (s.size, s.pending.is_some()) {
            if let Some(id) = node() {
                let mut props = Dict::from([
                    ("size".into(), size.to_variant()),
                    ("source_type".into(), 1u32.to_variant()),
                ]);
                if s.input.is_some() {
                    props.insert("mapping_id".into(), "laterstep-output".to_variant());
                }
                let mut data = Dict::from([("streams".into(), vec![(id, props)].to_variant())]);
                if s.remote {
                    data.insert(
                        "devices".into(),
                        if s.input.is_some() { s.devices } else { 0 }.to_variant(),
                    );
                }
                if let Some(obj) = s.cancel.take() {
                    let _ = c.unregister_object(obj);
                }
                reply(s.pending.take().unwrap(), 0, data);
            }
        }
    }
    finish(&c, &tx, &state, false);
    Ok(())
}

#[test]
fn preview_permission_is_exact_and_single_use() {
    let mut token = Some("ls123".to_string());
    assert!(!claim(&mut token, "/session/1_5/rdp"));
    assert!(!claim(&mut token, "/session/1_5/xls123"));
    assert!(claim(&mut token, "/session/1_5/ls123"));
    assert!(!claim(&mut token, "/session/1_5/ls123"));
}
