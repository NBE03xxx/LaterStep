//! Window geometry is stored in logical coordinates without client shadows.
use super::*;
use outputs::Area;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Reservations {
    left: i32,
    right: i32,
    bottom: i32,
}
impl App {
    pub(crate) fn reservations(&self, areas: &[Area]) -> Reservations {
        let depth = |edge| {
            let p = self.layout().at(edge);
            if !self.preferences.current.always.contains(p) {
                return 2;
            }
            let width = self.panel_span(areas, p);
            self.track_for(areas, p).gap + width + 2
        };
        use placement::Edge::*;
        Reservations {
            left: depth(Left),
            right: depth(Right),
            bottom: depth(Bottom),
        }
    }
}
pub(crate) fn work_area(
    areas: &[Area],
    index: usize,
    decorated: bool,
    reserve: Reservations,
) -> Area {
    let mut area = areas[index];
    let left = if index == 0 { reserve.left } else { 2 };
    let right = if index + 1 == areas.len() {
        reserve.right
    } else {
        2
    };
    let top = if decorated {
        shell::row_height() + 2
    } else {
        2
    };
    area.loc += Pos::from((left, top));
    area.size.w = (area.size.w - left - right).max(1);
    area.size.h = (area.size.h - top - if index == 0 { reserve.bottom } else { 2 }).max(1);
    area
}

// Keep the right-hand controls reachable even when the client's minimum
// width exceeds the output. Do not change normal sizes that already fit.
pub(crate) fn fit_normal(
    mut rect: Area,
    area: Area,
    (min, max): (Size<i32, Logical>, Size<i32, Logical>),
) -> Area {
    let fit = |length: i32, available: i32, lo, hi| {
        let size = if length <= 0 || length > available {
            available * 4 / 5
        } else {
            length
        };
        dimension(size, lo, hi)
    };
    rect.size.w = fit(rect.size.w, area.size.w, min.w, max.w);
    rect.size.h = fit(rect.size.h, area.size.h, min.h, max.h);
    let right = area.loc.x + area.size.w - rect.size.w;
    rect.loc.x = rect.loc.x.max(area.loc.x).min(right);
    rect.loc.y = rect
        .loc
        .y
        .min(area.loc.y + area.size.h - rect.size.h)
        .max(area.loc.y);
    rect
}

impl View {
    pub(crate) fn fullscreen(&self) -> bool {
        self.before_fullscreen.is_some()
    }
    // A first, unmaximized Qt buffer may precede the decoration acknowledgement.
    pub fn note_normal_size(&mut self) {
        if !self.fullscreen()
            && self.saved.is_some_and(|r| r.size.w == 0)
            && !self.top().current_state().states.contains(State::Maximized)
        {
            let size = self.window.geometry().size;
            if let Some(saved) = &mut self.saved {
                saved.size = size;
            }
        }
    }
    pub fn place_decorated(&mut self, areas: &[Area], reserve: Reservations) {
        let current = self.rect();
        let index = outputs::dominant(areas, current);
        let available = work_area(areas, index, true, reserve);
        let limits = self.limits();
        if let Some(saved) = self.saved.as_mut() {
            // Qt can request maximization before xdg-decoration is committed.
            *saved = fit_normal(*saved, available, limits);
            if current != available {
                self.maximize(areas, index, true, reserve);
            }
            return;
        }
        self.fit_initial(available);
    }
    pub(crate) fn fit_initial(&mut self, available: Area) {
        let current = self.rect();
        let normal = fit_normal(current, available, self.limits());
        self.origin = normal.loc - self.window.geometry().loc;
        if normal.size != current.size {
            let top = self.top();
            top.with_pending_state(|s| s.size = Some(normal.size));
            self.anchor = Some(resize::Anchor::placement(normal, top.send_configure()));
        }
    }

    pub fn rect(&self) -> Area {
        let mut r = self.window.geometry();
        r.loc += self.origin;
        r
    }
    pub fn managed(&self) -> bool {
        self.window
            .x11_surface()
            .is_none_or(|x| !x.is_override_redirect())
    }
    pub fn maximize(&mut self, areas: &[Area], index: usize, on: bool, reserve: Reservations) {
        if self.fullscreen() {
            if let Some(top) = self.window.toplevel() {
                top.send_configure();
            }
            return;
        }
        if !self.managed() || areas.is_empty() {
            return;
        }
        let (min, max) = self.limits();
        let fixed = (min.w > 0 && min.w == max.w) || (min.h > 0 && min.h == max.h);
        let mut target = if on && !fixed {
            let current = self.rect();
            self.saved.get_or_insert(current);
            work_area(areas, index, self.decorated(), reserve)
        } else if let Some(saved) = self.saved.take() {
            saved
        } else {
            // The window is already at normal size. A stale maximized flag
            // makes X11 clients request restore repeatedly instead of maximize.
            if let Some(x) = self.window.x11_surface().filter(|x| x.is_maximized()) {
                let _ = x.set_maximized(false);
            }
            if let Some(top) = self.window.toplevel() {
                top.send_configure();
            }
            return;
        };
        let maximized = self.saved.is_some();
        // Before first map the client has no normal geometry yet.
        let known = target.size.w > 0 && target.size.h > 0;
        if known {
            target.size.w = dimension(target.size.w, min.w, max.w);
            target.size.h = dimension(target.size.h, min.h, max.h);
        }
        self.apply_geometry(target, maximized);
    }
    pub(crate) fn apply_geometry(&mut self, target: Area, maximized: bool) {
        let known = target.size.w > 0 && target.size.h > 0;
        if std::env::var_os("LATERSTEP_TRACE_MOVE").is_some() {
            println!(
                "maximize app={:?} on={maximized} target={target:?}",
                self.app_id()
            );
        }
        self.anchor = None;
        self.origin = target.loc - self.window.geometry().loc;
        if let Some(x) = self.window.x11_surface() {
            if x.is_fullscreen() != self.fullscreen() {
                let _ = x.set_fullscreen(self.fullscreen());
            }
            let _ = x.set_maximized(maximized);
            let _ = x.configure(target);
        } else {
            let top = self.top();
            top.with_pending_state(|s| {
                if self.fullscreen() {
                    s.states.set(State::Fullscreen);
                } else {
                    s.states.unset(State::Fullscreen);
                }
                if maximized {
                    s.states.set(State::Maximized);
                } else {
                    s.states.unset(State::Maximized);
                }
                s.size = known.then_some(target.size);
            });
            self.anchor = Some(resize::Anchor::placement(target, top.send_configure()));
        }
    }
    fn suspend(&self, hidden: bool) {
        if std::env::var_os("LATERSTEP_TRACE_MOVE").is_some() {
            println!("minimize app={:?} on={hidden}", self.app_id());
        }
        if let Some(x) = self.window.x11_surface() {
            let _ = x.set_suspended(hidden);
        } else {
            self.top().with_pending_state(|s| {
                if hidden {
                    s.states.set(State::Suspended);
                } else {
                    s.states.unset(State::Suspended);
                }
            });
            self.configure();
        }
    }
}

impl App {
    pub(crate) fn fullscreen_window(
        &mut self,
        surface: &WlSurface,
        on: bool,
        output: Option<&str>,
    ) {
        if self.areas.is_empty() {
            return;
        }
        self.reset_reveal();
        self.finish_window_drag(surface);
        let reserve = self.reservations(&self.areas);
        let Some(v) = self
            .views
            .iter_mut()
            .chain(self.parked.iter_mut().flatten())
            .chain(self.minimized.iter_mut().flatten())
            .find(|v| &v.surface == surface && v.managed())
        else {
            return;
        };
        // Fullscreen is independent of maximization. Repeated requests may change output.
        if on {
            let current = v.rect();
            let index = self
                .layout
                .iter()
                .position(|(name, _)| Some(name.as_str()) == output)
                .unwrap_or_else(|| outputs::dominant(&self.areas, current));
            v.before_fullscreen.get_or_insert(current);
            v.shaded = false;
            v.apply_geometry(self.areas[index], v.saved.is_some());
        } else if let Some(previous) = v.before_fullscreen.take() {
            let index = outputs::dominant(&self.areas, previous);
            if v.saved.is_some() {
                v.maximize(&self.areas, index, true, reserve);
            } else {
                v.apply_geometry(previous, false);
            }
        } else if let Some(top) = v.window.toplevel() {
            top.send_configure();
        }
        self.resize_hover = None;
        self.dirty = true;
    }
    pub fn maximize_window(&mut self, surface: &WlSurface, on: bool) {
        self.reset_reveal();
        self.finish_window_drag(surface);
        let reserve = self.reservations(&self.areas);
        if let Some(v) = self
            .views
            .iter_mut()
            .chain(self.parked.iter_mut().flatten())
            .chain(self.minimized.iter_mut().flatten())
            .find(|v| &v.surface == surface)
        {
            let index = outputs::dominant(&self.areas, v.rect());
            v.maximize(&self.areas, index, on, reserve);
            self.resize_hover = None;
            self.dirty = true;
        }
    }
    fn finish_window_drag(&mut self, surface: &WlSurface) {
        if self.drag.as_ref().is_some_and(|d| {
            self.views
                .iter()
                .any(|v| &v.surface == surface && v.window == d.target)
        }) {
            self.finish_drag(0);
        }
    }
    pub fn toggle_maximize(&mut self, i: usize) {
        self.views[i].shaded = false;
        self.focus(i);
        let v = self.views.last().unwrap();
        if v.fullscreen() {
            self.fullscreen_window(&v.surface.clone(), false, None);
        } else {
            self.maximize_window(&v.surface.clone(), v.saved.is_none());
        }
    }
    pub fn desktop_label(&self) -> &'static str {
        if self.minimized[self.workspace]
            .iter()
            .any(|v| v.desktop_hidden)
        {
            crate::i18n::tr("ウィンドウを復元")
        } else {
            crate::i18n::tr("デスクトップを表示")
        }
    }
    pub fn toggle_desktop(&mut self) {
        self.shell.dismiss_menu();
        let hidden = &mut self.minimized[self.workspace];
        if hidden.iter().any(|v| v.desktop_hidden) {
            for mut v in hidden.extract_if(.., |v| v.desktop_hidden) {
                v.desktop_hidden = false;
                v.suspend(false);
                self.views.push(v);
            }
        } else {
            for mut v in self.views.extract_if(.., |v| v.managed()) {
                v.window.set_activated(false);
                v.desktop_hidden = true;
                v.suspend(true);
                hidden.push(v);
            }
        }
        self.restore_focus();
    }
    pub fn minimize_window(&mut self, surface: &WlSurface) {
        self.reset_reveal();
        self.finish_window_drag(surface);
        for n in 0..workspace::COUNT {
            let stack = if n == self.workspace {
                &mut self.views
            } else {
                &mut self.parked[n]
            };
            let Some(i) = stack
                .iter()
                .position(|v| &v.surface == surface && v.managed())
            else {
                continue;
            };
            let v = stack.remove(i);
            v.window.set_activated(false);
            v.suspend(true);
            self.minimized[n].push(v);
            self.dirty = true;
            if n == self.workspace {
                self.restore_focus();
                self.motion(self.seat.get_pointer().unwrap().current_location(), 0);
            }
            return;
        }
    }
    pub fn unminimize(&mut self, n: usize, i: usize) {
        let mut v = self.minimized[n].remove(i);
        v.desktop_hidden = false;
        v.shaded = false;
        v.suspend(false);
        if n == self.workspace {
            self.views.push(v);
            self.restore_focus();
        } else {
            self.parked[n].push(v);
        }
        self.dirty = true;
    }
}

#[test]
fn normal_window_keeps_title_buttons_inside_work_area() {
    let area = Area::new((1282, 32).into(), (1276, 766).into());
    let normal = Area::new((1376, 96).into(), (800, 520).into());
    let free = (Default::default(), Default::default());
    assert_eq!(fit_normal(normal, area, free), normal);
    let oversize = Area::new((1376, 96).into(), (1280, 800).into());
    for rect in [oversize, Area::default()] {
        let fitted = fit_normal(rect, area, free);
        assert!(area.contains_rect(fitted));
        assert!(fitted.size.w < area.size.w && fitted.size.h < area.size.h);
    }
    let narrow = Area::new((2, 32).into(), (638, 446).into());
    let fixed = fit_normal(normal, narrow, ((800, 500).into(), Default::default()));
    assert_eq!(fixed.size, (800, 500).into());
    assert_eq!(fixed.loc.x + fixed.size.w, 640);
    assert_eq!(fixed.loc.y, 32);
}

#[test]
fn maximize_reserves_panels_only_on_outer_edges() {
    let all = Reservations {
        left: 70,
        right: 70,
        bottom: 70,
    };
    let a = Area::new((0, 0).into(), (1024, 640).into());
    let b = Area::new((1024, 0).into(), (800, 600).into());
    assert_eq!(
        work_area(&[a], 0, true, all),
        Area::new((70, 32).into(), (884, 538).into())
    );
    assert_eq!(
        work_area(&[a, b], 1, false, all),
        Area::new((1026, 2).into(), (728, 596).into())
    );
}

#[test]
fn individual_reservations_follow_output_edges() {
    let first = Area::new((0, 0).into(), (1024, 768).into());
    let last = Area::new((1024, 0).into(), (800, 600).into());
    for mask in 0..8 {
        let left = if mask & 2 != 0 { 70 } else { 2 };
        let right = if mask & 1 != 0 { 206 } else { 2 };
        let bottom = if mask & 4 != 0 { 70 } else { 2 };
        let reserve = Reservations {
            left,
            right,
            bottom,
        };
        let single = work_area(&[first], 0, false, reserve);
        assert_eq!(single.loc.x, left);
        assert_eq!(single.size.w, 1024 - left - right);
        assert_eq!(single.size.h, 768 - bottom - 2);
        let outputs = [first, last];
        assert_eq!(
            work_area(&outputs, 0, false, reserve),
            Area::new((left, 2).into(), (1024 - left - 2, 768 - bottom - 2).into())
        );
        assert_eq!(
            work_area(&outputs, 1, false, reserve),
            Area::new((1026, 2).into(), (800 - right - 2, 596).into())
        );
    }
}
