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
