//! Window operations share a surface identity, independent of focus changes.
use super::*;

#[derive(Clone, Copy, Debug, Hash, Eq, PartialEq)]
pub(crate) enum WindowAction {
    Maximize,
    Minimize,
    Shade,
    Above,
    Sticky,
    Remember,
    Forget,
    Close,
}

impl View {
    pub(crate) fn can_shade(&self) -> bool {
        let size = self.window.geometry().size;
        self.decorated() && size.w >= 60 && size.h > 0
    }
    pub(crate) fn folded(&self) -> bool {
        self.shaded && self.can_shade()
    }
    // Unmanaged X11 menus must remain above their owner.
    pub(crate) fn layer(&self, active: bool) -> u8 {
        if !self.managed() {
            3
        } else if active && self.fullscreen() {
            2
        } else {
            u8::from(self.above)
        }
    }
}

impl App {
    // Keep the MRU list intact. Keyboard focus can be below a pinned window.
    pub(crate) fn front_first(&self) -> impl Iterator<Item = (usize, &View)> {
        (0..=3).rev().flat_map(move |layer| {
            self.views
                .iter()
                .enumerate()
                .rev()
                .filter(move |(i, v)| v.layer(*i + 1 == self.views.len()) == layer)
        })
    }
    pub(crate) fn window_menu(&mut self, i: usize, p: Pos) {
        if self.lock.active
            || self.cast.asking()
            || self.drag.is_some()
            || !self.views.get(i).is_some_and(View::managed)
        {
            return;
        }
        self.shell.dismiss_menu();
        self.last_title = None;
        self.focus(i);
        self.shell.window_target = Some(self.views.last().unwrap().surface.clone());
        self.shell.menu = Some(p);
    }
    pub(super) fn window_rows(
        &self,
        tiles: &mut Vec<Tile>,
        target: &WlSurface,
        p: Pos,
        area: outputs::Area,
    ) {
        use WindowAction::*;
        let Some(v) = self.views.iter().find(|v| &v.surface == target) else {
            return;
        };
        let mut items = vec![
            (Minimize, "最小化"),
            (
                Maximize,
                if v.fullscreen() {
                    "全画面表示を解除"
                } else if v.saved.is_some() {
                    "元のサイズに戻す"
                } else {
                    "最大化"
                },
            ),
        ];
        if v.can_shade() {
            items.push((
                Shade,
                if v.folded() {
                    "シェードを解除"
                } else {
                    "シェード（タイトルバーのみ）"
                },
            ));
        }
        items.extend([
            (
                Above,
                if v.above {
                    "✓ 常に手前に表示"
                } else {
                    "常に手前に表示"
                },
            ),
            (
                Sticky,
                if v.sticky {
                    "✓ すべてのワークスペースに表示"
                } else {
                    "すべてのワークスペースに表示"
                },
            ),
        ]);
        if let Some(id) = v.placement_id() {
            let saved = self.geometry.contains(&id);
            if !v.fullscreen() && v.saved.is_none() && !v.folded() {
                items.push((
                    Remember,
                    if saved {
                        "記憶した位置とサイズを更新"
                    } else {
                        "このアプリの位置とサイズを記憶"
                    },
                ));
            }
            if saved {
                items.push((Forget, "位置とサイズの記憶を削除"));
            }
        }
        items.push((Close, "閉じる"));
        let width = scaled_menu_width(312, area.size.w);
        let x = p.x.clamp(area.loc.x, area.loc.x + area.size.w - width);
        let y = p.y.clamp(
            area.loc.y,
            area.loc.y + (area.size.h - items.len() as i32 * row_height()).max(0),
        );
        for (row, (action, name)) in items.into_iter().enumerate() {
            tiles.push(Tile::new(
                x,
                y + row as i32 * row_height(),
                width,
                crate::i18n::tr(name).into(),
                false,
                Control::Window(action),
            ));
        }
    }
    pub(crate) fn window_action(&mut self, target: &WlSurface, action: WindowAction) {
        use WindowAction::*;
        let Some(i) = self
            .views
            .iter()
            .position(|v| &v.surface == target && v.managed())
        else {
            return;
        };
        match action {
            Minimize => self.minimize_window(target),
            Maximize => self.toggle_maximize(i),
            Close => self.views[i].close(),
            Remember | Forget => self.remember_window(i, action == Forget),
            Shade | Above | Sticky => {
                let v = &mut self.views[i];
                match action {
                    Shade if v.can_shade() => v.shaded = !v.shaded,
                    Above => v.above = !v.above,
                    Sticky => v.sticky = !v.sticky,
                    _ => return,
                }
                self.focus(i);
                self.resize_hover = None;
            }
        }
    }
}

#[cfg(feature = "smoke-test")]
impl App {
    pub(crate) fn menu_point(&self, a: WindowAction) -> Pos {
        self.panels()
            .into_iter()
            .find(|t| t.action == Control::Window(a))
            .unwrap()
            .rect
            .loc
            + Pos::from((12, 12))
    }
}

impl App {
    // Only physical motion can change focus. Layout changes, key bindings and
    // synthetic pointer refreshes must not override an explicit selection.
    pub(crate) fn pointer_motion(&mut self, p: Point<f64, Logical>, time: u32) {
        if let Some(tool) = &mut self.picker {
            tool.motion(p);
            self.dirty = true;
            return;
        }
        let ptr = self.seat.get_pointer().unwrap();
        if self.preferences.input.follow
            && !self.lock.active
            && !self.cast.asking()
            && self.drag.is_none()
            && self.shell.menu.is_none()
            && self.shell.gesture.is_none()
            && self.switching.is_none()
            && self.popup_grab.is_none()
            && self.placement.drag.is_none()
            && !self.placement.editing
            && !ptr.is_grabbed()
            && self.shell.pressed.is_none()
            && ptr.current_location() != p
        {
            let i = match self.control(p.to_i32_floor()) {
                Some(
                    Control::Move(i)
                    | Control::Close(i)
                    | Control::Maximize(i)
                    | Control::Minimize(i)
                    | Control::Resize(i, _),
                ) => Some(i),
                None => self.hit(p).map(|(i, _, _)| i),
                _ => None,
            };
            if let Some(i) = i.filter(|&i| {
                i + 1 != self.views.len() && self.views[i].managed() && !self.views[i].folded()
            }) {
                self.focus(i);
            }
        }
        self.motion(p, time);
    }
}
