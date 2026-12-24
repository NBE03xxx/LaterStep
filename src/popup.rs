//! xdg_popup placement and input use the same tree as Window::surface_under.
use super::*;
use smithay::desktop::{
    find_popup_root_surface, get_popup_toplevel_coords, PopupKeyboardGrab, PopupKind,
    PopupPointerGrab, PopupUngrabStrategy,
};
use smithay::input::pointer::Focus;

impl From<PopupKind> for x11::Focus {
    fn from(p: PopupKind) -> Self {
        Self(p.wl_surface().clone(), None)
    }
}
impl From<x11::Focus> for WlSurface {
    fn from(f: x11::Focus) -> Self {
        f.0
    }
}

impl App {
    pub fn position_popup(&self, s: &PopupSurface, pos: PositionerState) {
        let popup = PopupKind::Xdg(s.clone());
        let mut geometry = pos.get_geometry();
        if let Ok(root) = find_popup_root_surface(&popup) {
            if let Some(v) = self.views.iter().find(|v| v.surface == root) {
                let base = v.origin + v.window.geometry().loc + get_popup_toplevel_coords(&popup);
                let anchor = base + pos.anchor_rect.loc;
                if let Some(mut area) = self
                    .areas
                    .iter()
                    .find(|a| a.contains(anchor))
                    .or_else(|| {
                        self.areas.get(outputs::dominant(&self.areas, {
                            let mut bounds = v.window.bbox();
                            bounds.loc += v.origin;
                            bounds
                        }))
                    })
                    .copied()
                {
                    area.loc -= base;
                    geometry = pos.get_unconstrained_geometry(area);
                }
            }
        }
        s.with_pending_state(|state| {
            state.geometry = geometry;
            state.positioner = pos;
        });
    }

    pub fn grab_menu(&mut self, s: PopupSurface, seat: wl_seat::WlSeat, serial: Serial) {
        let popup = PopupKind::Xdg(s.clone());
        let Ok(root) = find_popup_root_surface(&popup) else {
            s.send_popup_done();
            return;
        };
        let ptr = self.seat.get_pointer().unwrap();
        let kb = self.seat.get_keyboard().unwrap();
        if self.lock.active
            || self
                .views
                .last()
                .is_none_or(|v| v.surface != root || v.folded())
            || Seat::<Self>::from_resource(&seat).as_ref() != Some(&self.seat)
            || (ptr.is_grabbed() && !ptr.has_grab(serial) && self.popup_grab.is_none())
        {
            let _ = PopupManager::dismiss_popup(&root, &popup);
            return;
        }
        let focus = self.views.last().unwrap().focus_target();
        if let Ok(grab) = self
            .popups
            .grab_popup::<Self>(focus, popup, &self.seat, serial)
        {
            kb.set_focus(self, grab.current_grab(), serial);
            kb.set_grab(self, PopupKeyboardGrab::new(&grab), serial);
            ptr.set_grab(self, PopupPointerGrab::new(&grab), serial, Focus::Keep);
            self.popup_grab = Some(grab);
        }
    }
    pub fn cleanup_popups(&mut self, time: u32, force: bool) {
        self.popups.cleanup();
        let Some(grab) = self.popup_grab.as_mut() else {
            return;
        };
        if force {
            grab.ungrab(PopupUngrabStrategy::All);
        }
        if force || grab.has_ended() {
            let serial = grab.serial();
            self.popup_grab = None;
            let kb = self.seat.get_keyboard().unwrap();
            let ptr = self.seat.get_pointer().unwrap();
            if kb.has_grab(serial) {
                kb.unset_grab(self);
            }
            if ptr.has_grab(serial) {
                ptr.unset_grab(self, SERIAL_COUNTER.next_serial(), time);
            }
            if !self.lock.active {
                kb.set_focus(
                    self,
                    self.views
                        .last()
                        .filter(|v| !v.folded())
                        .map(View::focus_target),
                    SERIAL_COUNTER.next_serial(),
                );
                self.motion(ptr.current_location(), time);
            }
            self.dirty = true;
        }
    }
}
