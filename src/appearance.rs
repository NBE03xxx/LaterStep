//! Shared settings for the shell and clients launched inside LaterStep.
use gio::glib::{KeyFile, KeyFileFlags};
use std::{ffi::OsString, fs, path::Path, sync::OnceLock};

static DARK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
pub fn is_dark() -> bool {
    DARK.load(std::sync::atomic::Ordering::Relaxed)
}
pub fn update_mode(dark: bool) {
    if DARK.swap(dark, std::sync::atomic::Ordering::Relaxed) != dark {
        crate::portal::color_changed();
    }
}
static SETTINGS: OnceLock<Appearance> = OnceLock::new();
static IBUS_FILE: OnceLock<OsString> = OnceLock::new();
pub fn set_ibus_file(path: &str) {
    let _ = IBUS_FILE.set(path.into());
}
static IBUS_ADDRESS: OnceLock<OsString> = OnceLock::new();
pub fn set_ibus_address(value: String) {
    let _ = IBUS_ADDRESS.set(value.into());
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Autostart {
    Disabled,
    User,
    All,
}

pub fn desktop() -> &'static crate::desktop::Desktop {
    static DEFAULT: OnceLock<crate::desktop::Desktop> = OnceLock::new();
    SETTINGS
        .get()
        .map(|v| &v.desktop)
        .unwrap_or_else(|| DEFAULT.get_or_init(|| crate::desktop::Desktop::load(&KeyFile::new())))
}
pub struct Appearance {
    desktop: crate::desktop::Desktop,
    pub natural_scroll: bool,
    pub mozc: bool,
    pub autostart: Autostart,
    pub status: crate::shell::status::Settings,
    pub blur: bool,
    pub transparency: bool,
    pub dock: crate::preferences::Settings,
    pub outputs: usize,
    pub scale: Option<f64>,
    scales: std::collections::HashMap<String, f64>,
    pub icons: String,
    #[cfg(feature = "kms")]
    pub cursor_size: i32,
    #[cfg(feature = "kms")]
    pub cursor_theme: String,
    pub design: crate::design::Design,
    button_env: Option<[(OsString, OsString); 2]>,
    alternate_theme: OsString,
    env: Vec<(&'static str, OsString)>,
}
pub fn get() -> &'static Appearance {
    SETTINGS
        .get()
        .expect("appearance initialized before rendering")
}
pub fn init() -> Result<Option<tempfile::TempDir>, Box<dyn std::error::Error>> {
    let dir = gio::glib::user_config_dir().join("laterstep");
    let mut settings = Appearance::load(&dir)?;
    update_mode(settings.design.style.dark);
    let theme = settings.button_theme().unwrap_or_else(|err| {
        eprintln!("GTK button style unavailable: {err}");
        None
    });
    SETTINGS
        .set(settings)
        .map_err(|_| "appearance already initialized")?;
    Ok(theme)
}
// Retry with a private copy to distinguish bad user settings from a
// broken generated toolkit profile or a command-line environment override.
pub fn invalid_user_file() -> bool {
    let path = crate::equipment::path("appearance.ini");
    if path.is_symlink() || !path.is_file() {
        return false;
    }
    let Ok(dir) = tempfile::tempdir() else {
        return false;
    };
    Appearance::load(dir.path()).is_ok()
        && fs::copy(path, dir.path().join("appearance.ini")).is_ok()
        && Appearance::load(dir.path()).is_err()
}
pub fn display_scale(scale: f64) -> Result<f64, &'static str> {
    if !(1.0..=3.0).contains(&scale) {
        return Err("Scale must be auto or a number between 1 and 3");
    }
    Ok((scale * 120.).round() / 120.)
}
#[test]
fn fractional_scale() {
    assert_eq!(display_scale(1.25), Ok(1.25));
    assert_eq!(display_scale(1.4999), Ok(1.5));
    for n in [f64::NAN, 0.99, 3.1] {
        assert!(display_scale(n).is_err());
    }
}
fn read(path: &Path) -> Result<KeyFile, Box<dyn std::error::Error>> {
    let file = KeyFile::new();
    if path.try_exists()? {
        file.load_from_file(path, KeyFileFlags::KEEP_COMMENTS)?;
    }
    Ok(file)
}
fn save_if_changed(file: &KeyFile, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    if fs::read_to_string(path).ok().as_deref() != Some(file.to_data().as_str()) {
        file.save_to_file(path)?;
    }
    Ok(())
}
impl Appearance {
    fn button_theme(&mut self) -> Result<Option<tempfile::TempDir>, Box<dyn std::error::Error>> {
        let style = &self.design.style;
        if self.desktop.buttons == crate::buttons::Style::Standard
            || style.theme.starts_with("HighContrast")
        {
            return Ok(None);
        }
        let dir = crate::buttons::theme(
            self.desktop.buttons,
            &style.theme,
            style.dark,
            crate::buttons::Finish::new(style.colors(), style.dark, true),
        )?;
        let alt = !style.dark;
        let other = crate::buttons::theme(
            self.desktop.buttons,
            &style.theme,
            alt,
            crate::buttons::Finish::new(
                if alt {
                    style.dark_palette.dark
                } else {
                    style.light_palette.light
                },
                alt,
                true,
            ),
        )?;
        let alternate = dir.path().join("alternate");
        fs::rename(other.path(), &alternate)?;
        let paths = |dark: bool| {
            std::env::join_paths(
                std::iter::once(if dark == style.dark {
                    dir.path().to_owned()
                } else {
                    alternate.clone()
                })
                .chain(gio::glib::system_data_dirs()),
            )
        };
        self.button_env = Some([
            ("LaterStepButtons".into(), paths(false)?),
            ("LaterStepButtons:dark".into(), paths(true)?),
        ]);
        Ok(Some(dir))
    }

    pub fn scale_for(&self, name: &str, auto: f64) -> f64 {
        self.scales
            .get(name)
            .copied()
            .or(self.scale)
            .unwrap_or_else(|| display_scale(auto.clamp(1., 3.)).unwrap_or(1.))
    }

    fn load(dir: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        let config = read(&dir.join("appearance.ini"))?;
        let value = |key: &str, default: &str| -> Result<String, String> {
            let val = config
                .string("Appearance", key)
                .map(|v| v.to_string())
                .unwrap_or_else(|_| default.into());
            if val.is_empty()
                || val.len() > 100
                || !val
                    .chars()
                    .all(|c| c.is_alphanumeric() || " ._-".contains(c))
                || val.starts_with('.')
            {
                return Err(format!("Invalid appearance setting: {key}"));
            }
            Ok(val)
        };
        let scale = std::env::var("LATERSTEP_SCALE").ok().or_else(|| {
            config
                .string("Display", "Scale")
                .ok()
                .map(|s| s.to_string())
        });
        let scale = match scale.as_deref() {
            None | Some("auto") => None,
            Some(s) => Some(display_scale(s.parse()?)?),
        };
        let mut scales = std::collections::HashMap::new();
        if config.has_group("Scales") {
            for name in config.keys("Scales")?.iter() {
                scales.insert(
                    name.to_string(),
                    display_scale(config.double("Scales", name)?)?,
                );
            }
        }
        if let Ok(values) = std::env::var("LATERSTEP_SCALES") {
            for pair in values.split(',') {
                let (name, v) = pair.split_once('=').ok_or("Expected output=scale")?;
                scales.insert(name.trim().to_string(), display_scale(v.trim().parse()?)?);
            }
        }
        let design = crate::design::Design::load(&config)?;
        let style = &design.style;
        let dark = style.dark;
        let base = style.theme.clone();
        let font = &style.font;
        let size = style.size;
        let icons = style.icons.clone();
        let cursor = style.cursor.clone();
        let pixels = style.pixels;
        let theme = if dark {
            format!("{base}-dark")
        } else {
            base.clone()
        };
        let gtk_theme = if dark { format!("{base}:dark") } else { base };
        let private = value("PrivateProfile", "false")?.parse::<bool>()?;
        let mut env = vec![
            ("GTK_THEME", OsString::from(&gtk_theme)),
            ("QT_QPA_PLATFORMTHEME", "gtk3".into()),
            ("XCURSOR_THEME", cursor.clone().into()),
            ("XCURSOR_SIZE", pixels.to_string().into()),
            ("GDK_BACKEND", "wayland".into()),
            ("QT_QPA_PLATFORM", "wayland".into()),
            ("GSK_RENDERER", "cairo".into()),
        ];
        if crate::resume::login() {
            // GTK 3 on Wayland reads the session's text factor through the
            // Settings portal when portal integration is enabled.
            env.push(("GTK_USE_PORTAL", "1".into()));
        }
        let method = config.string("Input", "Method").ok();
        let method = method.as_deref().unwrap_or("auto");
        let mozc = method == "mozc"
            || (method == "auto"
                && std::env::var("LATERSTEP_SESSION").as_deref() == Ok("1")
                && Path::new("/usr/bin/ibus-daemon").exists()
                && Path::new("/usr/lib/ibus-mozc/ibus-engine-mozc").exists()
                && Path::new("/usr/bin/dbus-run-session").exists());
        match if mozc { "ibus" } else { method } {
            "auto" => {}
            "ibus" => env.extend([
                ("GTK_IM_MODULE", "ibus".into()),
                ("QT_IM_MODULE", "ibus".into()),
                ("QT_IM_MODULES", "ibus".into()),
            ]),
            _ => return Err("Input.Method must be auto, ibus or mozc".into()),
        }
        if mozc && Path::new("/usr/libexec/ibus-x11").exists() {
            env.push(("XMODIFIERS", "@im=ibus".into()));
        }
        if private {
            let profile = dir.join("client-config");
            let desc = format!("{font} {size}");
            for version in ["gtk-3.0", "gtk-4.0"] {
                let folder = profile.join(version);
                fs::create_dir_all(&folder)?;
                let path = folder.join("settings.ini");
                let gtk = read(&path)?;
                for (key, v) in [
                    ("gtk-theme-name", &theme),
                    ("gtk-icon-theme-name", &icons),
                    ("gtk-font-name", &desc),
                    ("gtk-cursor-theme-name", &cursor),
                ] {
                    gtk.set_string("Settings", key, v);
                }
                gtk.set_integer("Settings", "gtk-cursor-theme-size", pixels);
                gtk.set_boolean("Settings", "gtk-application-prefer-dark-theme", dark);
                save_if_changed(&gtk, &path)?;
            }
            let settings = profile.join("glib-2.0/settings");
            fs::create_dir_all(&settings)?;
            let path = settings.join("keyfile");
            let file = read(&path)?;
            let group = "org/gnome/desktop/interface";
            for (key, v) in [
                ("font-name", desc.as_str()),
                ("icon-theme", &icons),
                ("cursor-theme", &cursor),
                ("gtk-theme", &theme),
                (
                    "color-scheme",
                    if dark { "prefer-dark" } else { "prefer-light" },
                ),
            ] {
                file.set_string(group, key, &format!("'{v}'"));
            }
            file.set_integer(group, "cursor-size", pixels);
            save_if_changed(&file, &path)?;
            env.push(("XDG_CONFIG_HOME", profile.into_os_string()));
            env.push(("GSETTINGS_BACKEND", "keyfile".into()));
        }
        let mut dock = crate::preferences::Settings::parse(
            config
                .string("Display", "Panels")
                .as_deref()
                .unwrap_or("overlap"),
            config
                .string("Display", "Reveal")
                .as_deref()
                .unwrap_or("pressure"),
            config
                .string("Display", "AlwaysVisible")
                .as_deref()
                .unwrap_or("none"),
        )?;
        if config.has_group("Display") && config.has_key("Display", "DesktopCorner")? {
            dock.corner = config.boolean("Display", "DesktopCorner")?;
        }
        if config.has_group("Display") && config.has_key("Display", "GroupMinimized")? {
            dock.group_minimized = config.boolean("Display", "GroupMinimized")?;
        }
        if let Ok(value) = config.string("Display", "RemovableMedia") {
            dock.media = crate::preferences::media_position(&value).unwrap_or("end");
        }
        dock.classic_menu = config
            .string("Appearance", "MenuStyle")
            .is_ok_and(|v| v == "classic");
        if let Ok(value) = config.string("Display", "Placement") {
            dock.layout = crate::placement::Layout::parse(&value).unwrap_or_default();
        }
        let effect = |key: &str| -> Result<bool, gio::glib::Error> {
            if config.has_group("Effects") && config.has_key("Effects", key)? {
                config.boolean("Effects", key)
            } else {
                Ok(false)
            }
        };
        Ok(Self {
            desktop: crate::desktop::Desktop::load(&config),
            natural_scroll: if config.has_group("Input")
                && config.has_key("Input", "NaturalScroll")?
            {
                config.boolean("Input", "NaturalScroll")?
            } else {
                false
            },
            autostart: if config.has_group("Session") && config.has_key("Session", "Autostart")? {
                match config.string("Session", "Autostart")?.as_str() {
                    "user" => Autostart::User,
                    _ if config.boolean("Session", "Autostart")? => Autostart::All,
                    _ => Autostart::Disabled,
                }
            } else {
                Autostart::User
            },
            mozc,
            status: crate::shell::status::Settings::load(&config, mozc)?,
            blur: effect("MenuBlur")?,
            transparency: effect("MenuTransparency")?,
            dock,
            outputs: match std::env::var("LATERSTEP_OUTPUTS").ok().or_else(|| {
                config
                    .string("Display", "Outputs")
                    .ok()
                    .map(|s| s.to_string())
            }) {
                None => 1,
                Some(s) => s
                    .parse::<usize>()
                    .ok()
                    .filter(|n| (1..=4).contains(n))
                    .ok_or("Outputs must be 1 to 4")?,
            },
            scale,
            scales,
            alternate_theme: if dark {
                style.theme.clone().into()
            } else {
                format!("{}:dark", style.theme).into()
            },
            design,
            icons,
            #[cfg(feature = "kms")]
            cursor_size: pixels,
            #[cfg(feature = "kms")]
            cursor_theme: cursor,
            env,
            button_env: None,
        })
    }
    pub fn vars(&self) -> impl Iterator<Item = (&'static str, &OsString)> {
        self.launch_vars(false)
    }
    pub fn launch_vars(&self, sandboxed: bool) -> impl Iterator<Item = (&'static str, &OsString)> {
        let dark = is_dark();
        let overlay = self
            .button_env
            .as_ref()
            .filter(|_| !sandboxed)
            .map(|options| &options[usize::from(dark)]);
        self.env
            .iter()
            .map(move |(k, v)| {
                (
                    *k,
                    match (*k, overlay) {
                        ("GTK_THEME", Some((theme, _))) => theme,
                        ("GTK_THEME", None) if dark != self.design.style.dark => {
                            &self.alternate_theme
                        }
                        _ => v,
                    },
                )
            })
            .chain(overlay.map(|(_, dirs)| ("XDG_DATA_DIRS", dirs)))
            .chain(IBUS_FILE.get().map(|v| ("IBUS_ADDRESS_FILE", v)))
            .chain(IBUS_ADDRESS.get().map(|v| ("IBUS_ADDRESS", v)))
    }
}
#[test]
fn isolated_and_preserves_other_keys() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    Appearance::load(dir).unwrap();
    assert!(!dir.join("client-config").exists());
    let file = dir.join("appearance.ini");
    fs::write(
        &file,
        "[Appearance]\nMode=light\nPrivateProfile=true\nFontSize=12\n",
    )
    .unwrap();
    let extra = dir.join("client-config/gtk-4.0");
    fs::create_dir_all(&extra).unwrap();
    fs::write(
        extra.join("settings.ini"),
        "[Settings]\ngtk-enable-animations=false\n",
    )
    .unwrap();
    let a = Appearance::load(dir).unwrap();
    assert_eq!(a.design.style.size, 12);
    for v in ["gtk-3.0", "gtk-4.0"] {
        let f = read(&dir.join("client-config").join(v).join("settings.ini")).unwrap();
        assert_eq!(f.string("Settings", "gtk-font-name").unwrap(), "Sans 12");
        assert!(!f
            .boolean("Settings", "gtk-application-prefer-dark-theme")
            .unwrap());
        if v == "gtk-4.0" {
            assert!(!f.boolean("Settings", "gtk-enable-animations").unwrap())
        }
    }
    fs::write(&file, "[Appearance]\nIcons=../bad").unwrap();
    assert!(Appearance::load(dir).is_err());
}

#[test]
fn output_specific_scale() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("appearance.ini");
    fs::write(&file, "[Scales]\nTest-A=1.25\nTest-B=1.5\n").unwrap();
    let settings = Appearance::load(dir.path()).unwrap();
    assert_eq!(settings.scale_for("Test-A", 1.), 1.25);
    assert_eq!(settings.scale_for("Test-B", 1.), 1.5);
    fs::write(file, "[Scales]\nTest-A=0.75\n").unwrap();
    assert!(Appearance::load(dir.path()).is_err());
}

#[test]
fn panel_preferences() {
    use crate::edge::Mode;
    let dir = tempfile::tempdir().unwrap();
    let load = || Appearance::load(dir.path());
    let config = load().unwrap();
    assert_eq!(config.dock.panels, Mode::Overlap);
    assert!(!config.dock.dwell);
    for (key, mode) in [
        ("always", Mode::Always),
        ("auto", Mode::Auto),
        ("maximized", Mode::Maximized),
    ] {
        fs::write(
            dir.path().join("appearance.ini"),
            format!("[Display]\nPanels={key}\nReveal=dwell\n"),
        )
        .unwrap();
        let config = load().unwrap();
        assert_eq!(config.dock.panels, mode);
        assert!(config.dock.dwell);
    }
    for setting in ["Panels=bad", "Reveal=bad"] {
        fs::write(
            dir.path().join("appearance.ini"),
            format!("[Display]\n{setting}\n"),
        )
        .unwrap();
        assert!(load().is_err());
    }
}

#[test]
fn startup_scope() {
    let dir = tempfile::tempdir().unwrap();
    let load = || Appearance::load(dir.path()).unwrap().autostart;
    assert_eq!(load(), Autostart::User);
    for (value, scope) in [
        ("user", Autostart::User),
        ("true", Autostart::All),
        ("false", Autostart::Disabled),
    ] {
        fs::write(
            dir.path().join("appearance.ini"),
            format!("[Session]\nAutostart={value}\n"),
        )
        .unwrap();
        assert_eq!(load(), scope);
    }
}

#[test]
fn independent_panel_settings() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("appearance.ini");
    for (keys, expected) in [
        ("Panels=always", crate::edge::Panels::ALL),
        (
            "Panels=auto\nAlwaysVisible=dock, running",
            crate::edge::Panels {
                dock: true,
                clip: false,
                running: true,
            },
        ),
        (
            "AlwaysVisible=clip",
            crate::edge::Panels {
                dock: false,
                clip: true,
                running: false,
            },
        ),
        ("AlwaysVisible=none", Default::default()),
    ] {
        fs::write(&path, format!("[Display]\n{keys}\n")).unwrap();
        assert_eq!(Appearance::load(dir.path()).unwrap().dock.always, expected);
    }
    fs::write(&path, "[Display]\nAlwaysVisible=other\n").unwrap();
    assert!(Appearance::load(dir.path()).is_err());
}

#[test]
fn button_theme_is_private_to_supported_launches() {
    let dir = tempfile::tempdir().unwrap();
    let mut settings = Appearance::load(dir.path()).unwrap();
    assert!(settings.button_theme().unwrap().is_none());
    settings.design.style.theme = "Default".into();
    settings.desktop.buttons = crate::buttons::Style::Color;
    let original = settings.vars().collect::<Vec<_>>();
    let original = original
        .into_iter()
        .map(|(k, v)| (k, v.clone()))
        .collect::<Vec<_>>();
    let theme = settings.button_theme().unwrap().unwrap();
    assert!(settings
        .launch_vars(true)
        .map(|(k, v)| (k, v.clone()))
        .eq(original));
    let vars = settings.vars().collect::<std::collections::HashMap<_, _>>();
    assert_eq!(vars["GTK_THEME"], "LaterStepButtons:dark");
    let mut paths = std::env::split_paths(vars["XDG_DATA_DIRS"]);
    assert_eq!(paths.next().unwrap(), theme.path());
    assert!(paths.eq(gio::glib::system_data_dirs()));
}

#[test]
fn grouping_and_classic_menu_are_opt_in() {
    let dir = tempfile::tempdir().unwrap();
    let mut dock = Appearance::load(dir.path()).unwrap().dock;
    assert!(!dock.group_minimized && !dock.classic_menu);
    for enabled in [true, false] {
        dock.group_minimized = enabled;
        dock.classic_menu = !enabled;
        dock.save(&dir.path().join("appearance.ini"), None, None)
            .unwrap();
        let loaded = Appearance::load(dir.path()).unwrap().dock;
        assert_eq!(loaded.group_minimized, enabled);
        assert_eq!(loaded.classic_menu, !enabled);
    }
}

#[test]
fn removable_media_layout_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("appearance.ini");
    let mut settings = Appearance::load(dir.path()).unwrap().dock;
    assert_eq!(settings.media, "end");
    for value in ["start", "tl", "tr", "bl", "br", "off", "end"] {
        settings.media = value;
        settings.save(&path, None, None).unwrap();
        assert_eq!(Appearance::load(dir.path()).unwrap().dock, settings);
    }
    fs::write(&path, "[Display]\nRemovableMedia=unknown\n").unwrap();
    assert_eq!(Appearance::load(dir.path()).unwrap().dock.media, "end");
}
