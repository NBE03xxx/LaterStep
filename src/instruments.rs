//! Built-in DockApps share the compositor event loop and the ordinary pin lifecycle.
use super::*;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Instrument {
    Clock,
    Calendar,
    Timer(u32),
    Cpu,
    Memory,
    Trash,
    KeepAwake,
    Picker,
}
impl Instrument {
    pub fn parse(command: &str) -> Option<Self> {
        match command.strip_prefix("@laterstep:")? {
            "calendar" => Some(Self::Calendar),
            "clock" => Some(Self::Clock),
            "memory" => Some(Self::Memory),
            "trash" => Some(Self::Trash),
            "keep-awake" => Some(Self::KeepAwake),
            "cpu" => Some(Self::Cpu),
            "picker" => Some(Self::Picker),
            value => {
                let seconds = value.strip_prefix("timer:")?.parse().ok()?;
                (1..=5999)
                    .contains(&seconds)
                    .then_some(Self::Timer(seconds))
            }
        }
    }
    pub fn name(self) -> &'static str {
        crate::i18n::tr(match self {
            Self::Clock => "アナログ時計",
            Self::Calendar => "日めくりカレンダー",
            Self::Timer(_) => "タイマー",
            Self::Memory => "メモリメーター",
            Self::Trash => "ゴミ箱",
            Self::KeepAwake => "消灯抑制",
            Self::Cpu => "CPU メーター",
            Self::Picker => "カラーピッカー",
        })
    }
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Face {
    Drawer(bool),
    Clock(Option<i32>),
    Calendar(Option<(i32, i32, i32)>),
    Timer(u32, bool),
    Cpu(Option<u8>, bool),
    Memory(Option<u8>, bool),
    Trash,
    KeepAwake(bool),
    Picker(Option<[u8; 3]>),
}

pub struct Widget {
    pub kind: Instrument,
    pub active: bool,
    deadline: Option<Instant>,
    remaining: Duration,
    pub face: Face,
}
impl Widget {
    pub fn new(kind: Instrument) -> Self {
        let face = match kind {
            Instrument::Clock => Face::Clock(None),
            Instrument::Calendar => Face::Calendar(None),
            Instrument::Cpu => Face::Cpu(None, false),
            Instrument::Memory => Face::Memory(None, false),
            Instrument::Trash => Face::Trash,
            Instrument::KeepAwake => Face::KeepAwake(false),
            Instrument::Picker => Face::Picker(None),
            Instrument::Timer(s) => Face::Timer(s, false),
        };
        Self {
            kind,
            active: false,
            deadline: None,
            remaining: Duration::ZERO,
            face,
        }
    }
    pub fn click(&mut self, now: Instant) {
        if self.deadline.is_some_and(|end| end <= now) {
            return;
        }
        if self.kind == Instrument::KeepAwake {
            self.active = !self.active;
            self.face = Face::KeepAwake(self.active);
            return;
        }
        self.active = true;
        if let Instrument::Timer(seconds) = self.kind {
            if let Some(end) = self.deadline.take() {
                self.remaining = end.saturating_duration_since(now);
            } else {
                if self.remaining.is_zero() {
                    self.remaining = Duration::from_secs(seconds.into());
                }
                self.deadline = Some(now + self.remaining);
            }
            self.face = Face::Timer(ceil_seconds(self.remaining), self.deadline.is_some());
        }
    }
    pub fn hint(&self) -> &'static str {
        match self.face {
            Face::Trash => "ゴミ箱を開く",
            Face::KeepAwake(true) => "消灯抑制を解除",
            Face::Picker(_) => "色を選択",
            Face::Timer(_, true) => "一時停止",
            Face::Timer(_, false) if self.active => "再開する",
            _ if self.active => "動作中",
            _ => "起動",
        }
    }
    fn time_left(&self, now: Instant, visible: bool) -> Option<Duration> {
        let left = self.deadline?.saturating_duration_since(now);
        if !visible || left.is_zero() {
            return Some(left);
        }
        Some(left - Duration::from_secs((ceil_seconds(left) - 1).into()))
    }
    fn tick(&mut self, now: Instant) -> bool {
        if let Some(end) = self.deadline {
            self.remaining = end.saturating_duration_since(now);
            if self.remaining.is_zero() {
                self.deadline = None;
                self.active = false;
                self.face = Face::Timer(0, false);
                return true;
            }
            self.face = Face::Timer(ceil_seconds(self.remaining), true);
        }
        false
    }
}
fn ceil_seconds(d: Duration) -> u32 {
    d.as_secs() as u32 + u32::from(d.subsec_nanos() != 0)
}

#[derive(Clone, Copy)]
struct Sample {
    total: u64,
    idle: u64,
}
impl Sample {
    fn parse(line: &str) -> Option<Self> {
        let mut fields = line.split_whitespace();
        if fields.next()? != "cpu" {
            return None;
        }
        // guest and guest_nice are already included in user and nice.
        let mut ticks = [0u64; 8];
        for t in &mut ticks {
            *t = fields.next()?.parse().ok()?;
        }
        Some(Self {
            total: ticks.iter().try_fold(0u64, |a, b| a.checked_add(*b))?,
            idle: ticks[3] + ticks[4],
        })
    }
    fn read() -> Option<Self> {
        use std::io::BufRead;
        let mut line = String::new();
        std::io::BufReader::new(std::fs::File::open("/proc/stat").ok()?)
            .read_line(&mut line)
            .ok()?;
        Self::parse(&line)
    }
    fn usage(self, prev: Self) -> Option<u8> {
        let total = self.total.checked_sub(prev.total)?;
        let busy = total.checked_sub(self.idle.checked_sub(prev.idle)?)?;
        (total != 0).then(|| (100. * busy as f64 / total as f64).round() as u8)
    }
}
fn memory_usage(info: &str) -> Option<u8> {
    let field = |key: &str| -> Option<u64> {
        info.lines()
            .find_map(|line| line.strip_prefix(key))?
            .split_whitespace()
            .next()?
            .parse()
            .ok()
    };
    let total = field("MemTotal:")?;
    let used = total.checked_sub(field("MemAvailable:")?)?;
    (total != 0).then(|| (used as f64 * 100. / total as f64).round() as u8)
}
#[derive(Default)]
pub struct Meter {
    previous: Option<Sample>,
    next: Option<Instant>,
    value: Option<u8>,
    memory: Option<u8>,
}
impl Meter {
    fn refresh(&mut self, now: Instant, cpu: bool, memory: bool) {
        if self.next.is_some_and(|t| now < t) {
            return;
        }
        if memory {
            self.memory = std::fs::read_to_string("/proc/meminfo")
                .ok()
                .and_then(|s| memory_usage(&s));
        }
        let sample = if cpu { Sample::read() } else { None };
        self.value = sample.zip(self.previous).and_then(|(s, p)| s.usage(p));
        self.previous = sample;
        self.next = Some(now + Duration::from_secs(1));
    }
}

impl App {
    fn instrument_visible(&self, n: usize, id: &str) -> bool {
        self.shell.pins.0[n]
            .iter()
            .position(|s| s == id)
            .is_some_and(|i| self.visible_control(shell::Control::Pin(n, i)))
    }
    pub fn instrument_timeout(&self) -> Option<Duration> {
        if self.options.widgets.is_empty() {
            return None;
        }
        let now = Instant::now();
        self.options
            .widgets
            .iter()
            .filter_map(|((n, id), w)| {
                if !w.active {
                    return None;
                }
                let visible = self.instrument_visible(*n, id);
                match w.kind {
                    Instrument::Timer(_) => w.time_left(now, visible),
                    Instrument::Clock | Instrument::Calendar if visible => Some(
                        self.options
                            .clock_tick
                            .unwrap_or(now)
                            .saturating_duration_since(now),
                    ),
                    Instrument::Cpu | Instrument::Memory if visible => Some(
                        self.options
                            .meter
                            .next
                            .unwrap_or(now)
                            .saturating_duration_since(now),
                    ),
                    _ => None,
                }
            })
            .min()
    }
    pub fn update_instruments(&mut self) {
        if self.options.widgets.is_empty() {
            return;
        }
        let now = Instant::now();
        let mut notify = false;
        let mut redraw = Vec::new();
        let mut cpu = false;
        let mut memory = false;
        let mut clock = false;
        let mut minute = None;
        let mut date = None;
        for ((n, id), w) in &self.options.widgets {
            if !w.active || !self.instrument_visible(*n, id) {
                continue;
            }
            match w.kind {
                Instrument::Clock | Instrument::Calendar => clock = true,
                Instrument::Cpu => cpu = true,
                Instrument::Memory => memory = true,
                _ => {}
            }
        }
        if cpu || memory {
            self.options.meter.refresh(now, cpu, memory);
        } else {
            self.options.meter = Meter::default();
        }
        if !clock {
            self.options.clock_tick = None;
        } else if self.options.clock_tick.is_none_or(|t| now >= t) {
            if let Ok(t) = gio::glib::DateTime::now_local() {
                date = Some((t.month(), t.day_of_month(), t.day_of_week()));
                minute = Some(t.hour() * 60 + t.minute());
                self.options.clock_tick = Some(
                    now + Duration::from_micros(
                        (60 - t.second()) as u64 * 1_000_000 - t.microsecond() as u64,
                    ),
                );
            } else {
                self.options.clock_tick = Some(now + Duration::from_secs(1));
            }
        }
        for (key, w) in self.options.widgets.iter_mut().filter(|(_, w)| w.active) {
            let old = w.face;
            match w.kind {
                Instrument::Clock => {
                    if let Some(m) = minute {
                        w.face = Face::Clock(Some(m));
                    }
                }
                Instrument::Calendar => {
                    if date.is_some() {
                        w.face = Face::Calendar(date);
                    }
                }
                Instrument::Memory if memory => {
                    w.face = Face::Memory(self.options.meter.memory, true)
                }
                Instrument::Cpu if cpu => w.face = Face::Cpu(self.options.meter.value, true),
                Instrument::Timer(_) => notify |= w.tick(now),
                _ => {}
            }
            if old != w.face {
                redraw.push(key.clone());
            }
        }
        self.dirty |= redraw.iter().any(|(n, id)| self.instrument_visible(*n, id));
        if notify {
            self.local_notice("タイマー", "設定した時間になりました。");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timer_pause_resume_hidden_deadline_and_repeat() {
        let now = Instant::now();
        let mut w = Widget::new(Instrument::Timer(3));
        w.click(now);
        let later = now + Duration::from_millis(1400);
        assert_eq!(w.time_left(later, true), Some(Duration::from_millis(600)));
        assert_eq!(w.time_left(later, false), Some(Duration::from_millis(1600)));
        w.click(later);
        assert_eq!(w.time_left(later, true), None);
        let resume = now + Duration::from_secs(80);
        assert!(!w.tick(resume));
        w.click(resume);
        assert!(!w.tick(resume + Duration::from_millis(1599)));
        assert!(w.tick(resume + Duration::from_millis(1600)));
        assert!(!w.tick(resume + Duration::from_secs(2)));
        w.click(resume + Duration::from_secs(3));
        assert!(matches!(w.face, Face::Timer(3, true)));
    }
    #[test]
    fn memory_and_screen_switch() {
        assert_eq!(
            memory_usage("MemTotal: 400 kB\nMemAvailable: 101 kB"),
            Some(75)
        );
        assert_eq!(memory_usage("MemTotal: 0\nMemAvailable: 0"), None);
        assert_eq!(memory_usage("MemTotal: 1\nMemAvailable: 2"), None);
        let mut w = Widget::new(Instrument::KeepAwake);
        for active in [true, false] {
            w.click(Instant::now());
            assert_eq!(w.active, active);
            assert!(w.face == Face::KeepAwake(active));
        }
    }
    #[test]
    fn cpu_aggregate_excludes_guest_and_iowait() {
        let first = Sample::parse("cpu 10 0 5 75 10 0 0 0 5 0").unwrap();
        let next = Sample::parse("cpu 25 0 15 125 35 0 0 0 20 0").unwrap();
        assert_eq!(next.usage(first), Some(25));
        assert_eq!(first.usage(next), None);
        assert_eq!(first.usage(first), None);
        assert!(Sample::parse("cpu0 2 0 0").is_none());
    }
}
