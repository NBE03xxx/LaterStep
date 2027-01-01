//! Session and machine actions. Only a confirmed request reaches the event loop.
use super::*;
use std::{
    process::Child,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Suspend,
    Logout,
    Reboot,
    PowerOff,
}
impl Action {
    pub fn title(self) -> &'static str {
        match self {
            Self::Suspend => crate::i18n::tr("スリープ"),
            Self::Logout => crate::i18n::tr("ログアウト"),
            Self::Reboot => crate::i18n::tr("再起動"),
            Self::PowerOff => crate::i18n::tr("シャットダウン"),
        }
    }
    pub fn prompt(self) -> &'static str {
        match self {
            Self::Suspend => crate::i18n::tr("画面をロックして PC をスリープしますか？"),
            Self::Logout => crate::i18n::tr("LaterStep からログアウトしますか？"),
            Self::Reboot => crate::i18n::tr("PC を再起動しますか？"),
            Self::PowerOff => crate::i18n::tr("PC をシャットダウンしますか？"),
        }
    }
    pub fn warning(self) -> &'static str {
        match self {
            Self::Suspend => crate::i18n::tr("画面共有を停止します。"),
            Self::Logout => crate::i18n::tr("LaterStep を終了します。作業を保存してください。"),
            _ => crate::i18n::tr("PC 全体に影響します。作業を保存してください。"),
        }
    }
    fn command(self) -> Option<&'static str> {
        match self {
            Self::Suspend => Some("suspend"),
            Self::Logout => None,
            Self::Reboot => Some("reboot"),
            Self::PowerOff => Some("poweroff"),
        }
    }
}

#[derive(Default)]
pub struct Power {
    pub direct: bool,
    pub failed: Option<Action>,
    pub(crate) reboot_reply: Option<crate::reboot::Reply>,
    queued: Option<Action>,
    waiting: Option<Instant>,
    child: Option<(Action, Child)>,
}
impl Power {
    pub fn suspend_locked(&mut self) {
        if self.direct && self.waiting.is_none() && self.child.is_none() && self.queued.is_none() {
            self.waiting = Some(Instant::now() + Duration::from_secs(10));
        }
    }
    pub fn cancel_suspend(&mut self) {
        self.waiting = None;
    }
    pub fn request(&mut self, action: Action) -> bool {
        if (self.direct || action == Action::Logout)
            && self.queued.is_none()
            && self.waiting.is_none()
            && self.child.is_none()
        {
            self.failed = None;
            self.queued = Some(action);
            return true;
        }
        false
    }
    fn finish_reboot(&mut self, accepted: bool) {
        if let Some(reply) = self.reboot_reply.take() {
            let _ = reply.send(accepted);
        }
    }
    pub fn timeout(&self) -> Option<Duration> {
        if self.child.is_some() {
            Some(Duration::from_millis(100))
        } else {
            self.waiting
                .map(|end| end.saturating_duration_since(Instant::now()))
        }
    }
    fn run(&mut self, action: Action) {
        let Some(verb) = action.command() else {
            return;
        };
        if !self.direct {
            return;
        }
        if cfg!(feature = "smoke-test") || cfg!(test) {
            println!("power-test={verb}");
            self.finish_reboot(true);
            return;
        }
        session::record(&format!("power=request {verb}"));
        match std::process::Command::new("/usr/bin/systemctl")
            .args(["--no-ask-password", "--check-inhibitors=yes", verb])
            .stdin(std::process::Stdio::null())
            .spawn()
        {
            Ok(child) => self.child = Some((action, child)),
            Err(e) => {
                session::record("power=spawn-error");
                eprintln!("systemctl {verb}: {e}");
                self.failed = Some(action);
                self.finish_reboot(false);
            }
        }
    }
}
impl App {
    pub fn process_power(&mut self) -> bool {
        if self.lock.active || self.lock.requested || self.lock.sleeping || self.cast.paused {
            self.withdraw_reboot();
        }
        if let Some((action, child)) = &mut self.power.child {
            match child.try_wait() {
                Ok(None) => (),
                result => {
                    if !matches!(result, Ok(Some(status)) if status.success()) {
                        session::record("power=failed");
                        eprintln!("power {action:?}: {result:?}");
                        self.power.failed = Some(*action);
                        self.dirty = true;
                    } else {
                        session::record("power=accepted");
                    }
                    self.power.child = None;
                    self.power.finish_reboot(self.power.failed.is_none());
                }
            }
        }
        if let Some(action) = self.power.queued.take() {
            if self.lock.active || self.lock.requested || self.lock.sleeping || self.cast.paused {
                self.power.reboot_reply = None;
                return false;
            }
            match action {
                Action::Logout => {
                    session::record("logout=confirmed");
                    self.stop_cast("logout");
                    return true;
                }
                Action::Suspend => {
                    self.power.waiting = Some(Instant::now() + Duration::from_secs(10));
                    self.lock.requested = true;
                }
                other => self.power.run(other),
            }
        }
        false
    }
    pub fn suspend_when_locked(&mut self, presented: bool) {
        let Some(end) = self.power.waiting else {
            return;
        };
        if !self.lock.active || self.lock.sleeping || self.cast.paused || Instant::now() >= end {
            self.power.waiting = None;
            if !self.lock.failed && !self.lock.sleeping {
                self.power.failed = Some(Action::Suspend);
                self.dirty = true;
            }
        } else if presented
            && self
                .lock
                .prompt_ready(&self.layout, &self.seat.get_keyboard().unwrap())
        {
            self.power.waiting = None;
            self.power.run(Action::Suspend);
        }
    }
}

#[test]
fn requests_are_scoped_and_serialized() {
    let mut power = Power::default();
    for (a, cmd) in [
        (Action::Suspend, "suspend"),
        (Action::Reboot, "reboot"),
        (Action::PowerOff, "poweroff"),
    ] {
        assert_eq!(a.command(), Some(cmd));
        power.request(a);
        assert_eq!(power.queued, None);
        power.direct = true;
        power.request(a);
        power.request(Action::Logout);
        assert_eq!(power.queued.take(), Some(a));
        power.direct = false;
    }
    power.request(Action::Logout);
    assert_eq!(power.queued, Some(Action::Logout));
    assert_eq!(Action::Logout.command(), None);
}
