//! Only the locker spawned on a private Wayland socket may bind ext-session-lock.
use super::*;
use smithay::{
    delegate_session_lock,
    reexports::wayland_server::protocol::wl_output::WlOutput,
    wayland::session_lock::{
        LockSurface, SessionLockHandler, SessionLockManagerState, SessionLocker,
    },
};
use std::{
    os::unix::net::UnixStream,
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

#[derive(Default)]
enum ResumeCheck {
    #[default]
    Idle,
    Deferred,
    Waiting(Instant),
    Failed,
}

const RESUME_GRACE: Duration = Duration::from_secs(5);

pub struct Lock {
    manager: SessionLockManagerState,
    pub requested: bool,
    pub failed: bool,
    pub sleeping: bool,
    pub delay: Option<OwnedFd>,
    pub active: bool,
    pub confirmation: Option<SessionLocker>,
    surfaces: Vec<(Output, LockSurface, bool)>,
    child: Option<Child>,
    closed: Arc<AtomicBool>,
    pub fallback: bool,
    retried: bool,
    retiring: bool,
    resume: ResumeCheck,
}
impl Lock {
    pub fn new(dh: &smithay::reexports::wayland_server::DisplayHandle) -> Self {
        Self {
            manager: SessionLockManagerState::new::<App, _>(dh, |c| {
                c.get_data::<ClientState>()
                    .is_some_and(|s| s.locker_closed.is_some())
            }),
            requested: false,
            failed: false,
            sleeping: false,
            delay: None,
            active: false,
            confirmation: None,
            surfaces: vec![],
            child: None,
            closed: Arc::default(),
            fallback: false,
            retried: false,
            retiring: false,
            resume: ResumeCheck::Idle,
        }
    }
    pub fn input_blocked(&self) -> bool {
        self.sleeping || !matches!(self.resume, ResumeCheck::Idle)
    }

    fn owns_focus(&self, layout: &[(String, f64)], focus: &x11::Focus) -> bool {
        layout
            .iter()
            .any(|(name, _)| self.surface(name) == Some(&focus.0))
    }

    pub fn prompt_ready(
        &self,
        layout: &[(String, f64)],
        keyboard: &smithay::input::keyboard::KeyboardHandle<App>,
    ) -> bool {
        self.active
            && !self.input_blocked()
            && self.confirmation.is_none()
            && !self.retiring
            && !self.closed.load(Ordering::Acquire)
            && self.ready(layout)
            && keyboard
                .current_focus()
                .is_some_and(|f| self.owns_focus(layout, &f))
    }

    pub fn notice(&self) -> Option<&'static str> {
        if self.sleeping {
            // Staged before user.slice freezes. This image can remain on
            // screen throughout hardware resume, before logind can notify us.
            return Some("スリープの準備中です…");
        }
        match self.resume {
            ResumeCheck::Idle => None,
            ResumeCheck::Deferred | ResumeCheck::Waiting(_) => Some("認証画面を確認しています…"),
            ResumeCheck::Failed => Some("認証画面を再試行するには Alt＋Shift＋L"),
        }
    }

    #[cfg(feature = "smoke-test")]
    pub fn simulate_missing_frame(&mut self) {
        self.surfaces.clear();
        self.resume = ResumeCheck::Waiting(Instant::now());
    }

    pub fn resume_timeout(&self) -> Option<Duration> {
        match self.resume {
            ResumeCheck::Waiting(end) => Some(end.saturating_duration_since(Instant::now())),
            _ => None,
        }
    }

    #[cfg(any(feature = "kms", feature = "smoke-test", test))]
    pub fn sleep_changed(&mut self, sleeping: bool) {
        self.sleeping = sleeping;
        self.resume = if !sleeping && self.active {
            self.retried = false;
            ResumeCheck::Waiting(Instant::now() + RESUME_GRACE)
        } else {
            ResumeCheck::Idle
        };
    }

    // Only poll between socket closure and process exit. A live locker needs
    // no periodic wakeups. Never infer authentication from an exit status.
    pub fn reap_timeout(&self) -> Option<std::time::Duration> {
        (self.child.is_some() && !self.sleeping && self.closed.load(Ordering::Acquire))
            .then_some(std::time::Duration::from_millis(100))
    }
    pub fn check_locker(&mut self) -> bool {
        if self.reap_timeout().is_none() {
            return false;
        }
        let child = self.child.as_mut().unwrap();
        match child.try_wait() {
            Ok(None) => return false,
            Ok(Some(_)) => self.child = None,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => return false,
            Err(_) => {
                self.child = None;
                if self.active {
                    self.resume = ResumeCheck::Failed;
                }
                return self.active;
            }
        }
        if self.active && !self.retried {
            self.retried = true;
            self.requested = true;
            // A failed replacement needs a deadline even after a manual lock.
            self.resume = ResumeCheck::Waiting(Instant::now() + RESUME_GRACE);
            println!("lock=retry");
        } else if self.active {
            self.resume = ResumeCheck::Failed;
            println!("resume=unavailable");
        }
        self.active
    }
    pub fn ready(&self, layout: &[(String, f64)]) -> bool {
        !layout.is_empty()
            && layout.iter().all(|(name, _)| {
                self.surfaces
                    .iter()
                    .any(|(o, s, reported)| o.name() == *name && *reported && s.alive())
            })
    }
    // A paused session cannot scan out a lock frame. Drop only the logind
    // delay, never acknowledge presentation or grant access until active.
    pub fn release_inactive_delay(&mut self) {
        if self.sleeping && self.active && !self.requested && self.delay.take().is_some() {
            println!("sleep=inactive-vt-shielded");
        }
    }

    pub fn present(&mut self) {
        #[cfg(feature = "kms")]
        if self.delay.is_some() {
            // Compare with the observer's boot/monotonic offset before releasing logind.
            use smithay::reexports::rustix::time::{clock_gettime, ClockId};
            let boot = clock_gettime(ClockId::Boottime);
            let mono = clock_gettime(ClockId::Monotonic);
            let slept_ms = (boot.tv_sec - mono.tv_sec) * 1000
                + (boot.tv_nsec - mono.tv_nsec) as i64 / 1_000_000;
            println!("sleep=shield-visible slept_ms={slept_ms}");
        }
        self.delay = None;
        if let Some(confirm) = self.confirmation.take() {
            confirm.lock();
            println!("lock=presented");
        }
    }
    pub fn surface(&self, name: &str) -> Option<&WlSurface> {
        self.surfaces
            .iter()
            .find(|(o, s, _)| o.name() == name && s.alive())
            .map(|(_, s, _)| s.wl_surface())
    }
    // Subsequent commits can reflect typing. Log only initial readiness.
    pub fn note_frame(&mut self, surface: &WlSurface) {
        for (_, s, reported) in &mut self.surfaces {
            if !*reported && s.wl_surface() == surface {
                *reported = true;
                if matches!(self.resume, ResumeCheck::Idle) || self.sleeping {
                    println!("lock=surface");
                } else {
                    println!("resume=surface");
                }
            }
        }
    }
    pub fn configure(&mut self, layout: &[(String, f64)], areas: &[outputs::Area]) {
        self.surfaces.retain(|(_, s, _)| s.alive());
        for (output, surface, _) in &self.surfaces {
            if let Some(i) = layout.iter().position(|(name, _)| name == &output.name()) {
                let size = areas[i].size;
                surface
                    .with_pending_state(|s| s.size = Some((size.w as u32, size.h as u32).into()));
                surface.send_configure();
            }
        }
    }
}
impl Drop for Lock {
    fn drop(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
impl App {
    // Handle each logind notification in order. Both notifications can be
    // queued before the next iteration gets a chance to spawn the locker.
    #[cfg(any(feature = "kms", feature = "smoke-test"))]
    pub fn sleep_event(&mut self, sleep: bool, fd: Option<OwnedFd>) {
        if sleep && self.lock.sleeping {
            return;
        }
        let phase = if sleep { "prepare" } else { "returned" };
        println!("sleep={phase} locked={}", self.lock.active);
        self.idle.activity();
        self.power.cancel_suspend();
        self.stop_cast("sleep");
        if !self.lock.active {
            self.lock.retried = false;
            self.shield_lock();
            self.lock.requested = true;
        }
        self.lock.sleep_changed(sleep);
        self.lock.delay = if sleep { fd } else { None };
        // A locker may also have attached while preparing to suspend.
        // Leave invalidates partial input and an in-flight PAM result.
        self.seat
            .get_keyboard()
            .unwrap()
            .set_focus(self, None, SERIAL_COUNTER.next_serial());
        self.dirty = true;
    }

    #[cfg(feature = "kms")]
    pub fn remove_lock_output(&mut self, removed: &Output) {
        if !self.lock.active {
            return;
        }
        // A replug can reuse the connector name before the client destroys its old role.
        self.lock
            .surfaces
            .retain(|(output, surface, _)| output != removed && surface.alive());
        let keyboard = self.seat.get_keyboard().unwrap();
        if keyboard.current_focus().is_some_and(|focus| {
            self.lock
                .surfaces
                .iter()
                .any(|(_, s, _)| s.wl_surface() == &focus.0)
        }) {
            return;
        }
        let focus = self
            .lock
            .surfaces
            .last()
            .map(|(_, s, _)| x11::Focus::locker(s.wl_surface().clone()));
        keyboard.set_focus(self, focus, SERIAL_COUNTER.next_serial());
    }

    // Run after Wayland dispatch so disconnects and new lock buffers have
    // been processed. Never restore focus to a desktop application here.
    pub fn check_resume(&mut self) {
        if self.cast.paused && matches!(self.lock.resume, ResumeCheck::Waiting(_)) {
            self.lock.resume = ResumeCheck::Deferred;
        }
        let end = match self.lock.resume {
            ResumeCheck::Deferred if self.cast.paused => return,
            ResumeCheck::Deferred => {
                let end = Instant::now() + RESUME_GRACE;
                self.lock.resume = ResumeCheck::Waiting(end);
                Some(end)
            }
            ResumeCheck::Idle => return,
            ResumeCheck::Waiting(end) => Some(end),
            ResumeCheck::Failed => None,
        };
        if !self.lock.active {
            return;
        }
        if !self.lock.retiring
            && self.lock.confirmation.is_none()
            && !self.lock.closed.load(Ordering::Acquire)
            && self.lock.ready(&self.layout)
        {
            let keyboard = self.seat.get_keyboard().unwrap();
            if !keyboard
                .current_focus()
                .is_some_and(|f| self.lock.owns_focus(&self.layout, &f))
            {
                let surface = self.lock.surface(&self.layout[0].0).unwrap().clone();
                keyboard.unset_grab(self);
                keyboard.set_focus(
                    self,
                    Some(x11::Focus::locker(surface)),
                    SERIAL_COUNTER.next_serial(),
                );
                println!("resume=focus-restored");
                if !self.lock.fallback {
                    // Enter makes the built-in client redraw every output.
                    // A pre-sleep buffer alone does not prove it is responsive.
                    for (_, _, reported) in &mut self.lock.surfaces {
                        *reported = false;
                    }
                    return;
                }
            }
            if keyboard
                .current_focus()
                .is_some_and(|f| self.lock.owns_focus(&self.layout, &f))
            {
                self.lock.resume = ResumeCheck::Idle;
                self.dirty = true;
                println!("resume=ready");
                return;
            }
        }
        if end.is_none_or(|t| Instant::now() < t) || self.lock.requested {
            return;
        }
        self.dirty = true;
        // Only retire our own private locker. Wait for the disconnect and
        // child exit in check_locker before starting its replacement.
        if !self.layout.is_empty() && !self.lock.retried && !self.lock.retiring {
            if let Some(child) = self.lock.child.as_mut() {
                if child.kill().is_ok() {
                    self.lock.retiring = true;
                    println!("resume=restart");
                    self.lock.resume = ResumeCheck::Waiting(Instant::now() + RESUME_GRACE);
                    return;
                }
            } else {
                self.lock.retried = true;
                self.lock.requested = true;
                return;
            }
        }
        self.lock.resume = ResumeCheck::Failed;
        println!("resume=unavailable");
    }

    pub fn launch_lock(&mut self) -> outputs::Result<()> {
        self.lock.requested = false;
        self.lock.failed = false;
        // A new explicit request after a failed attempt allows one more try.
        let manual_retry = matches!(self.lock.resume, ResumeCheck::Failed);
        if manual_retry {
            self.lock.retried = false;
        }
        if self.lock.active && !self.lock.sleeping && !matches!(self.lock.resume, ResumeCheck::Idle)
        {
            self.lock.resume = ResumeCheck::Waiting(Instant::now() + RESUME_GRACE);
        }
        self.stop_cast("lock");
        if let Some(child) = &mut self.lock.child {
            if child.try_wait()?.is_none() {
                if manual_retry {
                    child.kill()?;
                    self.lock.retiring = true;
                }
                return Ok(());
            }
        }
        let (server, client) = UnixStream::pair()?;
        let closed = Arc::new(AtomicBool::new(false));
        self.dh.insert_client(
            server,
            Arc::new(ClientState {
                locker_closed: Some(closed.clone()),
                ..Default::default()
            }),
        )?;
        // Restart the same executable even after a live package update.
        let mut program = "/proc/self/exe".to_owned();
        // Require the explicit PAM policy for the built-in client.
        self.lock.fallback = (self.lock.active && self.lock.retried)
            || !std::path::Path::new("/etc/pam.d/swaylock").is_file();
        if self.lock.fallback {
            program = "/usr/bin/swaylock".into();
        }
        #[cfg(feature = "smoke-test")]
        if let Ok(test) = std::env::var("LATERSTEP_LOCK_TEST") {
            if test != "builtin" {
                program = test;
                self.lock.fallback = true;
            }
        }
        let mut command = Command::new(program);
        if self.lock.fallback {
            command.args([
                "-C",
                "/dev/null",
                "-c",
                "142431",
                "--indicator-idle-visible",
                "--indicator-radius",
                "50",
                "--indicator-thickness",
                "10",
            ]);
        } else {
            command
                .arg("--lock-client")
                .arg(locker::theme(&self.preferences.design.style));
        }
        let child = command
            .env_remove("WAYLAND_DEBUG")
            .stdin(Stdio::from(OwnedFd::from(client)))
            .env("WAYLAND_SOCKET", "0")
            .env_remove("WAYLAND_DISPLAY")
            .spawn()?;
        self.lock.retiring = false;
        self.lock.child = Some(child);
        self.lock.closed = closed;
        // An external sleep request already erected the shield before spawn.
        if !self.lock.active || self.lock.retried || manual_retry {
            self.shield_lock();
        }
        Ok(())
    }

    fn shield_lock(&mut self) {
        self.finish_drag(0);
        self.shell.gesture = None;
        self.placement = Default::default();
        self.shell.super_tap = None;
        self.close_launcher(false);
        self.shell.dismiss_menu();
        self.shell.pressed = None;
        self.reset_reveal();
        #[cfg(feature = "kms")]
        self.screenshot.cancel();
        self.cleanup_popups(0, true);
        self.switching = None;
        self.clear_copy();
        self.cancel_import();
        self.picker = None;
        self.preferences.background.invalidate();
        self.lock.active = true;
        self.lock.surfaces.clear();
        self.lock.confirmation = None;
        self.dirty = true;
        let ptr = self.seat.get_pointer().unwrap();
        ptr.unset_grab(self, SERIAL_COUNTER.next_serial(), 0);
        ptr.motion(
            self,
            None,
            &MotionEvent {
                location: ptr.current_location(),
                serial: SERIAL_COUNTER.next_serial(),
                time: 0,
            },
        );
        ptr.frame(self);
        let keyboard = self.seat.get_keyboard().unwrap();
        keyboard.change_repeat_info(0, KEY_REPEAT_DELAY);
        keyboard.unset_grab(self);
        keyboard.set_focus(self, None, SERIAL_COUNTER.next_serial());
        println!("lock=shielded");
    }
}
impl SessionLockHandler for App {
    fn lock_state(&mut self) -> &mut SessionLockManagerState {
        &mut self.lock.manager
    }
    fn lock(&mut self, confirmation: SessionLocker) {
        if self.lock.active {
            self.lock.confirmation = Some(confirmation);
            self.dirty = true;
        }
    }
    fn new_surface(&mut self, surface: LockSurface, resource: WlOutput) {
        if !self.lock.active {
            return;
        }
        let Some(output) = Output::from_resource(&resource) else {
            return;
        };
        let Some(i) = self
            .layout
            .iter()
            .position(|(name, _)| name == &output.name())
        else {
            return;
        };
        let size = self.areas[i].size;
        surface.with_pending_state(|s| s.size = Some((size.w as u32, size.h as u32).into()));
        let focus = x11::Focus::locker(surface.wl_surface().clone());
        self.lock.surfaces.push((output, surface, false));
        self.seat.get_keyboard().unwrap().set_focus(
            self,
            Some(focus),
            SERIAL_COUNTER.next_serial(),
        );
        self.dirty = true;
    }
    fn unlock(&mut self) {
        if self.lock.active && self.lock.input_blocked() {
            println!("lock=early-unlock-rejected");
            return;
        }
        if !self.lock.active || self.lock.confirmation.is_some() || self.lock.retiring {
            return;
        }
        self.lock.surfaces.clear();
        self.seat
            .get_keyboard()
            .unwrap()
            .change_repeat_info(self.preferences.input.rate, self.preferences.input.delay);
        self.idle.activity();
        self.preferences.background.invalidate();
        self.lock.active = false;
        self.lock.retried = false;
        self.consumed.clear();
        self.restore_focus();
        self.dirty = true;
        println!("lock=unlocked");
    }
}
delegate_session_lock!(App);

// Hold logind's delay inhibitor until the lock frame has reached every CRTC.
// Virtual seats without logind can still request a manual lock.
#[cfg(feature = "kms")]
pub fn watch_sleep(
    handle: smithay::reexports::calloop::LoopHandle<'static, App>,
) -> outputs::Result<()> {
    use gio::{glib, prelude::*};
    use smithay::reexports::calloop::channel;
    use std::{cell::RefCell, rc::Rc};
    const NAME: &str = "org.freedesktop.login1";
    const PATH: &str = "/org/freedesktop/login1";
    const MANAGER: &str = "org.freedesktop.login1.Manager";
    fn inhibit(c: &gio::DBusConnection) -> Option<OwnedFd> {
        let result = c.call_with_unix_fd_list_sync(
            Some(NAME),
            PATH,
            MANAGER,
            "Inhibit",
            Some(
                &(
                    "sleep",
                    "LaterStep",
                    "Stop sharing and shield outputs",
                    "delay",
                )
                    .to_variant(),
            ),
            None,
            gio::DBusCallFlags::NONE,
            1500,
            gio::UnixFDList::NONE,
            gio::Cancellable::NONE,
        );
        match result {
            Ok((_, Some(fds))) => fds.get(0).ok(),
            _ => {
                eprintln!("sleep inhibitor unavailable");
                None
            }
        }
    }
    let (tx, rx) = channel::channel::<(bool, Option<OwnedFd>)>();
    handle.insert_source(rx, move |event, _, app| {
        if let channel::Event::Msg((sleep, fd)) = event {
            app.sleep_event(sleep, fd);
        }
    })?;
    std::thread::Builder::new()
        .name("sleep".into())
        .spawn(move || {
            let ctx = glib::MainContext::new();
            let _ = ctx.with_thread_default(|| {
                let Ok(c) = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE) else {
                    return;
                };
                c.set_exit_on_close(false);
                let fd = Rc::new(RefCell::new(None));
                let slot = fd.clone();
                let _sub = c.subscribe_to_signal(
                    Some(NAME),
                    Some(MANAGER),
                    Some("PrepareForSleep"),
                    Some(PATH),
                    None,
                    gio::DBusSignalFlags::NONE,
                    move |signal| {
                        let Some((sleep,)) = signal.parameters.get::<(bool,)>() else {
                            return;
                        };
                        let _ = tx.send((sleep, slot.borrow_mut().take()));
                        if !sleep {
                            *slot.borrow_mut() = inhibit(signal.connection);
                        }
                    },
                );
                *fd.borrow_mut() = inhibit(&c);
                glib::MainLoop::new(Some(&ctx), false).run();
            });
        })?;
    Ok(())
}

#[test]
fn disconnected_locker_retries_only_once_after_resume() {
    let display = smithay::reexports::wayland_server::Display::<App>::new().unwrap();
    let mut lock = Lock::new(&display.handle());
    lock.active = true;
    lock.sleeping = true;
    for attempt in 0..2 {
        let mut child = Command::new("/bin/true").spawn().unwrap();
        assert!(child.wait().unwrap().success());
        lock.child = Some(child);
        lock.closed.store(true, Ordering::Release);
        lock.check_locker();
        assert!(lock.active && !lock.requested && lock.reap_timeout().is_none());
        lock.sleeping = false;
        assert!(lock.reap_timeout().is_some());
        lock.check_locker();
        assert!(lock.active && lock.child.is_none());
        assert_eq!(lock.requested, attempt == 0);
        if attempt == 0 {
            assert!(lock.input_blocked() && lock.resume_timeout().is_some());
        } else {
            assert!(lock.input_blocked() && lock.notice().is_some());
        }
        lock.requested = false;
        lock.sleeping = true;
    }
}

#[test]
fn resume_guard_only_blocks_a_locked_session_after_wake() {
    let display = smithay::reexports::wayland_server::Display::<App>::new().unwrap();
    let mut lock = Lock::new(&display.handle());
    lock.sleep_changed(true);
    assert!(lock.input_blocked());
    lock.sleep_changed(false);
    assert!(!lock.input_blocked() && lock.resume_timeout().is_none());
    lock.active = true;
    lock.sleep_changed(true);
    assert!(lock.notice().is_some() && lock.resume_timeout().is_none());
    lock.sleep_changed(false);
    assert!(lock.input_blocked() && lock.resume_timeout().is_some());
    lock.resume = ResumeCheck::Failed;
    assert!(lock.active && lock.input_blocked() && lock.resume_timeout().is_none());
}

#[test]
fn inactive_delay_requires_a_protected_session() {
    let display = smithay::reexports::wayland_server::Display::<App>::new().unwrap();
    let mut lock = Lock::new(&display.handle());
    lock.delay = Some(UnixStream::pair().unwrap().0.into());
    lock.sleep_changed(true);
    lock.release_inactive_delay();
    assert!(lock.delay.is_some());
    lock.active = true;
    lock.requested = true;
    lock.release_inactive_delay();
    assert!(lock.delay.is_some());
    lock.requested = false;
    lock.release_inactive_delay();
    assert!(lock.delay.is_none() && lock.active && lock.input_blocked());
}
