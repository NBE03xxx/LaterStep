//! Navigation for compositor-owned lists. Actions are dispatched after the keyboard lock is released.
use super::*;
use crate::i18n::tr;
use Control::*;

#[derive(Default)]
pub(super) struct Navigation {
    pub power_open: bool,
    // Keep the original menu anchor for Back, even while a detail page is open.
    pub detail_anchor: Option<Pos>,
    pub section: panels::Section,
    pub drag: Option<panels::Adjustment>,
    pub page: Option<Control>,
    pub selected: Option<Control>,
    pub offset: i32,
    pub parents: Vec<Control>,
    pub category_page: usize,
}

impl Shell {
    pub(crate) fn pointer_menu(&mut self) {
        self.nav.selected = None;
    }
}
impl Control {
    pub(super) fn selectable(self) -> bool {
        !matches!(self, Dismiss | Readout | Hint)
    }
    fn opens_page(self) -> bool {
        matches!(
            self,
            Center
                | PowerMenu
                | Devices
                | Categories
                | Applications(_)
                | Group(_)
                | More
                | Status(status::Item::Network | status::Item::Battery | status::Item::Bluetooth)
                | ImeMenu
                | EditVolume
                | Spaces
                | ManageDock
                | PinWindows(_)
                | TraySub(_)
                | AskPower(_)
                | AskBluetoothOff
                | Notice(notifications::Action::Open(_))
        )
    }
}

impl App {
    // Keep only navigation destinations. Never replay an action (in particular
    // power confirmation, app launch or unpin) while stepping back.
    pub(super) fn menu_parent(&self, next: Control) -> Option<Control> {
        if self.shell.menu.is_none() || !next.opens_page() {
            return None;
        }
        if let Some(page) = self.shell.nav.page {
            return matches!(page, SystemMenu).then_some(page);
        }
        if let Some(page) = self.shell.center {
            return match page {
                CenterPage::Main => Some(Center),
                CenterPage::Power => Some(PowerMenu),
                CenterPage::Devices => Some(Devices),
                _ => None,
            };
        }
        if self.shell.pin_menu.is_some()
            || self.shell.window_target.is_some()
            || self.shell.clip_menu
        {
            return None;
        }
        if self.shell.app_page.is_some() {
            return matches!(next, Group(_)).then_some(Categories);
        }
        self.shell.menu.map(|_| Menu)
    }
    pub(crate) fn menu_key(&mut self, key: u32, time: u32) {
        let Some(anchor) = self.shell.menu else {
            return;
        };
        if self.shell.nav.drag.is_some() {
            if key == 9 {
                self.shell.nav.drag = None;
                self.dirty = true;
            }
            return;
        }
        if self.lock.active {
            return;
        }
        if matches!(key, 9 | 113) && self.shell.nav.power_open {
            self.activate(PowerMenu, anchor, time);
            self.shell.nav.selected = Some(PowerMenu);
            return;
        }
        if key == 71 && self.shell.app_page.is_some() {
            self.shell.request_reload();
            return;
        }
        let rows = self.menu_rows();
        if key == 9
            && matches!(
                self.shell.center,
                Some(CenterPage::Confirm(_) | CenterPage::BluetoothOff { .. })
            )
        {
            self.activate(Cancel, anchor, time);
            return;
        }
        if let Some(Adjust(kind)) = self.shell.nav.selected {
            if matches!(key, 113 | 114) {
                self.shell.devices.request(match kind {
                    panels::Slider::Sound => devices::Action::Volume(key == 114),
                    panels::Slider::Light => devices::Action::Brightness(key == 114),
                });
                return;
            }
        }
        if matches!(key, 9 | 113) {
            let back = if rows.iter().any(|t| t.action == TrayBack) {
                TrayBack
            } else if self
                .shell
                .pin_menu
                .as_ref()
                .is_some_and(|m| !m.group && m.page.is_some())
            {
                PinBack
            } else {
                self.shell.nav.parents.last().copied().unwrap_or(Dismiss)
            };
            self.activate(back, anchor, time);
            return;
        }
        let items: Vec<_> = rows.iter().filter(|t| t.action.selectable()).collect();
        if items.is_empty() {
            return;
        }
        let current = items
            .iter()
            .position(|t| Some(t.action) == self.shell.nav.selected);
        let last = items.len() - 1;
        let n = match key {
            110 => 0,
            115 => last,
            111 => current.map_or(last, |i| if i == 0 { last } else { i - 1 }),
            116 => current.map_or(0, |i| (i + 1) % items.len()),
            36 | 104 | 114 => {
                if let Some(i) = current {
                    let t = items[i];
                    if let SelectSection(section) = t.action {
                        self.activate(t.action, anchor, time);
                        self.shell.nav.selected = self
                            .visible_rows(self.menu_rows())
                            .iter()
                            .map(|item| item.action)
                            .find(|c| {
                                c.selectable()
                                    && !matches!(
                                        c,
                                        SelectSection(_) | Preferences | LockScreen | PowerMenu
                                    )
                            })
                            .or(Some(SelectSection(section)));
                        return;
                    }
                    if key != 114 || t.action.opens_page() {
                        let at = self
                            .displayed_menu()
                            .iter()
                            .find(|v| v.action == t.action)
                            .map(|v| v.rect.loc);
                        if let Some(at) = at {
                            self.activate(t.action, at, time);
                        }
                    }
                }
                return;
            }
            _ => return,
        };
        let target = items[n].rect;
        let area = self.menu_area(anchor);
        let top = rows
            .iter()
            .map(|t| t.rect.loc.y)
            .min()
            .unwrap_or(target.loc.y);
        let y = target.loc.y - top;
        self.shell.nav.offset = self
            .shell
            .nav
            .offset
            .min(y)
            .max(y + target.size.h - area.size.h);
        self.shell.nav.selected = Some(items[n].action);
        self.shell.hover = None;
        self.dirty = true;
    }

    pub(crate) fn menu_scroll(&mut self, p: Pos, steps: i32, time: u32) {
        if steps == 0 || self.shell.volume_input.is_some() || self.shell.nav.drag.is_some() {
            return;
        }
        let rows = self.menu_rows();
        let bounds = rows.iter().map(|t| t.rect).reduce(|a, b| a.merge(b));
        let mut rows = self.visible_rows(rows);
        self.cascade(&mut rows);
        if !rows.iter().any(|t| t.rect.contains(p)) {
            return;
        }
        if let Some(Month(n)) = self.shell.nav.page {
            self.activate(Month(n + steps.signum()), p, time);
        } else if self.shell.app_page.is_some() {
            let pages: Vec<_> = rows
                .iter()
                .filter_map(|t| {
                    if let Applications(i) = t.action {
                        Some(i)
                    } else {
                        None
                    }
                })
                .collect();
            if let [prev, next] = pages[..] {
                self.activate(Applications(if steps < 0 { prev } else { next }), p, time);
            }
        } else {
            let Some(bounds) = bounds else {
                return;
            };
            let max = (bounds.size.h - self.menu_area(p).size.h).max(0);
            if max == 0 {
                return;
            }
            self.shell.nav.offset = self
                .shell
                .nav
                .offset
                .saturating_add(steps.saturating_mul(row_height()))
                .clamp(0, max);
            self.shell.nav.selected = None;
            self.shell.hover = None;
            self.dirty = true;
        }
    }

    pub(super) fn menu_area(&self, p: Pos) -> outputs::Area {
        self.areas
            .iter()
            .find(|a| a.contains(p))
            .copied()
            .unwrap_or_else(|| Rectangle::from_size(self.shell.size))
    }
    pub(super) fn visible_rows(&self, mut rows: Vec<Tile>) -> Vec<Tile> {
        let Some(p) = self.shell.menu else {
            return rows;
        };
        let area = self.menu_area(p);
        let Some(bounds) = rows.iter().map(|t| t.rect).reduce(|a, b| a.merge(b)) else {
            return rows;
        };
        let room = (area.size.h - bounds.size.h).max(0);
        let top = (bounds.loc.y - area.loc.y).clamp(0, room) + area.loc.y;
        let scroll = self
            .shell
            .nav
            .offset
            .min((bounds.size.h - area.size.h).max(0));
        rows.retain_mut(|t| {
            t.rect.loc.y += top - bounds.loc.y - scroll;
            t.rect.loc.y >= area.loc.y && t.rect.loc.y + t.rect.size.h <= area.loc.y + area.size.h
        });
        rows
    }
}

impl App {
    fn classic_root(&self, rows: &mut Vec<Tile>, p: Pos, area: outputs::Area) {
        let w = scaled_menu_width(244, area.size.w);
        let x = p.x.clamp(area.loc.x, area.loc.x + area.size.w - w);
        let apps = if self.shell.app_page.is_some() {
            Categories
        } else {
            Applications(0)
        };
        panels::title(rows, (x, p.y).into(), w, "LaterStep", Dismiss);
        for (i, (text, action)) in [
            ("アプリを検索    Super", SearchApps),
            ("アプリケーション  ›", apps),
            ("ワークスペース  ›", Spaces),
            ("ターミナルを開く", Terminal),
            ("その他  ›", More),
            ("コントロールセンター  ›", Center),
            ("ヘルプ", Help),
            ("画面をロック", LockScreen),
            ("電源とログアウト  ›", PowerMenu),
        ]
        .into_iter()
        .enumerate()
        {
            rows.push(Tile::new(
                x,
                p.y + (i as i32 + 1) * row_height(),
                w,
                tr(text).into(),
                false,
                action,
            ));
        }
    }

    pub(super) fn displayed_menu(&self) -> Vec<Tile> {
        let mut rows = self.visible_rows(self.menu_rows());
        let mut parents = self.cascade(&mut rows);
        rows.append(&mut parents);
        #[cfg(feature = "remote-preview")]
        if self.cast.desktop.is_some() {
            for row in &mut rows {
                if !crate::remote::desktop_action(row.action) {
                    row.label.note = true;
                    row.label.text.push_str(tr("（現地のみ）"));
                }
            }
        }
        rows
    }

    // Only navigation lists can be ancestors. Never put an old confirmation,
    // launch index or device action back on screen.
    fn cascade(&self, rows: &mut [Tile]) -> Vec<Tile> {
        if !self.preferences.current.classic_menu
            || self.shell.nav.parents.first() != Some(&Menu)
            || rows.is_empty()
        {
            return vec![];
        }
        let Some(p) = self.shell.menu else {
            return vec![];
        };
        let area = self.menu_area(p);
        let branch = if self.shell.app_page.is_some() {
            Categories
        } else if matches!(self.shell.center, Some(CenterPage::Power))
            && self.shell.nav.parents.len() == 1
        {
            PowerMenu
        } else if let Some(c @ (Spaces | More)) = self.shell.nav.page {
            c
        } else {
            return vec![];
        };
        let mut root = vec![];
        self.classic_root(&mut root, p, area);
        let mut columns = vec![(root, branch)];
        if let (Categories, Some(g)) = (branch, self.shell.group) {
            let mut categories = vec![];
            self.application_rows(&mut categories, p, area, self.shell.nav.category_page, None);
            // Show the current category page without a second pair of paging arrows.
            categories.retain(|t| !matches!(t.action, Applications(_)));
            columns.push((categories, Group(g)));
        }
        let bounds = |list: &[Tile]| {
            list.iter()
                .map(|t| t.rect)
                .reduce(|a, b| a.merge(b))
                .unwrap()
        };
        let child = bounds(rows);
        let mut width = child.size.w;
        let mut keep = columns.len();
        for (list, _) in columns.iter().rev() {
            let size = bounds(list).size;
            if size.h > area.size.h || width + size.w > area.size.w {
                break;
            }
            width += size.w;
            keep -= 1;
        }
        if keep == columns.len() {
            return vec![];
        }
        let end = area.loc.x + area.size.w;
        let root_width = bounds(&columns[keep].0).size.w;
        let left = p.x + width > end && p.x - area.loc.x > (end - p.x - root_width);
        let start = if left { p.x + root_width - width } else { p.x };
        let mut x = start.clamp(area.loc.x, end - width) + if left { width } else { 0 };
        let mut y = p.y;
        let mut parents = Vec::new();
        for (mut list, selected) in columns.into_iter().skip(keep) {
            let rect = bounds(&list);
            let w = rect.size.w;
            if left {
                x -= w;
            }
            y = y.clamp(area.loc.y, area.loc.y + area.size.h - rect.size.h);
            let delta = Pos::from((x, y)) - rect.loc;
            for t in &mut list {
                t.rect.loc += delta;
            }
            if let Some(t) = list.iter_mut().find(|t| t.action == selected) {
                t.label.active = true;
                y = t.rect.loc.y;
            }
            if !left {
                x += w;
            }
            parents.extend(list);
        }
        if left {
            x -= child.size.w;
        }
        y = y.clamp(area.loc.y, area.loc.y + area.size.h - child.size.h);
        let delta = Pos::from((x, y)) - child.loc;
        for t in rows {
            t.rect.loc += delta;
        }
        parents
    }

    pub(super) fn list_menu(&self, rows: &mut Vec<Tile>, p: Pos, area: outputs::Area) {
        let mut items: Vec<(String, Control)> = Vec::new();

        if self.shell.nav.page.is_none() {
            if self.preferences.current.classic_menu {
                self.classic_root(rows, p, area);
            } else {
                self.system_launcher(rows, p, area);
            }
            return;
        }
        if self.shell.nav.page == Some(More) {
            items.extend([
                ("‹  LaterStep".into(), Menu),
                (tr("エディターを開く").into(), Editor),
                (tr("次のウィンドウ").into(), Cycle),
                (self.desktop_label().into(), Desktop),
                (tr("デスクトップ設定…").into(), Preferences),
            ]);
        } else if self.shell.nav.page == Some(Spaces) {
            items.push((tr("‹  ワークスペース").into(), Menu));
            for n in 0..workspace::count() {
                items.push((
                    format!(
                        "{}  {}",
                        if n == self.workspace { "✓" } else { "  " },
                        appearance::desktop().name(n)
                    ),
                    Switch(n),
                ));
            }
        } else {
            items.push(("LaterStep     ×".into(), Dismiss));
            let center = (tr("コントロールセンター  ›").into(), Center);
            let prefs = (tr("デスクトップ設定…").into(), Preferences);

            items.push((tr("アプリを検索    Super").into(), SearchApps));
            items.push((tr("ターミナルを開く").into(), Terminal));
            items.splice(1..1, [center, prefs]);
            items.push((tr("Dock の管理  ›").into(), ManageDock));
            items.extend([
                (tr("画面をロック").into(), LockScreen),
                (tr("電源とログアウト  ›").into(), PowerMenu),
            ]);
        }
        let w = scaled_menu_width(250, area.size.w);
        let x = p.x.clamp(area.loc.x, area.loc.x + area.size.w - w);
        for (i, (name, action)) in items.into_iter().enumerate() {
            rows.push(Tile::new(
                x,
                p.y + i as i32 * row_height(),
                w,
                name,
                i == 0,
                action,
            ));
        }
    }
}

fn month_grid(now: &gio::glib::DateTime, offset: i32) -> Option<(gio::glib::DateTime, i32, i32)> {
    let month = now
        .add_days(1 - now.day_of_month())
        .ok()?
        .add_months(offset)
        .ok()?;
    let start = month.day_of_week() % 7;
    let days = month.add_months(1).ok()?.add_days(-1).ok()?.day_of_month();
    Some((month, start, days))
}
impl App {
    pub(super) fn calendar(&self, rows: &mut Vec<Tile>, p: Pos, area: outputs::Area, offset: i32) {
        let Ok(now) = gio::glib::DateTime::now_local() else {
            return;
        };
        let Some((first, start, days)) = month_grid(&now, offset) else {
            return;
        };
        let h = row_height();
        let w = (h * 3 / 2).min(area.size.w / 7);
        let x = p.x.min(area.loc.x + area.size.w - 7 * w);
        let en = crate::i18n::language() == "en";
        let mut add = |col, row, span, label: String, active, action| {
            rows.push(Tile::new(
                x + col * w,
                p.y + row * h,
                w * span,
                label,
                active,
                action,
            ))
        };
        let today = now
            .format(if en {
                "%Y-%m-%d   %H:%M"
            } else {
                "%Y年%m月%d日   %H:%M"
            })
            .map(|s| s.to_string())
            .unwrap_or_default();
        add(0, 0, 7, format!("{today}    ×"), true, Dismiss);
        add(0, 1, 1, "‹".into(), false, Month(offset - 1));
        add(
            1,
            1,
            5,
            format!("{}-{:02}    {}", first.year(), first.month(), tr("今月")),
            false,
            ThisMonth,
        );
        add(6, 1, 1, "›".into(), false, Month(offset + 1));
        let weekdays = if en {
            ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"]
        } else {
            ["日", "月", "火", "水", "木", "金", "土"]
        };
        for (col, day) in weekdays.iter().enumerate() {
            add(col as i32, 2, 1, day.to_string(), false, Readout);
        }
        for i in 0..((start + days + 6) / 7) * 7 {
            let day = i - start + 1;
            let label = if (1..=days).contains(&day) {
                day.to_string()
            } else {
                String::new()
            };
            add(
                i % 7,
                3 + i / 7,
                1,
                label,
                offset == 0 && day == now.day_of_month(),
                Readout,
            );
        }
    }
}
#[test]
fn sunday_first_month_grid_handles_leap_and_year_boundary() {
    let now = gio::glib::DateTime::from_local(2024, 1, 31, 12, 0, 0.).unwrap();
    let (feb, col, days) = month_grid(&now, 1).unwrap();
    assert_eq!((feb.month(), col, days), (2, 4, 29));
    let (dec, col, days) = month_grid(&now, -1).unwrap();
    assert_eq!((dec.year(), dec.month(), col, days), (2023, 12, 5, 31));
}

#[cfg(feature = "smoke-test")]
impl App {
    pub(crate) fn menu_target(&self, action: Control) -> Pos {
        let rows = self.displayed_menu();
        let t = rows
            .iter()
            .find(|t| t.action == action)
            .unwrap_or_else(|| panic!("missing menu item {action:?}"));
        t.rect.loc + t.rect.size.to_point().downscale(2)
    }
}

#[cfg(feature = "smoke-test")]
impl App {
    pub(crate) fn check_menu_navigation(&mut self, time: u32) {
        use smithay::backend::input::KeyState::{Pressed, Released};
        let tap = |app: &mut App, k: u32| {
            app.key(k.into(), Pressed, time);
            app.key(k.into(), Released, time);
        };
        let area = *self.areas.last().unwrap();
        // A narrow work area must remain reachable with either input method.
        let last = self.areas.len() - 1;
        self.areas[last].size.h = 5 * row_height();
        let edge = area.loc + Pos::from((20, 20));
        self.activate(Menu, edge, time);
        let displayed = |app: &App| app.visible_rows(app.menu_rows());
        assert_eq!(
            displayed(self)
                .iter()
                .map(|t| t.rect.loc.y)
                .collect::<std::collections::HashSet<_>>()
                .len(),
            5
        );
        tap(self, 115);
        assert_eq!(displayed(self).last().unwrap().action, PowerMenu);
        self.menu_scroll(edge, -20, time);
        assert!(displayed(self).iter().any(|t| t.action == Dismiss));
        tap(self, 9);
        self.areas[last] = area;
        let p = area.loc + area.size.to_point() - Pos::from((2, 2));
        self.motion(p.to_f64(), time);
        self.key(133u32.into(), Pressed, time);
        tap(self, 76);
        self.key(133u32.into(), Released, time);
        assert_eq!(self.shell.nav.selected, Some(SearchApps));
        assert!(self
            .visible_rows(self.menu_rows())
            .iter()
            .all(|t| area.contains_rect(t.rect)));
        tap(self, 116);
        tap(self, 114);
        assert_eq!(self.shell.app_page, Some(0));
        assert!(self.menu_rows().iter().any(|t| t.action == RefreshApps));
        tap(self, 71);
        assert!(self.shell.manual_reload);
        tap(self, 110);
        tap(self, 116);
        tap(self, 36);
        assert_eq!(self.shell.group, Some(0));
        tap(self, 113);
        assert!(self.shell.group.is_none() && self.shell.app_page.is_some());
        tap(self, 9);
        assert!(self.shell.app_page.is_none() && self.shell.menu.is_some());
        tap(self, 115);
        assert_eq!(self.shell.nav.selected, Some(PowerMenu));
        tap(self, 114);
        assert!(matches!(self.shell.center, Some(CenterPage::Power)));
        tap(self, 9);
        tap(self, 110);
        tap(self, 36);
        assert!(self.shell.launcher.is_some() && self.shell.menu.is_none());
        tap(self, 9);
        assert!(self.shell.launcher.is_none());
        self.activate(SystemMenu, p, time);
        self.activate(ManageDock, p, time);
        self.menu_target(AddDockApp);
        tap(self, 113);
        self.menu_target(SearchApps);
        tap(self, 9);
        assert!(self.shell.menu.is_none());
        self.activate(Status(status::Item::Clock), p, time);
        let calendar = self.visible_rows(self.menu_rows());
        assert!(calendar.iter().all(|t| area.contains_rect(t.rect)));
        self.menu_scroll(calendar[0].rect.loc, 1, time);
        assert_eq!(self.shell.nav.page, Some(Month(1)));
        tap(self, 9);
        self.preferences.current.classic_menu = true;
        for right in [false, true] {
            let at = if right { p } else { edge };
            self.activate(Menu, at, time);
            tap(self, 110);
            tap(self, 116);
            tap(self, 114);
            assert_eq!(self.shell.app_page, Some(0));
            let pos = self.menu_target(Group(0));
            assert_eq!(self.control(pos), Some(Group(0)));
            self.activate(Group(0), pos, time);
            let rows = self.displayed_menu();
            for (i, t) in rows.iter().enumerate() {
                assert!(area.contains_rect(t.rect));
                assert!(!rows[..i].iter().any(|other| other.rect.overlaps(t.rect)));
            }
            if area.size.w >= 840 * row_height() / H && area.size.h >= 16 * row_height() {
                let root = self.menu_target(Spaces);
                let group = self.menu_target(Group(0));
                let app = rows
                    .iter()
                    .find(|t| matches!(t.action, Launch(_)))
                    .unwrap()
                    .rect
                    .loc
                    .x;
                assert_eq!(root.x > group.x, right);
                assert_eq!(group.x > app, right);
                assert_eq!(self.control(root), Some(Spaces));
                self.activate(Spaces, root, time);
                assert_eq!(self.shell.nav.parents, vec![Menu]);
            } else {
                tap(self, 113);
            }
            tap(self, 9);
            assert!(self.shell.menu.is_some() && self.shell.app_page.is_none());
            tap(self, 115);
            tap(self, 114);
            assert!(matches!(self.shell.center, Some(CenterPage::Power)));
            tap(self, 9);
            tap(self, 110);
            tap(self, 36);
            assert!(self.shell.launcher.is_some());
            tap(self, 9);
        }
        self.preferences.current.classic_menu = false;
        println!("PASS classic menu cascade, edge placement, navigation and search");
        println!("PASS menu keys, categories, back, Dock management, calendar and output bounds");
    }
}
