//! Idle deadlines run only on the active, directly driven seat.
use super::*;
use smithay::reexports::wayland_server::Resource;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Policy {
    minutes: [[u8; 3]; 2],
    warning: u8,
}
impl Policy {
    pub const DEFAULT: &'static str = "0,0,0,0,0,0,15";
    pub fn parse(s: &str) -> Option<Self> {
        let [a, b, c, d, e, f, warning]: [u8; 7] = s
            .trim()
            .split(',')
            .map(str::parse)
            .collect::<Result<Vec<_>, _>>()
            .ok()?
            .try_into()
            .ok()?;
        if warning > 100 || [a, b, c, d, e, f].iter().any(|&n| n > 240) {
            return None;
        }
        Some(Self {
            minutes: [[a, b, c], [d, e, f]],
            warning,
        })
    }
    pub fn wire(self) -> String {
        self.minutes
            .into_iter()
            .flatten()
            .chain([self.warning])
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join(",")
    }
    pub fn load() -> Self {
        std::fs::read_to_string(equipment::path("idle.conf"))
            .ok()
            .and_then(|s| Self::parse(&s))
            .unwrap_or_else(|| Self::parse(Self::DEFAULT).unwrap())
    }
}
pub struct Idle {
    last: Instant,
    fired: [bool; 3],
    battery: Option<u8>,
    warned: bool,
    inhibited: bool,
    keep_screen: bool,
    surfaces: Vec<WlSurface>,
}
impl Idle {
    pub fn new() -> Self {
        Self {
            last: Instant::now(),
            fired: [false; 3],
            battery: None,
            warned: false,
            inhibited: false,
            keep_screen: false,
            surfaces: vec![],
        }
    }
    pub fn activity(&mut self) {
        self.last = Instant::now();
        self.fired = [false; 3];
    }
    pub fn source(&mut self, level: Option<u8>) {
        if self.battery.is_some() != level.is_some() {
            self.activity();
            self.warned = false;
        }
        self.battery = level;
    }
    fn warning(&mut self, threshold: u8, visible: bool) -> Option<u8> {
        let level = self.battery?;
        if threshold == 0 || level > threshold {
            self.warned = false;
        } else if !self.warned && visible {
            self.warned = true;
            return Some(level);
        }
        None
    }
    fn remaining(&self, policy: Policy, elapsed: Duration) -> [Option<Duration>; 3] {
        #[cfg(feature = "smoke-test")]
        let unit = if std::env::var_os("LATERSTEP_VM_IDLE").is_some() {
            3
        } else {
            60
        };
        #[cfg(not(feature = "smoke-test"))]
        let unit = 60;
        let row = policy.minutes[self.battery.is_some() as usize];
        std::array::from_fn(|i| {
            let n = row[i];
            (n > 0 && !self.fired[i] && !self.inhibited && !(i == 0 && self.keep_screen))
                .then(|| Duration::from_secs(unit * u64::from(n)).saturating_sub(elapsed))
        })
    }
    #[cfg(feature = "kms")]
    pub fn blank(&self) -> bool {
        self.fired[0]
    }
}
impl smithay::wayland::idle_inhibit::IdleInhibitHandler for App {
    fn inhibit(&mut self, surface: WlSurface) {
        self.idle.surfaces.push(surface)
    }
    fn uninhibit(&mut self, surface: WlSurface) {
        if let Some(i) = self.idle.surfaces.iter().position(|s| *s == surface) {
            self.idle.surfaces.swap_remove(i);
        }
    }
}
smithay::delegate_idle_inhibit!(App);
impl App {
    pub fn idle_timeout(&self) -> Option<Duration> {
        if !self.power.direct {
            return None;
        }
        self.idle
            .remaining(self.preferences.idle, self.idle.last.elapsed())
            .into_iter()
            .flatten()
            .min()
    }
    pub fn check_idle(&mut self) {
        if !self.power.direct {
            return;
        }
        let policy = self.preferences.idle;
        let available = !self.cast.paused && !self.lock.sleeping;
        let visible = available
            && !self.lock.active
            && !self.cast.active
            && !self.cast.asking()
            && !self.idle.fired[0];
        if let Some(n) = self.idle.warning(policy.warning, visible) {
            self.local_notice(
                "バッテリー",
                &crate::i18n::tr("残量は {n}% です。電源を接続してください。")
                    .replace("{n}", &n.to_string()),
            );
        }
        self.idle.surfaces.retain(Resource::is_alive);
        let held = !available
            || self.preferences.displays.trial.is_some()
            || (!self.lock.active
                && (self.cast.active
                    || self.idle.surfaces.iter().any(|s| {
                        let mut root = s.clone();
                        while let Some(parent) = smithay::wayland::compositor::get_parent(&root) {
                            root = parent;
                        }
                        self.views.iter().any(|v| {
                            v.surface == root
                                && !v.folded()
                                && !v.window.bbox().is_empty()
                                && self.areas.iter().any(|a| a.overlaps(v.rect()))
                        })
                    })));
        if held != self.idle.inhibited {
            self.idle.activity();
            self.idle.inhibited = held;
        }
        self.idle.keep_screen = !self.lock.active
            && self
                .options
                .widgets
                .values()
                .any(|w| w.active && w.kind == instruments::Instrument::KeepAwake);
        let due = self
            .idle
            .remaining(policy, self.idle.last.elapsed())
            .map(|d| d == Some(Duration::ZERO));
        for (done, now) in self.idle.fired.iter_mut().zip(due) {
            *done |= now;
        }
        if due[1] && !self.lock.active {
            self.lock.requested = true;
        }
        if due[2] {
            if self.lock.active {
                self.power.suspend_locked()
            } else {
                self.power.request(power::Action::Suspend);
            }
        }
    }
}

#[test]
fn deadlines_and_source_switch() {
    let p = Policy::parse("1,2,3,0,1,5,15").unwrap();
    assert_eq!(p.wire(), "1,2,3,0,1,5,15");
    for bad in ["1,2,3", "0,0,241,0,0,0,5", "0,0,0,0,0,0,101"] {
        assert!(Policy::parse(bad).is_none());
    }
    let mut idle = Idle::new();
    let t = Duration::from_secs(120);
    assert_eq!(
        idle.remaining(p, t),
        [
            Some(Duration::ZERO),
            Some(Duration::ZERO),
            Some(Duration::from_secs(60))
        ]
    );
    idle.keep_screen = true;
    assert_eq!(
        idle.remaining(p, t),
        [None, Some(Duration::ZERO), Some(Duration::from_secs(60))]
    );
    idle.keep_screen = false;
    idle.fired = [true; 3];
    assert_eq!(idle.remaining(p, t), [None; 3]);
    idle.source(Some(15));
    assert_eq!(
        idle.remaining(p, t),
        [None, Some(Duration::ZERO), Some(Duration::from_secs(180))]
    );
    idle.inhibited = true;
    assert_eq!(idle.remaining(p, t), [None; 3]);
    assert_eq!(idle.warning(15, false), None);
    assert_eq!(idle.warning(15, true), Some(15));
    idle.source(Some(14));
    assert_eq!(idle.warning(15, true), None);
    idle.source(None);
    idle.source(Some(13));
    assert_eq!(idle.warning(15, true), Some(13));
}
