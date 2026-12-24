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

pub struct Stream {
    size: (i32, i32),
    child: Child,
    worker: Option<JoinHandle<()>>,
    latest: Latest,
}

impl Stream {
    pub fn start(width: i32, height: i32) -> Result<Self> {
        // Bound both the readback and the parser's frame size.
        if width <= 0 || height <= 0 || i64::from(width) * i64::from(height) > 4096 * 2160 {
            return Err("unsupported sharing resolution".into());
        }
        let name = format!("LaterStep-{}", std::process::id());
        let properties = format!(
            "stream-properties=props,node.name={name},media.class=Video/Source,node.always-process=true"
        );
        let mut child = Command::new("gst-launch-1.0")
            .args([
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
                "pipewiresink",
                "mode=provide",
                "sync=false",
                "use-bufferpool=false",
                &properties,
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()?;
        let mut input = child.stdin.take().unwrap();
        let mut stream = Self {
            size: (width, height),
            child,
            worker: None,
            latest: Default::default(),
        };
        let pending = Arc::downgrade(&stream.latest);
        // Never wait for a consumer in the compositor. Repeat the latest frame
        // for late joiners without waking the renderer on an idle desktop.
        stream.worker = Some(thread::Builder::new().name("screencast".into()).spawn(
            move || {
                let mut current = None;
                loop {
                    let start = Instant::now();
                    let Some(slot) = pending.upgrade() else {
                        break;
                    };
                    if let Some(frame) = slot.lock().unwrap().take() {
                        current = Some(frame);
                    }
                    drop(slot);
                    if let Some(frame) = &current {
                        if input.write_all(frame).is_err() {
                            break;
                        }
                    }
                    thread::sleep(Duration::from_millis(100).saturating_sub(start.elapsed()));
                }
            },
        )?);
        println!("share node={name} size={width}x{height}");
        Ok(stream)
    }

    #[cfg(feature = "kms")]
    pub fn pixman(&self, bytes: &[u8], stride: usize) {
        let mut frame = Vec::with_capacity(self.size.0 as usize * self.size.1 as usize * 4);
        for row in bytes.chunks_exact(stride).take(self.size.1 as usize) {
            for p in row[..self.size.0 as usize * 4].chunks_exact(4) {
                frame.extend_from_slice(&[p[2], p[1], p[0], 255]);
            }
        }
        *self.latest.lock().unwrap() = Some(frame);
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
            *self.latest.lock().unwrap() = Some(data.to_vec());
            return Ok(());
        }
        let mut frame = Vec::with_capacity(data.len());
        for row in data.chunks_exact(self.size.0 as usize * 4).rev() {
            frame.extend_from_slice(row);
        }
        *self.latest.lock().unwrap() = Some(frame);
        Ok(())
    }
}
impl Drop for Stream {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        self.latest = Default::default();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[test]
fn refuse_invalid_frame_sizes_before_launch() {
    for (width, height) in [(0, 720), (1280, -1), (4096, 2161), (i32::MAX, i32::MAX)] {
        assert!(Stream::start(width, height).is_err());
    }
}

pub struct Cast {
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
            automatic: output.is_none(),
            active: output.is_some() && !portal,
            output,
            stream: None,
            request: None,
            paused: false,
        }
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
        if self.cast.active || self.cast.request.is_some() {
            self.cast.active = false;
            self.cast.stream = None;
            self.cast.request = None;
            self.dirty = true;
            eprintln!("share stopped: {reason}");
        }
    }
    pub fn begin_cast(&mut self, w: i32, h: i32) -> bool {
        if self.cast.stream.is_some() {
            return false;
        }
        match Stream::start(w, h) {
            Ok(s) => {
                self.cast.stream = Some(s);
                if let Some(req) = &self.cast.request {
                    let _ = req.ready.send((w, h));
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
