// Explicit, output-scoped PipeWire prototype for nested and direct outputs.
use crate::outputs::Result;
use smithay::backend::{
    allocator::Fourcc,
    renderer::{
        gles::{GlesRenderer, GlesTarget},
        ExportMem, Texture,
    },
};
use std::{
    io::Write,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

type Latest = Arc<Mutex<Option<Vec<u8>>>>;
type Mapping = <GlesRenderer as ExportMem>::TextureMapping;

const FRAME_PERIOD: Duration = Duration::from_millis(100);
const REPEAT_PERIOD: Duration = Duration::from_secs(1);

pub struct Stream {
    size: (i32, i32),
    child: Child,
    worker: Option<JoinHandle<()>>,
    latest: Latest,
    private: bool,
}

// A private stream has one reader from the start. Rate-limit consecutive
// changes, but don't make the first change after a pause wait for a tick.
fn private_wait(changed: Option<Duration>, sent: Option<Duration>, pending: bool) -> Duration {
    if pending {
        FRAME_PERIOD.saturating_sub(changed.unwrap_or(FRAME_PERIOD))
    } else {
        REPEAT_PERIOD.saturating_sub(sent.unwrap_or_default())
    }
}

#[test]
fn private_stream_wakes_for_changes_but_caps_continuous_motion() {
    let recent = Some(Duration::from_millis(20));
    assert_eq!(private_wait(None, None, true), Duration::ZERO);
    assert_eq!(private_wait(None, None, false), REPEAT_PERIOD);
    assert_eq!(
        private_wait(recent, recent, true),
        Duration::from_millis(80)
    );
    assert_eq!(
        private_wait(recent, recent, false),
        Duration::from_millis(980)
    );
    // A keepalive must not postpone the next interactive frame.
    assert_eq!(
        private_wait(Some(REPEAT_PERIOD), recent, true),
        Duration::ZERO
    );
    assert_eq!(
        private_wait(recent, Some(REPEAT_PERIOD), false),
        Duration::ZERO
    );
}

fn send_frame(rdp: bool, changed: bool, age: Duration, elapsed: Option<Duration>) -> bool {
    !rdp || changed
        || age < Duration::from_secs(1)
        || elapsed.is_none_or(|d| d >= Duration::from_secs(1))
}

#[test]
fn only_idle_rdp_repeats_are_throttled() {
    let active = Duration::from_secs(2);
    let recent = Some(Duration::from_millis(100));
    assert!(send_frame(false, false, active, recent));
    assert!(send_frame(true, false, Duration::ZERO, recent));
    assert!(send_frame(true, true, active, recent));
    assert!(send_frame(true, false, active, None));
    assert!(!send_frame(true, false, active, recent));
    assert!(send_frame(
        true,
        false,
        active,
        Some(Duration::from_secs(1))
    ));
}

impl Stream {
    fn start(width: i32, height: i32, rdp: bool, target: Option<(i32, i32)>) -> Result<Self> {
        let private = target.is_some();
        // Bound both the readback and the parser's frame size.
        if width <= 0 || height <= 0 || i64::from(width) * i64::from(height) > 4096 * 2160 {
            return Err("unsupported sharing resolution".into());
        }
        let name = format!("LaterStep-{}", std::process::id());
        let properties = format!(
            "stream-properties=props,node.name={name},media.class=Video/Source,node.always-process=true"
        );
        let mut command = Command::new(if private {
            "/usr/bin/gst-launch-1.0"
        } else {
            "gst-launch-1.0"
        });
        command.args([
            "-q",
            "fdsrc",
            "fd=0",
            "!",
            "rawvideoparse",
            "format=rgbx",
            &format!("width={width}"),
            &format!("height={height}"),
            "framerate=10/1",
            "!",
        ]);
        if let Some((tw, th)) = target {
            // A session helper must not publish desktop pixels on the shared graph.
            command
                .args([
                    "videoconvert",
                    "!",
                    "videoscale",
                    "add-borders=false",
                    "!",
                    &format!(
                        "video/x-raw,format=BGRx,width={tw},height={th},pixel-aspect-ratio=1/1"
                    ),
                    "!",
                    "fdsink",
                    "fd=1",
                    "sync=false",
                ])
                .stdout(Stdio::piped());
        } else {
            command
                .args([
                    "pipewiresink",
                    "mode=provide",
                    "sync=false",
                    "use-bufferpool=false",
                    &properties,
                ])
                .stdout(Stdio::null());
        }
        let mut child = command.stdin(Stdio::piped()).spawn()?;
        let mut input = child.stdin.take().unwrap();
        let mut stream = Self {
            size: (width, height),
            child,
            worker: None,
            latest: Default::default(),
            private,
        };
        let pending = Arc::downgrade(&stream.latest);
        // Never wait for a consumer in the compositor. Repeat the latest frame
        // for late joiners without waking the renderer on an idle desktop.
        stream.worker = Some(thread::Builder::new().name("screencast".into()).spawn(
            move || {
                let mut current = None;
                let mut sent: Option<Instant> = None;
                let mut last_change: Option<Instant> = None;
                let joined = Instant::now();
                loop {
                    let start = Instant::now();
                    let Some(slot) = pending.upgrade() else {
                        break;
                    };
                    let mut queued = slot.lock().unwrap();
                    if private {
                        let wait = private_wait(
                            last_change.map(|t| start.duration_since(t)),
                            sent.map(|t| start.duration_since(t)),
                            queued.is_some(),
                        );
                        if !wait.is_zero() {
                            drop(queued);
                            drop(slot);
                            thread::park_timeout(wait);
                            continue;
                        }
                    }
                    let pending_frame = queued.take();
                    drop(queued);
                    drop(slot);
                    let changed = pending_frame.is_some();
                    if changed {
                        last_change = Some(start);
                        current = pending_frame;
                    }
                    if let Some(frame) = &current {
                        // Keep the initial burst for PipeWire node discovery. A
                        // quiet RDP stream still needs a heartbeat before the
                        // receiver's five-second timeout. Never delay new frames.
                        if send_frame(
                            rdp,
                            changed,
                            start.duration_since(joined),
                            sent.map(|last| start.duration_since(last)),
                        ) {
                            if input.write_all(frame).is_err() {
                                break;
                            }
                            sent = Some(start);
                        }
                    }
                    if !private {
                        thread::sleep(FRAME_PERIOD.saturating_sub(start.elapsed()));
                    }
                }
            },
        )?);
        if !private {
            println!("share node={name} size={width}x{height}");
        }
        Ok(stream)
    }

    fn publish(&self, frame: Vec<u8>) {
        *self.latest.lock().unwrap() = Some(frame);
        if self.private {
            if let Some(worker) = &self.worker {
                worker.thread().unpark();
            }
        }
    }

    #[cfg(feature = "kms")]
    pub fn pixman(&self, bytes: &[u8], stride: usize) {
        let mut frame = Vec::with_capacity(self.size.0 as usize * self.size.1 as usize * 4);
        for row in bytes.chunks_exact(stride).take(self.size.1 as usize) {
            for p in row[..self.size.0 as usize * 4].chunks_exact(4) {
                frame.extend_from_slice(&[p[2], p[1], p[0], 255]);
            }
        }
        self.publish(frame);
    }
    pub fn check(&mut self) -> Result<()> {
        if self.worker.as_ref().is_some_and(|w| w.is_finished()) {
            return Err("screen sharing writer stopped".into());
        }
        if let Some(status) = self.child.try_wait()? {
            return Err(format!("screen sharing helper exited: {status}").into());
        }
        Ok(())
    }
    pub fn copy(&mut self, renderer: &mut GlesRenderer, fb: &GlesTarget<'_>) -> Result<Mapping> {
        let size = fb.size();
        if (size.w, size.h) != self.size {
            return Err("frame size changed".into());
        }
        Ok(renderer.copy_framebuffer(
            fb,
            smithay::utils::Rectangle::from_size(size),
            Fourcc::Abgr8888,
        )?)
    }

    pub fn submit(&self, renderer: &mut GlesRenderer, pixels: Mapping, flip: bool) -> Result<()> {
        let data = renderer.map_texture(&pixels)?;
        if !flip {
            self.publish(data.to_vec());
            return Ok(());
        }
        let mut frame = Vec::with_capacity(data.len());
        for row in data.chunks_exact(self.size.0 as usize * 4).rev() {
            frame.extend_from_slice(row);
        }
        self.publish(frame);
        Ok(())
    }
}
impl Drop for Stream {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        self.latest = Default::default();
        if let Some(worker) = self.worker.take() {
            worker.thread().unpark();
            let _ = worker.join();
        }
    }
}

#[test]
fn refuse_invalid_frame_sizes_before_launch() {
    for (width, height) in [(0, 720), (1280, -1), (4096, 2161), (i32::MAX, i32::MAX)] {
        assert!(Stream::start(width, height, false, None).is_err());
    }
}

pub struct Cast {
    #[cfg(feature = "remote-session")]
    pub allow_session: bool,
    #[cfg(feature = "remote-session")]
    pub source_size: Option<(i32, i32)>,
    #[cfg(feature = "remote-session")]
    pub quality: usize,
    #[cfg(feature = "remote-session")]
    pub managing: bool,
    #[cfg(feature = "remote-session")]
    pub share_lock: Option<std::fs::File>,
    #[cfg(feature = "remote-session")]
    pub last_rdp: Option<&'static str>,
    #[cfg(feature = "remote-session")]
    pub session: Option<crate::remote_session::Session>,
    #[cfg(feature = "remote-preview")]
    pub input: Option<crate::remote::Input>,
    // Set only for an approved, authenticated session. Portal clients
    // keep their existing application-only input scope.
    #[cfg(feature = "remote-preview")]
    pub desktop: Option<crate::outputs::Area>,
    automatic: bool,
    pub output: Option<String>,
    pub active: bool,
    pub stream: Option<Stream>,
    pub request: Option<crate::portal::Request>,
    pub paused: bool,
}
impl Cast {
    pub fn new(output: Option<String>, portal: bool) -> Self {
        Self {
            #[cfg(feature = "remote-preview")]
            input: None,
            #[cfg(feature = "remote-preview")]
            desktop: None,
            #[cfg(feature = "remote-session")]
            allow_session: false,
            #[cfg(feature = "remote-session")]
            source_size: None,
            #[cfg(feature = "remote-session")]
            quality: crate::remote_session::STANDARD,
            #[cfg(feature = "remote-session")]
            managing: false,
            #[cfg(feature = "remote-session")]
            share_lock: None,
            #[cfg(feature = "remote-session")]
            last_rdp: None,
            #[cfg(feature = "remote-session")]
            session: None,
            automatic: output.is_none(),
            active: output.is_some() && !portal,
            output,
            stream: None,
            request: None,
            paused: false,
        }
    }
    #[cfg(feature = "remote-session")]
    pub fn acquire_share(&mut self) -> bool {
        if self.managing {
            return false;
        }
        // Same persistent directory as the updater. Never block the compositor.
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let Ok(file) = std::fs::File::open(exe.with_file_name(".")) else {
            return false;
        };
        if file.try_lock_shared().is_err() {
            return false;
        }
        self.share_lock = Some(file);
        true
    }
    pub fn automatic(&self) -> bool {
        self.automatic
    }
    pub fn target(&self) -> Option<&str> {
        self.output.as_deref().filter(|_| self.active)
    }
    pub fn asking(&self) -> bool {
        self.request.is_some() && !self.active
    }
}
impl crate::App {
    pub fn stop_cast(&mut self, reason: &str) {
        #[cfg(feature = "remote-preview")]
        if matches!(
            reason,
            "lock" | "logout" | "sleep" | "session paused" | "control center"
        ) {
            crate::remote::cancel_wait();
        }
        #[cfg(feature = "remote-session")]
        if let Some(session) = self.cast.session.take() {
            self.cast.last_rdp = Some(session.outcome(reason));
            session.stop();
            self.dirty = true;
        }
        if self.cast.active || self.cast.request.is_some() {
            if let Some(r) = &self.cast.request {
                r.revoked.store(true, std::sync::atomic::Ordering::Release);
            }
            #[cfg(feature = "remote-preview")]
            self.release_remote();
            self.cast.active = false;
            self.cast.stream = None;
            self.cast.request = None;
            self.dirty = true;
            eprintln!("share stopped: {reason}");
        }
        #[cfg(feature = "remote-session")]
        {
            self.cast.share_lock = None;
        }
    }
    pub fn begin_cast(&mut self, w: i32, h: i32) -> bool {
        if self.cast.stream.is_some() {
            return false;
        }
        if self
            .cast
            .request
            .as_ref()
            .is_some_and(|r| r.revoked.load(std::sync::atomic::Ordering::Acquire))
        {
            self.stop_cast("revoked");
            return false;
        }
        let rdp = cfg!(feature = "remote-preview")
            && self.cast.request.as_ref().is_some_and(|r| r.devices != 0)
            && std::env::var("LATERSTEP_RDP_PREVIEW").as_deref() == Ok("1");
        let private = self
            .cast
            .request
            .as_ref()
            .is_some_and(|r| r.ready.is_none());
        let target = if private {
            #[cfg(feature = "remote-session")]
            {
                let Some(session) = self.cast.session.as_ref() else {
                    return false;
                };
                Some(session.video)
            }
            #[cfg(not(feature = "remote-session"))]
            return false;
        } else {
            None
        };
        match Stream::start(w, h, rdp || private, target) {
            Ok(s) => {
                self.cast.stream = Some(s);
                if let Some(req) = &self.cast.request {
                    let mut grant = crate::portal::Grant {
                        size: (w, h),
                        input: None,
                    };
                    if req.devices != 0 {
                        let i = self
                            .layout
                            .iter()
                            .position(|(name, _)| Some(name) == self.cast.output.as_ref())
                            .unwrap();
                        let area = self.areas[i];
                        grant.size = (area.size.w, area.size.h);
                        #[cfg(feature = "remote-preview")]
                        if req.control {
                            let Some((input, fd)) = crate::remote::Input::open(area, req.devices)
                            else {
                                self.stop_cast("input unavailable");
                                return false;
                            };
                            #[cfg(feature = "remote-session")]
                            if private && self.cast.session.is_some() {
                                self.cast.desktop = Some(area);
                                self.last_title = None;
                            }
                            self.cast.input = Some(input);
                            grant.input = Some(fd);
                        }
                    }
                    #[cfg(feature = "remote-session")]
                    if private {
                        let video = self
                            .cast
                            .stream
                            .as_mut()
                            .unwrap()
                            .child
                            .stdout
                            .take()
                            .unwrap();
                        if !self
                            .cast
                            .session
                            .as_mut()
                            .is_some_and(|s| s.grant(video, grant))
                        {
                            self.stop_cast("remote disconnected");
                            return false;
                        }
                        return true;
                    }
                    if !req.ready.as_ref().is_some_and(|tx| tx.send(grant).is_ok()) {
                        self.stop_cast("portal gone");
                        return false;
                    }
                }
                true
            }
            Err(e) => {
                self.stop_cast(&e.to_string());
                false
            }
        }
    }
}
