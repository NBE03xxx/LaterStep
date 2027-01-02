use super::*;
use pangocairo::{functions, pango};
#[path = "audio.rs"]
mod audio;
#[path = "launcher.rs"]
pub mod launcher;
#[path = "menu.rs"]
mod menu;
#[path = "panels.rs"]
mod panels;
#[path = "window_menu.rs"]
mod window_menu;
pub(crate) use window_menu::WindowAction;
#[path = "devices.rs"]
pub mod devices;
#[path = "dock.rs"]
mod dock;
#[path = "drawer.rs"]
mod drawer;
#[path = "ime.rs"]
pub mod ime;
#[path = "media.rs"]
pub mod media;
#[path = "notifications.rs"]
pub mod notifications;
#[path = "paint.rs"]
mod paint;
pub(crate) use paint::fill_source;
#[path = "profiles.rs"]
pub mod profiles;
#[path = "status.rs"]
pub mod status;
#[path = "tray.rs"]
pub mod tray;
pub(crate) const SIDE: i32 = 68;
// Panel geometry belongs to the compositor thread. Artwork retains its 68px coordinate system.
thread_local! { static ICON_SIDE: std::cell::Cell<i32> = const {std::cell::Cell::new(SIDE)}; }
pub(crate) fn side() -> i32 {
    ICON_SIDE.get()
}
pub(crate) fn fit_icons(value: i32, areas: &[outputs::Area]) {
    // Keep room for the Clip head, a pin, paging and the bottom row.
    // Only the effective size changes, so larger outputs restore the preference.
    let limit = areas
        .iter()
        .map(|a| (a.size.w.min(a.size.h - H) / 3 / 8 * 8).max(24))
        .min()
        .unwrap_or(value);
    ICON_SIDE.set(value.min(limit));
}
const RUNNING: usize = pins::GLOBAL + 1;
use edge::Panel::{Clip, Dock, Running};
fn capacity(length: i32, count: usize) -> usize {
    let slots = (length / side()).max(1) as usize;
    if count > slots {
        slots.saturating_sub(1).max(1)
    } else {
        slots
    }
}

use smithay::backend::{
    allocator::Fourcc,
    renderer::element::memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
};
use smithay::utils::Rectangle;
use std::collections::HashMap;

#[derive(Clone, Copy)]
enum CenterPage {
    Notices(u32),
    Profiles,
    Volume,
    Devices,
    Ime,
    Media(u32, media::Op),
    Tray,
    Network,
    Bluetooth { manager: bool, requested: bool },
    BluetoothOff { quick: bool },
    Main,
    Power,
    Confirm(power::Action),
}
struct PinUndo {
    previous: pins::Pins,
    reverse: Vec<(usize, usize, String)>,
    workspace: Option<usize>,
}

fn panel_name(scope: usize) -> &'static str {
    if scope == pins::GLOBAL {
        "Dock"
    } else {
        "Clip"
    }
}

struct PinMenu {
    group: bool,
    scope: usize,
    id: String,
    name: String,
    windows: Vec<(Window, String)>,
    page: Option<usize>,
}

#[derive(Default)]
pub struct Shell {
    pub(crate) launcher: Option<launcher::Launcher>,
    pub(crate) super_tap: Option<u32>,
    discovery: launcher::Discovery,
    launcher_epoch: u64,
    #[cfg(feature = "smoke-test")]
    pub(crate) menu_started: Option<std::time::Instant>,
    nav: menu::Navigation,
    pub scale: f64,
    pub gesture: Option<IconDrag>,
    order: Vec<Window>,
    pub pins: pins::Pins,
    pin_undo: Option<PinUndo>,
    pub(super) drawer: Option<drawer::Open>,
    pub hover: Option<Control>,
    pages: [usize; RUNNING + 1],
    pub size: Size<i32, Logical>,
    pub menu: Option<Pos>,
    pub(crate) clip_menu: bool,
    pub(crate) window_target: Option<WlSurface>,
    status: status::Status,
    pub ime: ime::Ime,
    media: media::Media,
    pub tray: tray::Tray,
    devices: devices::Devices,
    volume_input: Option<String>,
    center: Option<CenterPage>,
    pub(crate) reboot_reply: Option<crate::reboot::Reply>,
    pin_menu: Option<PinMenu>,
    dock_folded: bool,
    folded: [bool; workspace::COUNT],
    pub(crate) apps: Vec<apps::Entry>,
    pub(crate) icons: icons::Store,
    next_catalog: Option<Vec<apps::Entry>>,
    catalog_ready: bool,
    manual_reload: bool,
    captions: std::cell::RefCell<HashMap<String, String>>,
    pub(crate) app_page: Option<usize>,
    categories: [Vec<usize>; apps::GROUPS.len()],
    group: Option<usize>,
    pub socket: std::ffi::OsString,
    pub network_windows: std::sync::Arc<std::sync::Mutex<std::collections::HashSet<u32>>>,
    pub pressed: Option<u32>,
    cache: [HashMap<(Control, Label), MemoryRenderBuffer>; 3],
    panels: Vec<Tile>,
}
impl Shell {
    pub(crate) fn reset_running_page(&mut self) {
        self.pages[RUNNING] = 0;
        self.gesture = None;
    }
    pub(crate) fn invalidate_pin(&mut self, scope: usize, id: &str) -> bool {
        let Some(i) = self.pins.0[scope].iter().position(|key| key == id) else {
            return false;
        };
        let action = Control::Pin(scope, i);
        for cache in &mut self.cache {
            cache.retain(|(c, _), _| *c != action);
        }
        self.panels.iter().any(|t| t.action == action)
    }
    pub fn clear_style(&mut self) {
        for cache in &mut self.cache {
            cache.clear();
        }
    }
    #[cfg(feature = "kms")]
    pub fn clear_render_cache(&mut self) {
        self.cache = Default::default();
    }

    pub fn menu_region(&self, offset: Pos) -> Option<(outputs::Area, usize)> {
        let mut end = 0;
        let mut bounds: Option<outputs::Area> = None;
        for (i, t) in self.panels.iter().enumerate().filter(|(_, t)| t.in_menu) {
            bounds = Some(bounds.map_or(t.rect, |r| r.merge(t.rect)));
            end = i + 1;
        }
        let mut rect = bounds?;
        if rect.loc.x < offset.x {
            return None;
        }
        rect.loc -= offset;
        Some((rect, end))
    }

    pub fn dismiss_menu(&mut self) -> bool {
        self.manual_reload = false;
        self.nav = Default::default();
        self.reboot_reply = None;
        self.tray.cancel();
        self.media.copy = None;
        self.center = None;
        self.volume_input = None;
        self.pin_menu = None;
        self.clip_menu = false;
        self.window_target = None;
        self.app_page = None;
        self.menu.take().is_some()
    }

    pub(crate) fn invalidate_icon(&mut self, id: &str, size: i32) -> bool {
        let mut changed = false;
        for (i, cache) in self.cache.iter_mut().enumerate() {
            let before = cache.len();
            cache.retain(|(_, label), _| label.image_key(i as i32 + 1) != Some((id, size)));
            changed |= before != cache.len();
        }
        changed
    }
    fn prefetch(&mut self, scale: i32) {
        for app in self.apps.iter().take(12) {
            self.icons.get(&app.id, 22 * scale);
        }
    }
    fn request_reload(&mut self) {
        self.manual_reload = true;
        self.icons.reload();
    }

    pub(crate) fn receive_catalog(
        &mut self,
        entries: Vec<apps::Entry>,
        kind: icons::Reload,
    ) -> bool {
        self.icons.received(kind);
        if kind == icons::Reload::Open {
            return self.catalog(entries);
        }
        self.clear_style();
        self.captions.borrow_mut().clear();
        if kind == icons::Reload::Manual
            && std::mem::take(&mut self.manual_reload)
            && self.gesture.is_none()
            && self.launcher.as_ref().is_none_or(|l| l.can_reload())
        {
            self.hover = None;
            self.nav.selected = None;
            self.apply_catalog(entries);
        } else {
            self.catalog(entries);
        }
        true
    }

    pub(crate) fn catalog(&mut self, entries: Vec<apps::Entry>) -> bool {
        let visible = self.launcher.is_some() || self.menu.is_some() && self.app_page.is_some();
        // Keep Launch(index) stable until the open list closes.
        if visible && self.catalog_ready {
            self.next_catalog = Some(entries);
            return false;
        }
        self.apply_catalog(entries);
        visible
    }

    fn apply_catalog(&mut self, entries: Vec<apps::Entry>) {
        self.next_catalog = None;
        // Index once per catalog revision. The category menu only creates
        // labels and icon keys for the page currently on screen.
        self.categories = std::array::from_fn(|g| {
            entries
                .iter()
                .enumerate()
                .filter_map(|(i, a)| (a.groups & (1 << g) != 0).then_some(i))
                .collect()
        });
        if self.catalog_ready {
            self.discovery.update(&self.apps, &entries);
        }
        if let Some(l) = &mut self.launcher {
            l.sync(&self.discovery);
            l.repopulate(&self.apps, &entries);
        }
        self.apps = entries;
        self.catalog_ready = true;
        self.prefetch(self.scale.ceil().max(1.) as i32);
    }

    pub fn rescale(&mut self, scale: f64) {
        if scale != self.scale {
            self.scale = scale;
            self.prefetch(scale.ceil() as i32);
            self.cache = Default::default();
            self.gesture = None;
            self.hover = None;
        }
    }
}
#[derive(Clone, Hash, PartialEq, Eq)]
struct Label {
    instrument: Option<instruments::Face>,
    button: Option<buttons::Button>,
    use_palette: bool,
    pin_background: bool,
    menu: bool,
    calendar_cell: bool,
    code_row: bool,
    // Width of the buttons excluded from this tile. Negative for left buttons.
    heading_buttons: Option<i32>,
    note: bool,
    search_field: bool,
    slider: Option<u8>,
    symbol: Option<panels::Symbol>,
    detail: Option<(String, bool)>,
    hint_rows: u8,
    outlined: bool,
    custom: bool,
    tray: bool,
    status: Option<status::Item>,
    clip: Option<(usize, bool)>,
    menu_icon: Option<String>,
    icon: Option<(String, usize)>,
    usage: Option<u8>,
    group_count: usize,
    text: String,
    width: i32,
    height: i32,
    active: bool,
}
impl Label {
    fn image_key(&self, scale: i32) -> Option<(&str, i32)> {
        if self.instrument.is_some()
            || self.icon.as_ref().is_some_and(|(id, _)| id == pins::CENTER)
            || self.menu_icon.as_deref() == Some(pins::CENTER)
        {
            return None;
        }
        if let Some((id, _)) = &self.icon {
            Some((id, (42 * scale * self.width + SIDE / 2) / SIDE))
        } else {
            self.menu_icon.as_deref().map(|id| {
                (
                    id,
                    if self.height > row_height() {
                        48 * scale
                    } else {
                        22 * scale
                    },
                )
            })
        }
    }
}
pub(crate) const H: i32 = 30;
thread_local! { static ROW_HEIGHT: std::cell::Cell<i32> = const { std::cell::Cell::new(H) }; }
pub(crate) fn row_height() -> i32 {
    ROW_HEIGHT.get()
}
fn scaled_menu_width(width: i32, available: i32) -> i32 {
    (width * row_height() / H).min(available)
}
pub(crate) fn set_text_scale(percent: i32) {
    ROW_HEIGHT.set((H * percent + 99) / 100);
}
#[derive(Clone, Copy, Debug, Hash, Eq, PartialEq)]
pub enum Control {
    Clip,
    ClipMenu,
    Desktop,
    Switch(usize),
    Raise(usize, usize),
    Move(usize),
    WindowMenu(usize),
    Window(WindowAction),
    Maximize(usize),
    Minimize(usize),
    Resize(usize, resize::Edge),
    Close(usize),
    Spaces,
    More,
    SelectSection(panels::Section),
    Adjust(panels::Slider),
    RetryDevices,
    ToggleMode,
    SystemMenu,
    ManageDock,
    Terminal,
    SearchApps,
    Month(i32),
    ThisMonth,
    PinBack,
    Cycle,
    Editor,
    Center,
    PinCenter,
    Preferences,
    Updates,
    Help,
    PowerMenu,
    AskPower(power::Action),
    ConfirmPower(power::Action),
    WifiConnections,
    WiredConnections,
    NetworkSettings,
    Devices,
    EditVolume,
    Device(devices::Action),
    Readout,
    Notice(notifications::Action),
    SetProfile(profiles::Mode),
    AskBluetoothOff,
    BluetoothSettings,
    LockScreen,
    StopCast,
    #[cfg(feature = "remote-session")]
    RemoteGrant(bool),
    #[cfg(feature = "remote-session")]
    RemoteHide,
    Status(status::Item),
    Media(u32, media::Op),
    Tray(u32),
    TrayMenu(u32),
    TrayFold,
    TrayNext,
    TrayBack,
    TrayRun(u32, i32),
    TraySub(i32),
    ImeMenu,
    SetIme(ime::Mode),
    ImeSettings,
    Applications(usize),
    RefreshApps,
    Group(usize),
    Categories,
    Launch(usize),
    Launcher(launcher::Button),
    Pin(usize, usize),
    PinMenu(usize, usize),
    GroupList(usize, usize),
    GroupPin(usize),
    NewWindow,
    EditPin,
    AddDockApp,
    FoldDock,
    ExpandDock,
    StopDockApp,
    PinWindows(usize),
    PickWindow(usize),
    AddLogin,
    Cancel,
    Unpin,
    DrawerPage,
    DrawerEmpty,
    UndoPin,
    Page(usize),
    Send(usize),
    Menu,
    Dismiss,
    Hint,
}
impl Control {
    pub(crate) fn panel(self) -> Option<edge::Panel> {
        match self {
            Control::Raise(..) | Control::Page(RUNNING) => Some(Running),
            Control::Pin(pins::GLOBAL, _)
            | Control::ExpandDock
            | Control::Page(pins::GLOBAL)
            | Control::Tray(_)
            | Control::TrayFold
            | Control::Status(_) => Some(Dock),
            Control::Pin(..) | Control::Clip | Control::Switch(_) | Control::Page(_) => Some(Clip),
            _ => None,
        }
    }
}
struct Tile {
    behind: bool,
    in_menu: bool,
    rect: Rectangle<i32, Logical>,
    label: Label,
    action: Control,
}
impl Tile {
    fn outer_edge(&self, p: Pos, tiles: &[Tile]) -> bool {
        let rim = 6.min(side() / 8);
        let Some(group) = self.action.panel() else {
            return false;
        };
        let start = self.rect.loc;
        let end = start + self.rect.size.to_point();
        // Probe just outside each nearby side, including partially shared seams.
        let exposed = |x, y| {
            !tiles.iter().any(|t| {
                !t.in_menu && t.action.panel() == Some(group) && t.rect.contains(Pos::from((x, y)))
            })
        };
        (p.x - start.x < rim && exposed(start.x - 1, p.y))
            || (end.x - p.x <= rim && exposed(end.x, p.y))
            || (p.y - start.y < rim && exposed(p.x, start.y - 1))
            || (end.y - p.y <= rim && exposed(p.x, end.y))
    }
    fn action_at(&self, p: Pos, workspace: usize) -> Control {
        if self.label.clip.is_some() {
            let q = p - self.rect.loc;
            if q.x - q.y >= side() * 42 / SIDE {
                return Control::Switch((workspace + 1) % workspace::count());
            }
            if q.y - q.x >= side() * 42 / SIDE {
                return Control::Switch((workspace + workspace::count() - 1) % workspace::count());
            }
        }
        self.action
    }
    fn new(x: i32, y: i32, width: i32, text: String, active: bool, action: Control) -> Self {
        let height = match action {
            Control::Status(_) | Control::Tray(_) | Control::TrayFold => H,
            _ => row_height(),
        };
        Self {
            behind: false,
            in_menu: false,
            rect: Rectangle::new((x, y).into(), (width, height).into()),
            label: Label {
                instrument: None,
                button: match action {
                    Control::Close(_) => Some(buttons::Button::Close),
                    Control::Minimize(_) => Some(buttons::Button::Minimize),
                    Control::Maximize(_) => Some(buttons::Button::Maximize),
                    _ => None,
                },
                pin_background: matches!(
                    action,
                    Control::Pin(..) | Control::Clip | Control::ExpandDock
                ),
                use_palette: matches!(
                    action,
                    Control::Move(_)
                        | Control::Close(_)
                        | Control::Minimize(_)
                        | Control::Maximize(_)
                ),
                menu: false,
                calendar_cell: false,
                code_row: false,
                slider: None,
                symbol: None,
                detail: None,
                hint_rows: 1,
                outlined: false,
                heading_buttons: None,
                note: false,
                search_field: action == Control::Launcher(launcher::Button::Search),
                custom: false,
                tray: false,
                status: if let Control::Status(item) = action {
                    Some(item)
                } else {
                    None
                },
                clip: None,
                menu_icon: None,
                icon: None,
                usage: None,
                group_count: 0,
                text,
                width,
                height,
                active,
            },
            action,
        }
    }
}
impl Tile {
    // Hints also represent drag ghosts. Only text overlays opt into the palette.
    fn text_hint(x: i32, y: i32, width: i32, text: String, active: bool) -> Self {
        let mut tile = Self::new(x, y, width, text, active, Control::Hint);
        tile.label.use_palette = true;
        tile
    }
    fn icon(action: Control, id: String, badge: usize, caption: String, active: bool) -> Self {
        let mut tile = Self::new(0, 0, side(), caption, active, action);
        tile.rect.size.h = side();
        tile.label.icon = Some((id, badge));
        tile
    }
}
impl View {
    pub(crate) fn app_id(&self) -> String {
        if let Some(x) = self.window.x11_surface() {
            return x.class();
        }
        use smithay::wayland::{compositor::with_states, shell::xdg::XdgToplevelSurfaceData};
        with_states(self.top().wl_surface(), |s| {
            s.data_map
                .get::<XdgToplevelSurfaceData>()
                .unwrap()
                .lock()
                .unwrap()
                .app_id
                .clone()
                .unwrap_or_default()
        })
    }
    pub(crate) fn title(&self) -> String {
        if let Some(x) = self.window.x11_surface() {
            return x.title();
        }
        use smithay::wayland::{compositor::with_states, shell::xdg::XdgToplevelSurfaceData};
        with_states(self.top().wl_surface(), |states| {
            let attrs = states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .unwrap()
                .lock()
                .unwrap();
            attrs
                .title
                .as_ref()
                .filter(|s| !s.is_empty())
                .or(attrs.app_id.as_ref())
                .map(|s| s.chars().take(256).collect())
                .unwrap_or_else(|| "Window".into())
        })
    }
    fn bar(&self, i: usize, active: bool) -> Vec<Tile> {
        let g = self.window.geometry();
        let p = self.origin + g.loc;
        if !self.decorated() || g.size.w < 60 || g.size.h <= 0 {
            return vec![];
        }
        let width = g.size.w.min(4096);
        let y = p.y - row_height();
        let style = appearance::desktop();
        let mut buttons = vec![("×", Control::Close(i))];
        if width >= row_height() * 4 && style.maximize {
            buttons.push((
                if self.saved.is_some() { "❐" } else { "□" },
                Control::Maximize(i),
            ));
        }
        if width >= row_height() * 4 && style.minimize {
            buttons.push(("−", Control::Minimize(i)));
        }
        let mut w = width;
        let mut tiles = vec![];
        for (text, action) in buttons {
            w -= row_height();
            let mut tile = Tile::new(
                p.x + if style.left {
                    width - w - row_height()
                } else {
                    w
                },
                y,
                row_height(),
                text.into(),
                active,
                action,
            );
            if self.saved.is_some() && matches!(action, Control::Maximize(_)) {
                tile.label.button = Some(buttons::Button::Restore);
            }
            tiles.push(tile);
        }
        let mut title = Tile::new(
            p.x + if style.left { width - w } else { 0 },
            y,
            w,
            self.title(),
            active,
            Control::Move(i),
        );
        title.label.heading_buttons = Some(if style.left { w - width } else { width - w });
        tiles.push(title);
        tiles
    }
}
impl App {
    pub(crate) fn group_track(&self, panel: edge::Panel) -> placement::Track {
        match panel {
            Dock if self.shell.dock_folded => {
                let t = self.track(Dock);
                t.fit(side() + self.status_span(t))
            }
            Dock => self.dock_target().track,
            Clip => self.clip_track(),
            Running => self
                .track(Running)
                .fit((self.running().len() as i32 * side()).max(side())),
            _ => unreachable!(),
        }
    }
    fn pin_grid(&self, scope: usize) -> dock::Grid {
        if scope == pins::GLOBAL {
            self.dock_target()
        } else {
            debug_assert_eq!(scope, self.workspace);
            self.clip_target()
        }
    }
    fn clip_target(&self) -> dock::Grid {
        let t = self.track(Clip);
        let mut g = dock::Grid::clip(
            t,
            self.shell.pins.cells(self.workspace),
            self.shell.pages[self.workspace],
        );
        g.track = t.fit(g.extent().max(side()));
        g
    }
    fn clip_track(&self) -> placement::Track {
        if self.shell.folded[self.workspace] {
            self.track(Clip).fit(side())
        } else {
            self.clip_target().track
        }
    }
    pub(crate) fn panel_span(&self, areas: &[outputs::Area], panel: edge::Panel) -> i32 {
        let scope = match panel {
            Dock if self.shell.dock_folded => {
                return side().max(if self.status_span(self.track_for(areas, panel)) > 0 {
                    SIDE
                } else {
                    0
                })
            }
            Dock => pins::GLOBAL,
            Clip if !self.shell.folded[self.workspace] => self.workspace,
            _ => return side(),
        };
        let columns = self.track_for(areas, panel).columns;
        let last = self
            .shell
            .pins
            .cells(scope)
            .iter()
            .map(|c| c.col)
            .filter(|&col| col < columns)
            .max()
            .unwrap_or(0);
        let span = (last as i32 + 1) * side();
        if panel == Dock && span < SIDE && self.status_span(self.track_for(areas, panel)) > 0 {
            span.max(
                if self.layout().get(panel).edge == placement::Edge::Bottom {
                    2 * row_height()
                } else {
                    SIDE
                },
            )
        } else {
            span
        }
    }

    fn dock_target(&self) -> dock::Grid {
        let track = self.track(Dock);
        let mut grid = dock::Grid::on_track(
            track,
            track.length - self.status_span(track),
            self.shell.pins.cells(pins::GLOBAL),
            self.shell.pages[pins::GLOBAL],
        );
        grid.track = track.fit(grid.extent().max(side()) + self.status_span(track));
        grid
    }

    fn duplicate_pin(&self, d: &IconDrag, scope: usize) -> Option<usize> {
        let Control::Pin(source, i) = d.action else {
            return None;
        };
        if source == scope || self.shell.pins.0[source].get(i) != Some(&d.icon.0) {
            return None;
        }
        let group = self.shell.pins.group(source, i);
        self.shell.pins.0[scope]
            .iter()
            .position(|id| group.contains(id))
    }

    fn exchange_target(&self, d: &IconDrag) -> Option<(usize, usize, Pos)> {
        if !d.moved || !matches!(d.action, Control::Pin(..)) {
            return None;
        }
        for (action, pos) in self.drawer_layout() {
            if Rectangle::new(pos, (side(), side()).into()).contains(d.pos) {
                return match action {
                    Control::Pin(n, i) => Some((n, i, pos)),
                    _ => None,
                };
            }
        }
        for scope in [pins::GLOBAL, self.workspace] {
            let folded = if scope == pins::GLOBAL {
                self.shell.dock_folded
            } else {
                self.shell.folded[scope]
            };
            if folded {
                continue;
            }
            let grid = self.pin_grid(scope);
            if let Some(index) = grid.occupied(d.pos) {
                return Some((scope, index, grid.position(index)?));
            }
        }
        None
    }

    fn can_undo_pin(&self) -> bool {
        self.shell
            .pin_undo
            .as_ref()
            .is_some_and(|u| u.workspace.is_none_or(|n| n == self.workspace))
    }

    fn undo_pin(&mut self) {
        if !self.can_undo_pin() {
            return;
        }
        let undo = self.shell.pin_undo.take().unwrap();
        self.shell.drawer = None;
        let before = self.reservations(&self.areas);
        if self
            .options
            .transfer(&undo.reverse, || {
                self.shell
                    .pins
                    .restore_layout(&pins::path(), &undo.previous)
            })
            .is_err()
        {
            self.shell.pin_undo = Some(undo);
            self.local_notice("個別設定", "ピンの配置を戻せませんでした");
            return;
        }
        for scope in [pins::GLOBAL, self.workspace] {
            self.shell.pages[scope] = self.pin_grid(scope).page;
        }
        self.shell.clear_style();
        if before != self.reservations(&self.areas) {
            self.reflow_maximized();
        }
    }

    // Both directions must be free. Use the same reason before and after release.
    fn exchange_conflict(&self, a: usize, i: usize, b: usize, j: usize) -> Option<usize> {
        let ids = &self.shell.pins.0;
        if a == b {
            None
        } else if self
            .shell
            .pins
            .group(a, i)
            .iter()
            .any(|id| ids[b].contains(id))
        {
            Some(b)
        } else if self
            .shell
            .pins
            .group(b, j)
            .iter()
            .any(|id| ids[a].contains(id))
        {
            Some(a)
        } else {
            None
        }
    }

    fn exchange_pins(&mut self, a: usize, i: usize, b: usize, j: usize) {
        if (a, i) == (b, j) {
            return;
        }
        let previous = self.shell.pins.clone();
        let mut moves = Vec::new();
        if a != b {
            if self.exchange_conflict(a, i, b, j).is_some() {
                self.local_notice(
                    "個別設定",
                    "同じアプリが登録済みのため、両方のピンを残しました",
                );
                return;
            }
            moves.extend(previous.group(a, i).into_iter().map(|id| (a, b, id)));
            moves.extend(previous.group(b, j).into_iter().map(|id| (b, a, id)));
        }
        if self
            .options
            .transfer(&moves, || {
                self.shell.pins.exchange(&pins::path(), (a, i), (b, j))
            })
            .is_err()
        {
            self.local_notice("個別設定", "ピンを移動できませんでした");
            return;
        }
        if a != b && (pins::drawer(&previous.0[a][i]) || pins::drawer(&previous.0[b][j])) {
            self.shell.drawer = None;
        }
        self.shell.pin_undo = Some(PinUndo {
            previous,
            reverse: moves.into_iter().map(|(a, b, id)| (b, a, id)).collect(),
            workspace: (a != pins::GLOBAL || b != pins::GLOBAL).then_some(self.workspace),
        });
        self.shell.clear_style();
    }

    // Use the same geometry for the drag preview and the button release.
    fn pin_target(&self, d: &IconDrag) -> Option<(usize, Pos)> {
        if !d.moved {
            return None;
        }
        if !self.shell.dock_folded && d.targets_dock() {
            if let Some(slot) = self
                .dock_target()
                .snap(d.pos, matches!(d.action, Control::Pin(pins::GLOBAL, _)))
            {
                return Some((pins::GLOBAL, slot));
            }
        }
        let moving = matches!(d.action,Control::Pin(n,_) if n==self.workspace);
        if !moving && !d.can_pin_to(self.workspace) {
            return None;
        }
        let mut grid = self.clip_target();
        if self.shell.folded[self.workspace] {
            grid.track = self.clip_track();
            if !Rectangle::new(grid.track.pos(0, 0), (side(), side()).into()).contains(d.pos) {
                return None;
            }
        }
        grid.snap(d.pos, moving).map(|slot| (self.workspace, slot))
    }
    #[cfg(feature = "smoke-test")]
    pub fn indicator_label(&self, item: status::Item) -> Option<String> {
        self.panels()
            .into_iter()
            .find(|t| t.action == Control::Status(item))
            .map(|t| t.label.text)
    }
    #[cfg(feature = "smoke-test")]
    pub fn indicator_target(&self, item: status::Item) -> Option<Pos> {
        self.panels()
            .into_iter()
            .find(|t| t.action == Control::Status(item) && !t.in_menu)
            .map(|t| t.rect.loc + t.rect.size.to_point().downscale(2))
    }
    #[cfg(feature = "smoke-test")]
    pub fn menu_highlights(&self) -> Vec<bool> {
        self.panels()
            .iter()
            .filter(|tile| tile.in_menu)
            .map(|tile| tile.label.active)
            .collect()
    }
    fn preview_power(&self) -> bool {
        cfg!(feature = "power-preview") && !self.power.direct
    }
    fn power_rows(&self) -> Vec<(&'static str, Control)> {
        use power::Action::*;
        let mut rows = Vec::new();
        if self.power.direct || self.preview_power() {
            for action in [Suspend, Logout, Reboot, PowerOff] {
                rows.push((action.title(), Control::AskPower(action)));
            }
        } else {
            rows.push((Logout.title(), Control::AskPower(Logout)));
            rows.push((
                crate::i18n::tr("電源操作は直接出力時のみ"),
                Control::Dismiss,
            ));
        }
        rows
    }
    fn menu_rows(&self) -> Vec<Tile> {
        let mut tiles = vec![];
        if let Some(p) = self.shell.menu {
            let area = self.menu_area(p);
            let p = self.shell.nav.detail_anchor.unwrap_or(p);
            let size = area.size;
            let menu_x = |width: i32| p.x.clamp(area.loc.x, area.loc.x + (size.w - width).max(0));
            if let Some(Control::Month(offset)) = self.shell.nav.page {
                self.calendar(&mut tiles, p, area, offset);
            } else if let Some(target) = &self.shell.window_target {
                self.window_rows(&mut tiles, target, p, area);
            } else if matches!(
                self.shell.center,
                Some(CenterPage::Devices | CenterPage::Volume)
            ) {
                self.shell.devices.tiles(
                    &mut tiles,
                    p,
                    area,
                    self.shell.volume_input.as_deref(),
                    self.shell.status.sound,
                    matches!(self.shell.center, Some(CenterPage::Volume)),
                );
            } else if let Some(CenterPage::Notices(id)) = self.shell.center {
                if !self.cast.active && !self.cast.asking() && !self.lock.active {
                    self.shell.status.inbox.menu(&mut tiles, p, area, id);
                }
            } else if matches!(self.shell.center, Some(CenterPage::Ime)) {
                self.shell.ime.menu(&mut tiles, p, area);
            } else if let Some(CenterPage::Media(id, op)) = self.shell.center {
                self.shell.media.menu(&mut tiles, p, area, id, op);
            } else if matches!(self.shell.center, Some(CenterPage::Tray)) {
                self.shell.tray.menu(&mut tiles, p, area);
            } else if let Some(page) = self.shell.center {
                let network;
                let (width, rows) = match page {
                    CenterPage::Notices(_)
                    | CenterPage::Volume
                    | CenterPage::Devices
                    | CenterPage::Ime
                    | CenterPage::Media(..)
                    | CenterPage::Tray => unreachable!(),
                    CenterPage::Network => {
                        network = self.shell.status.network_detail();
                        (
                            336,
                            vec![
                                (crate::i18n::tr("ネットワーク     ×"), Control::Dismiss),
                                (network.as_str(), Control::Dismiss),
                                (
                                    crate::i18n::tr("Wi-Fi の接続・切断…"),
                                    Control::WifiConnections,
                                ),
                                (
                                    crate::i18n::tr("有線の接続・切断…"),
                                    Control::WiredConnections,
                                ),
                                (
                                    crate::i18n::tr("ネットワークの詳細設定…"),
                                    Control::NetworkSettings,
                                ),
                            ],
                        )
                    }
                    CenterPage::Profiles => (288, self.shell.status.profile_rows()),
                    CenterPage::Bluetooth { manager, requested } => (
                        if manager { 216 } else { 304 },
                        self.shell.devices.bluetooth_rows(
                            self.shell.status.bluetooth,
                            manager,
                            requested,
                        ),
                    ),
                    CenterPage::BluetoothOff { .. } => (
                        416,
                        vec![
                            (
                                crate::i18n::tr("Bluetooth をオフにしますか？"),
                                Control::Dismiss,
                            ),
                            (
                                crate::i18n::tr("マウスやキーボードも切断されます。"),
                                Control::Dismiss,
                            ),
                            (crate::i18n::tr("キャンセル"), Control::Cancel),
                            (
                                crate::i18n::tr("Bluetooth をオフにする"),
                                Control::Device(devices::Action::Bluetooth(false)),
                            ),
                        ],
                    ),
                    CenterPage::Main => {
                        self.center_panel(&mut tiles, p, area);
                        return tiles;
                    }
                    CenterPage::Power => {
                        let mut rows = vec![match self.shell.nav.parents.last() {
                            Some(Control::Menu) => ("‹  LaterStep", Control::Menu),
                            Some(Control::SystemMenu) => ("‹  LaterStep", Control::SystemMenu),
                            _ => (crate::i18n::tr("‹  コントロールセンター"), Control::Center),
                        }];
                        rows.extend(self.power_rows());
                        (260, rows)
                    }
                    CenterPage::Confirm(a) => {
                        let rows = vec![
                            (a.prompt(), Control::Dismiss),
                            (a.warning(), Control::Dismiss),
                            (crate::i18n::tr("キャンセル"), Control::Cancel),
                            (a.title(), Control::ConfirmPower(a)),
                        ];
                        (448, rows)
                    }
                };
                let width = scaled_menu_width(width, size.w);
                let x = menu_x(width);
                let height = rows.len() as i32 * row_height();
                // Keep the confirm row last and away from a repeated click.
                let top = if matches!(
                    page,
                    CenterPage::Confirm(_) | CenterPage::BluetoothOff { .. }
                ) && p.y + height > area.loc.y + size.h
                {
                    (p.y - height - row_height()).max(area.loc.y)
                } else {
                    p.y
                };
                for (i, (title, action)) in rows.into_iter().enumerate() {
                    tiles.push(Tile::new(
                        x,
                        top + i as i32 * row_height(),
                        width,
                        title.into(),
                        i == 0,
                        action,
                    ));
                }
            } else if let Some(menu) = &self.shell.pin_menu {
                let width = scaled_menu_width(300, size.w);
                let x = menu_x(width);
                let mut rows = vec![if menu.group {
                    (
                        format!("{}  ·  {}", menu.name, menu.windows.len()),
                        Control::Dismiss,
                    )
                } else if menu.page.is_some() {
                    (format!("‹  {}", menu.name), Control::PinBack)
                } else if menu.id == pins::CENTER && menu.scope == pins::GLOBAL {
                    (
                        crate::i18n::tr("‹  Dock の管理").into(),
                        Control::SystemMenu,
                    )
                } else {
                    (menu.name.clone(), Control::Dismiss)
                }];
                if let Some(page) = menu.page {
                    let footer = if menu.group && pins::valid(&menu.id) {
                        2
                    } else {
                        0
                    };
                    let per = (size.h / row_height() - 2 - footer).clamp(1, 12) as usize;
                    let pages = menu.windows.len().div_ceil(per).max(1);
                    let start = (page % pages) * per;
                    for (i, (_, name)) in menu.windows.iter().enumerate().skip(start).take(per) {
                        rows.push((name.clone(), Control::PickWindow(i)));
                    }
                    if pages > 1 {
                        rows.push((
                            format!(
                                "{}  {}/{}  ›",
                                crate::i18n::tr("次へ"),
                                page % pages + 1,
                                pages
                            ),
                            Control::PinWindows((page + 1) % pages),
                        ));
                    }
                    if footer > 0 {
                        for scope in [pins::GLOBAL, self.workspace] {
                            let label = if self.shell.pins.0[scope].contains(&menu.id) {
                                crate::i18n::tr("{panel} の個別設定…")
                            } else {
                                crate::i18n::tr("{panel} に追加")
                            };
                            rows.push((
                                label.replace("{panel}", panel_name(scope)),
                                Control::GroupPin(scope),
                            ));
                        }
                    }
                } else {
                    if menu.id != pins::CENTER {
                        if self.options.running(menu.scope, &menu.id) {
                            rows.push((
                                crate::i18n::tr("DockApp を停止").into(),
                                Control::StopDockApp,
                            ));
                        } else if !self.options.get(menu.scope, &menu.id).dockapp {
                            if !menu.windows.is_empty() {
                                rows.push((
                                    crate::i18n::tr("新しいウィンドウ").into(),
                                    Control::NewWindow,
                                ));
                            }
                            if menu.windows.len() > 1 {
                                rows.push((
                                    format!(
                                        "{}  {}  ›",
                                        crate::i18n::tr("ウィンドウ一覧"),
                                        menu.windows.len()
                                    ),
                                    Control::PinWindows(0),
                                ));
                            }
                            rows.push((
                                crate::i18n::tr("ログイン時に起動する").into(),
                                Control::AddLogin,
                            ));
                        }
                        rows.push((crate::i18n::tr("個別設定…").into(), Control::EditPin));
                    }
                    if menu.scope == pins::GLOBAL {
                        rows.push((
                            crate::i18n::tr("Dock を折りたたむ").into(),
                            Control::FoldDock,
                        ));
                        if menu.id == pins::CENTER {
                            rows.push((
                                crate::i18n::tr("DockApp を追加…").into(),
                                Control::AddDockApp,
                            ));
                        }
                    }
                    if self.can_undo_pin() {
                        rows.push((
                            crate::i18n::tr("ピンの配置をひとつ戻す").into(),
                            Control::UndoPin,
                        ));
                    }
                    rows.push((crate::i18n::tr("キャンセル").into(), Control::Cancel));
                    let label = if menu.scope == pins::GLOBAL {
                        "Dock"
                    } else {
                        "Clip"
                    };
                    rows.push((
                        if pins::drawer(&menu.id) {
                            crate::i18n::tr("中身を戻して引き出しを削除").into()
                        } else {
                            crate::i18n::tr("{panel} からピン留めを解除").replace("{panel}", label)
                        },
                        Control::Unpin,
                    ));
                }
                let height = rows.len() as i32 * row_height();
                let y = if p.y + height <= area.loc.y + size.h {
                    p.y
                } else {
                    (p.y - height - row_height()).max(area.loc.y)
                };
                for (i, (name, action)) in rows.into_iter().enumerate() {
                    let mut tile =
                        Tile::new(x, y + i as i32 * row_height(), width, name, i == 0, action);
                    if i == 0 && menu.id != pins::CENTER {
                        tile.label.menu_icon = Some(menu.id.clone());
                    }
                    tiles.push(tile);
                }
            } else if self.shell.clip_menu {
                let width = scaled_menu_width(224, size.w);
                let x = menu_x(width);
                let y = p.y.clamp(
                    area.loc.y,
                    (area.loc.y + size.h - row_height() * (workspace::count() as i32 + 2))
                        .max(area.loc.y),
                );
                for n in 0..workspace::count() {
                    let count = self.stack(n).len() + self.minimized[n].len();
                    tiles.push(Tile::new(
                        x,
                        y + row_height() * n as i32,
                        width,
                        format!("{}   ·   {}", appearance::desktop().name(n), count),
                        n == self.workspace,
                        Control::Switch(n),
                    ));
                }
                let label = if self.shell.folded[self.workspace] {
                    crate::i18n::tr("ピンを展開")
                } else {
                    crate::i18n::tr("ピンを折りたたむ")
                };
                tiles.push(Tile::new(
                    x,
                    y + row_height() * workspace::count() as i32,
                    width,
                    label.into(),
                    false,
                    Control::Clip,
                ));
                tiles.push(Tile::new(
                    x,
                    y + row_height() * (workspace::count() as i32 + 1),
                    width,
                    self.desktop_label().into(),
                    false,
                    Control::Desktop,
                ));
            } else if let Some(page) = self.shell.app_page {
                self.application_rows(&mut tiles, p, area, page, self.shell.group);
            } else {
                self.list_menu(&mut tiles, p, area);
            }
        }
        tiles
    }
    fn application_rows(
        &self,
        tiles: &mut Vec<Tile>,
        p: Pos,
        area: outputs::Area,
        page: usize,
        group: Option<usize>,
    ) {
        let size = area.size;
        let extra = i32::from(group.is_none());
        let rows = (size.h / row_height() - 2 - extra).clamp(1, 12) as usize;
        let width = scaled_menu_width(298, size.w);

        let mut items = Vec::new();
        let title = if let Some(g) = group {
            let indices = &self.shell.categories[g];
            let start = page % indices.len().div_ceil(rows).max(1) * rows;
            for &i in indices.iter().skip(start).take(rows) {
                let app = &self.shell.apps[i];
                let mut tile = Tile::new(0, 0, width, app.name.clone(), false, Control::Launch(i));
                tile.label.menu_icon = Some(app.id.clone());
                items.push(tile);
            }
            crate::i18n::tr(apps::GROUPS[g].1)
        } else {
            for (g, (_, name)) in apps::GROUPS.iter().enumerate() {
                let count = self.shell.categories[g].len();
                if count > 0 {
                    items.push(Tile::new(
                        0,
                        0,
                        width,
                        format!("{}   {count}   ›", crate::i18n::tr(name)),
                        false,
                        Control::Group(g),
                    ))
                }
            }
            crate::i18n::tr("アプリケーション")
        };
        if !self.shell.catalog_ready {
            items.push(Tile::new(
                0,
                0,
                width,
                crate::i18n::tr("読み込み中…").into(),
                false,
                Control::Hint,
            ));
        }
        let count = group.map_or(items.len(), |g| self.shell.categories[g].len());
        let pages = count.div_ceil(rows).max(1);
        let page = page % pages;
        let x = p.x.clamp(area.loc.x, area.loc.x + size.w - width);
        let y = p.y.clamp(
            area.loc.y,
            (area.loc.y + size.h - row_height() * (rows as i32 + 2 + extra)).max(area.loc.y),
        );
        tiles.push(Tile::new(
            x,
            y,
            width,
            format!("‹  {title}    {} / {}", page + 1, pages),
            true,
            if group.is_some() {
                Control::Categories
            } else {
                Control::Menu
            },
        ));
        let mut bottom = y + row_height();
        let skip = if group.is_some() { 0 } else { page * rows };
        for mut tile in items.into_iter().skip(skip).take(rows) {
            tile.rect.loc = (x, bottom).into();
            tiles.push(tile);
            bottom += row_height();
        }
        if group.is_none() {
            tiles.push(Tile::new(
                x,
                bottom,
                width,
                crate::i18n::tr("アプリ一覧を更新").into(),
                false,
                Control::RefreshApps,
            ));
            bottom += row_height();
        }
        if pages > 1 {
            tiles.push(Tile::new(
                x,
                bottom,
                width / 2,
                crate::i18n::tr("‹  前へ").into(),
                false,
                Control::Applications((page + pages - 1) % pages),
            ));
            tiles.push(Tile::new(
                x + width / 2,
                bottom,
                width - width / 2,
                crate::i18n::tr("次へ  ›").into(),
                false,
                Control::Applications((page + 1) % pages),
            ));
        }
    }
    fn hover_hint(&self, t: &Tile) -> Tile {
        let area = self
            .areas
            .iter()
            .find(|a| a.contains(t.rect.loc))
            .copied()
            .unwrap_or_else(|| outputs::Area::from_size(self.shell.size));
        let width = scaled_menu_width(
            if t.label.instrument.is_some() || t.label.group_count > 1 {
                400
            } else {
                300
            },
            area.size.w - side() - 4,
        )
        .max(1);
        // The desktop shortcut belongs to a corner, not a panel.
        let edge = match t.action.panel() {
            None if matches!(t.action, Control::Media(..)) => {
                self.layout().get(self.media_panel()).edge
            }
            Some(panel) => self.layout().get(panel).edge,
            None if t.rect.loc.x == area.loc.x => placement::Edge::Left,
            None => placement::Edge::Right,
        };
        let x = match edge {
            placement::Edge::Bottom => t.rect.loc.x,
            placement::Edge::Left => t.rect.loc.x + t.rect.size.w + 4,
            placement::Edge::Right => t.rect.loc.x - width - 4,
        };
        let x = x.clamp(area.loc.x, area.loc.x + (area.size.w - width).max(0));

        let menu_hint = crate::i18n::tr("右クリックでメニュー");
        let mut detail = None;
        let hint = match t.action {
            Control::Clip => {
                let workspace = appearance::desktop().name(self.workspace);
                format!("Clip  ·  {workspace} / {menu_hint}")
            }
            Control::Pin(scope, i) => {
                let id = &self.shell.pins.0[scope][i];
                let state = if pins::drawer(id) {
                    "開閉"
                } else if let Some(w) = self.options.widget(scope, id) {
                    w.hint()
                } else if !self.options.get(scope, id).command.is_empty() {
                    "起動"
                } else if id != pins::EDITOR && id != pins::CENTER && pins::desktop(id).is_none() {
                    "未登録"
                } else {
                    "起動"
                };
                let state = crate::i18n::tr(state);
                if let Some(instruments::Face::Picker(Some(rgb))) = t.label.instrument {
                    format!("{}  ·  {state} / {menu_hint}", picker::hex(rgb))
                } else {
                    format!("{}  ·  {state} / {menu_hint}", t.label.text)
                }
            }
            Control::Media(id, _) => {
                detail = self.shell.media.detail(id);
                t.label.text.clone()
            }
            Control::Raise(..) if t.label.group_count > 1 => {
                detail = Some(
                    crate::i18n::tr("窓の数 {count}  ·  右クリックでウィンドウ一覧")
                        .replace("{count}", &t.label.group_count.to_string()),
                );
                t.label.text.clone()
            }
            _ => t.label.text.clone(),
        };
        let detail = detail.filter(|_| area.size.h >= row_height() * 2);
        let h = if detail.is_some() {
            2 * row_height()
        } else {
            row_height()
        };
        let y = if edge == placement::Edge::Bottom {
            t.rect.loc.y - h - 4
        } else {
            t.rect.loc.y + 18
        };
        let y = y.clamp(area.loc.y, area.loc.y + (area.size.h - h).max(0));
        // A single frame separates information from selectable menu rows.
        let mut label = hint.replace(['\n', '\r'], " ");
        if let Some(detail) = detail {
            label.push('\n');
            label.push_str(&detail);
        }
        let mut tile = Tile::text_hint(x, y, width, label, false);
        tile.label.hint_rows = (h / row_height()) as u8;
        tile.label.height = h;
        tile.rect.size.h = h;
        tile
    }
    fn panels(&self) -> Vec<Tile> {
        let mut tiles = self.displayed_menu();
        let size = self.shell.size;
        for tile in &mut tiles {
            tile.in_menu = true;
            tile.label.menu = true;
            tile.label.calendar_cell |= matches!(self.shell.nav.page, Some(Control::Month(_)))
                && tile.rect.size.w <= row_height() * 3 / 2;
            if tile.action.selectable()
                && Some(tile.action) == self.shell.nav.selected.or(self.shell.hover)
            {
                if matches!(tile.action, Control::SelectSection(_) | Control::Switch(_)) {
                    tile.label.outlined = true;
                } else {
                    tile.label.active = true;
                }
            }
        }

        let running = self.running();
        let slots = self
            .preferences
            .current
            .group_minimized
            .then(|| self.running_slots(&running));
        let visible = slots.as_ref().map_or(running.len(), Vec::len);
        let run = self.track(Running).fit(visible as i32 * side());
        let capacity = capacity(run.length, visible);
        let pages = visible.div_ceil(capacity).max(1);
        let page = self.shell.pages[RUNNING] % pages;
        for (j, index) in (page * capacity..visible).take(capacity).enumerate() {
            let slot = slots.as_ref().map(|list| &list[index]);
            let (n, i, v) = running[slot.map_or(index, |s| s.target)];
            let title = if i >= self.stack(n).len() {
                format!("− {}", v.title())
            } else {
                v.title()
            };
            let mut tile = Tile::icon(
                Control::Raise(n, i),
                v.app_id(),
                n + 1,
                title,
                slot.map_or(n == self.workspace && i + 1 == self.views.len(), |s| {
                    s.active
                }),
            );
            if let Some(slot) = slot.filter(|s| !s.more.is_empty()) {
                tile.label.group_count = slot.more.len() + 1;
            }
            tile.rect.loc = run.pos(j as i32 * side(), 0);
            tiles.push(tile);
        }
        if pages > 1 {
            tiles.push(Tile::new(
                run.pos(capacity as i32 * side(), 0).x,
                run.pos(capacity as i32 * side(), 0).y + (side() - row_height()) / 2,
                side(),
                format!("{}/{} ›", page + 1, pages),
                false,
                Control::Page(RUNNING),
            ));
        }
        let folded = self.shell.folded[self.workspace];
        let ct = self.clip_track();
        let mut clip = Tile::new(
            ct.pos(0, 0).x,
            ct.pos(0, 0).y,
            side(),
            String::new(),
            false,
            Control::Clip,
        );
        clip.rect.size.h = side();
        clip.label.clip = Some((self.workspace + 1, folded));
        tiles.push(clip);
        for scope in [pins::GLOBAL, self.workspace] {
            if scope == pins::GLOBAL && self.shell.dock_folded {
                let t = self.group_track(Dock);
                let mut tile = Tile::icon(
                    Control::ExpandDock,
                    "view-restore".into(),
                    0,
                    crate::i18n::tr("Dock を展開").into(),
                    false,
                );
                tile.rect.loc = t.pos(0, 0);
                tiles.push(tile);
                self.add_status(&mut tiles, t, side());
                continue;
            }
            if scope != pins::GLOBAL && folded {
                continue;
            }
            let grid = self.pin_grid(scope);
            for i in 0..self.shell.pins.0[scope].len() {
                if let Some(pos) = grid.position(i) {
                    tiles.push(self.pin_tile(scope, i, pos));
                }
            }
            if grid.pages() > 1 {
                let at = grid.track.pos(grid.rows as i32 * side(), 0);
                tiles.push(Tile::new(
                    at.x,
                    at.y,
                    side(),
                    format!("{}/{} ›", grid.page + 1, grid.pages()),
                    false,
                    Control::Page(scope),
                ));
            }
            if scope == pins::GLOBAL {
                self.add_status(&mut tiles, grid.track, grid.extent());
            }
        }
        self.media_tiles(&mut tiles);
        if self.placement.editing || self.placement.drag.is_some_and(|d| d.click.is_none()) {
            for panel in placement::GROUPS {
                let t = self.group_track(panel);
                let at = t.pos(0, 0);
                let index = panel as usize;
                let mut handle = Tile::new(
                    at.x,
                    at.y + (side() - row_height()) / 2,
                    side(),
                    ["Dock", "Clip", crate::i18n::tr("アプリ")][index].into(),
                    true,
                    Control::Page([pins::GLOBAL, self.workspace, RUNNING][index]),
                );
                handle.label.menu = true;
                tiles.insert(0, handle);
            }
            let text = if self.placement.drag.is_some() {
                crate::i18n::tr("離して配置を保存　Esc で中止")
            } else {
                crate::i18n::tr("移動する列をドラッグ　Esc で中止")
            };
            let w = 304.min(size.w);
            tiles.insert(
                0,
                Tile::new(
                    (size.w - w) / 2,
                    (size.h - row_height()) / 2,
                    w,
                    text.into(),
                    true,
                    Control::Hint,
                ),
            );
        } else if !self.reveal.all {
            use edge::Panel;
            let hidden = self.hidden_panels();
            tiles.retain_mut(|t| {
                if t.in_menu {
                    return true;
                }
                let Some(panel) = t
                    .action
                    .panel()
                    .or_else(|| matches!(t.action, Control::Media(..)).then(|| self.media_panel()))
                else {
                    return true;
                };
                if self.shell.gesture.as_ref().is_some_and(|d| match panel {
                    Panel::Dock => d.targets_dock(),
                    Panel::Clip => {
                        d.can_pin_to(self.workspace)
                            || matches!(d.action,Control::Pin(n,_) if n==self.workspace)
                    }
                    Panel::Running | Panel::Desktop => false,
                }) {
                    return true;
                }
                if let Control::Pin(n, i) = t.action {
                    if self.drawer_open(n, &self.shell.pins.0[n][i]) {
                        return true;
                    }
                }
                if self.reveal.shown == Some(panel) {
                    return true;
                }
                let settings = self.preferences.current;
                t.behind =
                    settings.panels == edge::Mode::Overlap && !settings.always.contains(panel);
                !hidden.contains(panel)
            });
        }
        self.drawer_tiles(&mut tiles);
        if self.reveal.shown == Some(edge::Panel::Desktop) && self.shell.menu.is_none() {
            if !self.areas.is_empty() {
                let mut tile = Tile::icon(
                    Control::Desktop,
                    "user-desktop".into(),
                    0,
                    self.desktop_label().into(),
                    self.minimized[self.workspace]
                        .iter()
                        .any(|v| v.desktop_hidden),
                );
                tile.rect.loc = self.layout().corner_pos(&self.areas, side());
                tiles.insert(0, tile);
            }
        }
        if let Some(d) = &self.shell.gesture {
            if d.moved {
                if let Some(target) = tiles
                    .iter_mut()
                    .find(|t| t.rect.contains(d.pos) && compatible(d.action, t.action))
                {
                    target.label.active = true;
                }
                if !self.shell.dock_folded
                    && d.targets_dock()
                    && self.duplicate_pin(d, pins::GLOBAL).is_none()
                {
                    if let Some(slot) = self.dock_target().free() {
                        tiles.push(Tile::new(
                            slot.x,
                            slot.y + (side() - row_height()) / 2,
                            side(),
                            "＋".into(),
                            true,
                            Control::Hint,
                        ));
                    }
                }
                let mut ghost = Tile::icon(
                    Control::Hint,
                    d.icon.0.clone(),
                    d.icon.1,
                    d.caption.clone(),
                    true,
                );
                ghost.label.pin_background = matches!(d.action, Control::Pin(..));
                if let Control::Pin(n, _) = d.action {
                    ghost.label.instrument = if pins::drawer(&d.icon.0) {
                        Some(instruments::Face::Drawer(self.drawer_open(n, &d.icon.0)))
                    } else {
                        self.options.widget(n, &d.icon.0).map(|w| w.face)
                    };
                }
                let mut preview = None;
                ghost.rect.loc = if d.login_source()
                    && self.session_target(d.pos)
                    && !tiles
                        .iter()
                        .any(|t| !t.behind && t.action != Control::Hint && t.rect.contains(d.pos))
                {
                    tiles.insert(
                        0,
                        Tile::new(
                            d.pos.x - 94,
                            d.pos.y - side() / 2 - row_height(),
                            188,
                            crate::i18n::tr("＋ 自動起動に登録").into(),
                            true,
                            Control::Hint,
                        ),
                    );
                    d.pos - Pos::from((side() / 2, side() / 2))
                } else if let Some((scope, index, pos)) = self.exchange_target(d) {
                    if let Control::Pin(source, i) = d.action {
                        if (source, i) != (scope, index)
                            && self.shell.pins.0[source].get(i) == Some(&d.icon.0)
                        {
                            let store = pins::drawer(&self.shell.pins.0[scope][index]);
                            let conflict = if store {
                                self.duplicate_pin(d, scope).map(|_| scope)
                            } else {
                                self.exchange_conflict(source, i, scope, index)
                            };
                            let invalid = (store
                                || self.shell.pins.cells(scope)[index].owner().is_some())
                                && (pins::drawer(&d.icon.0) || d.icon.0 == pins::CENTER);
                            let message = if invalid {
                                "収納できません"
                            } else if store && conflict.is_none() {
                                "引き出しに収納"
                            } else if conflict.is_some() {
                                "交換不可 · {panel} に同じアプリがあります"
                            } else {
                                "{panel} のピンと交換"
                            };
                            preview = Some((
                                message,
                                conflict.unwrap_or(scope),
                                !invalid && conflict.is_none(),
                            ));
                        }
                    }
                    if let Some(t) = tiles
                        .iter_mut()
                        .find(|t| t.action == Control::Pin(scope, index))
                    {
                        t.label.active = true;
                    }
                    pos
                } else if let Some((scope, slot)) = self.pin_target(d) {
                    ghost.label.icon = Some((d.icon.0.clone(), 0));
                    if scope == self.workspace {
                        if let Some(t) = tiles.iter_mut().find(|t| t.action == Control::Clip) {
                            t.label.active = true;
                        }
                    }
                    let duplicate = self.duplicate_pin(d, scope);
                    if matches!(d.action, Control::Pin(..)) {
                        preview = Some((
                            if duplicate.is_some() {
                                "移動不可 · {panel} に登録済みです"
                            } else {
                                "{panel} に移動"
                            },
                            scope,
                            duplicate.is_none(),
                        ));
                    }
                    if let Some(i) = duplicate {
                        // Don't preview a second registration in an empty cell.
                        tiles
                            .iter()
                            .find(|t| t.action == Control::Pin(scope, i))
                            .map_or(d.pos - Pos::from((side() / 2, side() / 2)), |t| t.rect.loc)
                    } else {
                        slot
                    }
                } else {
                    d.pos - Pos::from((side() / 2, side() / 2))
                };
                if let Some((message, scope, allowed)) = preview {
                    let area = self
                        .areas
                        .iter()
                        .find(|a| a.contains(d.pos))
                        .copied()
                        .unwrap_or_else(|| outputs::Area::from_size(size));
                    let width = scaled_menu_width(if allowed { 200 } else { 360 }, area.size.w);
                    let x =
                        (d.pos.x - width / 2).clamp(area.loc.x, area.loc.x + area.size.w - width);
                    let above = ghost.rect.loc.y - row_height() - 5;
                    let y = if above >= area.loc.y {
                        above
                    } else {
                        (ghost.rect.loc.y + side() + 5)
                            .min(area.loc.y + (area.size.h - row_height()).max(0))
                    };
                    let text = crate::i18n::tr(message).replace("{panel}", panel_name(scope));
                    tiles.insert(0, Tile::text_hint(x, y, width, text, allowed));
                }
                tiles.insert(usize::from(preview.is_some()), ghost);
            }
        } else if self.shell.menu.is_none() {
            if let Some(t) = tiles.iter().find(|t| {
                Some(t.action) == self.shell.hover
                    && (t.label.icon.is_some() || t.label.clip.is_some() || t.label.tray)
            }) {
                if let Some(hint) = self.drawer_hint(t) {
                    tiles.insert(0, hint);
                }
            }
        }
        if let Some(launcher) = &self.shell.launcher {
            let mut front = launcher.tiles(self);
            front.append(&mut tiles);
            tiles = front;
        } else if !self.lock.active && self.shell.menu.is_none() {
            if let Some(view) = self.views.last() {
                self.shell.ime.overlay(&mut tiles, &self.areas, view);
            }
        }
        if !self.lock.active
            && !self.cast.asking()
            && self.shell.menu.is_none()
            && self.shell.ime.popup_timeout().is_some()
        {
            self.shell.ime.mode_popup(
                &mut tiles,
                self.menu_area(
                    self.seat
                        .get_pointer()
                        .unwrap()
                        .current_location()
                        .to_i32_floor(),
                ),
            );
        }
        if !self.lock.active
            && !self.cast.active
            && !self.cast.asking()
            && self.shell.launcher.is_none()
            && self.shell.menu.is_none()
            && self.shell.gesture.is_none()
            && self.switching.is_none()
        {
            if let Some(area) = self.areas.last() {
                self.shell.status.inbox.overlay(&mut tiles, *area);
            }
        }
        #[cfg(feature = "remote-session")]
        if let (Some(session), Some(area)) = (&self.cast.session, self.areas.first()) {
            if !self.lock.active && !self.lock.requested && !self.cast.active {
                let rows = session.labels();
                let count = rows.len();
                let w = scaled_menu_width(580, area.size.w);
                let x = area.loc.x + (area.size.w - w) / 2;
                let height = row_height().min(area.size.h / (count as i32).max(1)).max(1);
                let y = area.loc.y + (area.size.h - count as i32 * height).max(0) / 2;
                for (j, label) in rows.into_iter().enumerate() {
                    let action = match count - j {
                        1 if count > 1 => Control::StopCast,
                        2 => Control::RemoteHide,
                        _ => Control::Dismiss,
                    };
                    let mut tile = Tile::new(
                        x,
                        y + j as i32 * height,
                        w,
                        label,
                        j == 0 || self.shell.hover == Some(action) && action != Control::Dismiss,
                        action,
                    );
                    tile.rect.size.h = height;
                    tile.label.height = height;
                    tile.label.code_row = matches!(j, 3 | 5 | 6);
                    tile.label.calendar_cell = true;
                    tile.label.use_palette = true;
                    tile.label.outlined = j > 0 && action != Control::Dismiss;
                    tiles.insert(0, tile);
                }
            }
        }
        if let Some(name) = &self.cast.output {
            if let Some(i) = self.layout.iter().position(|(out, _)| out == name) {
                let area = self.areas[i];
                if let Some(request) = self.cast.request.as_ref().filter(|_| self.cast.asking()) {
                    let app = if request.app.is_empty() {
                        crate::i18n::tr("アプリ ID 不明")
                    } else {
                        &request.app
                    };
                    let remote = request.devices != 0;
                    let w = scaled_menu_width(if remote { 540 } else { 420 }, area.size.w);
                    let x = area.loc.x + (area.size.w - w) / 2;
                    let mut rows = vec![
                        crate::i18n::tr("{name} の画面全体を共有しますか？")
                            .replace("{name}", name),
                        format!("{}  {app}", crate::i18n::tr("要求元")),
                    ];
                    if remote {
                        rows.push(crate::i18n::tr("Alt＋Shift＋Y  閲覧のみ").into());
                        rows.push(
                            crate::i18n::tr(match request.devices {
                                1 => "Alt＋Shift＋R  閲覧とキーボード操作",
                                2 => "Alt＋Shift＋R  閲覧とマウス操作",
                                _ => "Alt＋Shift＋R  閲覧とマウス・キーボード操作",
                            })
                            .into(),
                        );
                    } else {
                        rows.push(crate::i18n::tr("Alt＋Shift＋Y  この回だけ許可").into());
                    }
                    rows.push(crate::i18n::tr("Esc  拒否").into());
                    #[cfg(feature = "remote-session")]
                    if let Some(session) = &self.cast.session {
                        rows[0] = crate::i18n::tr("RDP  ·  {name} の画面全体を共有しますか？")
                            .replace("{name}", name);
                        rows[1] =
                            crate::i18n::tr("接続元は認証済みです。あと {n} 秒で拒否します。")
                                .replace("{n}", &session.seconds.to_string());
                    }
                    let y =
                        area.loc.y + (area.size.h - rows.len() as i32 * row_height()).max(0) / 2;
                    for (j, label) in rows.into_iter().enumerate() {
                        let action = Control::Dismiss;
                        #[cfg(feature = "remote-session")]
                        let action = if self.cast.session.is_some() {
                            match j {
                                2 => Control::RemoteGrant(false),
                                3 => Control::RemoteGrant(true),
                                4 => Control::StopCast,
                                _ => action,
                            }
                        } else {
                            action
                        };
                        let tile =
                            Tile::new(x, y + j as i32 * row_height(), w, label, true, action);
                        #[cfg(feature = "remote-session")]
                        let mut tile = tile;
                        #[cfg(feature = "remote-session")]
                        if self.cast.session.is_some() {
                            tile.label.calendar_cell = true;
                            tile.label.use_palette = true;
                            tile.label.active =
                                j == 0 || j >= 2 && self.shell.hover == Some(action);
                            tile.label.outlined = j >= 2;
                        }
                        tiles.insert(0, tile);
                    }
                } else if self.cast.active && self.cast.request.is_some() {
                    let control = self.cast.request.as_ref().is_some_and(|r| r.control);
                    let w = scaled_menu_width(if control { 460 } else { 360 }, area.size.w);
                    let mut tile = Tile::new(
                        area.loc.x + (area.size.w - w) / 2,
                        area.loc.y,
                        w,
                        crate::i18n::tr(if control {
                            "遠隔操作中   現地のキー・クリックで停止"
                        } else {
                            "画面共有中   Alt＋Shift＋S  停止"
                        })
                        .into(),
                        true,
                        Control::StopCast,
                    );
                    tile.label.use_palette = true;
                    tile.label.calendar_cell = true;
                    tiles.insert(0, tile);
                }
            }
        }
        if let Some(a) = self.power.failed {
            for area in &self.areas {
                let w = 460.min(area.size.w);
                tiles.insert(
                    0,
                    Tile::new(
                        area.loc.x + (area.size.w - w) / 2,
                        row_height(),
                        w,
                        crate::i18n::tr("{action}できませんでした（Esc で閉じる）")
                            .replace("{action}", a.title()),
                        true,
                        Control::Dismiss,
                    ),
                );
            }
        }
        if self.lock.failed {
            for area in &self.areas {
                let w = 440.min(area.size.w);
                tiles.insert(
                    0,
                    Tile::new(
                        area.loc.x + (area.size.w - w) / 2,
                        row_height(),
                        w,
                        crate::i18n::tr(
                            "ロックできません。swaylock を確認してください（Esc で閉じる）",
                        )
                        .into(),
                        true,
                        Control::Dismiss,
                    ),
                );
            }
        }
        if let Some(selected) = self.switching.as_ref() {
            let count = self.views.len();
            if let Some(row) = self.views.iter().rev().position(|v| &v.surface == selected) {
                let current = self.views.last().unwrap();
                let mut bounds = current.window.bbox();
                bounds.loc += current.origin;
                let area = self.areas[outputs::dominant(&self.areas, bounds)];
                let rows = count.min((area.size.h / row_height() - 2).clamp(1, 10) as usize);
                let start = row.saturating_sub(rows / 2).min(count - rows);
                let w = area.size.w.min(440);
                let x = area.loc.x + (area.size.w - w) / 2;
                let y = area.loc.y + (area.size.h - (rows as i32 + 1) * row_height()) / 2;
                let mut list = vec![Tile::new(
                    x,
                    y,
                    w,
                    format!(
                        "{}     {} / {count}",
                        crate::i18n::tr("ウィンドウの切り替え"),
                        row + 1
                    ),
                    false,
                    Control::Hint,
                )];
                for (j, v) in self.views.iter().rev().skip(start).take(rows).enumerate() {
                    let mut tile = Tile::new(
                        x,
                        y + (j as i32 + 1) * row_height(),
                        w,
                        v.title(),
                        start + j == row,
                        Control::Hint,
                    );
                    tile.label.menu_icon = Some(v.app_id());
                    list.push(tile);
                }
                tiles.splice(0..0, list);
            }
        }
        tiles.sort_by_key(|t| t.behind);
        tiles
    }
    pub fn secondary(&mut self, action: Control, local: bool) -> Control {
        let (scope, id) = match action {
            Control::Launch(i) => (
                if local { self.workspace } else { pins::GLOBAL },
                self.shell.apps[i].id.clone(),
            ),
            Control::Media(id, media::Op::Open | media::Op::Menu) => {
                return Control::Media(id, media::Op::Menu)
            }
            Control::Tray(id) => return Control::TrayMenu(id),
            Control::ExpandDock => return Control::ExpandDock,
            Control::Clip => return Control::ClipMenu,
            Control::Move(i) => return Control::WindowMenu(i),
            Control::Status(status::Item::Ime) => return Control::ImeMenu,
            Control::Switch(n) => return Control::Send(n),
            Control::Raise(n, i) => {
                let stack = if n == self.workspace {
                    &self.views
                } else {
                    &self.parked[n]
                };
                let v = stack
                    .get(i)
                    .unwrap_or_else(|| &self.minimized[n][i - stack.len()]);
                if !local && self.preferences.current.group_minimized && !v.desktop_hidden {
                    let id = v.app_id();
                    if !id.trim().is_empty()
                        && self.stack(n).iter().chain(&self.minimized[n]).any(|other| {
                            other.managed()
                                && !other.desktop_hidden
                                && other.window != v.window
                                && other.app_id() == id
                        })
                    {
                        return Control::GroupList(n, i);
                    }
                }
                (
                    if local { self.workspace } else { pins::GLOBAL },
                    pins::canonical(v.app_id()),
                )
            }
            Control::Pin(pins::GLOBAL, i) if self.shell.pins.0[pins::GLOBAL][i] == pins::CENTER => {
                return Control::SystemMenu
            }
            Control::Pin(n, i) => (
                if local { self.workspace } else { n },
                self.shell.pins.0[n][i].clone(),
            ),
            _ => return Control::Dismiss,
        };
        if let Some(i) = self.shell.pins.0[scope].iter().position(|pin| pin == &id) {
            return Control::PinMenu(scope, i);
        }
        self.toggle_pin(scope, &id);
        Control::Dismiss
    }

    pub(crate) fn toggle_pin(&mut self, scope: usize, id: &str) {
        self.dirty = true;
        let grid = self.pin_grid(scope);
        let survivor = {
            self.shell.pins.0[scope]
                .iter()
                .enumerate()
                .find(|(i, name)| name.as_str() != id && grid.position(*i).is_some())
                .map(|(_, name)| name.clone())
        };
        let before = self.reservations(&self.areas);
        if let Err(e) = self.shell.pins.toggle(&pins::path(), scope, id) {
            eprintln!("Pin {id}: {e}");
            return;
        }
        self.shell.pin_undo = None;
        if self.drawer_open(scope, id) {
            self.shell.drawer = None;
        }
        if before != self.reservations(&self.areas) {
            self.reflow_maximized();
        }
        if !self.shell.pins.0[scope].iter().any(|pin| pin == id)
            && self.options.get(scope, id) != pin_options::Options::default()
        {
            if self.options.save(scope, id, Default::default()).is_err() {
                self.local_notice("個別設定", "以前の設定を削除できませんでした");
            }
            self.shell.clear_style();
        }
        self.shell.pages[scope] = {
            let grid = self.pin_grid(scope);
            let entries = &self.shell.pins.0[scope];
            entries
                .iter()
                .position(|s| s == id)
                .or_else(|| entries.iter().position(|s| Some(s) == survivor.as_ref()))
                .map_or(grid.page, |i| grid.page_of(i))
        };
    }

    pub fn control(&self, p: Pos) -> Option<Control> {
        self.panel_hit(p, &mut false)
    }
    pub fn panel_hit(&self, p: Pos, rim: &mut bool) -> Option<Control> {
        *rim = false;
        if let Some(l) = &self.shell.launcher {
            return Some(l.hit(self, p));
        }
        let fresh;
        let panels = if self.dirty {
            fresh = self.panels();
            &fresh
        } else {
            &self.shell.panels
        };
        let panel = panels
            .iter()
            .filter(|t| self.shell.menu.is_none() || t.in_menu)
            .find(|t| t.action != Control::Hint && t.rect.contains(p));
        let mut action = |t: &Tile| {
            *rim = self.shell.menu.is_none()
                && !self.preferences.open
                && !matches!(t.action,Control::Pin(n,i) if self.shell.pins.cells(n)[i].owner().is_some())
                && !self.areas.is_empty()
                && (self.placement.editing && t.action.panel().is_some()
                    || t.outer_edge(p, panels));
            t.action_at(p, self.workspace)
        };
        if let Some(t) = panel.filter(|t| !t.behind) {
            return Some(action(t));
        }
        if self.shell.menu.is_some() {
            return Some(Control::Dismiss);
        }
        for (i, v) in self.front_first() {
            if !v.folded()
                && v.window
                    .surface_under(
                        (p - v.origin).to_f64(),
                        WindowSurfaceType::POPUP | WindowSurfaceType::SUBSURFACE,
                    )
                    .is_some()
            {
                return None;
            }
            let g = v.window.geometry();
            let local = p - v.origin - g.loc;
            let width = g.size.w.min(4096);
            let title = if v.decorated() && width >= 60 {
                row_height()
            } else {
                0
            };
            if let Some(edge) = v.border_edge(local, g.size, title).filter(|_| !v.folded()) {
                return Some(Control::Resize(i, edge));
            }
            if title > 0
                && g.size.h > 0
                && (0..width).contains(&local.x)
                && (-row_height()..0).contains(&local.y)
            {
                return v
                    .bar(i, false)
                    .into_iter()
                    .find(|tile| tile.rect.contains(p))
                    .map(|tile| tile.action);
            }
            if !v.folded()
                && v.window
                    .surface_under((p - v.origin).to_f64(), WindowSurfaceType::ALL)
                    .is_some()
            {
                return None;
            }
        }
        panel.map(action)
    }
    fn launch_settings(&self, action: Control) {
        let windows = self.shell.network_windows.clone();
        let socket = self.shell.socket.clone();
        std::thread::spawn(move || {
            let mut command = match action {
                Control::ImeSettings => {
                    let mut cmd = std::process::Command::new("/usr/lib/mozc/mozc_tool");
                    cmd.arg("--mode=config_dialog");
                    cmd
                }
                Control::Help => std::process::Command::new("/usr/bin/laterstep-help"),
                Control::WifiConnections | Control::WiredConnections => {
                    let mut cmd = std::process::Command::new("/usr/bin/python3");
                    cmd.args([
                        "-I",
                        "-c",
                        concat!(
                            include_str!("settings_i18n.py"),
                            "\n",
                            include_str!("settings_window.py"),
                            "\n",
                            include_str!("network.py")
                        ),
                        if action == Control::WifiConnections {
                            "wifi"
                        } else {
                            "wired"
                        },
                    ])
                    .env("LATERSTEP_MESSAGES", crate::i18n::settings_catalog());
                    if cfg!(feature = "smoke-test") || cfg!(test) {
                        cmd.env("LATERSTEP_NETWORK_READ_ONLY", "1");
                    }
                    cmd
                }
                Control::NetworkSettings => std::process::Command::new("nm-connection-editor"),
                Control::BluetoothSettings => match devices::manager() {
                    Ok(command) => command,
                    Err(e) => {
                        eprintln!("blueman-manager: {e}");
                        return;
                    }
                },
                _ => return,
            };
            let vars = appearance::get().vars().filter(|(key, _)| {
                action != Control::BluetoothSettings || *key != "XDG_CONFIG_HOME"
            });
            command
                .env_remove("WAYLAND_SOCKET")
                .env("WAYLAND_DISPLAY", socket)
                .envs(vars)
                .env("GDK_BACKEND", "wayland");
            let result = if matches!(action, Control::WifiConnections | Control::WiredConnections) {
                // Register only the child we launched before accepting its undecorated surface.
                let mut pids = windows.lock().unwrap();
                command.spawn().and_then(|mut child| {
                    pids.insert(child.id());
                    drop(pids);
                    let result = child.wait();
                    windows.lock().unwrap().remove(&child.id());
                    result
                })
            } else {
                command.status()
            };
            if let Err(err) = result {
                eprintln!("{:?}: {err}", command.get_program());
            }
        });
    }
    pub fn ask_reboot(&mut self, reply: crate::reboot::Reply) {
        if !self.power.direct
            || self.lock.active
            || self.lock.requested
            || self.lock.sleeping
            || self.cast.paused
            || self.cast.asking()
            || self.shell.menu.is_some()
            || self.drag.is_some()
            || self.shell.gesture.is_some()
            || self.placement.editing
            || self.power.timeout().is_some()
            || self.power.failed.is_some()
            || self.lock.failed
        {
            return;
        }
        let pointer = self
            .seat
            .get_pointer()
            .unwrap()
            .current_location()
            .to_i32_floor();
        let Some(area) = self
            .areas
            .iter()
            .find(|area| area.contains(pointer))
            .or(self.areas.first())
        else {
            return;
        };
        let width = scaled_menu_width(448, area.size.w);
        let h = row_height();
        let mut top = (area.size.h - 4 * h).max(0) / 2;
        // Keep the confirmation clear of the click that opened it.
        if (top + 2 * h..top + 5 * h).contains(&pointer.y) {
            top = 0;
        }
        self.shell.menu = Some((area.loc.x + (area.size.w - width) / 2, top).into());
        self.shell.center = Some(CenterPage::Confirm(power::Action::Reboot));
        self.shell.reboot_reply = Some(reply);
        self.dirty = true;
    }
    pub fn withdraw_reboot(&mut self) {
        if self.shell.reboot_reply.is_some() {
            self.shell.dismiss_menu();
            self.dirty = true;
        }
    }
    fn launch_app_id(&mut self, id: &str, p: Pos) -> bool {
        if id == "com.nextcloud.desktopclient.nextcloud" {
            if let Some(item) = self.shell.tray.nextcloud() {
                self.shell.tray.open(item, true, p);
                return true;
            }
        }
        if !pins::try_launch(id, &self.shell.socket, self.x11.display.as_ref()) {
            self.local_notice("アプリケーション", "アプリを起動できませんでした");
            return false;
        }
        true
    }
    fn launch_from_launcher(&mut self, id: &str, p: Pos) {
        if self.launch_app_id(id, p) {
            self.shell
                .discovery
                .used(id, appearance::desktop().remember_apps);
        }
    }
    pub fn activate(&mut self, c: Control, p: Pos, time: u32) {
        // Includes keyboard navigation, classic menus and nested actions
        // (e.g. Pin -> Raise). Never dispatch an unreviewed desktop action.
        #[cfg(feature = "remote-preview")]
        if let Some(area) = self.cast.desktop {
            if !self.remote_allowed(c, area) {
                return;
            }
        }
        if c == Control::RefreshApps {
            self.shell.request_reload();
            return;
        }
        let classic = self.preferences.current.classic_menu;
        let category_page = if self.shell.group.is_none() {
            self.shell.app_page.unwrap_or_default()
        } else {
            self.shell.nav.category_page
        };
        let main = matches!(self.shell.center, Some(CenterPage::Main));
        if main && c == Control::PowerMenu {
            self.shell.nav.power_open = !self.shell.nav.power_open;
            self.shell.hover = None;
            self.dirty = true;
            return;
        }
        let detail = if main
            || (matches!(c, Control::PinWindows(_))
                && self
                    .shell
                    .pin_menu
                    .as_ref()
                    .is_some_and(|menu| menu.page.is_none()))
        {
            Some(p)
        } else {
            self.shell.nav.detail_anchor
        };
        let section = self.shell.nav.section;
        let mut parents = std::mem::take(&mut self.shell.nav.parents);
        // A click in an earlier column replaces all descendants.
        if classic
            && parents.first() == Some(&Control::Menu)
            && (self.shell.app_page.is_some()
                || matches!(self.shell.nav.page, Some(Control::Spaces | Control::More))
                || matches!(self.shell.center, Some(CenterPage::Power)) && parents.len() == 1)
            && matches!(
                c,
                Control::Menu
                    | Control::Categories
                    | Control::Group(_)
                    | Control::More
                    | Control::Spaces
                    | Control::PowerMenu
                    | Control::Center
            )
        {
            parents.truncate(usize::from(c != Control::Menu));
            if matches!(c, Control::Group(_)) {
                parents.push(Control::Categories);
            }
        } else if parents.last() == Some(&c) {
            parents.pop();
        } else if let Some(parent) = self.menu_parent(c) {
            parents.push(parent);
        }
        self.shell.nav.selected = None;
        self.shell.hover = None;
        self.dispatch_menu(c, p, time);
        if self.shell.menu.is_some() {
            if matches!(
                self.shell.center,
                Some(
                    CenterPage::Network
                        | CenterPage::Bluetooth { .. }
                        | CenterPage::Profiles
                        | CenterPage::Devices
                        | CenterPage::Volume
                        | CenterPage::Ime
                        | CenterPage::Notices(_)
                )
            ) || self
                .shell
                .pin_menu
                .as_ref()
                .is_some_and(|menu| menu.page.is_some())
            {
                self.shell.nav.detail_anchor = detail;
            }
            self.shell.nav.parents = parents;
            if classic {
                self.shell.nav.category_page = category_page;
                if c == Control::Categories {
                    self.shell.app_page = Some(category_page);
                }
            }
            if !matches!(c, Control::SelectSection(_)) {
                self.shell.nav.section = section;
            }
        }
    }
    fn dispatch_menu(&mut self, c: Control, p: Pos, time: u32) {
        use workspace::Action;
        if matches!(
            c,
            Control::TrayNext | Control::TrayBack | Control::TraySub(_)
        ) {
            self.shell.tray.navigate(c);
            self.dirty = true;
            return;
        }
        if matches!(self.shell.center, Some(CenterPage::Main)) {
            match c {
                Control::SelectSection(tab) => {
                    self.shell.nav.power_open = false;
                    self.shell.nav.section = tab;
                    self.shell.nav.offset = 0;
                    self.dirty = true;
                    return;
                }
                Control::RetryDevices => {
                    self.shell.devices.request(devices::Action::Refresh);
                    return;
                }
                Control::ToggleMode => {
                    if self.preferences.open {
                        self.activate(Control::Preferences, p, time);
                        return;
                    }
                    let dark = !self.preferences.design.style.dark;
                    if preferences::save_mode(dark).is_ok() {
                        appearance::update_mode(dark);
                        self.preferences.design.style.dark = dark;
                        self.shell.clear_style();
                        self.backdrop = None;
                    } else {
                        self.local_notice("外観", "設定を保存できませんでした。");
                    }
                    self.dirty = true;
                    return;
                }
                Control::Readout | Control::Adjust(_) => return,
                _ => (),
            }
        }
        if c == Control::Readout && (self.shell.nav.page.is_some() || self.shell.center.is_none()) {
            return;
        }
        let anchor = self.shell.menu.unwrap_or(p);
        let was_list = self.shell.app_page.is_some();
        let page = self.shell.center;
        let inline_power = self.shell.nav.power_open && matches!(page, Some(CenterPage::Main));
        let reboot_reply = self.shell.reboot_reply.take();
        let pending = self.shell.pin_menu.take();
        let target = self.shell.window_target.take();
        let copy = self.shell.media.copy.take();
        self.shell.dismiss_menu();
        self.dirty = true;
        match c {
            Control::RefreshApps
            | Control::Adjust(_)
            | Control::SelectSection(_)
            | Control::ToggleMode
            | Control::RetryDevices => (),
            Control::Spaces
            | Control::More
            | Control::SystemMenu
            | Control::ThisMonth
            | Control::Month(_)
            | Control::Status(status::Item::Clock) => {
                self.shell.menu = Some(anchor);
                self.shell.nav.page = Some(match c {
                    Control::ThisMonth | Control::Status(_) => Control::Month(0),
                    Control::Month(n) => Control::Month(n.clamp(-1200, 1200)),
                    _ => c,
                });
            }
            Control::SearchApps => self.toggle_launcher(),
            Control::Terminal => {
                if let Some(id) = [
                    "org.gnome.Ptyxis",
                    "org.gnome.Console",
                    "org.gnome.Terminal",
                    "xfce4-terminal",
                    "org.kde.konsole",
                    "xterm",
                ]
                .into_iter()
                .find(|id| pins::desktop(id).is_some())
                {
                    self.launch_app_id(id, p);
                } else {
                    self.local_notice("アプリケーション", "ターミナルが見つかりません");
                }
            }
            Control::Center => {
                self.shell.menu = Some(anchor);
                self.shell.center = Some(CenterPage::Main);
                self.shell.devices.request(devices::Action::Refresh);
            }
            Control::PowerMenu => {
                self.shell.center = Some(CenterPage::Power);
                self.shell.menu = Some(anchor);
            }
            Control::AskPower(a) => {
                if (inline_power || matches!(page, Some(CenterPage::Power)))
                    && (self.power.direct || self.preview_power() || a == power::Action::Logout)
                {
                    self.shell.center = Some(CenterPage::Confirm(a));
                    self.shell.menu = Some(p);
                }
            }
            Control::ConfirmPower(a) => {
                if !self.preview_power()
                    && matches!(page,Some(CenterPage::Confirm(expected)) if expected==a)
                {
                    if self.power.request(a) && a == power::Action::Reboot {
                        self.power.reboot_reply = reboot_reply;
                    }
                }
            }
            Control::Preferences | Control::Updates => {
                let about = c == Control::Updates;
                if about {
                    self.shell.status.inbox.read_update();
                }
                let was_open = self.preferences.open;
                self.preferences.open_page(&self.shell.socket, about);
                if was_open {
                    let existing = self
                        .running()
                        .into_iter()
                        .find(|(_, _, v)| v.app_id() == pins::CENTER)
                        .map(|(n, i, _)| Control::Raise(n, i));
                    if let Some(c) = existing {
                        self.activate(c, p, time);
                    }
                }
            }
            Control::PinCenter => {
                if !self.shell.pins.0[pins::GLOBAL]
                    .iter()
                    .any(|id| id == pins::CENTER)
                {
                    self.toggle_pin(pins::GLOBAL, pins::CENTER);
                }
            }
            Control::Help
            | Control::ImeSettings
            | Control::WifiConnections
            | Control::WiredConnections
            | Control::NetworkSettings
            | Control::BluetoothSettings => self.launch_settings(c),
            Control::AskBluetoothOff => {
                self.shell.menu = Some(p);
                self.shell.center = Some(CenterPage::BluetoothOff {
                    quick: matches!(page, Some(CenterPage::Bluetooth { .. })),
                });
            }
            Control::Status(status::Item::Network) => {
                self.shell.menu = Some(anchor);
                self.shell.center = Some(CenterPage::Network);
            }
            Control::Status(status::Item::Bluetooth) => {
                self.shell.menu = Some(anchor);
                self.shell.center = Some(CenterPage::Bluetooth {
                    manager: devices::manager_available(),
                    requested: false,
                });
            }
            Control::Device(devices::Action::Bluetooth(on))
                if matches!(
                    (on, page),
                    (true, Some(CenterPage::Bluetooth { .. }))
                        | (false, Some(CenterPage::BluetoothOff { quick: true }))
                ) =>
            {
                self.shell.menu = Some(anchor);
                self.shell.center = Some(CenterPage::Bluetooth {
                    manager: devices::manager_available(),
                    requested: true,
                });
                self.shell.devices.request(devices::Action::Bluetooth(on));
            }
            Control::Status(status::Item::Notifications) | Control::Notice(_) => {
                if !self.lock.active && !self.cast.active && !self.cast.asking() {
                    let selected = if let Some(CenterPage::Notices(id)) = page {
                        id
                    } else {
                        0
                    };
                    let action = if let Control::Notice(a) = c {
                        a
                    } else {
                        notifications::Action::Open(0)
                    };
                    let id = self.shell.status.inbox.act(action, selected);
                    if matches!(action, notifications::Action::Invoke(..)) {
                        return;
                    }
                    self.shell.menu = Some(anchor);
                    self.shell.center = Some(CenterPage::Notices(id));
                }
            }
            Control::Status(status::Item::Battery) => {
                if self.shell.status.open_profiles() {
                    self.shell.menu = Some(anchor);
                    self.shell.center = Some(CenterPage::Profiles);
                }
            }
            Control::SetProfile(mode) => {
                if matches!(page, Some(CenterPage::Profiles)) && !self.lock.active {
                    self.shell.status.set_profile(mode);
                    self.shell.menu = Some(anchor);
                    self.shell.center = Some(CenterPage::Profiles);
                }
            }
            Control::Status(status::Item::Volume)
            | Control::EditVolume
            | Control::Devices
            | Control::Device(_)
            | Control::Launcher(_)
            | Control::Readout => {
                self.shell.menu = Some(anchor);
                self.shell.center = Some(
                    if matches!(page, Some(CenterPage::Volume))
                        || (c == Control::EditVolume && matches!(page, Some(CenterPage::Main)))
                        || c == Control::Status(status::Item::Volume)
                    {
                        CenterPage::Volume
                    } else {
                        CenterPage::Devices
                    },
                );
                match c {
                    Control::EditVolume => self.shell.volume_input = Some(String::new()),
                    Control::Status(status::Item::Volume) => {
                        self.shell.devices.request(devices::Action::ReadVolume)
                    }
                    Control::Devices => self.shell.devices.request(devices::Action::Refresh),
                    Control::Device(devices::Action::Bluetooth(false))
                        if !matches!(page, Some(CenterPage::BluetoothOff { quick: false })) =>
                    {
                        ()
                    }
                    Control::Device(action) => self.shell.devices.request(action),
                    _ => (),
                }
            }
            Control::LockScreen => self.lock.requested = true,
            #[cfg(feature = "remote-session")]
            Control::RemoteHide => self.show_rdp_details(false),
            #[cfg(feature = "remote-session")]
            Control::RemoteGrant(_) => (), // Only a matching physical press and release can approve.
            Control::StopCast => self.stop_cast("control center"),
            Control::Media(id, op) => self.media_action(id, op, anchor, copy),
            Control::TrayFold => self
                .shell
                .tray
                .advance(self.track(Dock).length - self.status_height()),
            Control::Tray(id) | Control::TrayMenu(id) => {
                self.shell.tray.open(id, c == Control::Tray(id), p);
            }
            Control::TrayRun(id, i) => self.shell.tray.send(id, "run", i, p),
            Control::TrayNext | Control::TrayBack | Control::TraySub(_) => unreachable!(),
            Control::Status(status::Item::Tray) => (),
            Control::Status(status::Item::Ime) => self.shell.ime.select(None),
            Control::ImeMenu => {
                self.shell.menu = Some(anchor);
                self.shell.center = Some(CenterPage::Ime);
            }
            Control::SetIme(mode) => self.shell.ime.select(Some(mode)),

            Control::ManageDock => {
                if let Some(i) = self.shell.pins.0[pins::GLOBAL]
                    .iter()
                    .position(|id| id == pins::CENTER)
                {
                    self.dispatch_menu(Control::PinMenu(pins::GLOBAL, i), anchor, time);
                }
            }
            Control::GroupList(n, i) => {
                let entries = self.running();
                let Some((_, _, view)) = entries
                    .iter()
                    .find(|(ws, index, _)| (*ws, *index) == (n, i))
                else {
                    return;
                };
                let app = view.app_id();
                let windows = entries
                    .into_iter()
                    .filter(|(ws, _, v)| *ws == n && !v.desktop_hidden && v.app_id() == app)
                    .map(|(ws, i, v)| self.window_row(ws, i, v))
                    .collect();
                let id = pins::canonical(app);
                self.shell.pin_menu = Some(PinMenu {
                    group: true,
                    scope: self.workspace,
                    name: apps::caption(&id),
                    id,
                    windows,
                    page: Some(0),
                });
                self.shell.menu = Some(p);
            }
            Control::GroupPin(scope) => {
                let Some(menu) = pending.filter(|m| m.group && m.scope == self.workspace) else {
                    return;
                };
                if scope != pins::GLOBAL && scope != self.workspace {
                    return;
                }
                if self.shell.pins.0[scope].contains(&menu.id) {
                    self.edit_pin(scope, &menu.id, false);
                } else {
                    self.toggle_pin(scope, &menu.id);
                }
            }
            Control::PinMenu(scope, i) => {
                let id = self.shell.pins.0[scope][i].clone();
                let name = self
                    .options
                    .widget(scope, &id)
                    .map_or_else(|| apps::caption(&id), |w| w.kind.name().to_owned());
                let name = pin_options::external(&self.options.get(scope, &id).command)
                    .map_or(name, |(s, _)| s.to_owned());
                let name = if pins::drawer(&id) {
                    self.drawer_name(scope, &id)
                } else {
                    name
                };
                let matches = pins::window_matcher(&id);
                let windows = self
                    .running()
                    .into_iter()
                    .filter(|(_, _, v)| matches(&v.app_id()))
                    .map(|(n, i, v)| self.window_row(n, i, v))
                    .collect();
                drop(matches);
                self.shell.pin_menu = Some(PinMenu {
                    group: false,
                    scope,
                    id,
                    name,
                    windows,
                    page: None,
                });
                self.shell.menu = Some(p);
            }
            Control::FoldDock | Control::ExpandDock => {
                self.shell.drawer = None;
                self.shell.dock_folded = c == Control::FoldDock;
                self.reflow_maximized();
            }
            Control::PinBack
            | Control::UndoPin
            | Control::Unpin
            | Control::NewWindow
            | Control::AddLogin
            | Control::AddDockApp
            | Control::EditPin
            | Control::StopDockApp
            | Control::PinWindows(_)
            | Control::PickWindow(_) => {
                let Some(mut menu) = pending else { return };
                if (menu.scope != pins::GLOBAL && menu.scope != self.workspace)
                    || (menu.group && !matches!(c, Control::PinWindows(_) | Control::PickWindow(_)))
                    || (!menu.group && !self.shell.pins.0[menu.scope].contains(&menu.id))
                {
                    return;
                }
                match c {
                    Control::UndoPin => self.undo_pin(),
                    Control::Unpin => self.toggle_pin(menu.scope, &menu.id),
                    Control::EditPin => self.edit_pin(menu.scope, &menu.id, false),
                    Control::AddDockApp => self.edit_pin(
                        pins::GLOBAL,
                        &format!("org.laterstep.DockApp.{}", gio::glib::uuid_string_random()),
                        true,
                    ),
                    Control::StopDockApp => self.stop_dockapp(menu.scope, &menu.id),
                    Control::PinBack | Control::PinWindows(_) => {
                        menu.page = if let Control::PinWindows(n) = c {
                            Some(n)
                        } else {
                            None
                        };
                        self.shell.pin_menu = Some(menu);
                        self.shell.menu = Some(anchor);
                    }
                    Control::PickWindow(i) => {
                        if let Some((window, _)) = menu.windows.get(i) {
                            let target = self
                                .running()
                                .into_iter()
                                .find(|(_, _, v)| v.window == *window)
                                .map(|(n, i, _)| Control::Raise(n, i));
                            if let Some(t) = target {
                                self.activate(t, p, time);
                            }
                        }
                    }
                    Control::AddLogin => self.add_login_app(&menu.id),
                    Control::NewWindow if !menu.windows.is_empty() => {
                        if self.pin_override(menu.scope, &menu.id, time) {
                            return;
                        }
                        if menu.id == pins::EDITOR {
                            self.activate(Control::Editor, p, time);
                        } else {
                            pins::new_window(
                                &menu.id,
                                &self.shell.socket,
                                self.x11.display.as_ref(),
                            );
                        }
                    }
                    _ => {}
                }
            }
            Control::Clip => {
                self.shell.drawer = None;
                self.shell.folded[self.workspace] ^= true;
                self.reflow_maximized();
            }
            Control::Desktop => self.perform(Action::Desktop, time),
            Control::ClipMenu => {
                self.shell.menu = Some(p);
                self.shell.clip_menu = true;
            }
            Control::Switch(n) => self.perform(Action::Switch(n), time),
            Control::DrawerEmpty => {
                self.shell.drawer = None;
            }
            Control::DrawerPage => {
                if let Some(d) = &mut self.shell.drawer {
                    d.page += 1;
                }
            }
            Control::Page(scope) => {
                self.shell.drawer = None;
                self.shell.pages[scope] = self.shell.pages[scope].wrapping_add(1)
            }
            Control::Send(n) => self.perform(Action::Send(n), time),
            Control::Categories | Control::Group(_) => {
                self.shell.group = if let Control::Group(n) = c {
                    Some(n)
                } else {
                    None
                };
                self.shell.app_page = Some(0);
                self.shell.menu = Some(anchor);
            }
            Control::Applications(page) => {
                if !was_list {
                    self.shell.group = None;
                    self.shell.captions.borrow_mut().clear();
                    if let Some(entries) = self.shell.next_catalog.take() {
                        self.shell.catalog(entries);
                    }
                }
                self.shell.app_page = Some(page);
                self.shell.menu = Some(anchor);
            }
            Control::Pin(..) | Control::Launch(_) => {
                let id = match c {
                    Control::Pin(n, i) => &self.shell.pins.0[n][i],
                    Control::Launch(i) => &self.shell.apps[i].id,
                    _ => unreachable!(),
                };
                let owned = id.clone();
                let id = &owned;
                if let Control::Pin(scope, index) = c {
                    if pins::drawer(id) {
                        self.shell.drawer = (!self.drawer_open(scope, id)).then(|| drawer::Open {
                            scope,
                            id: id.clone(),
                            page: 0,
                            pending: None,
                        });
                        return;
                    }
                    let mut at = self.pin_grid(scope).position(index);
                    if let Some(owner) = self.shell.pins.cells(scope)[index].owner() {
                        at = self
                            .drawer_layout()
                            .into_iter()
                            .find(|(action, _)| *action == c)
                            .map(|(_, pos)| pos);
                        let settings = self.options.get(scope, &self.shell.pins.0[scope][owner]);
                        if pin_options::drawer_settings(&settings.command)
                            .is_none_or(|(close, _, _)| close)
                        {
                            self.shell.drawer = None;
                        }
                    }

                    if self
                        .options
                        .widget(scope, id)
                        .is_some_and(|w| w.kind == instruments::Instrument::Trash)
                    {
                        let mut cmd = std::process::Command::new("gio");
                        cmd.args(["open", "trash:///"])
                            .env_remove("WAYLAND_SOCKET")
                            .env("WAYLAND_DISPLAY", &self.shell.socket)
                            .envs(appearance::get().vars());
                        match cmd.spawn() {
                            Ok(mut child) => {
                                std::thread::spawn(move || {
                                    let _ = child.wait();
                                });
                            }
                            Err(_) => self.local_notice("ゴミ箱", "アプリを起動できませんでした"),
                        }
                        return;
                    }
                    if self
                        .options
                        .widget(scope, id)
                        .is_some_and(|w| w.kind == instruments::Instrument::Picker)
                        || matches!(
                            pin_options::external(&self.options.get(scope, id).command),
                            Some((_, true))
                        )
                    {
                        self.pin_override(scope, id, time);
                        if let Some(serial) = self.options.picker_serial(scope, id) {
                            self.picker = Some(picker::Picker::new(serial, p));
                            self.dirty = true;
                        }
                        return;
                    }
                    if self.options.running(scope, id) {
                        if let Some(at) = at {
                            self.options.click(scope, id, p - at, side());
                            self.dirty = true;
                        }
                        return;
                    }
                    if id != pins::CENTER && !self.options.get(scope, id).dockapp {
                        if let Some(target) = self.window_for_pin(id) {
                            self.activate(target, p, time);
                            return;
                        }
                    }
                    if self.pin_override(scope, id, time) {
                        return;
                    }
                }
                if id == pins::CENTER {
                    self.activate(Control::Center, p, time)
                } else if id == pins::EDITOR {
                    self.activate(Control::Editor, p, time)
                } else {
                    self.launch_app_id(id, p);
                }
            }
            Control::Cycle => self.perform(Action::Cycle, time),
            Control::Raise(n, i) => {
                // Sticky views can change the stack length during the switch.
                let stack_len = self.stack(n).len();
                if self.workspace != n {
                    self.perform(Action::Switch(n), time)
                }
                if self.workspace == n {
                    if i < stack_len {
                        self.views[i].shaded = false;
                        self.focus(i);
                    } else {
                        self.unminimize(n, i - stack_len);
                    }
                }
            }
            Control::Menu => {
                self.shell.icons.refresh();
                self.shell.menu = Some(anchor);
            }
            Control::Editor => {
                match std::process::Command::new("gnome-text-editor")
                    .arg("--standalone")
                    .env_remove("WAYLAND_SOCKET")
                    .env("WAYLAND_DISPLAY", &self.shell.socket)
                    .envs(appearance::get().vars())
                    .spawn()
                {
                    Ok(mut child) => {
                        std::thread::spawn(move || {
                            let _ = child.wait();
                        });
                    }
                    Err(err) => eprintln!("gnome-text-editor: {err}"),
                }
            }
            Control::Cancel | Control::Dismiss | Control::Hint => {}
            Control::WindowMenu(i) => self.window_menu(i, p),
            Control::Window(action) => {
                if let Some(s) = target {
                    self.window_action(&s, action)
                }
            }
            Control::Close(i) => self.views[i].close(),
            Control::Minimize(i) => self.minimize_window(&self.views[i].surface.clone()),
            Control::Maximize(i) => self.toggle_maximize(i),
            Control::Move(i) | Control::Resize(i, _) => {
                self.focus(i);
                if matches!(c, Control::Move(_)) {
                    let surface = self.views.last().unwrap().surface.clone();
                    if self.last_title.take().is_some_and(|(old, at, t)| {
                        old == surface
                            && time.wrapping_sub(t) <= self.preferences.input.double
                            && (p.x - at.x).abs() <= 4
                            && (p.y - at.y).abs() <= 4
                    }) {
                        if self.preferences.input.shade || self.views.last().unwrap().folded() {
                            self.window_action(&surface, WindowAction::Shade)
                        } else {
                            self.toggle_maximize(self.views.len() - 1);
                        }
                        return;
                    }
                    self.last_title = Some((surface, p, time));
                }
                if self.views.last().unwrap().saved.is_some() {
                    return;
                }
                let edge = if let Control::Resize(_, edge) = c {
                    Some(edge)
                } else {
                    None
                };
                self.drag = Some(self.views.last_mut().unwrap().begin_drag(LEFT, p, edge));
            }
        }
    }
    pub fn scene<R: smithay::backend::renderer::ImportAll + smithay::backend::renderer::ImportMem>(
        &mut self,
        renderer: &mut R,
        offset: Pos,
        scale: f64,
    ) -> Vec<scene::Element<R>>
    where
        R::TextureId: Send + Clone + 'static,
    {
        let mut result = vec![];
        if self.lock.active {
            if let Some(i) = self.areas.iter().position(|a| a.loc == offset) {
                let size = self.areas[i].size;
                let notice = self.lock.notice();
                let prompt = self.lock.fallback
                    && notice.is_none()
                    && self
                        .lock
                        .prompt_ready(&self.layout, &self.seat.get_keyboard().unwrap());
                // The ring occupies 60 logical pixels on either side of the centre.
                let top = size.h / 2 + 80;
                if notice.is_some() || (prompt && top + row_height() <= size.h) {
                    let width = scaled_menu_width(420, size.w);
                    let x = (size.w - width) / 2;
                    let density = scale.ceil() as i32;
                    let style = &self.preferences.design.style;
                    let (y, buffer) = if let Some(message) = notice {
                        let y = (size.h - row_height()) / 2;
                        let hint =
                            Tile::text_hint(x, y, width, crate::i18n::tr(message).to_owned(), true);
                        (y, hint.label.paint(density, None, style))
                    } else {
                        (top, paint::lock_prompt(width, density, style))
                    };
                    if let Ok(el) = MemoryRenderBufferRenderElement::from_buffer(
                        renderer,
                        Pos::from((x, y)).to_f64().to_physical(scale),
                        &buffer,
                        None,
                        None,
                        None,
                        Kind::Unspecified,
                    ) {
                        result.push(el.into());
                    }
                }
                if let Some(surface) = self
                    .lock
                    .surface(&self.layout[i].0)
                    .filter(|_| notice.is_none())
                {
                    result.extend(render_elements_from_surface_tree::<_, scene::Element<R>>(
                        renderer,
                        surface,
                        (0, 0),
                        scale,
                        1.,
                        Kind::Unspecified,
                    ));
                }
                self.preferences.background.append(
                    &self.preferences.design.lock_wall,
                    renderer,
                    self.areas[i],
                    scale,
                    &mut result,
                );
            }
            return result;
        }
        if let Some((pos, buffer)) = self
            .areas
            .iter()
            .find(|a| a.loc == offset)
            .and_then(|a| self.picker.as_ref()?.overlay(*a))
        {
            if let Ok(el) = MemoryRenderBufferRenderElement::from_buffer(
                renderer,
                (pos - offset).to_f64().to_physical(scale),
                &buffer,
                None,
                None,
                None,
                Kind::Cursor,
            ) {
                result.push(el.into());
            }
        }
        if let Some(d) = &mut self.drag {
            if let Some(panel) = d.selector.panel.filter(|r| {
                self.areas
                    .iter()
                    .any(|a| a.loc == offset && a.contains_rect(*r))
            }) {
                if let Some(col) = snap::Selector::column(panel, d.last_pointer) {
                    let factor = scale.ceil() as i32;
                    let image = &mut d.selector.image;
                    if image
                        .as_ref()
                        .is_none_or(|(prev, f, _)| *prev != col || *f != factor)
                    {
                        *image = Some((
                            col,
                            factor,
                            paint::column_panel(
                                panel.size,
                                col,
                                factor,
                                &self.preferences.design.style,
                            ),
                        ));
                    }
                    if let Ok(el) = MemoryRenderBufferRenderElement::from_buffer(
                        renderer,
                        (panel.loc - offset).to_f64().to_physical(scale),
                        &image.as_ref().unwrap().2,
                        None,
                        None,
                        None,
                        Kind::Unspecified,
                    ) {
                        result.push(el.into());
                    }
                }
            }
        }
        if let Some((r, title)) = self.drag.as_ref().and_then(|d| d.preview) {
            scene::outline(
                &mut result,
                &mut scene::Border::default(),
                r.loc - offset,
                r.size,
                title,
                scale,
                [1., 0.79, 0.28, 1.],
            );
        }
        if let Some(icon) = self.files.icon.as_ref().filter(|s| s.alive()) {
            let p = self
                .seat
                .get_pointer()
                .unwrap()
                .current_location()
                .to_i32_round()
                - offset;
            result.extend(render_elements_from_surface_tree::<_, scene::Element<R>>(
                renderer,
                icon,
                (p + Pos::from((10, 10))).to_physical_precise_round(scale),
                scale,
                1.,
                Kind::Unspecified,
            ));
        }
        self.shell.panels = self.panels();
        let cache = &mut self.shell.cache[scale.ceil() as usize - 1];
        let mut old = std::mem::take(cache);
        let tray = &self.shell.tray;
        let icons = &mut self.shell.icons;
        let pins = &self.shell.pins;
        let options = &self.options;
        let style = &self.preferences.design.style;
        let output = self.areas.iter().find(|area| area.loc == offset);
        let mut draw = |tiles: &[Tile], renderer: &mut R, result: &mut Vec<scene::Element<R>>| {
            for tile in tiles {
                if tile.in_menu && output.is_some_and(|a| !a.overlaps(tile.rect)) {
                    continue;
                }
                let buffer = cache
                    .entry((tile.action, tile.label.clone()))
                    .or_insert_with_key(|k| {
                        old.remove(k).unwrap_or_else(|| {
                            let factor = scale.ceil() as i32;
                            let custom = if let Control::Pin(scope, i) = k.0 {
                                options.image(scope, &pins.0[scope][i])
                            } else {
                                None
                            };
                            if let Some(img) = custom {
                                let mut face = k.1.clone();
                                face.custom = true;
                                if matches!(face.instrument, Some(instruments::Face::Drawer(_))) {
                                    face.instrument = None;
                                }
                                return face.paint(factor, Some(img), style);
                            }
                            let icon =
                                k.1.image_key(factor)
                                    .and_then(|(id, size)| icons.get(id, size));
                            k.1.paint(factor, icon.or_else(|| tray.image(k.0)), style)
                        })
                    });
                if let Ok(el) = MemoryRenderBufferRenderElement::from_buffer(
                    renderer,
                    (tile.rect.loc - offset).to_f64().to_physical(scale),
                    buffer,
                    None,
                    None,
                    None,
                    Kind::Unspecified,
                ) {
                    result.push(el.into())
                }
            }
        };
        let split = self.shell.panels.partition_point(|t| !t.behind);
        let (front, back) = self.shell.panels.split_at(split);
        draw(front, renderer, &mut result);
        let count = self.views.len();
        for layer in (0..=3).rev() {
            for (i, v) in self
                .views
                .iter_mut()
                .enumerate()
                .rev()
                .filter(|(i, v)| v.layer(*i + 1 == count) == layer)
            {
                if v.folded() {
                    draw(&v.bar(i, i + 1 == count), renderer, &mut result);
                    continue;
                }
                for (popup, loc) in PopupManager::popups_for_surface(&v.surface) {
                    let origin =
                        v.origin + v.window.geometry().loc + loc - popup.geometry().loc - offset;
                    result.extend(render_elements_from_surface_tree::<_, scene::Element<R>>(
                        renderer,
                        popup.wl_surface(),
                        origin.to_physical_precise_round(scale),
                        scale,
                        1.,
                        Kind::Unspecified,
                    ));
                }
                let active = i + 1 == count;
                let bar = v.bar(i, active);
                draw(&bar, renderer, &mut result);
                let title = if bar.is_empty() { 0 } else { row_height() };
                scene::window(
                    v,
                    scene::frame_color(style.dark, active),
                    title,
                    renderer,
                    &mut result,
                    scale,
                    offset,
                );
            }
        }
        draw(back, renderer, &mut result);
        if let Some(area) = self.areas.iter().find(|area| area.loc == offset) {
            let cache = &mut self.preferences.background;
            cache.retain_outputs(&self.areas, &self.layout);
            cache.append(
                self.preferences.design.wall(self.workspace),
                renderer,
                *area,
                scale,
                &mut result,
            );
        }
        result
    }
}

use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode as Decoration;
use smithay::wayland::shell::xdg::decoration::XdgDecorationHandler;
smithay::delegate_xdg_decoration!(App);

impl View {
    pub(crate) fn decorated(&self) -> bool {
        use crate::headerbar::Mode;
        if self.fullscreen() {
            return false;
        }
        if let Some(x) = self.window.x11_surface() {
            return !x.is_override_redirect() && !x.is_decorated();
        }
        let negotiated = self.top().current_state().decoration_mode == Some(Decoration::ServerSide);
        matches!(
            Mode::resolve(negotiated || self.settings_bar, self.hybrid_bar),
            Mode::Ssd | Mode::Hybrid
        )
    }
}
impl XdgDecorationHandler for App {
    fn new_decoration(&mut self, top: ToplevelSurface) {
        top.with_pending_state(|s| s.decoration_mode = Some(Decoration::ServerSide));
        top.send_configure();
    }
    fn request_mode(&mut self, top: ToplevelSurface, mode: Decoration) {
        top.with_pending_state(|s| s.decoration_mode = Some(mode));
        top.send_pending_configure();
    }
    fn unset_mode(&mut self, top: ToplevelSurface) {
        self.request_mode(top, Decoration::ServerSide);
    }
}

pub struct IconDrag {
    launcher: bool,
    action: Control,
    window: Option<Window>,
    start: Pos,
    pos: Pos,
    moved: bool,
    icon: (String, usize),
    grouped: bool,
    caption: String,
}
fn pin_rows(room: i32, count: usize) -> usize {
    let overflow = count as i32 * side() > room;
    ((room - if overflow { row_height() } else { 0 }) / side()).max(1) as usize
}
impl IconDrag {
    fn login_source(&self) -> bool {
        matches!(self.action, Control::Launch(_) | Control::Pin(..)) && self.icon.0 != pins::CENTER
    }
    pub fn dragging_menu(&self) -> bool {
        self.moved && matches!(self.action, Control::Launch(_))
    }
    fn targets_dock(&self) -> bool {
        self.moved
            && (self.launcher
                || self.can_pin_to(pins::GLOBAL)
                || matches!(self.action, Control::Pin(pins::GLOBAL, _)))
    }
    fn can_pin_to(&self, scope: usize) -> bool {
        self.moved
            && match self.action {
                Control::Raise(..) => true,
                Control::Pin(source, _) => source != scope,
                _ => false,
            }
    }

    pub fn update(&mut self, p: Pos) {
        self.pos = p;
        let d = p - self.start;
        self.moved |= d.x.abs().max(d.y.abs()) >= 6;
    }
}
fn compatible(a: Control, b: Control) -> bool {
    match (a, b) {
        (Control::Pin(n, _), Control::Pin(m, _)) => n == m,
        (Control::Raise(..), Control::Raise(..)) => true,
        _ => false,
    }
}
// The first member anchors the icon. The click target can change independently.
struct RunningSlot {
    first: usize,
    more: Vec<usize>,
    target: usize,
    active: bool,
}

impl RunningSlot {
    fn select(&mut self, mut state: impl FnMut(usize) -> (bool, bool)) {
        self.active = false;
        let mut previous = *self.more.last().unwrap_or(&self.first);
        let mut restore = None;
        let mut cycle = self.first;
        for index in std::iter::once(self.first).chain(self.more.iter().copied()) {
            let (minimized, active) = state(index);
            if minimized {
                restore = Some(index);
            }
            if active {
                self.active = true;
                cycle = previous;
            }
            previous = index;
        }
        self.target = restore.unwrap_or(cycle);
    }
}

fn group_slots(
    count: usize,
    mut key: impl FnMut(usize) -> Option<(usize, String)>,
) -> Vec<RunningSlot> {
    let mut slots: Vec<RunningSlot> = Vec::with_capacity(count);
    let mut groups = HashMap::<_, usize>::new();
    for i in 0..count {
        if let Some(k) = key(i).filter(|(_, id)| !id.trim().is_empty()) {
            let index = *groups.entry(k).or_insert(slots.len());
            if let Some(slot) = slots.get_mut(index) {
                slot.more.push(i);
                continue;
            }
        }
        slots.push(RunningSlot {
            first: i,
            target: i,
            active: false,
            more: Vec::new(),
        });
    }
    slots
}

impl App {
    pub(crate) fn stack(&self, n: usize) -> &[View] {
        if n == self.workspace {
            &self.views
        } else {
            &self.parked[n]
        }
    }
    pub(crate) fn window_for_pin(&self, id: &str) -> Option<Control> {
        let matches = pins::window_matcher(id);
        let candidate = |v: &View| v.managed() && matches(&v.app_id());
        let count = workspace::count();
        let scopes = (0..count).map(|offset| (self.workspace + offset) % count);
        // Keep minimized windows first, including those on other workspaces.
        for n in scopes.clone() {
            if let Some(i) = self.minimized[n].iter().rposition(&candidate) {
                return Some(Control::Raise(n, self.stack(n).len() + i));
            }
        }
        // Stacks are in focus order. Icon order can be rearranged independently.
        for n in scopes {
            if let Some(i) = self.stack(n).iter().rposition(&candidate) {
                return Some(Control::Raise(n, i));
            }
        }
        None
    }
    fn window_row(&self, n: usize, i: usize, v: &View) -> (Window, String) {
        let state = if i >= self.stack(n).len() { "− " } else { "" };
        (
            v.window.clone(),
            format!("{state}{}  ·  {}", n + 1, v.title()),
        )
    }
    fn running(&self) -> Vec<(usize, usize, &View)> {
        let mut entries = Vec::new();
        for n in 0..workspace::count() {
            let stack = self.stack(n);
            entries.extend(
                self.minimized[n]
                    .iter()
                    .enumerate()
                    .rev()
                    .map(|(i, v)| (n, i + stack.len(), v)),
            );
            entries.extend(stack.iter().enumerate().rev().map(|(i, v)| (n, i, v)));
        }
        entries.retain(|(_, _, v)| v.managed());
        if !self.shell.order.is_empty() {
            entries.sort_by_key(|(_, _, v)| {
                self.shell
                    .order
                    .iter()
                    .position(|w| w == &v.window)
                    .unwrap_or(usize::MAX)
            });
        }
        entries
    }
    fn running_slots(&self, entries: &[(usize, usize, &View)]) -> Vec<RunningSlot> {
        let mut slots = group_slots(entries.len(), |index| {
            let (n, _, v) = entries[index];
            (self.preferences.current.group_minimized && !v.desktop_hidden).then(|| (n, v.app_id()))
        });
        for slot in &mut slots {
            slot.select(|index| {
                let (n, i, _) = entries[index];
                (
                    i >= self.stack(n).len(),
                    n == self.workspace && i + 1 == self.views.len(),
                )
            });
        }
        slots
    }

    pub fn register_window(&mut self) {
        let v = self.views.last().unwrap();
        if v.managed() {
            self.shell.order.push(v.window.clone());
            let count = self.shell.order.len();
            let visible = if self.preferences.current.group_minimized {
                self.running_slots(&self.running()).len()
            } else {
                count
            };
            self.shell.pages[RUNNING] =
                visible.saturating_sub(1) / capacity(self.track(Running).length, visible);
        }
    }
    pub fn prune_order(&mut self) {
        self.shell.order.retain(|w| w.alive());
    }
    pub fn begin_icon(&mut self, action: Control, p: Pos) -> bool {
        let session_item = (self.shell.launcher.is_some()
            || self.preferences.session_pid.is_some())
            && matches!(action, Control::Launch(_));
        if !session_item && !matches!(action, Control::Pin(..) | Control::Raise(..)) {
            return false;
        }
        let Some(tile) = self.panels().into_iter().find(|t| t.action == action) else {
            return false;
        };
        let window = self
            .running()
            .into_iter()
            .find(|(n, i, _)| Control::Raise(*n, *i) == action)
            .map(|(_, _, v)| v.window.clone());
        self.shell.gesture = Some(IconDrag {
            launcher: self.shell.launcher.is_some(),
            action,
            window,
            start: p,
            pos: p,
            moved: false,
            icon: tile
                .label
                .icon
                .unwrap_or_else(|| (tile.label.menu_icon.unwrap(), 0)),
            grouped: tile.label.group_count > 1,
            caption: tile.label.text,
        });
        self.dirty = true;
        true
    }
    pub fn drop_icon(&mut self, p: Pos, time: u32) {
        let mut d = self.shell.gesture.take().unwrap();
        d.update(p);
        self.dirty = true;
        if matches!(d.action, Control::Launch(_)) {
            if d.launcher && self.shell.launcher.is_some() {
                let launch = !d.moved && self.control(p) == Some(d.action);
                self.close_launcher(true);
                if launch {
                    self.launch_from_launcher(&d.icon.0, p);
                }
                if !d.moved {
                    return;
                }
            }
            if !d.moved {
                if self.control(p) == Some(d.action) {
                    self.activate(d.action, p, time);
                }
                return;
            }
            self.shell.dismiss_menu();
        }
        if d.moved
            && !d.launcher
            && d.login_source()
            && self.session_target(p)
            && self.control(p).is_none()
        {
            self.add_login_app(&d.icon.0);
            return;
        }
        if let Control::Pin(source, i) = d.action {
            if self.shell.pins.0[source].get(i) != Some(&d.icon.0) {
                return;
            }
            if let Some((dest, j, _)) = self.exchange_target(&d) {
                if pins::drawer(&self.shell.pins.0[dest][j]) {
                    self.store_pin(source, i, dest, j);
                } else {
                    self.exchange_pins(source, i, dest, j);
                }
                return;
            }
        }
        if let Some((n, slot)) = self.pin_target(&d) {
            let id = if d.window.is_some() {
                pins::canonical(d.icon.0)
            } else {
                d.icon.0
            };
            if !self.shell.pins.0[n].contains(&id)
                || matches!(d.action, Control::Pin(source,_) if source==n)
            {
                let grid = self.pin_grid(n);
                let cell = if grid.occupied(slot).is_none()
                    && !(n != pins::GLOBAL && self.shell.folded[n])
                {
                    grid.cell(slot)
                } else {
                    None
                };
                let before = self.reservations(&self.areas);
                let path = pins::path();
                if let Control::Pin(source, source_index) = d.action {
                    let previous = self.shell.pins.clone();
                    let mut reverse = Vec::new();
                    if source != n {
                        let moves = previous
                            .group(source, source_index)
                            .into_iter()
                            .map(|id| (source, n, id))
                            .collect::<Vec<_>>();
                        if self
                            .options
                            .transfer(&moves, || {
                                self.shell.pins.transfer(&path, source, n, &id, cell)
                            })
                            .is_err()
                        {
                            self.local_notice("個別設定", "ピンを移動できませんでした");
                            return;
                        }
                        reverse.extend(moves.into_iter().map(|(a, b, id)| (b, a, id)));
                        if pins::drawer(&id) {
                            self.shell.drawer = None;
                        }
                        self.shell.pages[source] = self.pin_grid(source).page;
                    } else if let Some(c) = cell {
                        if let Err(e) = self.shell.pins.place(&path, n, &id, c) {
                            eprintln!("Pin {id}: {e}");
                            return;
                        }
                    } else {
                        return;
                    }
                    self.shell.pin_undo = Some(PinUndo {
                        previous,
                        reverse,
                        workspace: (source != pins::GLOBAL || n != pins::GLOBAL)
                            .then_some(self.workspace),
                    });
                    self.shell.clear_style();
                } else {
                    let result = match cell {
                        Some(c) => self.shell.pins.place(&path, n, &id, c),
                        None => self.shell.pins.toggle(&path, n, &id),
                    };
                    if let Err(e) = result {
                        eprintln!("Pin {id}: {e}");
                        return;
                    }
                    self.shell.pin_undo = None;
                }
                if before != self.reservations(&self.areas) {
                    self.reflow_maximized();
                }
                if std::env::var_os("LATERSTEP_TRACE_MOVE").is_some() {
                    let target = if n == pins::GLOBAL { "Dock" } else { "Clip" };
                    println!(
                        "attach target={target} count={}",
                        self.shell.pins.0[n].len()
                    );
                }
            } else if matches!(d.action, Control::Pin(..)) {
                self.local_notice(
                    if n == pins::GLOBAL { "Dock" } else { "Clip" },
                    "同じアプリが登録済みのため、両方のピンを残しました",
                );
            }
            let entries = &self.shell.pins.0[n];
            if let Some(i) = entries.iter().position(|s| s == &id) {
                self.shell.pages[n] = self.pin_grid(n).page_of(i);
            }
            if n != pins::GLOBAL && self.shell.folded[n] {
                self.shell.folded[n] = false;
                self.reflow_maximized();
            }
            return;
        }
        let Some(dest) = self.control(p) else { return };
        if !compatible(d.action, dest) {
            return;
        }
        if !d.moved {
            if dest == d.action
                && d.window.as_ref().is_none_or(|w| {
                    self.running()
                        .iter()
                        .any(|(n, i, v)| Control::Raise(*n, *i) == dest && &v.window == w)
                })
            {
                self.activate(dest, p, time);
                if d.grouped && !self.lock.active {
                    // Focusing the restored window normally closes revealed panels.
                    self.reveal.shown = Some(Running);
                }
            }
            return;
        }
        if let (Control::Raise(..), Control::Raise(n, i)) = (d.action, dest) {
            let entries = self.running();
            let mut slots = self.running_slots(&entries);
            let Some(from) = slots
                .iter()
                .position(|s| Some(&entries[s.target].2.window) == d.window.as_ref())
            else {
                return;
            };
            let Some(to) = slots.iter().position(|s| {
                let (m, j, _) = entries[s.target];
                (m, j) == (n, i)
            }) else {
                return;
            };
            if from == to {
                return;
            }
            let item = slots.remove(from);
            slots.insert(to, item);
            self.shell.order = slots
                .into_iter()
                .flat_map(|s| std::iter::once(s.first).chain(s.more))
                .map(|index| entries[index].2.window.clone())
                .collect();
        }
    }
}

#[cfg(test)]
mod shell_tests {
    #[test]
    fn rim_excludes_shared_and_partial_seams() {
        let mut pins = vec![Tile::icon(
            Control::Pin(pins::GLOBAL, 0),
            "a".into(),
            0,
            String::new(),
            false,
        )];
        pins.push(Tile::new(
            side(),
            0,
            side(),
            String::new(),
            false,
            Control::Page(pins::GLOBAL),
        ));
        for (x, y, want) in [
            (0, 34, true),
            (5, 34, true),
            (6, 34, false),
            (67, 12, false),
            (67, 50, true),
            (61, 50, false),
            (62, 50, true),
        ] {
            assert_eq!(pins[0].outer_edge((x, y).into(), &pins), want);
        }
    }
    #[test]
    fn clip_corners_wrap_and_center_folds() {
        let mut tile = Tile::new(12, 12, side(), String::new(), false, Control::Clip);
        tile.label.clip = Some((1, false));
        assert_eq!(tile.action_at((72, 20).into(), 3), Control::Switch(0));
        assert_eq!(tile.action_at((20, 72).into(), 0), Control::Switch(3));
        assert_eq!(tile.action_at((45, 45).into(), 1), Control::Clip);
        assert_eq!(pin_rows(150, 2), 2);
        assert_eq!(pin_rows(150, 3), 1);
    }

    #[test]
    fn dock_drop_slots_follow_visible_rows_and_exclude_page_button() {
        let pins = [0, 1, 2].map(|r| pins::Cell::new(0, r));
        let make = |n, page| dock::Grid::new(400, 1, 170, &pins[..n], page);
        let empty = make(0, 0);
        assert_eq!(empty.snap((430, 40).into(), false), Some((400, 12).into()));
        assert_eq!(empty.snap((399, 40).into(), false), None);
        let one = make(1, 0);
        assert_eq!(one.snap((430, 40).into(), false), Some((400, 80).into()));
        assert_eq!(one.snap((430, 120).into(), false), Some((400, 80).into()));
        assert_eq!(one.snap((430, 150).into(), false), None);
        let full = make(3, 0);
        assert_eq!(full.free(), None);
        assert!(full.snap((430, 100).into(), false).is_some());
        assert_eq!(full.snap((430, 150).into(), false), None);
        assert_eq!(make(3, 1).free(), one.free());
    }

    #[test]
    fn grouped_icons_stay_in_the_first_slot_and_restore_one_at_a_time() {
        let keys = [
            Some((0, "a")),
            None,
            Some((0, "a")),
            Some((1, "a")),
            Some((0, "")),
            Some((0, "")),
            Some((0, "a")),
        ];
        let mut slots = group_slots(keys.len(), |i| keys[i].map(|(n, id)| (n, id.into())));
        assert_eq!(slots.len(), 5);
        let slot = &mut slots[0];
        assert_eq!(slot.first, 0);
        assert_eq!(slot.more, [2, 6]);
        for (remaining, active, target) in [
            (3, None, 6),
            (2, Some(6), 2),
            (1, Some(2), 0),
            (0, Some(0), 6),
            (0, Some(6), 2),
            (0, Some(2), 0),
        ] {
            slot.select(|i| ([0, 2, 6][..remaining].contains(&i), Some(i) == active));
            assert_eq!(slot.target, target);
            assert_eq!(slot.active, active.is_some());
        }
    }

    #[test]
    fn running_icons_leave_room_for_pins_and_paging() {
        assert_eq!(capacity(1280, 2), 18);
        assert_eq!(capacity(1280, 19), 17);
        assert_eq!(capacity(427, 8), 5);
    }

    use super::*;

    fn entries(id: &str) -> Vec<apps::Entry> {
        vec![apps::Entry {
            id: id.into(),
            name: id.into(),
            groups: 1,
            search: id.into(),
        }]
    }

    #[test]
    fn keep_launch_indices_until_menu_reopens() {
        let mut shell = Shell {
            menu: Some((120, 4).into()),
            app_page: Some(0),
            ..Default::default()
        };
        assert!(shell.catalog(entries("first")));
        assert!(!shell.catalog(entries("replacement")));
        assert_eq!(shell.apps[0].id, "first");
        shell.menu = None;
        shell.app_page = None;
        let update = shell.next_catalog.take().unwrap();
        assert!(!shell.catalog(update));
        assert_eq!(shell.apps[0].id, "replacement");
    }

    #[test]
    fn manual_refresh_only_replaces_the_requesting_menu() {
        let mut shell = Shell::default();
        shell.catalog(entries("first"));
        shell.menu = Some((55, 77).into());
        shell.app_page = Some(0);
        shell.request_reload();
        shell.receive_catalog(entries("second"), icons::Reload::Manual);
        assert_eq!(shell.apps[0].id, "second");
        shell.request_reload();
        shell.dismiss_menu();
        shell.menu = Some((120, 4).into());
        shell.app_page = Some(0);
        shell.receive_catalog(entries("third"), icons::Reload::Manual);
        assert_eq!(shell.apps[0].id, "second");
        assert_eq!(shell.next_catalog.unwrap()[0].id, "third");
    }

    #[test]
    fn invalidate_only_matching_scale_and_application() {
        let mut shell = Shell::default();
        for (i, cache) in shell.cache.iter_mut().enumerate() {
            for id in ["one", "two"] {
                let mut tile = Tile::new(0, 0, 298, id.into(), false, Control::Launch(0));
                tile.label.menu_icon = Some(id.into());
                let buffer = MemoryRenderBuffer::from_slice(
                    &[0; 4],
                    Fourcc::Argb8888,
                    (1, 1),
                    i as i32 + 1,
                    Transform::Normal,
                    None,
                );
                cache.insert((tile.action, tile.label), buffer);
            }
        }
        assert!(shell.invalidate_icon("one", 44));
        assert!(!shell.invalidate_icon("one", 44));
        assert_eq!(shell.cache.each_ref().map(|cache| cache.len()), [2, 1, 2]);
    }
}

#[cfg(feature = "smoke-test")]
impl App {
    pub fn check_minimized_groups(&mut self, time: u32) {
        use workspace::Action;
        let icons = |app: &App| {
            app.panels()
                .into_iter()
                .filter(|t| matches!(t.action, Control::Raise(..)))
                .collect::<Vec<_>>()
        };
        let click = |app: &mut App, p: Pos| {
            app.motion(p.to_f64(), time);
            app.button(p.to_f64(), LEFT, ButtonState::Pressed, time);
            app.button(p.to_f64(), LEFT, ButtonState::Released, time);
        };
        let mut settings = self.preferences.current;
        assert!(!settings.group_minimized);
        assert_eq!(self.views[0].app_id(), self.views[1].app_id());
        self.perform(Action::Minimize, time);
        self.perform(Action::Minimize, time);
        assert_eq!(icons(self).len(), 2);
        settings.group_minimized = true;
        self.apply_preferences(settings);
        let tiles = icons(self);
        assert_eq!(tiles.len(), 1);
        assert_eq!(tiles[0].label.group_count, 2);
        let p = tiles[0].rect.loc + Pos::from((side() / 2, side() / 2));
        let order = self.shell.order.clone();
        let open_group = |app: &mut App| {
            app.motion(p.to_f64(), time);
            app.button(p.to_f64(), RIGHT, ButtonState::Pressed, time);
            app.button(p.to_f64(), RIGHT, ButtonState::Released, time);
            let rows = app.menu_rows();
            assert_eq!(
                rows.iter()
                    .filter(|r| matches!(r.action, Control::PickWindow(_)))
                    .count(),
                2
            );
            assert!(rows
                .iter()
                .all(|r| app.areas.iter().any(|a| a.contains_rect(r.rect))));
            rows
        };
        let before = self.shell.pins.clone();
        let rows = open_group(self);
        assert!(rows
            .iter()
            .any(|r| r.action == Control::GroupPin(pins::GLOBAL)));
        self.menu_key(9, time);
        assert!(self.shell.menu.is_none());
        assert_eq!(self.shell.pins, before);
        open_group(self);
        self.activate(Control::GroupPin(pins::GLOBAL), p, time);
        let id = pins::canonical(self.minimized[0][0].app_id());
        self.reveal.all = true;
        self.toggle_pin(self.workspace, &id);
        for scope in [pins::GLOBAL, self.workspace] {
            let idx = self.shell.pins.0[scope]
                .iter()
                .position(|s| s == &id)
                .unwrap();
            self.shell.hover = Some(Control::Pin(scope, idx));
            let hint = self
                .panels()
                .into_iter()
                .find(|t| t.action == Control::Hint)
                .unwrap();
            assert_eq!(
                hint.label.text,
                format!(
                    "Test X11  ·  {} / {}",
                    crate::i18n::tr("起動"),
                    crate::i18n::tr("右クリックでメニュー")
                )
            );
            assert_eq!(hint.rect.size.h, row_height());
            assert_eq!(
                hint.rect.size.w,
                scaled_menu_width(300, self.areas[0].size.w - side() - 4)
            );
            assert!(self.areas.iter().any(|a| a.contains_rect(hint.rect)));
        }
        self.toggle_pin(self.workspace, &id);
        self.shell.hover = None;
        let rows = open_group(self);
        assert!(rows
            .iter()
            .any(|r| r.action == Control::GroupPin(pins::GLOBAL)
                && r.label.text
                    == crate::i18n::tr("{panel} の個別設定…").replace("{panel}", "Dock")));
        let row = rows
            .iter()
            .find(|r| r.action == Control::PickWindow(0))
            .unwrap();
        let selected = self.shell.pin_menu.as_ref().unwrap().windows[0].0.clone();
        click(self, row.rect.loc + Pos::from((12, row_height() / 2)));
        assert_eq!(self.views.last().unwrap().window, selected);
        self.perform(Action::Minimize, time);
        self.toggle_pin(pins::GLOBAL, &id);
        self.reveal.all = false;
        println!(
            "PASS group menu, pin registration, compact Dock and Clip hints and window selection"
        );
        click(self, p);
        assert_eq!(self.minimized[0].len(), 1);
        assert_eq!(self.views[0].window, order[1]);
        assert_eq!(self.reveal.shown, Some(Running));
        assert_eq!(icons(self)[0].rect, tiles[0].rect);
        assert_eq!(icons(self).len(), 1);
        assert_eq!(icons(self)[0].label.group_count, 2);
        click(self, p);
        assert_eq!(self.views.len(), 2);
        assert_eq!(self.views[1].window, order[0]);
        for next in [1, 0, 1, 0] {
            let grouped = icons(self);
            assert_eq!(grouped.len(), 1);
            assert_eq!(grouped[0].rect, tiles[0].rect);
            assert_eq!(grouped[0].label.group_count, 2);
            click(self, p);
            assert_eq!(self.views[1].window, order[next]);
        }
        assert_eq!(self.shell.order, order);
        self.perform(Action::Desktop, time);
        assert_eq!(icons(self).len(), 2);
        self.perform(Action::Desktop, time);
        self.perform(Action::Send(1), time);
        self.perform(Action::Minimize, time);
        self.perform(Action::Switch(1), time);
        self.perform(Action::Minimize, time);
        assert_eq!(icons(self).len(), 2);
        assert!(icons(self).iter().all(|t| t.label.group_count == 0));
        self.perform(Action::Restore, time);
        self.perform(Action::Send(0), time);
        self.perform(Action::Switch(0), time);
        self.perform(Action::Minimize, time);
        assert_eq!(icons(self).len(), 1);
        settings.group_minimized = false;
        self.apply_preferences(settings);
        assert_eq!(icons(self).len(), 2);
        assert_eq!(self.minimized[0].len(), 2);
        println!(
            "PASS persistent groups, restore and cycle, desktop, workspace boundaries and opt-out"
        );
    }

    pub fn check_login_drags(&mut self, time: u32) {
        let point = |app: &App, c: Control| {
            let r = app
                .panels()
                .into_iter()
                .find(|t| t.action == c)
                .unwrap_or_else(|| panic!("missing {c:?}"))
                .rect;
            (r.loc + Pos::from((r.size.w / 2, r.size.h / 2))).to_f64()
        };
        let to = Pos::from((self.shell.size.w / 2, self.shell.size.h / 2));
        assert!(self.session_target(to));
        let drag = |app: &mut App, c: Control| {
            let from = point(app, c);
            app.motion(from, time);
            app.button(from, LEFT, ButtonState::Pressed, time);
            assert!(app.shell.gesture.is_some());
            app.motion(to.to_f64(), time);
            app.button(to.to_f64(), LEFT, ButtonState::Released, time);
        };
        for (scope, id) in [(pins::GLOBAL, "probe-dock"), (self.workspace, "probe-clip")] {
            self.shell.pins.toggle(&pins::path(), scope, id).unwrap();
            let pin = Control::Pin(scope, self.shell.pins.0[scope].len() - 1);
            self.reveal.all = true;
            self.dirty = true;
            drag(self, pin);
            assert!(login_apps::enabled().iter().any(|s| s == id));
            login_apps::change("remove", id);
            self.reveal.all = true;
            self.dirty = true;
            let from = point(self, pin);
            self.motion(from, time);
            self.button(from, RIGHT, ButtonState::Pressed, time);
            self.button(from, RIGHT, ButtonState::Released, time);
            let item = point(self, Control::AddLogin);
            self.motion(item, time);
            self.button(item, LEFT, ButtonState::Pressed, time);
            self.button(item, LEFT, ButtonState::Released, time);
            assert!(login_apps::enabled().iter().any(|s| s == id));
            assert_eq!(point(self, pin), from);
            self.shell.pins.toggle(&pins::path(), scope, id).unwrap();
        }
        self.activate(Control::Group(0), (110, 40).into(), time);
        let n = self
            .shell
            .apps
            .iter()
            .position(|a| a.id == "probe-menu")
            .unwrap();
        drag(self, Control::Launch(n));
        assert!(login_apps::enabled().iter().any(|s| s == "probe-menu"));
        assert!(self.shell.menu.is_none());
        self.reset_reveal();
        println!("PASS autostart drag from Dock, Clip, app menu and both pin menus");
    }
    pub fn check_placement(&mut self, time: u32) {
        use placement::Edge::*;
        use smithay::backend::input::KeyState;
        let original = self.preferences.current;
        let saved = self.shell.pins.cells(pins::GLOBAL).to_vec();
        let area = self.areas[0];
        let w = self.shell.size.w;
        let h = area.size.h;
        let drag = |app: &mut App, from: Pos, to: Pos, cancel: bool| {
            app.motion(from.to_f64(), time);
            app.key(64u32.into(), KeyState::Pressed, time);
            app.button(from.to_f64(), LEFT, ButtonState::Pressed, time);
            assert!(app.placement.drag.is_some());
            app.motion(to.to_f64(), time);
            if cancel {
                for state in [KeyState::Pressed, KeyState::Released] {
                    app.key(9u32.into(), state, time);
                }
            }
            app.button(to.to_f64(), LEFT, ButtonState::Released, time);
            app.key(64u32.into(), KeyState::Released, time);
            assert!(app.placement.drag.is_none());
        };
        let plain = |app: &mut App, from: Pos, to: Pos, group: bool| {
            app.motion(from.to_f64(), time);
            assert_eq!(app.moving_cursor(), group, "cursor at {from:?}");
            app.button(from.to_f64(), LEFT, ButtonState::Pressed, time);
            assert_eq!(app.placement.drag.is_some(), group);
            app.motion(to.to_f64(), time);
            app.button(to.to_f64(), LEFT, ButtonState::Released, time);
        };
        for (panel, from, delta) in [
            (Dock, (w - 1, 34), (0, 40)),
            (Clip, (1, 34), (0, 40)),
            (Running, (34, h - 1), (40, 0)),
        ] {
            let start = Pos::from(from);
            plain(self, start, start + Pos::from(delta), true);
            assert_eq!(self.layout().get(panel).offset, 40);
            plain(self, start + Pos::from(delta), start, true);
            assert_eq!(self.layout(), original.layout);
        }
        let clip = Pos::from((1, 34));
        plain(self, clip, clip, true);
        assert!(self.shell.folded[self.workspace]);
        plain(self, clip, clip, true);
        assert!(!self.shell.folded[self.workspace]);
        self.reveal.all = true;
        plain(self, (w - 34, 34).into(), (102, 34).into(), false);
        assert_eq!(
            self.shell.pins.cells(self.workspace),
            [pins::Cell::new(1, 0)]
        );
        self.motion((67., 34.).into(), time);
        assert!(!self.moving_cursor());
        plain(self, (102, 34).into(), (34, 102).into(), false);
        assert_eq!(
            self.shell.pins.cells(self.workspace),
            [pins::Cell::new(0, 1)]
        );
        plain(self, (34, 102).into(), (102, 34).into(), false);
        assert_eq!(pins::Pins::load(&pins::path()).unwrap(), self.shell.pins);
        // A branch can be moved by its exposed edge without moving the pin inside it.
        plain(self, (135, 34).into(), (135, 74).into(), true);
        assert_eq!(self.layout().get(Clip).offset, 40);
        assert_eq!(
            self.control((102, 74).into()),
            Some(Control::Pin(self.workspace, 0))
        );
        plain(self, (135, 74).into(), (135, 34).into(), true);
        assert_eq!(self.panel_span(&self.areas, Clip), 2 * side());
        plain(self, clip, clip, true);
        assert_eq!(self.panel_span(&self.areas, Clip), side());
        plain(self, clip, clip, true);
        assert_eq!(self.panel_span(&self.areas, Clip), 2 * side());
        // Cross-panel drags move the pin. Return it before testing the Dock handle.
        plain(self, (102, 34).into(), (w - 34, 34).into(), false);
        assert!(self.shell.pins.0[self.workspace].is_empty());
        assert_eq!(self.shell.pins.cells(pins::GLOBAL), saved);
        println!("PASS outer drag, seam cursor, Clip click and two-dimensional grid");
        self.reset_reveal();
        let from = Pos::from((w - 34, 34));
        drag(self, from, (12, 160).into(), true);
        assert_eq!(self.preferences.current, original);
        drag(self, from, (12, 140).into(), false);
        assert_eq!(self.layout().at(Left), Dock);
        assert_eq!(self.layout().at(Right), Clip);
        assert_eq!(
            self.control((34, 140).into()),
            Some(Control::Pin(pins::GLOBAL, 0))
        );
        drag(self, (34, 140).into(), (34, 180).into(), false);
        assert_eq!(self.group_track(Dock).offset, 146);
        drag(self, (34, 180).into(), (132, h - 1).into(), false);
        assert_eq!(self.layout().at(Bottom), Dock);
        assert_eq!(self.layout().at(Left), Running);
        assert_eq!(self.shell.pins.cells(pins::GLOBAL), saved);
        let path = gio::glib::user_config_dir().join("laterstep/appearance.ini");
        let file = gio::glib::KeyFile::new();
        file.load_from_file(path, gio::glib::KeyFileFlags::NONE)
            .unwrap();
        assert_eq!(
            placement::Layout::parse(&file.string("Display", "Placement").unwrap()),
            Some(self.layout())
        );
        for dock in [Left, Right, Bottom] {
            for clip in [Left, Right, Bottom] {
                if clip == dock {
                    continue;
                }
                let mut settings = original;
                settings.layout.move_to(Dock, dock, 0);
                settings.layout.move_to(Clip, clip, 0);
                for (i, p) in settings.layout.places.iter_mut().enumerate() {
                    p.gap = 7 + i as i32 * 3;
                }
                self.apply_preferences(settings);
                self.reveal.all = true;
                let tiles = self.panels();
                for (i, t) in tiles
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| t.action.panel().is_some())
                {
                    assert!(
                        self.areas.iter().any(|a| a.contains_rect(t.rect)),
                        "{:?} {:?}",
                        t.action,
                        t.rect
                    );
                    assert!(
                        tiles[..i]
                            .iter()
                            .filter(|u| u.action.panel().is_some())
                            .all(|u| !u.rect.overlaps(t.rect)),
                        "{:?} {:?}",
                        t.action,
                        t.rect
                    );
                }
                for panel in placement::GROUPS {
                    let pos = self.group_track(panel).pos(0, 0) + Pos::from((34, 34));
                    assert_eq!(self.control(pos).and_then(Control::panel), Some(panel));
                }
                let center = Pos::from((side() / 2, side() / 2));
                let from = self.dock_target().position(0).unwrap() + center;
                let to = self.clip_track().pos(side(), 0) + center;
                plain(self, from, to, false);
                assert!(self.shell.pins.0[pins::GLOBAL].is_empty());
                assert_eq!(
                    self.shell.pins.cells(self.workspace),
                    [pins::Cell::new(0, 1)]
                );
                plain(self, to, from, false);
                assert!(self.shell.pins.0[self.workspace].is_empty());
                assert_eq!(self.shell.pins.cells(pins::GLOBAL), saved);
                self.toggle_pin(self.workspace, "exchange-test");
                let original = self.shell.pins.clone();
                let other = self.clip_target().position(0).unwrap() + center;
                plain(self, from, other, false);
                assert_eq!(self.shell.pins.0[pins::GLOBAL], ["exchange-test"]);
                self.undo_pin();
                assert_eq!(self.shell.pins, original);
                assert!(!self.can_undo_pin());
                self.toggle_pin(self.workspace, "exchange-test");
                self.reset_reveal();
            }
        }
        let mut settings = original;
        settings.layout.move_to(Dock, Left, 0);
        self.apply_preferences(settings);
        fit_icons(80, &self.areas);
        self.reveal.all = true;
        let path = pins::path();
        let ws = self.workspace;
        for (scope, id, col, row) in [
            (pins::GLOBAL, "a", 2, 2),
            (pins::GLOBAL, "b", 1, 1),
            (ws, "c", 1, 0),
            (ws, "d", 0, 1),
            (ws, "e", 0, 2),
        ] {
            self.shell
                .pins
                .place(&path, scope, id, pins::Cell::new(col, row))
                .unwrap();
        }
        let center = Pos::from((40, 40));
        let from = self.dock_target().position(1).unwrap() + center;
        let to = self.clip_track().pos(80, 1) + center;
        plain(self, from, to, false);
        assert!(!self.shell.pins.0[pins::GLOBAL].iter().any(|id| id == "a"));
        assert_eq!(self.shell.pins.0[ws].last().unwrap(), "a");
        plain(self, to, from - Pos::from((80, 0)), false);
        assert_eq!(self.shell.pins.0[pins::GLOBAL].last().unwrap(), "a");
        assert_eq!(self.shell.pins.0[ws], ["c", "d", "e"]);
        assert_eq!(pins::Pins::load(&path).unwrap(), self.shell.pins);
        self.shell
            .pins
            .place(&path, ws, "a", pins::Cell::new(1, 1))
            .unwrap();
        self.dirty = true;
        let saved = std::fs::read(&path).unwrap();
        let dock_pin = from - Pos::from((80, 0));
        // A duplicate in the reverse direction must also block an exchange.
        assert_eq!(
            self.exchange_conflict(pins::GLOBAL, 1, ws, 3),
            Some(pins::GLOBAL)
        );
        assert_eq!(
            self.exchange_conflict(ws, 3, pins::GLOBAL, 1),
            Some(pins::GLOBAL)
        );
        let other = self.dock_target().position(1).unwrap() + center;
        for (start, end) in [(other, to), (to, other)] {
            self.motion(start.to_f64(), time);
            self.button(start.to_f64(), LEFT, ButtonState::Pressed, time);
            self.motion(end.to_f64(), time);
            let reason = crate::i18n::tr("交換不可 · {panel} に同じアプリがあります")
                .replace("{panel}", "Dock");
            assert!(self
                .panels()
                .iter()
                .any(|t| t.action == Control::Hint && t.label.text == reason));
            self.button(end.to_f64(), LEFT, ButtonState::Released, time);
            assert_eq!(std::fs::read(&path).unwrap(), saved);
        }
        for (start, existing, scope) in [(dock_pin, to, ws), (to, dock_pin, pins::GLOBAL)] {
            let empty = self.pin_grid(scope).free().unwrap() + center;
            self.motion(start.to_f64(), time);
            self.button(start.to_f64(), LEFT, ButtonState::Pressed, time);
            self.motion(empty.to_f64(), time);
            let tiles = self.panels();
            let ghost = tiles
                .iter()
                .find(|t| t.action == Control::Hint && t.label.icon.is_some())
                .unwrap();
            assert!(ghost.rect.contains(existing));
            let reason = crate::i18n::tr("移動不可 · {panel} に登録済みです")
                .replace("{panel}", panel_name(scope));
            assert!(tiles.iter().any(|t| t.action == Control::Hint
                && t.label.text == reason
                && self.areas.iter().any(|a| a.contains_rect(t.rect))));
            assert!(!tiles
                .iter()
                .any(|t| t.label.text == "＋" && t.rect.contains(empty)));
            self.button(empty.to_f64(), LEFT, ButtonState::Released, time);
            assert_eq!(std::fs::read(&path).unwrap(), saved);
            assert_eq!(pins::Pins::load(&path).unwrap(), self.shell.pins);
        }
        println!("PASS left Dock and right Clip, 80px branches, duplicate preview and reload");
        fit_icons(SIDE, &self.areas);
        self.reset_reveal();
        for corner in 0..4 {
            let mut settings = original;
            settings.layout.corner = corner;
            self.apply_preferences(settings);
            let p = self.layout().corner_pos(&self.areas, 1);
            let delta = (
                if corner % 2 == 1 { 6. } else { -6. },
                if corner >= 2 { 6. } else { -6. },
            );
            for i in 0..5 {
                self.edge_motion(p.to_f64(), Some((p.to_f64(), delta.into())), time + 10 * i)
            }
            assert_eq!(self.control(p), Some(Control::Desktop));
            self.shell.hover = Some(Control::Desktop);
            let tiles = self.panels();
            let hint = tiles.iter().find(|t| t.action == Control::Hint).unwrap();
            assert!(hint.label.use_palette && !hint.label.active);
            assert!(self.areas.iter().any(|a| a.contains_rect(hint.rect)));
        }
        println!(
            "PASS placement drag, cancel, exchange, persistence, six layouts and four corners"
        );
    }
}
