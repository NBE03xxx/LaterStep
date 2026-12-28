//! Edge gestures operate in compositor logical coordinates, before pointer clipping.
use super::*;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Overlap,
    Always,
    Maximized,
    Auto,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Dock,
    Clip,
    Running,
    Desktop,
}

#[derive(Default)]
pub struct Reveal {
    pub shown: Option<Panel>,
    pub all: bool,
    pressure: Option<(Panel, u32, f64)>,
    dwell: Option<(Panel, Instant)>,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Panels {
    pub dock: bool,
    pub clip: bool,
    pub running: bool,
}
impl Panels {
    pub const ALL: Self = Self {
        dock: true,
        clip: true,
        running: true,
    };
    pub fn contains(self, panel: Panel) -> bool {
        match panel {
            Panel::Dock => self.dock,
            Panel::Clip => self.clip,
            Panel::Running => self.running,
            Panel::Desktop => false,
        }
    }
}

type Pointer = Point<f64, Logical>;

use placement::{
    Edge::{Bottom, Left, Right},
    Layout,
};
fn target(
    areas: &[outputs::Area],
    p: Pointer,
    tolerance: f64,
    layout: Layout,
    corner: bool,
) -> Option<Panel> {
    let first = areas.first()?;
    let last = areas.last()?;
    let point = layout.corner_pos(areas, 1).to_f64();
    if corner && (p.x - point.x).abs() <= tolerance && (p.y - point.y).abs() <= tolerance {
        return Some(Panel::Desktop);
    }
    let middle = |value: f64, size: i32| {
        value >= shell::side() as f64 && value < (size - shell::side()) as f64
    };
    let right = (last.loc.x + last.size.w - 1) as f64;
    if (p.x - right).abs() <= tolerance && middle(p.y, last.size.h) {
        return Some(layout.at(Right));
    }
    if p.x.abs() <= tolerance && middle(p.y, first.size.h) {
        return Some(layout.at(Left));
    }
    if (p.y - (first.size.h - 1) as f64).abs() <= tolerance && middle(p.x, first.size.w) {
        return Some(layout.at(Bottom));
    }
    None
}

// Arrival is excluded by the caller. Cap each event so one spike cannot open a panel.
pub(super) fn push_edge<T: Copy + Eq>(
    pressure: &mut Option<(T, u32, f64)>,
    panel: T,
    out: f64,
    slide: f64,
    time: u32,
) -> bool {
    if out <= 0. || out < slide {
        *pressure = None;
        return false;
    }
    let (start, total) = match *pressure {
        Some((which, start, total)) if panel == which && time.wrapping_sub(start) <= 200 => {
            (start, total)
        }
        _ => (time, 0.),
    };
    let total = total + out.min(10.);
    *pressure = Some((panel, start, total));
    total >= 32.
}

impl Reveal {
    pub fn cancel(&mut self) {
        self.dwell = None;
        self.pressure = None;
    }
    pub fn timeout(&self) -> Option<Duration> {
        self.dwell
            .map(|(_, end)| end.saturating_duration_since(Instant::now()))
    }
    fn push(&mut self, panel: Panel, delta: Pointer, time: u32, layout: Layout) -> bool {
        let (out, slide) = if panel == Panel::Desktop {
            let x = if layout.corner % 2 == 1 {
                delta.x
            } else {
                -delta.x
            };
            let y = if layout.corner >= 2 {
                delta.y
            } else {
                -delta.y
            };
            (x + y, 0.)
        } else {
            match layout.get(panel).edge {
                Right => (delta.x, delta.y.abs()),
                Left => (-delta.x, delta.y.abs()),
                Bottom => (delta.y, delta.x.abs()),
            }
        };
        push_edge(&mut self.pressure, panel, out, slide, time)
    }
}

impl App {
    pub fn hidden_panels(&self) -> Panels {
        let settings = self.preferences.current;
        let mut covered = [settings.panels == Mode::Auto; 2];
        let mut full = [false; 2];
        for v in &self.views {
            let maximized =
                v.saved.is_some() && matches!(settings.panels, Mode::Overlap | Mode::Maximized);
            if !v.fullscreen() && !maximized {
                continue;
            }
            let index = outputs::dominant(&self.areas, v.rect());
            // Clip and the bottom edge belong to the first output by default.
            for (side, matches) in [index == 0, index + 1 == self.areas.len()]
                .into_iter()
                .enumerate()
            {
                full[side] |= matches && v.fullscreen();
                covered[side] |= matches && maximized;
            }
        }
        let hidden = |p| {
            let side = usize::from(self.layout().get(p).edge == Right);
            full[side] || (covered[side] && !settings.always.contains(p))
        };
        Panels {
            dock: hidden(Panel::Dock),
            clip: hidden(Panel::Clip),
            running: hidden(Panel::Running),
        }
    }
    pub fn reset_reveal(&mut self) {
        if self.reveal.shown.is_some() || self.reveal.all {
            self.dirty = true;
            self.shell.hover = None;
            if std::env::var_os("LATERSTEP_TRACE_MOVE").is_some() {
                println!("panel=hide");
            }
        }
        self.reveal = Reveal::default();
    }
    fn reveal_panel(&mut self, panel: Panel) {
        self.reveal.cancel();
        self.reveal.shown = Some(panel);
        self.dirty = true;
        if std::env::var_os("LATERSTEP_TRACE_MOVE").is_some() {
            println!("panel=show target={panel:?}");
        }
    }
    fn blocked(&self) -> bool {
        self.placement.editing
            || self.placement.drag.is_some()
            || self.drag.is_some()
            || self.shell.gesture.is_some()
            || self.shell.menu.is_some()
            || self.shell.pressed.is_some()
            || self.seat.get_pointer().unwrap().is_grabbed()
    }
    fn edge_target(&self, p: Pointer, tolerance: f64) -> Option<Panel> {
        target(
            &self.areas,
            p,
            tolerance,
            self.layout(),
            self.preferences.current.corner,
        )
    }
    fn can_reveal(&self, panel: Panel) -> bool {
        let settings = self.preferences.current;
        if panel == Panel::Desktop {
            return settings.corner;
        }
        self.hidden_panels().contains(panel)
            || (!settings.always.contains(panel) && settings.panels == Mode::Overlap)
    }
    pub fn edge_motion(&mut self, p: Pointer, relative: Option<(Pointer, Pointer)>, time: u32) {
        if self.picker.is_some() {
            return;
        }
        self.selector_motion(p.to_i32_floor(), relative, time);
        if self.reveal.all || self.blocked() || self.areas.is_empty() {
            self.reveal.cancel();
            return;
        }
        if let Some(panel) = self.reveal.shown {
            let first = self.areas[0];
            let near = if panel == Panel::Desktop {
                let q = p - self.layout().corner_pos(&self.areas, 1).to_f64();
                q.x.abs().max(q.y.abs()) < (shell::side() + 26) as f64
            } else {
                let track = self.track(panel);
                let margin = (track.gap + 26 + self.panel_span(&self.areas, panel)) as f64;
                match track.edge {
                    Right => p.x >= self.shell.size.w as f64 - margin,
                    Left => p.x < margin,
                    Bottom => p.x < first.size.w as f64 && p.y >= first.size.h as f64 - margin,
                }
            };
            if near
                && (panel == Panel::Desktop || self.edge_target(p, 2.).is_none_or(|t| t == panel))
            {
                return;
            }
            self.reset_reveal();
        }
        let pressure = relative.is_some() && !self.preferences.current.dwell;
        let Some(panel) = self.edge_target(p, if pressure { 0. } else { 4. }) else {
            self.reveal.cancel();
            return;
        };
        if !self.can_reveal(panel) {
            self.reveal.cancel();
            return;
        }
        if let Some((before, delta)) = relative.filter(|_| pressure) {
            self.reveal.dwell = None;
            // Arrival alone must never trigger a reveal.
            if self.edge_target(before, 0.) != Some(panel) {
                self.reveal.cancel();
                return;
            }
            if self.reveal.push(panel, delta, time, self.layout()) {
                self.reveal_panel(panel);
            }
        } else if self.reveal.dwell.is_none_or(|(which, _)| which != panel) {
            self.reveal.pressure = None;
            self.reveal.dwell = Some((panel, Instant::now() + Duration::from_millis(350)));
        }
    }
    pub fn expire_reveal(&mut self, time: u32) {
        if let Some((panel, end)) = self.reveal.dwell {
            if Instant::now() >= end {
                self.reveal.cancel();
                if !self.blocked() && self.can_reveal(panel) {
                    self.reveal_panel(panel);
                    self.motion(self.seat.get_pointer().unwrap().current_location(), time);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn outside_edges_only() {
        let areas = [
            outputs::Area::new((0, 0).into(), (800, 600).into()),
            outputs::Area::new((800, 0).into(), (640, 400).into()),
        ];
        for (x, y, expected) in [
            (0, 0, None),
            (0, 68, Some(Panel::Clip)),
            (0, 599, None),
            (68, 599, Some(Panel::Running)),
            (1439, 399, Some(Panel::Desktop)),
            (1439, 300, Some(Panel::Dock)),
            (0, 320, Some(Panel::Clip)),
            (10, 599, None),
            (799, 200, None),
            (800, 399, None),
        ] {
            assert_eq!(
                target(
                    &areas,
                    (x as f64, y as f64).into(),
                    0.,
                    Layout::default(),
                    true
                ),
                expected
            );
        }
    }
    #[test]
    fn require_sustained_outward_motion() {
        for (panel, d) in [
            (Panel::Desktop, (5., 4.)),
            (Panel::Dock, (9., 0.)),
            (Panel::Clip, (-9., 0.)),
            (Panel::Running, (0., 9.)),
        ] {
            let mut state = Reveal::default();
            assert!(!state.push(panel, d.into(), 1, Layout::default()));
            for i in 0..4 {
                assert_eq!(
                    state.push(panel, d.into(), 300 + i * 10, Layout::default()),
                    i == 3
                );
            }
            assert!(!state.push(Panel::Dock, (2., 20.).into(), 350, Layout::default()));
            assert!(!state.push(Panel::Dock, (500., 0.).into(), 360, Layout::default()));
        }
    }
}
