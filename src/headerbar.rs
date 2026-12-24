//! Only opt-in, direct launches of tested GTK clients receive a private layout.
use crate::appearance;
use gio::{glib::KeyFile, prelude::*};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};

const APPS: [(&str, &str); 3] = [
    ("org.gnome.Nautilus", "nautilus"),
    ("org.gnome.TextEditor", "gnome-text-editor"),
    ("org.gnome.Software", "gnome-software"),
];
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Auto,
    Ssd,
    Hybrid,
    Csd,
}
impl Mode {
    // SSD requires agreement from the client. A stored preference alone
    // must never draw over an unmodified client header bar.
    pub fn resolve(server: bool, claimed: bool) -> Self {
        if server {
            Self::Ssd
        } else if claimed {
            Self::Hybrid
        } else {
            Self::Csd
        }
    }
}
pub struct Rules([Mode; APPS.len()]);
impl Rules {
    pub fn read(file: &KeyFile) -> Self {
        Self(APPS.map(
            |(id, _)| match file.string("Desktop", &format!("Frame{id}")).as_deref() {
                Ok("hybrid") => Mode::Hybrid,
                Ok("csd") => Mode::Csd,

                _ => Mode::Auto,
            },
        ))
    }
    pub fn mode(&self, id: &str) -> Mode {
        APPS.iter()
            .position(|(app, _)| *app == id)
            .map_or(Mode::Auto, |i| self.0[i])
    }
}
static ROOT: OnceLock<PathBuf> = OnceLock::new();
pub fn init() -> Result<Option<tempfile::TempDir>, Box<dyn std::error::Error>> {
    let settings = appearance::get();
    let style = &settings.design.style;
    if !appearance::desktop().frames.0.contains(&Mode::Hybrid)
        || style.theme.to_lowercase().contains("highcontrast")
        || settings.vars().any(|(k, _)| k == "XDG_CONFIG_HOME")
        || std::env::var_os("GDK_DEBUG").is_some()
        || !Path::new("/proc/self/environ").exists()
    {
        return Ok(None);
    }
    let dir = tempfile::Builder::new()
        .prefix("laterstep-frame-")
        .tempdir()?;
    for dark in [true, false] {
        let theme = dir
            .path()
            .join(if dark { "dark" } else { "light" })
            .join("themes/LaterStepFrame/gtk-4.0");
        fs::create_dir_all(&theme)?;
        let file = if dark { "gtk-dark.css" } else { "gtk.css" };
        let mut css = crate::buttons::base_css(&theme, &style.theme, "4.0", file)?;
        css.push_str("\nwindow.csd {border-radius: 0; box-shadow: none;}\n");
        fs::write(theme.join(file), css)?;
    }
    ROOT.set(dir.path().to_owned())
        .map_err(|_| "frame already initialized")?;
    Ok(Some(dir))
}

fn conflicting_layout(path: &Path) -> bool {
    let key = KeyFile::new();
    path.exists()
        && (key
            .load_from_file(path, gio::glib::KeyFileFlags::NONE)
            .is_err()
            || key
                .has_key("Settings", "gtk-decoration-layout")
                .unwrap_or(false))
}

pub fn prepare(ctx: &gio::AppLaunchContext, id: &str, app: &gio::DesktopAppInfo) -> Option<()> {
    let root = ROOT.get()?;
    let (_, bin) = APPS.iter().find(|(key, _)| *key == id)?;
    if appearance::desktop().frames.mode(id) != Mode::Hybrid
        || app.boolean("DBusActivatable")
        || ![PathBuf::from(bin), Path::new("/usr/bin").join(bin)].contains(&app.executable())
    {
        return None;
    }
    if std::iter::once(gio::glib::user_config_dir())
        .chain(gio::glib::system_config_dirs())
        .any(|dir| conflicting_layout(&dir.join("gtk-4.0/settings.ini")))
    {
        return None;
    }
    let style = &appearance::get().design.style;
    let dark = appearance::is_dark();
    let theme = root.join(if dark { "dark" } else { "light" });
    let dirs =
        std::env::join_paths(std::iter::once(theme).chain(gio::glib::system_data_dirs())).ok()?;
    let launch = tempfile::Builder::new()
        .prefix("launch-")
        .tempdir_in(root)
        .ok()?;
    let config = std::env::join_paths(
        std::iter::once(launch.path().to_owned()).chain(gio::glib::system_config_dirs()),
    )
    .ok()?;
    let folder = launch.path().join("gtk-4.0");
    fs::create_dir(&folder).ok()?;
    // GTK 4.22 takes the layout from the Settings portal ahead of settings.ini.
    // Limit this override to this launch and provide the missing font settings.
    let file = KeyFile::new();
    file.set_string("Settings", "gtk-decoration-layout", ":");
    file.set_string(
        "Settings",
        "gtk-font-name",
        &format!("{} {}", style.font, style.size),
    );
    file.set_integer(
        "Settings",
        "gtk-xft-dpi",
        96 * 1024 * style.text_scale / 100,
    );
    file.set_string("Settings", "gtk-icon-theme-name", &style.icons);
    file.set_string("Settings", "gtk-cursor-theme-name", &style.cursor);
    file.set_integer("Settings", "gtk-cursor-theme-size", style.pixels);
    file.save_to_file(folder.join("settings.ini")).ok()?;
    ctx.setenv("LATERSTEP_FRAME", launch.keep());
    ctx.setenv("XDG_CONFIG_DIRS", config);
    ctx.setenv("GDK_DEBUG", "default-settings");
    ctx.setenv("GDK_BACKEND", "wayland");
    ctx.setenv("XDG_DATA_DIRS", dirs);
    ctx.setenv(
        "GTK_THEME",
        if dark {
            "LaterStepFrame:dark"
        } else {
            "LaterStepFrame"
        },
    );
    Some(())
}

// Claim a one-use launch directory. Remove the layout before a file manager
// can launch children, and remember the owner for subsequent windows.
pub fn matched(id: &str, pid: i32) -> bool {
    let Some(root) = ROOT.get() else { return false };
    let Some((_, bin)) = APPS.iter().find(|(key, _)| *key == id) else {
        return false;
    };
    if appearance::desktop().frames.mode(id) != Mode::Hybrid
        || fs::read_link(format!("/proc/{pid}/exe")).ok() != Some(Path::new("/usr/bin").join(bin))
    {
        return false;
    }
    let Ok(env) = fs::read(format!("/proc/{pid}/environ")) else {
        return false;
    };
    let Some(path) = env
        .split(|b| *b == 0)
        .find_map(|v| v.strip_prefix(b"LATERSTEP_FRAME="))
    else {
        return false;
    };
    let Ok(path) = std::str::from_utf8(path) else {
        return false;
    };
    let path = Path::new(path);
    if path.parent() != Some(root)
        || !path
            .file_name()
            .is_some_and(|n| n.as_encoded_bytes().starts_with(b"launch-"))
    {
        return false;
    }
    claim(path, pid)
}
fn claim(path: &Path, pid: i32) -> bool {
    let owner = path.join("owner");
    if let Ok(value) = fs::read_to_string(&owner) {
        return value == pid.to_string();
    }
    if fs::remove_file(path.join("gtk-4.0/settings.ini")).is_err() {
        return false;
    }
    let _ = fs::write(owner, pid.to_string());
    true
}

#[test]
fn no_child_layout() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("gtk-4.0");
    fs::create_dir(&dir).unwrap();
    let file = dir.join("settings.ini");
    fs::write(&file, "[Settings]\ngtk-decoration-layout=:\n").unwrap();
    assert!(conflicting_layout(&file));
    assert!(claim(tmp.path(), 12));
    assert!(!file.exists());
    assert!(claim(tmp.path(), 12));
    assert!(!claim(tmp.path(), 42));
}
#[test]
fn frame_rules() {
    assert_eq!(Mode::resolve(true, true), Mode::Ssd);
    assert_eq!(Mode::resolve(false, true), Mode::Hybrid);
    assert_eq!(Mode::resolve(false, false), Mode::Csd);
    let f = KeyFile::new();
    for (value, expected) in [
        ("auto", Mode::Auto),
        ("csd", Mode::Csd),
        ("hybrid", Mode::Hybrid),
        ("ssd", Mode::Auto),
        ("unknown", Mode::Auto),
    ] {
        f.set_string("Desktop", "Frameorg.gnome.Nautilus", value);
        let rules = Rules::read(&f);
        assert_eq!(rules.mode("org.gnome.Nautilus"), expected);
        assert_eq!(rules.mode("org.gnome.Ptyxis"), Mode::Auto);
    }
}
