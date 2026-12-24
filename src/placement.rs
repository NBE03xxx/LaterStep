//! Each edge has a local coordinate along it and a depth towards the screen.
use super::*;
use edge::Panel::{self, Clip, Dock, Running};
pub const GROUPS: [Panel; 3] = [Dock, Clip, Running];

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum Edge {
    Right,
    Left,
    Bottom,
}
use Edge::*;
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub struct Place {
    pub edge: Edge,
    pub gap: i32,
    pub offset: i32,
}
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub struct Layout {
    pub places: [Place; 3],
    pub corner: u8,
}
impl Default for Layout {
    fn default() -> Self {
        Self {
            places: [Right, Left, Bottom].map(|edge| Place {
                edge,
                gap: 0,
                offset: 0,
            }),
            corner: 3,
        }
    }
}
impl Layout {
    pub fn parse(s: &str) -> Option<Self> {
        let mut layout = Self::default();
        let mut fields = s.split(',');
        for item in &mut layout.places {
            item.edge = match fields.next()? {
                "right" => Right,
                "left" => Left,
                "bottom" => Bottom,
                _ => return None,
            };
            item.gap = fields.next()?.parse().ok()?;
            item.offset = fields.next()?.parse().ok()?;
            if !(0..=100).contains(&item.gap) || !(0..=100000).contains(&item.offset) {
                return None;
            }
        }
        layout.corner = fields.next()?.parse().ok()?;
        let [a, b, c] = layout.places.map(|p| p.edge);
        (a != b && a != c && b != c && layout.corner < 4 && fields.next().is_none())
            .then_some(layout)
    }
    pub fn wire(self) -> String {
        let mut s = String::new();
        for p in self.places {
            let edge = match p.edge {
                Right => "right",
                Left => "left",
                Bottom => "bottom",
            };
            s.push_str(&format!("{edge},{},{},", p.gap, p.offset));
        }
        format!("{s}{}", self.corner)
    }
    pub fn at(self, edge: Edge) -> Panel {
        GROUPS
            .into_iter()
            .find(|p| self.get(*p).edge == edge)
            .unwrap()
    }
    pub fn get(self, p: Panel) -> Place {
        self.places[p as usize]
    }
    pub fn corner_pos(self, areas: &[outputs::Area], size: i32) -> Pos {
        let right = self.corner % 2 == 1;
        let area = areas[if right { areas.len() - 1 } else { 0 }];
        area.loc
            + Pos::from((
                if right { area.size.w - size } else { 0 },
                if self.corner >= 2 {
                    area.size.h - size
                } else {
                    0
                },
            ))
    }
    pub fn move_to(&mut self, p: Panel, edge: Edge, offset: i32) {
        let old = self.get(p);
        let other = self.at(edge);
        self.places[other as usize].edge = old.edge;
        self.places[other as usize].offset = old.offset;
        self.places[p as usize].edge = edge;
        self.places[p as usize].offset = offset.clamp(0, 100000);
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Track {
    pub edge: Edge,
    pub base: Pos,
    pub length: i32,
    pub columns: usize,
    pub offset: i32,
    pub gap: i32,
}
impl Track {
    pub fn pos(self, along: i32, col: i32) -> Pos {
        let a = self.offset + along;
        self.base
            + match self.edge {
                Right => Pos::from((-col * shell::side(), a)),
                Left => Pos::from((col * shell::side(), a)),
                Bottom => Pos::from((a, -col * shell::side())),
            }
    }
    pub fn local(self, p: Pos) -> (i32, i32) {
        let q = p - self.base;
        match self.edge {
            Right => (q.y - self.offset, shell::side() - 1 - q.x),
            Left => (q.y - self.offset, q.x),
            Bottom => (q.x - self.offset, shell::side() - 1 - q.y),
        }
    }
    pub fn fit(mut self, length: i32) -> Self {
        self.offset = self.offset.min((self.length - length).max(0));
        self
    }
}
impl App {
    pub fn layout(&self) -> Layout {
        self.placement
            .drag
            .map_or(self.preferences.current.layout, |d| d.preview)
    }
    pub fn track_for(&self, areas: &[outputs::Area], panel: Panel) -> Track {
        let layout = self.layout();
        let place = layout.get(panel);
        let first = areas
            .first()
            .copied()
            .unwrap_or_else(|| outputs::Area::from_size(self.shell.size));
        let area = if place.edge == Right {
            areas.last().copied().unwrap_or(first)
        } else {
            first
        };
        let w = area.size.w;
        let h = area.size.h;
        let mut gap = place
            .gap
            .min((if place.edge == Bottom { h } else { w } / 2 - shell::side()).max(0));
        if place.edge == Bottom {
            gap = gap.min((h - 3 * shell::side() - shell::row_height()).max(0));
        }
        let (base, length, depth) = match place.edge {
            Bottom => (
                (0, h - shell::side() - gap),
                w,
                h - gap - shell::side() * 2 - shell::row_height(),
            ),
            Left | Right => {
                let mut length = h;
                if place.edge == Left || areas.len() <= 1 {
                    let bottom = layout.at(Bottom);
                    let t = self.track_for(areas, bottom);
                    length -= t.gap + self.panel_span(areas, bottom);
                }
                let opposite = if place.edge == Right { Left } else { Right };
                let reserve = if areas.len() <= 1 {
                    let other = layout.at(opposite);
                    let depth = if panel == Clip && other == Dock {
                        self.panel_span(areas, Dock)
                    } else {
                        shell::side()
                    };
                    depth + layout.get(other).gap
                } else {
                    0
                };
                (
                    (
                        if place.edge == Right {
                            w - gap - shell::side()
                        } else {
                            gap
                        },
                        0,
                    ),
                    length,
                    w - gap - reserve,
                )
            }
        };
        Track {
            edge: place.edge,
            base: area.loc + Pos::from(base),
            gap,
            length: length.max(shell::side()),
            columns: (depth / shell::side()).max(1) as usize,
            offset: place.offset,
        }
    }
    pub fn track(&self, panel: Panel) -> Track {
        self.track_for(&self.areas, panel)
    }
}
#[derive(Default)]
pub struct Movement {
    pub editing: bool,
    pub hover: bool,
    pub drag: Option<Drag>,
}
#[derive(Clone, Copy)]
pub struct Drag {
    pub panel: Panel,
    pub click: Option<shell::Control>,
    pub preview: Layout,
    pub start: Pos,
    pub offset: i32,
}

impl App {
    pub fn moving_cursor(&self) -> bool {
        !self.lock.active
            && self.shell.menu.is_none()
            && self.drag.is_none()
            && self.shell.gesture.is_none()
            && (self.placement.drag.is_some() || self.placement.hover)
    }
    pub fn start_group(&mut self, action: shell::Control, p: Pos, click: bool) -> bool {
        if self.shell.menu.is_some() || self.preferences.open || self.areas.is_empty() {
            return false;
        }
        let Some(panel) = action.panel() else {
            return false;
        };
        let layout = self.preferences.current.layout;
        self.placement.drag = Some(Drag {
            panel,
            start: p,
            click: click.then_some(action),
            preview: layout,
            offset: self.group_track(panel).offset,
        });
        self.shell.hover = None;
        self.dirty = true;
        true
    }
    pub fn preview_group(&mut self, p: Pos) {
        let Some(d) = self.placement.drag else { return };
        let Some(first) = self.areas.first() else {
            return;
        };
        let mut layout = self.preferences.current.layout;
        let old = layout.get(d.panel).edge;
        let side = if p.x < first.size.w / 2 { Left } else { Right };
        let dx = if side == Left {
            p.x
        } else {
            self.shell.size.w - 1 - p.x
        };
        let dy = if p.x < first.size.w {
            first.size.h - 1 - p.y
        } else {
            i32::MAX
        };
        // Stay on the source edge while sliding parallel to it near a corner.
        let across = if old == Bottom {
            p.y - d.start.y
        } else {
            p.x - d.start.x
        };
        let edge = if across.abs() < 5 || dx.min(dy) >= shell::side() {
            old
        } else if dy < dx {
            Bottom
        } else {
            side
        };
        let along = |q: Pos| if edge == Bottom { q.x } else { q.y };
        if (p.x - d.start.x).abs().max((p.y - d.start.y).abs()) >= 5 {
            self.placement.drag.as_mut().unwrap().click = None;
            let offset = if edge == old {
                d.offset + along(p) - along(d.start)
            } else {
                along(p) - shell::side() / 2
            };
            layout.move_to(d.panel, edge, offset);
        }
        self.placement.drag.as_mut().unwrap().preview = layout;
        self.dirty = true;
    }
    pub fn finish_group(&mut self, p: Pos, time: u32) {
        self.preview_group(p);
        let Some(d) = self.placement.drag else { return };
        let mut settings = self.preferences.current;
        if settings.layout != d.preview {
            settings.layout = d.preview;
            settings.layout.places[d.panel as usize].offset = self.group_track(d.panel).offset;
        }
        self.placement = Movement::default();
        self.dirty = true;
        if let Some(action) = d.click {
            if self.control(p) == Some(action) {
                self.activate(action, p, time);
            }
            return;
        }
        if settings == self.preferences.current {
            return;
        }
        let path = gio::glib::user_config_dir().join("laterstep/appearance.ini");
        if let Err(err) = settings.save(&path, None, None) {
            eprintln!("Placement: {err}");
            self.clipboard_notice("配置を保存できませんでした");
            return;
        }
        if std::env::var_os("LATERSTEP_TRACE_MOVE").is_some() {
            println!("placement={}", settings.layout.wire());
        }
        self.apply_preferences(settings);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn swap_and_validate() {
        let mut layout = Layout::default();
        layout.places[0].gap = 25;
        layout.move_to(Dock, Left, 125);
        assert_eq!(layout.at(Right), Clip);
        assert_eq!(layout.get(Dock).gap, 25);
        assert_eq!(Layout::parse(&layout.wire()), Some(layout));
        for bad in [
            "left,0,0,left,0,0,bottom,0,0,3",
            "right,101,0,left,0,0,bottom,0,0,3",
            "right,0,-1,left,0,0,bottom,0,0,3",
            "right,0,0,left,0,0,bottom,0,0,4",
        ] {
            assert!(Layout::parse(bad).is_none());
        }
    }
    #[test]
    fn fit_without_changing_saved_position() {
        for edge in [Right, Left, Bottom] {
            let original = Track {
                edge,
                base: (100, 120).into(),
                length: 450,
                offset: 400,
                columns: 3,
                gap: 20,
            };
            let track = original.fit(3 * shell::side());
            assert_eq!(track.offset, 450 - 3 * shell::side());
            assert_eq!(original.offset, 400);
            let p = track.pos(2 * shell::side(), 1) + Pos::from((20, 20));
            let (a, d) = track.local(p);
            assert_eq!((a / shell::side(), d / shell::side()), (2, 1));
        }
    }
}
