//! Per-pin overrides. Never use these for session restoration or app menu launches.
use super::*;
use gio::glib::{self, KeyFile, KeyFileFlags};
use smithay::reexports::calloop::{channel, LoopHandle};
use std::{
    collections::HashMap,
    io::{Read, Write},
    process::{ChildStdin, Command, Stdio},
};

pub const DOCKAPP_SIZE: f64 = 60.;
const FILE: &str = "pin-options.ini";
type Key = (usize, String);
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Options {
    pub command: String,
    pub destination: usize,
    pub image: String,
    pub dockapp: bool,
    pub autostart: bool,
}
fn group(scope: usize, id: &str) -> String {
    if scope == pins::GLOBAL {
        format!("Dock {id}")
    } else {
        format!("Clip{} {id}", scope + 1)
    }
}
pub fn external(command: &str) -> Option<(&str, bool)> {
    let mut fields = command.strip_prefix("@external:")?.split(':');
    let id = fields.next()?;
    let pick = match fields.next()? {
        "0" => false,
        "1" => true,
        _ => return None,
    };
    let digest = fields.next()?;
    (fields.next().is_none()
        && (1..=64).contains(&id.len())
        && id.as_bytes()[0].is_ascii_alphanumeric()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
        && digest.len() == 64
        && digest.bytes().all(|b| b.is_ascii_hexdigit()))
    .then_some((id, pick))
}
pub fn drawer_settings(command: &str) -> Option<(bool, bool, &str)> {
    let (close, name) = command
        .strip_prefix("@laterstep:drawer:")?
        .split_once(':')?;
    if name.chars().count() > 48 || name.chars().any(char::is_control) {
        return None;
    }
    // The original format stored only the click flag. Keep colons in the name.
    let manual = close.strip_suffix(",manual");
    Some((
        manual.unwrap_or(close).parse().ok()?,
        manual.is_none(),
        name,
    ))
}
impl Options {
    fn parse(data: &str) -> Option<Self> {
        let mut fields = data.split('\n');
        let (command, n, image, mode) = (
            fields.next()?,
            fields.next()?,
            fields.next()?,
            fields.next()?,
        );
        // Older pin records have four fields and never opt into login launches.
        let autostart = fields.next().unwrap_or("false").parse::<bool>().ok()?;
        if fields.next().is_some() {
            return None;
        }
        let destination = n.parse::<usize>().ok()?;
        let dockapp = mode.parse::<bool>().ok()?;
        let drawer = drawer_settings(command).is_some();
        if (drawer && (!dockapp || autostart || destination != 0))
            || (!drawer
                && command.starts_with("@laterstep:")
                && (!dockapp
                    || instruments::Instrument::parse(command).is_none()
                    || !image.is_empty()
                    || destination != 0))
            || (command.starts_with("@external:")
                && (!dockapp || destination != 0 || external(command).is_none()))
            || (autostart && !dockapp)
            || destination > workspace::COUNT
            || command.len() > 8192
            || image.len() > 4096
            || (!image.is_empty() && !std::path::Path::new(image).is_absolute())
            || (!drawer
                && (dockapp || !command.is_empty())
                && glib::shell_parse_argv(command).is_err())
        {
            return None;
        }
        Some(Self {
            command: command.into(),
            destination,
            image: image.into(),
            dockapp,
            autostart,
        })
    }
    fn editor_data(&self) -> String {
        format!(
            "{}\n{}\n{}\n{}\n{}",
            self.command, self.destination, self.image, self.dockapp, self.autostart
        )
    }
    fn wire(&self) -> String {
        let mut data = format!(
            "{}\n{}\n{}\n{}",
            self.command, self.destination, self.image, self.dockapp
        );
        if self.autostart {
            data.push_str("\ntrue");
        }
        data
    }
}
enum Event {
    Edited(Key, Option<Options>),
    Frame(Key, u64, Option<cairo::ImageSurfaceDataOwned>),
    Exit(Key, u64, bool),
}
#[derive(Default)]
pub struct Store {
    pub widgets: HashMap<Key, instruments::Widget>,
    pub meter: instruments::Meter,
    pub clock_tick: Option<std::time::Instant>,
    tx: Option<channel::Sender<Event>>,
    settings: HashMap<Key, Options>,
    images: HashMap<Key, cairo::ImageSurface>,
    editing: Option<(Key, bool, u32)>,
    generation: u64,
    versions: HashMap<Key, u64>,
    live: HashMap<Key, ChildStdin>,
}
impl Store {
    pub fn picker_serial(&self, n: usize, id: &str) -> Option<u64> {
        let key = (n, id.to_owned());
        if let Some(w) = self.widgets.get(&key) {
            return (w.active && w.kind == instruments::Instrument::Picker)
                .then(|| self.versions[&key]);
        }
        let (_, true) = external(&self.settings.get(&key)?.command)? else {
            return None;
        };
        self.live.contains_key(&key).then(|| self.versions[&key])
    }
    pub fn send_color(&mut self, serial: u64, rgb: [u8; 3]) -> bool {
        let Some((key, _)) = self.versions.iter().find(|(_, v)| **v == serial) else {
            return false;
        };
        if let Some(w) = self.widgets.get_mut(key) {
            if !w.active || w.kind != instruments::Instrument::Picker {
                return false;
            }
            w.face = instruments::Face::Picker(Some(rgb));
            return true;
        }
        self.live.get_mut(key).is_some_and(|pipe| {
            pipe.write(&[255, 0, rgb[0], rgb[1], rgb[2]])
                .is_ok_and(|n| n == 5)
        })
    }
    pub fn owns_editor(&self, pid: u32) -> bool {
        self.editing
            .as_ref()
            .is_some_and(|(_, _, child)| *child == pid)
    }
    pub fn get(&self, scope: usize, id: &str) -> Options {
        self.settings
            .get(&(scope, id.into()))
            .cloned()
            .unwrap_or_default()
    }
    pub fn image(&self, scope: usize, id: &str) -> Option<cairo::ImageSurface> {
        self.images.get(&(scope, id.into())).cloned()
    }
    pub fn widget(&self, scope: usize, id: &str) -> Option<&instruments::Widget> {
        if self.widgets.is_empty() {
            return None;
        }
        self.widgets.get(&(scope, id.into()))
    }
    pub fn running(&self, scope: usize, id: &str) -> bool {
        self.widget(scope, id).is_some_and(|w| w.active)
            || self.live.contains_key(&(scope, id.into()))
    }
    fn activate_builtin(&mut self, key: &Key) -> bool {
        let Some(w) = self.widgets.get_mut(key) else {
            return false;
        };
        w.click(std::time::Instant::now());
        self.clock_tick = None;
        true
    }
    pub fn click(&mut self, scope: usize, id: &str, local: Pos, side: i32) {
        let key = (scope, id.to_owned());
        if self.activate_builtin(&key) {
            return;
        }
        let (Some(frame), Some(pipe)) = (self.images.get(&key), self.live.get_mut(&key)) else {
            return;
        };
        if frame.format() != cairo::Format::Rgb24 {
            return;
        }
        let (w, h) = (frame.width(), frame.height());
        let scale = w.max(h) as f64 * shell::SIDE as f64 / (side as f64 * DOCKAPP_SIZE);
        let coordinate = |q: i32, length: i32| {
            ((q as f64 + 0.5 - side as f64 / 2.) * scale + length as f64 / 2.).floor() as i32
        };
        let (x, y) = (coordinate(local.x, w), coordinate(local.y, h));
        if (0..w).contains(&x) && (0..h).contains(&y) {
            let _ = pipe.write(&[x as u8, y as u8]);
        }
    }
    fn next(&mut self, key: &Key) -> u64 {
        self.generation += 1;
        self.versions.insert(key.clone(), self.generation);
        self.generation
    }
    fn apply(&mut self, key: Key, opt: Options) {
        self.live.remove(&key);
        self.widgets.remove(&key);
        if opt.dockapp {
            if let Some(kind) = instruments::Instrument::parse(&opt.command) {
                self.widgets
                    .insert(key.clone(), instruments::Widget::new(kind));
            }
        }
        self.images.remove(&key);
        let serial = self.next(&key);
        if opt == Options::default() {
            self.versions.remove(&key);
            self.settings.remove(&key);
            return;
        }
        let path = opt.image.clone();
        self.settings.insert(key.clone(), opt);
        if path.is_empty() {
            return;
        }
        let tx = self.tx.clone().unwrap();
        std::thread::spawn(move || {
            let image = gdk_pixbuf::Pixbuf::from_file_at_scale(path, 192, 192, true)
                .ok()
                .and_then(|pix| apps::surface(&pix))
                .and_then(|img| img.take_data().ok());
            let _ = tx.send(Event::Frame(key, serial, image));
        });
    }
    pub fn save(&mut self, scope: usize, id: &str, opt: Options) -> std::io::Result<()> {
        self.save_many(vec![((scope, id.to_owned()), opt)])
    }
    fn persist_changes(
        changes: &[(Key, Options)],
        expected: &[(Key, Options)],
    ) -> std::io::Result<()> {
        let file = KeyFile::new();
        let path = equipment::path(FILE);
        if path.try_exists()? {
            file.load_from_file(path, KeyFileFlags::NONE)
                .map_err(std::io::Error::other)?;
        }
        // Refuse to overwrite externally edited overrides during a move or undo.
        for ((scope, id), opt) in expected {
            let name = group(*scope, id);
            let saved = if file.has_group(&name) {
                file.string(&name, "Options")
                    .ok()
                    .and_then(|s| Options::parse(&s))
            } else {
                Some(Options::default())
            };
            if saved.as_ref() != Some(opt) {
                return Err(std::io::ErrorKind::InvalidData.into());
            }
        }
        for ((scope, id), opt) in changes {
            let name = group(*scope, id);
            if *opt == Options::default() {
                let _ = file.remove_group(&name);
            } else {
                file.set_string(&name, "Options", &opt.wire());
            }
        }
        equipment::persist(FILE, &file.to_data())?;
        Ok(())
    }
    // The two directions of an exchange have distinct IDs. Commit all
    // overrides together before moving live handles to their new keys.
    pub fn transfer(
        &mut self,
        moves: &[(usize, usize, String)],
        move_pins: impl FnOnce() -> std::io::Result<()>,
    ) -> std::io::Result<()> {
        let mut keys = Vec::new();
        let mut changes = Vec::new();
        let mut rollback = Vec::new();
        for (source, dest, id) in moves {
            let from = (*source, id.clone());
            let to = (*dest, id.clone());
            if self
                .editing
                .as_ref()
                .is_some_and(|(k, _, _)| k == &from || k == &to)
                || self.settings.contains_key(&to)
            {
                return Err(std::io::ErrorKind::WouldBlock.into());
            }
            if let Some(opt) = self.settings.get(&from).cloned() {
                changes.push((to.clone(), opt.clone()));
                changes.push((from.clone(), Options::default()));
                rollback.push((from.clone(), opt));
                rollback.push((to.clone(), Options::default()));
                keys.push((from, to));
            }
        }
        if changes.is_empty() {
            return move_pins();
        }
        Self::persist_changes(&changes, &rollback)?;
        if let Err(e) = move_pins() {
            Self::persist_changes(&rollback, &changes)?;
            return Err(e);
        }
        for (from, to) in keys {
            if let Some(opt) = self.settings.remove(&from) {
                self.settings.insert(to.clone(), opt);
            }
            if let Some(serial) = self.versions.remove(&from) {
                self.versions.insert(to.clone(), serial);
            }
            if let Some(w) = self.widgets.remove(&from) {
                self.widgets.insert(to.clone(), w);
            }
            if let Some(pipe) = self.live.remove(&from) {
                self.live.insert(to.clone(), pipe);
            }
            if let Some(image) = self.images.remove(&from) {
                self.images.insert(to, image);
            }
        }
        Ok(())
    }
    fn current_key(&self, key: Key, serial: u64) -> Option<Key> {
        if self.versions.get(&key) == Some(&serial) {
            return Some(key);
        }
        self.versions
            .iter()
            .find(|(_, s)| **s == serial)
            .map(|(k, _)| k.clone())
    }
    fn save_many(&mut self, changes: Vec<(Key, Options)>) -> std::io::Result<()> {
        Self::persist_changes(&changes, &[])?;
        for (key, opt) in changes {
            // A login preference alone must not interrupt the current instance.
            if let Some(old) = self.settings.get_mut(&key) {
                old.autostart = opt.autostart;
                if *old == opt {
                    continue;
                }
            }
            self.apply(key, opt);
        }
        Ok(())
    }
}
pub fn start(handle: LoopHandle<'static, App>, app: &mut App) -> outputs::Result<()> {
    let (tx, rx) = channel::channel();
    app.options.tx = Some(tx);
    let file = KeyFile::new();
    if file
        .load_from_file(equipment::path(FILE), KeyFileFlags::NONE)
        .is_ok()
    {
        for (n, ids) in app.shell.pins.0.iter().enumerate() {
            for id in ids {
                if let Some(opt) = file
                    .string(&group(n, id), "Options")
                    .ok()
                    .and_then(|s| Options::parse(&s))
                {
                    app.options.apply((n, id.clone()), opt);
                }
            }
        }
    }
    handle.insert_source(rx, |event, _, app| {
        let channel::Event::Msg(event) = event else {
            return;
        };
        match event {
            Event::Edited(key, value) => {
                let Some((edited, add, _)) = app.options.editing.take() else {
                    return;
                };
                let Some(opt) = value else { return };
                if edited != key || add == app.shell.pins.0[key.0].contains(&key.1) {
                    return;
                }
                let mut key = key;
                let drawer = drawer_settings(&opt.command).is_some();
                if add && drawer {
                    key.1 = format!(
                        "org.laterstep.DockApp.Drawer.{}",
                        glib::uuid_string_random()
                    );
                }
                if drawer != pins::drawer(&key.1) {
                    return;
                }
                if add {
                    if !opt.dockapp || key.0 != pins::GLOBAL {
                        return;
                    }
                    app.toggle_pin(key.0, &key.1);
                    if !app.shell.pins.0[key.0].contains(&key.1) {
                        return;
                    }
                }
                let start = add
                    && matches!(
                        instruments::Instrument::parse(&opt.command),
                        Some(
                            instruments::Instrument::Clock
                                | instruments::Instrument::Calendar
                                | instruments::Instrument::Memory
                                | instruments::Instrument::Cpu
                        )
                    );
                if app.options.save(key.0, &key.1, opt).is_err() {
                    if add {
                        app.toggle_pin(key.0, &key.1);
                    }
                    app.local_notice("個別設定", "保存できませんでした");
                } else if start {
                    app.options.activate_builtin(&key);
                }
            }
            Event::Frame(key, serial, image) => {
                let Some(key) = app.options.current_key(key, serial) else {
                    return;
                };
                if let Some(image) = image {
                    let visible = app.shell.invalidate_pin(key.0, &key.1);
                    app.options.images.insert(key, image.into_inner());
                    app.dirty |= visible;
                }
                return;
            }
            Event::Exit(key, serial, failed) => {
                let Some(key) = app.options.current_key(key, serial) else {
                    return;
                };
                let opt = app.options.get(key.0, &key.1);
                let is_external = external(&opt.command).is_some();
                if app.picker.as_ref().is_some_and(|p| p.serial == serial) {
                    app.picker = None;
                }
                app.options.apply(key, opt);
                if failed && is_external {
                    app.local_notice(
                        "DockApp",
                        "外部 DockApp を停止しました。個別設定と登録情報を確認してください。",
                    );
                } else if failed {
                    app.local_notice(
                        "DockApp",
                        "コマンドと Xvfb・python3-xlib の導入を確認してください",
                    );
                }
            }
        }
        app.shell.clear_style();
        app.dirty = true;
    })?;
    Ok(())
}
impl App {
    fn dockapp_keys(&self) -> Vec<Key> {
        let mut result = Vec::new();
        for n in std::iter::once(pins::GLOBAL).chain(0..workspace::COUNT) {
            for id in &self.shell.pins.0[n] {
                let key = (n, id.clone());
                if self.options.settings.get(&key).is_some_and(|o| {
                    o.dockapp && !pins::drawer(id) && o.command != "@laterstep:trash"
                }) {
                    result.push(key);
                }
            }
        }
        result
    }
    pub fn start_login_dockapps(&mut self) {
        if resume::Policy::load().scope == appearance::Autostart::Disabled {
            return;
        }
        for (n, id) in self.dockapp_keys() {
            if n != pins::GLOBAL && n >= workspace::count() {
                continue;
            }
            let opt = self.options.get(n, &id);
            if opt.autostart {
                self.dockapp(n, &id, &opt.command);
            }
        }
    }
    // Only pin identifiers can be sent back by the settings dialog. It cannot
    // supply a command. Resolve every request against the current pin list.
    pub fn dockapp_preferences(&mut self, request: &str) -> String {
        let keys = self.dockapp_keys();
        let tokens: HashMap<_, _> = keys
            .iter()
            .map(|key| (format!("{}:{}", key.0, key.1), key))
            .collect();
        let mut status = "list";
        if let Some((action, targets)) = request.split_once(' ') {
            let enabled = action == "on";
            let mut changes = Vec::new();
            let mut valid = matches!(action, "on" | "off");
            for target in targets.split_whitespace() {
                let Some(&key) = tokens.get(target) else {
                    valid = false;
                    break;
                };
                if self
                    .options
                    .editing
                    .as_ref()
                    .is_some_and(|(k, _, _)| k == key)
                {
                    valid = false;
                    break;
                }
                let mut opt = self.options.settings[key].clone();
                opt.autostart = enabled;
                changes.push((key.clone(), opt));
            }
            status = if !valid || changes.is_empty() {
                "stale"
            } else if self.options.save_many(changes).is_ok() {
                "saved"
            } else {
                "error"
            };
        }
        let mut lines = vec![status.to_owned()];
        for key @ (n, id) in &keys {
            let opt = &self.options.settings[key];
            let scope = if *n == pins::GLOBAL {
                "Dock".to_owned()
            } else {
                format!(
                    "Clip {}{}",
                    n + 1,
                    if *n >= workspace::count() {
                        crate::i18n::tr("（休止中）")
                    } else {
                        ""
                    }
                )
            };
            let name = glib::shell_parse_argv(&opt.command)
                .ok()
                .and_then(|args| {
                    std::path::Path::new(args.first()?)
                        .file_name()
                        .map(|s| s.to_string_lossy().into_owned())
                })
                .unwrap_or_else(|| "DockApp".into());
            let name = self
                .options
                .widgets
                .get(key)
                .map_or(name, |w| w.kind.name().to_owned());
            let name = external(&opt.command).map_or(name, |(id, _)| id.to_owned());
            let name = name.replace(['\n', '\r', '\t'], " ");
            let index = self.shell.pins.0[*n].iter().position(|s| s == id).unwrap();
            let cell = self.shell.pins.cells(*n)[index];
            let position = if cell.owner().is_some() {
                crate::i18n::tr("引き出し").into()
            } else {
                crate::i18n::tr("（{column}列 {row}行）")
                    .replace("{column}", &(cell.col + 1).to_string())
                    .replace("{row}", &(cell.row + 1).to_string())
            };
            lines.push(format!(
                "{n}:{id}\t{}\t{scope} · {name}  {position}",
                opt.autostart
            ));
        }
        glib::base64_encode(lines.join("\n").as_bytes()).to_string()
    }
    pub fn edit_pin(&mut self, n: usize, id: &str, add: bool) {
        if self.options.editing.is_some() {
            self.local_notice("個別設定", "開いている設定画面を閉じてください");
            return;
        }
        let title = if n == pins::GLOBAL {
            "Dock".into()
        } else {
            format!("Clip {}", n + 1)
        };
        let mut fields = vec![
            title,
            self.options
                .widget(n, id)
                .map_or_else(|| apps::caption(id), |w| w.kind.name().to_owned())
                .replace(['\r', '\n'], " "),
            if add {
                Options {
                    dockapp: true,
                    command: "@laterstep:clock".into(),
                    ..Default::default()
                }
                .editor_data()
            } else {
                self.options.get(n, id).editor_data()
            },
        ];
        for i in 0..workspace::COUNT {
            let suffix = if i >= workspace::count() {
                crate::i18n::tr("（休止中）")
            } else {
                ""
            };
            fields.push(format!("{}{suffix}", appearance::desktop().name(i)));
        }
        let mut cmd = Command::new("/usr/bin/python3");
        if pins::drawer(id) {
            let i = self.shell.pins.0[n].iter().position(|s| s == id).unwrap();
            let children = self
                .shell
                .pins
                .children(n, i)
                .map(|j| {
                    let child = &self.shell.pins.0[n][j];
                    self.options
                        .widget(n, child)
                        .map_or_else(|| apps::caption(child), |w| w.kind.name().into())
                        .replace(['\n', '\r'], " ")
                })
                .collect::<Vec<_>>();
            fields.truncate(2);
            let mut opt = self.options.get(n, id);
            if drawer_settings(&opt.command).is_none() {
                opt.command = "@laterstep:drawer:true:".into();
                opt.dockapp = true;
            }
            fields.push(opt.editor_data());
            fields.extend(children);
        }
        let script = concat!(
            include_str!("settings_window.py"),
            "\n",
            include_str!("settings_i18n.py"),
            "\n",
            include_str!("external_dockapp.py"),
            "\n",
            include_str!("pin_editor.py")
        );
        #[cfg(feature = "smoke-test")]
        let script = if std::env::var_os("LATERSTEP_PIN_EDIT_TEST").is_some() {
            if add && std::env::var_os("LATERSTEP_INSTRUMENT_TEST").is_some() {
                cmd.env(
                    "LATERSTEP_TEST_BUILTIN",
                    [
                        "clock",
                        "timer",
                        "cpu",
                        "calendar",
                        "memory",
                        "trash",
                        "keep-awake",
                    ][self.options.widgets.len()],
                );
            }
            script.replace("    win.present()", include_str!("../tests/pin_editor.py"))
        } else {
            script.into()
        };
        cmd.args(["-I", "-c", &script])
            .arg(if id.starts_with("org.laterstep.DockApp.") {
                "dockapp"
            } else {
                "launcher"
            })
            .arg(if add {
                "add"
            } else if pins::drawer(id) {
                "drawer"
            } else {
                "edit"
            })
            .envs(appearance::get().vars())
            .env_remove("WAYLAND_SOCKET")
            .env("WAYLAND_DISPLAY", &self.shell.socket)
            .env("GDK_BACKEND", "wayland")
            .env("LATERSTEP_MESSAGES", crate::i18n::settings_catalog())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        let Ok(mut child) = cmd.spawn() else {
            self.local_notice("個別設定", "起動できませんでした");
            return;
        };
        let key = (n, id.to_owned());
        self.options.editing = Some((key.clone(), add, child.id()));
        let tx = self.options.tx.clone().unwrap();
        std::thread::spawn(move || {
            let _ = child
                .stdin
                .take()
                .unwrap()
                .write_all(fields.join("\n").as_bytes());
            let value = child
                .wait_with_output()
                .ok()
                .filter(|out| out.status.success())
                .and_then(|out| {
                    String::from_utf8(glib::base64_decode(std::str::from_utf8(&out.stdout).ok()?))
                        .ok()
                })
                .and_then(|data| Options::parse(&data));
            let _ = tx.send(Event::Edited(key, value));
        });
    }
    pub fn pin_override(&mut self, n: usize, id: &str, time: u32) -> bool {
        let opt = self.options.get(n, id);
        if opt.dockapp {
            return self.dockapp(n, id, &opt.command);
        }
        if (1..=workspace::count()).contains(&opt.destination)
            && opt.destination - 1 != self.workspace
        {
            self.perform(workspace::Action::Switch(opt.destination - 1), time);
        }
        if opt.command.is_empty() {
            return false;
        }
        let Ok(args) = glib::shell_parse_argv(&opt.command) else {
            return true;
        };
        let mut cmd = Command::new(&args[0]);
        cmd.args(&args[1..])
            .envs(appearance::get().vars())
            .env_remove("WAYLAND_SOCKET")
            .env_remove("XDG_ACTIVATION_TOKEN")
            .env("WAYLAND_DISPLAY", &self.shell.socket)
            .env("XDG_SESSION_TYPE", "wayland")
            .env_remove("DISPLAY")
            .env_remove("XAUTHORITY")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(x) = &self.x11.display {
            cmd.env("DISPLAY", &x.name)
                .env("GDK_BACKEND", "wayland,x11")
                .env("QT_QPA_PLATFORM", "wayland;xcb");
            if let Some(auth) = &x.auth {
                cmd.env("XAUTHORITY", auth);
            }
        }
        if let Ok(mut child) = cmd.spawn() {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        } else {
            self.local_notice("個別設定", "起動コマンドを確認してください");
        }
        true
    }
}
impl App {
    fn dockapp(&mut self, n: usize, id: &str, command: &str) -> bool {
        if self.options.running(n, id) {
            return true;
        }
        if command.starts_with("@laterstep:") {
            self.options.activate_builtin(&(n, id.to_owned()));
            self.dirty = true;
            return true;
        }
        let mut cmd = if external(command).is_some() {
            let mut cmd = Command::new("/usr/bin/python3");
            cmd.args([
                "-I",
                "-c",
                concat!(
                    include_str!("external_dockapp.py"),
                    "\n",
                    include_str!("dockapp_host.py")
                ),
                command,
            ]);
            cmd
        } else {
            let Ok(args) = glib::shell_parse_argv(command) else {
                return true;
            };
            let mut cmd = Command::new("xvfb-run");
            cmd.args([
                "-a",
                "-s",
                "-screen 0 256x256x24 -nolisten tcp",
                "/usr/bin/python3",
                if cfg!(feature = "smoke-test") {
                    "-s"
                } else {
                    "-I"
                },
                "-c",
                include_str!("dockapp.py"),
            ])
            .args(args);
            cmd
        };
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let Ok(mut child) = cmd.spawn() else {
            self.local_notice(
                "DockApp",
                if external(command).is_some() {
                    "起動できませんでした"
                } else {
                    "Xvfb、xauth、python3-xlib が必要です"
                },
            );
            return true;
        };
        let key = (n, id.to_owned());
        let serial = self.options.next(&key);
        use smithay::reexports::rustix::fs::{fcntl_getfl, fcntl_setfl, OFlags};
        let pipe = child.stdin.take().unwrap();
        if fcntl_getfl(&pipe)
            .and_then(|flags| fcntl_setfl(&pipe, flags | OFlags::NONBLOCK))
            .is_err()
        {
            drop(pipe);
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            return true;
        }
        self.options.live.insert(key.clone(), pipe);
        let tx = self.options.tx.clone().unwrap();
        std::thread::spawn(move || {
            let mut pipe = child.stdout.take().unwrap();
            while let Some(frame) = frame(&mut pipe) {
                if tx
                    .send(Event::Frame(key.clone(), serial, Some(frame)))
                    .is_err()
                {
                    break;
                }
            }
            drop(pipe);
            let failed = !child.wait().is_ok_and(|s| s.success());
            let _ = tx.send(Event::Exit(key, serial, failed));
        });
        true
    }
    pub fn stop_dockapp(&mut self, n: usize, id: &str) {
        let opt = self.options.get(n, id);
        self.options.apply((n, id.into()), opt);
        self.shell.clear_style();
    }
}
fn frame(input: &mut impl Read) -> Option<cairo::ImageSurfaceDataOwned> {
    let mut header = [0; 4];
    input.read_exact(&mut header).ok()?;
    let w = i32::from(u16::from_le_bytes([header[0], header[1]]));
    let h = i32::from(u16::from_le_bytes([header[2], header[3]]));
    if !(1..=256).contains(&w) || !(1..=256).contains(&h) {
        return None;
    }
    let mut image = cairo::ImageSurface::create(cairo::Format::Rgb24, w, h).ok()?;
    input.read_exact(&mut image.data().ok()?).ok()?;
    image.take_data().ok()
}

#[test]
fn private_options() {
    let s = "editor 'a file'\n9\n/tmp/絵.png\nfalse";
    assert_eq!(Options::parse(s).unwrap().wire(), s);
    assert!(!Options::parse("wmclock\n0\n\ntrue").unwrap().autostart);
    let enabled = "wmclock\n0\n\ntrue\ntrue";
    assert_eq!(Options::parse(enabled).unwrap().wire(), enabled);
    assert!(Options::parse(&format!("{s}\ntrue")).is_none());
    assert!(Options::parse(&format!("{enabled}\ntrue")).is_none());
    assert_ne!(group(0, "app"), group(pins::GLOBAL, "app"));
    for bad in [
        "\n0\n\ntrue",
        "cmd\n10\n\nfalse",
        "cmd\n0\nrelative\nfalse",
        "'\n0\n\nfalse",
    ] {
        assert!(Options::parse(bad).is_none());
    }
    assert!(frame(&mut &[1, 0, 1, 0, 0, 1, 2, 0][..]).is_some());
    assert!(frame(&mut &[1, 1, 1, 0][..]).is_none());
}

#[test]
fn builtin_options_never_become_commands() {
    for kind in [
        "clock",
        "calendar",
        "timer:1",
        "timer:5999",
        "cpu",
        "memory",
        "trash",
        "keep-awake",
        "picker",
    ] {
        let data = format!("@laterstep:{kind}\n0\n\ntrue\ntrue");
        assert_eq!(Options::parse(&data).unwrap().wire(), data);
    }
    for bad in [
        "clock\n0\n\nfalse",
        "cpu\n1\n\ntrue",
        "other\n0\n\ntrue",
        "timer:0\n0\n\ntrue",
        "timer:6000\n0\n\ntrue",
    ] {
        assert!(Options::parse(&format!("@laterstep:{bad}")).is_none());
    }
}

#[test]
fn external_pin_options() {
    let digest = "a".repeat(64);
    let token = format!("@external:sample:1:{digest}");
    assert_eq!(external(&token), Some(("sample", true)));
    assert!(Options::parse(&format!("{token}\n0\n\ntrue")).is_some());
    for bad in ["..", "/", "a/b", "a:b", ""] {
        assert!(external(&format!("@external:{bad}:1:{digest}")).is_none());
    }
    assert!(external(&format!("@external:sample:2:{digest}")).is_none());
    assert!(Options::parse(&format!("{token}\n0\n\nfalse")).is_none());
}

#[test]
fn builtin_picker_only_accepts_its_current_session() {
    let mut store = Store::default();
    let id = "org.laterstep.DockApp.test";
    let key = (pins::GLOBAL, id.to_string());
    let opt = Options::parse("@laterstep:picker\n0\n\ntrue").unwrap();
    store.apply(key.clone(), opt.clone());
    assert!(store.picker_serial(key.0, id).is_none());
    assert!(store.activate_builtin(&key));
    let serial = store.picker_serial(key.0, id).unwrap();
    assert!(store.send_color(serial, [0x33, 0x66, 0x99]));
    assert!(matches!(
        store.widgets[&key].face,
        instruments::Face::Picker(Some([0x33, 0x66, 0x99]))
    ));
    store.apply(key.clone(), opt);
    assert!(!store.send_color(serial, [1, 2, 3]));
    assert!(matches!(
        store.widgets[&key].face,
        instruments::Face::Picker(None)
    ));
    assert!(store.live.is_empty());
}
