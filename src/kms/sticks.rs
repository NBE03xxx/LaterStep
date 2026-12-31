//! Keep the libinput handles on the seat thread. Never change system settings.
use crate::equipment::Input;
use smithay::reexports::{
    input::{Device, ScrollMethod},
    udev,
};

#[derive(Default)]
pub struct Sticks(Vec<Device>);

fn middle_scroll(d: &Device) -> bool {
    d.config_scroll_default_method() == Some(ScrollMethod::OnButtonDown)
        && d.config_scroll_default_button() == 0x112 // BTN_MIDDLE
}

fn apply(d: &mut Device, input: &Input) -> bool {
    if !middle_scroll(d) {
        return true;
    }
    let method = if input.stick.as_ref().is_some_and(|s| !s.scroll) {
        ScrollMethod::NoScroll
    } else {
        ScrollMethod::OnButtonDown
    };
    d.config_scroll_method() == Some(method) || d.config_scroll_set_method(method).is_ok()
}

impl Sticks {
    pub fn remove(&mut self, device: &Device) {
        self.0.retain(|d| d.sysname() != device.sysname());
    }
    pub fn add(&mut self, mut device: Device, input: &Input) {
        self.remove(&device);
        let Ok(node) =
            udev::Device::from_subsystem_sysname("input".into(), device.sysname().into())
        else {
            return;
        };
        if node.property_value("ID_INPUT_POINTINGSTICK") != Some("1".as_ref()) {
            return;
        }
        if !apply(&mut device, input) {
            eprintln!("Cannot configure TrackPoint scrolling");
        }
        self.0.push(device);
    }
    pub fn contains(&self, device: &Device) -> bool {
        self.0.iter().any(|d| d.sysname() == device.sysname())
    }
    pub fn capability(&self) -> &'static str {
        if self.0.is_empty() {
            "none"
        } else if self.0.iter().all(middle_scroll) {
            "middle"
        } else {
            "motion"
        }
    }
    pub fn configure(&mut self, input: &Input) -> bool {
        self.0.iter_mut().all(|d| apply(d, input))
    }
}
