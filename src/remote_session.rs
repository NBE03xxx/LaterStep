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
    Waiting(String, Handshake),
    Asking(Instant),
    Streaming,
}
// The helper enforces the timeouts. These monotonic estimates drive only the UI.
#[derive(Clone, Copy)]
enum Handshake {
    Listen(Instant),
    Auth(Instant),
    Retry { until: Instant, auth_end: Instant },
}

impl Handshake {
    fn next(self, event: &[u8], now: Instant) -> Option<Self> {
        match (self, event) {
            (Self::Listen(_), b"AUTH") => Some(Self::Auth(now + Duration::from_secs(180))),
            (Self::Auth(auth_end), b"RETRY") => Some(Self::Retry {
                until: auth_end.min(now + Duration::from_secs(90)),
                auth_end,
            }),
            (Self::Retry { auth_end, .. }, b"RESUME") => Some(Self::Auth(auth_end)),
            _ => None,
        }
    }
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
            .env("RDP_PROGRESS", "1")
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
    fn remaining(&self, now: Instant) -> Option<u64> {
        let end = match self {
            Stage::Waiting(_, Handshake::Listen(end) | Handshake::Auth(end))
            | Stage::Waiting(_, Handshake::Retry { until: end, .. })
            | Stage::Asking(end) => *end,
            _ => return None,
        };
        Some(
            end.saturating_duration_since(now)
                .as_nanos()
                .div_ceil(1_000_000_000) as u64,
        )
    }

    fn outcome(&self, reason: &str) -> &'static str {
        match reason {
            "RDP port busy" => "port_busy",
            "RDP wait expired" => "wait_expired",
            "RDP auth expired" => "auth_expired",
            "RDP retry expired" => "retry_expired",
            "RDP approval expired" => "approval_expired",
            "RDP ended" => match self {
                Stage::Starting => "start_failed",
                Stage::Waiting(_, Handshake::Listen(_)) => "request_failed",
                Stage::Waiting(..) => "auth_failed",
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
            use std::os::unix::process::ExitStatusExt;
            if matches!(self.stage, Stage::Starting) && status.code() == Some(21) {
                return Err(io::ErrorKind::AddrInUse.into());
            }
            if matches!(self.stage, Stage::Waiting(..))
                && (matches!(status.code(), Some(20 | 22))
                    || status.signal() == Some(libc::SIGALRM))
            {
                return Err(io::ErrorKind::TimedOut.into());
            }
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        let mut buf = [0; 85];
        let n = match self.socket.recv(&mut buf) {
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(false),
            other => other?,
        };
        let now = Instant::now();
        self.stage = match (&mut self.stage, &buf[..n]) {
            (Stage::Starting, data) if n == 84 && data.iter().all(u8::is_ascii_hexdigit) => {
                Stage::Waiting(
                    String::from_utf8_lossy(data).into_owned(),
                    Handshake::Listen(now + Duration::from_secs(300)),
                )
            }
            (Stage::Waiting(_, Handshake::Auth(_)), b"ASK") => {
                Stage::Asking(now + Duration::from_secs(30))
            }
            (Stage::Waiting(_, phase), event) => {
                *phase = phase.next(event, now).ok_or(io::ErrorKind::InvalidData)?;
                return Ok(true);
            }
            _ => return Err(io::ErrorKind::InvalidData.into()),
        };
        Ok(true)
    }
    pub fn labels(&self) -> Vec<String> {
        use crate::i18n::tr;
        match &self.stage {
            Stage::Waiting(data, phase) if self.details => vec![
                format!(
                    "{}   {:02}:{:02}",
                    tr(match phase {
                        Handshake::Listen(_) => "リモートアクセス  ·  接続待ち",
                        Handshake::Auth(_) => "リモートアクセス  ·  認証中",
                        Handshake::Retry { .. } => "リモートアクセス  ·  再接続待ち",
                    }),
                    self.seconds / 60,
                    self.seconds % 60
                ),
                format!(
                    "127.0.0.1:43389   /   laterstep   ·   {}×{}",
                    self.video.0, self.video.1
                ),
                tr("一時パスワード  ·  空白なしで入力（数字と小文字 a〜f）").into(),
                password_row(&data[..20]),
                tr("証明書の SHA-256  ·  上から全64桁を照合").into(),
                format!("1/2   {}", fingerprint_row(&data[20..52])),
                format!("2/2   {}", fingerprint_row(&data[52..])),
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
                Stage::Waiting(_, Handshake::Listen(_)) => "waiting",
                Stage::Waiting(_, Handshake::Auth(_)) => "auth",
                Stage::Waiting(_, Handshake::Retry { .. }) => "retry",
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
        if let Some(seconds) = self
            .cast
            .session
            .as_ref()
            .and_then(|s| s.stage.remaining(Instant::now()))
        {
            reply.push_str(&format!(" {seconds}"));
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
        let progress = s.poll();
        if let Some(seconds) = s.stage.remaining(Instant::now()) {
            if seconds != s.seconds {
                s.seconds = seconds;
                self.dirty |= s.details || matches!(s.stage, Stage::Asking(_));
            }
        }
        match progress {
            Err(e) => {
                let failed = matches!(s.stage, Stage::Starting);
                let reason = match (&s.stage, e.kind()) {
                    (Stage::Asking(_), io::ErrorKind::TimedOut) => "RDP approval expired",
                    (Stage::Starting, io::ErrorKind::AddrInUse) => "RDP port busy",
                    (Stage::Waiting(_, Handshake::Listen(_)), io::ErrorKind::TimedOut) => {
                        "RDP wait expired"
                    }
                    (Stage::Waiting(_, Handshake::Retry { .. }), io::ErrorKind::TimedOut) => {
                        "RDP retry expired"
                    }
                    (Stage::Waiting(_, Handshake::Auth(_)), io::ErrorKind::TimedOut) => {
                        "RDP auth expired"
                    }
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
            Stage::Waiting(
                String::new(),
                if mode == "waiting" {
                    Handshake::Listen(Instant::now())
                } else {
                    Handshake::Auth(Instant::now())
                },
            )
        },
        _dir: dir,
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
    fn only_display_connection_details_during_handshake() {
        let (socket, peer) = UnixDatagram::pair().unwrap();
        socket.set_nonblocking(true).unwrap();
        let mut session = Session {
            video: (1280, 720),
            child: Helper(Command::new("/bin/sleep").arg("10").spawn().unwrap()),
            socket,
            stage: Stage::Starting,
            _dir: tempfile::tempdir().unwrap(),
            details: true,
            pressed: None,
            seconds: 300,
        };
        let sample = "00ab123456789abcdef0";
        let fingerprint = "ABCDEF01".repeat(8);
        peer.send(format!("{sample}{fingerprint}").as_bytes())
            .unwrap();
        assert!(session.poll().unwrap());
        let rows = session.labels();
        assert!(rows[0].ends_with("05:00"));
        assert_eq!(rows[3].replace(' ', ""), sample);
        assert_eq!(
            [&rows[5][3..], &rows[6][3..]].concat().replace(' ', ""),
            fingerprint
        );
        session.details = false;
        peer.send(b"AUTH").unwrap();
        assert!(session.poll().unwrap());
        assert!(session.labels().is_empty());
        session.details = true;
        for event in ["RETRY", "RESUME"] {
            peer.send(event.as_bytes()).unwrap();
            assert!(session.poll().unwrap());
            assert_eq!(session.labels()[3..], rows[3..]);
        }
        peer.send(b"ASK").unwrap();
        assert!(session.poll().unwrap());
        assert!(session.labels().is_empty());
    }

    #[test]
    fn retry_never_extends_authentication() {
        let now = Instant::now();
        let at = |s| now + Duration::from_secs(s);
        let remaining = |phase, time| Stage::Waiting(String::new(), phase).remaining(time);
        let wait = Handshake::Listen(at(300));
        assert_eq!(remaining(wait, now), Some(300));
        assert_eq!(
            remaining(wait, at(299) + Duration::from_millis(999)),
            Some(1)
        );
        assert_eq!(remaining(wait, at(301)), Some(0));
        assert!(wait.next(b"RETRY", now).is_none());
        let auth = wait.next(b"AUTH", at(10)).unwrap();
        assert_eq!(remaining(auth, at(10)), Some(180));
        assert!(auth.next(b"AUTH", at(20)).is_none());
        let retry = auth.next(b"RETRY", at(20)).unwrap();
        assert_eq!(remaining(retry, at(20)), Some(90));
        let resumed = retry.next(b"RESUME", at(40)).unwrap();
        assert_eq!(remaining(resumed, at(40)), Some(150));
        let late = auth.next(b"RETRY", at(170)).unwrap();
        assert_eq!(remaining(late, at(170)), Some(20));
        assert_eq!(Stage::Streaming.remaining(now), None);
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
        let wait = Stage::Waiting(String::new(), Handshake::Listen(Instant::now()));
        let prompt = Stage::Asking(Instant::now());
        assert_eq!(Stage::Starting.outcome("RDP ended"), "start_failed");
        assert_eq!(wait.outcome("RDP wait expired"), "wait_expired");
        assert_eq!(wait.outcome("RDP ended"), "request_failed");
        let auth = Stage::Waiting(String::new(), Handshake::Auth(Instant::now()));
        assert_eq!(auth.outcome("RDP ended"), "auth_failed");
        assert_eq!(auth.outcome("RDP auth expired"), "auth_expired");
        assert_eq!(auth.outcome("RDP retry expired"), "retry_expired");
        assert_eq!(Stage::Starting.outcome("RDP port busy"), "port_busy");
        assert_eq!(prompt.outcome("requested"), "declined");
        assert_eq!(prompt.outcome("control center"), "declined");
        assert_eq!(prompt.outcome("RDP approval expired"), "approval_expired");
        assert_eq!(Stage::Streaming.outcome("RDP ended"), "disconnected");
        for reason in ["lock", "sleep", "settings", "local pointer", "requested"] {
            assert_eq!(Stage::Streaming.outcome(reason), "stopped");
        }
    }
}
