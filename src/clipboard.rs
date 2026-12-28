//! One in-memory clipboard offer. Never block the compositor on a slow reader.
use super::*;
use smithay::{
    reexports::calloop::{channel, LoopHandle},
    wayland::selection::{
        data_device::{clear_data_device_selection, set_data_device_selection},
        SelectionTarget,
    },
};
use std::{
    io::{Read, Write},
    os::unix::net::UnixStream,
    time::{Duration, Instant},
};
const LIMIT: usize = 32 * 1024 * 1024;
type Reply = (u64, String, Vec<u8>, bool);
pub struct State {
    generation: u64,
    types: Vec<String>,
    owner: Option<WlSurface>,
    keeping: std::sync::Weak<()>,
    data: Option<Arc<Vec<u8>>>,
    tx: channel::Sender<Reply>,
    readers: Arc<()>,
}

impl State {
    // X11 TEXT maps to bare text/plain. GTK can escape non-ASCII bytes
    // in this fallback even when the same selection offers UTF-8.
    pub fn x11_text_target<'a>(&self, requested: &'a str) -> &'a str {
        if requested == "text/plain" && self.types.iter().any(|t| t == "text/plain;charset=utf-8") {
            "text/plain;charset=utf-8"
        } else {
            requested
        }
    }

    pub fn new(handle: LoopHandle<'static, App>) -> outputs::Result<Self> {
        let (tx, rx) = channel::channel::<Reply>();
        handle.insert_source(rx, |event, _, app| {
            if let channel::Event::Msg((generation, mime, bytes, manual)) = event {
                if app.lock.active || generation != app.clipboard.generation {
                    return;
                }
                if bytes.is_empty() || bytes.len() > LIMIT {
                    app.clipboard_notice("保持できませんでした");
                    return;
                }
                let mut types = vec![mime];
                if types[0].starts_with("text/plain") && std::str::from_utf8(&bytes).is_ok() {
                    types = vec!["text/plain;charset=utf-8".into(), "text/plain".into()];
                }
                app.clipboard.replace(types.clone());
                app.clipboard.data = Some(Arc::new(bytes));
                set_data_device_selection(&app.dh, &app.seat, types, None);
                app.offer_to_x11();
                if manual {
                    app.clipboard_notice("コピーした内容を保持しました");
                    #[cfg(feature = "smoke-test")]
                    println!("PASS clipboard retained");
                }
            }
        })?;
        Ok(Self {
            generation: 0,
            types: vec![],
            owner: None,
            keeping: Default::default(),
            data: None,
            tx,
            readers: Arc::new(()),
        })
    }
    #[cfg(feature = "smoke-test")]
    pub fn test_color(&self) -> bool {
        self.data.as_ref().is_some_and(|d| {
            d.len() == 7 && d[0] == b'#' && d[1..].iter().all(u8::is_ascii_hexdigit)
        })
    }
    #[cfg(feature = "smoke-test")]
    pub fn test_ready(&self) -> bool {
        self.data.is_none()
            && self.owner.is_some()
            && self.keeping.upgrade().is_none()
            && self
                .types
                .iter()
                .any(|t| t == "image/png" || t.starts_with("text/plain"))
    }
    pub fn replace(&mut self, types: Vec<String>) {
        self.generation = self.generation.wrapping_add(1);
        self.data = None;
        self.owner = None;
        self.types = types;
    }
    #[cfg(feature = "kms")]
    pub fn png(&mut self) -> impl FnOnce(Vec<u8>) + Send + 'static {
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        let tx = self.tx.clone();
        move |bytes| {
            let _ = tx.send((generation, "image/png".into(), bytes, false));
        }
    }
    pub fn copy_color(&mut self, color: String) {
        self.generation = self.generation.wrapping_add(1);
        let _ = self.tx.send((
            self.generation,
            "text/plain;charset=utf-8".into(),
            color.into_bytes(),
            false,
        ));
    }
    pub fn send(&self, mime: &str, fd: OwnedFd) {
        let Some(data) = self.data.clone() else {
            return;
        };
        if !self.types.iter().any(|m| m == mime) || Arc::strong_count(&self.readers) > 8 {
            return;
        }
        let guard = self.readers.clone();
        let _ = std::thread::Builder::new()
            .name("clipboard-send".into())
            .spawn(move || {
                let _guard = guard;
                let _ = write_bytes(fd, &data);
            });
    }
}
pub(crate) fn write_bytes(fd: OwnedFd, mut bytes: &[u8]) -> std::io::Result<()> {
    use smithay::reexports::rustix::fs::{fcntl_getfl, fcntl_setfl, OFlags};
    fcntl_setfl(&fd, fcntl_getfl(&fd)? | OFlags::NONBLOCK)?;
    let mut file = std::fs::File::from(fd);
    let until = Instant::now() + Duration::from_secs(10);
    while !bytes.is_empty() {
        if Instant::now() >= until {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        match file.write(bytes) {
            Ok(0) => return Err(std::io::ErrorKind::WriteZero.into()),
            Ok(n) => bytes = &bytes[n..],
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(1))
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}
impl App {
    pub fn offer_to_x11(&mut self) {
        if let Some(wm) = self.x11.wm.as_mut() {
            let types = &self.clipboard.types;
            if let Err(e) = wm.new_selection(
                SelectionTarget::Clipboard,
                (!types.is_empty()).then(|| types.clone()),
            ) {
                eprintln!("X11 clipboard offer: {e}");
            }
        }
    }
    pub fn clear_copy(&mut self) {
        self.clipboard.generation = self.clipboard.generation.wrapping_add(1);
        if self.clipboard.data.is_some() {
            self.clipboard.replace(vec![]);
            clear_data_device_selection(&self.dh, &self.seat);
            self.offer_to_x11();
        }
    }
}

impl State {
    pub fn read_x11(&self, endpoint: &x11::Endpoint, mime: &str, fd: OwnedFd) {
        if !self.types.iter().any(|m| m == mime)
            || !mime.contains('/')
            || mime.len() > 256
            || Arc::strong_count(&self.readers) > 4
        {
            return;
        }
        let guard = self.readers.clone();
        let mut cmd = std::process::Command::new("/usr/bin/python3");
        cmd.args(["-I", "-c", include_str!("x11_clipboard.py"), mime])
            .env("DISPLAY", &endpoint.name)
            .env("GDK_BACKEND", "x11")
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("XAUTHORITY")
            .stdout(std::process::Stdio::from(fd));
        if let Some(auth) = &endpoint.auth {
            cmd.env("XAUTHORITY", auth);
        }
        let _ = std::thread::Builder::new()
            .name("x11-read".into())
            .spawn(move || {
                let _guard = guard;
                let _ = cmd.status();
            });
    }
}

// Retention is explicit: never inspect clipboard contents on an ordinary copy.
pub(crate) fn eligible(app: &str, types: &[String]) -> Option<String> {
    let app = app.to_ascii_lowercase();
    if app.is_empty()
        || [
            "keepass",
            "bitwarden",
            "1password",
            "seahorse",
            "passwordsafe",
            "protonpass",
        ]
        .iter()
        .any(|id| app.contains(id))
        || types.iter().any(|t| {
            let t = t.to_ascii_lowercase();
            [
                "password",
                "secret",
                "sensitive",
                "concealed",
                "exclude",
                "x-kde-passwordmanagerhint",
                "application/x-qt-windows-mime",
            ]
            .iter()
            .any(|mark| t.contains(mark))
        })
    {
        return None;
    }
    ["image/png", "text/plain;charset=utf-8", "text/plain"]
        .into_iter()
        .find(|t| types.iter().any(|m| m == t))
        .map(str::to_owned)
}
impl App {
    pub fn note_clipboard_owner(&mut self) {
        self.clipboard.owner = self
            .seat
            .get_keyboard()
            .and_then(|k| k.current_focus())
            .map(|f| f.0);
    }
    pub fn keep_copy(&mut self) {
        if self.clipboard.keeping.upgrade().is_some() {
            return;
        }
        if self.clipboard.data.is_some() {
            self.clipboard_notice("すでに保持しています");
            return;
        }
        let Some(mime) = self
            .views
            .last()
            .filter(|v| self.clipboard.owner.as_ref() == Some(&v.surface))
            .and_then(|v| eligible(&v.app_id(), &self.clipboard.types))
        else {
            self.clipboard_notice("このコピーは保持できません");
            return;
        };
        let Ok((reader, writer)) = UnixStream::pair() else {
            return;
        };
        use smithay::wayland::selection::data_device::{
            current_data_device_selection_userdata, request_data_device_client_selection,
        };
        let owner = current_data_device_selection_userdata(&self.seat).and_then(|x| *x);
        if owner.is_some()
            != self
                .views
                .last()
                .is_some_and(|v| v.window.x11_surface().is_some())
        {
            self.clipboard_notice("コピー元で操作してください");
            return;
        }
        if let Some(owner) = owner {
            SelectionHandler::send_selection(
                self,
                SelectionTarget::Clipboard,
                mime.clone(),
                writer.into(),
                self.seat.clone(),
                &Some(owner),
            );
        } else if request_data_device_client_selection(&self.seat, mime.clone(), writer.into())
            .is_err()
        {
            self.clipboard_notice("コピー元が見つかりません");
            return;
        }
        let guard = Arc::new(());
        self.clipboard.keeping = Arc::downgrade(&guard);
        let tx = self.clipboard.tx.clone();
        let generation = self.clipboard.generation;
        let _ = std::thread::Builder::new()
            .name("clipboard-keep".into())
            .spawn(move || {
                let _guard = guard;
                let mut bytes = Vec::new();
                if reader
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .is_err()
                    || reader
                        .take((LIMIT + 1) as u64)
                        .read_to_end(&mut bytes)
                        .is_err()
                {
                    bytes.clear();
                }
                let _ = tx.send((generation, mime, bytes, true));
            });
    }
}
#[test]
fn retention_requires_plain_data_without_secret_hints() {
    let mut types = vec!["text/plain".into()];
    assert!(eligible("org.keepassxc.KeePassXC", &types).is_none());
    assert!(eligible("editor", &types).is_some());
    types.push("x-kde-passwordManagerHint".into());
    assert!(eligible("editor", &types).is_none());
}
