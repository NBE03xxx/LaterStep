//! Shared square panel chrome and split-pane controls.
use super::*;
use crate::i18n::tr;
use Control::*;

#[derive(Default, Clone, Copy, Debug, Hash, Eq, PartialEq)]
pub enum Section {
    #[default]
    Quick,
    Connection,
    Sound,
    Input,
    Power,
    Notices,
    Appearance,
}

#[derive(Clone, Copy, Debug, Hash, Eq, PartialEq)]
pub enum Slider {
    Sound,
    Light,
}
impl Slider {
    pub(super) fn track(width: i32, h: i32) -> (i32, i32) {
        let margin = (if crate::i18n::language() == "en" {
            h * 3
        } else {
            h * 2
        })
        .min(width / 3);
        (margin, (width - margin * 2 - 1).max(1))
    }
    fn value(self, x: i32, w: i32, h: i32) -> u8 {
        let (start, len) = Self::track(w, h);
        (((x - start).clamp(0, len) * 100 + len / 2) / len).max(if self == Self::Light {
            5
        } else {
            0
        }) as u8
    }
}
#[derive(Clone, Copy)]
pub(super) struct Adjustment {
    kind: Slider,
    rect: outputs::Area,
    value: u8,
}

pub(super) fn title(rows: &mut Vec<Tile>, p: Pos, w: i32, name: &str, close: Control) {
    let h = row_height();
    let button = h.min(w / 2);
    let mut heading = Tile::new(p.x, p.y, w - button, name.into(), true, Readout);
    heading.label.heading_buttons = Some(button);
    rows.push(heading);
    rows.push(Tile::new(
        p.x + w - button,
        p.y,
        button,
        "×".into(),
        true,
        close,
    ));
}

impl App {
    pub(crate) fn start_slider(&mut self, action: Control, p: Pos) -> bool {
        let Adjust(kind) = action else { return false };
        let Some(t) = self
            .visible_rows(self.menu_rows())
            .into_iter()
            .find(|t| t.action == action && t.rect.contains(p))
        else {
            return false;
        };
        let (a, len) = Slider::track(t.rect.size.w, t.rect.size.h);
        let dx = p.x - t.rect.loc.x;
        if dx < a - 4 || dx > a + len + 4 {
            return true;
        }
        self.shell.nav.drag = Some(Adjustment {
            kind,
            rect: t.rect,
            value: kind.value(p.x - t.rect.loc.x, t.rect.size.w, t.rect.size.h),
        });
        self.dirty = true;
        true
    }
    pub(crate) fn slide(&mut self, p: Pos, finish: bool) -> bool {
        let Some(d) = &mut self.shell.nav.drag else {
            return false;
        };
        d.value = d
            .kind
            .value(p.x - d.rect.loc.x, d.rect.size.w, d.rect.size.h);
        if finish {
            let request = match d.kind {
                Slider::Sound => devices::Action::SetVolume(d.value),
                Slider::Light => devices::Action::SetBrightness(d.value),
            };
            self.shell.nav.drag = None;
            self.shell.devices.request(request);
        }
        self.dirty = true;
        true
    }

    pub(super) fn system_launcher(&self, rows: &mut Vec<Tile>, p: Pos, area: outputs::Area) {
        let w = scaled_menu_width(310, area.size.w);
        let x = p.x.clamp(area.loc.x, area.loc.x + area.size.w - w);
        let h = row_height();
        title(rows, (x, p.y).into(), w, "LaterStep", Dismiss);
        let n = workspace::count() as i32;
        let cols = (w / h).clamp(1, n);
        let count = (n + cols - 1) / cols;
        let mut line =
            |y: i32, text: String, c| rows.push(Tile::new(x, p.y + y * h, w, text, false, c));
        line(2 + count, tr("アプリを検索    Super").into(), SearchApps);
        // Keep Search, Down, Right as the shortcut to categories.
        for (i, (name, action)) in [
            ("アプリケーション  ›", Applications(0)),
            ("コントロールセンター  ›", Center),
            ("ターミナルを開く", Terminal),
            ("その他  ›", More),
            ("ヘルプ", Help),
        ]
        .into_iter()
        .enumerate()
        {
            line(3 + count + i as i32, tr(name).into(), action);
        }
        line(
            1,
            format!("{}  ›", appearance::desktop().name(self.workspace)),
            Spaces,
        );
        for i in 0..n {
            let m = cols.min(n - i / cols * cols);
            let edge = |j: i32| x + w * j / m;
            let j = i % cols;
            let mut t = Tile::new(
                edge(j),
                p.y + (2 + i / cols) * h,
                edge(j + 1) - edge(j),
                (i + 1).to_string(),
                i as usize == self.workspace,
                Switch(i as usize),
            );
            t.label.calendar_cell = true;
            rows.push(t);
        }
        for (i, (label, c)) in [
            ("画面をロック", LockScreen),
            ("電源とログアウト  ›", PowerMenu),
        ]
        .into_iter()
        .enumerate()
        {
            rows.push(Tile::new(
                x,
                p.y + (8 + count + i as i32) * h,
                w,
                tr(label).into(),
                false,
                c,
            ));
        }
        for t in rows {
            t.label.symbol = match t.action {
                SearchApps => Some(Symbol::Search),
                Applications(_) => Some(Symbol::Grid),
                Center => Some(Symbol::Mixer),
                More => Some(Symbol::More),
                Help => Some(Symbol::Help),
                LockScreen => Some(Symbol::Lock),
                PowerMenu => Some(Symbol::Power),
                Terminal => Some(Symbol::Terminal),
                Spaces => Some(Symbol::Screen),
                _ => None,
            };
        }
    }

    pub(super) fn center_panel(&self, rows: &mut Vec<Tile>, p: Pos, area: outputs::Area) {
        use Section::*;
        let w = scaled_menu_width(594, area.size.w);
        let h = row_height();
        let x = p.x.clamp(area.loc.x, area.loc.x + area.size.w - w);
        let left = (w * 3 / 8).min(h * 7);
        let right = w - left;
        let s = &self.shell.status;
        let section = self.shell.nav.section;
        let power_open = self.shell.nav.power_open;
        let dev = &self.shell.devices;
        let unavailable = tr("利用不可");
        let mut items = Vec::new();
        let details = |title: &str, value: &str, c: Control| {
            (
                tr(title).to_owned(),
                c,
                None,
                Some((value.to_owned(), c.selectable())),
            )
        };
        if matches!(section, Quick | Sound) {
            for (kind, name, value) in [
                (Slider::Sound, "音量", s.sound.map(|v| v.0)),
                (Slider::Light, "明るさ", dev.brightness()),
            ] {
                let v = self
                    .shell
                    .nav
                    .drag
                    .filter(|d| d.kind == kind)
                    .map(|d| d.value as u32)
                    .or(value);
                items.push(match v {
                    Some(v) => (
                        tr(name).to_string(),
                        Adjust(kind),
                        Some(v.min(100) as u8),
                        None,
                    ),
                    None => details(name, unavailable, Readout),
                });
            }
        }
        if matches!(section, Quick | Connection) {
            items.push(details(
                "ネットワーク",
                tr(s.network_label()),
                Status(status::Item::Network),
            ));
            let radio = dev
                .radio()
                .or(s.bluetooth)
                .map_or(unavailable, |on| tr(if on { "オン" } else { "オフ" }));
            items.push(details("Bluetooth", radio, Status(status::Item::Bluetooth)));
        }
        if matches!(section, Quick | Input) {
            items.push(details("日本語入力", self.shell.ime.mode_name(), ImeMenu));
        }
        if matches!(section, Quick | Power) {
            let profile = s.profile_name();
            items.push(details(
                "電源モード",
                profile.unwrap_or(unavailable),
                if profile.is_some() {
                    Status(status::Item::Battery)
                } else {
                    Readout
                },
            ));
        }
        let mut add = |name: &str, c| items.push((name.to_owned(), c, None, None));
        match section {
            Quick => {
                if self.cast.active {
                    add(tr("画面共有を停止"), StopCast);
                }
                if !self.shell.pins.0[pins::GLOBAL]
                    .iter()
                    .any(|id| id == pins::CENTER)
                {
                    add(tr("Dock に追加"), PinCenter);
                }
                add(tr("デバイス設定  ›"), Devices);
                add(tr("ヘルプ"), Help);
            }
            Connection => {
                add(tr("ネットワークの詳細設定…"), NetworkSettings);
                if dev.manager_ready() {
                    add(tr("Bluetooth 機器の設定…"), BluetoothSettings);
                }
            }
            Sound => {
                add(tr("音量の数値入力  ›"), EditVolume);
                add(tr("デバイス設定  ›"), Devices);
            }
            Input => add(tr("Mozc の設定…"), ImeSettings),
            Power => add(tr("デバイス設定  ›"), Devices),
            Notices => {
                if s.inbox.available() && !self.cast.active && !self.cast.asking() {
                    items.push(details(
                        "通知",
                        &s.inbox.count(),
                        Notice(notifications::Action::Open(0)),
                    ));
                } else {
                    add(unavailable, Readout);
                }
            }
            Appearance => {
                if self.preferences.open {
                    add(tr("デスクトップ設定…"), Readout);
                } else {
                    items.push(details(
                        "外観",
                        tr(if self.preferences.design.style.dark {
                            "ダーク"
                        } else {
                            "ライト"
                        }),
                        ToggleMode,
                    ));
                }
            }
        }
        if dev.failed() {
            items.push((
                tr("変更できませんでした    再取得").into(),
                RetryDevices,
                None,
                None,
            ));
        }
        let cats = [
            (Quick, "よく使う項目"),
            (Connection, "接続"),
            (Sound, "音と画面"),
            (Input, "入力"),
            (Power, "電源管理"),
            (Notices, "通知"),
            (Appearance, "外観"),
        ];
        title(
            rows,
            (x, p.y).into(),
            w,
            tr("コントロールセンター"),
            Dismiss,
        );
        for (i, (tab, name)) in cats.into_iter().enumerate() {
            let y = p.y + (1 + i as i32 + i32::from(i > 0)) * h;
            let mut tile = Tile::new(
                x,
                y,
                left,
                tr(name).into(),
                !power_open && tab == section,
                SelectSection(tab),
            );
            tile.label.symbol = Some(match tab {
                Quick => Symbol::Mixer,
                Connection => Symbol::Network,
                Sound => Symbol::Sound,
                Input => Symbol::Keyboard,
                Power => Symbol::Battery,
                Notices => Symbol::Bell,
                Appearance => Symbol::Contrast,
            });
            rows.push(tile);
            if tab == Quick {
                let mut settings = Tile::new(
                    x,
                    p.y + 2 * h,
                    left,
                    tr("デスクトップ設定").into(),
                    false,
                    Preferences,
                );
                settings.label.symbol = Some(Symbol::Screen);
                rows.push(settings);
            }
        }
        let n = items.len().max(cats.len() + 3);
        let mut battery = Tile::new(
            x,
            p.y + (n as i32 - 1) * h,
            left,
            dev.battery_label().into(),
            false,
            Readout,
        );
        battery.label.symbol = Some(Symbol::Battery);
        rows.push(battery);
        if !power_open {
            for (i, (name, c, v, detail)) in items.into_iter().enumerate() {
                let mut t = Tile::new(x + left, p.y + (1 + i as i32) * h, right, name, false, c);
                t.label.detail = detail;
                t.label.status = None;
                t.label.height = h;
                t.rect.size.h = h;
                t.label.slider = v;
                rows.push(t);
            }
        }
        let y = p.y + n as i32 * h;
        for (start, end, name, c, symbol) in [
            (x, x + left / 2, "ロック", LockScreen, Symbol::Lock),
            (x + left / 2, x + left, "電源", PowerMenu, Symbol::Power),
        ] {
            let mut tile = Tile::new(
                start,
                y,
                end - start,
                tr(name).into(),
                power_open && c == PowerMenu,
                c,
            );
            tile.label.symbol = Some(symbol);
            rows.push(tile);
        }
        if power_open {
            let actions = self.power_rows();
            let top = y - (actions.len() as i32 - 1) * h;
            for (i, (label, action)) in actions.into_iter().enumerate() {
                rows.push(Tile::new(
                    x + left,
                    top + i as i32 * h,
                    right,
                    label.into(),
                    false,
                    action,
                ));
            }
        }
    }
}
// Small monochrome pictograms, in a 20-unit square.
#[derive(Clone, Copy, Debug, Hash, Eq, PartialEq)]
pub(super) enum Symbol {
    Grid,
    Search,
    Mixer,
    Terminal,
    More,
    Help,
    Lock,
    Power,
    Screen,
    Keyboard,
    Sound,
    Bell,
    Network,
    Contrast,
    Battery,
}
impl Symbol {
    pub(super) fn draw(self, cr: &cairo::Context, h: i32) {
        use std::f64::consts::{PI, TAU};
        cr.save().unwrap();
        let unit = h as f64 / 32.;
        cr.translate(8. * unit, 6. * unit);
        cr.scale(unit, unit);
        cr.set_line_width(1.65);
        cr.set_line_join(cairo::LineJoin::Round);
        cr.set_line_cap(cairo::LineCap::Round);
        let line = |points: &[(i32, i32)]| {
            cr.new_sub_path();
            for &(x, y) in points {
                cr.line_to(x as f64, y as f64);
            }
        };
        match self {
            Self::Grid => {
                for x in [2., 11.] {
                    for y in [2., 11.] {
                        cr.rectangle(x, y, 6., 6.);
                    }
                }
            }
            Self::Search => {
                cr.arc(8., 8., 6., 0., TAU);
                line(&[(13, 13), (18, 18)]);
            }
            Self::Mixer => {
                for (x, y) in [(4, 6), (10, 13), (16, 8)] {
                    line(&[(x, 2), (x, y - 2)]);
                    line(&[(x, y + 2), (x, 18)]);
                    cr.rectangle((x - 2) as f64, (y - 2) as f64, 4., 4.);
                }
            }
            Self::Terminal => {
                cr.rectangle(1., 3., 18., 14.);
                line(&[(5, 7), (8, 10), (5, 13)]);
                line(&[(11, 13), (15, 13)]);
            }
            Self::Help => {
                cr.arc(10., 10., 8., 0., TAU);
                cr.new_sub_path();
                cr.arc(10., 8., 3., PI, 2.5 * PI);
                cr.line_to(10., 12.);
                line(&[(10, 14), (10, 15)]);
            }
            Self::More => {
                for x in [3., 10., 17.] {
                    cr.rectangle(x - 1., 9., 2., 2.);
                }
            }
            Self::Lock => {
                cr.arc(10., 8., 5., PI, TAU);
                cr.rectangle(3., 8., 14., 10.);
                line(&[(10, 12), (10, 14)]);
            }
            Self::Power => {
                cr.arc(10., 11., 7., -0.29 * PI, 1.29 * PI);
                line(&[(10, 1), (10, 10)]);
            }
            Self::Screen => {
                cr.rectangle(1., 3., 18., 11.);
                line(&[(10, 14), (10, 18)]);
                line(&[(5, 18), (15, 18)]);
            }
            Self::Keyboard => {
                cr.rectangle(1., 4., 18., 12.);
                for x in [5, 10, 15] {
                    line(&[(x, 8), (x, 9)]);
                }
                line(&[(6, 12), (14, 12)]);
            }
            Self::Sound => {
                line(&[(2, 7), (6, 7), (10, 3), (10, 17), (6, 13), (2, 13), (2, 7)]);
                for r in [5., 8.] {
                    cr.new_sub_path();
                    cr.arc(10., 10., r, -0.75, 0.75);
                }
            }
            Self::Bell => {
                cr.arc(10., 9., 6., PI, TAU);
                cr.line_to(17., 15.);
                cr.line_to(3., 15.);
                cr.close_path();
                line(&[(9, 18), (11, 18)]);
            }
            Self::Network => {
                for r in [2., 7., 12.] {
                    cr.new_sub_path();
                    cr.arc(10., 17., r, 1.25 * PI, 1.75 * PI);
                }
            }
            Self::Contrast => {
                cr.arc(10., 10., 8., 0., TAU);
                cr.stroke().unwrap();
                cr.arc(10., 10., 8., 0.5 * PI, 1.5 * PI);
                cr.fill().unwrap();
            }
            Self::Battery => {
                cr.rectangle(1., 5., 15., 10.);
                line(&[(19, 8), (19, 12)]);
                line(&[(5, 8), (5, 12)]);
                line(&[(8, 8), (8, 12)]);
            }
        }
        cr.stroke().unwrap();
        cr.restore().unwrap();
    }
}

#[test]
fn slider_limits_and_scale() {
    for h in [24, 30, 38, 60] {
        let w = h * 12;
        let (a, len) = Slider::track(w, h);
        assert_eq!(Slider::Sound.value(a, w, h), 0);
        assert_eq!(Slider::Light.value(a - 50, w, h), 5);
        assert_eq!(Slider::Sound.value(a + len / 2, w, h), 50);
        assert_eq!(Slider::Light.value(w, w, h), 100);
    }
}
