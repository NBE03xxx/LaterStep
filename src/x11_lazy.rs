//! Smithay 0.7 creates the listening socket and spawns "Xwayland" together.
//! Use its child-only PATH to wait on that same socket before exec. No proxy,
//! second display number, polling timer or changes to the session PATH.
use gio::glib::ffi::{g_poll, GPollFD, G_IO_IN};
use std::{
    env, fs,
    io::{self, Read, Write},
    os::unix::{fs::symlink, process::CommandExt},
    path::PathBuf,
    process::Command,
};

const REAL: &str = "/usr/bin/Xwayland";
const MARKER: &str = "LATERSTEP_X11_AUTH";

pub struct Listener {
    dir: tempfile::TempDir,
    pub auth: PathBuf,
    pub env: Vec<(&'static str, PathBuf)>,
}

impl Listener {
    pub fn new() -> io::Result<Self> {
        fs::metadata(REAL)?;
        let dir = tempfile::Builder::new()
            .prefix("laterstep-x11-")
            .tempdir_in(gio::glib::user_runtime_dir())?;
        symlink(env::current_exe()?, dir.path().join("Xwayland"))?;
        let auth = dir.path().join("Xauthority");
        let env = vec![("PATH", dir.path().to_owned()), (MARKER, auth.clone())];
        Ok(Self { dir, auth, env })
    }

    pub fn authorize(&self, number: u32) -> io::Result<[u8; 16]> {
        // Xauthority record: FamilyWild, empty host, exact display number.
        let mut key = [0u8; 16];
        fs::File::open("/dev/urandom")?.read_exact(&mut key)?;
        let mut file = tempfile::NamedTempFile::new_in(self.dir.path())?;
        file.write_all(&u16::MAX.to_be_bytes())?;
        for field in [
            b"".as_slice(),
            number.to_string().as_bytes(),
            b"MIT-MAGIC-COOKIE-1",
            &key,
        ] {
            file.write_all(&(field.len() as u16).to_be_bytes())?;
            file.write_all(field)?;
        }
        file.persist(&self.auth)?;
        Ok(key)
    }
}

pub fn is_helper() -> bool {
    env::args_os().next().as_deref() == Some(std::ffi::OsStr::new("Xwayland"))
        && env::var_os(MARKER).is_some()
}

pub fn wait() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    let auth = PathBuf::from(env::var_os(MARKER).ok_or("no Xauthority")?);
    let listen = args
        .windows(2)
        .find(|a| a[0] == "-listenfd")
        .ok_or("no listener")?;
    let listen = listen[1].parse::<i32>()?;
    let wayland = env::var("WAYLAND_SOCKET")?.parse::<i32>()?;
    if listen < 3 || wayland < 3 {
        return Err("invalid inherited socket".into());
    }
    let mut fds = [
        GPollFD {
            fd: listen,
            events: G_IO_IN as u16,
            revents: 0,
        },
        GPollFD {
            fd: wayland,
            events: 0,
            revents: 0,
        },
    ];
    // SAFETY: both records are initialized and live throughout each poll.
    while unsafe { g_poll(fds.as_mut_ptr(), fds.len() as u32, -1) } < 0 {
        let err = io::Error::last_os_error();
        if err.kind() != io::ErrorKind::Interrupted {
            return Err(err.into());
        }
    }
    // Parent disconnected before the first X client. Leave the queue untouched.
    if fds[1].revents != 0 || fds[0].revents & G_IO_IN as u16 == 0 {
        return Ok(());
    }
    fs::metadata(&auth)?;
    Err(Command::new(REAL)
        .args(args)
        .args(["-nolisten", "tcp", "-auth"])
        .arg(auth)
        .env_remove(MARKER)
        .env("PATH", "/usr/bin:/bin")
        .exec()
        .into())
}
