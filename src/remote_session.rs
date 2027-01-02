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
struct Helper(Child);

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

// The preset key is stable across languages. The cap applies to the longer edge.
const QUALITIES: [(&str, i32); 4] = [
    ("light", 1024),
    ("standard", 1280),
    ("high", 1920),
    ("native", 4096),
];
pub const STANDARD: usize = 1;

pub fn quality_index(name: &str) -> Option<usize> {
    QUALITIES.iter().position(|&(key, _)| key == name)
}

pub fn read_quality(path: &std::path::Path) -> usize {
    let file = gio::glib::KeyFile::new();
    file.load_from_file(path, gio::glib::KeyFileFlags::NONE)
        .and_then(|_| file.string("RemoteAccess", "Quality"))
        .ok()
        .and_then(|name| quality_index(&name))
        .unwrap_or(STANDARD)
}

// The planar bitmap encoder requires a multiple of four pixels per row.
// Derive height from the aligned width, never from a fixed aspect ratio.
fn video_size((w, h): (i32, i32), quality: usize) -> Option<(i32, i32)> {
    if !(200..=4096).contains(&w) || !(200..=2160).contains(&h) {
        return None;
    }
    let edge = w.max(h);
    let limit = edge.min(QUALITIES.get(quality)?.1);
    let width = (w * limit / edge) / 4 * 4;
    let height = (h * width + w / 2) / w;
    (width >= 200 && height >= 200).then_some((width, height))
}

pub struct Session {
    pub video: (i32, i32),
    child: Helper,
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
        exe.is_file() && dir.join("server.py").is_file() && dir.join("rdp.so").is_file()
    })
}

// Input has already been checked for ASCII hex on the private socket.
fn password_row(hex: &str) -> String {
    format!(
        "{}  {}  {}  {}  {}",
        &hex[..4],
        &hex[4..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..]
    )
}

fn fingerprint_row(hex: &str) -> String {
    format!(
        "{}  {}  {}  {}",
        &hex[..8],
        &hex[8..16],
        &hex[16..24],
        &hex[24..]
    )
}

impl Session {
    fn start(video: (i32, i32)) -> io::Result<Self> {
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
            .arg(video.0.to_string())
            .arg(video.1.to_string())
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
            video,
            child: Helper(child),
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
    pub fn outcome(&self, reason: &str) -> &'static str {
        self.stage.outcome(reason)
    }

    pub fn stop(mut self) {
        if !matches!(self.stage, Stage::Streaming) || !matches!(self.child.0.try_wait(), Ok(None)) {
            return;
        }
        // This child has not been reaped, so its PID cannot be reused. Older
        // helpers exit on TERM. New helpers stop forwarding and paint a solid
        // frame. Never wait for the network on the compositor thread.
        if unsafe { libc::kill(self.child.0.id() as _, libc::SIGTERM) } != 0 {
            return;
        }
        let deadline = Instant::now() + Duration::from_millis(500);
        let mut helper = self.child;
        // Dropping the closure also kills and reaps on a spawn failure.
        let _ = std::thread::Builder::new()
            .name("rdp-stop".into())
            .spawn(move || {
                while Instant::now() < deadline && matches!(helper.0.try_wait(), Ok(None)) {
                    std::thread::sleep(Duration::from_millis(10));
                }
                drop(helper);
            });
    }
}
impl Stage {
    fn outcome(&self, reason: &str) -> &'static str {
        match reason {
            "RDP wait expired" => "wait_expired",
            "RDP approval expired" => "approval_expired",
            "RDP ended" => match self {
                Stage::Starting => "start_failed",
                Stage::Waiting(_) => "auth_failed",
                _ => "disconnected",
            },
            "requested" | "control center" if matches!(self, Stage::Asking(_)) => "declined",
            "requested" | "settings" | "control center" | "local pointer" | "local keyboard"
            | "sleep" | "lock" | "session paused" | "logout" => "stopped",
            _ => "disconnected",
        }
    }
}
impl Session {
    fn poll(&mut self) -> io::Result<bool> {
        if matches!(self.stage, Stage::Asking(end) if Instant::now() >= end) {
            return Err(io::ErrorKind::TimedOut.into());
        }
        if let Some(status) = self.child.0.try_wait()? {
            // Exit 20 is reserved for the initial accept deadline.
            if status.code() == Some(20) && matches!(self.stage, Stage::Waiting(_)) && !self.auth {
                return Err(io::ErrorKind::TimedOut.into());
            }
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
                format!(
                    "RDP   127.0.0.1:43389   /   laterstep   ·   {}×{}",
                    self.video.0, self.video.1
                ),
                format!(
                    "{}   {}",
                    if en {
                        "Password (no spaces)"
                    } else {
                        "パスワード（空白なし）"
                    },
                    password_row(&data[..20])
                ),
                format!("SHA-256  1/2   {}", fingerprint_row(&data[20..52])),
                format!("SHA-256  2/2   {}", fingerprint_row(&data[52..])),
                crate::i18n::tr("接続情報を隠す").into(),
                crate::i18n::tr("待受・共有を停止").into(),
            ],
            Stage::Starting => vec!["RDP …".into()],
            _ => vec![],
        }
    }
}
impl App {
    pub fn show_rdp_details(&mut self, visible: bool) {
        if let Some(s) = self.cast.session.as_mut() {
            s.details = visible;
            self.dirty = true;
        }
    }
    pub fn package_idle(&self) -> bool {
        !self.cast.managing
            && self.cast.share_lock.is_none()
            && !self.cast.active
            && self.cast.session.is_none()
            && self.cast.request.is_none()
            && self.cast.input.is_none()
            && !self.cast.paused
            && !self.lock.requested
            && !self.lock.sleeping
            && !self.lock.active
            && !self.layout.is_empty()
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
            || !self.package_idle()
            || self.shell.menu.is_some()
            || self.shell.launcher.is_some()
            || self.drag.is_some()
            || self.picker.is_some()
        {
            return "busy";
        }
        "idle"
    }
    pub fn rdp_settings_state(&self) -> &'static str {
        if self.package_idle() && (!self.cast.allow_session || !installed()) {
            return "absent";
        }
        match self.rdp_state() {
            "idle" => self.cast.last_rdp.unwrap_or("idle"),
            state => state,
        }
    }
    pub fn set_rdp_source(&mut self, size: (i32, i32)) {
        if self.cast.source_size != Some(size) && self.cast.session.is_some() {
            self.stop_cast("output resized");
        }
        self.cast.source_size = Some(size);
    }

    pub fn rdp_settings_reply(&self) -> String {
        let mut reply = format!(
            "{} {}",
            self.rdp_settings_state(),
            QUALITIES[self.cast.quality].0
        );
        for index in 0..QUALITIES.len() {
            let (w, h) = self
                .cast
                .source_size
                .and_then(|s| video_size(s, index))
                .unwrap_or_default();
            reply.push_str(&format!(" {w}x{h}"));
        }
        reply
    }

    pub fn start_session_rdp(&mut self) {
        let Some(video) = self
            .cast
            .source_size
            .and_then(|s| video_size(s, self.cast.quality))
        else {
            self.cast.last_rdp = Some("start_failed");
            return;
        };
        if self.rdp_state() != "idle" || !self.cast.acquire_share() {
            return;
        }
        if !installed() {
            self.cast.share_lock = None;
            return;
        }
        self.cast.last_rdp = None;
        match Session::start(video) {
            Ok(s) => {
                self.cast.session = Some(s);
                self.dirty = true;
            }
            Err(_) => {
                self.cast.share_lock = None;
                self.cast.last_rdp = Some("start_failed");
                self.local_notice("LaterStep RDP", "遠隔接続の待受を開始できませんでした。");
            }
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
            Err(e) => {
                let failed = matches!(s.stage, Stage::Starting);
                let reason = match (&s.stage, e.kind()) {
                    (Stage::Asking(_), io::ErrorKind::TimedOut) => "RDP approval expired",
                    (Stage::Waiting(_), io::ErrorKind::TimedOut) => "RDP wait expired",
                    _ => "RDP ended",
                };
                self.stop_cast(reason);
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

// Exercise the real grant, stream, EIS and revocation paths on a nested
// display. A private socket stands in for the peer. No network or credentials.
#[cfg(feature = "smoke-test")]
pub fn check_sleep(app: &mut App, mode: &str) {
    use std::sync::atomic::Ordering;
    let (socket, _peer) = UnixDatagram::pair().unwrap();
    let asking = matches!(mode, "permission" | "view" | "control");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_owned();
    app.cast.allow_session = true;
    app.cast.session = Some(Session {
        video: (1280, 800),
        child: Helper(Command::new("/bin/sleep").arg("30").spawn().unwrap()),
        socket,
        stage: if asking {
            Stage::Asking(Instant::now() + Duration::from_secs(30))
        } else {
            Stage::Waiting(String::new())
        },
        _dir: dir,
        auth: mode != "waiting",
        details: false,
        pressed: Some(true),
        seconds: 30,
    });
    let mut request = portal::Request::local_rdp();
    let revoked = request.revoked.clone();
    if asking {
        request.control = mode == "control";
        app.cast.output = Some(app.layout[0].0.clone());
        app.cast.request = Some(request);
        if mode != "permission" {
            app.cast.active = true;
            assert!(app.begin_cast(1280, 800));
            assert_eq!(app.cast.desktop.is_some(), mode == "control");
        }
    }
    assert_eq!(app.rdp_state(), mode);
    assert!(!app.package_idle());
    app.sleep_event(true, None);
    assert!(app.lock.active && app.lock.input_blocked());
    assert_eq!(revoked.load(Ordering::Acquire), asking);
    assert!(!path.exists());
    app.sleep_event(false, None);
    assert!(app.lock.active && app.lock.input_blocked());
    assert_eq!(app.rdp_state(), "busy");
    assert_eq!(app.cast.last_rdp, Some("stopped"));
    assert!(!app.cast.active && app.cast.session.is_none() && app.cast.request.is_none());
    assert!(app.cast.stream.is_none() && app.cast.input.is_none() && app.cast.desktop.is_none());
    println!("PASS sleep revoked {mode}");
}

#[cfg(test)]
mod tests {
    #[test]
    fn quality_follows_physical_output() {
        for (source, sizes) in [
            (
                (2560, 1600),
                [(1024, 640), (1280, 800), (1920, 1200), (2560, 1600)],
            ),
            (
                (2560, 1440),
                [(1024, 576), (1280, 720), (1920, 1080), (2560, 1440)],
            ),
        ] {
            for (index, expected) in sizes.into_iter().enumerate() {
                assert_eq!(video_size(source, index), Some(expected));
            }
        }
        assert_eq!(video_size((1920, 1080), 1), Some((1280, 720)));
        assert_eq!(video_size((1600, 1200), 1), Some((1280, 960)));
        assert_eq!(video_size((1080, 1920), 1), Some((720, 1280)));
        assert_eq!(video_size((816, 587), 2), Some((816, 587)));
        assert_eq!(video_size((1366, 768), 3), Some((1364, 767)));
        assert_eq!(video_size((4096, 2160), 3), Some((4096, 2160)));
        assert_eq!(video_size((4097, 2160), 0), None);
        assert_eq!(video_size((0, 0), 0), None);
        assert_eq!(video_size((1024, 768), 4), None);
    }

    use super::*;

    #[test]
    fn package_operation_and_sharing_are_mutually_exclusive() {
        let mut cast = crate::share::Cast::new(None, false);
        cast.managing = true;
        assert!(!cast.acquire_share());
        cast.managing = false;
        assert!(cast.acquire_share());
        let directory = std::env::current_exe().unwrap();
        let update = std::fs::File::open(directory.parent().unwrap()).unwrap();
        assert!(matches!(
            update.try_lock(),
            Err(std::fs::TryLockError::WouldBlock)
        ));
    }

    #[test]
    fn unresponsive_stream_is_reaped_without_waiting_on_the_desktop() {
        use std::io::Read;
        let mut child = Helper(
            Command::new("/bin/sh")
                .args(["-c", "trap '' TERM; printf .; exec /bin/sleep 15"])
                .stdout(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        child.0.stdout.take().unwrap().read_exact(&mut [0]).unwrap();
        let proc = std::path::PathBuf::from(format!("/proc/{}", child.0.id()));
        let (socket, _peer) = UnixDatagram::pair().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().to_owned();
        let session = Session {
            video: (1280, 800),
            child,
            socket,
            stage: Stage::Streaming,
            _dir: dir,
            auth: true,
            details: false,
            pressed: None,
            seconds: 0,
        };
        let start = Instant::now();
        session.stop();
        assert!(!path.exists() && proc.exists());
        while proc.exists() && start.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!proc.exists());
    }

    #[test]
    fn group_password_for_manual_entry_only() {
        let sample = "00ab123456789abcdef0";
        let display = password_row(sample);
        assert_eq!(display, "00ab  1234  5678  9abc  def0");
        assert_eq!(display.replace(' ', ""), sample);
    }

    #[test]
    fn display_preserves_all_certificate_digits() {
        let row = "00112233445566778899AABBCCDDEEFF";
        assert_eq!(
            fingerprint_row(row),
            "00112233  44556677  8899AABB  CCDDEEFF"
        );
    }

    #[test]
    fn distinguish_local_stops_deadlines_and_transport_failures() {
        let wait = Stage::Waiting(String::new());
        let prompt = Stage::Asking(Instant::now());
        assert_eq!(Stage::Starting.outcome("RDP ended"), "start_failed");
        assert_eq!(wait.outcome("RDP wait expired"), "wait_expired");
        assert_eq!(wait.outcome("RDP ended"), "auth_failed");
        assert_eq!(prompt.outcome("requested"), "declined");
        assert_eq!(prompt.outcome("control center"), "declined");
        assert_eq!(prompt.outcome("RDP approval expired"), "approval_expired");
        assert_eq!(Stage::Streaming.outcome("RDP ended"), "disconnected");
        for reason in ["lock", "sleep", "settings", "local pointer", "requested"] {
            assert_eq!(Stage::Streaming.outcome(reason), "stopped");
        }
    }
}
