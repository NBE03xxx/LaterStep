//! Shared logical scrolling for nested and direct sessions.
use super::*;
use smithay::{
    backend::input::{Axis, AxisRelativeDirection, AxisSource},
    input::pointer::AxisFrame,
};

#[derive(Default)]
pub struct Scroll {
    remainder: f64,
    last: Option<(AxisSource, u32)>,
    fingers: [bool; 2],
}

impl Scroll {
    fn steps(&mut self, frame: &AxisFrame) -> i32 {
        let source = frame.source.unwrap();
        if self
            .last
            .is_none_or(|(s, t)| s != source || frame.time.wrapping_sub(t) > 500)
            || frame.stop.1
        {
            self.remainder = 0.;
        }
        self.last = Some((source, frame.time));
        let delta = frame.v120.map_or(frame.axis.1 / 50., |v| v.1 as f64 / 120.);
        if delta * self.remainder < 0. {
            self.remainder = 0.;
        }
        self.remainder += delta;
        let steps = self.remainder.trunc() as i32;
        self.remainder -= steps as f64;
        steps
    }
    fn frame(
        &mut self,
        time: u32,
        source: AxisSource,
        values: [Option<f64>; 2],
        units: [Option<f64>; 2],
        natural: bool,
    ) -> AxisFrame {
        let mut f = AxisFrame::new(time).source(source);
        let invert = natural && source == AxisSource::Finger;
        for (i, axis) in [Axis::Horizontal, Axis::Vertical].into_iter().enumerate() {
            if let Some(n) = units[i].filter(|v| v.is_finite() && v.round() != 0.) {
                f = f.v120(axis, n.round() as i32);
            }
            if let Some(n) = values[i].filter(|v| v.is_finite()) {
                if n != 0. {
                    if invert {
                        f = f.relative_direction(axis, AxisRelativeDirection::Inverted);
                    }
                    f = f.value(axis, if invert { -n } else { n });
                    self.fingers[i] = source == AxisSource::Finger;
                } else if source == AxisSource::Finger && self.fingers[i] {
                    f = f.stop(axis);
                    self.fingers[i] = false;
                }
            }
        }
        f
    }
}

impl App {
    pub fn scroll(
        &mut self,
        time: u32,
        source: AxisSource,
        values: [Option<f64>; 2],
        units: [Option<f64>; 2],
    ) {
        self.scroll_scaled(None, time, source, values, units);
    }
    pub fn scroll_scaled(
        &mut self,
        override_factor: Option<f64>,
        time: u32,
        source: AxisSource,
        values: [Option<f64>; 2],
        units: [Option<f64>; 2],
    ) {
        if self.picker.is_some()
            || self.lock.active
            || self.drag.is_some()
            || self.shell.gesture.is_some()
        {
            self.scroll = Scroll::default();
            return;
        }
        let input = &self.preferences.input;
        let factor = if let Some(scale) = override_factor {
            scale
        } else if source == AxisSource::Wheel {
            input.wheel as f64 / if input.reverse { -100. } else { 100. }
        } else {
            1.
        };
        let values = values.map(|v| v.map(|n| n * factor));
        let units = units.map(|v| v.map(|n| n * factor));
        let f = self.scroll.frame(
            time,
            source,
            values,
            units,
            appearance::get().natural_scroll,
        );
        let ptr = self.seat.get_pointer().unwrap();
        let p = ptr.current_location();
        self.shell.super_tap = None;
        if self.shell.menu.is_some() {
            let steps = self.scroll.steps(&f);
            self.menu_scroll(p.to_i32_floor(), steps, time);
            return;
        }
        if self.shell.launcher.is_some() {
            let n = self.scroll.steps(&f);
            self.launcher_scroll(p.to_i32_floor(), n);
            return;
        }
        if !ptr.is_grabbed() {
            match self.control(p.to_i32_floor()) {
                Some(shell::Control::Clip | shell::Control::Switch(_))
                    if smithay::utils::Rectangle::new(
                        self.group_track(edge::Panel::Clip).pos(0, 0),
                        (shell::side(), shell::side()).into(),
                    )
                    .contains(p.to_i32_floor()) =>
                {
                    let steps = self.scroll.steps(&f);
                    if steps != 0 {
                        let dest = (self.workspace as i64 - steps as i64)
                            .rem_euclid(workspace::count() as i64);
                        self.perform(workspace::Action::Switch(dest as usize), time);
                    }
                    return;
                }
                Some(_) => return,
                // Chromium under XWayland can lose a wheel event following a
                // synthetic motion at the same position. Retarget only when
                // a different surface has appeared under the stationary mouse.
                None if ptr.current_focus() != self.hit(p).map(|(_, s, _)| s) => {
                    self.motion(p, time)
                }
                None => (),
            }
        }
        self.scroll.last = None;
        if f.axis != (0., 0.) || f.stop != (false, false) {
            ptr.axis(self, f);
            ptr.frame(self);
        }
    }
}

#[test]
fn wheel_and_finger() {
    let mut s = Scroll::default();
    let f = s.frame(
        0,
        AxisSource::Wheel,
        [Some(15.), Some(-7.5)],
        [Some(120.), Some(-60.)],
        true,
    );
    assert_eq!(f.v120, Some((120, -60)));
    assert_eq!(s.steps(&f), 0);
    assert_eq!(s.steps(&f), -1);
    let f = s.frame(
        1,
        AxisSource::Finger,
        [Some(3.), Some(-12.)],
        [None; 2],
        true,
    );
    assert_eq!(f.axis, (-3., 12.));
    assert_eq!(f.v120, None);
    let f = s.frame(2, AxisSource::Finger, [Some(0.); 2], [None; 2], false);
    assert_eq!(f.stop, (true, true));
    assert_eq!(s.steps(&f), 0);
}
