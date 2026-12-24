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
pub struct Request {
    pub app: String,
    pub ready: mpsc::Sender<(i32, i32)>,
    serial: u64,
}
enum Event {
    Ask(Request),
    Close(u64),
}
pub fn start(handle: LoopHandle<'static, App>, direct: bool) -> Result<()> {
    let (tx, rx) = channel::channel();
    handle.insert_source(rx, move |event, _, app| match event {
        channel::Event::Msg(Event::Ask(r)) => {
            if direct && !app.cast.active && !app.cast.asking() && app.cast.automatic() {
                app.cast.output = app.layout.first().map(|(name, _)| name.clone());
            }
            if !app.lock.active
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
                app.cast.request = Some(r);
                app.dirty = true;
                println!("portal=permission");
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
    path: String,
    app: String,
    sender: String,
    serial: u64,
    selected: bool,
    object: gio::RegistrationId,
    cancel: Option<gio::RegistrationId>,
    pending: Option<DBusMethodInvocation>,
    ready: Option<mpsc::Receiver<(i32, i32)>>,
    size: Option<(i32, i32)>,
    deadline: Instant,
}
type State = Rc<RefCell<Option<Session>>>;
fn finish(c: &DBusConnection, tx: &channel::Sender<Event>, state: &State, notify: bool) {
    if let Some(s) = state.borrow_mut().take() {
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
    let info = DBusNodeInfo::for_xml(include_str!("../portal/backend.xml"))?
        .lookup_interface("org.freedesktop.impl.portal.ScreenCast")
        .unwrap();
    let state: State = Default::default();
    let current = state.clone();
    let send = tx.clone();
    let serial = std::cell::Cell::new(0u64);
    let cursor = if direct { 2u32 } else { 1u32 };
    c.register_object("/org/freedesktop/portal/desktop", &info)
        .property(move |_, _, _, _, name| {
            match name {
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
            let path = args.child_value(1).str().unwrap().to_owned();
            let app = args.child_value(2).str().unwrap().to_owned();
            let mut guard = current.borrow_mut();
            if method == "CreateSession" && guard.is_none() {
                if let Ok(object) = closer(&c, &path, SESSION, send.clone(), current.clone()) {
                    serial.set(serial.get() + 1);
                    *guard = Some(Session {
                        object,
                        path,
                        app,
                        sender: sender.unwrap().to_owned(),
                        serial: serial.get(),
                        selected: false,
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
                if method == "SelectSources" && !s.selected {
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
                } else if method == "Start" && s.selected {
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
                            ready,
                            serial: s.serial,
                        }));
                        return;
                    }
                }
            }
            reply(inv, 2, Dict::new());
        })
        .build()?;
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
        let mut close = false;
        if last.elapsed() >= Duration::from_secs(1) {
            last = Instant::now();
            close = owner(&c).as_ref() != Some(&s.sender);
        }
        if let Some(rx) = &s.ready {
            match rx.try_recv() {
                Ok(size) => s.size = Some(size),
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
                let props = Dict::from([
                    ("size".into(), size.to_variant()),
                    ("source_type".into(), 1u32.to_variant()),
                ]);
                let data = Dict::from([("streams".into(), vec![(id, props)].to_variant())]);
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
