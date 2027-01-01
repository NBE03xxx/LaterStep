//! Dock indicators. No periodic network polling or saved connection names.
use super::*;
use smithay::reexports::calloop::{channel, LoopHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Item {
    Notifications,
    Clock,
    Network,
    Ime,
    Volume,
    Battery,
    Bluetooth,
    Tray,
}
const ITEMS: [Item; 8] = [
    Item::Clock,
    Item::Network,
    Item::Ime,
    Item::Volume,
    Item::Battery,
    Item::Bluetooth,
    Item::Notifications,
    Item::Tray,
];
impl Item {
    fn key(self) -> &'static str {
        match self {
            Self::Ime => "IME",
            Self::Clock => "Clock",
            Self::Network => "Network",
            Self::Volume => "Volume",
            Self::Battery => "Battery",
            Self::Bluetooth => "Bluetooth",
            Self::Notifications => "Bell",
            Self::Tray => "Tray",
        }
    }
}
fn order(names: &str) -> Vec<Item> {
    let mut items = Vec::new();
    for item in names
        .split(',')
        .filter_map(|name| ITEMS.into_iter().find(|i| i.key() == name.trim()))
        .chain(ITEMS)
    {
        if !items.contains(&item) {
            items.push(item);
        }
    }
    items
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    order: Vec<Item>,
    bell: bool,
    mozc: bool,
    pub enabled: bool,
    pub notifications: bool,
    pub clock: bool,
    pub network: bool,
    pub ime: bool,
    pub volume: bool,
    pub battery: bool,
    pub bluetooth: bool,
    pub tray: bool,
    pub hidden: Vec<String>,
}
impl Settings {
    pub fn load(file: &gio::glib::KeyFile, mozc: bool) -> Result<Self, gio::glib::Error> {
        let session = std::env::var("LATERSTEP_SESSION").as_deref() == Ok("1");
        let flag = |key, default| {
            if file.has_group("Status") && file.has_key("Status", key)? {
                file.boolean("Status", key)
            } else {
                Ok(default)
            }
        };
        Ok(Self {
            enabled: flag("Enabled", true)?,
            notifications: flag("Notifications", true)?,
            clock: flag("Clock", true)?,
            volume: flag("Volume", session)?,
            battery: flag("Battery", session)?,
            bluetooth: flag("Bluetooth", session)?,
            network: flag("Network", true)?,
            ime: flag("IME", true)?,
            mozc,
            bell: flag("Bell", true)?,
            order: order(&file.string("Status", "Order").unwrap_or_default()),
            tray: flag("Tray", true)?,
            hidden: file
                .string("Status", "HiddenItems")
                .unwrap_or_default()
                .split(';')
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned)
                .collect(),
        })
    }
    fn selected(&self, item: Item) -> bool {
        match item {
            Item::Clock => self.clock,
            Item::Network => self.network,
            Item::Ime => self.ime,
            Item::Volume => self.volume,
            Item::Battery => self.battery,
            Item::Bluetooth => self.bluetooth,
            Item::Notifications => self.bell,
            Item::Tray => self.tray,
        }
    }
    fn names(&self) -> String {
        self.order
            .iter()
            .map(|i| i.key())
            .collect::<Vec<_>>()
            .join(",")
    }
    pub fn write(&self, file: &gio::glib::KeyFile) {
        file.set_boolean("Status", "Enabled", self.enabled);
        for i in ITEMS {
            file.set_boolean("Status", i.key(), self.selected(i));
        }
        file.set_string("Status", "Order", &self.names());
        file.set_string("Status", "HiddenItems", &self.hidden.join(";"));
    }
    pub fn wire(&self) -> [String; 4] {
        [
            u8::from(self.enabled).to_string(),
            self.names(),
            ITEMS
                .iter()
                .map(|i| if self.selected(*i) { '1' } else { '0' })
                .collect(),
            format!(
                "x{}",
                gio::glib::base64_encode(self.hidden.join(";").as_bytes())
            ),
        ]
    }
    pub fn edited(&self, fields: &[&str]) -> Option<Self> {
        let [enabled, names, flags, encoded] = fields else {
            return None;
        };
        let bit = |v| match v {
            b'1' => Some(true),
            b'0' => Some(false),
            _ => None,
        };
        if flags.len() != ITEMS.len() || enabled.len() != 1 {
            return None;
        }
        let file = gio::glib::KeyFile::new();
        file.set_boolean("Status", "Enabled", bit(enabled.as_bytes()[0])?);
        file.set_boolean("Status", "Notifications", self.notifications);
        for (item, b) in ITEMS.into_iter().zip(flags.bytes()) {
            file.set_boolean("Status", item.key(), bit(b)?);
        }
        file.set_string("Status", "Order", names);
        let hidden =
            String::from_utf8(gio::glib::base64_decode(encoded.strip_prefix('x')?)).ok()?;
        if hidden.chars().any(char::is_control) {
            return None;
        }
        file.set_string("Status", "HiddenItems", &hidden);
        let result = Self::load(&file, self.mozc).ok()?;
        (result.wire() == fields).then_some(result)
    }
    pub fn show_tray(&self) -> bool {
        self.enabled && self.tray
    }
    fn items<'a>(&'a self, status: &'a Status) -> impl Iterator<Item = Item> + 'a {
        self.order.iter().copied().filter(move |i| {
            self.enabled
                && self.selected(*i)
                && match i {
                    Item::Ime => self.mozc,
                    Item::Volume => status.sound.is_some(),
                    Item::Battery => status.battery.is_some(),
                    Item::Bluetooth => status.bluetooth.is_some(),
                    Item::Notifications => self.notifications && status.inbox.available(),
                    _ => true,
                }
        })
    }
    pub fn height(&self, status: &Status) -> i32 {
        match self.items(status).filter(|i| *i != Item::Tray).count() as i32 {
            0 => 0,
            count => 5 + count * H,
        }
    }
}

#[derive(Default)]
pub struct Status {
    pub(super) inbox: notifications::Inbox,
    profiles: Option<profiles::Profiles>,
    profile_sender: Option<channel::Sender<Update>>,
    changing: bool,
    failed: bool,
    pub(super) sound: Option<(u32, bool)>,
    battery: Option<String>,
    pub(super) bluetooth: Option<bool>,
    watching: [bool; 4],
    minute: Option<u64>,
    time: String,
    network: Option<Network>,
}

fn epoch() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

impl App {
    pub(super) fn update_sound(&mut self, value: Option<(u32, bool)>) {
        let old = self.shell.status.sound;
        if old == value {
            return;
        }
        self.shell.status.sound = value;
        let cfg = &self.preferences.status;
        let changed = cfg.enabled
            && cfg.volume
            && (old.is_some() != value.is_some() || self.visible_status(Item::Volume));
        self.dirty |= !self.lock.active
            && (changed
                || matches!(
                    self.shell.center,
                    Some(CenterPage::Volume | CenterPage::Devices | CenterPage::Main)
                ));
    }

    pub(super) fn status_height(&self) -> i32 {
        let cfg = &self.preferences.status;
        let base = cfg.height(&self.shell.status);
        #[cfg(feature = "remote-session")]
        if cfg.enabled && self.cast.session.is_some() {
            return base.max(5) + H;
        }
        base
    }
    pub(super) fn status_span(&self, t: placement::Track) -> i32 {
        let cfg = &self.preferences.status;
        let mut height = self.status_height();
        if cfg.show_tray() {
            height += self.shell.tray.height(t.length - height)
        }
        if height == 0 {
            return 0;
        }
        if t.edge == placement::Edge::Bottom {
            5 + ((height / H + 1) / 2) * SIDE
        } else {
            height
        }
    }
    pub(super) fn add_status(&self, tiles: &mut Vec<Tile>, t: placement::Track, bottom: i32) {
        if self
            .shell
            .gesture
            .as_ref()
            .is_some_and(|d| d.targets_dock())
        {
            return;
        }
        let mut y = 0;
        let x = 0;
        let first = tiles.len();
        let height = t.length;
        let cfg = &self.preferences.status;
        let reserved = self.status_height();
        #[cfg(feature = "remote-session")]
        if cfg.enabled && self.cast.session.is_some() {
            let text = match self.rdp_state() {
                "control" => "操作 ×",
                "view" => "閲覧 ×",
                "permission" => "許可 ×",
                "auth" => "認証 ×",
                _ => "待受 ×",
            };
            let mut tile = Tile::new(
                x,
                y,
                SIDE,
                crate::i18n::tr(text).into(),
                true,
                Control::StopCast,
            );
            tile.rect.size.h = H;
            tile.label.height = H;
            tile.label.use_palette = true;
            tile.label.calendar_cell = true;
            tile.label.outlined = self.shell.hover == Some(Control::StopCast);
            tiles.push(tile);
            y += H;
        }
        for item in cfg.items(&self.shell.status) {
            if y + H > height {
                break;
            }
            let level;
            let label = match item {
                Item::Tray => {
                    self.shell.tray.tiles(tiles, x, y, height, reserved);
                    y += self.shell.tray.height(height - reserved);
                    continue;
                }
                Item::Notifications => {
                    level = self.shell.status.inbox.count();
                    &level
                }
                Item::Volume => {
                    let (n, muted) = self.shell.status.sound.unwrap();
                    level = if muted {
                        "MUTE".to_string()
                    } else {
                        format!("{n}%")
                    };
                    &level
                }
                Item::Battery => self.shell.status.battery.as_deref().unwrap(),
                Item::Bluetooth => {
                    if self.shell.status.bluetooth == Some(true) {
                        "ON"
                    } else {
                        "OFF"
                    }
                }
                Item::Ime => self.shell.ime.label(),
                Item::Clock => self.shell.status.time.as_str(),
                Item::Network => self.shell.status.network_label(),
            };
            tiles.push(Tile::new(
                x,
                y,
                SIDE,
                label.into(),
                false,
                Control::Status(item),
            ));
            y += H;
        }
        let horizontal = t.edge == placement::Edge::Bottom;
        let mut index = first;
        tiles.retain_mut(|tile| {
            if index > 0 {
                index -= 1;
                return true;
            }
            let row = tile.rect.loc.y / H;
            let along = bottom + 5 + if horizontal { row / 2 * SIDE } else { row * H };
            let h = if horizontal {
                (side() - 2 * H).min((side() - 2 * H) / 2) + (row % 2) * H
            } else {
                0
            };
            tile.rect.loc = t.pos(along, 0)
                + Pos::from((
                    tile.rect.loc.x
                        + match t.edge {
                            placement::Edge::Right => (side() - SIDE).min((side() - SIDE) / 2),
                            placement::Edge::Left => ((side() - SIDE) / 2).max(0),
                            _ => 0,
                        },
                    h,
                ));
            t.offset + along + if horizontal { SIDE } else { H } <= t.length
        });
    }

    fn visible_status(&self, item: Item) -> bool {
        self.visible_control(Control::Status(item))
    }
    pub(crate) fn visible_control(&self, control: Control) -> bool {
        if self.lock.active {
            return false;
        }
        self.shell.panels.iter().any(|t| {
            t.action == control
                && !(t.behind && self.views.iter().any(|v| v.rect().contains_rect(t.rect)))
                && !self
                    .shell
                    .panels
                    .iter()
                    .any(|m| m.in_menu && m.rect.contains_rect(t.rect))
        })
    }

    pub fn clock_timeout(&self) -> Option<Duration> {
        let minute = self.shell.status.minute?;
        if !self.visible_status(Item::Clock) {
            return None;
        }
        let now = epoch();
        if minute != now.as_secs() / 60 {
            return Some(Duration::ZERO);
        }
        Some(Duration::from_secs((minute + 1) * 60) - now)
    }

    pub fn update_clock(&mut self) {
        let cfg = &self.preferences.status;
        if !cfg.enabled || !cfg.clock || self.lock.active {
            return;
        }
        let minute = epoch().as_secs() / 60;
        if self.shell.status.minute == Some(minute) {
            return;
        }
        self.shell.status.minute = Some(minute);
        self.shell.status.time = gio::glib::DateTime::now_local()
            .and_then(|t| t.format("%H:%M"))
            .map(|s| s.to_string())
            .unwrap_or_else(|_| "--:--".into());
        self.dirty |= self.visible_status(Item::Clock);
    }
}

fn classify(active: &str) -> &'static str {
    let mut wifi = false;
    let mut wired = false;
    let mut other = false;
    for line in active.lines() {
        match line.strip_suffix(":activated") {
            Some("vpn" | "wireguard") => return "VPN",
            Some("802-11-wireless" | "wifi") => wifi = true,
            Some("802-3-ethernet" | "ethernet") => wired = true,
            Some("loopback" | "bridge") | None => (),
            Some(_) => other = true,
        }
    }
    if wired {
        "有線"
    } else if wifi {
        "Wi-Fi"
    } else if other {
        "接続中"
    } else {
        "未接続"
    }
}

#[derive(PartialEq)]
struct Network {
    label: &'static str,
    device: String,
    wifi: Option<String>,
}
fn connection(active: &str) -> Network {
    let mut types = String::new();
    let mut devices = Vec::new();
    for line in active.lines() {
        let Some((kind, device)) = line.rsplit_once(':') else {
            continue;
        };
        types.push_str(kind);
        types.push('\n');
        if !device.is_empty() && !device.chars().any(char::is_control) {
            devices.push((classify(kind), device));
        }
    }
    let label = classify(&types);
    let device = devices
        .into_iter()
        .find(|(kind, _)| *kind == label && label != "未接続")
        .map(|(_, v)| v.to_owned())
        .unwrap_or_default();
    Network {
        label,
        device,
        wifi: None,
    }
}

fn wifi_detail(rows: &str) -> Option<String> {
    rows.lines().find_map(|row| {
        let (strength, ssid) = row.strip_prefix("*:")?.split_once(':')?;
        let strength = strength.parse::<u8>().ok().filter(|v| *v <= 100)?;
        if ssid.is_empty()
            || ssid.chars().any(|c| {
                c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            })
        {
            return None;
        }
        Some(format!("{strength}%   ·   {ssid}"))
    })
}
fn network() -> Network {
    let mut result = std::process::Command::new("nmcli")
        .args([
            "-w",
            "2",
            "-t",
            "-f",
            "TYPE,STATE,DEVICE",
            "connection",
            "show",
            "--active",
        ])
        .env("LC_ALL", "C")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| connection(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_else(|| Network {
            label: "不明",
            device: String::new(),
            wifi: None,
        });
    // Read only NetworkManager's cached scan. Never scan on status updates.
    if result.label == "Wi-Fi" && !result.device.is_empty() {
        result.wifi = std::process::Command::new("nmcli")
            .args([
                "-w",
                "2",
                "-t",
                "-e",
                "no",
                "-f",
                "IN-USE,SIGNAL,SSID",
                "device",
                "wifi",
                "list",
                "ifname",
                &result.device,
                "--rescan",
                "no",
            ])
            .env("LC_ALL", "C.UTF-8")
            .output()
            .ok()
            .filter(|out| out.status.success())
            .and_then(|out| wifi_detail(&String::from_utf8_lossy(&out.stdout)));
    }
    result
}

const NM: &str = "org.freedesktop.NetworkManager";
const POWER: &str = "org.freedesktop.UPower";
const BLUEZ: &str = "org.bluez";

enum Update {
    Profiles(Option<profiles::Profiles>, Option<profiles::Mode>),
    Network(Network),
    Battery(Option<devices::Battery>),
    Bluetooth(Option<bool>),
}

impl Status {
    pub(super) fn network_label(&self) -> &'static str {
        self.network.as_ref().map_or("不明", |n| n.label)
    }
    pub(super) fn network_detail(&self) -> String {
        let name = crate::i18n::tr(self.network_label());
        match &self.network {
            Some(Network {
                wifi: Some(wifi), ..
            }) => format!("{name}   {wifi}"),
            Some(n) if !n.device.is_empty() => format!("{name}   ·   {}", n.device),
            _ => name.into(),
        }
    }

    pub(super) fn profile_name(&self) -> Option<&'static str> {
        self.profiles
            .as_ref()
            .map(|p| p.active().title(true).trim_start_matches('●').trim_start())
    }
    pub(super) fn open_profiles(&mut self) -> bool {
        self.failed = false;
        self.profiles.is_some()
    }
    pub(super) fn profile_rows(&self) -> Vec<(&'static str, Control)> {
        self.profiles
            .as_ref()
            .map(|p| p.rows(self.changing, self.failed))
            .unwrap_or_default()
    }
    pub(super) fn set_profile(&mut self, mode: profiles::Mode) {
        if self.changing || self.profiles.is_none() {
            return;
        }
        let Some(sender) = self.profile_sender.clone() else {
            return;
        };
        self.failed = false;
        self.changing = std::thread::Builder::new()
            .name("power-profile".into())
            .spawn(move || {
                let next = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE)
                    .ok()
                    .and_then(|bus| {
                        if cfg!(feature = "smoke-test") || cfg!(test) {
                            profiles::Profiles::read(&bus)
                        } else {
                            profiles::change(&bus, mode)
                        }
                    });
                let _ = sender.send(Update::Profiles(next, Some(mode)));
            })
            .is_ok();
        self.failed = !self.changing;
    }

    fn apply(&mut self, value: Update) -> Option<(Item, bool)> {
        fn replace<T: PartialEq>(
            item: Item,
            slot: &mut Option<T>,
            new: Option<T>,
        ) -> Option<(Item, bool)> {
            if *slot == new {
                return None;
            }
            let resized = slot.is_some() != new.is_some();
            *slot = new;
            Some((item, resized))
        }
        match value {
            Update::Profiles(profiles, wanted) => {
                if let Some(mode) = wanted {
                    self.changing = false;
                    self.failed = profiles.as_ref().map(profiles::Profiles::active) != Some(mode);
                } else if self.profiles == profiles {
                    return None;
                }
                self.profiles = profiles;
                Some((Item::Battery, false))
            }
            Update::Network(name) => replace(Item::Network, &mut self.network, Some(name)),
            Update::Bluetooth(on) => replace(Item::Bluetooth, &mut self.bluetooth, on),
            Update::Battery(value) => {
                let label = match value {
                    Some(devices::Battery::Present(n, state)) => {
                        Some(format!("{}{n}%", if state == 1 { "+" } else { "" }))
                    }
                    _ => None,
                };
                replace(Item::Battery, &mut self.battery, label)
            }
        }
    }
}

pub fn watch(handle: LoopHandle<'static, App>, app: &mut App) -> outputs::Result<()> {
    use gio::glib;
    let mut cfg = app.preferences.status.clone();
    if !cfg.enabled {
        if !app.power.direct {
            return Ok(());
        }
        cfg.volume = false;
        cfg.bluetooth = false;
        cfg.network = false;
    }
    if app.power.direct {
        cfg.battery = true;
    }
    // Subscribe on first use only, including when enabled from preferences.
    let watching = &mut app.shell.status.watching;
    if cfg.volume && !watching[0] {
        audio::watch(handle.clone())?;
        watching[0] = true;
    }
    for (flag, started) in [&mut cfg.network, &mut cfg.battery, &mut cfg.bluetooth]
        .into_iter()
        .zip(&mut watching[1..])
    {
        *flag &= !*started;
        *started |= *flag;
    }
    if !(cfg.network || cfg.battery || cfg.bluetooth) {
        return Ok(());
    }
    let (tx, rx) = channel::channel();
    if cfg.battery {
        app.shell.status.profile_sender = Some(tx.clone());
    }
    handle.insert_source(rx, |event, _, app| {
        if let channel::Event::Msg(value) = event {
            match &value {
                Update::Battery(Some(devices::Battery::Present(n, 2 | 3))) => {
                    app.idle.source(Some(*n))
                }
                Update::Battery(Some(_)) => app.idle.source(None),
                _ => (),
            }
            if let Some((item, resized)) = app.shell.status.apply(value) {
                let profile_menu =
                    item == Item::Battery && matches!(app.shell.center, Some(CenterPage::Profiles));
                if profile_menu
                    && (app.shell.status.profiles.is_none() || app.shell.status.battery.is_none())
                {
                    app.shell.dismiss_menu();
                }
                let bluetooth_menu = item == Item::Bluetooth
                    && matches!(app.shell.center, Some(CenterPage::Bluetooth { .. }));
                app.dirty |= !app.lock.active
                    && ((resized
                        && app.preferences.status.enabled
                        && app.preferences.status.selected(item))
                        || matches!(app.shell.center, Some(CenterPage::Main))
                        || profile_menu
                        || bluetooth_menu
                        || (item == Item::Network
                            && matches!(app.shell.center, Some(CenterPage::Network)))
                        || app.visible_status(item));
            }
        }
    })?;
    std::thread::Builder::new()
        .name("status".into())
        .spawn(move || {
            let ctx = glib::MainContext::new();
            let _ = ctx.with_thread_default(|| {
                let Ok(bus) = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE)
                else {
                    return;
                };
                bus.set_exit_on_close(false);
                let mut subscriptions = Vec::new();
                for (name, enabled) in [
                    (NM, cfg.network),
                    (POWER, cfg.battery),
                    (BLUEZ, cfg.bluetooth),
                    (profiles::SERVICE, cfg.battery),
                ] {
                    if !enabled {
                        continue;
                    }
                    let sender = tx.clone();
                    let connection = bus.clone();
                    let refresh = move || {
                        let msg = match name {
                            profiles::SERVICE => {
                                Update::Profiles(profiles::Profiles::read(&connection), None)
                            }
                            NM => Update::Network(network()),
                            POWER => Update::Battery(devices::read_battery()),
                            BLUEZ => Update::Bluetooth(devices::read_bluetooth()),
                            _ => unreachable!(),
                        };
                        let _ = sender.send(msg);
                    };
                    let changed = refresh.clone();
                    subscriptions.push(bus.subscribe_to_signal(
                        Some(name),
                        Some("org.freedesktop.DBus.Properties"),
                        Some("PropertiesChanged"),
                        if name == POWER {
                            Some("/org/freedesktop/UPower/devices/DisplayDevice")
                        } else {
                            None
                        },
                        None,
                        gio::DBusSignalFlags::NONE,
                        move |s| {
                            let iface = s.parameters.child_value(0);
                            let keys: &[&str] = match (name, iface.str()) {
                                (
                                    NM,
                                    Some(NM | "org.freedesktop.NetworkManager.Connection.Active"),
                                ) => &["State", "ActiveConnections", "PrimaryConnection"],
                                (NM, Some("org.freedesktop.NetworkManager.Device.Wireless")) => {
                                    &["ActiveAccessPoint"]
                                }
                                (POWER, Some("org.freedesktop.UPower.Device")) => {
                                    &["Percentage", "State", "IsPresent"]
                                }
                                (profiles::SERVICE, Some(profiles::SERVICE)) => &[
                                    "ActiveProfile",
                                    "Profiles",
                                    "PerformanceDegraded",
                                    "PerformanceInhibited",
                                ],
                                (BLUEZ, Some("org.bluez.Adapter1")) => &["Powered"],
                                _ => return,
                            };
                            let dict = glib::VariantDict::new(Some(&s.parameters.child_value(1)));
                            let invalid = s.parameters.child_value(2);
                            if keys.iter().any(|k| dict.contains(k))
                                || invalid
                                    .iter()
                                    .any(|v| v.str().is_some_and(|k| keys.contains(&k)))
                            {
                                changed();
                            }
                        },
                    ));
                    let owner = refresh.clone();
                    subscriptions.push(bus.subscribe_to_signal(
                        Some("org.freedesktop.DBus"),
                        Some("org.freedesktop.DBus"),
                        Some("NameOwnerChanged"),
                        None,
                        Some(name),
                        gio::DBusSignalFlags::NONE,
                        move |_| owner(),
                    ));
                    if name == BLUEZ {
                        let adapters = refresh.clone();
                        subscriptions.push(bus.subscribe_to_signal(
                            Some(name),
                            Some("org.freedesktop.DBus.ObjectManager"),
                            None,
                            None,
                            None,
                            gio::DBusSignalFlags::NONE,
                            move |s| {
                                if matches!(s.signal_name, "InterfacesAdded" | "InterfacesRemoved")
                                    && s.parameters.child_value(0).str().is_some_and(|path| {
                                        path.strip_prefix("/org/bluez/hci")
                                            .is_some_and(|n| n.parse::<u32>().is_ok())
                                    })
                                {
                                    adapters();
                                }
                            },
                        ));
                    }
                    refresh();
                }
                glib::MainLoop::new(Some(&ctx), false).run();
            });
        })?;
    Ok(())
}

#[test]
fn device_status_changes() {
    use devices::Battery::*;
    assert!(!Status::default().open_profiles());
    let file = gio::glib::KeyFile::new();
    file.set_boolean("Status", "Battery", true);
    file.set_boolean("Status", "Bluetooth", true);
    let cfg = Settings::load(&file, false).unwrap();
    let mut s = Status::default();
    let base = cfg.height(&s);
    file.set_boolean("Status", "Volume", true);
    s.sound = Some((37, true));
    assert_eq!(Settings::load(&file, false).unwrap().height(&s), base + H);
    file.set_boolean("Status", "Volume", false);
    assert_eq!(Settings::load(&file, false).unwrap().height(&s), base);
    s.sound = None;
    assert_eq!(s.apply(Update::Battery(Some(Absent))), None);
    assert_eq!(
        s.apply(Update::Battery(Some(Present(80, 1)))),
        Some((Item::Battery, true))
    );
    assert_eq!(s.battery.as_deref(), Some("+80%"));
    assert_eq!(s.apply(Update::Battery(Some(Present(80, 1)))), None);
    assert_eq!(
        s.apply(Update::Battery(Some(Present(80, 2)))),
        Some((Item::Battery, false))
    );
    assert_eq!(s.battery.as_deref(), Some("80%"));
    assert_eq!(
        s.apply(Update::Bluetooth(Some(false))),
        Some((Item::Bluetooth, true))
    );
    assert_eq!(cfg.height(&s), base + 2 * H);
    file.set_boolean("Status", "Battery", false);
    assert_eq!(Settings::load(&file, false).unwrap().height(&s), base + H);
    assert_eq!(
        s.apply(Update::Bluetooth(Some(true))),
        Some((Item::Bluetooth, false))
    );
    s.apply(Update::Bluetooth(None));
    s.apply(Update::Battery(Some(Absent)));
    assert_eq!(cfg.height(&s), base);
}

#[test]
fn network_labels() {
    assert_eq!(classify("loopback:activated\nbridge:activated"), "未接続");
    assert_eq!(classify("802-3-ethernet:activated"), "有線");
    assert_eq!(
        classify("802-11-wireless:activated\nvpn:activating"),
        "Wi-Fi"
    );
    assert_eq!(classify("vpn:activated\n802-11-wireless:activated"), "VPN");
    assert_eq!(classify("wireguard:activated"), "VPN");
}

#[test]
fn switches() {
    let f = gio::glib::KeyFile::new();
    assert_eq!(
        Settings::load(&f, false)
            .unwrap()
            .height(&Status::default()),
        5 + H * 2
    );
    assert_eq!(
        Settings::load(&f, true).unwrap().height(&Status::default()),
        5 + 3 * H
    );
    f.set_boolean("Status", "IME", false);
    assert_eq!(
        Settings::load(&f, true).unwrap().height(&Status::default()),
        5 + 2 * H
    );
    f.set_boolean("Status", "Network", false);
    assert_eq!(
        Settings::load(&f, false)
            .unwrap()
            .height(&Status::default()),
        5 + H
    );
    f.set_boolean("Status", "Enabled", false);
    let settings = Settings::load(&f, false).unwrap();
    assert_eq!(settings.height(&Status::default()), 0);
    assert!(settings.clock && !settings.network);
}

#[test]
fn status_order_and_visibility_round_trip() {
    let file = gio::glib::KeyFile::new();
    file.set_string("Status", "Order", "Tray,Network,Network,unknown");
    file.set_boolean("Status", "Notifications", false);
    let cfg = Settings::load(&file, false).unwrap();
    assert_eq!(
        cfg.names(),
        "Tray,Network,Clock,IME,Volume,Battery,Bluetooth,Bell"
    );
    let state = Status::default();
    assert_eq!(
        cfg.items(&state).collect::<Vec<_>>(),
        [Item::Tray, Item::Network, Item::Clock]
    );
    let wire = cfg.wire();
    let mut args = wire.each_ref().map(String::as_str);
    assert_eq!(cfg.edited(&args), Some(cfg.clone()));
    args[2] = "00000001";
    let tray = cfg.edited(&args).unwrap();
    assert_eq!(tray.height(&state), 0);
    assert!(tray.show_tray());
    args[0] = "0";
    let mut off = cfg.edited(&args).unwrap();
    assert!(!off.show_tray() && off.tray);
    off.hidden = vec!["日本 語".into(), "dropbox-client-*".into()];
    off.write(&file);
    assert_eq!(Settings::load(&file, false).unwrap(), off);
    assert!(!file.boolean("Status", "Notifications").unwrap());
    args[1] = "Clock,Clock";
    assert!(cfg.edited(&args).is_none());
}

#[test]
fn network_menu_matches_device_to_active_type() {
    let info = connection("loopback:activated:lo\nwifi:activated:wlan0\nethernet:activated:enp1");
    assert_eq!((info.label, info.device.as_str()), ("有線", "enp1"));
    assert!(connection("loopback:activated:lo").device.is_empty());
}

#[test]
fn wifi_status_uses_active_network_only() {
    assert_eq!(
        wifi_detail(":90:other\n*:77:Home:日本語").as_deref(),
        Some("77%   ·   Home:日本語")
    );
    for bad in [":44:offline", "*:110:bad", "*:65:", "*:63:bad\tname"] {
        assert!(wifi_detail(bad).is_none());
    }
}
