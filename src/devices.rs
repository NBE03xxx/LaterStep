//! Read and adjust desktop devices off the compositor thread.
use super::*;
use crate::i18n::tr;
use smithay::reexports::calloop::{channel, LoopHandle};
use std::{
    fs,
    io::{self, Write},
    process::Command,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Action {
    Refresh,
    ReadVolume,
    Volume(bool),
    SetVolume(u8),
    Mute,
    Brightness(bool),
    SetBrightness(u8),
    Bluetooth(bool),
}

#[derive(Default, Debug, PartialEq)]
struct Snapshot {
    brightness: Option<u32>,
    battery: Option<String>,
    bluetooth: Option<bool>,
    manager: bool,
}
struct Reply {
    snapshot: Option<Snapshot>,
    sound: Option<(u32, bool)>,
    failed: bool,
}
#[derive(Default)]
pub(super) struct Devices {
    sender: Option<channel::Sender<Reply>>,
    data: Option<Snapshot>,
    refresh: Option<Instant>,
    busy: bool,
    pending: std::collections::VecDeque<Action>,
    failed: bool,
}

// Give the activated applet the manager's Wayland display. Keep standalone
// Blueman preferences intact and avoid blocking on OBEX during startup.
pub(super) fn manager() -> io::Result<Command> {
    let config = gio::glib::user_config_dir().join("laterstep/blueman");
    let dir = config.join("glib-2.0/settings");
    fs::create_dir_all(&dir)?;
    match fs::File::create_new(dir.join("keyfile")) {
        Ok(mut file) => {
            file.write_all(b"[org/blueman/general]\nplugin-list=['!TransferService']\n")?
        }
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
        Err(e) => return Err(e),
    }
    let mut command = Command::new("/usr/bin/dbus-run-session");
    command
        .args(["--", "/usr/bin/blueman-manager"])
        .env("GSETTINGS_BACKEND", "keyfile")
        .env("XDG_CONFIG_HOME", config);
    Ok(command)
}

fn command(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new("/usr/bin/timeout")
        .args(["-k", "1", "3", program])
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}
const SINK: &str = "@DEFAULT_AUDIO_SINK@";
pub(super) fn read_volume() -> Option<(u32, bool)> {
    command("wpctl", &["get-volume", SINK]).and_then(|s| volume(&s))
}
fn volume(s: &str) -> Option<(u32, bool)> {
    let value = s
        .strip_prefix("Volume: ")?
        .split_whitespace()
        .next()?
        .parse::<f64>()
        .ok()?;
    (value.is_finite() && value >= 0.)
        .then(|| ((value * 100.).round() as u32, s.contains("[MUTED]")))
}

struct Backlight {
    name: String,
    current: u32,
    max: u32,
}
impl Backlight {
    fn find() -> Option<Self> {
        let mut lights = fs::read_dir("/sys/class/backlight")
            .ok()?
            .flatten()
            .collect::<Vec<_>>();
        lights.sort_by_key(|d| d.file_name());
        lights.into_iter().find_map(|d| {
            let number = |key: &str| {
                fs::read_to_string(d.path().join(key))
                    .ok()?
                    .trim()
                    .parse::<u32>()
                    .ok()
            };
            let max = number("max_brightness")?;
            let current = number("brightness")?;
            if max == 0 || current > max {
                return None;
            }
            Some(Self {
                name: d.file_name().into_string().ok()?,
                current,
                max,
            })
        })
    }
    fn percent(&self) -> u32 {
        ((self.current as u64 * 100 + self.max as u64 / 2) / self.max as u64) as u32
    }
    fn step(&self, up: bool) -> u32 {
        let delta = self.max.div_ceil(20);
        if up {
            self.current.saturating_add(delta).min(self.max)
        } else {
            self.current
                .saturating_sub(delta)
                .max(self.max.div_ceil(20).min(self.current))
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Battery {
    Absent,
    Present(u8, u32),
}
impl Battery {
    fn description(self) -> String {
        let Self::Present(pct, state) = self else {
            return tr("バッテリーなし").into();
        };
        let label = match state {
            1 => tr("充電中"),
            2 => tr("放電中"),
            3 => tr("残量なし"),
            4 => tr("充電完了"),
            5 => tr("充電待ち"),
            6 => tr("放電待ち"),
            _ => tr("状態不明"),
        };
        format!("{pct}%  {label}")
    }
}
pub(super) fn read_bluetooth() -> Option<bool> {
    #[cfg(feature = "smoke-test")]
    if std::env::var_os("LATERSTEP_MOCK_BLUETOOTH").is_some() {
        return Some(true);
    }
    adapter().and_then(|path| bluetooth(&path))
}
pub(super) fn read_battery() -> Option<Battery> {
    command(
        "busctl",
        &[
            "--system",
            "get-property",
            "org.freedesktop.UPower",
            "/org/freedesktop/UPower/devices/DisplayDevice",
            "org.freedesktop.UPower.Device",
            "Percentage",
            "State",
            "IsPresent",
        ],
    )
    .and_then(|s| battery(&s))
}
fn battery(text: &str) -> Option<Battery> {
    let mut lines = text.lines();
    let pct = lines.next()?.strip_prefix("d ")?.parse::<f64>().ok()?;
    let state = lines.next()?.strip_prefix("u ")?;
    match lines.next()? {
        "b false" => return Some(Battery::Absent),
        "b true" => (),
        _ => return None,
    }
    if !(0.0..=100.0).contains(&pct) {
        return None;
    }
    Some(Battery::Present(
        pct.round_ties_even() as u8,
        state.parse().ok()?,
    ))
}

fn adapter() -> Option<String> {
    fs::read_dir("/sys/class/bluetooth")
        .ok()?
        .flatten()
        .filter_map(|d| {
            let name = d.file_name().into_string().ok()?;
            name.strip_prefix("hci")?.parse::<u32>().ok()
        })
        .min()
        .map(|id| format!("/org/bluez/hci{id}"))
}
fn bluetooth(path: &str) -> Option<bool> {
    match command(
        "busctl",
        &[
            "--system",
            "get-property",
            "org.bluez",
            path,
            "org.bluez.Adapter1",
            "Powered",
        ],
    )?
    .trim()
    {
        "b true" => Some(true),
        "b false" => Some(false),
        _ => None,
    }
}
pub(super) fn manager_available() -> bool {
    std::path::Path::new("/usr/bin/blueman-manager").is_file()
        && std::path::Path::new("/usr/bin/dbus-run-session").is_file()
}

impl Snapshot {
    fn read() -> Self {
        Self {
            brightness: Backlight::find().map(|light| light.percent()),
            battery: read_battery().map(|value| value.description()),
            bluetooth: read_bluetooth(),
            manager: manager_available(),
        }
    }
}
fn apply(action: Action) -> Option<()> {
    if matches!(action, Action::Refresh | Action::ReadVolume) {
        return Some(());
    }
    if cfg!(feature = "smoke-test") || cfg!(test) {
        return None;
    }
    apply_with(action, command, Backlight::find, adapter)
}

fn apply_with(
    action: Action,
    execute: impl FnOnce(&str, &[&str]) -> Option<String>,
    light: impl FnOnce() -> Option<Backlight>,
    radio: impl FnOnce() -> Option<String>,
) -> Option<()> {
    match action {
        Action::Refresh | Action::ReadVolume => return Some(()),
        Action::Volume(up) => execute(
            "wpctl",
            &[
                "set-volume",
                "--limit",
                "1.0",
                SINK,
                if up { "5%+" } else { "5%-" },
            ],
        )?,
        Action::SetVolume(value) => {
            if value > 100 {
                return None;
            }
            execute(
                "wpctl",
                &["set-volume", "--limit", "1.0", SINK, &format!("{value}%")],
            )?
        }
        Action::Mute => execute("wpctl", &["set-mute", SINK, "toggle"])?,
        Action::Brightness(_) | Action::SetBrightness(_) => {
            let light = light()?;
            let value = match action {
                Action::Brightness(up) => light.step(up),
                Action::SetBrightness(p @ 5..=100) => {
                    ((light.max as u64 * p as u64).div_ceil(100)) as u32
                }
                _ => return None,
            };
            execute(
                "busctl",
                &[
                    "--system",
                    "call",
                    "org.freedesktop.login1",
                    "/org/freedesktop/login1/session/auto",
                    "org.freedesktop.login1.Session",
                    "SetBrightness",
                    "ssu",
                    "backlight",
                    &light.name,
                    &value.to_string(),
                ],
            )?
        }
        Action::Bluetooth(on) => execute(
            "busctl",
            &[
                "--system",
                "set-property",
                "org.bluez",
                &radio()?,
                "org.bluez.Adapter1",
                "Powered",
                "b",
                if on { "true" } else { "false" },
            ],
        )?,
    };
    Some(())
}

pub fn init(handle: LoopHandle<'static, App>, app: &mut App) -> outputs::Result<()> {
    let (tx, rx) = channel::channel::<Reply>();
    app.shell.devices.sender = Some(tx);
    handle.insert_source(rx, |event, _, app| {
        if let channel::Event::Msg(Reply {
            snapshot,
            sound,
            failed,
        }) = event
        {
            app.update_sound(sound);
            let dev = &mut app.shell.devices;
            dev.busy = false;
            app.dirty |= matches!(app.shell.center, Some(CenterPage::Bluetooth { .. }));
            dev.refresh = Some(Instant::now() + Duration::from_secs(10));
            if snapshot
                .as_ref()
                .is_some_and(|s| dev.data.as_ref() != Some(s))
                || dev.failed != failed
            {
                if snapshot.is_some() {
                    dev.data = snapshot;
                }
                dev.failed = failed;
                app.dirty |= matches!(
                    app.shell.center,
                    Some(CenterPage::Devices | CenterPage::Volume | CenterPage::Main)
                );
            }
            if !failed
                && !app.lock.active
                && (matches!(
                    app.shell.center,
                    Some(CenterPage::Devices | CenterPage::Volume | CenterPage::Main)
                ) || matches!(
                    dev.pending.front(),
                    Some(Action::Mute | Action::Volume(_) | Action::Brightness(_))
                ))
            {
                if let Some(next) = dev.pending.pop_front() {
                    dev.request(next);
                }
            } else {
                dev.pending.clear();
            }
        }
    })?;
    Ok(())
}

impl Devices {
    pub(super) fn bluetooth_rows(
        &self,
        powered: Option<bool>,
        manager: bool,
        requested: bool,
    ) -> Vec<(&'static str, Control)> {
        let mut rows = vec![("Bluetooth     ×", Control::Dismiss)];
        rows.push(if self.busy {
            (tr("処理中…"), Control::Dismiss)
        } else {
            match powered {
                Some(true) => (tr("オフにする…"), Control::AskBluetoothOff),
                Some(false) => (tr("オンにする"), Control::Device(Action::Bluetooth(true))),
                None => (tr("アダプターを利用できません"), Control::Dismiss),
            }
        });
        rows.push(if manager {
            (tr("機器の設定…"), Control::BluetoothSettings)
        } else {
            (tr("機器の設定には Blueman が必要です"), Control::Dismiss)
        });
        if requested && self.failed && !self.busy {
            rows.push((tr("変更できませんでした"), Control::Dismiss));
        }
        rows
    }

    pub(super) fn request(&mut self, action: Action) {
        if self.busy {
            // Serialize quick clicks so two brightness steps never read the same value.
            if !matches!(action, Action::Refresh | Action::ReadVolume) && self.pending.len() < 8 {
                self.pending.push_back(action);
            }
            return;
        }
        let Some(tx) = self.sender.clone() else {
            return;
        };
        self.busy = true;
        self.refresh = None;
        if std::thread::Builder::new()
            .name("devices".into())
            .spawn(move || {
                let failed = apply(action).is_none();
                let sound = read_volume();
                let snapshot = (!matches!(
                    action,
                    Action::ReadVolume | Action::Volume(_) | Action::Mute | Action::SetVolume(_)
                ))
                .then(Snapshot::read);
                let _ = tx.send(Reply {
                    snapshot,
                    sound,
                    failed,
                });
            })
            .is_err()
        {
            self.failed = true;
            self.busy = false;
        }
    }
}
impl App {
    pub fn device_timeout(&self) -> Option<Duration> {
        if !matches!(
            self.shell.center,
            Some(CenterPage::Devices | CenterPage::Main)
        ) || self.lock.active
        {
            return None;
        }
        Some(
            self.shell
                .devices
                .refresh?
                .saturating_duration_since(Instant::now()),
        )
    }
    pub fn refresh_devices(&mut self) {
        if self.device_timeout() == Some(Duration::ZERO) {
            self.shell.devices.request(Action::Refresh);
        }
    }
}

#[test]
fn device_values() {
    assert_eq!(volume("Volume: 0.24 [MUTED]\n"), Some((24, true)));
    assert_eq!(volume("Volume: 1.00\n"), Some((100, false)));
    assert_eq!(volume("Volume: NaN"), None);
    assert_eq!(
        battery("d 63.7\nu 2\nb true\n")
            .map(Battery::description)
            .as_deref(),
        Some(format!("64%  {}", tr("放電中")).as_str())
    );
    assert_eq!(
        battery("d 0\nu 0\nb false")
            .map(Battery::description)
            .as_deref(),
        Some(tr("バッテリーなし"))
    );
    assert_eq!(battery("d 101\nu 2\nb true"), None);
    let mut light = Backlight {
        name: String::new(),
        current: 64764,
        max: 65535,
    };
    assert_eq!(light.percent(), 99);
    assert_eq!(light.step(true), 65535);
    light.current = 3500;
    assert_eq!(light.step(false), 3277);
    light.current = 2000;
    assert_eq!(light.step(false), 2000);
}

impl Devices {
    pub(super) fn brightness(&self) -> Option<u32> {
        self.data.as_ref()?.brightness
    }
    pub(super) fn battery_label(&self) -> &str {
        self.data
            .as_ref()
            .and_then(|v| v.battery.as_deref())
            .unwrap_or("—")
    }
    pub(super) fn radio(&self) -> Option<bool> {
        self.data.as_ref()?.bluetooth
    }
    pub(super) fn failed(&self) -> bool {
        self.failed
    }
    pub(super) fn manager_ready(&self) -> bool {
        self.data.as_ref().is_some_and(|v| v.manager)
    }
    pub(super) fn tiles(
        &self,
        tiles: &mut Vec<Tile>,
        p: Pos,
        area: outputs::Area,
        input: Option<&str>,
        sound: Option<(u32, bool)>,
        quick: bool,
    ) {
        let w = scaled_menu_width(336, area.size.w);
        let x = p.x.min(area.loc.x + area.size.w - w);
        let rows = if quick {
            if self.failed {
                4
            } else {
                3
            }
        } else {
            8
        };
        let top =
            p.y.min((area.loc.y + area.size.h - rows * row_height()).max(area.loc.y));
        let data = self.data.as_ref();
        let fallback = if !quick && data.is_none() && !self.failed {
            tr("取得中…")
        } else {
            tr("利用不可")
        };
        let mut row = |i, label: String, action| {
            tiles.push(Tile::new(
                x,
                top + i * row_height(),
                w,
                label,
                i == 0,
                action,
            ))
        };
        if quick {
            row(0, tr("音量     ×").into(), Control::Dismiss);
        } else {
            row(0, tr("‹  デバイス設定").into(), Control::Center);
        }
        let mute = match sound {
            Some((_, true)) => tr("消音を解除"),
            Some(_) => tr("消音する"),
            None => tr("消音"),
        };
        row(
            2,
            mute.into(),
            if sound.is_some() {
                Control::Device(Action::Mute)
            } else {
                Control::Readout
            },
        );
        if quick {
            if self.failed {
                row(
                    3,
                    tr("変更できませんでした    再取得").into(),
                    Control::Device(Action::ReadVolume),
                );
            }
        } else {
            let battery = data.and_then(|d| d.battery.as_deref()).unwrap_or(fallback);
            row(
                4,
                format!("{}    {battery}", tr("バッテリー")),
                Control::Readout,
            );
            let (label, action) = match data.and_then(|d| d.bluetooth) {
                Some(true) => (tr("オン    オフにする…"), Control::AskBluetoothOff),
                Some(false) => (
                    tr("オフ    オンにする"),
                    Control::Device(Action::Bluetooth(true)),
                ),
                None => (fallback, Control::Readout),
            };
            row(5, format!("Bluetooth    {label}"), action);
            if data.is_some_and(|d| d.manager) {
                row(
                    6,
                    tr("Bluetooth 機器の設定…").into(),
                    Control::BluetoothSettings,
                );
            } else {
                row(
                    6,
                    tr("機器の設定には blueman が必要です").into(),
                    Control::Readout,
                );
            }
            row(
                7,
                if self.failed {
                    tr("変更できませんでした    再取得")
                } else {
                    tr("状態を更新")
                }
                .into(),
                Control::Device(Action::Refresh),
            );
        }
        for (i, name, value, adjust) in [
            (
                1,
                tr("音量"),
                sound.map(|s| s.0),
                Action::Volume as fn(bool) -> Action,
            ),
            (
                3,
                tr("画面の明るさ"),
                data.and_then(|d| d.brightness),
                Action::Brightness,
            ),
        ] {
            if quick && i != 1 {
                break;
            }
            let y = top + i * row_height();
            let Some(value) = value else {
                tiles.push(Tile::new(
                    x,
                    y,
                    w,
                    format!("{name}    {fallback}"),
                    false,
                    Control::Readout,
                ));
                continue;
            };
            let b = row_height().min(w / 3);
            tiles.push(Tile::new(
                x,
                y,
                w - 2 * b,
                match (i, input) {
                    (1, Some(v)) if percentage(v).is_none() && !v.is_empty() => {
                        format!("{name}  {v}    {}", tr("0〜100 で入力"))
                    }
                    (1, Some("")) => format!("{name}  │  0–100    {}", tr("Esc 取消")),
                    (1, Some(v)) => format!("{name}  {v}│%    {}", tr("Enter 決定")),
                    (1, None) => format!("{name}    {value}%    {}", tr("数値入力…")),
                    _ => format!("{name}    {value}%"),
                },
                i == 1 && input.is_some(),
                if i == 1 {
                    Control::EditVolume
                } else {
                    Control::Readout
                },
            ));
            for (dx, label, up) in [(2, "−", false), (1, "＋", true)] {
                tiles.push(Tile::new(
                    x + w - dx * b,
                    y,
                    b,
                    label.into(),
                    false,
                    Control::Device(adjust(up)),
                ));
            }
        }
    }
}

#[test]
fn device_commands() {
    for (action,expected) in [
        (Action::SetVolume(37),"wpctl set-volume --limit 1.0 @DEFAULT_AUDIO_SINK@ 37%"),
        (Action::Volume(true),"wpctl set-volume --limit 1.0 @DEFAULT_AUDIO_SINK@ 5%+"),
        (Action::Volume(false),"wpctl set-volume --limit 1.0 @DEFAULT_AUDIO_SINK@ 5%-"),
        (Action::Mute,"wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle"),
        (Action::SetBrightness(62),"busctl --system call org.freedesktop.login1 /org/freedesktop/login1/session/auto org.freedesktop.login1.Session SetBrightness ssu backlight panel 62"),
        (Action::Brightness(false),"busctl --system call org.freedesktop.login1 /org/freedesktop/login1/session/auto org.freedesktop.login1.Session SetBrightness ssu backlight panel 45"),
        (Action::Bluetooth(false),"busctl --system set-property org.bluez /org/bluez/hci1 org.bluez.Adapter1 Powered b false"),
        (Action::Bluetooth(true),"busctl --system set-property org.bluez /org/bluez/hci1 org.bluez.Adapter1 Powered b true"),
    ]{
        let result=apply_with(action,|program,args|{
            assert_eq!(format!("{program} {}",args.join(" ")),expected);
            Some(String::new())
        },||Some(Backlight{name:"panel".into(),current:50,max:100}),||Some("/org/bluez/hci1".into()));
        assert_eq!(result,Some(()));
    }
    assert!(apply_with(Action::Brightness(true), |_, _| panic!(), || None, || None).is_none());
}

fn percentage(input: &str) -> Option<u8> {
    (input.len() <= 3).then_some(())?;
    input.parse::<u8>().ok().filter(|v| *v <= 100)
}

impl App {
    pub(crate) fn volume_key(&mut self, key: u32) -> bool {
        let Some(input) = self.shell.volume_input.as_mut() else {
            return false;
        };
        // XKB keycodes, including the numeric keypad.
        match key {
            9 => self.shell.volume_input = None,
            22 => {
                input.pop();
            }
            36 | 104 => {
                if let Some(value) = percentage(input) {
                    self.shell.volume_input = None;
                    self.shell.devices.request(Action::SetVolume(value));
                }
            }
            _ => {
                let digit = match key {
                    10..=18 => key - 9,
                    19 | 90 => 0,
                    79..=81 => key - 72,
                    83..=85 => key - 79,
                    87..=89 => key - 86,
                    _ => return true,
                };
                // Keep a fourth digit invalid instead of silently applying a prefix.
                if input.len() < 4 {
                    input.push((b'0' + digit as u8) as char);
                }
            }
        }
        self.dirty = true;
        true
    }
}

#[test]
fn volume_range() {
    for value in ["", "101", "999", "-1", "1000", "0001"] {
        assert_eq!(percentage(value), None);
    }
    for value in [0, 37, 100] {
        assert_eq!(percentage(&value.to_string()), Some(value));
    }
}

// Linux evdev codes with the XKB offset. Plain F1..F12 stay available.
fn media_action(key: u32) -> Option<Action> {
    Some(match key {
        121 => Action::Mute,
        122 | 123 => Action::Volume(key == 123),
        232 | 233 => Action::Brightness(key == 233),
        _ => return None,
    })
}

impl App {
    pub(crate) fn media_key(&mut self, key: u32) -> bool {
        if !self.power.direct {
            return false;
        }
        if let Some(action) = media_action(key) {
            self.shell.devices.request(action);
            return true;
        }
        #[cfg(feature = "kms")]
        if key == 107 {
            let p = self
                .seat
                .get_pointer()
                .unwrap()
                .current_location()
                .to_i32_floor();
            if let Some(i) = self.areas.iter().position(|a| a.contains(p)) {
                self.screenshot
                    .request(self.layout[i].0.clone(), &mut self.clipboard);
                self.dirty = true;
            }
            return true;
        }
        false
    }
}

#[test]
fn function_row() {
    assert_eq!(media_action(121), Some(Action::Mute));
    for up in [false, true] {
        assert_eq!(media_action(122 + up as u32), Some(Action::Volume(up)));
        assert_eq!(media_action(232 + up as u32), Some(Action::Brightness(up)));
    }
    for key in (67..=76).chain([95, 96]) {
        assert_eq!(media_action(key), None);
    }
}

#[test]
fn bluetooth_shortcut_contains_only_radio_and_manager() {
    let dev = Devices::default();
    for (powered, expected) in [
        (Some(true), Control::AskBluetoothOff),
        (Some(false), Control::Device(Action::Bluetooth(true))),
        (None, Control::Dismiss),
    ] {
        let rows = dev.bluetooth_rows(powered, true, false);
        assert_eq!(
            rows.iter().map(|r| r.1).collect::<Vec<_>>(),
            [Control::Dismiss, expected, Control::BluetoothSettings]
        );
    }
    assert_eq!(
        dev.bluetooth_rows(Some(true), false, false)[2].1,
        Control::Dismiss
    );
}

#[test]
fn status_menu_language_and_actions() {
    let devices = Devices::default();
    let english = crate::i18n::language() == "en";
    let bluetooth = devices.bluetooth_rows(Some(true), true, false);
    assert_eq!(
        bluetooth[1],
        (
            if english {
                "Turn Off…"
            } else {
                "オフにする…"
            },
            Control::AskBluetoothOff,
        )
    );
    let mut tiles = Vec::new();
    devices.tiles(
        &mut tiles,
        (40, 40).into(),
        outputs::Area::from_size((800, 600).into()),
        Some("37"),
        Some((28, true)),
        true,
    );
    let has = |action, text| {
        tiles
            .iter()
            .any(|tile| tile.action == action && tile.label.text == text)
    };
    assert!(has(
        Control::Device(Action::Mute),
        if english { "Unmute" } else { "消音を解除" }
    ));
    assert!(has(
        Control::EditVolume,
        if english {
            "Volume  37│%    Enter to apply"
        } else {
            "音量  37│%    Enter 決定"
        }
    ));
}

#[cfg(feature = "smoke-test")]
impl Devices {
    pub(super) fn panel_fixture(&mut self) {
        self.data = Some(Snapshot {
            brightness: Some(58),
            battery: Some("84%".into()),
            bluetooth: Some(true),
            manager: false,
        });
    }
}
