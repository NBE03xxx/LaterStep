//! Settings owned by the compositor. The GTK child never writes hardware profiles.
use super::*;
use std::{
    io::Write,
    sync::mpsc::Sender,
    time::{Duration, Instant},
};

pub(crate) fn path(name: &str) -> std::path::PathBuf {
    gio::glib::user_config_dir().join("laterstep").join(name)
}
pub(crate) fn persist(name: &str, data: &str) -> std::io::Result<()> {
    let path = path(name);
    let dir = path.parent().unwrap();
    std::fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    writeln!(tmp, "{data}")?;
    tmp.persist(path)?;
    Ok(())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stick {
    pub speed: i32,
    pub accel: bool,
    response: i32,
    wheel: i32,
    reverse: bool,
    pub scroll: bool,
}

impl Stick {
    fn parse(fields: &[&str]) -> Option<Self> {
        let [speed, accel, response, wheel, reverse, scroll] = fields else {
            return None;
        };
        Some(Self {
            speed: speed.parse().ok().filter(|n| (25..=300).contains(n))?,
            accel: accel.parse().ok()?,
            response: response.parse().ok().filter(|n| (50..=150).contains(n))?,
            wheel: wheel.parse().ok().filter(|n| (25..=300).contains(n))?,
            reverse: reverse.parse().ok()?,
            scroll: scroll.parse().ok()?,
        })
    }
    #[cfg(any(feature = "kms", test))]
    pub fn gain(&self, raw_distance: f64) -> f64 {
        // Use raw motion only to taper the adjustment. Keep libinput's
        // acceleration curve and full-speed travel independent of sensitivity.
        let weight = (1. - raw_distance / 6.).max(0.);
        self.speed as f64 / 100. * (1. + (self.response - 100) as f64 / 100. * weight)
    }
    #[cfg(any(feature = "kms", test))]
    pub fn scroll_factor(&self) -> f64 {
        self.wheel as f64 / if self.reverse { -100. } else { 100. }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Input {
    pub stick: Option<Stick>,
    pub speed: i32,
    pub accel: bool,
    pub left: bool,
    pub wheel: i32,
    pub reverse: bool,
    pub double: u32,
    pub rate: i32,
    pub delay: i32,
    pub layout: String,
    pub keys: [u32; 4],
    pub snap: bool,
    pub shade: bool,
    pub attract: bool,
    pub follow: bool,
}
impl Input {
    pub const DEFAULT: &'static str =
        "100,true,false,100,false,400,25,200,auto,40,0,0,0,true,false,false,false";
    pub fn load() -> Self {
        std::fs::read_to_string(path("input.conf"))
            .ok()
            .and_then(|s| Self::parse(s.trim()))
            .unwrap_or_else(|| Self::parse(Self::DEFAULT).unwrap())
    }
    fn parse(data: &str) -> Option<Self> {
        let mut fields: Vec<_> = data.split(',').collect();
        // Keep the original 17 fields intact when sharing mouse settings.
        let stick = if fields.len() == 23 {
            let config = Stick::parse(&fields[17..])?;
            fields.truncate(17);
            Some(config)
        } else {
            None
        };
        let (attract, follow) = if fields.len() == 17 {
            let follow = fields.pop()?.parse().ok()?;
            (fields.pop()?.parse().ok()?, follow)
        } else {
            (false, false)
        };
        let shade = if fields.len() == 15 {
            fields.pop()?.parse().ok()?
        } else {
            false
        };
        let [speed, accel, left, wheel, reverse, double, rate, delay, layout, keys @ .., snap] =
            fields.as_slice()
        else {
            return None;
        };
        let keys: [u32; 4] = keys
            .iter()
            .map(|s| s.parse().ok())
            .collect::<Option<Vec<_>>>()?
            .try_into()
            .ok()?;
        for (i, k) in keys.iter().enumerate() {
            if *k != 0 && (!matches!(k,24..=33|38..=46|52..=58) || keys[..i].contains(k)) {
                return None;
            }
        }
        if !matches!(*layout, "auto" | "jp" | "us" | "gb" | "de" | "fr") {
            return None;
        }
        Some(Self {
            stick,
            speed: speed.parse().ok().filter(|n| (25..=300).contains(n))?,
            accel: accel.parse().ok()?,
            left: left.parse().ok()?,
            wheel: wheel.parse().ok().filter(|n| (25..=300).contains(n))?,
            reverse: reverse.parse().ok()?,
            double: double.parse().ok().filter(|n| (150..=1000).contains(n))?,
            rate: rate.parse().ok().filter(|n| (0..=80).contains(n))?,
            delay: delay.parse().ok().filter(|n| (150..=1500).contains(n))?,
            layout: layout.to_string(),
            keys,
            snap: snap.parse().ok()?,
            shade,
            attract,
            follow,
        })
    }
    pub fn wire(&self) -> String {
        let mut data = format!(
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
            self.speed,
            self.accel,
            self.left,
            self.wheel,
            self.reverse,
            self.double,
            self.rate,
            self.delay,
            self.layout,
            self.keys[0],
            self.keys[1],
            self.keys[2],
            self.keys[3],
            self.snap,
            self.shade,
            self.attract,
            self.follow
        );
        if let Some(s) = &self.stick {
            data.push_str(&format!(
                ",{},{},{},{},{},{}",
                s.speed, s.accel, s.response, s.wheel, s.reverse, s.scroll
            ));
        }
        data
    }
    pub fn xkb(&self) -> smithay::input::keyboard::XkbConfig<'_> {
        smithay::input::keyboard::XkbConfig {
            layout: if self.layout == "auto" {
                ""
            } else {
                &self.layout
            },
            ..Default::default()
        }
    }
    pub fn button(&self, key: u32) -> u32 {
        match (self.left, key) {
            (true, LEFT) => RIGHT,
            (true, RIGHT) => LEFT,
            _ => key,
        }
    }
    pub fn shortcut(&self, key: u32) -> Option<workspace::Action> {
        use workspace::Action::*;
        self.keys
            .iter()
            .position(|k| *k == key && key != 0)
            .map(|i| [Desktop, Panels, Maximize, Minimize][i])
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub name: String,
    pub mode: String,
    pub scale: u32,
    pub turn: u32,
}
impl Profile {
    pub fn wire(&self) -> String {
        format!("{}:{}:{}:{}", self.name, self.mode, self.scale, self.turn)
    }
    fn parse(s: &str) -> Option<Self> {
        let mut v = s.split(':');
        let name = v.next()?.to_string();
        let mode = v.next()?.to_string();
        let scale = v.next()?.parse().ok()?;
        let turn = v.next()?.parse().ok()?;
        if v.next().is_some()
            || !(120..=360).contains(&scale)
            || turn > 3
            || name.is_empty()
            || mode.is_empty()
        {
            return None;
        }
        Some(Self {
            name,
            mode,
            scale,
            turn,
        })
    }
}
#[derive(Clone)]
pub struct Monitor {
    pub current: Profile,
    pub preferred: String,
    pub modes: Vec<String>,
}
impl Monitor {
    pub fn wire(&self) -> String {
        format!(
            "{}:{}:{}",
            self.current.wire(),
            self.preferred,
            self.modes.join(",")
        )
    }
}

#[derive(Default)]
pub struct Displays {
    pub connected: Vec<Monitor>,
    pub saved: Vec<Profile>,
    pub trial: Option<Vec<Profile>>,
    pub changed: bool,
    pub reply: Option<Sender<String>>,
    pub deadline: Option<Instant>,
}
impl Displays {
    pub fn load() -> Self {
        Self {
            saved: std::fs::read_to_string(path("displays.conf"))
                .unwrap_or_default()
                .split_whitespace()
                .filter_map(Profile::parse)
                .collect(),
            ..Default::default()
        }
    }
    pub fn catalog(&self) -> String {
        self.connected
            .iter()
            .map(Monitor::wire)
            .collect::<Vec<_>>()
            .join(" ")
    }
    pub fn timeout(&self) -> Option<Duration> {
        self.deadline
            .map(|t| t.saturating_duration_since(Instant::now()))
    }
    pub fn cancel(&mut self) {
        if self.trial.take().is_some() {
            self.changed = true
        }
        if let Some(tx) = self.reply.take() {
            let _ = tx.send("error".into());
        }
        self.deadline = None;
    }
    fn validate(&self, s: &str) -> Option<Vec<Profile>> {
        let profiles = s
            .split_whitespace()
            .map(Profile::parse)
            .collect::<Option<Vec<_>>>()?;
        if profiles.is_empty() || profiles.len() != self.connected.len() {
            return None;
        }
        for m in &self.connected {
            let p = profiles.iter().find(|p| p.name == m.current.name)?;
            if !m.modes.contains(&p.mode) {
                return None;
            }
        }
        Some(profiles)
    }
    fn keep(&mut self) -> bool {
        if self.timeout().is_none_or(|d| d.is_zero()) {
            self.cancel();
            return false;
        }
        let Some(mut next) = self.trial.clone() else {
            return false;
        };
        if !self.connected.iter().map(|m| &m.current).eq(next.iter()) {
            self.cancel();
            return false;
        }
        next.extend(
            self.saved
                .iter()
                .filter(|p| !self.connected.iter().any(|m| m.current.name == p.name))
                .cloned(),
        );
        if persist(
            "displays.conf",
            &next
                .iter()
                .map(Profile::wire)
                .collect::<Vec<_>>()
                .join("\n"),
        )
        .is_err()
        {
            self.cancel();
            return false;
        }
        self.saved = next;
        self.trial = None;
        self.deadline = None;
        true
    }
}

impl App {
    pub fn equipment_request(&mut self, cmd: &str, tx: Sender<String>) {
        let d = &mut self.preferences.displays;
        let mut result = "error".to_string();
        if cmd == "cancel" {
            d.cancel();
            result = "cancel".into()
        } else if cmd == "query" {
            result = format!("list {}", d.catalog())
        } else if !self.lock.active && !self.lock.requested {
            if cmd == "keep" {
                if d.keep() {
                    result = "keep".into()
                }
            } else if let Some(data) = cmd.strip_prefix("test ") {
                if !self.cast.active && !self.cast.asking() && d.trial.is_none() && !d.changed {
                    if let Some(profiles) = d.validate(data) {
                        d.trial = Some(profiles);
                        d.changed = true;
                        d.reply = Some(tx);
                        d.deadline = Some(Instant::now() + Duration::from_secs(15));
                        self.dirty = true;
                        return;
                    }
                }
            } else if let Some(next) = cmd.strip_prefix("idle ").and_then(idle::Policy::parse) {
                if persist("idle.conf", &next.wire()).is_ok() {
                    self.preferences.idle = next;
                    self.idle.activity();
                    result = "idle".into();
                }
            } else if let Some(next) = cmd.strip_prefix("input ").and_then(Input::parse) {
                let old = self.preferences.input.clone();
                let kb = self.seat.get_keyboard().unwrap();
                if old.layout == next.layout || kb.set_xkb_config(self, next.xkb()).is_ok() {
                    #[cfg(feature = "kms")]
                    let ready = self.preferences.sticks.configure(&next);
                    #[cfg(not(feature = "kms"))]
                    let ready = true;
                    if ready && persist("input.conf", &next.wire()).is_ok() {
                        kb.change_repeat_info(next.rate, next.delay);
                        self.preferences.input = next;
                        self.scroll = Default::default();
                        result = "input".into()
                    } else {
                        #[cfg(feature = "kms")]
                        self.preferences.sticks.configure(&old);
                        if old.layout != next.layout {
                            let _ = kb.set_xkb_config(self, old.xkb());
                        }
                    }
                }
            }
        }
        let _ = tx.send(result);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trackpoint_is_optional_and_independent() {
        let mut prefs = Input::parse(Input::DEFAULT).unwrap();
        assert!(prefs.stick.is_none());
        let data = format!("{},150,false,150,75,true,false", Input::DEFAULT);
        let mut custom = Input::parse(&data).unwrap();
        assert_eq!(custom.wire(), data);
        let s = custom.stick.take().unwrap();
        assert_eq!(custom, prefs);
        assert!(!s.accel && !s.scroll);
        assert_eq!(s.scroll_factor(), -0.75);
        assert!(s.gain(1.) > s.gain(4.));
        assert_eq!(s.gain(6.), 1.5);
        assert_eq!(s.gain(20.), 1.5);
        for tail in [
            "24,true,100,100,false,true",
            "100,true,151,100,false,true",
            "100,true,50,301,false,true",
            "100,true,50,100,false",
            "100,true,100,100,false,no",
        ] {
            assert!(Input::parse(&format!("{},{tail}", Input::DEFAULT)).is_none());
        }
        prefs.stick = Stick::parse(&["100", "true", "100", "100", "false", "true"]);
        assert_eq!(prefs.stick.unwrap().gain(0.5), 1.);
    }
    #[test]
    fn validate_input_and_keys() {
        let mut i = Input::parse(Input::DEFAULT).unwrap();
        assert_eq!(i.wire(), Input::DEFAULT);
        assert_eq!(
            Input::parse(Input::DEFAULT.strip_suffix(",false,false,false").unwrap())
                .unwrap()
                .wire(),
            i.wire()
        );
        let old =
            Input::parse("100,true,false,100,false,400,25,200,auto,40,0,0,0,true,true").unwrap();
        assert!(old.shade && !old.attract && !old.follow);
        assert_eq!(i.shortcut(40), Some(workspace::Action::Desktop));
        i.left = true;
        assert_eq!((i.button(LEFT), i.button(RIGHT)), (RIGHT, LEFT));
        i.keys[1] = 40;
        assert!(Input::parse(&i.wire()).is_none());
        i.keys[1] = 38;
        i.layout = "../jp".into();
        assert!(Input::parse(&i.wire()).is_none());
    }
    #[test]
    fn validate_per_output_and_expire() {
        let mut d = Displays::default();
        for name in ["A", "B"] {
            d.connected.push(Monitor {
                current: Profile::parse(&format!("{name}:800x600@60000:120:0")).unwrap(),
                preferred: "800x600@60000".into(),
                modes: vec!["800x600@60000".into()],
            });
        }
        let data = "B:800x600@60000:150:1 A:800x600@60000:180:0";
        for invalid in [
            data.replace("B:", "A:"),
            data.replace("150", "90"),
            data.replace("60000", "60001"),
            data.replace(":1 ", ":4 "),
        ] {
            assert!(d.validate(&invalid).is_none())
        }
        d.trial = d.validate(data);
        assert_eq!(d.trial.as_ref().unwrap()[0].name, "B");
        d.deadline = Some(Instant::now());
        assert!(!d.keep());
        assert!(d.saved.is_empty() && d.trial.is_none() && d.changed);
    }
}
