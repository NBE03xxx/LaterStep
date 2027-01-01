//! Lock client on the inherited private socket. No desktop, IME, settings bus or clipboard.
mod auth;
mod view;
use std::{
    ffi::CString,
    io::Write,
    os::{
        fd::{AsFd, AsRawFd},
        unix::net::UnixStream,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};
pub(super) use view::theme;
use wayland_client::{
    delegate_noop,
    globals::{registry_queue_init, GlobalListContents},
    protocol::{
        wl_buffer, wl_compositor, wl_keyboard, wl_output, wl_registry, wl_seat, wl_shm,
        wl_shm_pool, wl_surface,
    },
    Connection, Dispatch, QueueHandle, WEnum,
};
use wayland_protocols::ext::session_lock::v1::client::{
    ext_session_lock_manager_v1::ExtSessionLockManagerV1, ext_session_lock_surface_v1 as role,
    ext_session_lock_v1 as lock,
};
use xkb::keysyms::*;
use xkbcommon::xkb;

struct Screen {
    name: u32,
    pending: usize,
    deferred: bool,
    surface: wl_surface::WlSurface,
    role: role::ExtSessionLockSurfaceV1,
    size: Option<(i32, i32)>,
}
struct Client {
    panel: view::Panel,
    compositor: wl_compositor::WlCompositor,
    shm: wl_shm::WlShm,
    lock: lock::ExtSessionLockV1,
    screens: Vec<Screen>,
    keyboard: Option<xkb::State>,
    locked: bool,
    focused: bool,
    dirty: bool,
    account: CString,
    input: auth::Secret,
    last: Instant,
    checking: Option<JoinHandle<bool>>,
    obsolete: bool,
    failed: bool,
    caps: bool,
}
impl Client {
    fn attach(&mut self, registry: &wl_registry::WlRegistry, name: u32, q: &QueueHandle<Self>) {
        let output = registry.bind::<wl_output::WlOutput, _, _>(name, 1, q, ());
        let surface = self.compositor.create_surface(q, ());
        let role = self.lock.get_lock_surface(&surface, &output, q, name);
        self.screens.push(Screen {
            name,
            pending: 0,
            deferred: false,
            surface,
            role,
            size: None,
        });
    }
    #[allow(non_upper_case_globals)]
    fn key(&mut self, key: u32) {
        if !self.locked || !self.focused || self.checking.is_some() {
            return;
        }
        let Some(k) = &self.keyboard else { return };
        let code = xkb::Keycode::new(key + 8);
        match k.key_get_one_sym(code).raw() {
            KEY_Return | KEY_KP_Enter => {
                if self.input.count() == 0 {
                    return;
                }
                let user = self.account.clone();
                let secret = std::mem::replace(&mut self.input, auth::Secret::new());
                self.obsolete = false;
                self.checking = Some(std::thread::spawn(move || auth::verify(user, secret)));
            }
            KEY_Escape => self.input.clear(),
            KEY_BackSpace => self.input.backspace(),
            KEY_u if k.mod_name_is_active(xkb::MOD_NAME_CTRL, xkb::STATE_MODS_EFFECTIVE) => {
                self.input.clear()
            }
            _ => {
                let Some(c) = char::from_u32(k.key_get_utf32(code)).filter(|c| !c.is_control())
                else {
                    return;
                };
                self.input.push(c)
            }
        }
        self.failed = false;
        self.dirty = true;
        self.last = Instant::now();
    }
    fn paint(
        &mut self,
        q: &QueueHandle<Self>,
        now: &gio::glib::DateTime,
    ) -> Result<(), Box<dyn std::error::Error>> {
        for s in &mut self.screens {
            let Some((w, h)) = s.size else { continue };
            if !self.dirty && !s.deferred {
                continue;
            }
            s.deferred = s.pending >= 3;
            if s.deferred {
                continue;
            }
            s.pending += 1;
            let mut img = self.panel.draw(
                w,
                h,
                now,
                &self.account.to_string_lossy(),
                self.input.count(),
                self.checking.is_some(),
                self.failed,
                self.caps,
            )?;
            let mut file = tempfile::tempfile_in("/dev/shm")?;
            file.write_all(&img.data()?)?;
            let pool = self.shm.create_pool(file.as_fd(), w * h * 4, q, ());
            let b = pool.create_buffer(0, w, h, 4 * w, wl_shm::Format::Argb8888, q, s.name);
            pool.destroy();
            s.surface.attach(Some(&b), 0, 0);
            s.surface.damage(0, 0, w, h);
            s.surface.commit();
        }
        Ok(())
    }
}
impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Client {
    fn event(
        c: &mut Self,
        r: &wl_registry::WlRegistry,
        e: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        match e {
            wl_registry::Event::Global {
                name, interface, ..
            } if interface == "wl_output" => c.attach(r, name, q),
            wl_registry::Event::GlobalRemove { name } => {
                if let Some(i) = c.screens.iter().position(|s| s.name == name) {
                    let s = c.screens.remove(i);
                    s.role.destroy();
                    s.surface.destroy();
                }
            }
            _ => (),
        }
    }
}
impl Dispatch<lock::ExtSessionLockV1, ()> for Client {
    fn event(
        c: &mut Self,
        _: &lock::ExtSessionLockV1,
        e: lock::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            lock::Event::Locked => c.locked = true,
            _ => std::process::exit(1),
        }
    }
}
impl Dispatch<role::ExtSessionLockSurfaceV1, u32> for Client {
    fn event(
        c: &mut Self,
        s: &role::ExtSessionLockSurfaceV1,
        e: role::Event,
        n: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let role::Event::Configure {
            serial,
            width,
            height,
        } = e
        {
            if let Some(screen) = c.screens.iter_mut().find(|s| s.name == *n) {
                assert!(
                    width > 0 && height > 0 && u64::from(width) * u64::from(height) <= 36_000_000
                );
                s.ack_configure(serial);
                screen.size = Some((width as i32, height as i32));
                c.dirty = true;
            }
        }
    }
}
impl Dispatch<wl_keyboard::WlKeyboard, ()> for Client {
    fn event(
        c: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        e: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use wl_keyboard::Event::*;
        match e {
            Keymap {
                format: WEnum::Value(wl_keyboard::KeymapFormat::XkbV1),
                fd,
                size,
            } if size > 1 => {
                let ctx = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
                let map = unsafe {
                    xkb::Keymap::new_from_fd(&ctx, fd, size as usize, xkb::KEYMAP_FORMAT_TEXT_V1, 0)
                }
                .unwrap()
                .unwrap();
                c.keyboard = Some(xkb::State::new(&map));
            }
            Enter { .. } => {
                c.focused = true;
                c.dirty = true;
            }
            Leave { .. } => {
                c.focused = false;
                c.obsolete = true;
                c.input.clear();
                c.dirty = true;
            }
            Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                if let Some(k) = &mut c.keyboard {
                    k.update_mask(mods_depressed, mods_latched, mods_locked, 0, 0, group);
                    let caps = k.mod_name_is_active(xkb::MOD_NAME_CAPS, xkb::STATE_MODS_EFFECTIVE);
                    c.dirty |= caps != c.caps;
                    c.caps = caps;
                }
            }
            Key {
                key,
                state: WEnum::Value(wl_keyboard::KeyState::Pressed),
                ..
            } => c.key(key),
            _ => (),
        }
    }
}
impl Dispatch<wl_buffer::WlBuffer, u32> for Client {
    fn event(
        c: &mut Self,
        b: &wl_buffer::WlBuffer,
        _: wl_buffer::Event,
        name: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let Some(s) = c.screens.iter_mut().find(|s| s.name == *name) {
            s.pending -= 1;
        }
        b.destroy();
    }
}
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore wl_output::WlOutput);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_seat::WlSeat);
delegate_noop!(Client: ignore ExtSessionLockManagerV1);

// CLOCK_BOOTTIME advances during suspend, unlike CLOCK_MONOTONIC.
fn suspended_ms() -> i64 {
    let read = |id| {
        let mut ts = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        assert_eq!(unsafe { libc::clock_gettime(id, &mut ts) }, 0);
        ts.tv_sec * 1000 + ts.tv_nsec / 1_000_000
    };
    read(libc::CLOCK_BOOTTIME) - read(libc::CLOCK_MONOTONIC)
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    unsafe {
        libc::prctl(libc::PR_SET_NAME, c"laterstep-lock".as_ptr());
        if libc::prctl(libc::PR_SET_DUMPABLE, 0) != 0 {
            return Err("Cannot protect locker".into());
        }
    }
    let conn = Connection::from_socket(UnixStream::from(
        std::io::stdin().as_fd().try_clone_to_owned()?,
    ))?;
    let (globals, mut queue) = registry_queue_init::<Client>(&conn)?;
    let q = queue.handle();
    let manager: ExtSessionLockManagerV1 = globals.bind(&q, 1..=1, ())?;
    let seat: wl_seat::WlSeat = globals.bind(&q, 1..=5, ())?;
    let _keyboard = seat.get_keyboard(&q, ());
    let mut c = Client {
        panel: std::env::args()
            .nth(2)
            .and_then(|s| view::Panel::parse(&s))
            .ok_or("Invalid lock colors")?,
        compositor: globals.bind(&q, 1..=4, ())?,
        shm: globals.bind(&q, 1..=1, ())?,
        lock: manager.lock(&q, ()),
        screens: vec![],
        keyboard: None,
        locked: false,
        focused: false,
        dirty: false,
        account: auth::account().ok_or("Account unavailable")?,
        input: auth::Secret::new(),
        last: Instant::now(),
        checking: None,
        obsolete: false,
        failed: false,
        caps: false,
    };
    for global in globals.contents().clone_list() {
        if global.interface == "wl_output" {
            c.attach(globals.registry(), global.name, &q);
        }
    }
    let mut minute = -1;
    let mut suspend = suspended_ms();
    loop {
        let elapsed = suspended_ms();
        if elapsed > suspend + 100 {
            c.input.clear();
            c.obsolete = true;
            c.dirty = true;
        }
        suspend = elapsed;
        queue.dispatch_pending(&mut c)?;
        if c.checking.as_ref().is_some_and(|t| t.is_finished()) {
            if c.checking.take().unwrap().join().unwrap() && !c.obsolete && c.focused && c.locked {
                c.lock.unlock_and_destroy();
                conn.roundtrip()?;
                return Ok(());
            }
            c.failed = !c.obsolete;
            c.dirty = true;
        }
        if c.input.count() > 0 && c.last.elapsed() >= Duration::from_secs(30) {
            c.input.clear();
            c.dirty = true;
        }
        let now = gio::glib::DateTime::now_local()?;
        c.dirty |= minute != now.minute();
        if c.dirty || c.screens.iter().any(|s| s.deferred && s.pending < 3) {
            c.paint(&q, &now)?;
            minute = now.minute();
            c.dirty = false;
        }
        queue.flush()?;
        let Some(guard) = queue.prepare_read() else {
            continue;
        };
        let mut fd = libc::pollfd {
            fd: guard.connection_fd().as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let wait = if c.checking.is_some() {
            60
        } else if c.input.count() > 0 {
            1000
        } else {
            (60 - now.second()) * 1000
        };
        let n = unsafe { libc::poll(&mut fd, 1, wait) };
        if n > 0 {
            guard.read()?;
        } else if n < 0 && std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted
        {
            return Err("poll failed".into());
        }
    }
}
