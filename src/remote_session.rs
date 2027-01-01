//! A single, locally initiated RDP connection. No public input service.
use crate::{portal, App};
use std::{
    io,
    os::{
        fd::{AsRawFd, OwnedFd},
        unix::net::UnixDatagram,
    },
    process::{Child, ChildStdout, Command, Stdio},
    time::{Duration, Instant},
};

extern "C" {
    fn ls_send_grant(socket: i32, video: i32, input: i32, width: i32, height: i32) -> i32;
}
enum Stage {
    Starting,
    Waiting(String),
    Asking(Instant),
    Streaming,
}
pub struct Session {
    child: Child,
    socket: UnixDatagram,
    stage: Stage,
    _dir: tempfile::TempDir,
    auth: bool,
    details: bool,
    pub pressed: Option<bool>,
    pub seconds: u64,
}

pub fn installed() -> bool {
    std::env::current_exe().is_ok_and(|exe| {
        let dir = exe.with_file_name("rdp");
        dir.join("server.py").is_file() && dir.join("rdp.so").is_file()
    })
}

impl Session {
    fn start() -> io::Result<Self> {
        let path = std::env::current_exe()?.with_file_name("rdp/server.py");
        let runtime = std::env::var_os("XDG_RUNTIME_DIR").ok_or(io::ErrorKind::NotFound)?;
        let dir = tempfile::Builder::new()
            .prefix("laterstep-rdp-")
            .tempdir_in(runtime)?;
        let (socket, endpoint) = UnixDatagram::pair()?;
        socket.set_nonblocking(true)?;
        let child = Command::new("/usr/bin/python3")
            .arg("-I")
            .arg(path)
            .arg("--session")
            .arg(dir.path())
            .arg(std::process::id().to_string())
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("WLOG_LEVEL", "OFF")
            .env("HOME", dir.path())
            .env("LANG", "C.UTF-8")
            .stdin(Stdio::from(OwnedFd::from(endpoint)))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        Ok(Self {
            child,
            socket,
            stage: Stage::Starting,
            _dir: dir,
            auth: false,
            details: true,
            pressed: None,
            seconds: 30,
        })
    }
    pub fn grant(&mut self, video: ChildStdout, grant: portal::Grant) -> bool {
        if !matches!(self.stage, Stage::Asking(end) if Instant::now() < end) {
            return false;
        }
        let (w, h) = grant.size;
        let input = grant.input.as_ref().map_or(-1, AsRawFd::as_raw_fd);
        // sendmsg copies the descriptors before these owned handles are dropped.
        if unsafe { ls_send_grant(self.socket.as_raw_fd(), video.as_raw_fd(), input, w, h) } != 1 {
            return false;
        }
        self.stage = Stage::Streaming;
        true
    }
    fn poll(&mut self) -> io::Result<bool> {
        if self.child.try_wait()?.is_some()
            || matches!(self.stage, Stage::Asking(end) if Instant::now() >= end)
        {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        let mut buf = [0; 85];
        let n = match self.socket.recv(&mut buf) {
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(false),
            other => other?,
        };
        if matches!(self.stage, Stage::Waiting(_)) && &buf[..n] == b"AUTH" && !self.auth {
            self.auth = true;
            return Ok(true);
        }
        self.stage = match (&self.stage, &buf[..n]) {
            (Stage::Starting, data) if n == 84 && data.iter().all(u8::is_ascii_hexdigit) => {
                Stage::Waiting(String::from_utf8_lossy(data).into_owned())
            }
            (Stage::Waiting(_), b"ASK") if self.auth => {
                Stage::Asking(Instant::now() + Duration::from_secs(30))
            }
            _ => return Err(io::ErrorKind::InvalidData.into()),
        };
        Ok(true)
    }
    pub fn labels(&self) -> Vec<String> {
        let en = crate::i18n::language() == "en";
        match &self.stage {
            Stage::Waiting(data) if self.details => vec![
                crate::i18n::tr(if self.auth {
                    "リモートアクセス  ·  認証中"
                } else {
                    "リモートアクセス  ·  接続待ち"
                })
                .into(),
                "RDP   127.0.0.1:43389   /   laterstep".into(),
                format!(
                    "{}   {}",
                    if en {
                        "One-time password"
                    } else {
                        "今回のパスワード"
                    },
                    &data[..20]
                ),
                format!("SHA256   {}", &data[20..52]),
                format!("               {}", &data[52..]),
                crate::i18n::tr("接続情報を隠す").into(),
                crate::i18n::tr("待受・共有を停止").into(),
            ],
            Stage::Starting => vec!["RDP …".into()],
            _ => vec![],
        }
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl App {
    pub fn show_rdp_details(&mut self, visible: bool) {
        if let Some(s) = self.cast.session.as_mut() {
            s.details = visible;
            self.dirty = true;
        }
    }
    pub fn rdp_state(&self) -> &'static str {
        if let Some(s) = &self.cast.session {
            return match s.stage {
                Stage::Starting => "starting",
                Stage::Waiting(_) if s.auth => "auth",
                Stage::Waiting(_) => "waiting",
                Stage::Asking(_) => "permission",
                Stage::Streaming if self.cast.input.is_some() => "control",
                Stage::Streaming => "view",
            };
        }
        if !self.cast.allow_session
            || self.cast.request.is_some()
            || self.cast.active
            || self.cast.paused
            || self.lock.requested
            || self.lock.sleeping
            || self.lock.active
            || self.layout.is_empty()
            || self.shell.menu.is_some()
            || self.shell.launcher.is_some()
            || self.drag.is_some()
            || self.picker.is_some()
        {
            return "busy";
        }
        "idle"
    }
    pub fn start_session_rdp(&mut self) {
        if self.rdp_state() != "idle" || !installed() {
            return;
        }
        match Session::start() {
            Ok(s) => {
                self.cast.session = Some(s);
                self.dirty = true;
            }
            Err(_) => self.local_notice("LaterStep RDP", "遠隔接続の待受を開始できませんでした。"),
        }
    }
    pub fn poll_session(&mut self) {
        let Some(s) = self.cast.session.as_mut() else {
            return;
        };
        if let Stage::Asking(end) = s.stage {
            let seconds = end.saturating_duration_since(Instant::now()).as_secs() + 1;
            if seconds != s.seconds {
                s.seconds = seconds;
                self.dirty = true;
            }
        }
        match s.poll() {
            Err(_) => {
                let failed = matches!(s.stage, Stage::Starting);
                self.stop_cast("RDP ended");
                if failed {
                    self.local_notice("LaterStep RDP", "遠隔接続の待受を開始できませんでした。")
                }
            }
            Ok(false) => (),
            Ok(true) => {
                if matches!(s.stage, Stage::Asking(_)) {
                    if self.shell.menu.is_some()
                        || self.shell.launcher.is_some()
                        || self.drag.is_some()
                        || self.picker.is_some()
                        || self.lock.active
                        || self.lock.requested
                        || self.lock.sleeping
                        || self.cast.paused
                        || self.layout.is_empty()
                        || self.cast.active
                        || self.cast.request.is_some()
                    {
                        self.stop_cast("RDP unavailable");
                        return;
                    }
                    self.cast.output = Some(self.layout[0].0.clone());
                    self.cast.request = Some(portal::Request::local_rdp());
                }
                self.dirty = true;
            }
        }
    }
}
