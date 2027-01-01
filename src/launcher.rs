//! A transient shell overlay. Only visible cells request icon buffers.
use super::*;
use crate::i18n::tr;
use smithay::input::keyboard::Keysym;
use std::collections::VecDeque;

pub(super) const CAPTION_Y: i32 = 52;
const NEW: usize = usize::MAX - 1;
const RECENT: usize = usize::MAX - 2;

#[derive(Default, Clone)]
pub(super) struct Discovery {
    fresh: std::collections::HashSet<String>,
    recent: VecDeque<String>,
}
impl Discovery {
    pub(super) fn update(&mut self, old: &[apps::Entry], current: &[apps::Entry]) {
        let old: std::collections::HashSet<_> = old.iter().map(|a| &a.id).collect();
        self.fresh = current
            .iter()
            .filter(|a| !old.contains(&a.id) || self.fresh.contains(&a.id))
            .map(|a| a.id.clone())
            .collect();
        self.recent.retain(|id| current.iter().any(|a| a.id == *id));
    }
    pub(super) fn used(&mut self, id: &str, remember: bool) {
        self.fresh.remove(id);
        if remember {
            self.recent.retain(|s| s != id);
            self.recent.push_front(id.to_owned());
            self.recent.truncate(20);
        }
    }
}
const FAV: usize = usize::MAX;
#[derive(Clone, Copy, Debug, Hash, Eq, PartialEq)]
pub enum Button {
    Category(usize),
    Add,
    Previous,
    Next,
    Search,
    Close,
}
use Button::{Add, Category, Close, Next, Previous, Search};
use Control::{Launch, Launcher as Item};

#[derive(Default)]
pub(crate) struct Launcher {
    discovery: Discovery,
    anchor: Pos,
    groups: Vec<usize>,
    group: usize,
    results: Vec<usize>,
    selected: usize,
    category_focus: bool,
    searching: bool,
    query: String,
    preedit: String,
    context: Option<(usize, Pos)>,
    ime: bool,
    pending: VecDeque<Keysym>,
    focus: Option<x11::Focus>,
    #[cfg(feature = "smoke-test")]
    pub(crate) opened: Option<std::time::Instant>,
}
struct Layout {
    x: i32,
    y: i32,
    width: i32,
    left: i32,
    cols: usize,
    rows: usize,
    cell: i32,
    h: i32,
}
impl Layout {
    fn new(area: outputs::Area, h: i32) -> Self {
        let width = (620 * h / H).min(810).min(area.size.w).max(1);
        let left = (width / 3).min(184 * h / H);
        let cols = ((width - left) / (104 * h / H)).clamp(1, 5) as usize;
        let cell = h + CAPTION_Y + 4;
        let rows = ((area.size.h * 7 / 10 - 3 * h) / cell).clamp(1, 5) as usize;
        Self {
            x: area.loc.x + (area.size.w - width) / 2,
            y: area.loc.y + ((area.size.h - 3 * h - rows as i32 * cell) / 2).max(0),
            width,
            left,
            cols,
            rows,
            cell,
            h,
        }
    }
    fn page(&self) -> usize {
        self.rows * self.cols
    }
}
impl Launcher {
    fn layout(&self, app: &App) -> Layout {
        let a = app
            .areas
            .iter()
            .find(|a| a.contains(self.anchor))
            .or(app.areas.first())
            .copied()
            .unwrap_or_else(|| outputs::Area::from_size(app.shell.size));
        Layout::new(a, row_height())
    }
    pub(super) fn can_reload(&self) -> bool {
        self.context.is_none() && self.pending.is_empty() && self.preedit.is_empty()
    }
    pub(super) fn sync(&mut self, d: &Discovery) {
        self.discovery = d.clone();
    }
    pub(super) fn repopulate(&mut self, old: &[apps::Entry], apps: &[apps::Entry]) {
        let selected = self.results.get(self.selected).map(|&i| &old[i].id);
        self.populate(apps);
        if let Some(id) = selected {
            self.selected = self
                .results
                .iter()
                .position(|&i| &apps[i].id == id)
                .unwrap_or(0);
        }
    }
    pub(super) fn populate(&mut self, apps: &[apps::Entry]) {
        let group = self.groups.get(self.group).copied().unwrap_or(0);
        self.groups.clear();
        self.groups.extend([0, FAV]);
        if !self.discovery.fresh.is_empty() {
            self.groups.push(NEW);
        }
        if !self.discovery.recent.is_empty() {
            self.groups.push(RECENT);
        }
        self.groups.extend(
            (1..apps::GROUPS.len()).filter(|g| apps.iter().any(|a| a.groups & (1 << g) != 0)),
        );
        self.group = self.groups.iter().position(|g| *g == group).unwrap_or(0);
        self.filter(apps);
    }
    fn filter(&mut self, apps: &[apps::Entry]) {
        let key = apps::search_key(&format!("{}{}", self.query, self.preedit));
        let group = self.groups[self.group];
        self.results = apps
            .iter()
            .enumerate()
            .filter(|(_, a)| {
                (if group == NEW {
                    self.discovery.fresh.contains(&a.id)
                } else if group == RECENT {
                    self.discovery.recent.contains(&a.id)
                } else if group == FAV {
                    appearance::desktop().first.contains(&a.id)
                } else {
                    a.groups & (1 << group) != 0
                }) && key.split_whitespace().all(|word| a.search.contains(word))
            })
            .map(|(i, _)| i)
            .collect();
        let key = key.trim();
        if !key.is_empty() || group == RECENT {
            self.results.sort_by_cached_key(|&i| {
                let a = &apps[i];
                let name = apps::search_key(&a.name);
                let rank = if key.is_empty() || name == key {
                    0
                } else if name.starts_with(key) {
                    1
                } else if name.contains(key) {
                    2
                } else {
                    3
                };
                (
                    rank,
                    group != RECENT && !appearance::desktop().first.contains(&a.id),
                    self.discovery
                        .recent
                        .iter()
                        .position(|s| s == &a.id)
                        .unwrap_or(usize::MAX),
                )
            });
        }
        self.selected = 0;
        self.context = None;
    }
    fn page_by(&mut self, n: i32, size: usize) {
        self.selected = self
            .selected
            .saturating_add_signed(n as isize * size as isize)
            .min(self.results.len().saturating_sub(1));
        self.category_focus = false;
        self.context = None;
    }
    pub(super) fn hit(&self, app: &App, p: Pos) -> Control {
        let fresh;
        let tiles = if app.dirty {
            fresh = self.tiles(app);
            &fresh
        } else {
            &app.shell.panels
        };
        tiles
            .iter()
            .filter(|t| t.in_menu)
            .find(|t| t.rect.contains(p))
            .map_or(Control::Dismiss, |t| t.action)
    }
    pub(super) fn tiles(&self, app: &App) -> Vec<Tile> {
        let l = self.layout(app);
        let Layout {
            x,
            y,
            width: w,
            left,
            cols,
            rows,
            cell,
            h,
        } = l;
        let top = y + 2 * h;
        let bottom = top + rows as i32 * cell;
        let mut tiles = Vec::new();
        let mut push = |x, y, w, height, text: String, active, action| {
            let mut t = Tile::new(x, y, w, text, active, action);
            t.in_menu = true;
            t.label.menu = true;
            t.label.use_palette = true;
            t.label.height = height;
            t.rect.size.h = height;
            if let Launch(i) = action {
                t.label.menu_icon = Some(app.shell.apps[i].id.clone());
            }
            if app.shell.hover == Some(action) && !matches!(action, Control::Readout | Item(Search))
            {
                if matches!(action, Item(Category(_)) | Launch(_)) {
                    t.label.outlined = true;
                } else {
                    t.label.active = true;
                }
            }
            tiles.push(t);
        };
        if let Some((i, p)) = self.context {
            let pinned = app.shell.pins.0[pins::GLOBAL].contains(&app.shell.apps[i].id);
            let cw = (220 * h / H).min(w);
            push(
                p.x.clamp(x, x + w - cw),
                p.y.clamp(y, bottom),
                cw,
                h,
                tr(if pinned {
                    "Dock に登録済み"
                } else {
                    "Dock に追加"
                })
                .into(),
                false,
                if pinned { Control::Readout } else { Item(Add) },
            );
        }
        let ime = &app.shell.ime;
        if !ime.candidates.is_empty() {
            let count = ime.candidates.len().min(((bottom - top) / h) as usize);
            let start = (ime.cursor + 1).saturating_sub(count);
            for (j, s) in ime.candidates.iter().enumerate().skip(start).take(count) {
                push(
                    x + left,
                    top + (j - start) as i32 * h,
                    w - left,
                    h,
                    format!("{}  {}", j + 1, s),
                    ime.cursor == j,
                    Control::Readout,
                );
            }
        }
        let value = if self.query.is_empty() && self.preedit.is_empty() {
            String::new()
        } else {
            format!(
                "{}{}{}",
                self.query,
                self.preedit,
                if self.searching { "│" } else { "" }
            )
        };
        push(x, y + h, w, h, value, self.searching, Item(Search));
        let count = ((bottom - top - h / 2) / h).max(1) as usize;
        let first = (self.group + 1).saturating_sub(count);
        for (j, &g) in self.groups.iter().enumerate().skip(first).take(count) {
            let label = if g == NEW {
                "新着"
            } else if g == RECENT {
                "最近使ったアプリ"
            } else if g == FAV {
                "お気に入り"
            } else {
                apps::GROUPS[g].1
            };
            push(
                x,
                top + (j - first) as i32 * h,
                left,
                h,
                tr(label).into(),
                j == self.group,
                Item(Category(j)),
            );
        }
        let used = top + self.groups.len().min(count) as i32 * h;
        let note_h = bottom + h - used;
        // Fill empty cells with shared buffers. Avoid a full-size backing
        // surface underneath the opaque grid, especially at fractional scale.
        let page = self.selected / l.page();
        for slot in 0..l.page() {
            let j = page * l.page() + slot;
            let col = (slot % cols) as i32;
            let edge = |n| x + left + (w - left) * n / cols as i32;
            let (text, action) = self.results.get(j).map_or_else(
                || (String::new(), Control::Readout),
                |&i| (app.shell.apps[i].name.clone(), Launch(i)),
            );
            push(
                edge(col),
                top + (slot / cols) as i32 * cell,
                edge(col + 1) - edge(col),
                cell,
                text,
                !self.category_focus && j == self.selected && !self.results.is_empty(),
                action,
            );
        }
        let pages = self.results.len().div_ceil(l.page());
        let footer = if pages == 0 {
            tr("該当するアプリはありません").into()
        } else {
            format!(
                "{}  /  {}     {}",
                page + 1,
                pages,
                match app.shell.hover {
                    Some(Launch(i)) if self.results.contains(&i) => &app.shell.apps[i].name,
                    _ => self
                        .results
                        .get(self.selected)
                        .map_or("", |i| &app.shell.apps[*i].name),
                }
            )
        };
        push(
            x + left,
            bottom,
            (w - left - 5 * h).max(1),
            h,
            footer,
            false,
            Control::Readout,
        );
        push(
            x + w - 5 * h,
            bottom,
            3 * h,
            h,
            tr("更新").into(),
            false,
            Control::RefreshApps,
        );
        push(
            x + w - 2 * h,
            bottom,
            h,
            h,
            "‹".into(),
            false,
            Item(Previous),
        );
        push(x + w - h, bottom, h, h, "›".into(), false, Item(Next));
        let mut note = Tile::new(
            x,
            bottom + h - note_h,
            left,
            format!(
                "{}\n{}",
                tr("アプリを右クリックして"),
                tr("「Dock に追加」を選択")
            ),
            false,
            Control::Readout,
        );
        note.in_menu = true;
        note.label.menu = true;
        note.label.note = true;
        note.label.height = note_h;
        note.rect.size.h = note_h;
        tiles.push(note);
        panels::title(
            &mut tiles,
            (x, y).into(),
            w,
            tr("アプリケーション"),
            Item(Close),
        );
        for t in tiles.iter_mut().rev().take(2) {
            t.in_menu = true;
            t.label.menu = true;
            t.label.use_palette = true;
        }
        tiles
    }
}

impl App {
    pub(crate) fn toggle_launcher(&mut self) {
        if self.shell.launcher.is_some() {
            self.close_launcher(true);
            return;
        }
        let kb = self.seat.get_keyboard().unwrap();
        let ptr = self.seat.get_pointer().unwrap();
        if self.lock.active
            || self.lock.sleeping
            || self.lock.requested
            || self.cast.asking()
            || self.shell.reboot_reply.is_some()
            || self.drag.is_some()
            || self.placement.drag.is_some()
            || self.shell.gesture.is_some()
            || self.switching.is_some()
            || ptr.is_grabbed()
            || kb.is_grabbed()
        {
            return;
        }
        self.shell.dismiss_menu();
        if let Some(next) = self.shell.next_catalog.take() {
            self.shell.catalog(next);
        }
        self.shell.icons.refresh();
        let mut l = Launcher {
            #[cfg(feature = "smoke-test")]
            opened: Some(std::time::Instant::now()),
            discovery: self.shell.discovery.clone(),
            anchor: ptr.current_location().to_i32_floor(),
            focus: kb.current_focus(),
            ..Default::default()
        };
        kb.set_focus(self, None, SERIAL_COUNTER.next_serial());
        // Smithay 0.7 sends leave but skips focus_changed on clearing focus.
        // End the client's text-input session before sharing the IBus bridge.
        self.focus_changed(&self.seat.clone(), None);
        l.populate(&self.shell.apps);
        self.shell.launcher_epoch = self.shell.launcher_epoch.wrapping_add(1);
        l.ime = self
            .shell
            .ime
            .command(format!("begin L{}", self.shell.launcher_epoch));
        self.shell.hover = None;
        self.shell.launcher = Some(l);
        self.dirty = true;
        self.motion(self.seat.get_pointer().unwrap().current_location(), 0);
        self.shell.hover = None;
        self.dirty = true;
    }
    pub(crate) fn close_launcher(&mut self, restore: bool) {
        let Some(l) = self.shell.launcher.take() else {
            return;
        };
        self.shell.manual_reload = false;
        if l.ime {
            self.shell.ime.command("end".into());
            self.shell.ime.reset_focus();
        }
        self.shell.hover = None;
        self.dirty = true;
        if restore && !self.lock.active {
            use smithay::reexports::wayland_server::Resource;
            let kb = self.seat.get_keyboard().unwrap();
            if kb.current_focus().is_none() {
                if let Some(focus) = l.focus.filter(|f| f.0.is_alive()) {
                    kb.set_focus(self, Some(focus), SERIAL_COUNTER.next_serial());
                } else {
                    self.restore_focus();
                }
            }
            let pointer = self.seat.get_pointer().unwrap();
            self.motion(pointer.current_location(), 0);
        }
    }
    pub(crate) fn launcher_activate(&mut self, i: usize) {
        let id = self.shell.apps[i].id.clone();
        self.close_launcher(true);
        self.launch_from_launcher(
            &id,
            self.seat
                .get_pointer()
                .unwrap()
                .current_location()
                .to_i32_floor(),
        );
    }
    pub(crate) fn launcher_click(&mut self, p: Pos, button: u32) {
        let action = self.control(p).unwrap_or(Control::Dismiss);
        let size = self.shell.launcher.as_ref().unwrap().layout(self).page();
        let l = self.shell.launcher.as_mut().unwrap();
        self.dirty = true;
        self.shell.pressed = Some(button);
        if action == Control::RefreshApps && button == LEFT && l.can_reload() {
            self.shell.request_reload();
            return;
        }
        if !matches!(action, Item(Search)) && l.preedit.is_empty() && l.pending.is_empty() {
            l.searching = false;
        }
        if let Some((i, _)) = l.context.take() {
            if button == LEFT && action == Item(Add) {
                let id = self.shell.apps[i].id.clone();
                if !self.shell.pins.0[pins::GLOBAL].contains(&id) {
                    self.toggle_pin(pins::GLOBAL, &id);
                }
            }
            return;
        }
        match action {
            Control::Dismiss | Item(Close) => self.close_launcher(true),
            Launch(i) if button == RIGHT => l.context = Some((i, p)),
            Launch(_) if button == LEFT => {
                if self.begin_icon(action, p) {
                    self.shell.pressed = None;
                }
            }
            Item(Search) if button == LEFT => {
                l.searching = true;
                l.category_focus = false;
            }
            Item(Previous) => l.page_by(-1, size),
            Item(Next) => l.page_by(1, size),
            Item(Category(g)) if g < l.groups.len() => {
                l.group = g;
                l.filter(&self.shell.apps);
                l.category_focus = false;
            }
            _ => {}
        }
    }
    pub(crate) fn launcher_scroll(&mut self, p: Pos, n: i32) {
        let layout = self.shell.launcher.as_ref().unwrap().layout(self);
        let l = self.shell.launcher.as_mut().unwrap();
        if n == 0 {
            return;
        }
        if p.x < layout.x + layout.left {
            l.group = l
                .group
                .saturating_add_signed(n as isize)
                .min(l.groups.len() - 1);
            l.filter(&self.shell.apps);
        } else {
            l.page_by(n, layout.page());
        }
        self.dirty = true;
    }
    #[cfg(feature = "smoke-test")]
    pub(crate) fn converted_search(&self) -> bool {
        self.shell
            .launcher
            .as_ref()
            .is_some_and(|l| l.pending.is_empty() && l.preedit.is_empty() && l.query == "日本語")
    }
    pub(crate) fn launcher_key(&mut self, key: u32, sym: Keysym, shift: bool) {
        let Some(l) = self.shell.launcher.as_mut() else {
            return;
        };
        self.shell.hover = None;
        if l.context.take().is_some() {
            self.dirty = true;
            return;
        }
        if sym == Keysym::F5 && l.can_reload() {
            self.shell.request_reload();
            return;
        }
        if sym == Keysym::Escape
            && l.pending.is_empty()
            && l.preedit.is_empty()
            && self.shell.ime.candidates.is_empty()
        {
            self.close_launcher(true);
            return;
        }
        if l.ime && self.shell.ime.shortcut(key, false, sym) {
            return;
        }
        if !l.searching {
            if sym == Keysym::slash {
                l.searching = true;
                l.category_focus = false;
                self.dirty = true;
            } else {
                self.launcher_plain(sym);
            }
            return;
        }
        if l.ime
            && l.pending.len() < 128
            && self.shell.ime.command(format!(
                "key {} {} {}",
                sym.raw(),
                key.saturating_sub(8),
                u32::from(shift)
            ))
        {
            l.pending.push_back(sym);
        } else if l.pending.is_empty() {
            self.launcher_plain(sym);
        }
    }
    pub(crate) fn launcher_reply(&mut self, line: &str) {
        let Some(l) = self.shell.launcher.as_mut() else {
            return;
        };
        let mut parts = line.splitn(4, ' ');
        if parts.next().and_then(|n| n.parse::<u64>().ok()) != Some(self.shell.launcher_epoch) {
            return;
        }
        let op = parts.next();
        let arg = parts.next();
        if op == Some("ack") {
            if let Some(sym) = l.pending.pop_front() {
                if l.searching && arg == Some("0") {
                    self.launcher_plain(sym);
                }
            }
        } else if l.searching && matches!(op, Some("commit" | "preedit")) {
            let Some(data) = parts.next() else { return };
            let Ok(s) = String::from_utf8(gio::glib::base64_decode(data)) else {
                return;
            };
            l.preedit.clear();
            let chars = s
                .chars()
                .filter(|c| !c.is_control())
                .take(128usize.saturating_sub(l.query.chars().count()));
            if op == Some("commit") {
                l.query.extend(chars);
            } else {
                l.preedit.extend(chars);
            }
            l.category_focus = false;
            l.filter(&self.shell.apps);
            self.dirty = true;
        }
    }
    fn launcher_plain(&mut self, sym: Keysym) {
        let layout = self.shell.launcher.as_ref().unwrap().layout(self);
        let l = self.shell.launcher.as_mut().unwrap();
        self.dirty = true;
        let col = layout.cols;
        let end = l.results.len().saturating_sub(1);
        match sym {
            Keysym::Escape => self.close_launcher(true),
            Keysym::Tab => {
                l.searching = false;
                l.category_focus = !l.category_focus;
            }
            Keysym::Return | Keysym::KP_Enter if l.category_focus => l.category_focus = false,
            Keysym::Return | Keysym::KP_Enter => {
                if let Some(&i) = l.results.get(l.selected) {
                    self.launcher_activate(i);
                }
            }
            Keysym::Up | Keysym::Down if l.category_focus => {
                l.group = if sym == Keysym::Up {
                    l.group.saturating_sub(1)
                } else {
                    (l.group + 1).min(l.groups.len() - 1)
                };
                l.filter(&self.shell.apps);
            }
            Keysym::Left if l.selected % col == 0 => l.category_focus = true,
            Keysym::Right if l.category_focus => l.category_focus = false,
            Keysym::Home if l.category_focus => {
                l.group = 0;
                l.filter(&self.shell.apps);
            }
            Keysym::End if l.category_focus => {
                l.group = l.groups.len() - 1;
                l.filter(&self.shell.apps);
            }
            Keysym::Home => l.selected = 0,
            Keysym::End => l.selected = end,
            Keysym::Left => l.selected = l.selected.saturating_sub(1),
            Keysym::Right => l.selected = (l.selected + 1).min(end),
            Keysym::Up => l.selected = l.selected.saturating_sub(col),
            Keysym::Down => l.selected = (l.selected + col).min(end),
            Keysym::Page_Up => l.page_by(-1, layout.page()),
            Keysym::Page_Down => l.page_by(1, layout.page()),
            _ => {
                if !l.searching {
                    return;
                }
                if sym == Keysym::BackSpace {
                    l.query.pop();
                } else if let Some(c) = sym
                    .key_char()
                    .filter(|c| !c.is_control() && l.query.chars().count() < 128)
                {
                    l.query.push(c);
                } else {
                    return;
                }
                l.category_focus = false;
                l.filter(&self.shell.apps);
            }
        }
    }
}

#[test]
fn grid_fits_scaled_secondary_output() {
    for (x, y, w, h) in [
        (0, 0, 1280, 800),
        (1280, 0, 800, 600),
        (-800, 200, 640, 360),
        (0, 0, 3840, 2160),
    ] {
        for row in [30, 45] {
            let l = Layout::new(outputs::Area::new((x, y).into(), (w, h).into()), row);
            assert!(
                l.x >= x
                    && l.y >= y
                    && l.x + l.width <= x + w
                    && l.y + row * 3 + l.rows as i32 * l.cell <= y + h
            );
            assert!(l.cols > 0 && l.cols <= 5);
        }
    }
}

#[cfg(feature = "smoke-test")]
impl App {
    pub fn check_launcher(&mut self, stage: &mut u8, next: &mut u32, time: u32) -> bool {
        use smithay::backend::input::KeyState::{Pressed, Released};
        if time < *next {
            return false;
        }
        let report = |stage: u8| {
            if let Ok(memory) = std::fs::read_to_string("/proc/self/smaps_rollup") {
                if let Some(pss) = memory.lines().find(|s| s.starts_with("Pss:")) {
                    println!("launcher stage={stage} {pss}");
                }
            }
        };
        let tap = |app: &mut App, k: u32| {
            app.key(k.into(), Pressed, time);
            app.key(k.into(), Released, time);
        };
        let click = |app: &mut App, p: Pos, b: u32| {
            app.button(p.to_f64(), b, ButtonState::Pressed, time);
            app.button(p.to_f64(), b, ButtonState::Released, time);
        };
        let point = |app: &App, a: Control| {
            app.shell
                .launcher
                .as_ref()
                .unwrap()
                .tiles(app)
                .iter()
                .find(|t| t.action == a)
                .unwrap()
                .rect
                .loc
                + Pos::from((12, 12))
        };
        let entry =
            |app: &App, id: &str| Launch(app.shell.apps.iter().position(|a| a.id == id).unwrap());
        *next = time + 160;
        if let Some(file) = std::env::var_os("LATERSTEP_TEST_ENTRY") {
            if !self.shell.catalog_ready || self.shell.ime.starting() {
                return false;
            }
            let file = std::path::PathBuf::from(file);
            assert_eq!(file.file_name().unwrap(), "ls-test-catalog.desktop");
            let update = |name: &str| {
                use std::io::Write;
                let mut tmp = tempfile::NamedTempFile::new_in(file.parent().unwrap()).unwrap();
                writeln!(tmp, "[Desktop Entry]\nName={name}\nType=Application\nCategories=Utility;\nExec=/usr/bin/true").unwrap();
                tmp.persist(&file).unwrap();
            };
            let probe = |apps: &[apps::Entry]| {
                apps.iter()
                    .find(|a| a.id == "ls-test-catalog")
                    .map(|a| a.name.clone())
            };
            let expected = |name: &str| probe(&self.shell.apps).as_deref() == Some(name);
            match *stage {
                0 => {
                    assert!(!file.exists());
                    update("CatalogOne");
                }
                1 if expected("CatalogOne") => update("CatalogTwo"),
                2 if expected("CatalogTwo") => {
                    self.toggle_launcher();
                    let l = self.shell.launcher.as_mut().unwrap();
                    l.query = "catalog".into();
                    l.searching = true;
                    l.filter(&self.shell.apps);
                    update("CatalogThree");
                }
                3 if self
                    .shell
                    .next_catalog
                    .as_deref()
                    .and_then(probe)
                    .as_deref()
                    == Some("CatalogThree") =>
                {
                    assert!(expected("CatalogTwo"));
                    click(self, point(self, Control::RefreshApps), LEFT);
                }
                4 if expected("CatalogThree") => {
                    let l = self.shell.launcher.as_ref().unwrap();
                    assert!(l.searching && l.query == "catalog");
                    assert!(l.groups.contains(&NEW));
                    assert!(l
                        .results
                        .iter()
                        .any(|&i| self.shell.apps[i].id == "ls-test-catalog"));
                    std::fs::remove_file(&file).unwrap();
                }
                5 if self
                    .shell
                    .next_catalog
                    .as_deref()
                    .is_some_and(|a| probe(a).is_none()) =>
                {
                    assert!(expected("CatalogThree"));
                    tap(self, 71);
                }
                6 if probe(&self.shell.apps).is_none() => {
                    self.close_launcher(true);
                    println!("PASS catalog add, replace, defer, refresh, search, remove, F5");
                    return true;
                }
                _ => return false,
            }
            *stage += 1;
            println!("catalog stage={stage}");
            return false;
        }
        if std::env::var_os("LATERSTEP_PANEL_TEST").is_some() {
            if !self.shell.catalog_ready || self.shell.ime.starting() {
                return false;
            }
            use panels::{Section, Slider};
            use Control::*;
            let p = Pos::from((88, 64));
            *next = time + 1200;
            match *stage {
                0 => {
                    self.activate(Menu, p, time);
                    for i in 0..workspace::count() {
                        self.menu_target(Switch(i));
                    }
                    self.activate(More, p, time);
                    self.menu_target(Editor);
                    self.menu_target(Desktop);
                    tap(self, 9);
                    self.menu_target(Center);
                    println!("panel-preview=system");
                }
                1 => {
                    click(self, self.menu_target(Center), LEFT);
                    assert!(matches!(self.shell.center, Some(CenterPage::Main)));
                    *next = time + 900;
                }
                2 => {
                    self.shell.status.sound = Some((75, false));
                    self.shell.devices.panel_fixture();
                    self.dirty = true;
                    println!("panel-preview=center");
                }
                3 => {
                    let pos = self.menu_target(Adjust(Slider::Light));
                    self.button(pos.to_f64(), LEFT, ButtonState::Pressed, time);
                    self.motion((pos + Pos::from((50, 0))).to_f64(), time);
                    assert!(self
                        .menu_rows()
                        .iter()
                        .any(|t| t.action == Adjust(Slider::Light)
                            && t.label.slider.is_some_and(|v| v > 50)));
                    tap(self, 9);
                    self.button(pos.to_f64(), LEFT, ButtonState::Released, time);
                    assert!(self.shell.nav.drag.is_none());
                    for tab in [
                        Section::Connection,
                        Section::Input,
                        Section::Notices,
                        Section::Power,
                        Section::Sound,
                        Section::Appearance,
                    ] {
                        click(self, self.menu_target(SelectSection(tab)), LEFT);
                        assert_eq!(self.shell.nav.section, tab);
                    }
                    tap(self, 110);
                    tap(self, 114);
                    assert_eq!(self.shell.nav.section, Section::Quick);
                    assert!(matches!(self.shell.nav.selected, Some(Adjust(_))));
                    click(
                        self,
                        self.menu_target(SelectSection(Section::Appearance)),
                        LEFT,
                    );
                    let dark = self.preferences.design.style.dark;
                    click(self, self.menu_target(ToggleMode), LEFT);
                    assert_ne!(self.preferences.design.style.dark, dark);
                    click(self, self.menu_target(SelectSection(Section::Quick)), LEFT);
                    click(self, self.menu_target(SelectSection(Section::Power)), LEFT);
                    println!("panel-preview=light");
                }
                4 => {
                    click(self, self.menu_target(Dismiss), LEFT);
                    assert!(self.shell.menu.is_none());
                    tap(self, 133);
                    println!("panel-preview=apps");
                }
                5 => {
                    tap(self, 61);
                    assert!(self.shell.launcher.as_ref().unwrap().searching);
                    tap(self, 49);
                    *next = time + 420;
                }
                6 => {
                    assert!(self.shell.ime.popup_timeout().is_some());
                    assert!(self
                        .panels()
                        .iter()
                        .any(|t| t.action == Hint && t.label.text == self.shell.ime.mode_name()));
                }
                _ => {
                    assert!(self.shell.ime.popup_timeout().is_none());
                    tap(self, 9);
                    println!("PASS unified panels, slider preview, cancel, mode and tabs");
                    return true;
                }
            }
            *stage += 1;
            return false;
        }
        if std::env::var_os("LATERSTEP_MENU_BENCH").is_some() {
            if !self.shell.catalog_ready || self.shell.ime.starting() {
                return false;
            }
            let p = self.areas.last().unwrap().loc + Pos::from((110, 100));
            *next = time + 70;
            if *stage == 0 {
                self.motion(p.to_f64(), time);
                *next = time + 1000;
            } else if *stage % 2 == 1 {
                assert!(self.shell.menu.is_none());
                if matches!(*stage, 1 | 21 | 51 | 101) {
                    report(*stage);
                }
                if *stage == 101 {
                    return true;
                }
                self.shell.menu_started = Some(std::time::Instant::now());
                click(self, p, RIGHT);
                assert!(self.shell.menu.is_some());
            } else {
                assert!(self.shell.menu_started.is_none());
                tap(self, 9);
            }
            *stage += 1;
            return false;
        }
        if self.preferences.current.classic_menu {
            use Control::{Applications, AskPower, Cancel, Group, PowerMenu};
            if !self.shell.catalog_ready || self.shell.ime.starting() {
                return false;
            }
            if *stage == 0 {
                let p = self.areas.last().unwrap().loc + Pos::from((100, 100));
                click(self, p, RIGHT);
                for action in [PowerMenu, AskPower(power::Action::Logout), Cancel] {
                    let at = self.menu_target(action);
                    assert_eq!(self.control(at), Some(action));
                    click(self, at, LEFT);
                }
                assert!(self.shell.menu.is_none());
                click(self, p, RIGHT);
                for action in [Applications(0), Group(0), entry(self, "ls-test-a")] {
                    let at = self.menu_target(action);
                    assert_eq!(self.control(at), Some(action));
                    click(self, at, LEFT);
                }
                assert!(self.shell.menu.is_none());
                *stage = 1;
                return false;
            }
            if !gio::glib::home_dir().join("opened").exists() {
                return false;
            }
            println!("PASS classic logout cancellation and application launch");
            return true;
        }
        if std::env::var_os("LATERSTEP_LAUNCHER_BENCH").is_some() {
            if !self.shell.catalog_ready || self.shell.ime.starting() {
                return false;
            }
            if *stage == 0 {
                self.motion(
                    (self.areas.last().unwrap().loc + Pos::from((24, 24))).to_f64(),
                    time,
                );
                *next = time + 1000;
            } else {
                if matches!(*stage, 1 | 11 | 21) {
                    assert!(self.shell.launcher.is_none());
                    report(*stage);
                }
                if *stage == 21 {
                    let mut launcher = Launcher::default();
                    launcher.populate(&self.shell.apps);
                    for sample in 22..=24 {
                        for _ in 0..1000 {
                            launcher.query.push('a');
                            launcher.filter(&self.shell.apps);
                            launcher.query.clear();
                            launcher.filter(&self.shell.apps);
                        }
                        report(sample);
                    }
                    return true;
                }
                tap(self, 133);
            }
            *stage += 1;
            return false;
        }
        match *stage {
            0 => {
                if !self.shell.catalog_ready || self.shell.ime.starting() {
                    return false;
                }
                assert!(!self
                    .shell
                    .apps
                    .iter()
                    .any(|a| a.id.starts_with("ls-excluded-")));
                assert!(self
                    .shell
                    .apps
                    .iter()
                    .any(|a| a.id == "ls-test-a" && a.search.contains("laterstepsearchprobe")));
                println!("PASS Desktop Entry visibility, TryExec and Comment");
                self.check_menu_navigation(time);
                self.key(133u32.into(), Pressed, time);
                tap(self, 40);
                self.key(133u32.into(), Released, time);
                assert!(self.shell.launcher.is_none());
                assert!(!self.shell.apps.iter().any(|a| a.id == "ls-test-hidden"));
                report(*stage);
                let area = *self.areas.last().unwrap();
                self.motion((area.loc + Pos::from((24, 24))).to_f64(), time);
                tap(self, 133);
                let l = self.shell.launcher.as_ref().unwrap();
                assert!(l.tiles(self).iter().all(|t| area.contains_rect(t.rect)));
                println!("PASS launcher on output {}", self.areas.len());
                println!("PASS Super+D and standalone Super");
                *next = time + 1700;
            }
            1 => {
                click(self, point(self, Item(Category(1))), LEFT);
                assert_eq!(self.shell.launcher.as_ref().unwrap().results.len(), 2);
                click(self, point(self, Item(Category(0))), LEFT);
                self.launcher_plain(Keysym::Page_Down);
                assert!(self.shell.launcher.as_ref().unwrap().selected > 0);
                self.launcher_plain(Keysym::Page_Up);
                let a = entry(self, "ls-test-a");
                click(self, point(self, a), RIGHT);
                click(self, point(self, Item(Add)), LEFT);
                assert!(self.shell.pins.0[pins::GLOBAL]
                    .iter()
                    .any(|id| id == "ls-test-a"));
                let b = entry(self, "ls-test-b");
                let p = point(self, b);
                self.button(p.to_f64(), LEFT, ButtonState::Pressed, time);
                let target =
                    self.dock_target().free().unwrap() + Pos::from((side() / 2, side() / 2));
                self.motion(target.to_f64(), time);
                self.button(target.to_f64(), LEFT, ButtonState::Released, time);
                assert!(self.shell.launcher.is_none());
                let pins = pins::Pins::load(&pins::path()).unwrap();
                assert!(pins.0[pins::GLOBAL].iter().any(|id| id == "ls-test-b"));
                println!("PASS Dock menu, drag and reload");
                tap(self, 133);
            }
            2 => {
                if !self.shell.ime.input_ready() {
                    return false;
                }
                tap(self, 57);
                let l = self.shell.launcher.as_ref().unwrap();
                assert!(l.query.is_empty() && l.pending.is_empty() && !l.searching);
                click(self, point(self, Item(Search)), LEFT);
                assert!(self.shell.launcher.as_ref().unwrap().searching);
                println!("PASS search requires explicit focus");
                self.shell.ime.command("mode 1".into());
                *next = time + 480;
            }
            3..=11 => tap(
                self,
                [57, 31, 43, 32, 57, 42, 32, 65, 36][*stage as usize - 3],
            ),
            12 => {
                let l = self.shell.launcher.as_ref().unwrap();
                assert!(l.query == "日本語" && l.preedit.is_empty());
                assert!(l.results.len() == 1 && self.shell.apps[l.results[0]].id == "ls-test-a");
                println!("PASS Japanese search and conversion");
                tap(self, 36);
            }
            13 => {
                if !gio::glib::home_dir().join("opened").exists() {
                    return false;
                }
                assert!(self.shell.launcher.is_none());
                tap(self, 133);
                tap(self, 9);
            }
            14 => {
                assert!(self.shell.launcher.is_none());
                println!("PASS Enter launch and Escape");
                tap(self, 133);
                click(self, point(self, entry(self, "ls-test-b")), LEFT);
                assert!(self.shell.launcher.is_none());
            }
            15 => {
                let kb = self.seat.get_keyboard().unwrap();
                let Some(original) = kb.current_focus() else {
                    return false;
                };
                tap(self, 133);
                assert!(kb.current_focus().is_none());
                tap(self, 133);
                assert_eq!(kb.current_focus(), Some(original));
                println!("PASS click launch, Super toggle and focus restoration");
            }
            16..=35 => {
                if *stage == 16 || *stage == 26 {
                    report(*stage);
                }
                tap(self, 133);
                assert_eq!(self.shell.launcher.is_some(), *stage % 2 == 0);
            }
            _ => {
                report(*stage);
                println!("PASS repeated launcher cycles");
                return true;
            }
        }
        *stage += 1;
        false
    }
}

#[test]
fn discovery_and_repeated_search() {
    let entries: Vec<_> = ["Other", "Editor Pro", "Editor", "My Editor"]
        .into_iter()
        .map(|name| apps::Entry {
            id: name.replace(' ', "-"),
            name: name.into(),
            groups: 1,
            search: format!("{} editor", apps::search_key(name)),
        })
        .collect();
    let mut l = Launcher::default();
    l.discovery.update(&entries[..2], &entries);
    assert_eq!(l.discovery.fresh.len(), 2);
    l.discovery.used("Editor", false);
    assert!(l.discovery.recent.is_empty());
    for i in 0..50 {
        l.discovery.used(&i.to_string(), true);
    }
    l.discovery.used("My-Editor", true);
    l.discovery.used("My-Editor", true);
    assert_eq!(l.discovery.recent.len(), 20);
    l.discovery.update(&entries, &entries);
    assert_eq!(l.discovery.recent.len(), 1);
    l.populate(&entries);
    assert!(l.groups.contains(&RECENT));
    for _ in 0..1000 {
        l.query = "editor".into();
        l.filter(&entries);
        assert_eq!(l.results, [2, 1, 3, 0]);
        assert!(l.results.capacity() <= entries.len() * 2);
        l.query.clear();
        l.filter(&entries);
    }
    l.discovery.update(&entries, &entries[..1]);
    assert!(l.discovery.recent.is_empty() && l.discovery.fresh.is_empty());
}
