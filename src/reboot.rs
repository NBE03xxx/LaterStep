//! GNOME Software waits for SessionManager.Reboot before completing an offline update.
use crate::{outputs::Result, App};
use gio::{glib, prelude::*, DBusNodeInfo};
use smithay::reexports::calloop::{channel, LoopHandle};
use std::{cell::Cell, rc::Rc, sync::mpsc, time::Duration};

const NAME: &str = "org.gnome.SessionManager";
const PATH: &str = "/org/gnome/SessionManager";
const BUS: &str = "org.freedesktop.DBus";
const XML: &str = r#"<node><interface name="org.gnome.SessionManager">
    <method name="Reboot"/>
</interface></node>"#;

pub type Reply = mpsc::Sender<bool>;

enum Event {
    Ask(Reply),
    Withdraw,
}

pub fn start(handle: LoopHandle<'static, App>) -> Result<()> {
    let (tx, rx) = channel::channel();
    handle.insert_source(rx, |event, _, app| match event {
        channel::Event::Msg(Event::Ask(reply)) => app.ask_reboot(reply),
        channel::Event::Msg(Event::Withdraw) | channel::Event::Closed => app.withdraw_reboot(),
    })?;
    std::thread::Builder::new()
        .name("session-reboot".into())
        .spawn(move || {
            let ctx = glib::MainContext::new();
            let _ = ctx.with_thread_default(|| {
                if let Err(e) = serve(tx) {
                    eprintln!("Session reboot: {e}");
                    crate::session::record("reboot-service=unavailable");
                }
            });
        })?;
    Ok(())
}

fn serve(tx: channel::Sender<Event>) -> Result<()> {
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)?;
    bus.set_exit_on_close(false);
    let info = DBusNodeInfo::for_xml(XML)?.lookup_interface(NAME).unwrap();
    let busy = Rc::new(Cell::new(false));
    let object = bus
        .register_object(PATH, &info)
        .method_call(move |bus, sender, _, _, _, _, invocation| {
            let Some(sender) = sender else {
                return invocation.return_dbus_error(
                    "org.freedesktop.DBus.Error.AccessDenied",
                    "Missing sender",
                );
            };
            if busy.replace(true) {
                return invocation.return_dbus_error(
                    "org.gnome.SessionManager.Busy",
                    "Confirmation already pending",
                );
            }
            let (reply, result) = mpsc::channel();
            let _ = tx.send(Event::Ask(reply));
            let withdraw = tx.clone();
            let watcher = gio::bus_watch_name_on_connection(
                &bus,
                sender,
                gio::BusNameWatcherFlags::NONE,
                |_, _, _| {},
                move |_, _| {
                    let _ = withdraw.send(Event::Withdraw);
                },
            );
            let pending = busy.clone();
            glib::MainContext::ref_thread_default().spawn_local(async move {
                // Only poll while a confirmation or its systemctl child is outstanding.
                let outcome = loop {
                    match result.try_recv() {
                        Err(mpsc::TryRecvError::Empty) => {
                            glib::timeout_future(Duration::from_millis(50)).await
                        }
                        value => break value,
                    }
                };
                gio::bus_unwatch_name(watcher);
                pending.set(false);
                match outcome {
                    Ok(true) => invocation.return_value(None),
                    Ok(false) => invocation
                        .return_dbus_error("org.gnome.SessionManager.Failed", "Reboot failed"),
                    Err(_) => invocation.return_dbus_error(
                        "org.gnome.SessionManager.Cancelled",
                        "Reboot cancelled",
                    ),
                }
            });
        })
        .build()?;
    // DO_NOT_QUEUE: leave a running desktop's session manager in control.
    let result = bus.call_sync(
        Some(BUS),
        "/org/freedesktop/DBus",
        BUS,
        "RequestName",
        Some(&(NAME, 4u32).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        1500,
        gio::Cancellable::NONE,
    )?;
    if result.child_get::<u32>(0) != 1 {
        bus.unregister_object(object)?;
        return Err("session manager name busy".into());
    }
    crate::session::record("reboot-service=ready");
    let ctx = glib::MainContext::ref_thread_default();
    while !bus.is_closed() {
        ctx.iteration(true);
    }
    Ok(())
}
