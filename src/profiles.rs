//! Power profile selection via power-profiles-daemon, independent of logind power actions.
use super::Control;
use crate::i18n::tr;
use gio::{
    glib::{prelude::ToVariant, Variant},
    DBusConnection,
};
use std::collections::HashMap;

pub(super) const SERVICE: &str = "org.freedesktop.UPower.PowerProfiles";
const PATH: &str = "/org/freedesktop/UPower/PowerProfiles";
type Dict = HashMap<String, Variant>;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Mode {
    Saver,
    Balanced,
    Performance,
}
impl Mode {
    const ALL: [Self; 3] = [Self::Saver, Self::Balanced, Self::Performance];
    fn id(self) -> &'static str {
        match self {
            Self::Saver => "power-saver",
            Self::Balanced => "balanced",
            Self::Performance => "performance",
        }
    }
    pub(super) fn title(self, selected: bool) -> &'static str {
        match (self, selected) {
            (Self::Saver, true) => tr("●  省電力"),
            (Self::Saver, false) => tr("○  省電力"),
            (Self::Balanced, true) => tr("●  バランス"),
            (Self::Balanced, false) => tr("○  バランス"),
            (Self::Performance, true) => tr("●  高パフォーマンス"),
            (Self::Performance, false) => tr("○  高パフォーマンス"),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Profiles {
    choices: Vec<Mode>,
    active: Mode,
    limited: bool,
}

fn properties(bus: &DBusConnection, method: &str, args: Variant) -> Option<Variant> {
    bus.call_sync(
        Some(SERVICE),
        PATH,
        "org.freedesktop.DBus.Properties",
        method,
        Some(&args),
        None,
        gio::DBusCallFlags::NONE,
        2500,
        gio::Cancellable::NONE,
    )
    .ok()
}

impl Profiles {
    fn parse(values: &Dict) -> Option<Self> {
        let active = Mode::ALL
            .into_iter()
            .find(|m| Some(m.id()) == values.get("ActiveProfile").and_then(Variant::str))?;
        let nonempty = |key: &str| {
            values
                .get(key)
                .and_then(Variant::str)
                .is_some_and(|s| !s.is_empty())
        };
        let available = values.get("Profiles")?.get::<Vec<Dict>>()?;
        let choices: Vec<_> = Mode::ALL
            .into_iter()
            .filter(|m| {
                (*m != Mode::Performance || *m == active || !nonempty("PerformanceInhibited"))
                    && available
                        .iter()
                        .any(|d| d.get("Profile").and_then(Variant::str) == Some(m.id()))
            })
            .collect();
        if choices.len() < 2 || !choices.contains(&active) {
            return None;
        }
        Some(Self {
            choices,
            active,
            limited: nonempty("PerformanceDegraded") || nonempty("PerformanceInhibited"),
        })
    }
    pub(super) fn read(bus: &DBusConnection) -> Option<Self> {
        let (values,) = properties(bus, "GetAll", (SERVICE,).to_variant())?.get::<(Dict,)>()?;
        Self::parse(&values)
    }
    pub(super) fn rows(&self, busy: bool, failed: bool) -> Vec<(&'static str, Control)> {
        let mut rows = vec![(tr("電源モード     ×"), Control::Dismiss)];
        for &mode in &self.choices {
            rows.push((
                mode.title(mode == self.active),
                if busy || mode == self.active {
                    Control::Dismiss
                } else {
                    Control::SetProfile(mode)
                },
            ));
        }
        if self.limited && self.choices.contains(&Mode::Performance) {
            rows.push((tr("高パフォーマンスは制限中です"), Control::Dismiss));
        }
        if busy {
            rows.push((tr("切り替え中…"), Control::Dismiss));
        } else if failed {
            rows.push((tr("切り替えられませんでした"), Control::Dismiss));
        }
        rows
    }
    pub(super) fn active(&self) -> Mode {
        self.active
    }
}

pub(super) fn change(bus: &DBusConnection, mode: Mode) -> Option<Profiles> {
    let profile = Profiles::read(bus)?;
    if !profile.choices.contains(&mode) {
        return Some(profile);
    }
    if profile.active != mode {
        let _ = properties(
            bus,
            "Set",
            (SERVICE, "ActiveProfile", mode.id().to_variant()).to_variant(),
        );
    }
    Profiles::read(bus)
}

#[test]
fn restrict_choices_to_available_modes() {
    let mut values = Dict::from([
        ("ActiveProfile".into(), "balanced".to_variant()),
        (
            "Profiles".into(),
            Mode::ALL
                .map(|m| Dict::from([(String::from("Profile"), m.id().to_variant())]))
                .to_vec()
                .to_variant(),
        ),
        ("PerformanceDegraded".into(), "lap-detected".to_variant()),
    ]);
    let profiles = Profiles::parse(&values).unwrap();
    let rows = profiles.rows(false, false);
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[2], (tr("●  バランス"), Control::Dismiss));
    assert_eq!(rows[3].1, Control::SetProfile(Mode::Performance));
    assert!(profiles
        .rows(true, false)
        .iter()
        .all(|r| r.1 == Control::Dismiss));
    values.insert("PerformanceInhibited".into(), "blocked".to_variant());
    assert_eq!(
        Profiles::parse(&values).unwrap().choices,
        [Mode::Saver, Mode::Balanced]
    );
    values.insert(
        "Profiles".into(),
        vec![Dict::from([(
            String::from("Profile"),
            "balanced".to_variant(),
        )])]
        .to_variant(),
    );
    assert!(Profiles::parse(&values).is_none());
}

#[test]
#[ignore = "run via scripts/profiles.sh on a private mock session bus"]
fn private_profile_service() {
    assert_eq!(std::env::var("LATERSTEP_MOCK_PROFILES").as_deref(), Ok("1"));
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).unwrap();
    assert_eq!(Profiles::read(&bus).unwrap().active, Mode::Balanced);
    assert_eq!(change(&bus, Mode::Saver).unwrap().active, Mode::Saver);
    // The mock denies Performance: do not move the selection on a failed Set.
    assert_eq!(change(&bus, Mode::Performance).unwrap().active, Mode::Saver);
    assert_eq!(change(&bus, Mode::Balanced).unwrap().active, Mode::Balanced);
}
