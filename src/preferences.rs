//! Dock preferences. GTK runs only while its independent window is open.
//! The compositor owns validation, the configuration file and the live state.
use super::*;
use design::Design;
use edge::Mode;
use gio::glib::{KeyFile, KeyFileFlags};
use shell::status;
use smithay::reexports::calloop::{channel, LoopHandle};
use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicU32, Ordering},
};

// Keep the login notification in sync with updates.py's stable version filter.
fn stable_update(version: &str) -> bool {
    matches!(version.rsplit_once('.'), Some(("0.2" | "0.3" | "0.4" | "0.5", n))
        if (1..=9).contains(&n.len()) && (n == "0" || !n.starts_with('0'))
            && n.bytes().all(|b| b.is_ascii_digit()))
}

#[test]
fn stable_update_series() {
    for v in ["0.2.10", "0.3.4", "0.4.0", "0.4.10", "0.5.0"] {
        assert!(stable_update(v));
    }
    for v in [
        "0.4.",
        "0.4.01",
        "0.4.0-rc.1",
        "0.4.1234567890",
        "0.6.0",
        "0.4.0\nextra",
    ] {
        assert!(!stable_update(v));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub panels: Mode,
    pub dwell: bool,
    pub corner: bool,
    pub media: &'static str,
    pub group_minimized: bool,
    pub classic_menu: bool,
    pub layout: placement::Layout,
    pub always: edge::Panels,
}

pub fn media_position(value: &str) -> Option<&'static str> {
    ["end", "start", "tl", "tr", "bl", "br", "off"]
        .into_iter()
        .find(|key| *key == value)
}
impl Settings {
    pub fn parse(mode: &str, reveal: &str, visible: &str) -> Result<Self, &'static str> {
        let panels = match mode {
            "overlap" => Mode::Overlap,
            "always" => Mode::Always,
            "maximized" => Mode::Maximized,
            "auto" => Mode::Auto,
            _ => return Err("Display.Panels must be overlap, always, maximized or auto"),
        };
        let dwell = match reveal {
            "pressure" => false,
            "dwell" => true,
            _ => return Err("Display.Reveal must be pressure or dwell"),
        };
        let mut always = edge::Panels::default();
        if visible != "none" && !visible.is_empty() {
            for name in visible.split(',') {
                match name.trim() {
                    "dock" => always.dock = true,
                    "clip" => always.clip = true,
                    "running" => always.running = true,
                    _ => return Err("Display.AlwaysVisible expects dock, clip, running or none"),
                }
            }
        }
        if panels == Mode::Always {
            always = edge::Panels::ALL;
        }
        Ok(Self {
            panels,
            dwell,
            corner: true,
            media: "end",
            group_minimized: false,
            classic_menu: false,
            layout: Default::default(),
            always,
        })
    }
    fn visible(self) -> String {
        let mut names = vec![];
        if self.always.dock {
            names.push("dock");
        }
        if self.always.clip {
            names.push("clip");
        }
        if self.always.running {
            names.push("running");
        }
        if names.is_empty() || self.panels == Mode::Always {
            "none".to_owned()
        } else {
            names.join(",")
        }
    }
    fn keys(self) -> [&'static str; 2] {
        [
            match self.panels {
                Mode::Overlap => "overlap",
                Mode::Always => "always",
                Mode::Maximized => "maximized",
                Mode::Auto => "auto",
            },
            if self.dwell { "dwell" } else { "pressure" },
        ]
    }
    pub(crate) fn save(
        self,
        path: &Path,
        status: Option<&status::Settings>,
        design: Option<&Design>,
    ) -> outputs::Result<()> {
        self.save_theme(path, status, design, None)
    }
    fn save_theme(
        self,
        path: &Path,
        status: Option<&status::Settings>,
        design: Option<&Design>,
        button: Option<&str>,
    ) -> outputs::Result<()> {
        edit_file(path, |file| {
            if let Some(style) = button {
                file.set_string("Desktop", "ButtonStyle", style);
            }
            let [panels, reveal] = self.keys();
            file.set_string("Display", "Panels", panels);
            file.set_string("Display", "Reveal", reveal);
            file.set_boolean("Display", "DesktopCorner", self.corner);
            file.set_string(
                "Appearance",
                "MenuStyle",
                if self.classic_menu {
                    "classic"
                } else {
                    "modern"
                },
            );
            file.set_string("Display", "RemovableMedia", self.media);
            file.set_boolean("Display", "GroupMinimized", self.group_minimized);
            file.set_string("Display", "Placement", &self.layout.wire());
            file.set_string("Display", "AlwaysVisible", &self.visible());
            if let Some(cfg) = status {
                cfg.write(file);
            }
            if let Some(d) = design {
                d.write(file);
            }
        })
    }
}

pub(crate) fn save_mode(dark: bool) -> outputs::Result<()> {
    let path = gio::glib::user_config_dir().join("laterstep/appearance.ini");
    edit_file(&path, |file| {
        file.set_string("Appearance", "Mode", if dark { "dark" } else { "light" })
    })
}
fn edit_file(path: &Path, change: impl FnOnce(&KeyFile)) -> outputs::Result<()> {
    // Keep a user's link to a shared dotfile intact during atomic replacement.
    let target;
    let path = if path.is_symlink() {
        target = path.canonicalize()?;
        target.as_path()
    } else {
        path
    };
    let file = KeyFile::new();
    if path.try_exists()? {
        file.load_from_file(
            path,
            KeyFileFlags::KEEP_COMMENTS | KeyFileFlags::KEEP_TRANSLATIONS,
        )?;
    }
    change(&file);
    let dir = path.parent().unwrap();
    std::fs::create_dir_all(dir)?;
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(file.to_data().as_bytes())?;
    temp.persist(path)?;
    Ok(())
}

#[cfg(feature = "remote-session")]
fn save_quality(path: &Path, name: &str) -> outputs::Result<usize> {
    let index = crate::remote_session::quality_index(name).ok_or("unknown quality")?;
    edit_file(path, |file| {
        file.set_string("RemoteAccess", "Quality", name)
    })?;
    Ok(index)
}

#[cfg(feature = "remote-session")]
#[test]
fn quality_preserves_other_settings() {
    use crate::remote_session::{read_quality, STANDARD};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("appearance.ini");
    assert_eq!(read_quality(&path), STANDARD);
    std::fs::write(
        &path,
        "[Appearance]\nName=Test\n[RemoteAccess]\nQuality=unknown\n",
    )
    .unwrap();
    assert_eq!(read_quality(&path), STANDARD);
    for (i, key) in ["light", "standard", "high", "native"].iter().enumerate() {
        assert_eq!(save_quality(&path, key).unwrap(), i);
        assert_eq!(read_quality(&path), i);
    }
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(saved.contains("Name=Test"));
    assert!(save_quality(&path, "unknown").is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), saved);
}

type DialogPipe = std::sync::Mutex<std::process::ChildStdin>;
enum Event {
    #[cfg(feature = "remote-session")]
    Remote(String, std::sync::mpsc::Sender<String>),
    Update(String),
    Pipe(std::sync::Weak<DialogPipe>),
    Session(Option<u32>),
    DockApps(String, std::sync::mpsc::Sender<String>),
    Login(String, std::sync::mpsc::Sender<&'static str>),
    Saved(Settings, status::Settings, Box<Design>),
    List(std::sync::mpsc::Sender<String>),
    Hardware(String, std::sync::mpsc::Sender<String>),
    Closed(bool),
}
pub struct State {
    #[cfg(feature = "kms")]
    pub sticks: kms::sticks::Sticks,
    pub input: equipment::Input,
    pub idle: idle::Policy,
    pub displays: equipment::Displays,
    pub current: Settings,
    pub design: Design,
    pub background: wallpaper::Cache,
    pub status: status::Settings,
    pub open: bool,
    pid: Arc<AtomicU32>,
    pipe: std::sync::Weak<DialogPipe>,
    pub session_pid: Option<u32>,
    #[cfg(feature = "remote-session")]
    pub remote_enabled: bool,
    tx: channel::Sender<Event>,
}
impl State {
    pub fn new(handle: LoopHandle<'static, App>, input: equipment::Input) -> outputs::Result<Self> {
        let (tx, rx) = channel::channel();
        let weak = handle.downgrade();
        handle.insert_source(rx, move |event, _, app| match event {
            #[cfg(feature = "remote-session")]
            channel::Event::Msg(Event::Remote(cmd, reply)) => {
                if cmd == "manage" {
                    // Final confirmation must be local, even if the GTK view is stale.
                    let ready = app.preferences.remote_enabled && app.package_idle();
                    if ready {
                        app.cast.managing = true;
                    }
                    if reply
                        .send(if ready { "managed" } else { "blocked" }.into())
                        .is_err()
                        && ready
                    {
                        app.cast.managing = false;
                    }
                    return;
                }
                if cmd == "done" {
                    app.cast.managing = false;
                }
                if app.cast.allow_session {
                    match cmd.as_str() {
                        "start" => app.start_session_rdp(),
                        "stop" if app.cast.session.is_some() => app.stop_cast("settings"),
                        "details" => app.show_rdp_details(true),
                        command if app.rdp_state() == "idle" => {
                            if let Some(name) = command.strip_prefix("quality ") {
                                let path = crate::equipment::path("appearance.ini");
                                match save_quality(&path, name) {
                                    Ok(index) => app.cast.quality = index,
                                    Err(_) => app.local_notice(
                                        "LaterStep RDP",
                                        "画質を保存できませんでした。",
                                    ),
                                }
                            }
                        }
                        _ => (),
                    }
                }
                let _ = reply.send(app.rdp_settings_reply());
            }
            channel::Event::Msg(Event::Update(version)) => app.update_notice(&version),
            channel::Event::Msg(Event::Pipe(pipe)) => app.preferences.pipe = pipe,
            channel::Event::Msg(Event::Session(pid)) => app.preferences.session_pid = pid,
            channel::Event::Msg(Event::DockApps(cmd, sender)) => {
                let _ = sender.send(app.dockapp_preferences(&cmd));
            }
            channel::Event::Msg(Event::Login(cmd, sender)) => {
                let message = cmd
                    .split_once(' ')
                    .map(|(action, id)| login_apps::change(action, id))
                    .unwrap_or("登録できませんでした");
                let _ = sender.send(message);
            }
            channel::Event::Msg(Event::List(sender)) => {
                let _ = sender.send(app.shell.tray.identifiers());
            }
            channel::Event::Msg(Event::Saved(settings, cfg, design)) => {
                let resized = app.preferences.design.style.icon_size != design.style.icon_size
                    || app.preferences.design.style.text_scale != design.style.text_scale
                    || app.preferences.status != cfg;
                let old = app.preferences.current;
                if app.preferences.design != *design {
                    let previous = &app.preferences.design.style;
                    if previous.dark != design.style.dark || previous.theme != design.style.theme {
                        if let Some(wm) = app.x11.wm.as_mut() {
                            crate::x11::publish_theme(wm, &design.style);
                        }
                    }
                    shell::set_text_scale(design.style.text_scale);
                    shell::fit_icons(design.style.icon_size, &app.areas);
                    crate::appearance::update_mode(design.style.dark);
                    app.preferences.design = *design;
                    app.shell.clear_style();
                    app.backdrop = None;
                }
                if cfg != app.preferences.status {
                    app.shell.tray.filter(&cfg.hidden);
                    app.preferences.status = cfg;
                    app.update_clock();
                    if let Some(handle) = weak.upgrade() {
                        if let Err(e) = status::watch(handle.clone(), app) {
                            eprintln!("Status: {e}");
                        }
                        if let Err(e) = shell::tray::start(handle, app) {
                            eprintln!("Tray: {e}");
                        }
                    }
                }
                app.apply_preferences(settings);
                if resized && old.always == settings.always && old.layout == settings.layout {
                    app.reflow_maximized();
                }
            }
            channel::Event::Msg(Event::Hardware(cmd, sender)) => {
                app.equipment_request(&cmd, sender)
            }
            channel::Event::Msg(Event::Closed(edit)) => {
                app.preferences.displays.cancel();
                app.placement.editing = edit && !app.lock.active;
                app.preferences.open = false;
                #[cfg(feature = "remote-session")]
                {
                    app.cast.managing = false;
                }
                app.preferences.session_pid = None;
                app.dirty = true;
            }
            _ => {}
        })?;
        Ok(Self {
            #[cfg(feature = "kms")]
            sticks: Default::default(),
            input,
            displays: equipment::Displays::load(),
            idle: idle::Policy::load(),
            design: appearance::get().design.clone(),
            background: wallpaper::Cache::new(handle)?,
            status: appearance::get().status.clone(),
            current: appearance::get().dock,
            open: false,
            pid: Default::default(),
            pipe: Default::default(),
            session_pid: None,
            #[cfg(feature = "remote-session")]
            remote_enabled: false,
            tx,
        })
    }
    pub fn owns(&self, pid: u32) -> bool {
        pid != 0 && self.pid.load(Ordering::Relaxed) == pid
    }
    pub fn check_update(&self) {
        let tx = self.tx.clone();
        let _ = std::thread::Builder::new()
            .name("update-check".into())
            .spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(30));
                if let Ok(result) = Command::new("/usr/bin/laterstep-update")
                    .arg("login")
                    .stderr(Stdio::null())
                    .output()
                {
                    let version = String::from_utf8_lossy(&result.stdout);
                    let version = version.trim();
                    if result.status.success() && stable_update(version) {
                        let _ = tx.send(Event::Update(version.into()));
                    }
                }
            });
    }
    pub fn open(&mut self, socket: &std::ffi::OsStr) {
        self.open_page(socket, false);
    }
    pub fn open_page(&mut self, socket: &std::ffi::OsStr, about: bool) {
        if about && self.open {
            if let Some(pipe) = self.pipe.upgrade() {
                let _ = std::thread::Builder::new().spawn(move || {
                    if let Ok(mut stream) = pipe.lock() {
                        let _ = writeln!(stream, "about");
                    }
                });
            }
        }
        if self.open {
            return;
        }
        let tx = self.tx.clone();
        let pid = self.pid.clone();
        let settings = self.current;
        let status = self.status.clone();
        let design = self.design.clone();
        let mut cmd = Command::new("/usr/bin/python3");
        cmd.env_remove("LATERSTEP_RDP_PAGE");
        #[cfg(feature = "remote-preview")]
        if std::env::var("LATERSTEP_RDP_PREVIEW").as_deref() == Ok("1") {
            cmd.env("LATERSTEP_RDP_PAGE", "1");
        }
        #[cfg(feature = "remote-session")]
        if self.remote_enabled {
            cmd.env("LATERSTEP_RDP_PAGE", "session");
        }
        cmd.env_remove("LATERSTEP_STICK");
        #[cfg(feature = "kms")]
        cmd.env("LATERSTEP_STICK", self.sticks.capability());
        let script = concat!(
            include_str!("settings_i18n.py"),
            "\n",
            include_str!("equipment.py"),
            "\n",
            include_str!("design.py"),
            "\n",
            include_str!("backup.py"),
            "\n",
            include_str!("session_page.py"),
            "\n",
            include_str!("desktop_pages.py"),
            "\n",
            include_str!("settings_window.py"),
            "\n",
            include_str!("updates.py"),
            "\n",
            include_str!("update_page.py"),
            "\n",
            include_str!("remote_page.py"),
            "\n",
            include_str!("preferences.py")
        );
        #[cfg(feature = "smoke-test")]
        let script = if std::env::var_os("LATERSTEP_PREFS_TEST").is_some() {
            if let Ok(mode) = std::env::var("LATERSTEP_TEST_STICK") {
                cmd.env("LATERSTEP_STICK", mode);
            }
            format!(
                "__name__='test'\n{script}\n{}",
                include_str!("../tests/preferences.py")
            )
        } else {
            script.to_owned()
        };
        // Keep the bundled UI out of argv. Read exactly the source bytes
        // before reusing the private pipe for the settings protocol.
        cmd.args([
            "-I",
            "-c",
            "import sys\nexec(sys.stdin.buffer.read(int(sys.argv.pop(1))))",
        ])
        .arg(script.len().to_string())
        .args(settings.keys())
        .arg(settings.visible())
        .args(status.wire())
        .arg(design.wire())
        .arg(settings.corner.to_string())
        .arg(settings.layout.wire())
        .arg(design::palette::catalog())
        .arg(self.input.wire())
        .arg(equipment::Input::DEFAULT)
        .arg(self.displays.catalog())
        .arg(self.idle.wire())
        .arg(idle::Policy::DEFAULT)
        .arg(gio::glib::user_config_dir().join("laterstep"))
        .arg(match appearance::get().autostart {
            appearance::Autostart::Disabled => "off",
            appearance::Autostart::All => "all",
            appearance::Autostart::User => "user",
        })
        .env("LATERSTEP_MEDIA_POSITION", settings.media)
        .arg(settings.group_minimized.to_string())
        .arg(if settings.classic_menu {
            "classic"
        } else {
            "modern"
        })
        .env_remove("WAYLAND_SOCKET")
        .env("WAYLAND_DISPLAY", socket)
        .envs(appearance::get().vars())
        .env("GDK_BACKEND", "wayland")
        .env("LATERSTEP_RUNNING_VERSION", env!("CARGO_PKG_VERSION"))
        .env("LATERSTEP_ABOUT", if about { "1" } else { "0" })
        .env("LATERSTEP_MESSAGES", crate::i18n::settings_catalog())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
        match std::thread::Builder::new()
            .name("preferences".into())
            .spawn(move || {
                let edit = dialog(cmd, script.as_bytes(), &tx, status, design, &pid)
                    .unwrap_or_else(|err| {
                        eprintln!("Desktop preferences: {err}");
                        false
                    });
                pid.store(0, Ordering::Relaxed);
                let _ = tx.send(Event::Closed(edit));
            }) {
            Ok(_) => self.open = true,
            Err(err) => eprintln!("Desktop preferences: {err}"),
        }
    }
}

fn dialog(
    mut cmd: Command,
    source: &[u8],
    tx: &channel::Sender<Event>,
    mut status: status::Settings,
    mut design: Design,
    pid: &AtomicU32,
) -> outputs::Result<bool> {
    let mut edit = false;
    let path = gio::glib::user_config_dir().join("laterstep/appearance.ini");
    let previews = buttons::previews().ok();
    if let Some(dir) = &previews {
        cmd.env("LATERSTEP_BUTTON_PREVIEWS", dir.path());
    }
    let preview_buttons = |style: &design::Style| {
        if let Some(dir) = &previews {
            if (style.dark_palette.id == "custom" || style.light_palette.id == "custom")
                && buttons::preview(dir.path(), &design::palette::custom(style.accents)).is_err()
            {
                eprintln!("Custom button preview unavailable");
            }
        }
    };
    preview_buttons(&design.style);
    let mut child = cmd.spawn()?;
    pid.store(child.id(), Ordering::Relaxed);
    let mut reply = child.stdin.take().unwrap();
    if let Err(err) = reply.write_all(source) {
        drop(reply);
        let _ = child.wait();
        return Err(err.into());
    }
    let reply = Arc::new(DialogPipe::new(reply));
    let _ = tx.send(Event::Pipe(Arc::downgrade(&reply)));
    for line in BufReader::new(child.stdout.take().unwrap())
        .lines()
        .map_while(Result::ok)
    {
        let mut reply = reply.lock().map_err(|_| "preferences pipe unavailable")?;
        #[cfg(feature = "remote-session")]
        if let Some(cmd) = line.strip_prefix("remote ") {
            let (sender, receiver) = std::sync::mpsc::channel();
            if tx.send(Event::Remote(cmd.into(), sender)).is_err() {
                break;
            }
            let Ok(state) = receiver.recv() else { break };
            writeln!(reply, "remote {state}")?;
            continue;
        }
        if line == "session open" || line == "session closed" {
            tx.send(Event::Session(
                (line == "session open").then_some(child.id()),
            ))
            .map_err(|_| "preferences closed")?;
            continue;
        }
        if let Some(request) = line.strip_prefix("palette ") {
            if let Some((Some(dark), Some(light))) = request
                .split_once(' ')
                .map(|(d, l)| (design::palette::parse_rgb(d), design::palette::parse_rgb(l)))
            {
                let palette = design::palette::custom([dark, light]);
                writeln!(reply, "palette {request}{}", palette.preview())?;
            }
            continue;
        }
        if let Some(cmd) = line.strip_prefix("dockapps ") {
            let (sender, receiver) = std::sync::mpsc::channel();
            if tx.send(Event::DockApps(cmd.into(), sender)).is_err() {
                break;
            }
            let Ok(message) = receiver.recv() else { break };
            writeln!(reply, "dockapps {message}")?;
            continue;
        }
        if let Some(cmd) = line.strip_prefix("login ") {
            let (sender, receiver) = std::sync::mpsc::channel();
            if tx.send(Event::Login(cmd.into(), sender)).is_err() {
                break;
            }
            let Ok(message) = receiver.recv() else { break };
            writeln!(reply, "login {message}")?;
            continue;
        }
        if let Some(cmd) = line.strip_prefix("hardware ") {
            let (sender, receiver) = std::sync::mpsc::channel();
            if tx.send(Event::Hardware(cmd.into(), sender)).is_err() {
                break;
            }
            let answer = receiver
                .recv_timeout(std::time::Duration::from_secs(17))
                .unwrap_or_else(|_| "error".into());
            if writeln!(reply, "hardware {answer}").is_err() {
                break;
            }
            continue;
        }
        if line == "edit" {
            edit = true;
            break;
        }
        if line == "list" {
            let (sender, receiver) = std::sync::mpsc::channel();
            if tx.send(Event::List(sender)).is_err() {
                break;
            }
            let Ok(ids) = receiver.recv() else {
                break;
            };
            if writeln!(reply, "items x{}", gio::glib::base64_encode(ids.as_bytes())).is_err() {
                break;
            }
            continue;
        }
        let mut parts: Vec<_> = line.split_whitespace().collect();
        let mut button = None;
        if let Some(last) = parts.last_mut() {
            if let Some((key, data)) = last.split_once(':') {
                if matches!(key, "standard" | "maker" | "next" | "flat" | "color") {
                    button = Some(key);
                    *last = data;
                }
            }
        }
        let parsed = match parts.as_slice() {
            [mode, reveal, visible, corner, group, menu, media, layout, rest @ .., visual] => {
                Settings::parse(mode, reveal, visible)
                    .ok()
                    .and_then(|mut s| {
                        s.corner = corner.parse().ok()?;
                        s.media = media_position(media)?;
                        s.group_minimized = group.parse().ok()?;
                        s.classic_menu = match *menu {
                            "classic" => true,
                            "modern" => false,
                            _ => return None,
                        };
                        s.layout = placement::Layout::parse(layout)?;
                        Some(s)
                    })
                    .zip(status.edited(rest))
                    .zip(design.edited(visual))
            }
            _ => None,
        };
        let Some(((settings, next), new_design)) = parsed else {
            if writeln!(reply, "error").is_err() {
                break;
            }
            continue;
        };
        let answer = match settings.save_theme(
            &path,
            (status != next).then_some(&next),
            (design != new_design).then_some(&new_design),
            button,
        ) {
            Ok(()) => {
                status = next;
                if new_design.style != design.style {
                    preview_buttons(&new_design.style);
                }
                design = new_design;
                if tx
                    .send(Event::Saved(
                        settings,
                        status.clone(),
                        Box::new(design.clone()),
                    ))
                    .is_err()
                {
                    break;
                }
                "ok"
            }
            Err(err) => {
                eprintln!("Saving desktop preferences: {err}");
                "error"
            }
        };
        if writeln!(reply, "{answer}").is_err() {
            break;
        }
    }
    drop(reply);
    let status = child.wait()?;
    if !status.success() {
        return Err(format!("GTK process exited with {status}").into());
    }
    Ok(edit)
}

impl App {
    pub(crate) fn apply_preferences(&mut self, settings: Settings) {
        let old = std::mem::replace(&mut self.preferences.current, settings);
        self.reset_reveal();
        self.shell.hover = None;
        if old.group_minimized != settings.group_minimized {
            self.shell.reset_running_page();
        }
        if old.always != settings.always || old.layout != settings.layout {
            self.reflow_maximized();
        }
        self.dirty = true;
    }
    pub(crate) fn reflow_maximized(&mut self) {
        if !self.areas.is_empty() {
            let reserve = self.reservations(&self.areas);
            for v in self
                .views
                .iter_mut()
                .chain(self.parked.iter_mut().flatten())
                .chain(self.minimized.iter_mut().flatten())
                .filter(|v| !v.fullscreen() && v.saved.is_some())
            {
                let index = outputs::dominant(&self.areas, v.rect());
                v.maximize(&self.areas, index, true, reserve);
            }
        }
        self.dirty = true;
    }
}

#[test]
fn save_preserves_other_settings_and_rejects_corruption() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("appearance.ini");
    let config = Settings::parse("auto", "dwell", "dock,running").unwrap();
    config.save(&path, None, None).unwrap();
    std::fs::write(
        &path,
        "# keep\n[Display]\nScale=1.25\n[Status]\nClock=false\n",
    )
    .unwrap();
    config.save(&path, None, None).unwrap();
    let saved = std::fs::read_to_string(&path).unwrap();
    for expected in [
        "# keep",
        "Scale=1.25",
        "Clock=false",
        "Panels=auto",
        "AlwaysVisible=dock,running",
        "Reveal=dwell",
    ] {
        assert!(saved.contains(expected));
    }
    let link = dir.path().join("linked.ini");
    std::os::unix::fs::symlink(&path, &link).unwrap();
    Settings::parse("always", "pressure", "none")
        .unwrap()
        .save(&link, None, None)
        .unwrap();
    assert!(link.is_symlink());
    assert!(std::fs::read_to_string(&path)
        .unwrap()
        .contains("Panels=always"));
    std::fs::write(&path, "[broken").unwrap();
    assert!(config.save(&path, None, None).is_err());
    assert_eq!(std::fs::read_to_string(path).unwrap(), "[broken");
}
