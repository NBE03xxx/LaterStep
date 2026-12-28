//! The private IBus panel reports checked properties, not guessed key states.
use super::*;
use smithay::input::keyboard::Keysym;
use smithay::reexports::calloop::{channel, LoopHandle};
use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
#[repr(u8)]
pub enum Mode {
    Direct,
    Hiragana,
    Katakana,
    HalfWidthKatakana,
    WideLatin,
    Latin,
}
use self::Mode::*;
const MODES: [(Mode, &str, &str, &str); 6] = [
    (Direct, "Direct", "A", "直接入力"),
    (Hiragana, "Hiragana", "あ", "ひらがな"),
    (Katakana, "Katakana", "ア", "全角カタカナ"),
    (HalfWidthKatakana, "HalfWidthKatakana", "ｱ", "半角カタカナ"),
    (WideLatin, "WideLatin", "Ａ", "全角英数"),
    (Latin, "Latin", "a", "半角英数"),
];

#[derive(Default)]
pub struct Ime {
    pipe: Option<std::sync::mpsc::SyncSender<String>>,
    ready: bool,
    xim_started: bool,
    directory: Option<tempfile::TempDir>,
    mode: Option<Mode>,
    mode_key: Option<Instant>,
    popup_until: Option<Instant>,
    pub(super) candidates: Vec<String>,
    pub(super) cursor: usize,
    focused: bool,
    caret: Option<Caret>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Caret {
    relative: bool,
    rect: outputs::Area,
}
impl Caret {
    fn parse(line: &str) -> Option<Self> {
        let (kind, coords) = line.split_once(' ')?;
        let relative = match kind {
            "relative" => true,
            "absolute" => false,
            _ => return None,
        };
        let mut values = coords.split_whitespace().map(|s| {
            s.parse::<i32>()
                .ok()
                .filter(|n| (-100000..=100000).contains(n))
        });
        let (x, y, w, h) = (
            values.next()??,
            values.next()??,
            values.next()??,
            values.next()??,
        );
        if values.next().is_some() || !(1..=2048).contains(&h) || w < 0 {
            return None;
        }
        Some(Self {
            relative,
            rect: outputs::Area::new((x, y).into(), (w.max(1), h).into()),
        })
    }
    fn position(self, origin: Pos, window: outputs::Area, x11: bool) -> Option<outputs::Area> {
        let mut rect = self.rect;
        // Wayland clients do not know the global location of their surface.
        if self.relative || !x11 {
            rect.loc += origin;
        }
        rect.intersection(window)
    }
}
fn placement(
    areas: &[outputs::Area],
    window: outputs::Area,
    caret: Option<outputs::Area>,
    rows: usize,
    selected: usize,
) -> (outputs::Area, usize) {
    let area = areas[outputs::dominant(areas, caret.unwrap_or(window))];
    let width = scaled_menu_width(320, area.size.w);
    let room = caret.map_or(area.size.h, |c| {
        let above = c.loc.y - area.loc.y - 4;
        let below = area.loc.y + area.size.h - c.loc.y - c.size.h - 4;
        above.max(below)
    });
    let count = rows.min((room / row_height()).max(1) as usize);
    let height = count as i32 * row_height();
    let start = (selected.min(rows.saturating_sub(1)) + 1).saturating_sub(count);
    let bottom = area.loc.y + area.size.h;
    let (x, y) = if let Some(c) = caret {
        let below = c.loc.y + c.size.h + 4;
        let above = c.loc.y - height - 4;
        let y = if below + height <= bottom
            || (above < area.loc.y && bottom - below >= c.loc.y - area.loc.y)
        {
            below
        } else {
            above
        };
        (c.loc.x, y)
    } else {
        (area.loc.x + (area.size.w - width) / 2, bottom - height - 12)
    };
    let pos = (
        x.clamp(area.loc.x, area.loc.x + area.size.w - width),
        y.clamp(area.loc.y, (bottom - height).max(area.loc.y)),
    );
    (
        outputs::Area::new(pos.into(), (width, height).into()),
        start,
    )
}

impl Ime {
    pub(crate) fn start_xim(&mut self, x11: &crate::x11::State) {
        if !self.ready || self.xim_started || x11.wm.is_none() {
            return;
        }
        let Some(display) = &x11.display else { return };
        self.xim_started = true;
        let mut cmd = Command::new("/usr/libexec/ibus-x11");
        cmd.envs(appearance::get().vars())
            .env("GDK_BACKEND", "x11")
            .env("DISPLAY", &display.name)
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("XAUTHORITY")
            .stdin(Stdio::null())
            .stdout(Stdio::null());
        if let Some(auth) = &display.auth {
            cmd.env("XAUTHORITY", auth);
        }
        match cmd.spawn() {
            Ok(mut child) => {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
            }
            Err(err) => eprintln!("XIM unavailable: {err}"),
        }
    }
    pub(crate) fn command(&self, line: String) -> bool {
        self.pipe
            .as_ref()
            .is_some_and(|tx| tx.try_send(line).is_ok())
    }
    pub fn reset_focus(&mut self) {
        self.candidates.clear();
        self.caret = None;
        self.focused = false;
    }
    // Toolkit-managed contexts may handle the key themselves. Only confirmed
    // IBus state changes following the toggle key should display a popup.
    pub fn watch_mode_key(&mut self, key: u32, alt: bool, symbol: Keysym) {
        if (!alt && (key == 93 || symbol == Keysym::Zenkaku_Hankaku)) || (alt && key == 49) {
            self.mode_key = Some(Instant::now());
        }
    }
    pub fn popup_timeout(&self) -> Option<Duration> {
        self.popup_until
            .map(|t| t.saturating_duration_since(Instant::now()))
    }
    pub fn expire_popup(&mut self, locked: bool) -> bool {
        if locked {
            self.mode_key = None;
        }
        if locked || self.popup_timeout() == Some(Duration::ZERO) {
            return self.popup_until.take().is_some();
        }
        false
    }
    pub(super) fn mode_popup(
        &self,
        tiles: &mut Vec<Tile>,
        areas: &[outputs::Area],
        edge: placement::Edge,
    ) {
        if self.popup_until.is_none() || self.mode.is_none() {
            return;
        }
        let Some(t) = tiles
            .iter()
            .find(|t| t.action == Control::Status(status::Item::Ime) && !t.in_menu)
        else {
            return;
        };
        let Some(area) = areas.iter().find(|a| a.contains(t.rect.loc)) else {
            return;
        };
        let h = row_height();
        let w = scaled_menu_width(164, area.size.w);
        let pos = t.rect.loc;
        let (x, y) = match edge {
            placement::Edge::Left => (pos.x + t.rect.size.w + 5, pos.y),
            placement::Edge::Right => (pos.x - w - 5, pos.y),
            placement::Edge::Bottom => (pos.x + (t.rect.size.w - w) / 2, pos.y - h - 5),
        };
        let x = x.clamp(area.loc.x, area.loc.x + (area.size.w - w).max(0));
        let y = y.clamp(area.loc.y, area.loc.y + (area.size.h - h).max(0));
        let mut hint = Tile::text_hint(x, y, w, self.mode_name().into(), true);
        hint.label.calendar_cell = true;
        tiles.insert(0, hint);
    }
    pub fn shortcut(&mut self, key: u32, alt: bool, symbol: Keysym) -> bool {
        if self.pipe.is_none() {
            return false;
        }
        let Some(target) = self.key_mode(key, alt, symbol) else {
            return false;
        };
        self.select(Some(target));
        true
    }
    fn key_mode(&self, key: u32, alt: bool, symbol: Keysym) -> Option<Mode> {
        if !self.focused || !self.candidates.is_empty() {
            return None;
        }
        let current = self.mode?;
        if !alt && symbol == Keysym::Zenkaku_Hankaku {
            return Some(if current == Direct { Hiragana } else { Direct });
        }
        match (key, alt) {
            (93, false) | (49, true) => Some(if current == Direct { Hiragana } else { Direct }),
            // Pass Henkan through to the engine when conversion is already on.
            (100, false) if current == Direct => Some(Hiragana),
            (102, false) => Some(Direct),
            _ => None,
        }
    }
    pub fn can_reconvert(&self) -> bool {
        self.focused && self.mode == Some(Hiragana) && self.candidates.is_empty()
    }
    pub fn starting(&self) -> bool {
        self.pipe.is_some() && !self.ready
    }
    #[cfg(feature = "smoke-test")]
    pub fn input_ready(&self) -> bool {
        self.focused
    }
    #[cfg(feature = "smoke-test")]
    pub fn test_caret(&self, view: &View) -> Pos {
        let r = self
            .caret
            .unwrap()
            .position(view.origin, view.rect(), false)
            .unwrap();
        r.loc + Pos::from((0, r.size.h / 2))
    }
    #[cfg(feature = "smoke-test")]
    pub fn check_candidates(&self, view: &View, areas: &[outputs::Area]) {
        let x11 = view.window.x11_surface().is_some();
        let caret = self.caret.expect("missing caret");
        assert_ne!(caret.relative, x11);
        assert!(
            caret.position(view.origin, view.rect(), x11).is_some(),
            "caret outside window"
        );
        let mut rows = Vec::new();
        self.overlay(&mut rows, areas, view);
        assert!(!rows.is_empty());
        assert!(rows.iter().all(|t| t.label.use_palette && !t.label.menu));
        assert_eq!(rows.iter().filter(|t| t.label.active).count(), 1);
        println!("PASS candidate anchor and palette");
    }
    pub(super) fn mode_name(&self) -> &'static str {
        self.mode
            .map_or("—", |m| crate::i18n::tr(MODES[m as usize].3))
    }
    pub fn label(&self) -> &'static str {
        self.mode.map_or("—", |m| MODES[m as usize].2)
    }
    pub(super) fn select(&mut self, mode: Option<Mode>) {
        let Some(current) = self.mode else { return };
        let next = mode.unwrap_or(if current == Direct { Hiragana } else { Direct });
        if let Some(pipe) = &mut self.pipe {
            if pipe.try_send(format!("mode {}", next as u8)).is_err() {
                self.mode = None;
            }
        }
    }
    pub(super) fn menu(&self, rows: &mut Vec<Tile>, p: Pos, area: outputs::Area) {
        let w = scaled_menu_width(216, area.size.w);
        let x = p.x.min(area.loc.x + area.size.w - w);
        let y =
            p.y.min((area.loc.y + area.size.h - 8 * row_height()).max(area.loc.y));
        rows.push(Tile::new(
            x,
            y,
            w,
            crate::i18n::tr("入力モード     ×").into(),
            true,
            Control::Dismiss,
        ));
        for (i, (m, _, _, name)) in MODES.iter().enumerate() {
            let mark = if Some(*m) == self.mode { "✓" } else { "　" };
            rows.push(Tile::new(
                x,
                y + (i as i32 + 1) * row_height(),
                w,
                format!("{mark}  {}", crate::i18n::tr(name)),
                false,
                Control::SetIme(*m),
            ));
        }
        rows.push(Tile::new(
            x,
            y + 7 * row_height(),
            w,
            crate::i18n::tr("Mozc の設定…").into(),
            false,
            Control::ImeSettings,
        ));
    }

    fn update(&mut self, line: &str) {
        if line == "focus" || line == "blur" {
            self.reset_focus();
            self.focused = line == "focus";
        } else if line.starts_with("relative ") || line.starts_with("absolute ") {
            self.caret = Caret::parse(line);
        } else if let Some(name) = line.strip_prefix("mode ") {
            let mode = MODES.iter().find(|m| m.1 == name).map(|m| m.0);
            if mode != self.mode
                && mode.is_some()
                && self
                    .mode_key
                    .take()
                    .is_some_and(|t| t.elapsed() < Duration::from_secs(1))
            {
                self.popup_until = Some(Instant::now() + Duration::from_millis(950));
            }
            self.mode = mode;
        } else if let Some(page) = line.strip_prefix("page\t") {
            let mut fields = page.split('\t');
            self.cursor = fields.next().and_then(|s| s.parse().ok()).unwrap_or(0);
            self.candidates = fields.take(10).map(str::to_owned).collect();
        } else if line == "hide" {
            self.candidates.clear();
        }
    }
    pub(super) fn overlay(&self, tiles: &mut Vec<Tile>, areas: &[outputs::Area], view: &View) {
        if self.candidates.is_empty() || areas.is_empty() {
            return;
        }
        let caret = self.caret.and_then(|c| {
            c.position(
                view.origin,
                view.rect(),
                view.window.x11_surface().is_some(),
            )
        });
        let (bounds, start) = placement(
            areas,
            view.rect(),
            caret,
            self.candidates.len(),
            self.cursor,
        );
        for (i, text) in self
            .candidates
            .iter()
            .enumerate()
            .skip(start)
            .take((bounds.size.h / row_height()) as usize)
        {
            tiles.insert(
                0,
                Tile::text_hint(
                    bounds.loc.x,
                    bounds.loc.y + (i - start) as i32 * row_height(),
                    bounds.size.w,
                    format!("{}  {text}", i + 1),
                    self.cursor == i,
                ),
            );
        }
    }
}

pub fn start(handle: LoopHandle<'static, App>, app: &mut App, direct: bool) -> outputs::Result<()> {
    if !appearance::get().mozc {
        return Ok(());
    }
    let dir = tempfile::Builder::new()
        .prefix("laterstep-ime-")
        .tempdir_in(gio::glib::user_runtime_dir())?;
    let (pipe, input) = UnixStream::pair()?;

    let address = format!("unix:path={}/bus", dir.path().display());
    // GTK watches the IBus name on the application's session bus too.
    // Only share it for a dedicated login or the isolated login test.
    let login = (direct && std::env::var("LATERSTEP_SESSION").as_deref() == Ok("1"))
        || (cfg!(feature = "smoke-test")
            && (std::env::var_os("LATERSTEP_LOGIN_TEST").is_some()
                || std::env::var_os("LATERSTEP_IME_CLIENT").is_some()));
    let mut command = if login {
        let mut command = Command::new("/usr/bin/python3");
        command.env_remove("IBUS_ADDRESS_FILE");
        command
    } else {
        let mut command = Command::new("/usr/bin/dbus-run-session");
        command
            .args(["--", "/usr/bin/python3"])
            .env("IBUS_ADDRESS_FILE", dir.path().join("address"));
        command
    };
    let mut child = command
        .args(["-I", "-c", include_str!("ime.py")])
        .env("IBUS_ADDRESS", &address)
        .env("WAYLAND_DISPLAY", &app.shell.socket)
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_SOCKET")
        .env("GIO_USE_VFS", "local")
        .stdin(Stdio::from(std::os::fd::OwnedFd::from(input)))
        .stdout(Stdio::piped())
        .spawn()?;
    let output = child.stdout.take().unwrap();
    let (tx, rx) = channel::channel::<String>();
    handle.insert_source(rx, |event, _, app| {
        match event {
            channel::Event::Msg(line) => {
                if let Some(path) = line.strip_prefix("address ") {
                    appearance::set_ibus_file(path);
                    return;
                }
                if let Some(result) = line.strip_prefix("text ") {
                    if let Some(reply) = result.strip_prefix('L') {
                        app.launcher_reply(reply);
                    } else {
                        app.input_reply(result);
                    }
                    return;
                }
                if line == "ready" {
                    app.shell.ime.ready = true;
                    app.shell.ime.start_xim(&app.x11);
                    crate::session::record("ime=ready");
                    return;
                }
                if app.lock.active && !line.starts_with("mode ") {
                    return;
                }
                if line.starts_with("mode ") {
                    let before = app.shell.ime.mode;
                    app.shell.ime.update(&line);
                    if before == app.shell.ime.mode
                        || !app.preferences.status.enabled
                        || !app.preferences.status.ime
                    {
                        return;
                    }
                } else {
                    if line == "hide" && app.shell.ime.candidates.is_empty() {
                        return;
                    }
                    let had = !app.shell.ime.candidates.is_empty();
                    app.shell.ime.update(&line);
                    if !had && app.shell.ime.candidates.is_empty() {
                        return;
                    }
                }
            }
            channel::Event::Closed => {
                app.shell.ime = Ime::default();
                eprintln!("LaterStep: Mozc panel stopped");
            }
        }
        app.dirty |= !app.lock.active;
    })?;
    std::thread::Builder::new()
        .name("ime".into())
        .spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
            let _ = child.wait();
        })?;
    appearance::set_ibus_address(address);
    app.shell.ime.directory = Some(dir);
    let (commands, lines) = std::sync::mpsc::sync_channel::<String>(512);
    std::thread::Builder::new()
        .name("ime-commands".into())
        .spawn(move || {
            let mut pipe = pipe;
            for line in lines {
                if writeln!(pipe, "{line}").is_err() {
                    break;
                }
            }
        })?;
    app.shell.ime.pipe = Some(commands);
    crate::text_input::register(&app.dh);
    Ok(())
}

#[test]
fn modes_and_candidates() {
    let mut ime = Ime::default();
    for (m, key, label, _) in MODES {
        ime.update(&format!("mode {key}"));
        assert_eq!(ime.mode, Some(m));
        assert_eq!(ime.label(), label);
    }
    ime.update("page\t1\t日本\t二本");
    assert_eq!(ime.candidates.len(), 2);
    assert_eq!(ime.cursor, 1);
    ime.update("hide");
    assert!(ime.candidates.is_empty());
}

#[test]
fn caret_anchors_and_fallback() {
    let area = |x, y, w, h| outputs::Area::new((x, y).into(), (w, h).into());
    let screens = [area(0, 0, 800, 600), area(800, 0, 600, 480)];
    let window = area(620, 30, 780, 450);
    let origin = (608, 20).into();
    let local = Caret::parse("relative 782 400 0 22").unwrap();
    let global = Caret::parse("absolute 1390 420 1 22").unwrap();
    let anchor = local.position(origin, window, false);
    assert_eq!(anchor, global.position(origin, window, true));
    let (bounds, start) = placement(&screens, window, anchor, 4, 0);
    assert_eq!(
        bounds,
        area(1080, 420 - 4 - 4 * row_height(), 320, 4 * row_height())
    );
    assert_eq!(start, 0);
    assert_eq!(placement(&screens, window, None, 1, 0).0.loc.x, 940);
    let (bounds, _) = placement(&screens, window, Some(area(700, 45, 1, 15)), 2, 0);
    assert_eq!(bounds.loc, (480, 64).into());
    let (bounds, start) = placement(
        &[area(0, 0, 220, 200)],
        window,
        Some(area(12, 100, 1, 20)),
        10,
        9,
    );
    assert_eq!(start + (bounds.size.h / row_height()) as usize, 10);
    assert!(bounds.loc.y + bounds.size.h <= 100);
    assert!(Caret::parse("absolute 2147483647 0 0 10").is_none());
    assert!(Caret::parse("relative 0 0 0 0").is_none());
}
#[test]
fn ime_keys_require_focus_and_leave_candidates_to_mozc() {
    let mut ime = Ime {
        mode: Some(Direct),
        ..Default::default()
    };
    assert_eq!(ime.key_mode(93, false, Keysym::grave), None);
    ime.update("focus");
    assert_eq!(ime.key_mode(49, true, Keysym::grave), Some(Hiragana));
    assert_eq!(ime.key_mode(49, false, Keysym::grave), None);
    assert_eq!(
        ime.key_mode(49, false, Keysym::Zenkaku_Hankaku),
        Some(Hiragana)
    );
    ime.update("mode Hiragana");
    assert_eq!(ime.key_mode(93, false, Keysym::grave), Some(Direct));
    ime.update("relative 1 2 3 12");
    ime.update("page\t0\t候補");
    assert_eq!(ime.key_mode(100, false, Keysym::grave), None);
    ime.update("blur");
    assert!(ime.caret.is_none() && ime.candidates.is_empty());
}

#[test]
fn ime_popup_requires_a_recent_key_and_confirmed_mode() {
    let mut ime = Ime::default();
    ime.update("mode Direct");
    assert!(ime.popup_timeout().is_none());
    ime.watch_mode_key(49, false, Keysym::Zenkaku_Hankaku);
    ime.update("mode Direct");
    assert!(ime.popup_timeout().is_none());
    ime.update("mode Hiragana");
    assert!(ime.popup_timeout().is_some());
    let mut tiles = vec![Tile::new(
        732,
        15,
        SIDE,
        "あ".into(),
        false,
        Control::Status(status::Item::Ime),
    )];
    let a = outputs::Area::new((0, 0).into(), (800, 600).into());
    ime.mode_popup(&mut tiles, &[a], placement::Edge::Right);
    assert_eq!(tiles[0].action, Control::Hint);
    assert!(a.contains_rect(tiles[0].rect));
    assert!(tiles[0].rect.loc.x + tiles[0].rect.size.w < 732);
    ime.popup_until = Some(Instant::now());
    assert!(ime.expire_popup(false));
    assert!(ime.popup_timeout().is_none());
    ime.watch_mode_key(49, false, Keysym::Zenkaku_Hankaku);
    ime.expire_popup(true);
    ime.update("mode Direct");
    assert!(ime.popup_timeout().is_none());
}
