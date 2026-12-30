//! Private display-manager test log. Never redirect app output or capture input.
use std::{fs::File, io::Write, sync::OnceLock};

static LOG: OnceLock<File> = OnceLock::new();

pub fn start() {
    if std::env::var_os("LATERSTEP_SESSION").as_deref() != Some(std::ffi::OsStr::new("1"))
        || std::env::args_os().nth(1).as_deref() != Some(std::ffi::OsStr::new("--drm"))
    {
        return;
    }
    let dir = std::env::var_os("XDG_STATE_HOME")
        .map(std::path::PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .unwrap_or_else(|| gio::glib::home_dir().join(".local/state"))
        .join("laterstep");
    if let Err(err) = std::fs::create_dir_all(&dir).and_then(|_| {
        let temp = tempfile::Builder::new()
            .prefix("session-")
            .suffix(".log")
            .tempfile_in(dir)?;
        let (file, _) = temp.keep()?;
        let _ = LOG.set(file);
        Ok(())
    }) {
        eprintln!("session log: {err}");
    }
    let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap_or_default();
    record(&format!("start boot={}", boot.trim()));
}

pub fn record(event: &str) {
    if let Some(mut file) = LOG.get() {
        let _ = writeln!(file, "{event}");
        let _ = file.sync_data();
    }
}

// GDM 48 expects a{sv}. GDM 50 removed the argument. Only retry a
// rejected signature, never an ambiguous timeout or a permission error.
fn register_session(
    mut call: impl FnMut(Option<&gio::glib::Variant>) -> Result<(), gio::glib::Error>,
) -> Result<(), gio::glib::Error> {
    let details = gio::glib::Variant::tuple_from_iter([gio::glib::VariantDict::new(None).end()]);
    match call(Some(&details)) {
        Err(e) if e.matches(gio::DBusError::InvalidArgs) => call(None),
        result => result,
    }
}

// GDM's delayed fallback can miss a short session. Register from the seat
// process after its first frame, without blocking input or activating GDM.
pub fn first_frame(direct: bool) {
    if !direct || std::env::var("LATERSTEP_SESSION").as_deref() != Ok("1") {
        return;
    }
    if std::thread::Builder::new()
        .name("gdm-register".into())
        .spawn(|| {
            let result =
                gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE).and_then(|bus| {
                    register_session(|params| {
                        bus.call_sync(
                            Some("org.gnome.DisplayManager"),
                            "/org/gnome/DisplayManager/Manager",
                            "org.gnome.DisplayManager.Manager",
                            "RegisterSession",
                            params,
                            None,
                            gio::DBusCallFlags::NO_AUTO_START,
                            1500,
                            gio::Cancellable::NONE,
                        )
                        .map(|_| ())
                    })
                });
            record(if result.is_ok() {
                "gdm-register=acknowledged"
            } else {
                "gdm-register=unavailable"
            });
        })
        .is_err()
    {
        record("gdm-register=unavailable");
    }
}

#[test]
fn gdm_registration_supports_both_signatures() {
    for modern in [false, true] {
        let mut calls = Vec::new();
        register_session(|params| {
            calls.push(params.is_some());
            if let Some(details) = params {
                assert_eq!(details.type_().as_str(), "(a{sv})");
                assert_eq!(details.child_value(0).n_children(), 0);
                if modern {
                    return Err(gio::glib::Error::new(
                        gio::DBusError::InvalidArgs,
                        "signature",
                    ));
                }
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(
            calls,
            if modern {
                vec![true, false]
            } else {
                vec![true]
            }
        );
    }
}

#[test]
fn gdm_registration_does_not_retry_other_errors() {
    for error in [gio::DBusError::AccessDenied, gio::DBusError::NoReply] {
        let mut count = 0;
        let result = register_session(|_| {
            count += 1;
            Err(gio::glib::Error::new(error, "failed"))
        });
        assert!(result.unwrap_err().matches(error));
        assert_eq!(count, 1);
    }
}

// A GDM login has a user bus before it has a Wayland socket. Directly
// launched clients already get the socket, but D-Bus services need it too.
pub struct GraphicalSession;

fn command(program: &str, args: &[&str]) -> bool {
    std::process::Command::new("/usr/bin/timeout")
        .args(["-k", "1", "3", program])
        .args(args)
        .status()
        .is_ok_and(|s| s.success())
}

pub fn activate(
    socket: &std::ffi::OsStr,
    direct: bool,
    x11: Option<&crate::x11::Endpoint>,
) -> Option<GraphicalSession> {
    let login = direct && std::env::var("LATERSTEP_SESSION").as_deref() == Ok("1");
    let test = cfg!(feature = "smoke-test") && std::env::var_os("LATERSTEP_LOGIN_TEST").is_some();
    if !login && !test {
        return None;
    }
    let display = format!("WAYLAND_DISPLAY={}", socket.to_string_lossy());
    let mut args = vec![
        "XDG_CURRENT_DESKTOP=LaterStep",
        "XDG_SESSION_TYPE=wayland",
        &display,
    ];
    // Publish module names, never private socket paths. IBus discovers its
    // login socket using WAYLAND_DISPLAY and the standard address file.
    let modules: Vec<_> = crate::appearance::get()
        .vars()
        .filter(|(k, _)| {
            matches!(
                *k,
                "GTK_IM_MODULE" | "QT_IM_MODULE" | "QT_IM_MODULES" | "XMODIFIERS"
            )
        })
        .map(|(k, v)| format!("{k}={}", v.to_string_lossy()))
        .collect();
    args.extend(modules.iter().map(String::as_str));
    let (xdisplay, authority);
    if let Some(endpoint) = x11 {
        if let Some(auth) = &endpoint.auth {
            xdisplay = format!("DISPLAY={}", endpoint.name);
            authority = format!("XAUTHORITY={}", auth.display());
            args.extend([xdisplay.as_str(), authority.as_str()]);
        }
    }
    if login {
        args.insert(0, "--systemd");
    }
    if !command("/usr/bin/dbus-update-activation-environment", &args) {
        record("activation=failed");
        eprintln!("LaterStep: could not publish Wayland display to the activation bus");
        return None;
    }
    if !login {
        return None;
    }
    record("activation=ready");
    if !command(
        "/usr/bin/systemctl",
        &["--user", "--no-block", "start", "laterstep-session.target"],
    ) {
        record("session-target=failed");
        return None;
    }
    Some(GraphicalSession)
}

impl Drop for GraphicalSession {
    fn drop(&mut self) {
        if !command(
            "/usr/bin/systemctl",
            &["--user", "stop", "laterstep-session.target"],
        ) {
            record("session-stop=failed");
        }
    }
}

// Keep the agent in this logind session. A user service could instead inherit
// the display of another desktop running under the same account.
const AGENT: &str = "/usr/libexec/laterstep/polkit-mate-authentication-agent-1";

pub struct AuthAgent {
    child: std::process::Child,
    next_check: std::time::Instant,
}

fn manages_agent(direct: bool, session: Option<&str>, desktop: Option<&str>) -> bool {
    direct && session == Some("1") && desktop == Some("LaterStep")
}

impl AuthAgent {
    pub fn start(socket: &std::ffi::OsStr, direct: bool) -> Option<Self> {
        if !manages_agent(
            direct,
            std::env::var("LATERSTEP_SESSION").ok().as_deref(),
            std::env::var("XDG_CURRENT_DESKTOP").ok().as_deref(),
        ) {
            return None;
        }
        match Self::spawn(AGENT, socket) {
            Ok(agent) => {
                record("auth-agent=spawned");
                Some(agent)
            }
            Err(_) => {
                record("auth-agent=failed");
                None
            }
        }
    }

    fn spawn(program: &str, socket: &std::ffi::OsStr) -> std::io::Result<Self> {
        use std::process::{Command, Stdio};
        let child = Command::new(program)
            .env("WAYLAND_DISPLAY", socket)
            .env("GDK_BACKEND", "wayland")
            .env_remove("WAYLAND_SOCKET")
            .env_remove("WAYLAND_DEBUG")
            .env_remove("DISPLAY")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        Ok(Self {
            child,
            next_check: std::time::Instant::now(),
        })
    }

    // Check only on existing event-loop wakeups. Never retry in a loop when
    // another agent already owns the session's registration.
    pub fn exited(&mut self) -> bool {
        let now = std::time::Instant::now();
        if now < self.next_check {
            return false;
        }
        self.next_check = now + std::time::Duration::from_secs(5);
        if matches!(self.child.try_wait(), Ok(Some(_))) {
            record("auth-agent=exited");
            return true;
        }
        false
    }
}

impl Drop for AuthAgent {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
            let _ = self.child.wait();
            record("auth-agent=stopped");
        }
    }
}

#[test]
fn agent_only_for_laterstep_login() {
    assert!(manages_agent(true, Some("1"), Some("LaterStep")));
    assert!(!manages_agent(false, Some("1"), Some("LaterStep")));
    assert!(!manages_agent(true, None, Some("LaterStep")));
    for desktop in [None, Some("ubuntu:GNOME"), Some("MATE"), Some("KDE")] {
        assert!(!manages_agent(true, Some("1"), desktop));
    }
}

#[test]
fn auth_child_uses_private_display_and_is_reaped() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let probe = dir.path().join("agent");
    let ready = dir.path().join("ready");
    std::fs::write(
        &probe,
        r#"#!/bin/sh
test "$WAYLAND_DISPLAY" = test-socket && test "$GDK_BACKEND" = wayland &&
test -z "${DISPLAY+x}${WAYLAND_SOCKET+x}${WAYLAND_DEBUG+x}" || exit 1
touch "$(dirname "$0")/ready"
exec /bin/sleep 10
"#,
    )
    .unwrap();
    std::fs::set_permissions(&probe, std::fs::Permissions::from_mode(0o700)).unwrap();
    let agent = AuthAgent::spawn(probe.to_str().unwrap(), "test-socket".as_ref()).unwrap();
    let pid = agent.child.id();
    for _ in 0..100 {
        if ready.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(ready.exists());
    drop(agent);
    assert!(!std::path::Path::new(&format!("/proc/{pid}")).exists());
}
