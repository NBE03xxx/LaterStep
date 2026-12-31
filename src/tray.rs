//! Two-column status tray. Only the D-Bus worker talks to applications.
use super::*;
use smithay::reexports::calloop::{channel, LoopHandle};
use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    process::{Command, Stdio},
};

#[derive(Default)]
pub struct Tray {
    pipe: Option<UnixStream>,
    pub ready: bool,
    items: Vec<Item>,
    folded: bool,
    page: usize,
    token: u64,
    pending: Option<(u32, Pos)>,
    rows: Vec<(String, Control)>,
    menu_page: usize,
    parents: Vec<i32>,
}
struct Item {
    id: u32,
    ident: String,
    hidden: bool,
    title: String,
    icon: String,
    pixels: Option<cairo::ImageSurface>,
    attention: bool,
    nextcloud: bool,
}

fn pixmap(data: &str) -> Option<cairo::ImageSurface> {
    if data.is_empty() || data.len() > 350000 {
        return None;
    }
    let mut bytes = gio::glib::base64_decode(data);
    let size = ((bytes.len() / 4) as f64).sqrt() as i32;
    if !(1..=256).contains(&size) || bytes.len() != (size * size * 4) as usize {
        return None;
    }
    for p in bytes.chunks_exact_mut(4) {
        let a = p[0] as u32;
        let c = |n: u8| (a * n as u32 + 127) / 255;
        let argb = a << 24 | c(p[1]) << 16 | c(p[2]) << 8 | c(p[3]);
        p.copy_from_slice(&argb.to_ne_bytes());
    }
    cairo::ImageSurface::create_for_data(bytes, cairo::Format::ARgb32, size, size, size * 4).ok()
}

fn identifier(raw: &str) -> String {
    if raw.eq_ignore_ascii_case("dropbox")
        || raw.to_ascii_lowercase().starts_with("dropbox-client-")
    {
        return "dropbox-client-*".into();
    }
    raw.replace([';', '*'], "_")
}
fn hidden(ident: &str, rules: &[String]) -> bool {
    rules.iter().any(|r| {
        r == ident
            || (r == "dropbox" && ident == "dropbox-client-*")
            || r.strip_suffix('*')
                .is_some_and(|prefix| ident.starts_with(prefix))
    })
}
impl Tray {
    pub fn identifiers(&self) -> String {
        let mut ids: Vec<_> = self.items.iter().map(|item| item.ident.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        ids.join(";")
    }
    pub fn filter(&mut self, rules: &[String]) {
        self.page = 0;
        for item in &mut self.items {
            item.hidden = hidden(&item.ident, rules);
        }
    }
    fn visible(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| !i.hidden)
    }

    pub(super) fn cancel(&mut self) {
        self.pending = None;
        self.rows.clear();
        self.parents.clear();
        self.menu_page = 0;
    }
    fn capacity(&self, height: i32) -> usize {
        ((height - 20 - SIDE - H - H) / H).clamp(1, 5) as usize * 2
    }
    pub(super) fn height(&self, height: i32) -> i32 {
        if self.visible().next().is_none() {
            return 0;
        }
        let rows = if self.folded {
            0
        } else {
            self.visible()
                .count()
                .min(self.capacity(height))
                .div_ceil(2)
        };
        (1 + rows as i32) * H
    }
    pub(super) fn tiles(
        &self,
        tiles: &mut Vec<Tile>,
        x: i32,
        y: i32,
        height: i32,
        status_height: i32,
    ) {
        if self.visible().next().is_none() || y + H > height {
            return;
        }
        let count = self.visible().count();
        let limit = self.capacity(height - status_height);
        let pages = count.div_ceil(limit);
        let page = self.page % pages;
        let caption = if self.folded {
            format!("▸ {count}")
        } else if pages > 1 {
            format!("{}/{} ›", page + 1, pages)
        } else {
            format!("▾ {count}")
        };
        tiles.push(Tile::new(x, y, SIDE, caption, false, Control::TrayFold));
        if self.folded {
            return;
        }
        for (i, item) in self.visible().skip(page * limit).take(limit).enumerate() {
            let top = y + (1 + i as i32 / 2) * H;
            if top + H > height {
                break;
            }
            let mut tile = Tile::new(
                x + i as i32 % 2 * (SIDE / 2),
                top,
                SIDE / 2,
                item.title.clone(),
                item.attention,
                Control::Tray(item.id),
            );
            tile.label.tray = true;
            if item.pixels.is_none() {
                tile.label.menu_icon = Some(item.icon.clone());
            }
            tiles.push(tile);
        }
    }
    pub(super) fn image(&self, action: Control) -> Option<cairo::ImageSurface> {
        let Control::Tray(id) = action else {
            return None;
        };
        self.items.iter().find(|i| i.id == id)?.pixels.clone()
    }
    pub(super) fn media_command(&mut self, id: u32, op: &str, payload: &str) -> bool {
        let Some(pipe) = &mut self.pipe else {
            return false;
        };
        let line = format!("media {id} {op} {payload}\n");
        match pipe.write(line.as_bytes()) {
            Ok(n) if n == line.len() => true,
            Ok(_) => {
                let _ = pipe.shutdown(std::net::Shutdown::Write);
                false
            }
            Err(_) => false,
        }
    }
    pub(super) fn advance(&mut self, height: i32) {
        let pages = self.visible().count().div_ceil(self.capacity(height));
        self.page %= pages.max(1);
        if !self.folded && self.page + 1 < pages {
            self.page += 1;
        } else {
            self.folded = !self.folded;
            self.page = 0;
        }
    }
    pub(super) fn nextcloud(&self) -> Option<u32> {
        self.items
            .iter()
            .find(|item| item.nextcloud)
            .map(|item| item.id)
    }
    pub(super) fn open(&mut self, id: u32, active: bool, p: Pos) {
        self.parents.push(0);
        self.send(id, if active { "activate" } else { "menu" }, 0, p);
    }
    pub(super) fn send(&mut self, id: u32, op: &str, value: i32, pos: Pos) {
        self.token = self.token.wrapping_add(1);
        if let Some(pipe) = &mut self.pipe {
            let command = format!("{op} {id} {value} {} {} {}\n", self.token, pos.x, pos.y);
            if pipe.write(command.as_bytes()).ok() == Some(command.len()) && op != "run" {
                self.pending = Some((id, pos));
            }
        }
    }
    pub(super) fn menu(&self, tiles: &mut Vec<Tile>, p: Pos, area: outputs::Area) {
        let width = scaled_menu_width(310, area.size.w);
        let limit = (area.size.h / row_height() - 2).clamp(1, 15) as usize;
        let pages = self.rows.len().div_ceil(limit).max(1);
        let page = self.menu_page % pages;
        let n = self.rows.len().min(limit) + 1 + usize::from(pages > 1);
        let x = p.x.min(area.loc.x + area.size.w - width);
        let y = p.y.min((area.size.h - n as i32 * row_height()).max(0));
        let Some((id, _)) = self.pending else { return };
        let title = self
            .items
            .iter()
            .find(|i| i.id == id)
            .map_or("Tray", |i| &i.title);
        let (title, action) = if self.parents.len() > 1 {
            (format!("‹  {title}"), Control::TrayBack)
        } else {
            (format!("{title}   ×"), Control::Dismiss)
        };
        tiles.push(Tile::new(x, y, width, title, true, action));
        for (j, (label, action)) in self.rows.iter().skip(page * limit).take(limit).enumerate() {
            tiles.push(Tile::new(
                x,
                y + (j as i32 + 1) * row_height(),
                width,
                label.clone(),
                false,
                *action,
            ));
        }
        if pages > 1 {
            tiles.push(Tile::new(
                x,
                y + (limit as i32 + 1) * row_height(),
                width,
                format!("{}   {}/{} ›", crate::i18n::tr("次へ"), page + 1, pages),
                false,
                Control::TrayNext,
            ));
        }
    }
    pub(super) fn navigate(&mut self, action: Control) {
        let Some((id, pos)) = self.pending else {
            return;
        };
        match action {
            Control::TrayNext => {
                self.menu_page += 1;
                return;
            }
            Control::TrayBack => {
                self.parents.pop();
            }
            Control::TraySub(i) => self.parents.push(i),
            _ => return,
        }
        self.menu_page = 0;
        self.rows.clear();
        self.send(id, "menu", *self.parents.last().unwrap_or(&0), pos);
    }
}

impl App {
    fn tray_update(&mut self, line: &str) {
        if self.media_event(line) {
            return;
        }
        if line == "ready" {
            crate::session::record("tray=ready");
            self.shell.tray.ready = true;
            return;
        }
        let mut fields = line.split('\t');
        let (Some(op), Some(num)) = (fields.next(), fields.next()) else {
            return;
        };
        let tray = &mut self.shell.tray;
        if matches!(op, "item" | "remove") {
            let Ok(id) = num.parse::<u32>() else { return };
            let index = tray.items.iter().position(|i| i.id == id);
            let mut redraw = index.is_some_and(|i| !tray.items[i].hidden);
            if op == "remove" {
                let Some(i) = index else { return };
                tray.items.remove(i);
                if tray.pending.is_some_and(|p| p.0 == id) {
                    self.shell.dismiss_menu();
                }
            } else {
                let (Some(title), Some(icon), Some(data), Some(flag)) =
                    (fields.next(), fields.next(), fields.next(), fields.next())
                else {
                    return;
                };
                let nextcloud = fields.next() == Some("1");
                let ident = identifier(if id == 0 {
                    "dropbox"
                } else {
                    fields.next().filter(|s| !s.is_empty()).unwrap_or(icon)
                });
                let item = Item {
                    hidden: hidden(&ident, &self.preferences.status.hidden),
                    ident,
                    id,
                    title: title.into(),
                    icon: icon.into(),
                    pixels: pixmap(data),
                    attention: flag == "1",
                    nextcloud,
                };
                redraw |= !item.hidden;
                if let Some(i) = index {
                    tray.items[i] = item;
                } else {
                    tray.items.push(item);
                    crate::session::record(if id == 0 {
                        "tray=fallback"
                    } else {
                        "tray=registered"
                    });
                }
            }
            for cache in &mut self.shell.cache {
                cache.retain(|(c, _), _| *c != Control::Tray(id));
            }
            if !redraw || !self.preferences.status.show_tray() {
                return;
            }
        } else {
            let Some((id, pos)) = tray.pending else {
                return;
            };
            if num.parse::<u64>().ok() != Some(tray.token) || self.lock.active {
                return;
            }
            if op == "done" {
                tray.cancel();
                return;
            }
            tray.rows.clear();
            while let (Some(index), Some(kind), Some(label)) =
                (fields.next(), fields.next(), fields.next())
            {
                let Ok(i) = index.parse() else { continue };
                let row = match kind {
                    "run" => (label.to_string(), Control::TrayRun(id, i)),
                    "sub" => (format!("{label}  ›"), Control::TraySub(i)),
                    _ => (label.to_string(), Control::Dismiss),
                };
                tray.rows.push(row);
            }
            if tray.rows.is_empty() {
                tray.rows.push((
                    crate::i18n::tr("操作できる項目がありません").into(),
                    Control::Dismiss,
                ));
            }
            self.shell.menu = Some(pos);
            self.shell.center = Some(CenterPage::Tray);
        }
        self.dirty |= !self.lock.active;
    }
}

pub fn start(handle: LoopHandle<'static, App>, app: &mut App) -> outputs::Result<()> {
    if let Some(pipe) = app.shell.tray.pipe.as_mut() {
        if app.preferences.status.show_tray() {
            pipe.write_all(b"enable-tray\n")?;
        }
        return Ok(());
    }
    app.shell.tray.ready = true;
    let media = std::env::var("LATERSTEP_SESSION").as_deref() == Ok("1")
        || std::env::var_os("LATERSTEP_MEDIA_PREVIEW").is_some();
    if !media
        && (!app.preferences.status.show_tray() || std::env::var_os("LATERSTEP_TRAY").is_none())
    {
        return Ok(());
    }
    let (pipe, input) = UnixStream::pair()?;
    pipe.set_nonblocking(true)?;
    let mut child = Command::new("/usr/bin/python3")
        .args([
            "-I",
            "-c",
            concat!(include_str!("media.py"), "\n", include_str!("tray.py")),
        ])
        .env(
            "LATERSTEP_TRAY_DISABLED",
            if app.preferences.status.show_tray() {
                "0"
            } else {
                "1"
            },
        )
        .env("LATERSTEP_MEDIA", if media { "1" } else { "0" })
        .env("WAYLAND_DISPLAY", &app.shell.socket)
        .env_remove("WAYLAND_SOCKET")
        .env(
            "LATERSTEP_SYNC_ERROR",
            crate::i18n::tr("同期状態を取得できません"),
        )
        .stdin(Stdio::from(std::os::fd::OwnedFd::from(input)))
        .stdout(Stdio::piped())
        .spawn()?;
    let output = child.stdout.take().unwrap();
    let (tx, rx) = channel::channel::<String>();
    handle.insert_source(rx, |event, _, app| match event {
        channel::Event::Msg(line) => app.tray_update(&line),
        channel::Event::Closed => {
            if app.shell.tray.pending.is_some() {
                app.shell.dismiss_menu();
            }
            app.media_event("media");
            app.shell.tray = Tray::default();
            app.shell.tray.ready = true;
            app.dirty = true;
        }
    })?;
    std::thread::Builder::new()
        .name("tray".into())
        .spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
            let _ = child.wait();
        })?;
    app.shell.tray.ready = false;
    app.shell.tray.pipe = Some(pipe);
    Ok(())
}

#[test]
fn validate_pixmaps() {
    assert!(pixmap("").is_none());
    assert!(pixmap("AQID").is_none());
    let mut image = pixmap("gP8AAA==").unwrap();
    assert_eq!(&*image.data().unwrap(), &0x80800000u32.to_ne_bytes());
}

#[test]
fn dropbox_and_hidden_tray_layout() {
    let rules = vec![identifier("dropbox-client-123")];
    assert!(hidden(&identifier("dropbox-client-456"), &rules));
    assert!(hidden(&identifier("dropbox"), &rules));
    let mut tray = Tray::default();
    for (id, ident) in ["one", "two", "three"].into_iter().enumerate() {
        tray.items.push(Item {
            id: id as u32,
            ident: ident.into(),
            hidden: false,
            title: ident.into(),
            icon: String::new(),
            pixels: None,
            attention: false,
            nextcloud: false,
        });
    }
    assert_eq!(tray.height(800), 3 * H);
    tray.filter(&["one".into()]);
    assert_eq!(tray.height(800), 2 * H);
    let mut tiles = vec![];
    tray.tiles(&mut tiles, 0, 0, 800, 0);
    assert_eq!(tiles[1].action, Control::Tray(1));
    assert_eq!(tiles[1].rect.loc.x, 0);
    tray.filter(&["*".into()]);
    assert_eq!(tray.height(800), 0);
    assert_eq!(tray.identifiers(), "one;three;two");
    tray.filter(&[]);
    assert_eq!(tray.height(800), 3 * H);
}
