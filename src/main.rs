// Adapted from Smithay 0.7.0 examples/minimal.rs (MIT, see third_party/Smithay-MIT.txt).
use std::{os::unix::io::OwnedFd, sync::Arc};

use smithay::reexports::calloop::{generic::Generic, EventLoop, Interest, PostAction};
use smithay::{
    backend::renderer::{
        damage::OutputDamageTracker,
        element::{
            surface::{render_elements_from_surface_tree, WaylandSurfaceRenderElement},
            Kind,
        },
        gles::GlesRenderer,
        utils::on_commit_buffer_handler,
        Color32F,
    },
    delegate_compositor, delegate_data_device, delegate_seat, delegate_shm, delegate_xdg_shell,
    input::{keyboard::FilterResult, Seat, SeatHandler, SeatState},
    reexports::wayland_server::{protocol::wl_seat, Display},
    utils::{Serial, Transform},
    wayland::{
        buffer::BufferHandler,
        compositor::{
            with_surface_tree_downward, CompositorClientState, CompositorHandler, CompositorState,
            SurfaceAttributes, TraversalAction,
        },
        selection::{
            data_device::{
                ClientDndGrabHandler, DataDeviceHandler, DataDeviceState, ServerDndGrabHandler,
            },
            primary_selection::{PrimarySelectionHandler, PrimarySelectionState},
            SelectionHandler,
        },
        shell::xdg::{
            PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState,
        },
        shm::{ShmHandler, ShmState},
    },
};
use std::os::fd::AsFd;

use smithay::reexports::wayland_server::{
    backend::{ClientData, ClientId, DisconnectReason},
    protocol::{
        wl_buffer,
        wl_surface::{self, WlSurface},
    },
    Client, ListeningSocket,
};

impl BufferHandler for App {
    fn buffer_destroyed(&mut self, _buffer: &wl_buffer::WlBuffer) {}
}

impl XdgShellHandler for App {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        self.cleanup_popups(0, true);
        let offset = 96 + 60 * (self.views.len() % 6) as i32;
        self.views.push(View {
            surface: surface.wl_surface().clone(),
            anchor: None,
            unsnapped: None,
            saved: None,
            before_fullscreen: None,
            bar_placed: false,
            settings_bar: false,
            hybrid_bar: false,
            placement_checked: false,
            desktop_hidden: false,
            shaded: false,
            above: false,
            sticky: false,
            border: Default::default(),
            window: Window::new_wayland_window(surface),
            origin: (offset, offset).into(),
        });
        self.register_window();
        self.focus(self.views.len() - 1);
    }

    fn fullscreen_request(
        &mut self,
        top: ToplevelSurface,
        output: Option<smithay::reexports::wayland_server::protocol::wl_output::WlOutput>,
    ) {
        let name = output
            .as_ref()
            .and_then(smithay::output::Output::from_resource)
            .map(|o| o.name());
        self.fullscreen_window(top.wl_surface(), true, name.as_deref());
    }
    fn unfullscreen_request(&mut self, top: ToplevelSurface) {
        self.fullscreen_window(top.wl_surface(), false, None);
    }
    fn maximize_request(&mut self, top: ToplevelSurface) {
        self.maximize_window(top.wl_surface(), true);
    }
    fn unmaximize_request(&mut self, top: ToplevelSurface) {
        self.maximize_window(top.wl_surface(), false);
    }
    fn minimize_request(&mut self, top: ToplevelSurface) {
        self.minimize_window(top.wl_surface());
    }
    fn show_window_menu(
        &mut self,
        top: ToplevelSurface,
        seat: wl_seat::WlSeat,
        serial: Serial,
        location: Pos,
    ) {
        if Seat::<Self>::from_resource(&seat).as_ref() != Some(&self.seat) {
            return;
        }
        let ptr = self.seat.get_pointer().unwrap();
        if !ptr.has_grab(serial) {
            return;
        }
        let Some((i, v)) = self.views.iter().enumerate().next_back() else {
            return;
        };
        if v.surface == *top.wl_surface() && ptr.current_focus().is_some_and(|s| s == v.surface) {
            let origin = v.rect().loc;
            let point = Pos::from((
                origin.x.saturating_add(location.x),
                origin.y.saturating_add(location.y),
            ));
            let anchor = if self.areas.iter().any(|a| a.contains(point)) {
                point
            } else {
                ptr.current_location().to_i32_floor()
            };
            self.window_menu(i, anchor);
        }
    }
    fn move_request(&mut self, surface: ToplevelSurface, seat: wl_seat::WlSeat, serial: Serial) {
        if Seat::<Self>::from_resource(&seat).as_ref() == Some(&self.seat) {
            self.client_drag(surface.wl_surface(), Some(serial), None);
        }
    }

    fn resize_request(
        &mut self,
        surface: ToplevelSurface,
        seat: wl_seat::WlSeat,
        serial: Serial,
        edge: resize::Edge,
    ) {
        if Seat::<Self>::from_resource(&seat).as_ref() == Some(&self.seat) {
            self.client_drag(surface.wl_surface(), Some(serial), Some(edge));
        }
    }
    fn app_id_changed(&mut self, _: ToplevelSurface) {
        self.dirty = true;
    }
    fn title_changed(&mut self, _: ToplevelSurface) {
        self.dirty = true;
    }
    fn new_popup(&mut self, s: PopupSurface, pos: PositionerState) {
        self.position_popup(&s, pos);
        let _ = self.popups.track_popup(PopupKind::Xdg(s));
    }

    fn grab(&mut self, s: PopupSurface, seat: wl_seat::WlSeat, serial: Serial) {
        self.grab_menu(s, seat, serial);
    }
    fn reposition_request(&mut self, s: PopupSurface, pos: PositionerState, token: u32) {
        self.position_popup(&s, pos);
        s.send_repositioned(token);
        self.dirty = true;
    }
    fn popup_destroyed(&mut self, _: PopupSurface) {
        self.dirty = true;
    }
}

impl PrimarySelectionHandler for App {
    fn primary_selection_state(&self) -> &PrimarySelectionState {
        &self.primary_state
    }
}
smithay::delegate_primary_selection!(App);

impl DataDeviceHandler for App {
    fn data_device_state(&self) -> &DataDeviceState {
        &self.data_device_state
    }
}

impl CompositorHandler for App {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        if let Some(x) = client.get_data::<smithay::xwayland::XWaylandClientData>() {
            &x.compositor_state
        } else {
            &client.get_data::<ClientState>().unwrap().compositor_state
        }
    }

    fn commit(&mut self, surface: &WlSurface) {
        use smithay::reexports::wayland_server::Resource;
        on_commit_buffer_handler::<Self>(surface);
        self.popups.commit(surface);
        if let Some(PopupKind::Xdg(s)) = self.popups.find_popup(surface) {
            if !s.is_initial_configure_sent() {
                let _ = s.send_configure();
            }
        }

        self.dirty = true;
        if self.lock.active {
            self.lock.note_frame(surface);
        }
        let mut place = false;
        for v in self
            .views
            .iter_mut()
            .chain(self.parked.iter_mut().flatten())
            .chain(self.minimized.iter_mut().flatten())
        {
            let first = v.surface == *surface && v.window.bbox().size.w == 0;
            v.window.on_commit();
            if v.surface != *surface {
                continue;
            }
            v.apply_anchor();
            if v.window.toplevel().is_none() {
                continue;
            }
            if v.window.bbox().size.w == 0 {
                v.bar_placed = false;
                v.settings_bar = false;
                v.hybrid_bar = false;
                continue;
            }
            // Match opted-in main surfaces once, never a transient chooser or prompt.
            if first && v.top().parent().is_none() {
                let id = v.app_id();
                v.hybrid_bar = appearance::desktop().frames.mode(&id) == headerbar::Mode::Hybrid
                    && surface
                        .client()
                        .and_then(|c| c.get_credentials(&self.dh).ok())
                        .is_some_and(|cred| headerbar::matched(&id, cred.pid));
                v.settings_bar = matches!(
                    id.as_str(),
                    pins::CENTER | "org.laterstep.PinSettings" | "org.laterstep.Network"
                ) && surface
                    .client()
                    .and_then(|c| c.get_credentials(&self.dh).ok())
                    .is_some_and(|cred| {
                        if id == pins::CENTER {
                            self.preferences.owns(cred.pid as u32)
                        } else if id == "org.laterstep.Network" {
                            self.shell
                                .network_windows
                                .lock()
                                .unwrap()
                                .contains(&(cred.pid as u32))
                        } else {
                            self.options.owns_editor(cred.pid as u32)
                        }
                    });
            }
            if first && v.settings_bar && !v.fullscreen() && v.saved.is_none() {
                if let Some(area) = self.areas.first() {
                    let bounds = v.window.geometry();
                    v.origin = area.loc
                        + Pos::from((
                            ((area.size.w - bounds.size.w) / 2).max(0),
                            ((area.size.h - bounds.size.h + shell::row_height()) / 2)
                                .max(shell::row_height()),
                        ))
                        - bounds.loc;
                }
            }
            if !v.bar_placed && !self.areas.is_empty() {
                v.note_normal_size();
                place = v.decorated();
                v.bar_placed = place;
            }
        }
        if place {
            let reserve = self.reservations(&self.areas);
            if let Some(v) = self
                .views
                .iter_mut()
                .chain(self.parked.iter_mut().flatten())
                .chain(self.minimized.iter_mut().flatten())
                .find(|v| v.surface == *surface)
            {
                v.place_decorated(&self.areas, reserve);
            }
        }
        self.restore_geometry(surface);
    }
}

impl ShmHandler for App {
    fn shm_state(&self) -> &ShmState {
        &self.shm_state
    }
}

impl SeatHandler for App {
    type KeyboardFocus = x11::Focus;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.seat_state
    }

    fn focus_changed(&mut self, seat: &Seat<Self>, focused: Option<&x11::Focus>) {
        use smithay::reexports::wayland_server::Resource;
        self.text_focus(
            focused
                .filter(|f| f.1.is_none() && !self.lock.active)
                .map(|f| &f.0),
        );
        self.shell.ime.reset_focus();
        smithay::wayland::selection::data_device::set_data_device_focus(
            &self.dh,
            seat,
            focused.and_then(|f| f.0.client()),
        );
    }
    fn cursor_image(
        &mut self,
        _seat: &Seat<Self>,
        _image: smithay::input::pointer::CursorImageStatus,
    ) {
    }
}

mod appearance;
mod apps;
mod buttons;
mod clipboard;
mod design;
mod desktop;
mod edge;
mod effects;
mod equipment;
mod files;
mod geometry;
mod headerbar;
mod i18n;
mod icons;
mod idle;
mod instruments;
#[cfg(feature = "kms")]
mod kms;
mod lock;
mod locker;
mod login_apps;
mod outputs;
mod picker;
mod pin_options;
mod pins;
mod placement;
mod popup;
mod portal;
mod power;
mod preferences;
mod reboot;
#[cfg(feature = "remote-preview")]
mod remote;
#[cfg(feature = "remote-session")]
mod remote_session;
mod resize;
mod resume;
mod scene;
mod scroll;
mod session;
mod share;
mod shell;
mod snap;
mod text_input;
mod wallpaper;
mod window_state;
mod workspace;
mod x11;
mod x11_lazy;
use smithay::utils::IsAlive;
struct App {
    placement: placement::Movement,
    text_input: text_input::Bridge,
    clipboard: clipboard::State,
    files: files::Drag,
    switching: Option<WlSurface>,
    popups: PopupManager,
    popup_grab: Option<PopupGrab<App>>,
    scroll: scroll::Scroll,
    backdrop: Option<effects::Cache>,
    lock: lock::Lock,
    power: power::Power,
    idle: idle::Idle,
    #[cfg(feature = "kms")]
    screenshot: kms::screenshot::Screenshot,
    cast: share::Cast,
    x11: x11::State,
    layout: Vec<(String, f64)>,
    areas: Vec<smithay::utils::Rectangle<i32, Logical>>,
    dh: smithay::reexports::wayland_server::DisplayHandle,
    geometry: geometry::Book,
    resume: resume::Resume,
    last_title: Option<(WlSurface, Pos, u32)>,
    preferences: preferences::State,
    #[cfg(feature = "kms")]
    dmabuf: smithay::wayland::dmabuf::DmabufState,
    #[cfg(feature = "kms")]
    dmabuf_import: Option<kms::dmabuf::Import>,
    reveal: edge::Reveal,
    picker: Option<picker::Picker>,
    pick_redraw: bool,
    options: pin_options::Store,
    shell: shell::Shell,
    workspace: usize,
    minimized: [Vec<View>; workspace::COUNT],
    parked: [Vec<View>; workspace::COUNT],
    consumed: std::collections::HashSet<smithay::backend::input::Keycode>,
    views: Vec<View>,
    dirty: bool,
    drag: Option<Drag>,
    resize_hover: Option<resize::Edge>,
    compositor_state: CompositorState,
    xdg_shell_state: XdgShellState,
    shm_state: ShmState,
    seat_state: SeatState<Self>,
    primary_state: PrimarySelectionState,
    data_device_state: DataDeviceState,

    seat: Seat<Self>,
}

use smithay::{
    backend::input::ButtonState,
    delegate_output,
    desktop::{PopupGrab, PopupKind, PopupManager, Window, WindowSurfaceType},
    input::pointer::{ButtonEvent, MotionEvent},
    output::{Mode, Output, PhysicalProperties, Subpixel},
    utils::{Logical, Point, Size, SERIAL_COUNTER},
    wayland::output::OutputHandler,
};
impl OutputHandler for App {}
delegate_output!(App);
type Pos = Point<i32, Logical>;
struct View {
    surface: WlSurface,
    unsnapped: Option<Size<i32, Logical>>,
    saved: Option<outputs::Area>,
    before_fullscreen: Option<outputs::Area>,
    bar_placed: bool,
    settings_bar: bool,
    hybrid_bar: bool,
    placement_checked: bool,
    desktop_hidden: bool,
    shaded: bool,
    above: bool,
    sticky: bool,
    anchor: Option<resize::Anchor>,
    border: scene::Border,
    window: Window,
    origin: Pos,
}
impl View {
    fn top(&self) -> &ToplevelSurface {
        self.window.toplevel().unwrap()
    }
}
struct Drag {
    selector: snap::Selector,
    last_pointer: Pos,
    preview: Option<(outputs::Area, i32)>,
    edge: Option<resize::Edge>,
    button: u32,
    start: Pos,
    origin: Pos,
    size: Size<i32, Logical>,
    target: Window,
}
const LEFT: u32 = 0x110;
const RIGHT: u32 = 0x111;
impl App {
    fn client_drag(
        &mut self,
        surface: &WlSurface,
        serial: Option<Serial>,
        edge: Option<resize::Edge>,
    ) {
        #[cfg(feature = "remote-preview")]
        if let Some(area) = self.cast.desktop {
            if !self
                .views
                .iter()
                .any(|v| v.surface == *surface && v.managed() && area.contains_rect(v.rect()))
            {
                return;
            }
        }
        if self.lock.active || self.drag.is_some() || self.shell.gesture.is_some() {
            return;
        }
        let ptr = self.seat.get_pointer().unwrap();
        // Only the original left press may start a drag. X11 has no Wayland serial.
        let Some(start) = ptr
            .with_grab(|active, grab| {
                if serial.is_some_and(|s| s != active)
                    || !grab.is::<smithay::input::pointer::ClickGrab<Self>>()
                {
                    return None;
                }
                Some(grab.start_data().clone())
            })
            .flatten()
        else {
            return;
        };
        let Some((mut root, _)) = start.focus else {
            return;
        };
        while let Some(parent) = smithay::wayland::compositor::get_parent(&root) {
            root = parent;
        }
        if start.button != LEFT || root != *surface {
            return;
        }
        let Some(view) = self.views.iter_mut().find(|v| v.surface == root) else {
            return;
        };
        if view.fullscreen() || view.folded() || view.saved.is_some() {
            return;
        }
        let edge = match edge {
            Some(e) => {
                let Some(e) = view.allowed(e) else { return };
                Some(e)
            }
            None => None,
        };
        self.drag = Some(view.begin_drag(LEFT, start.location.to_i32_round(), edge));
        // GTK may wait for the drag threshold before requesting the move.
        self.motion(ptr.current_location(), 0);
    }

    fn finish_drag(&mut self, time: u32) {
        let Some(d) = self.drag.take() else { return };
        self.dirty |= d.preview.is_some();
        let ptr = self.seat.get_pointer().unwrap();
        self.resize_hover = None;
        if d.edge.is_some() {
            if let Some(v) = self.views.iter_mut().find(|v| v.window == d.target) {
                v.end_resize();
            }
        }
        // A client-side title bar received the press. Complete its implicit
        // grab even when a focus or output change interrupts the drag.
        if ptr.is_grabbed() {
            ptr.button(
                self,
                &ButtonEvent {
                    button: d.button,
                    state: ButtonState::Released,
                    time,
                    serial: SERIAL_COUNTER.next_serial(),
                },
            );
            ptr.frame(self);
        }
    }

    fn resize_edge(&self) -> Option<resize::Edge> {
        self.drag.as_ref().map_or(self.resize_hover, |d| d.edge)
    }
    fn focus(&mut self, index: usize) {
        if self.lock.active {
            return;
        }
        self.close_launcher(false);
        self.reset_reveal();
        self.switching = None;
        if index + 1 != self.views.len() {
            self.cleanup_popups(0, true);
        }
        let selected = self.views.remove(index);
        let surface = (!selected.folded()).then(|| selected.focus_target());
        if let (Some(wm), Some(x)) = (&mut self.x11.wm, selected.window.x11_surface()) {
            let _ = wm.raise_window(x);
        }
        self.views.push(selected);
        for (i, v) in self.views.iter().rev().enumerate() {
            if v.window.set_activated(i == 0) {
                v.configure();
            }
        }
        self.seat
            .get_keyboard()
            .unwrap()
            .set_focus(self, surface, SERIAL_COUNTER.next_serial());
        self.dirty = true;
    }
    fn hit(&self, p: Point<f64, Logical>) -> Option<(usize, WlSurface, Pos)> {
        self.hit_excluding_icons(p, self.import_icons())
    }
    fn hit_excluding_icons(
        &self,
        p: Point<f64, Logical>,
        icons: &[u32],
    ) -> Option<(usize, WlSurface, Pos)> {
        self.front_first()
            .filter(|(_, v)| !v.folded())
            .filter(|(_, v)| {
                icons.is_empty()
                    || !v
                        .window
                        .x11_surface()
                        .is_some_and(|x| x.is_override_redirect() && icons.contains(&x.window_id()))
            })
            .find_map(|(i, v)| {
                let (s, offset) = v
                    .window
                    .surface_under(p - v.origin.to_f64(), WindowSurfaceType::ALL)?;
                Some((i, s, v.origin + offset))
            })
    }
    fn motion(&mut self, p: Point<f64, Logical>, time: u32) {
        if self.lock.active {
            return;
        }
        if self.picker.is_some() {
            return;
        }
        if self.slide(p.to_i32_floor(), false) {
            return;
        }
        if self.placement.drag.is_some() {
            self.preview_group(p.to_i32_floor());
            return;
        }
        if let Some(d) = &mut self.shell.gesture {
            d.update(p.to_i32_floor());
            if d.dragging_menu() {
                self.close_launcher(true);
                self.shell.dismiss_menu();
            }
            self.dirty = true;
            return;
        }
        if self.drag.is_some() {
            #[cfg(feature = "remote-preview")]
            if let Some(area) = self.cast.desktop {
                self.remote_drag(area, p.to_i32_floor());
                return;
            }
            let preview = self.preview_snap(p.to_i32_floor());
            let attraction = if preview.is_none()
                && self.preferences.input.attract
                && !self.seat.get_keyboard().unwrap().modifier_state().shift
            {
                self.attraction(p.to_i32_round())
            } else {
                Pos::default()
            };
            let d = self.drag.as_mut().unwrap();
            d.last_pointer = p.to_i32_floor();
            d.preview = preview;
            let delta = p.to_i32_round() - d.start;
            if let Some(v) = self.views.iter_mut().find(|v| v.window == d.target) {
                if let Some(edge) = d.edge {
                    v.resize_by(edge, d.size, delta);
                } else {
                    if delta.x.abs().max(delta.y.abs()) >= 4 {
                        self.last_title = None;
                        if let Some(size) = v.unsnapped.take() {
                            let rect = v.rect();
                            let grab = ((d.start.x - rect.loc.x) as f64
                                / rect.size.w.max(1) as f64)
                                .clamp(0., 1.);
                            let x = d.start.x - (grab * size.w as f64).round() as i32;
                            let y = d.start.y - (d.start.y - rect.loc.y).min(size.h - 1);
                            v.apply_geometry(outputs::Area::new((x, y).into(), size), false);
                            d.origin = v.origin;
                            d.size = size;
                        }
                    } else if v.unsnapped.is_some() {
                        return;
                    }
                    v.relocate(d.origin + delta + attraction);
                }
                self.dirty = true;
            }
            return;
        }
        if self.files.icon.is_some() {
            self.dirty = true;
        }
        let ptr = self.seat.get_pointer().unwrap();
        let mut rim = false;
        let control = self.panel_hit(p.to_i32_floor(), &mut rim);
        if rim != self.placement.hover {
            self.placement.hover = rim;
            self.dirty = true;
        }
        let edge = match control {
            Some(shell::Control::Resize(_, edge)) => Some(edge),
            _ => None,
        };
        if self.resize_hover != edge {
            self.resize_hover = edge;
            self.dirty = true;
        }
        if self.shell.menu.is_some() && p != ptr.current_location() {
            self.shell.pointer_menu();
        }
        let hover = control.filter(|c| {
            #[cfg(feature = "remote-session")]
            if matches!(
                c,
                shell::Control::RemoteGrant(_)
                    | shell::Control::StopCast
                    | shell::Control::RemoteHide
            ) {
                return true;
            }
            self.shell.menu.is_some()
                || self.shell.launcher.is_some()
                || matches!(
                    c,
                    shell::Control::Clip
                        | shell::Control::Pin(..)
                        | shell::Control::Raise(..)
                        | shell::Control::Media(..)
                        | shell::Control::Desktop
                )
        });
        if hover != self.shell.hover {
            self.shell.hover = hover;
            self.dirty = true;
        }
        let target = if control.is_some() {
            None
        } else {
            let hit = self.hit(p);
            #[cfg(feature = "remote-preview")]
            let hit = hit.filter(|(i, _, _)| {
                self.cast.desktop.is_none_or(|area| {
                    area.contains(p.to_i32_floor()) && area.contains_rect(self.views[*i].rect())
                })
            });
            hit.map(|(_, s, o)| (s, o.to_f64()))
        };
        if let Some((surface, _)) = &target {
            self.maybe_import_drag(surface, time);
        }
        ptr.motion(
            self,
            target,
            &MotionEvent {
                location: p,
                serial: SERIAL_COUNTER.next_serial(),
                time,
            },
        );
        ptr.frame(self);
    }
    fn button(&mut self, p: Point<f64, Logical>, button: u32, state: ButtonState, time: u32) {
        if state == ButtonState::Pressed {
            self.shell.super_tap = None;
            self.text_input.cancel_read();
            self.text_input.cancel_copy();
        }
        if self.lock.active {
            return;
        }
        #[cfg(feature = "remote-session")]
        if button == LEFT && self.cast.session.is_some() && self.cast.asking() {
            let choice = match self.control(p.to_i32_floor()) {
                Some(shell::Control::RemoteGrant(control)) => Some(control),
                _ => None,
            };
            let session = self.cast.session.as_mut().unwrap();
            if state == ButtonState::Pressed && choice.is_some() {
                session.pressed = choice;
                return;
            }
            if state == ButtonState::Released {
                if let Some(pressed) = session.pressed.take() {
                    if choice == Some(pressed)
                        && !self.lock.requested
                        && !self.lock.sleeping
                        && !self.cast.paused
                    {
                        self.cast.request.as_mut().unwrap().control = pressed;
                        self.cast.active = true;
                        self.dirty = true;
                    }
                    return;
                }
            }
        }
        if self.pick_button(p, button, state) {
            return;
        }
        if self.placement.drag.is_some() {
            if button == LEFT && state == ButtonState::Released {
                self.finish_group(p.to_i32_floor(), time);
                self.motion(p, time);
            }
            return;
        }
        if self.switching.take().is_some() {
            self.dirty = true;
        }
        self.reveal.cancel();
        if self.shell.gesture.is_some() {
            if button == LEFT && state == ButtonState::Released {
                self.drop_icon(p.to_i32_floor(), time);
                self.motion(p, time);
            }
            return;
        }
        if state == ButtonState::Released && self.shell.pressed == Some(button) {
            self.shell.pressed = None;
            if button == LEFT {
                self.slide(p.to_i32_floor(), true);
            }
            self.motion(p, time);
            return;
        }
        if self.shell.launcher.is_some() {
            if state == ButtonState::Pressed {
                self.launcher_click(p.to_i32_floor(), button);
            }
            return;
        }
        if let Some(d) = &self.drag {
            if button == d.button && state == ButtonState::Released {
                if let Some(edge) = d.edge {
                    if std::env::var_os("LATERSTEP_TRACE_MOVE").is_some() {
                        if let Some(v) = self.views.iter().find(|v| v.window == d.target) {
                            let size = v.window.geometry().size;
                            println!(
                                "resize app={:?} edge={edge:?} client={} from={}x{} to={}x{}",
                                v.app_id(),
                                self.seat.get_pointer().unwrap().is_grabbed(),
                                d.size.w,
                                d.size.h,
                                size.w,
                                size.h
                            );
                        }
                    }
                } else if button == LEFT && std::env::var_os("LATERSTEP_TRACE_MOVE").is_some() {
                    if let Some(view) = self.views.iter().find(|v| v.window == d.target) {
                        println!(
                            "move app={:?} client={} from={},{} to={},{}",
                            view.app_id(),
                            self.seat.get_pointer().unwrap().is_grabbed(),
                            d.origin.x,
                            d.origin.y,
                            view.origin.x,
                            view.origin.y
                        );
                    }
                }
                if let Some((target, _)) = d.preview {
                    if let Some(v) = self.views.iter_mut().find(|v| v.window == d.target) {
                        v.unsnapped = Some(d.size);
                        v.apply_geometry(target, false);
                    }
                }
                self.finish_drag(time);
                self.motion(p, time);
            }
            return;
        }
        let ptr = self.seat.get_pointer().unwrap();
        if state == ButtonState::Pressed && !ptr.is_grabbed() {
            let pos = p.to_i32_floor();
            let mut rim = false;
            let control = self.panel_hit(pos, &mut rim);
            self.outside_drawer(control);
            let explicit =
                self.placement.editing || self.seat.get_keyboard().unwrap().modifier_state().alt;
            if button == LEFT
                && (rim || explicit)
                && control.is_some_and(|c| self.start_group(c, pos, !explicit))
            {
                return;
            }
            if self.placement.editing {
                self.placement.editing = false;
                self.shell.pressed = Some(button);
                self.dirty = true;
                return;
            }
            if control.is_some() || (button == RIGHT && self.hit(p).is_none()) {
                let action = match (button, control) {
                    (LEFT, Some(action)) => action,
                    (RIGHT, None) => shell::Control::Menu,
                    (RIGHT, Some(shell::Control::Switch(n))) if self.shell.clip_menu => {
                        shell::Control::Send(n)
                    }
                    (RIGHT, Some(action @ shell::Control::Launch(_))) => self.secondary(
                        action,
                        self.seat.get_keyboard().unwrap().modifier_state().shift,
                    ),
                    (RIGHT, Some(action)) if self.shell.menu.is_none() => self.secondary(
                        action,
                        self.seat.get_keyboard().unwrap().modifier_state().shift,
                    ),
                    _ => shell::Control::Dismiss,
                };
                if button == LEFT && self.start_slider(action, pos) {
                    self.shell.pressed = Some(button);
                    return;
                }
                if button == LEFT && self.begin_icon(action, pos) {
                    return;
                }
                self.activate(action, pos, time);
                if self.drag.is_none() {
                    self.shell.pressed = Some(button);
                }
                return;
            }
            // X11 override-redirect menus receive pointer events below, but
            // their owner must keep keyboard focus and the text selection.
            if let Some((i, _, _)) = self.hit(p).filter(|(i, _, _)| self.views[*i].managed()) {
                self.focus(i);
                if self.seat.get_keyboard().unwrap().modifier_state().alt
                    && matches!(button, LEFT | RIGHT)
                {
                    let v = self.views.last_mut().unwrap();
                    if v.fullscreen() || v.saved.is_some() {
                        self.shell.pressed = Some(button);
                        return;
                    }
                    let edge = if button == RIGHT {
                        let Some(edge) = v.allowed(resize::Edge::BottomRight) else {
                            self.shell.pressed = Some(button);
                            return;
                        };
                        Some(edge)
                    } else {
                        None
                    };
                    self.drag = Some(v.begin_drag(button, p.to_i32_round(), edge));
                    return;
                }
            }
        }
        if button == LEFT
            && state == ButtonState::Released
            && ptr
                .with_grab(|_, g| g.is::<smithay::wayland::selection::data_device::DnDGrab<Self>>())
                .unwrap_or(false)
        {
            self.drop_x11_files(p);
        }
        if button == LEFT && state == ButtonState::Pressed {
            self.files.probe = None;
        }
        self.motion(p, time);
        if button == LEFT && state == ButtonState::Released {
            self.files.probe = None;
            self.release_import(time);
        }
        ptr.button(
            self,
            &ButtonEvent {
                button,
                state,
                time,
                serial: SERIAL_COUNTER.next_serial(),
            },
        );
        ptr.frame(self);
    }
}
smithay::delegate_fractional_scale!(App);
smithay::delegate_viewporter!(App);
impl smithay::wayland::fractional_scale::FractionalScaleHandler for App {
    fn new_fractional_scale(&mut self, surface: WlSurface) {
        smithay::wayland::compositor::with_states(&surface, |data| {
            prefer_scale(&surface, data, self.shell.scale.max(1.))
        });
    }
}
fn prefer_scale(surface: &WlSurface, data: &smithay::wayland::compositor::SurfaceData, scale: f64) {
    use smithay::wayland::compositor::send_surface_state;
    send_surface_state(surface, data, scale.ceil() as i32, Transform::Normal);
    smithay::wayland::fractional_scale::with_fractional_scale(data, |fractional| {
        fractional.set_preferred_scale(scale)
    });
}
fn pointer_position((x, y): (f64, f64), scale: f64) -> Point<f64, Logical> {
    (x / scale, y / scale).into()
}
#[test]
fn scaled_pointer() {
    assert_eq!(pointer_position((25., 61.), 2.), Point::from((12.5, 30.5)));
}
const KEY_REPEAT_DELAY: i32 = 200;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--lock-client")) {
        return locker::run();
    }
    if x11_lazy::is_helper() {
        return x11_lazy::wait();
    }
    session::start();
    let result = run();
    if result.is_ok() && resume::login() {
        let _ = std::fs::remove_file(equipment::path("session.active"));
    }
    session::record(if result.is_ok() {
        "exit=0"
    } else {
        "exit=error"
    });
    result
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(feature = "smoke-test")]
    if std::env::var_os("LATERSTEP_SMOKE").is_none() {
        return Err("Run the smoke-test binary through scripts/smoke.sh".into());
    }
    let mut recovery = resume::prepare();
    let _button_theme = match appearance::init() {
        Ok(theme) => theme,
        Err(err) => {
            if !resume::login() || !appearance::invalid_user_file() {
                return Err(err);
            }
            resume::quarantine(&equipment::path("appearance.ini"))?;
            recovery = true;
            appearance::init()?
        }
    };
    let _frame = headerbar::init().unwrap_or_else(|e| {
        eprintln!("Hybrid: {e}");
        None
    });
    let mut args = std::env::args_os().skip(1).peekable();
    #[cfg(feature = "kms")]
    let bench = args.peek().is_some_and(|s| s == "--bench-render");
    #[cfg(feature = "kms")]
    if bench {
        args.next();
        if args.peek().is_some() {
            return Err("usage: laterstep --bench-render".into());
        }
    }
    let direct = args.peek().is_some_and(|s| s == "--drm");
    if direct {
        args.next();
    }
    let x11 = args.peek().is_some_and(|a| a == "--xwayland");
    if x11 {
        args.next();
    }
    let portal = args.peek().is_some_and(|a| a == "--portal");
    let share = if portal || args.peek().is_some_and(|a| a == "--share") {
        args.next();
        let name = args
            .next()
            .and_then(|v| v.into_string().ok())
            .ok_or("missing output for --share or --portal")?;
        if name.is_empty()
            || (direct && name.starts_with("Nested-"))
            || (!direct && !(1..=appearance::get().outputs).any(|i| name == format!("Nested-{i}")))
        {
            return Err("unknown --share output".into());
        }
        Some(name)
    } else {
        None
    };
    if let Some(arg) = args.next() {
        if direct || x11 || share.is_some() || arg != "--run" {
            return Err("usage: laterstep [--drm] [--xwayland] [--share OUTPUT | --portal OUTPUT] or laterstep --run PROGRAM [ARG...]".into());
        }
        use std::os::unix::process::CommandExt;
        let display = std::env::var("WAYLAND_DISPLAY")?;
        let login_socket = std::env::var("XDG_CURRENT_DESKTOP").as_deref() == Ok("LaterStep")
            && display
                .strip_prefix("wayland-")
                .is_some_and(|n| n.parse::<u32>().is_ok());
        if !display.starts_with("laterstep-") && !login_socket {
            return Err("set WAYLAND_DISPLAY to the LaterStep socket".into());
        }
        let err = std::process::Command::new(args.next().ok_or("missing program")?)
            .args(args)
            .env_remove("WAYLAND_SOCKET")
            .envs(appearance::get().vars())
            .exec();
        return Err(err.into());
    }
    let mut display = Display::<App>::new()?;
    let dh = display.handle();
    let _viewporter = smithay::wayland::viewporter::ViewporterState::new::<App>(&dh);
    let _fractional =
        smithay::wayland::fractional_scale::FractionalScaleManagerState::new::<App>(&dh);
    let _outputs = smithay::wayland::output::OutputManagerState::new_with_xdg_output::<App>(&dh);
    let _decorations =
        smithay::wayland::shell::xdg::decoration::XdgDecorationState::new::<App>(&dh);
    let mut seat_state = SeatState::new();
    let mut seat = seat_state.new_wl_seat(&dh, "LaterStep");
    let mut input = equipment::Input::load();
    if seat
        .add_keyboard(input.xkb(), input.delay, input.rate)
        .is_err()
    {
        input.layout = "auto".into();
        seat.add_keyboard(Default::default(), input.delay, input.rate)?;
    }
    seat.add_pointer();
    let mut reactor = EventLoop::<App>::try_new()?;
    let mut app = App {
        placement: Default::default(),
        text_input: Default::default(),
        clipboard: clipboard::State::new(reactor.handle())?,
        files: Default::default(),
        switching: None,
        popups: Default::default(),
        popup_grab: None,
        scroll: Default::default(),
        backdrop: None,
        lock: lock::Lock::new(&dh),
        power: Default::default(),
        idle: idle::Idle::new(),
        #[cfg(feature = "kms")]
        screenshot: Default::default(),
        cast: share::Cast::new(share.clone(), portal),
        x11: x11::State::new(&dh, reactor.handle()),
        layout: vec![],
        areas: vec![],
        dh: dh.clone(),
        geometry: geometry::Book::load(),
        resume: Default::default(),
        last_title: None,
        preferences: preferences::State::new(reactor.handle(), input)?,
        #[cfg(feature = "kms")]
        dmabuf: smithay::wayland::dmabuf::DmabufState::new(),
        #[cfg(feature = "kms")]
        dmabuf_import: None,
        reveal: Default::default(),
        picker: None,
        pick_redraw: false,
        options: Default::default(),
        shell: Default::default(),
        workspace: 0,
        minimized: Default::default(),
        parked: Default::default(),
        consumed: Default::default(),
        seat,
        seat_state,
        compositor_state: CompositorState::new::<App>(&dh),
        xdg_shell_state: XdgShellState::new::<App>(&dh),
        shm_state: ShmState::new::<App>(&dh, vec![]),
        primary_state: PrimarySelectionState::new::<App>(&dh),
        data_device_state: DataDeviceState::new::<App>(&dh),
        dirty: true,
        views: vec![],
        drag: None,
        resize_hover: None,
    };
    #[cfg(feature = "kms")]
    if bench {
        return kms::bench::run(&mut app);
    }
    let mut host: Box<dyn outputs::Backend> = if direct {
        #[cfg(not(feature = "kms"))]
        return Err("Build with --features kms to enable --drm".into());
        #[cfg(feature = "kms")]
        {
            let host = kms::Kms::new(reactor.handle())?;
            if std::env::var("LATERSTEP_DMABUF").as_deref() == Ok("1") {
                host.enable_dmabuf(&mut app)?;
            }
            Box::new(host)
        }
    } else {
        Box::new(outputs::Host::new(&dh, appearance::get().outputs)?)
    };

    #[cfg(feature = "kms")]
    if direct {
        let available = std::path::Path::new("/usr/bin/swaylock").exists();
        if !available {
            eprintln!("swaylock missing: no automatic lock on sleep");
        }
        if available || share.is_some() {
            lock::watch_sleep(reactor.handle(), available)?;
        }
    }
    shell::set_text_scale(app.preferences.design.style.text_scale);
    app.power.direct = direct;
    if direct {
        smithay::wayland::idle_inhibit::IdleInhibitManagerState::new::<App>(&app.dh);
    }
    let login_portal = direct && resume::login() && share.is_none();
    if portal || login_portal {
        if let Err(err) = portal::start(reactor.handle(), direct) {
            if !login_portal {
                return Err(err);
            }
            session::record("screencast=unavailable");
        } else if login_portal {
            session::record("screencast=ready");
        }
    }
    // Strict Snap clients only have access to wayland-N in the login runtime.
    let snap_test = cfg!(feature = "smoke-test")
        && std::env::var("LATERSTEP_IME_CLIENT").as_deref() == Ok("firefox");
    let prefix = if (direct
        && (resume::login() || std::env::var("LATERSTEP_FIREFOX_TEST").as_deref() == Ok("1")))
        || snap_test
    {
        "wayland"
    } else {
        "laterstep"
    };
    let listener = ListeningSocket::bind_auto(prefix, 0..32)?;
    app.shell.socket = listener.socket_name().unwrap().to_owned();
    if let Err(e) = shell::notifications::start(reactor.handle(), direct) {
        eprintln!("notifications: {e}");
    }
    let _xserver = if x11 {
        Some(x11::start(&mut app, false, reactor.handle())?)
    } else if std::path::Path::new("/usr/bin/Xwayland").exists() {
        x11::start(&mut app, true, reactor.handle())
            .map_err(|err| eprintln!("XWayland compatibility unavailable: {err}"))
            .ok()
    } else {
        None
    };
    let _session = session::activate(&app.shell.socket, direct, app.x11.display.as_ref());
    let mut auth_agent = session::AuthAgent::start(&app.shell.socket, direct);
    let reboot_test =
        cfg!(feature = "smoke-test") && std::env::var_os("LATERSTEP_REBOOT_TEST").is_some();
    if reboot_test {
        app.power.direct = true;
    }
    if (direct && resume::login()) || reboot_test {
        if let Err(e) = reboot::start(reactor.handle()) {
            eprintln!("Session reboot: {e}");
        }
    }
    app.shell.pins = match pins::Pins::load(&pins::path()) {
        Err(e) if resume::login() && e.kind() == std::io::ErrorKind::InvalidData => {
            resume::quarantine(&pins::path())?;
            recovery = true;
            pins::Pins::load(&pins::path())?
        }
        other => other?,
    };
    if let Err(e) = shell::ime::start(reactor.handle(), &mut app, direct) {
        eprintln!("Mozc startup: {e}");
    }
    if let Err(e) = shell::tray::start(reactor.handle(), &mut app) {
        eprintln!("Tray startup: {e}");
    }
    shell::status::watch(reactor.handle(), &mut app)?;
    shell::devices::init(reactor.handle(), &mut app)?;
    app.shell.icons.start(reactor.handle())?;
    pin_options::start(reactor.handle(), &mut app)?;
    println!("ui-language={}", i18n::language());
    println!(
        "WAYLAND_DISPLAY={}",
        listener.socket_name().unwrap().to_string_lossy()
    );
    let start = std::time::Instant::now();
    let mut frames = 0u64;
    let mut first_frame = true;
    let mut first_window = direct;
    #[cfg(feature = "power-preview")]
    let mut update_preview = !direct && std::env::var_os("LATERSTEP_UPDATE_PREVIEW").is_some();
    let mut open_appearance = !resume::login()
        && std::env::var("LATERSTEP_LOCALE_TEST").as_deref() == Ok("1")
        && matches!(
            std::env::var("LATERSTEP_LOCALE_PAGE").as_deref(),
            Ok("appearance") | Ok("remote")
        );
    #[cfg(feature = "remote-preview")]
    if !direct
        && std::env::var("LATERSTEP_RDP_PREVIEW").as_deref() == Ok("1")
        && std::env::var_os("LATERSTEP_SMOKE").is_none()
    {
        app.preferences.open(&app.shell.socket);
    }
    #[cfg(feature = "remote-session")]
    {
        app.cast.allow_session = remote_session::installed()
            && !recovery
            && !cfg!(feature = "smoke-test")
            && !portal
            && share.is_none()
            && (login_portal
                || (!direct && std::env::var("LATERSTEP_RDP_SESSION").as_deref() == Ok("1")))
            && std::env::var_os("LATERSTEP_RDP_PREVIEW").is_none()
            && std::env::var_os("LATERSTEP_REMOTE_PREVIEW").is_none();
        app.preferences.remote_enabled = app.cast.allow_session;
    }
    let mut startup = resume::login()
        || (cfg!(feature = "smoke-test") && std::env::var_os("LATERSTEP_TRAY_TEST").is_some());
    if recovery {
        startup = false;
        session::record("session=recovery");
        app.local_notice(
            "セッションの復旧",
            "前回の終了または設定に問題があったため、今回は自動起動とアプリの復元を停止しました。",
        );
    } else if resume::login() {
        app.resume = resume::Resume::take(&app.geometry);
        app.workspace = app.resume.active;
    }
    let mut reported_size = None;
    let mut last_report = start;
    let stats = std::env::var_os("LATERSTEP_STATS").is_some();
    let mut shown = None;
    // Wake calloop on termination so the XWayland lock and sockets are dropped.
    let (mut stop, notify) = std::os::unix::net::UnixStream::pair()?;
    stop.set_nonblocking(true)?;
    for signal in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
        signal_hook::low_level::pipe::register(signal, notify.try_clone()?)?;
    }
    // Wake even when the shared output is idle. Stopping never enables capture.
    let mut end_share = if share.is_some() {
        let (reader, writer) = std::os::unix::net::UnixStream::pair()?;
        reader.set_nonblocking(true)?;
        signal_hook::low_level::pipe::register(signal_hook::consts::SIGUSR1, writer)?;
        Some(reader)
    } else {
        None
    };
    let (mut lock_signal, writer) = std::os::unix::net::UnixStream::pair()?;
    lock_signal.set_nonblocking(true)?;
    signal_hook::low_level::pipe::register(signal_hook::consts::SIGUSR2, writer)?;
    for fd in [
        lock_signal.as_fd(),
        stop.as_fd(),
        listener.as_fd(),
        display.as_fd(),
    ]
    .into_iter()
    .chain(host.fd())
    .chain(end_share.iter().map(AsFd::as_fd))
    {
        reactor.handle().insert_source(
            Generic::new(
                fd.try_clone_to_owned()?,
                Interest::READ,
                smithay::reexports::calloop::Mode::Level,
            ),
            |_, _, _| Ok(PostAction::Continue),
        )?;
    }
    #[cfg(feature = "smoke-test")]
    let mut check = smoke::Check::default();
    #[cfg(feature = "smoke-test")]
    if std::env::var_os("LATERSTEP_RESUME_TEST").is_some()
        || std::env::var_os("LATERSTEP_SOAK").is_some()
        || std::env::var_os("LATERSTEP_SETTINGS_BAR_TEST").is_some()
        || std::env::var_os("LATERSTEP_FRAME_TEST").is_some()
        || std::env::var_os("LATERSTEP_CSD_TEST").is_some()
        || std::env::var_os("LATERSTEP_SNAP_TEST").is_some()
        || std::env::var_os("LATERSTEP_VM_DISPLAY").is_some()
        || std::env::var_os("LATERSTEP_DEVICE_TEST").is_some()
        || std::env::var_os("LATERSTEP_IME_TEST").is_some()
        || std::env::var_os("LATERSTEP_LAUNCHER_TEST").is_some()
        || std::env::var_os("LATERSTEP_SCROLL_TEST").is_some()
        || std::env::var_os("LATERSTEP_TRANSFER_TEST").is_some()
        || std::env::var_os("LATERSTEP_X11_LAZY_TEST").is_some()
        || std::env::var_os("LATERSTEP_LOGIN_TEST").is_some()
    {
        use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
        let interval = std::time::Duration::from_millis(100);
        reactor
            .handle()
            .insert_source(Timer::from_duration(interval), move |_, _, app| {
                app.dirty = true;
                TimeoutAction::ToDuration(interval)
            })?;
    }
    loop {
        let mut events = host.pump();
        let timeout = if app.dirty || app.lock.requested || !events.is_empty() {
            Some(std::time::Duration::ZERO)
        } else if stats {
            Some(std::time::Duration::from_secs(1).saturating_sub(last_report.elapsed()))
        } else {
            None
        };
        let health = app
            .cast
            .stream
            .as_ref()
            .map(|_| std::time::Duration::from_secs(1));
        #[cfg(feature = "remote-preview")]
        let health = if app.cast.input.is_some() {
            Some(std::time::Duration::from_millis(8))
        } else {
            health
        };
        #[cfg(feature = "remote-session")]
        let health = if app.cast.session.is_some() && app.cast.input.is_none() {
            Some(std::time::Duration::from_millis(80))
        } else {
            health
        };
        let timeout = timeout
            .into_iter()
            .chain(app.reveal.timeout())
            .chain(app.drawer_timeout())
            .chain(app.drag.as_ref().and_then(|d| d.selector.timeout()))
            .chain(app.notice_timeout())
            .chain(app.shell.ime.popup_timeout())
            .chain(app.clock_timeout())
            .chain(app.instrument_timeout())
            .chain(app.device_timeout())
            .chain(app.power.timeout())
            .chain(app.lock.reap_timeout())
            .chain(app.lock.resume_timeout())
            .chain(app.idle_timeout())
            .chain(app.preferences.displays.timeout())
            .chain(health)
            .min();
        reactor.dispatch(timeout, &mut app)?;
        use std::io::Read;
        match stop.read(&mut [0]) {
            Ok(_) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => (),
            Err(e) => return Err(e.into()),
        }
        if let Some(reader) = &mut end_share {
            match reader.read(&mut [0; 64]) {
                Ok(_) => app.stop_cast("requested"),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => (),
                Err(e) => return Err(e.into()),
            }
        }
        if let Some(stream) = app.cast.stream.as_mut() {
            if let Err(e) = stream.check() {
                app.stop_cast(&e.to_string());
            }
        }
        events.extend(host.pump());
        app.check_idle();
        let size = host.update(&mut app)?;
        #[cfg(feature = "power-preview")]
        if update_preview && !app.areas.is_empty() && start.elapsed().as_secs() >= 2 {
            update_preview = false;
            app.update_notice("0.4.0 (TEST)");
        }
        if open_appearance && !app.areas.is_empty() {
            open_appearance = false;
            app.preferences.open(&app.shell.socket);
        }
        let time = start.elapsed().as_millis() as u32;
        if !host.input(&mut app, events, time) {
            return Ok(());
        }
        app.expire_reveal(time);
        app.expire_selector();
        if lock_signal.read(&mut [0; 64]).is_ok() {
            app.lock.requested = true;
        }
        if app.process_power() {
            app.save_session();
            return Ok(());
        }
        if app.lock.requested {
            if let Err(e) = app.launch_lock() {
                // An external suspend can proceed even if spawning swaylock
                // fails. Keep the delay until the opaque shield is visible.
                if app.lock.sleeping && !app.lock.active {
                    app.shield_lock();
                }
                app.lock.failed = true;
                app.power.cancel_suspend();
                app.dirty = true;
                eprintln!("lock failed: {e}");
            }
        }
        #[cfg(feature = "remote-session")]
        app.poll_session();
        #[cfg(feature = "remote-preview")]
        app.pump_remote(time);
        while let Some(stream) = listener.accept()? {
            display
                .handle()
                .insert_client(stream, Arc::new(ClientState::default()))?;
        }
        display.dispatch_clients(&mut app)?;
        app.lock.check_locker();
        app.check_resume();
        if auth_agent.as_mut().is_some_and(session::AuthAgent::exited) {
            auth_agent = None;
        }
        app.cleanup_popups(time, false);
        let lost = app
            .views
            .last()
            .is_some_and(|v| !v.window.alive() || !v.surface.alive());
        let count = app.views.len();
        app.views.retain(|v| v.window.alive() && v.surface.alive());
        if app
            .shell
            .window_target
            .as_ref()
            .is_some_and(|s| !app.views.iter().any(|v| v.surface == *s))
        {
            app.shell.dismiss_menu();
            app.dirty = true;
        }
        app.prune_order();
        if count != app.views.len() {
            app.switching = None;
            app.dirty = true;
        }
        if lost {
            app.finish_drag(time);
            app.restore_focus();
        }
        for stack in app.parked.iter_mut().chain(&mut app.minimized) {
            let before = stack.len();
            stack.retain(|v| v.window.alive() && v.surface.alive());
            app.dirty |= before != stack.len();
        }
        let title = (app.workspace, app.cast.active);
        if shown != Some(title) {
            host.title(app.workspace, app.cast.target());
            shown = Some(title);
        }
        app.update_clock();
        app.finish_pick();
        app.update_instruments();
        app.update_notices();
        app.dirty |= app.shell.ime.expire_popup(app.lock.active);
        app.refresh_devices();
        if app.dirty {
            #[cfg(feature = "smoke-test")]
            let draw_start = std::time::Instant::now();
            let drawn = host.draw(&mut app)?;
            #[cfg(feature = "smoke-test")]
            if (2..=33).contains(&check.frame_sample) {
                check.frame_us.push(draw_start.elapsed().as_micros());
            }
            if drawn {
                #[cfg(feature = "smoke-test")]
                if let Some(start) = app.shell.launcher.as_mut().and_then(|l| l.opened.take()) {
                    println!("launcher submit_us={}", start.elapsed().as_micros());
                }
                #[cfg(feature = "smoke-test")]
                if let Some(start) = app.shell.menu_started.take() {
                    println!("menu submit_us={}", start.elapsed().as_micros());
                }
                if first_frame {
                    session::record("frame=submitted");
                    session::first_frame(direct);
                    first_frame = false;
                }
                if first_window
                    && !app.lock.active
                    && app.views.iter().any(|v| !v.window.bbox().is_empty())
                {
                    session::record("window=submitted");
                    first_window = false;
                }
                frames += 1;
                if stats {
                    let mapped = app.views.last().map(|v| v.window.bbox().size);
                    if reported_size != mapped {
                        if let Some(s) = mapped {
                            println!("front_buffer={}x{}", s.w, s.h);
                        }
                        reported_size = mapped;
                    }
                }
            }
            if !host.defer_frame_callbacks() {
                if app.lock.active {
                    for (name, _) in &app.layout {
                        if let Some(surface) = app.lock.surface(name) {
                            send_frames_surface_tree(surface, time);
                        }
                    }
                } else {
                    if let Some(icon) = &app.files.icon {
                        send_frames_surface_tree(icon, time);
                    }
                    for v in &app.views {
                        send_frames_surface_tree(&v.surface, time);
                        for (popup, _) in PopupManager::popups_for_surface(&v.surface) {
                            send_frames_surface_tree(popup.wl_surface(), time);
                        }
                    }
                }
            }
            app.dirty = std::mem::take(&mut app.pick_redraw);
            #[cfg(feature = "smoke-test")]
            if check.step(&mut app, time) {
                return Ok(());
            }
        }
        if !app.dirty {
            app.update_drawer(std::time::Instant::now());
        }
        if startup
            && !first_frame
            && !app.lock.active
            && app.shell.tray.ready
            && !app.shell.ime.starting()
            && (!x11 || app.x11.display.is_some() || start.elapsed().as_secs() >= 3)
        {
            startup = false;
            if resume::login() {
                app.start_login_dockapps();
                if direct && !recovery && !cfg!(feature = "smoke-test") {
                    app.preferences.check_update();
                }
            }
            pins::autostart(
                app.shell.socket.clone(),
                app.x11.display.clone(),
                app.resume.pending.keys().cloned().collect(),
            );
        }
        // A later manual launch must not inherit a failed login attempt.
        if !app.resume.pending.is_empty() && start.elapsed().as_secs() >= 60 {
            app.resume.pending.clear();
        }
        let presented = app.lock.active && host.lock_presented(app.lock.sleeping);
        if presented {
            let confirming = app.lock.confirmation.is_some();
            app.lock.present();
            if confirming {
                app.dirty = true;
                app.check_resume();
            }
        }
        if app.lock.delay.is_some() && app.cast.paused && host.inactive_vt() {
            app.lock.release_inactive_delay();
        }
        app.suspend_when_locked(presented);
        display.flush_clients()?;
        if stats && last_report.elapsed().as_secs() >= 1 {
            println!(
                "size={}x{} frames={} interval_ms={}",
                size.w,
                size.h,
                frames,
                last_report.elapsed().as_millis()
            );
            frames = 0;
            last_report = std::time::Instant::now();
        }
    }
}
pub fn send_frames_surface_tree(surface: &wl_surface::WlSurface, time: u32) {
    with_surface_tree_downward(
        surface,
        (),
        |_, _, &()| TraversalAction::DoChildren(()),
        |_surf, states, &()| {
            // the surface may not have any user_data if it is a subsurface and has not
            // yet been commited
            for callback in states
                .cached_state
                .get::<SurfaceAttributes>()
                .current()
                .frame_callbacks
                .drain(..)
            {
                callback.done(time);
            }
        },
        |_, _, &()| true,
    );
}

#[derive(Default)]
struct ClientState {
    locker_closed: Option<Arc<std::sync::atomic::AtomicBool>>,
    compositor_state: CompositorClientState,
}
impl ClientData for ClientState {
    fn initialized(&self, _client_id: ClientId) {
        println!("initialized");
    }

    fn disconnected(&self, _client_id: ClientId, _reason: DisconnectReason) {
        if let Some(closed) = &self.locker_closed {
            closed.store(true, std::sync::atomic::Ordering::Release);
        }
        println!("disconnected");
    }
}

// Macros used to delegate protocol handling to types in the app state.
delegate_xdg_shell!(App);
delegate_compositor!(App);
delegate_shm!(App);
delegate_seat!(App);
delegate_data_device!(App);
#[cfg(feature = "smoke-test")]
mod smoke;

// xdg-shell uses zero to mean no constraint on this axis.
fn dimension(request: i32, min: i32, max: i32) -> i32 {
    let lower = min.max(1);
    let upper = if max == 0 { i32::MAX } else { max.max(lower) };
    request.clamp(lower, upper)
}

#[cfg(test)]
mod tests {
    use super::dimension;
    #[test]
    fn unconstrained() {
        assert_eq!(dimension(-2, 0, 0), 1);
        assert_eq!(dimension(800, 0, 0), 800);
    }
    #[test]
    fn bounded() {
        assert_eq!(dimension(80, 100, 400), 100);
        assert_eq!(dimension(500, 100, 400), 400);
    }
    #[test]
    fn fixed() {
        assert_eq!(dimension(500, 300, 300), 300);
    }
}
