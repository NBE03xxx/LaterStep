//! Pointer-driven placement. Never commit on a cancelled drag or a resize.
use super::*;
use outputs::Area;
use std::time::{Duration, Instant};

fn split(screen: Area, mut area: Area, p: Pos) -> Option<Area> {
    if !screen.contains(p) {
        return None;
    }
    let q = p - screen.loc;
    let x = q.x.min(screen.size.w - 1 - q.x);
    let y = q.y.min(screen.size.h - 1 - q.y);
    let corner = x < 10 && y < 10;
    if !corner && x > 0 && y > 0 {
        return None;
    }
    if corner || x == 0 {
        let half = area.size.w / 2;
        if q.x >= screen.size.w / 2 {
            area.loc.x += half + 1;
            area.size.w -= half + 1
        } else {
            area.size.w = half - 1
        }
    }
    if corner || y == 0 {
        let half = area.size.h / 2;
        if q.y >= screen.size.h / 2 {
            area.loc.y += half + 1;
            area.size.h -= half + 1
        } else {
            area.size.h = half - 1
        }
    }
    Some(area)
}

// The two logical pixels between clients leave room for their thin frames.
fn thirds(screen: Area, work: Area, p: Pos) -> Option<Area> {
    if !screen.contains(p) {
        return None;
    }
    let q = p - screen.loc;
    if q.y.min(screen.size.h - 1 - q.y) >= 10 {
        return None;
    }
    column_area(work, q.x * 3 / screen.size.w)
}

fn column_area(mut work: Area, column: i32) -> Option<Area> {
    if work.size.w < 7 {
        return None;
    }
    let width = work.size.w - 4;
    let start = width * column / 3;
    work.loc.x += start + 2 * column;
    work.size.w = width * (column + 1) / 3 - start;
    Some(work)
}

#[test]
fn columns_fill_reserved_work_at_multiple_logical_scales() {
    for width in [3840, 3072, 2560, 1920, 1280, 1001] {
        let screen = Area::new((-width, 40).into(), (width, 800).into());
        let work = Area::new((72 - width, 42).into(), (width - 74, 726).into());
        let mut next = work.loc.x;
        for i in 0..3 {
            let x = screen.loc.x + (2 * i + 1) * width / 6;
            let r = thirds(screen, work, (x, 40).into()).unwrap();
            assert_eq!(Some(r), thirds(screen, work, (x, 830).into()));
            assert_eq!(r.loc, (next, work.loc.y).into());
            assert_eq!(r.size.h, work.size.h);
            assert!((r.size.w - (work.size.w - 4) / 3).abs() <= 1);
            next += r.size.w + 2;
        }
        assert_eq!(next - 2, work.loc.x + work.size.w);
        assert!(thirds(screen, work, (-1, 50).into()).is_none());
        assert!(thirds(screen, work, (0, 40).into()).is_none());
    }
}

#[derive(Default)]
pub(super) struct Selector {
    pub panel: Option<Area>,
    pub image: Option<(
        i32,
        i32,
        smithay::backend::renderer::element::memory::MemoryRenderBuffer,
    )>,
    deadline: Option<(Pos, Instant)>,
    pressure: Option<(Pos, u32, f64)>,
}

impl Selector {
    pub fn timeout(&self) -> Option<Duration> {
        self.deadline
            .map(|(_, end)| end.saturating_duration_since(Instant::now()))
    }

    pub fn column(panel: Area, p: Pos) -> Option<i32> {
        panel
            .contains(p)
            .then(|| (p.x - panel.loc.x) * 3 / panel.size.w)
    }
}

fn panel_at(screen: Area) -> Area {
    let width = (screen.size.w / 3).min(80);
    Area::new(
        screen.loc + Pos::from(((screen.size.w - width * 3) / 2, 0)),
        (width * 3, 96).into(),
    )
}

impl App {
    pub(super) fn selector_motion(
        &mut self,
        p: Pos,
        relative: Option<(Point<f64, Logical>, Point<f64, Logical>)>,
        time: u32,
    ) {
        let Some(d) = &mut self.drag else { return };
        if d.selector.panel.is_some_and(|panel| panel.contains(p)) {
            return;
        }
        let screen = self.areas.iter().copied().find(|a| a.contains(p));
        let pressure = relative.filter(|_| !self.preferences.current.dwell);
        let Some(screen) = screen.filter(|a| {
            self.preferences.input.snap
                && a.size.w >= 120
                && a.size.h >= 96
                && d.edge.is_none()
                && d.button == LEFT
                && (p.x - d.start.x).abs().max((p.y - d.start.y).abs()) >= 4
                && p.y - a.loc.y <= if pressure.is_some() { 0 } else { 5 }
                && Selector::column(panel_at(*a), p) == Some(1)
                && !self.seat.get_keyboard().unwrap().modifier_state().ctrl
        }) else {
            d.selector = Selector::default();
            return;
        };
        if let Some((before, delta)) = pressure {
            d.selector.deadline = None;
            if before.y != screen.loc.y as f64
                || Selector::column(panel_at(screen), before.to_i32_floor()) != Some(1)
            {
                d.selector.pressure = None;
            } else if edge::push_edge(
                &mut d.selector.pressure,
                screen.loc,
                -delta.y,
                delta.x.abs(),
                time,
            ) {
                self.open_selector(p);
            }
        } else if d.selector.deadline.is_none_or(|(loc, _)| loc != screen.loc) {
            d.selector.deadline = Some((screen.loc, Instant::now() + Duration::from_millis(350)));
        }
    }

    pub(super) fn expire_selector(&mut self) {
        if let Some(d) = &self.drag {
            if d.selector.timeout() == Some(Duration::ZERO) {
                self.open_selector(d.last_pointer);
            }
        }
    }

    fn open_selector(&mut self, p: Pos) {
        self.drag.as_mut().unwrap().selector = Selector::default();
        let Some(screen) = self.areas.iter().copied().find(|a| a.contains(p)) else {
            return;
        };
        let panel = panel_at(screen);
        // Keep ordinary snapping if the client cannot fit the available columns.
        if Selector::column(panel, p) != Some(1)
            || (0..3).any(|i| self.snap_target(p, Some(i)).is_none())
        {
            return;
        }
        let preview = self.snap_target(p, Some(1));
        let d = self.drag.as_mut().unwrap();
        d.selector.panel = Some(panel);
        d.preview = preview;
        self.dirty = true;
    }
}

impl App {
    pub fn preview_snap(&self, p: Pos) -> Option<(Area, i32)> {
        let column = self
            .drag
            .as_ref()?
            .selector
            .panel
            .and_then(|panel| Selector::column(panel, p));
        self.snap_target(p, column)
    }

    fn snap_target(&self, p: Pos, column: Option<i32>) -> Option<(Area, i32)> {
        let d = self.drag.as_ref()?;
        if !self.preferences.input.snap
            || d.edge.is_some()
            || d.button != LEFT
            || (p.x - d.start.x).abs().max((p.y - d.start.y).abs()) < 4
        {
            return None;
        }
        let i = self.areas.iter().position(|a| a.contains(p))?;
        let view = self
            .views
            .iter()
            .find(|v| v.window == d.target && v.managed() && !v.folded())?;
        let available =
            window_state::work_area(&self.areas, i, false, self.reservations(&self.areas));
        let ctrl = self.seat.get_keyboard().unwrap().modifier_state().ctrl;
        let mut target = if let Some(column) = column {
            column_area(available, column)
        } else if ctrl {
            thirds(self.areas[i], available, p)
        } else {
            split(self.areas[i], available, p)
        }?;
        let title = if view.decorated() {
            shell::row_height()
        } else {
            0
        };
        target.size.h -= title;
        target.loc.y += title;
        let (min, max) = view.limits();
        if target.size.w < 1
            || target.size.h < 1
            || (min.w > 0 && min.w == max.w)
            || (min.h > 0 && min.h == max.h)
            || dimension(target.size.w, min.w, max.w) != target.size.w
            || dimension(target.size.h, min.h, max.h) != target.size.h
        {
            return None;
        }
        Some((target, title))
    }
}

#[test]
fn halves_and_quarters_use_pointer_and_reserved_space() {
    let screen = Area::new((1024, 0).into(), (1001, 801).into());
    let work = Area::new((1026, 2).into(), (930, 797).into());
    for (x, y) in [
        (0, 400),
        (1000, 400),
        (500, 0),
        (500, 800),
        (9, 9),
        (991, 9),
        (9, 791),
        (991, 791),
    ] {
        let rect = split(screen, work, (1024 + x, y).into()).unwrap();
        assert!(work.contains_rect(rect));
        assert_eq!(rect.size.w < work.size.w, x != 500);
        assert_eq!(rect.size.h < work.size.h, y != 400);
        assert_eq!(rect.loc.x > work.loc.x, x > 500);
        assert_eq!(rect.loc.y > work.loc.y, y > 400);
    }
    for p in [(1034, 1), (1023, 0), (1524, 400)] {
        assert_eq!(split(screen, work, p.into()), None)
    }
}

// Account for the thin frame on each side. Compare against the raw drag
// position so crossing the threshold releases the window without a jump back.
fn attraction(moving: Area, others: impl Iterator<Item = Area>, available: Area) -> Pos {
    const RANGE: i32 = 8;
    let mut best = Pos::from((RANGE + 1, RANGE + 1));
    let x = moving.loc.x;
    let y = moving.loc.y;
    let right = x + moving.size.w;
    let bottom = y + moving.size.h;
    for r in others {
        let end = r.loc + r.size.to_point();
        if y < end.y && bottom > r.loc.y {
            for dx in [r.loc.x - right - 2, end.x - x + 2] {
                if dx.abs() < best.x.abs()
                    && x + dx >= available.loc.x
                    && right + dx <= available.loc.x + available.size.w
                {
                    best.x = dx;
                }
            }
        }
        if x < end.x && right > r.loc.x {
            for dy in [r.loc.y - bottom - 2, end.y - y + 2] {
                if dy.abs() < best.y.abs()
                    && y + dy >= available.loc.y
                    && bottom + dy <= available.loc.y + available.size.h
                {
                    best.y = dy;
                }
            }
        }
    }
    if best.x > RANGE {
        best.x = 0
    }
    if best.y > RANGE {
        best.y = 0
    }
    best
}
fn frame_rect(v: &View) -> Area {
    let mut rect = v.rect();
    if v.can_shade() {
        rect.loc.y -= shell::row_height();
        rect.size.h += shell::row_height();
    }
    rect
}
impl App {
    pub(crate) fn attraction(&self, p: Pos) -> Pos {
        let d = self.drag.as_ref().unwrap();
        let delta = p - d.start;
        if d.edge.is_some() || self.areas.is_empty() || delta.x.abs().max(delta.y.abs()) < 4 {
            return Pos::default();
        }
        let Some(v) = self.views.iter().find(|v| v.window == d.target) else {
            return Pos::default();
        };
        if v.folded() || v.unsnapped.is_some() {
            return Pos::default();
        }
        let mut moving = frame_rect(v);
        moving.loc += d.origin + delta - v.origin;
        let i = outputs::dominant(&self.areas, moving);
        let available =
            window_state::work_area(&self.areas, i, false, self.reservations(&self.areas));
        let others = self
            .views
            .iter()
            .filter(|other| {
                other.window != d.target
                    && other.managed()
                    && !other.folded()
                    && !other.rect().is_empty()
            })
            .map(frame_rect)
            .filter(|r| r.overlaps(self.areas[i]));
        attraction(moving, others, available)
    }
}
#[test]
fn neighbors_require_overlap_and_respect_work_area() {
    let rect = |x, y| Area::new((x, y).into(), (100, 100).into());
    let area = Area::from_size((500, 500).into());
    let delta = |x, y| attraction(rect(150, 150), [rect(x, y)].into_iter(), area);
    assert_eq!(delta(260, 180), (8, 0).into());
    assert_eq!(delta(261, 180), Pos::default());
    assert_eq!(delta(50, 150), (2, 0).into());
    assert_eq!(delta(140, 250), (0, -2).into());
    assert_eq!(delta(150, 42), (0, -6).into());
    assert_eq!(delta(256, 256), Pos::default());
    assert_eq!(
        attraction(rect(150, 150), [rect(260, 150)].into_iter(), rect(150, 150)),
        Pos::default()
    );
    assert_eq!(
        attraction(
            rect(150, 150),
            [rect(260, 150), rect(254, 150)].into_iter(),
            area
        ),
        (2, 0).into()
    );
}

#[test]
fn panel_hit_regions_follow_the_output_and_stop_at_the_border() {
    let screen = Area::new((1700, 10).into(), (1536, 864).into());
    let panel = panel_at(screen);
    let center = screen.loc.x + screen.size.w / 2;
    for (dx, col) in [
        (-121, None),
        (-120, Some(0)),
        (-41, Some(0)),
        (-40, Some(1)),
        (39, Some(1)),
        (40, Some(2)),
        (119, Some(2)),
        (120, None),
    ] {
        assert_eq!(Selector::column(panel, (center + dx, 10).into()), col);
    }
    assert_eq!(Selector::column(panel, (center, 106).into()), None);
}
