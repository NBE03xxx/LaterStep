//! Rootless XWayland support. The host's DISPLAY is never changed.
use super::*;
use smithay::wayland::selection::{
    data_device::{
        clear_data_device_selection, current_data_device_selection_userdata,
        request_data_device_client_selection, set_data_device_selection,
    },
    SelectionSource, SelectionTarget,
};
use smithay::{
    backend::input::KeyState,
    input::keyboard::{KeyboardTarget, KeysymHandle, ModifiersState},
    reexports::calloop::LoopHandle,
    utils::{IsAlive, Rectangle},
    wayland::{
        seat::WaylandFocus,
        xwayland_shell::{XWaylandShellHandler, XWaylandShellState},
    },
    xwayland::{
        xwm::{Reorder, ResizeEdge, WmWindowProperty, XwmId},
        X11Surface, X11Wm, XWayland, XWaylandEvent, XwmHandler,
    },
};
use std::{borrow::Cow, process::Stdio};

#[derive(Debug, Clone, PartialEq)]
pub struct Focus(pub WlSurface, pub(crate) Option<X11Surface>);
impl Focus {
    pub fn locker(w: WlSurface) -> Self {
        Self(w, None)
    }
}
impl View {
    pub fn focus_target(&self) -> Focus {
        Focus(self.surface.clone(), self.window.x11_surface().cloned())
    }
    pub fn close(&self) {
        if let Some(t) = self.window.toplevel() {
            t.send_close()
        }
        if let Some(x) = self.window.x11_surface() {
            let _ = x.close();
        }
    }
    pub fn configure(&self) {
        if let Some(t) = self.window.toplevel() {
            t.send_pending_configure();
        }
    }
}
impl IsAlive for Focus {
    fn alive(&self) -> bool {
        self.0.alive()
    }
}
impl WaylandFocus for Focus {
    fn wl_surface(&self) -> Option<Cow<'_, WlSurface>> {
        Some(Cow::Borrowed(&self.0))
    }
}
impl KeyboardTarget<App> for Focus {
    fn enter(&self, seat: &Seat<App>, app: &mut App, keys: Vec<KeysymHandle<'_>>, serial: Serial) {
        if let Some(x) = &self.1 {
            KeyboardTarget::enter(x, seat, app, keys, serial)
        } else {
            KeyboardTarget::enter(&self.0, seat, app, keys, serial)
        }
    }
    fn leave(&self, seat: &Seat<App>, app: &mut App, serial: Serial) {
        if let Some(x) = &self.1 {
            KeyboardTarget::leave(x, seat, app, serial)
        } else {
            KeyboardTarget::leave(&self.0, seat, app, serial)
        }
    }
    fn key(
        &self,
        seat: &Seat<App>,
        app: &mut App,
        key: KeysymHandle<'_>,
        state: KeyState,
        serial: Serial,
        time: u32,
    ) {
        if let Some(x) = &self.1 {
            KeyboardTarget::key(x, seat, app, key, state, serial, time)
        } else {
            KeyboardTarget::key(&self.0, seat, app, key, state, serial, time)
        }
    }
    fn modifiers(&self, seat: &Seat<App>, app: &mut App, mods: ModifiersState, serial: Serial) {
        if let Some(x) = &self.1 {
            KeyboardTarget::modifiers(x, seat, app, mods, serial)
        } else {
            KeyboardTarget::modifiers(&self.0, seat, app, mods, serial)
        }
    }
}
impl SelectionHandler for App {
    type SelectionUserData = Option<XwmId>;
    fn new_selection(
        &mut self,
        target: SelectionTarget,
        source: Option<SelectionSource>,
        _: Seat<Self>,
    ) {
        let types = source.map(|s| s.mime_types()).unwrap_or_default();
        let app = self
            .text_input
            .focused_surface()
            .filter(|_| !self.lock.active)
            .and_then(|surface| self.views.iter().find(|v| &v.surface == surface))
            .map(|v| v.app_id())
            .unwrap_or_default();
        if target == SelectionTarget::Primary {
            self.text_input.primary_offer(&app, &types);
        } else if target == SelectionTarget::Clipboard {
            self.text_input.copied(&app, &types);
            self.clipboard.replace(types);
            self.note_clipboard_owner();
            self.offer_to_x11();
        }
    }
    fn send_selection(
        &mut self,
        target: SelectionTarget,
        mime: String,
        fd: OwnedFd,
        _: Seat<Self>,
        owner: &Option<XwmId>,
    ) {
        if target != SelectionTarget::Clipboard {
            return;
        }
        let Some(owner) = owner else {
            return self.clipboard.send(&mime, fd);
        };
        if let Some(wm) = self.x11.wm.as_mut().filter(|wm| wm.id() == *owner) {
            // Smithay 0.7 looks for TARGETS in a property it already consumed.
            // Use the local GTK selection reader for binary X11 targets.
            if !matches!(mime.as_str(), "text/plain" | "text/plain;charset=utf-8") {
                if let Some(endpoint) = &self.x11.display {
                    self.clipboard.read_x11(endpoint, &mime, fd);
                }
                return;
            }
            if let Err(e) = wm.send_selection(target, mime, fd, self.x11.handle.clone()) {
                eprintln!("X11 clipboard transfer: {e}");
            }
        }
    }
}
#[derive(Clone)]
pub struct Endpoint {
    pub cookie: Option<[u8; 16]>,
    pub name: String,
    pub auth: Option<std::path::PathBuf>,
}
pub struct State {
    pub(crate) handle: LoopHandle<'static, App>,
    shell: XWaylandShellState,
    pub wm: Option<X11Wm>,
    pub display: Option<Endpoint>,
}
impl State {
    pub fn new(
        dh: &smithay::reexports::wayland_server::DisplayHandle,
        handle: LoopHandle<'static, App>,
    ) -> Self {
        Self {
            handle,
            shell: XWaylandShellState::new::<App>(dh),
            wm: None,
            display: None,
        }
    }
}

// X11 clients that don't inherit GTK_THEME read Net/ThemeName instead.
// Publish only to this compositor's XWayland, including on a lazy start.
pub fn publish_theme(wm: &mut X11Wm, style: &crate::design::Style) {
    let mut name = style.theme.clone();
    if style.dark && !name.ends_with("-dark") {
        let dark = format!("{name}-dark");
        if name == "Adwaita"
            || std::iter::once(gio::glib::user_data_dir().join("themes"))
                .chain(std::iter::once(gio::glib::home_dir().join(".themes")))
                .chain(
                    gio::glib::system_data_dirs()
                        .iter()
                        .map(|p| p.join("themes")),
                )
                .any(|root| root.join(&dark).join("gtk-3.0/gtk.css").is_file())
        {
            name = dark;
        }
    }
    if let Err(err) = wm.set_xsettings(std::iter::once(("Net/ThemeName".into(), name.into()))) {
        eprintln!("X11 GTK theme: {err}");
    }
}
// The XWM callback holds a loop handle. Explicit removal releases X11 sockets
// before dropping the event loop, including early exits from the render loop.
pub struct Server {
    handle: LoopHandle<'static, App>,
    token: smithay::reexports::calloop::RegistrationToken,
    _listener: Option<x11_lazy::Listener>,
}
impl Drop for Server {
    fn drop(&mut self) {
        self.handle.remove(self.token)
    }
}
pub fn start(
    app: &mut App,
    lazy: bool,
    handle: LoopHandle<'static, App>,
) -> Result<Server, Box<dyn std::error::Error>> {
    let listener = lazy.then(x11_lazy::Listener::new).transpose()?;
    let (server, client) = XWayland::spawn(
        &app.dh,
        None,
        listener.iter().flat_map(|l| l.env.iter().cloned()),
        false,
        Stdio::null(),
        Stdio::inherit(),
        |_| {},
    )?;
    let number = server.display_number();
    let cookie = listener.as_ref().map(|l| l.authorize(number)).transpose()?;
    let h = handle.clone();
    let token = handle.insert_source(server, move |event, _, state| match event {
        XWaylandEvent::Ready {
            x11_socket,
            display_number,
        } => match X11Wm::start_wm(h.clone(), x11_socket, client.clone()) {
            Ok(mut wm) => {
                publish_theme(&mut wm, &state.preferences.design.style);
                let style = &crate::appearance::get().design.style;
                if style.text_scale != 100 {
                    let points = f64::from(style.size * style.text_scale) / 100.;
                    if let Err(err) = wm.set_xsettings(std::iter::once((
                        "Gtk/FontName".into(),
                        format!("{} {points}", style.font).into(),
                    ))) {
                        eprintln!("X11 text scaling: {err}");
                    }
                }
                state.x11.wm = Some(wm);
                state.offer_to_x11();
                if !lazy {
                    state.x11.display = Some(Endpoint {
                        name: format!(":{display_number}"),
                        auth: None,
                        cookie: None,
                    });
                }
                state.shell.ime.start_xim(&state.x11);
                session::record("xwayland=ready");
                println!("DISPLAY=:{display_number}");
            }
            Err(e) => {
                state.x11.display = None;
                eprintln!("X11 manager: {e}")
            }
        },
        XWaylandEvent::Error => {
            state.x11.display = None;
            eprintln!("XWayland failed to start")
        }
    })?;
    if let Some(l) = &listener {
        app.x11.display = Some(Endpoint {
            name: format!(":{number}"),
            auth: Some(l.auth.clone()),
            cookie,
        });
        session::record("xwayland=listening");
        println!("X11_LISTEN=:{number}");
    }
    Ok(Server {
        handle,
        token,
        _listener: listener,
    })
}
smithay::delegate_xwayland_shell!(App);
impl XWaylandShellHandler for App {
    fn xwayland_shell_state(&mut self) -> &mut XWaylandShellState {
        &mut self.x11.shell
    }
    fn surface_associated(&mut self, _: XwmId, surface: WlSurface, x: X11Surface) {
        if self
            .views
            .iter()
            .chain(
                self.parked
                    .iter()
                    .flatten()
                    .chain(self.minimized.iter().flatten()),
            )
            .any(|v| v.surface == surface)
        {
            return;
        }
        let origin = x.geometry().loc;
        let fullscreen = x.is_fullscreen();
        let maximized = x.is_maximized();
        let window = Window::new_x11_window(x);
        window.on_commit();
        self.views.push(View {
            window,
            surface: surface.clone(),
            origin,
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
        });
        // X11 override-redirect overlays (e.g. Chromium's fullscreen hint)
        // are painted above their owner but must not steal keyboard focus.
        let last = self.views.len() - 1;
        if !self.views[last].managed() {
            if last > 0 {
                self.views.swap(last - 1, last);
            }
            self.dirty = true;
            return;
        }
        // A remapped X11 window can keep its state across Wayland surfaces.
        // Establish normal geometry before entering either presentation mode.
        if maximized {
            self.maximize_window(&surface, true);
        }
        if fullscreen {
            self.fullscreen_window(&surface, true, None);
        }
        self.register_window();
        self.focus(self.views.len() - 1);
        self.restore_geometry(&surface);
    }
}
impl App {
    fn remove_x(&mut self, x: &X11Surface) {
        let lost = self
            .views
            .last()
            .is_some_and(|v| v.window.x11_surface() == Some(x));
        self.views.retain(|v| v.window.x11_surface() != Some(x));
        for stack in self.parked.iter_mut().chain(&mut self.minimized) {
            stack.retain(|v| v.window.x11_surface() != Some(x))
        }
        if lost {
            self.finish_drag(0);
            self.restore_focus();
        }
        self.dirty = true;
    }
}
// Cascade newly mapped windows only as far as their output allows.
// Keep the right edge accessible even for a client wider than its screen.
fn cascade(rect: outputs::Area, area: outputs::Area, count: usize) -> Pos {
    let n = 96 + (count % 6) as i32 * 52;
    area.loc
        + Pos::from((
            (area.size.w - rect.size.w).min(n),
            (area.size.h - rect.size.h).clamp(0, n),
        ))
}

#[test]
fn cascade_preserves_right_controls() {
    let screen = outputs::Area::from_size((1920, 1200).into());
    for count in 0..6 {
        for width in [1916, 1920, 2000] {
            let rect = outputs::Area::from_size((width, 1196).into());
            assert_eq!(cascade(rect, screen, count), (1920 - width, 4).into());
        }
    }
    let second = outputs::Area::new((1920, 0).into(), screen.size);
    let small = outputs::Area::from_size((720, 480).into());
    assert_eq!(cascade(small, second, 1), (2068, 148).into());
}

impl XwmHandler for App {
    fn xwm_state(&mut self, _: XwmId) -> &mut X11Wm {
        self.x11.wm.as_mut().unwrap()
    }
    fn new_window(&mut self, _: XwmId, _: X11Surface) {}
    fn new_override_redirect_window(&mut self, _: XwmId, _: X11Surface) {}
    fn mapped_override_redirect_window(&mut self, _: XwmId, _: X11Surface) {}
    fn map_window_request(&mut self, _: XwmId, x: X11Surface) {
        let mut rect = x.geometry();
        if (rect.loc.x < 82 || rect.loc.y < 34) && !self.areas.is_empty() && !x.is_fullscreen() {
            let area = self.areas[outputs::dominant(&self.areas, rect)];
            rect.loc = cascade(rect, area, self.views.len());
        }
        if let Err(e) = x.configure(rect).and_then(|_| x.set_mapped(true)) {
            eprintln!("X11 map: {e}")
        }
    }
    fn unmapped_window(&mut self, _: XwmId, x: X11Surface) {
        self.remove_x(&x);
        if !x.is_override_redirect() {
            let _ = x.set_mapped(false);
        }
    }
    fn destroyed_window(&mut self, _: XwmId, x: X11Surface) {
        self.remove_x(&x)
    }
    fn configure_request(
        &mut self,
        _: XwmId,
        win: X11Surface,
        x: Option<i32>,
        y: Option<i32>,
        w: Option<u32>,
        h: Option<u32>,
        _: Option<Reorder>,
    ) {
        let mut r = win.geometry();
        // A queued normal-size request must not override the work area.
        // Accept client geometry again once the WM has processed restore.
        if win.is_fullscreen()
            || self
                .views
                .iter()
                .chain(self.parked.iter().flatten())
                .chain(self.minimized.iter().flatten())
                .any(|v| v.saved.is_some() && v.window.x11_surface() == Some(&win))
        {
            let _ = win.configure(r);
            return;
        }
        if let Some(x) = x {
            r.loc.x = x
        }
        if let Some(y) = y {
            r.loc.y = y
        }
        if let Some(w) = w {
            r.size.w = w.max(1) as i32
        }
        if let Some(h) = h {
            r.size.h = h.max(1) as i32
        }
        let _ = win.configure(r);
    }
    fn configure_notify(
        &mut self,
        _: XwmId,
        x: X11Surface,
        r: Rectangle<i32, Logical>,
        _: Option<u32>,
    ) {
        for v in self
            .views
            .iter_mut()
            .chain(self.parked.iter_mut().flatten())
            .chain(self.minimized.iter_mut().flatten())
        {
            if v.window.x11_surface() == Some(&x) {
                v.origin = r.loc;
            }
        }
        self.dirty = true;
    }
    fn property_notify(&mut self, _: XwmId, _: X11Surface, _: WmWindowProperty) {
        self.dirty = true;
    }
    fn fullscreen_request(&mut self, _: XwmId, x: X11Surface) {
        if let Some(s) = x.wl_surface() {
            self.fullscreen_window(&s, true, None);
        }
    }
    fn unfullscreen_request(&mut self, _: XwmId, x: X11Surface) {
        if let Some(s) = x.wl_surface() {
            self.fullscreen_window(&s, false, None);
        }
    }
    fn maximize_request(&mut self, _: XwmId, x: X11Surface) {
        if let Some(s) = x.wl_surface() {
            self.maximize_window(&s, true)
        }
    }
    fn unmaximize_request(&mut self, _: XwmId, x: X11Surface) {
        if let Some(s) = x.wl_surface() {
            self.maximize_window(&s, false)
        }
    }
    fn minimize_request(&mut self, _: XwmId, x: X11Surface) {
        if let Some(s) = x.wl_surface() {
            self.minimize_window(&s)
        }
    }
    fn unminimize_request(&mut self, _: XwmId, x: X11Surface) {
        for n in 0..workspace::COUNT {
            if let Some(i) = self.minimized[n]
                .iter()
                .position(|v| v.window.x11_surface() == Some(&x))
            {
                self.unminimize(n, i);
                break;
            }
        }
    }
    fn resize_request(&mut self, id: XwmId, x: X11Surface, button: u32, edge: ResizeEdge) {
        use resize::Edge as E;
        use ResizeEdge::*;
        let edge = match edge {
            Top => E::Top,
            Bottom => E::Bottom,
            Left => E::Left,
            Right => E::Right,
            TopLeft => E::TopLeft,
            TopRight => E::TopRight,
            BottomLeft => E::BottomLeft,
            BottomRight => E::BottomRight,
        };
        if button == 1 && x.xwm_id() == Some(id) && !x.is_override_redirect() {
            if let Some(surface) = x.wl_surface() {
                self.client_drag(&surface, None, Some(edge));
            }
        }
    }
    fn move_request(&mut self, id: XwmId, x: X11Surface, button: u32) {
        // ChatGPT sends 0. client_drag still requires a live left press on this window.
        if matches!(button, 0 | 1) && x.xwm_id() == Some(id) && !x.is_override_redirect() {
            if let Some(surface) = x.wl_surface() {
                self.client_drag(&surface, None, None);
            }
        }
    }
    fn allow_selection_access(&mut self, id: XwmId, target: SelectionTarget) -> bool {
        target == SelectionTarget::Clipboard
            && self
                .seat
                .get_keyboard()
                .and_then(|k| k.current_focus())
                .and_then(|f| f.1)
                .is_some_and(|x| x.xwm_id() == Some(id))
    }
    fn send_selection(&mut self, _: XwmId, target: SelectionTarget, mime: String, fd: OwnedFd) {
        if target == SelectionTarget::Clipboard {
            let mime = self.clipboard.x11_text_target(&mime);
            if current_data_device_selection_userdata(&self.seat)
                .is_some_and(|owner| owner.is_none())
            {
                return self.clipboard.send(mime, fd);
            }
            if let Err(e) = request_data_device_client_selection(&self.seat, mime.to_owned(), fd) {
                eprintln!("Wayland clipboard transfer: {e:?}");
            }
        }
    }
    fn new_selection(&mut self, id: XwmId, target: SelectionTarget, types: Vec<String>) {
        if target == SelectionTarget::Clipboard {
            self.clipboard.replace(types.clone());
            self.note_clipboard_owner();
            set_data_device_selection(&self.dh, &self.seat, types, Some(id));
        }
    }
    fn cleared_selection(&mut self, id: XwmId, target: SelectionTarget) {
        // A delayed X11 clear must not discard a newer Wayland offer.
        let owned = current_data_device_selection_userdata(&self.seat)
            .is_some_and(|owner| *owner == Some(id));
        if target == SelectionTarget::Clipboard && owned {
            self.clipboard.replace(vec![]);
            clear_data_device_selection(&self.dh, &self.seat);
        }
    }
    fn disconnected(&mut self, id: XwmId) {
        XwmHandler::cleared_selection(self, id, SelectionTarget::Clipboard);
        self.x11.display = None;
        self.dirty = true;
    }
}
