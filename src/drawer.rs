//! One transient drawer. Keep ownership in Pins and derive hit targets from the same layout as paint.
use super::*;
use placement::Edge;
use std::time::{Duration, Instant};

pub(crate) struct Open {
    pub scope: usize,
    pub id: String,
    pub page: usize,
    pub(super) pending: Option<(Duration, Instant)>,
}

const NEIGHBOR: Duration = Duration::from_millis(250);
const BACKGROUND: Duration = Duration::from_millis(400);

impl Open {
    fn contains(&self, pins: &pins::Pins, control: Control) -> bool {
        match control {
            Control::DrawerPage | Control::DrawerEmpty => true,
            Control::Pin(n, i) if n == self.scope => {
                pins.cells(n)
                    .get(i)
                    .and_then(|cell| pins.0[n].get(cell.owner().unwrap_or(i)))
                    == Some(&self.id)
            }
            _ => false,
        }
    }

    fn expired(&mut self, now: Instant, delay: Option<Duration>) -> bool {
        let Some(delay) = delay else {
            self.pending = None;
            return false;
        };
        // Motion within one zone must not continually postpone the deadline.
        if let Some((zone, deadline)) = self.pending {
            if zone == delay {
                return now >= deadline;
            }
        }
        self.pending = Some((delay, now + delay));
        false
    }
}

fn near(rect: outputs::Area, p: Pos, size: i32) -> bool {
    let margin = (size * 12 + 50) / 100;
    let pad = Pos::from((margin, margin));
    Rectangle::new(
        rect.loc - pad,
        (rect.size.w + 2 * margin, rect.size.h + 2 * margin).into(),
    )
    .contains(p)
}

impl App {
    pub(crate) fn drawer_timeout(&self) -> Option<Duration> {
        Some(
            self.shell
                .drawer
                .as_ref()?
                .pending?
                .1
                .saturating_duration_since(Instant::now()),
        )
    }

    // Called with the current painted panels, including the transient drawer tiles.
    fn drawer_delay(&self, open: &Open, p: Pos) -> Option<Duration> {
        if self.shell.menu.is_some()
            || self.shell.launcher.is_some()
            || self.shell.gesture.is_some()
            || self.placement.drag.is_some()
            || self.placement.editing
            || self.drag.is_some()
            || self.files.icon.is_some()
            || self.lock.active
            || self.picker.is_some()
            || self.seat.get_pointer().unwrap().is_grabbed()
        {
            return None;
        }
        let settings = self.options.get(open.scope, &open.id);
        if pin_options::drawer_settings(&settings.command).is_some_and(|(_, leave, _)| !leave) {
            return None;
        }
        if let Some(action) = self.control(p) {
            if open.contains(&self.shell.pins, action) {
                return None;
            }
            if action.panel().is_some() {
                return Some(NEIGHBOR);
            }
        }
        if self
            .shell
            .panels
            .iter()
            .any(|t| open.contains(&self.shell.pins, t.action) && near(t.rect, p, side()))
        {
            return None;
        }
        Some(BACKGROUND)
    }

    pub(crate) fn update_drawer(&mut self, now: Instant) {
        let Some(open) = self.shell.drawer.as_ref() else {
            return;
        };
        let p = self
            .seat
            .get_pointer()
            .unwrap()
            .current_location()
            .to_i32_floor();
        let delay = self.drawer_delay(open, p);
        if self.shell.drawer.as_mut().unwrap().expired(now, delay) {
            self.shell.drawer = None;
            self.shell.hover = None;
            self.dirty = true;
        }
    }
}

fn slots(area: outputs::Area, anchor: Pos, edge: Edge, size: i32, limit: usize) -> Vec<Pos> {
    let mut out = Vec::new();
    let (along, depth) = if edge == Edge::Bottom {
        (area.size.w, area.size.h)
    } else {
        (area.size.h, area.size.w)
    };
    let inside = |p: Pos| area.contains(p) && area.contains(p + Pos::from((size - 1, size - 1)));
    // Fill the nearest row first. On a branch near the opposite edge, also
    // use the space behind the handle before giving up a whole screen row.
    for offset in (0..=along / size).flat_map(|n| [n, -n]).skip(1) {
        for d in (1..=depth / size)
            .chain((1..=depth / size).map(|d| -d))
            .chain([0])
        {
            if offset == 0 && d == 0 {
                continue;
            }
            let delta = match edge {
                Edge::Left => (d, offset),
                Edge::Right => (-d, offset),
                Edge::Bottom => (offset, -d),
            };
            let p = anchor + Pos::from((delta.0 * size, delta.1 * size));
            if inside(p) {
                out.push(p);
                if out.len() == limit {
                    return out;
                }
            }
        }
    }
    out
}

impl App {
    pub(super) fn drawer_name(&self, n: usize, id: &str) -> String {
        let opt = self.options.get(n, id);
        pin_options::drawer_settings(&opt.command)
            .map(|(_, _, name)| name)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| crate::i18n::tr("引き出し"))
            .into()
    }
    pub(super) fn drawer_open(&self, n: usize, id: &str) -> bool {
        self.shell
            .drawer
            .as_ref()
            .is_some_and(|d| d.scope == n && d.id == id)
    }
    pub(crate) fn outside_drawer(&mut self, control: Option<Control>) {
        let Some(open) = &self.shell.drawer else {
            return;
        };
        if self.shell.menu.is_none() && !control.is_some_and(|c| open.contains(&self.shell.pins, c))
        {
            self.shell.drawer = None;
            self.dirty = true;
        }
    }
    pub(super) fn drawer_layout(&self) -> Vec<(Control, Pos)> {
        let Some(d) = &self.shell.drawer else {
            return vec![];
        };
        let n = d.scope;
        if (n == pins::GLOBAL && self.shell.dock_folded)
            || (n != pins::GLOBAL && (n != self.workspace || self.shell.folded[n]))
        {
            return vec![];
        }
        let Some(i) = self.shell.pins.0[n].iter().position(|id| id == &d.id) else {
            return vec![];
        };
        let grid = self.pin_grid(n);
        let Some(anchor) = grid.position(i) else {
            return vec![];
        };
        let children = self.shell.pins.children(n, i).collect::<Vec<_>>();
        let positions = slots(
            self.menu_area(anchor),
            anchor,
            grid.track.edge,
            side(),
            children.len().max(1),
        );
        if positions.is_empty() {
            return vec![];
        }
        if children.is_empty() {
            return vec![(Control::DrawerEmpty, positions[0])];
        }
        let paging = children.len() > positions.len() && positions.len() > 1;
        let count = positions.len() - usize::from(paging);
        let start = (d.page % children.len().div_ceil(count)) * count;
        let mut layout = children
            .iter()
            .skip(start)
            .take(count)
            .zip(&positions)
            .map(|(&j, &p)| (Control::Pin(n, j), p))
            .collect::<Vec<_>>();
        if paging {
            layout.push((Control::DrawerPage, *positions.last().unwrap()));
        }
        layout
    }
    pub(super) fn pin_tile(&self, n: usize, i: usize, pos: Pos) -> Tile {
        let id = &self.shell.pins.0[n][i];
        let caption = self
            .shell
            .captions
            .borrow_mut()
            .entry(id.clone())
            .or_insert_with(|| apps::caption(id))
            .clone();
        let mut tile = Tile::icon(Control::Pin(n, i), id.clone(), 0, caption, false);
        tile.rect.loc = pos;
        if pins::drawer(id) {
            let open = self.drawer_open(n, id);
            tile.label.text = self.drawer_name(n, id);
            tile.label.active = open;
            tile.label.instrument = Some(instruments::Face::Drawer(open));
        } else if let Some(w) = self.options.widget(n, id) {
            tile.label.instrument = Some(w.face);
            tile.label.text = w.kind.name().into();
        } else if let Some((name, _)) = pin_options::external(&self.options.get(n, id).command) {
            tile.label.text = name.into();
        }
        tile
    }
    pub(super) fn drawer_hint(&self, t: &Tile) -> Option<Tile> {
        let mut hint = self.hover_hint(t);
        let layout = self.drawer_layout();
        if layout.is_empty() {
            return Some(hint);
        }
        let area = self.menu_area(t.rect.loc);
        let clear = |rect: outputs::Area| {
            area.contains_rect(rect)
                && layout
                    .iter()
                    .all(|(_, p)| !rect.overlaps(Rectangle::new(*p, (side(), side()).into())))
        };
        if clear(hint.rect) {
            return Some(hint);
        }
        let rel = t.rect.loc.y;
        for y in [rel + t.rect.size.h + 4, rel - hint.rect.size.h - 4] {
            hint.rect.loc.y = y;
            if clear(hint.rect) {
                return Some(hint);
            }
        }
        None
    }
    pub(super) fn drawer_tiles(&self, tiles: &mut Vec<Tile>) {
        if self.shell.drawer.is_none() || self.placement.editing {
            return;
        }
        let at = tiles.iter().take_while(|t| t.in_menu).count();
        for (control, pos) in self.drawer_layout() {
            let mut tile = match control {
                Control::Pin(n, i) => self.pin_tile(n, i, pos),
                _ => Tile::new(
                    pos.x,
                    pos.y,
                    side(),
                    if control == Control::DrawerPage {
                        "›".into()
                    } else {
                        crate::i18n::tr("空").into()
                    },
                    false,
                    control,
                ),
            };
            tile.rect.size.h = side();
            tile.label.height = side();
            tiles.insert(at, tile);
        }
    }
    pub(super) fn store_pin(&mut self, a: usize, i: usize, b: usize, j: usize) {
        let previous = self.shell.pins.clone();
        let id = &previous.0[a][i];
        if pins::drawer(id)
            || id == pins::CENTER
            || (a == b && previous.cells(a)[i].owner() == Some(j))
        {
            return;
        }
        if a != b && previous.0[b].contains(id) {
            self.local_notice(
                "個別設定",
                "同じアプリが登録済みのため、両方のピンを残しました",
            );
            return;
        }
        let moves = if a == b {
            vec![]
        } else {
            vec![(a, b, id.clone())]
        };
        let before = self.reservations(&self.areas);
        if self
            .options
            .transfer(&moves, || self.shell.pins.store(&pins::path(), a, i, b, j))
            .is_err()
        {
            self.local_notice("個別設定", "ピンを移動できませんでした");
            return;
        }
        self.shell.pin_undo = Some(PinUndo {
            previous,
            reverse: moves.into_iter().map(|(a, b, id)| (b, a, id)).collect(),
            workspace: (a != pins::GLOBAL || b != pins::GLOBAL).then_some(self.workspace),
        });
        self.shell.clear_style();
        self.shell.pages[a] = self.pin_grid(a).page;
        if before != self.reservations(&self.areas) {
            self.reflow_maximized();
        }
    }
}

#[test]
fn drawer_leave_deadlines() {
    let mut d = Open {
        scope: pins::GLOBAL,
        id: String::new(),
        page: 0,
        pending: None,
    };
    let now = Instant::now();
    let at = |ms| now + Duration::from_millis(ms);
    assert!(!d.expired(now, Some(NEIGHBOR)));
    assert!(!d.expired(at(249), Some(NEIGHBOR)));
    assert!(d.expired(at(250), Some(NEIGHBOR)));
    assert!(!d.expired(at(251), None));
    assert!(d.pending.is_none());
    assert!(!d.expired(at(300), Some(NEIGHBOR)));
    assert!(!d.expired(at(500), Some(BACKGROUND)));
    assert!(!d.expired(at(899), Some(BACKGROUND)));
    assert!(d.expired(at(900), Some(BACKGROUND)));
    for (size, margin) in [(68, 8), (100, 12)] {
        let r = outputs::Area::new((0, 0).into(), (size, size).into());
        assert!(near(r, (-margin, 0).into(), size));
        assert!(!near(r, (0, size + margin).into(), size));
    }
    assert_eq!(
        pin_options::drawer_settings("@laterstep:drawer:false:true:Tools"),
        Some((false, true, "true:Tools"))
    );
    assert_eq!(
        pin_options::drawer_settings("@laterstep:drawer:true,manual:Tools"),
        Some((true, false, "Tools"))
    );
}

#[test]
fn drawer_directions_and_wrap() {
    let area = outputs::Area::new((100, 100).into(), (240, 180).into());
    for (edge, anchor, first) in [
        (Edge::Right, (280, 100), (220, 100)),
        (Edge::Left, (100, 100), (160, 100)),
        (Edge::Bottom, (280, 220), (280, 160)),
    ] {
        let p = slots(area, anchor.into(), edge, 60, 100);
        assert_eq!(p[0], Pos::from(first));
        assert_eq!(p.len(), 11);
        assert!(!p.contains(&anchor.into()));
        for (i, v) in p.iter().enumerate() {
            assert!(!p[..i].contains(v));
        }
    }
}

#[cfg(feature = "smoke-test")]
impl App {
    pub(crate) fn check_drawer(&mut self, stage: &mut u8, time: u32) -> bool {
        let n = pins::GLOBAL;
        let ws = self.workspace;
        let center = Pos::from((side() / 2, side() / 2));
        let point = |app: &App, scope: usize, id: &str| {
            let i = app.shell.pins.0[scope]
                .iter()
                .position(|s| s == id)
                .unwrap();
            app.panels()
                .iter()
                .find(|t| t.action == Control::Pin(scope, i))
                .unwrap()
                .rect
                .loc
                + center
        };
        let drag = |app: &mut App, p: Pos, q: Pos| {
            app.motion(p.to_f64(), time);
            app.button(p.to_f64(), LEFT, ButtonState::Pressed, time);
            assert!(
                app.shell.gesture.is_some(),
                "point {p:?} control {:?}",
                app.control(p)
            );
            app.motion(q.to_f64(), time);
            app.button(q.to_f64(), LEFT, ButtonState::Released, time);
        };
        if *stage == 0 {
            self.edit_pin(n, "org.laterstep.DockApp.test", true);
            *stage = 1;
            return false;
        }
        if (*stage == 1 && self.shell.pins.0[n].len() < 2)
            || !self.views.is_empty()
            || (*stage == 2
                && !self.shell.pins.0[ws]
                    .iter()
                    .any(|id| pins::drawer(id) && self.drawer_name(ws, id) == "作業: John's"))
        {
            return false;
        }
        let d = if *stage == 1 {
            self.shell.pins.0[n][1].clone()
        } else {
            self.shell.pins.0[ws][0].clone()
        };
        if *stage == 1 {
            assert!(pins::drawer(&d));
            assert_eq!(self.drawer_name(n, &d), "Tools");
            for id in ["one", "two"] {
                self.toggle_pin(n, id);
            }
            self.options
                .save(
                    n,
                    "one",
                    pin_options::Options {
                        command: "@laterstep:cpu".into(),
                        dockapp: true,
                        ..Default::default()
                    },
                )
                .unwrap();
            let anchor = point(self, n, &d);
            for id in ["one", "two"] {
                drag(self, point(self, n, id), anchor);
            }
            assert_eq!(self.shell.pins.group(n, 1), [d.as_str(), "one", "two"]);
            assert_eq!(pins::Pins::load(&pins::path()).unwrap(), self.shell.pins);
            drag(self, anchor, anchor);
            let a = point(self, n, "one");
            let b = point(self, n, "two");
            assert_eq!(a.x, anchor.x - side());
            self.shell.panels = self.panels();
            let opened = self.shell.drawer.as_ref().unwrap();
            assert_eq!(self.drawer_delay(opened, a), None);
            assert_eq!(self.drawer_delay(opened, anchor), None);
            assert_eq!(
                self.drawer_delay(opened, anchor - Pos::from((0, side() / 2 + 1))),
                Some(NEIGHBOR)
            );
            assert_eq!(
                self.drawer_delay(opened, b - Pos::from((side() / 2 + 1, 0))),
                None
            );
            assert_eq!(
                self.drawer_delay(opened, b - Pos::from((side(), 0))),
                Some(BACKGROUND)
            );
            drag(self, a, b);
            assert_eq!(point(self, n, "one"), b);
            drag(self, b, b);
            assert!(self.shell.drawer.is_none());
            assert!(self.options.running(n, "one"));
            drag(self, anchor, anchor);
            let free = self.clip_target().track.pos(side(), 0) + center;
            drag(self, b, free);
            assert!(self.options.running(ws, "one"));
            self.undo_pin();
            assert!(self.options.running(n, "one"));
            drag(self, anchor, free);
            assert!(self.options.running(ws, "one"));
            assert_eq!(self.shell.pins.group(ws, 0), [d.as_str(), "two", "one"]);
            assert_eq!(self.drawer_name(ws, &d), "Tools");
            self.edit_pin(ws, &d, false);
            *stage = 2;
            return false;
        }
        assert_eq!(self.drawer_name(ws, &d), "作業: John's");
        let free = point(self, ws, &d);
        drag(self, free, free);
        assert_eq!(point(self, ws, "two").x, free.x + side());
        assert_eq!(
            self.drawer_delay(self.shell.drawer.as_ref().unwrap(), (500, 500).into()),
            None
        );
        let one = point(self, ws, "one");
        drag(self, one, one);
        assert!(self.shell.drawer.is_some());
        for state in [
            smithay::backend::input::KeyState::Pressed,
            smithay::backend::input::KeyState::Released,
        ] {
            self.key(9u32.into(), state, time);
        }
        assert!(self.shell.drawer.is_none());
        drag(self, free, free);
        self.outside_drawer(None);
        assert!(self.shell.drawer.is_none());
        self.activate(Control::PinMenu(ws, 0), free, time);
        assert!(self.shell.menu.is_some());
        self.activate(Control::Cancel, free, time);
        assert!(self.shell.pins.0[ws].contains(&d));
        self.activate(Control::PinMenu(ws, 0), free, time);
        self.activate(Control::Unpin, free, time);
        assert_eq!(self.shell.pins.0[ws], ["two", "one"]);
        assert!(self.options.running(ws, "one"));
        assert_eq!(pins::Pins::load(&pins::path()).unwrap(), self.shell.pins);
        println!(
            "PASS drawer editor, drag, swap, close, undo, move, running DockApp, cancel and unpack"
        );
        true
    }
}
