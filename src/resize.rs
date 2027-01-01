//! Interactive resizing in logical coordinates, including client-side decorations.
use super::*;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::reexports::winit::window::CursorIcon;
use smithay::wayland::{
    compositor::with_states,
    shell::xdg::{SurfaceCachedState, XdgToplevelSurfaceData},
};
pub use xdg_toplevel::ResizeEdge as Edge;
use Edge::{Bottom, BottomLeft, BottomRight, Left, Right, Top, TopLeft, TopRight};

pub const EDGES: [Edge; 8] = [
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
    TopLeft,
];

pub fn direction(edge: Edge) -> (i32, i32) {
    match edge {
        Top => (0, -1),
        TopRight => (1, -1),
        Right => (1, 0),
        BottomRight => (1, 1),
        Bottom => (0, 1),
        BottomLeft => (-1, 1),
        Left => (-1, 0),
        TopLeft => (-1, -1),
        _ => (0, 0),
    }
}

pub fn cursor(edge: Option<Edge>) -> CursorIcon {
    use CursorIcon as C;
    match edge {
        Some(Top) => C::NResize,
        Some(TopRight) => C::NeResize,
        Some(Right) => C::EResize,
        Some(BottomRight) => C::SeResize,
        Some(Bottom) => C::SResize,
        Some(BottomLeft) => C::SwResize,
        Some(Left) => C::WResize,
        Some(TopLeft) => C::NwResize,
        _ => C::Default,
    }
}

type Dimensions = Size<i32, Logical>;

fn edge_at(p: Pos, size: Dimensions) -> Option<Edge> {
    let axis = |n: i32, len: i32| n < 3 || n >= len - 3;
    if size.w <= 0
        || size.h <= 0
        || p.x < -6
        || p.y < -6
        || p.x >= size.w + 6
        || p.y >= size.h + 6
        || !(axis(p.x, size.w) || axis(p.y, size.h))
    {
        return None;
    }
    let side = |n: i32, len: i32| {
        if n < 14.min(len / 2) {
            -1
        } else if n >= len - 14.min(len / 2) {
            1
        } else {
            0
        }
    };
    let d = (side(p.x, size.w), side(p.y, size.h));
    EDGES.into_iter().find(|e| direction(*e) == d)
}

fn requested(
    edge: Edge,
    start: Dimensions,
    delta: Pos,
    min: Dimensions,
    max: Dimensions,
) -> Dimensions {
    let (x, y) = direction(edge);
    (
        dimension(start.w + delta.x * x, min.w, max.w),
        dimension(start.h + delta.y * y, min.h, max.h),
    )
        .into()
}

#[derive(Clone, Copy)]
pub struct Anchor {
    rect: outputs::Area,
    edge: Edge,
    finish: Option<Serial>,
}
impl Anchor {
    // Limit the requested size from the original fixed edge. The client
    // may still be committing earlier frames from this same drag.
    #[cfg(feature = "remote-preview")]
    fn shared_size(
        self,
        area: outputs::Area,
        title: i32,
        delta: Pos,
        min: Dimensions,
        max: Dimensions,
    ) -> Option<Dimensions> {
        let (x, y) = direction(self.edge);
        let start = self.rect;
        let offset = start.loc - area.loc;
        let width = if x < 0 {
            offset.x + start.size.w
        } else {
            area.size.w - offset.x
        };
        let height = if y < 0 {
            offset.y + start.size.h - title
        } else {
            area.size.h - offset.y
        };
        let mut size = requested(self.edge, start.size, delta, min, max);
        size.w = size.w.min(width);
        size.h = size.h.min(height);
        let rect = outputs::Area::new(self.position(size), size);
        (size.w >= min.w.max(1)
            && size.h >= min.h.max(1)
            && rect.loc.y >= area.loc.y + title
            && area.contains_rect(rect))
        .then_some(size)
    }

    pub fn placement(rect: outputs::Area, serial: Serial) -> Self {
        Self {
            rect,
            edge: BottomRight,
            finish: Some(serial),
        }
    }
    fn position(self, size: Dimensions) -> Pos {
        let (x, y) = direction(self.edge);
        let mut loc = self.rect.loc;
        if x < 0 {
            loc.x += self.rect.size.w - size.w;
        }
        if y < 0 {
            loc.y += self.rect.size.h - size.h;
        }
        loc
    }
}

impl View {
    pub fn limits(&self) -> (Dimensions, Dimensions) {
        if let Some(x) = self.window.x11_surface() {
            return (
                x.min_size().unwrap_or_default(),
                x.max_size().unwrap_or_default(),
            );
        }
        with_states(&self.surface, |states| {
            let mut cache = states.cached_state.get::<SurfaceCachedState>();
            let limits = cache.current();
            (limits.min_size, limits.max_size)
        })
    }
    pub fn allowed(&self, edge: Edge) -> Option<Edge> {
        if self
            .window
            .x11_surface()
            .is_some_and(|x| x.is_override_redirect())
        {
            return None;
        }
        let (min, max) = self.limits();
        if self.fullscreen() || self.saved.is_some() {
            return None;
        }
        let (mut x, mut y) = direction(edge);
        if min.w > 0 && min.w == max.w {
            x = 0;
        }
        if min.h > 0 && min.h == max.h {
            y = 0;
        }
        EDGES.into_iter().find(|e| direction(*e) == (x, y))
    }
    pub fn border_edge(&self, local: Pos, mut size: Dimensions, title: i32) -> Option<Edge> {
        size.h += title;
        edge_at(local + Pos::from((0, title)), size).and_then(|e| self.allowed(e))
    }
    pub fn begin_drag(&mut self, button: u32, start: Pos, edge: Option<Edge>) -> Drag {
        let mut rect = self.window.geometry();
        rect.loc += self.origin;
        self.anchor = edge.map(|edge| Anchor {
            rect,
            edge,
            finish: None,
        });
        if edge.is_some() && self.window.toplevel().is_some() {
            self.top()
                .with_pending_state(|s| s.states.set(xdg_toplevel::State::Resizing));
            self.configure();
        }
        Drag {
            selector: Default::default(),
            last_pointer: start,
            preview: None,
            button,
            start,
            origin: self.origin,
            size: rect.size,
            edge,
            target: self.window.clone(),
        }
    }
    pub fn resize_by(&mut self, edge: Edge, start: Dimensions, delta: Pos) {
        let (min, max) = self.limits();
        self.resize_to(requested(edge, start, delta, min, max));
    }
    #[cfg(feature = "remote-preview")]
    pub fn resize_shared(&mut self, area: outputs::Area, title: i32, delta: Pos) {
        let Some(anchor) = self.anchor else { return };
        let (min, max) = self.limits();
        if let Some(size) = anchor.shared_size(area, title, delta, min, max) {
            self.resize_to(size);
        }
    }
    fn resize_to(&mut self, size: Dimensions) {
        self.unsnapped = None;
        if let Some(x) = self.window.x11_surface() {
            if let Some(anchor) = self.anchor {
                let _ = x.configure(outputs::Area::new(anchor.position(size), size));
            }
        } else {
            self.top().with_pending_state(|s| s.size = Some(size));
            self.configure();
        }
    }
    pub fn end_resize(&mut self) {
        if let Some(top) = self.window.toplevel() {
            top.with_pending_state(|s| s.states.unset(xdg_toplevel::State::Resizing));
            let serial = top.send_configure();
            if let Some(a) = &mut self.anchor {
                a.finish = Some(serial);
            }
        } else {
            self.anchor = None;
        }
    }
    pub fn apply_anchor(&mut self) {
        let Some(anchor) = self.anchor else { return };
        if self.window.toplevel().is_none() {
            return;
        }
        // A client can round its size or change shadow margins. Use its committed
        // geometry, including the last response arriving after button release.
        let g = self.window.geometry();
        if g.size.w > 0 && g.size.h > 0 {
            self.origin = anchor.position(g.size) - g.loc;
        }
        if let Some(end) = anchor.finish {
            let done = with_states(&self.surface, |states| {
                states
                    .data_map
                    .get::<XdgToplevelSurfaceData>()
                    .unwrap()
                    .lock()
                    .unwrap()
                    .configure_serial
                    .is_some_and(|ack| ack >= end)
            });
            if done {
                self.anchor = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "remote-preview")]
    #[test]
    fn shared_edges_stay_on_output_and_keep_the_opposite_edge_fixed() {
        let area = outputs::Area::new((-800, 40).into(), (800, 600).into());
        let rect = outputs::Area::new((-650, 160).into(), (300, 200).into());
        for edge in EDGES {
            let anchor = Anchor {
                rect,
                edge,
                finish: None,
            };
            let (x, y) = direction(edge);
            let requested = |distance, max| {
                anchor
                    .shared_size(
                        area,
                        30,
                        (distance * x, distance * y).into(),
                        (100, 80).into(),
                        max,
                    )
                    .unwrap()
            };
            let size = requested(900, (0, 0).into());
            assert_eq!(
                size.w,
                match x {
                    -1 => 450,
                    1 => 650,
                    _ => 300,
                }
            );
            assert_eq!(
                size.h,
                match y {
                    -1 => 290,
                    1 => 480,
                    _ => 200,
                }
            );
            let at = anchor.position(size);
            assert!(area.contains_rect(outputs::Area::new(at, size)));
            assert!(at.y >= area.loc.y + 30);
            let small = requested(-900, (0, 0).into());
            assert_eq!(small.w, if x == 0 { 300 } else { 100 });
            assert_eq!(small.h, if y == 0 { 200 } else { 80 });
            assert_eq!(requested(900, rect.size), rect.size);
            assert!(anchor
                .shared_size(area, 30, Pos::default(), (850, 80).into(), (0, 0).into())
                .is_none());
        }
    }

    #[test]
    fn all_edges_keep_opposite_side_after_clamping() {
        let rect = outputs::Area::new((100, 100).into(), (300, 200).into());
        for edge in EDGES {
            let (x, y) = direction(edge);
            let pos = (150 + x * 150, 100 + y * 100).into();
            assert_eq!(edge_at(pos, rect.size), Some(edge));
            assert_ne!(cursor(Some(edge)), CursorIcon::Default);
            for (distance, w, h) in [(-600, 80, 60), (600, 480, 320)] {
                let size = requested(
                    edge,
                    rect.size,
                    (distance * x, distance * y).into(),
                    (80, 60).into(),
                    (480, 320).into(),
                );
                assert_eq!(size.w, if x == 0 { 300 } else { w });
                assert_eq!(size.h, if y == 0 { 200 } else { h });
                let loc = Anchor {
                    rect,
                    edge,
                    finish: None,
                }
                .position(size);
                assert_eq!(loc.x, if x < 0 { 400 - size.w } else { 100 });
                assert_eq!(loc.y, if y < 0 { 300 - size.h } else { 100 });
            }
        }
    }

    #[test]
    fn fixed_width_and_unbounded_height() {
        assert_eq!(
            requested(
                TopLeft,
                (300, 200).into(),
                (-40, -60).into(),
                (300, 40).into(),
                (300, 0).into()
            ),
            (300, 260).into()
        );
        assert_eq!(edge_at((20, 25).into(), (300, 200).into()), None);
        assert_eq!(edge_at((-7, 20).into(), (300, 200).into()), None);
    }
}
