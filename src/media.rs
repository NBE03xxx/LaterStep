//! Ephemeral volume controls. IDs belong to a single bridge connection, never to a pin.
use super::*;
use crate::i18n::tr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Op {
    Open,
    Disks,
    Menu,
    Properties,
    Ask,
    Remove,
    List,
    ConfirmCopy,
    Copy,
}

#[derive(Default)]
pub struct Media {
    items: Vec<Volume>,
    pub(super) copy: Option<(u32, String)>,
}
struct Volume {
    id: u32,
    name: String,
    icon: String,
    mounted: bool,
    unrecognized: Option<DeviceInfo>,
    usage: Option<(u8, String)>,
}
struct DeviceInfo {
    encrypted: bool,
    size: String,
}
impl Volume {
    fn detail(&self) -> String {
        if let Some(info) = &self.unrecognized {
            let state = tr(if info.encrypted {
                "暗号化されたメディア"
            } else {
                "ファイルシステムを認識できません"
            });
            return if info.size.is_empty() {
                state.into()
            } else {
                format!("{state}  ·  {}", info.size)
            };
        }
        self.usage
            .as_ref()
            .map(|(_, s)| s.clone())
            .unwrap_or_else(|| {
                tr(if self.mounted {
                    "容量情報なし"
                } else {
                    "未マウント"
                })
                .into()
            })
    }
}

impl Media {
    pub(super) fn detail(&self, id: u32) -> Option<String> {
        self.get(id).map(Volume::detail)
    }
    fn get(&self, id: u32) -> Option<&Volume> {
        self.items.iter().find(|v| v.id == id)
    }
    fn update(&mut self, fields: &[&str]) {
        let mut next = Vec::new();
        for f in fields.chunks_exact(4) {
            let Ok(id) = f[0].parse() else { continue };
            let unrecognized = match f[3].split_once(':') {
                Some((kind @ ("unknown" | "encrypted"), size)) => Some(DeviceInfo {
                    encrypted: kind == "encrypted",
                    size: size.into(),
                }),
                None if matches!(f[3], "0" | "1") => None,
                _ => continue,
            };
            let mounted = f[3] == "1";
            let usage = self
                .get(id)
                .filter(|_| mounted)
                .and_then(|v| v.usage.clone());
            next.push(Volume {
                id,
                name: f[1].into(),
                icon: f[2].into(),
                mounted,
                unrecognized,
                usage,
            });
        }
        self.items = next;
    }
    pub(super) fn menu(&self, tiles: &mut Vec<Tile>, p: Pos, area: outputs::Area, id: u32, op: Op) {
        use Control::{Dismiss, Media, Readout};
        use Op::*;
        let w = scaled_menu_width(400, area.size.w);
        let x = p.x.clamp(area.loc.x, area.loc.x + (area.size.w - w).max(0));
        let volume = self.get(id);
        panels::title(
            tiles,
            (x, p.y).into(),
            w,
            volume.map_or(tr("リムーバブルメディア"), |v| &v.name),
            Dismiss,
        );
        let mut y = p.y;
        let mut row = |label: &str, action| {
            y += row_height();
            tiles.push(Tile::new(x, y, w, label.into(), false, action));
        };
        if op == List {
            for v in &self.items {
                row(&v.name, Media(v.id, Menu));
            }
        } else if let Some(v) = volume {
            row(&v.detail(), Readout);
            match op {
                Ask => {
                    row(tr("この機器の全ボリュームを取り外しますか？"), Readout);
                    row(tr("キャンセル"), Dismiss);
                    row(tr("安全に取り外す"), Media(id, Remove));
                }
                ConfirmCopy => {
                    row(tr("このボリュームにコピーしますか？"), Readout);
                    row(tr("キャンセル"), Dismiss);
                    row(tr("コピー"), Media(id, Copy));
                }
                Properties => {
                    row(
                        &format!(
                            "{}  ·  {}",
                            tr(match v.icon.as_str() {
                                "media-flash" => "SD カード",
                                "drive-optical" => "光学メディア",
                                "drive-harddisk-solidstate" => "外付け SSD",
                                "drive-harddisk-usb" => "USB ドライブ",
                                _ => "USB メモリ",
                            }),
                            tr(if v.unrecognized.is_some() {
                                "機器全体"
                            } else if v.mounted {
                                "マウント済み"
                            } else {
                                "未マウント"
                            })
                        ),
                        Readout,
                    );
                    row(tr("戻る"), Media(id, Menu));
                }
                _ => {
                    if v.unrecognized.is_some() {
                        row(tr("初期化するとデータが消えます"), Readout);
                        row(tr("ディスクユーティリティで開く…"), Media(id, Disks));
                    } else {
                        row(tr("開く"), Media(id, Open));
                    }
                    row(tr("安全に取り外す…"), Media(id, Ask));
                    row(tr("プロパティ"), Media(id, Properties));
                }
            }
        }
    }
}

impl App {
    pub(super) fn media_event(&mut self, line: &str) -> bool {
        let mut fields = line.split('\t');
        match fields.next() {
            Some("media") => {
                self.shell.media.update(&fields.collect::<Vec<_>>());
                if let Some(CenterPage::Media(id, _)) = self.shell.center {
                    if self.shell.media.items.is_empty()
                        || (id != 0 && self.shell.media.get(id).is_none())
                    {
                        self.shell.dismiss_menu();
                    }
                }
            }
            Some("capacity") => {
                if let (Some(id), Some(percent), Some(used), Some(free)) = (
                    fields.next().and_then(|s| s.parse().ok()),
                    fields.next().and_then(|s| s.parse::<u8>().ok()),
                    fields.next(),
                    fields.next(),
                ) {
                    if let Some(v) = self.shell.media.items.iter_mut().find(|v| v.id == id) {
                        v.usage = Some((
                            percent.min(100),
                            format!("{} {used}  ·  {} {free}", tr("使用中"), tr("空き")),
                        ));
                    }
                }
            }
            Some("media-result") => self.local_notice(
                "リムーバブルメディア",
                match fields.next() {
                    Some("safe") => "安全に取り外せます",
                    Some("busy") => "使用中です。ファイルを閉じて再試行してください",
                    Some("missing-disks") => "「ディスク」（gnome-disk-utility）が必要です",
                    Some("unsupported") => "この機器はファイルマネージャーで確認してください",
                    Some("handed") => "ファイルのコピーをファイルマネージャーに依頼しました",
                    _ => "操作できません。接続と権限を確認してください",
                },
            ),
            _ => return false,
        }
        self.dirty = true;
        true
    }

    // Fixed corners use the outer output and the panel on that edge for reveal.
    pub(super) fn media_panel(&self) -> edge::Panel {
        use placement::Edge::*;
        match self.preferences.current.media {
            "tl" => self.layout().at(Left),
            "tr" => self.layout().at(Right),
            "br" if self.areas.len() > 1 => self.layout().at(Right),
            "bl" | "br" => self.layout().at(Bottom),
            _ => Running,
        }
    }

    pub(super) fn media_tiles(&self, tiles: &mut Vec<Tile>) {
        let items = &self.shell.media.items;
        let settings = self.preferences.current;
        if items.is_empty() || settings.media == "off" || self.areas.is_empty() {
            return;
        }
        let track = self.track(Running);
        let corner = Rectangle::new(
            self.layout().corner_pos(&self.areas, side()),
            (side(), side()).into(),
        );
        let clear = |pos: Pos| {
            let rect = Rectangle::new(pos, (side(), side()).into());
            self.areas.iter().any(|a| a.contains_rect(rect))
                && !(self.reveal.shown == Some(edge::Panel::Desktop) && rect.overlaps(corner))
                && !tiles.iter().any(|t| !t.in_menu && t.rect.overlaps(rect))
        };
        let mut slots = Vec::new();
        let fixed = match settings.media {
            "tl" => Some(0),
            "tr" => Some(1),
            "bl" => Some(2),
            "br" => Some(3),
            _ => None,
        };
        if let Some(index) = fixed {
            let mut layout = self.layout();
            layout.corner = index;
            let origin = layout.corner_pos(&self.areas, side());
            let area = self.menu_area(origin);
            let dx = if index % 2 == 0 { side() } else { -side() };
            let dy = if index < 2 { side() } else { -side() };
            let bottom = self.layout().get(self.media_panel()).edge == placement::Edge::Bottom;
            let (columns, rows) = (area.size.w / side(), area.size.h / side());
            let (depth, span) = if bottom {
                (rows, columns)
            } else {
                (columns, rows)
            };
            'rows: for col in 0..depth {
                for along in 0..span {
                    let (x, y) = if bottom { (along, col) } else { (col, along) };
                    let pos = origin + Pos::from((dx * x, dy * y));
                    if clear(pos) {
                        slots.push(pos);
                    }
                    if slots.len() == items.len() {
                        break 'rows;
                    }
                }
            }
        } else {
            let count = track.length / side();
            let mut track = track;
            let adjacent = settings.media == "start";
            let occupied = tiles
                .iter()
                .filter(|t| !t.in_menu && t.action.panel() == Some(Running))
                .map(|t| track.local(t.rect.loc).0 + track.offset + side())
                .max()
                .unwrap_or(track.offset.min(track.length - side()));
            track.offset = 0;
            // Start immediately after the last visible running icon, even on a shifted strip.
            let first = if adjacent {
                occupied.min(track.length)
            } else {
                track.length - side()
            };
            let positions = std::iter::successors(Some(first), |x| Some(x + side()))
                .take_while(|x| *x <= track.length - side())
                .chain(
                    (1..=count)
                        .map(|n| first - n * side())
                        .take_while(|x| *x >= 0),
                );
            slots.extend(
                positions
                    .map(|x| track.pos(x, 0))
                    .filter(|&p| clear(p))
                    .take(items.len()),
            );
            if slots.is_empty() {
                // Keep a single list reachable on a full edge.
                if let Some(pos) = (1..track.columns as i32)
                    .flat_map(|col| (0..count).rev().map(move |i| track.pos(i * side(), col)))
                    .find(|&p| clear(p))
                {
                    slots.push(pos);
                }
            }
        }
        let available = slots.len();
        for (index, pos) in slots.into_iter().enumerate() {
            let mut tile = if index + 1 == available && available < items.len() {
                Tile::icon(
                    Control::Media(0, Op::List),
                    "drive-removable-media".into(),
                    0,
                    tr("リムーバブルメディア").into(),
                    false,
                )
            } else {
                let v = &items[index];
                let mut t = Tile::icon(
                    Control::Media(
                        v.id,
                        if v.unrecognized.is_some() {
                            Op::Menu
                        } else {
                            Op::Open
                        },
                    ),
                    v.icon.clone(),
                    0,
                    v.name.clone(),
                    false,
                );
                t.label.usage = v.usage.as_ref().map(|v| v.0);
                t
            };
            tile.label.pin_background = true;
            tile.rect.loc = pos;
            tiles.push(tile);
        }
    }
    pub(super) fn media_action(
        &mut self,
        id: u32,
        op: Op,
        anchor: Pos,
        copy: Option<(u32, String)>,
    ) {
        if self.lock.active
            || self.preferences.current.media == "off"
            || (id != 0 && self.shell.media.get(id).is_none())
        {
            return;
        }
        let payload;
        let (command, data) = match op {
            Op::Open => ("open", "-"),
            Op::Disks => ("disks", "-"),
            Op::Remove => ("remove", "-"),
            Op::Copy => {
                let Some((target, data)) = copy else { return };
                if target != id {
                    return;
                }
                payload = data;
                ("copy", payload.as_str())
            }
            _ => {
                if matches!(op, Op::Menu | Op::Properties) {
                    self.shell.tray.media_command(id, "refresh", "-");
                }
                self.shell.center = Some(CenterPage::Media(id, op));
                self.shell.menu = Some(anchor);
                return;
            }
        };
        if !self.shell.tray.media_command(id, command, data) {
            self.local_notice(
                "リムーバブルメディア",
                "操作できません。接続と権限を確認してください",
            );
        }
    }
    pub(crate) fn media_drop(&mut self, id: u32, p: Pos, data: Vec<u8>) {
        if self.lock.active
            || self.shell.menu.is_some()
            || self.shell.launcher.is_some()
            || self.control(p) != Some(Control::Media(id, Op::Open))
        {
            return;
        }
        if !self.shell.media.get(id).is_some_and(|v| v.mounted) {
            self.local_notice(
                "リムーバブルメディア",
                "先にメディアを開いてからドロップしてください",
            );
        } else if data.is_empty() || data.len() > 16384 {
            self.local_notice(
                "リムーバブルメディア",
                "ファイルマネージャーからコピーしてください",
            );
        } else {
            self.shell.media.copy = Some((id, gio::glib::base64_encode(&data).to_string()));
            self.media_action(id, Op::ConfirmCopy, p, None);
        }
        self.dirty = true;
    }
}

#[cfg(feature = "smoke-test")]
impl App {
    pub(crate) fn check_media(&mut self, time: u32) {
        use Control::Media;
        let initial = self.preferences.current;
        let pins = self.shell.pins.0.clone();
        self.media_event(
            "media\t1\tDemo\tdrive-removable-media-usb\t1\t2\tBackup\tdrive-harddisk-solidstate\t0",
        );
        self.media_event("capacity\t1\t25\t1 GB\t3 GB");
        for mode in ["end", "start", "tl", "tr", "bl", "br", "off"] {
            self.preferences.current.media = mode;
            self.dirty = true;
            let tiles = self.panels();
            let devices: Vec<_> = tiles
                .iter()
                .filter(|t| matches!(t.action, Media(..)))
                .collect();
            if mode == "off" {
                assert!(devices.is_empty());
                continue;
            }
            assert_eq!(devices.len(), 2);
            for t in &devices {
                assert!(tiles
                    .iter()
                    .all(|u| u.action == t.action || !u.rect.overlaps(t.rect)));
                assert_eq!(
                    self.control(t.rect.loc + Pos::from((10, 10))),
                    Some(t.action)
                );
            }
            assert_eq!(devices[0].label.usage, Some(25));
            if mode == "end" {
                let at = devices[0].rect.loc + Pos::from((10, 10));
                let menu = self.secondary(devices[0].action, false);
                self.activate(menu, at, time);
                assert!(self.panels().iter().any(|t| t.action == Media(1, Op::Ask)));
                self.activate(Media(1, Op::Ask), at, time);
                assert!(self
                    .panels()
                    .iter()
                    .any(|t| t.action == Media(1, Op::Remove)));
                self.activate(Control::Dismiss, at, time);
                self.media_drop(1, at, b"file:///tmp/example".to_vec());
                assert!(self.panels().iter().any(|t| t.action == Media(1, Op::Copy)));
                self.media_event("media");
                assert!(self.shell.menu.is_none() && self.shell.media.copy.is_none());
                self.media_event("media\t1\tDemo\tdrive-removable-media-usb\t1\t2\tBackup\tdrive-harddisk-solidstate\t0");
                self.media_event("capacity\t1\t25\t1 GB\t3 GB");
            }
        }
        self.preferences.current = initial;
        self.media_event("media\t3\tTest USB\tdrive-removable-media-usb\tunknown:32 GB");
        let tile = self
            .panels()
            .into_iter()
            .find(|t| t.action == Media(3, Op::Menu))
            .unwrap();
        assert_eq!(self.secondary(tile.action, false), tile.action);
        let at = tile.rect.loc + Pos::from((10, 10));
        self.activate(tile.action, at, time);
        let items = self.panels();
        assert!(items.iter().any(|t| t.action == Media(3, Op::Disks)));
        assert!(!items
            .iter()
            .any(|t| matches!(t.action, Media(3, Op::Open | Op::Copy))));
        assert!(self.shell.media.detail(3).unwrap().contains("32 GB"));
        self.media_event("media\t4\tTest USB\tdrive-removable-media-usb\t0");
        assert!(self.shell.menu.is_none());
        assert!(self.panels().iter().any(|t| t.action == Media(4, Op::Open)));
        self.media_event(
            "media\t1\tDemo\tdrive-removable-media-usb\t1\t2\tBackup\tdrive-harddisk-solidstate\t0",
        );
        self.preferences.current.panels = edge::Mode::Auto;
        assert!(!self.panels().iter().any(|t| matches!(t.action, Media(..))));
        self.reveal.shown = Some(Running);
        assert!(self.panels().iter().any(|t| matches!(t.action, Media(..))));
        self.reveal.shown = Some(edge::Panel::Desktop);
        self.preferences.current.panels = edge::Mode::Always;
        let tiles = self.panels();
        let shortcut = tiles.iter().find(|t| t.action == Control::Desktop).unwrap();
        assert!(tiles
            .iter()
            .filter(|t| matches!(t.action, Media(..)))
            .all(|t| !t.rect.overlaps(shortcut.rect)));
        self.reset_reveal();
        let many = (1..=100)
            .map(|i| format!("\t{i}\tDemo\tmedia-flash\t1"))
            .collect::<String>();
        self.media_event(&format!("media{many}"));
        assert!(self.panels().iter().any(|t| t.action == Media(0, Op::List)));
        self.preferences.current = initial;
        self.media_event("media");
        assert_eq!(self.shell.pins.0, pins);
        println!("PASS media layout, capacity, removal and copy confirmations, disconnect and pin preservation");
    }
}
