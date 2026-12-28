use crate::workspace::COUNT;
use gio::prelude::*;
use std::{
    io::{self, Write},
    path::Path,
};

pub const GLOBAL: usize = COUNT;
pub const CENTER: &str = "org.laterstep.ControlCenter";
pub const EDITOR: &str = "org.gnome.TextEditor";
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Pins(pub [Vec<String>; COUNT + 1], [Vec<Cell>; COUNT + 1]);

/// Rows follow the edge, columns grow into the screen. Clip reserves (0, 0).
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub struct Cell {
    pub col: usize,
    pub row: usize,
}
impl Cell {
    pub fn new(col: usize, row: usize) -> Self {
        Self { col, row }
    }
}

pub fn valid(id: &str) -> bool {
    !id.is_empty()
        && id.len() < 240
        && !id.starts_with('.')
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-+".contains(&b))
}
pub fn desktop(id: &str) -> Option<gio::DesktopAppInfo> {
    if !valid(id) {
        return None;
    }
    // The menu has already removed one extension. A literal ".desktop"
    // can still be part of the ID. Also accept legacy pins with a full filename.
    gio::DesktopAppInfo::new(&format!("{id}.desktop")).or_else(|| {
        id.strip_suffix(".desktop")?;
        gio::DesktopAppInfo::new(id)
    })
}
pub fn path() -> std::path::PathBuf {
    #[cfg(feature = "smoke-test")]
    {
        static TEST_DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
        TEST_DIR
            .get_or_init(|| {
                gio::glib::user_config_dir().join(format!("laterstep-test-{}", std::process::id()))
            })
            .join("pins")
    }
    #[cfg(not(feature = "smoke-test"))]
    gio::glib::user_config_dir().join("laterstep/pins")
}
impl Pins {
    pub fn load(path: &Path) -> io::Result<Self> {
        let mut pins = Self::default();
        let mut saved = std::collections::HashMap::new();
        match std::fs::read_to_string(path) {
            Ok(data) => {
                for line in data.lines() {
                    let Some((scope, id)) = line.split_once(' ') else {
                        continue;
                    };
                    let grid = if scope == "@dock" {
                        Some(GLOBAL)
                    } else {
                        scope
                            .strip_prefix("@clip")
                            .and_then(|n| n.parse::<usize>().ok())
                            .filter(|&n| n < COUNT)
                    };
                    if let Some(n) = grid {
                        let mut fields = id.split_whitespace();
                        if let (Some(id), Some(col), Some(row), None) = (
                            fields.next(),
                            fields.next().and_then(|v| v.parse::<usize>().ok()),
                            fields.next().and_then(|v| v.parse::<usize>().ok()),
                            fields.next(),
                        ) {
                            if valid(id) && col < 65536 && row < 65536 {
                                saved.insert((n, id.to_owned()), Cell::new(col, row));
                            }
                        }
                        continue;
                    }
                    // Legacy files reserve numeric scope 4 for the shared Dock.
                    let slot = match scope {
                        "4" => Some(GLOBAL),
                        s if s.starts_with("clip") => s[4..]
                            .parse::<usize>()
                            .ok()
                            .filter(|&n| (4..COUNT).contains(&n)),
                        s => s.parse::<usize>().ok().filter(|&n| n < 4),
                    };
                    let Some(list) = slot.and_then(|n| pins.0.get_mut(n)) else {
                        continue;
                    };
                    if valid(id) && !list.iter().any(|s| s == id) {
                        list.push(id.into())
                    }
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => pins.0[GLOBAL].push(CENTER.into()),
            Err(e) => return Err(e),
        }
        // Reserve valid saved cells first, then import legacy or malformed entries.
        for n in 0..=GLOBAL {
            let mut used = std::collections::HashSet::new();
            if n != GLOBAL {
                used.insert(Cell::default());
            }
            let slots: Vec<_> = pins.0[n]
                .iter()
                .map(|id| {
                    saved
                        .get(&(n, id.clone()))
                        .copied()
                        .filter(|c| used.insert(*c))
                })
                .collect();
            let mut row = 0;
            for cell in slots {
                pins.1[n].push(cell.unwrap_or_else(|| {
                    while used.contains(&Cell::new(0, row)) {
                        row += 1;
                    }
                    row += 1;
                    Cell::new(0, row - 1)
                }));
            }
        }
        Ok(pins)
    }
    pub fn cells(&self, scope: usize) -> &[Cell] {
        &self.1[scope]
    }
    pub fn place(&mut self, path: &Path, scope: usize, id: &str, cell: Cell) -> io::Result<()> {
        self.place_from(path, scope, id, cell, None)
    }
    pub fn transfer(
        &mut self,
        path: &Path,
        source: usize,
        scope: usize,
        id: &str,
        cell: Option<Cell>,
    ) -> io::Result<()> {
        if scope > GLOBAL
            || source > GLOBAL
            || source == scope
            || self.0[scope].iter().any(|s| s == id)
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let cell = cell.unwrap_or_else(|| self.first_free(scope));
        self.place_from(path, scope, id, cell, Some(source))
    }
    fn first_free(&self, scope: usize) -> Cell {
        let used: std::collections::HashSet<_> = self.1[scope].iter().copied().collect();
        (usize::from(scope != GLOBAL)..)
            .map(|row| Cell::new(0, row))
            .find(|c| !used.contains(c))
            .unwrap()
    }
    fn place_from(
        &mut self,
        path: &Path,
        scope: usize,
        id: &str,
        cell: Cell,
        source: Option<usize>,
    ) -> io::Result<()> {
        if !valid(id)
            || scope > GLOBAL
            || (scope != GLOBAL && cell == Cell::default())
            || self.1[scope].contains(&cell)
            || cell.col >= 65536
            || cell.row >= 65536
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut updated = self.0.clone();
        let mut cells = self.1.clone();
        if let Some(n) = source {
            let i = updated[n]
                .iter()
                .position(|s| s == id)
                .ok_or(io::ErrorKind::NotFound)?;
            updated[n].remove(i);
            cells[n].remove(i);
        }
        if let Some(i) = updated[scope].iter().position(|s| s == id) {
            cells[scope][i] = cell;
        } else {
            updated[scope].push(id.into());
            cells[scope].push(cell);
        }
        self.save(path, updated, cells)
    }
    pub fn toggle(&mut self, path: &Path, scope: usize, id: &str) -> io::Result<()> {
        if !valid(id) || scope > GLOBAL {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut updated = self.0.clone();
        let mut cells = self.1.clone();
        let list = &mut updated[scope];
        if let Some(i) = list.iter().position(|s| s == id) {
            list.remove(i);
            cells[scope].remove(i);
        } else {
            cells[scope].push(self.first_free(scope));
            list.push(id.to_owned())
        }
        self.save(path, updated, cells)
    }
    pub fn exchange(
        &mut self,
        path: &Path,
        from: (usize, usize),
        to: (usize, usize),
    ) -> io::Result<()> {
        let (a, i) = from;
        let (b, j) = to;
        let id = self
            .0
            .get(a)
            .and_then(|v| v.get(i))
            .ok_or(io::ErrorKind::InvalidInput)?;
        let other = self
            .0
            .get(b)
            .and_then(|v| v.get(j))
            .ok_or(io::ErrorKind::InvalidInput)?;
        if from == to {
            return Ok(());
        }
        if a != b && (self.0[b].contains(id) || self.0[a].contains(other)) {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        let mut updated = self.0.clone();
        updated[a][i] = other.clone();
        updated[b][j] = id.clone();
        self.save(path, updated, self.1.clone())
    }

    pub fn restore_layout(&mut self, path: &Path, previous: &Self) -> io::Result<()> {
        if Self::load(path)? != *self {
            return Err(io::ErrorKind::InvalidData.into());
        }
        self.save(path, previous.0.clone(), previous.1.clone())
    }

    fn save(
        &mut self,
        path: &Path,
        updated: [Vec<String>; COUNT + 1],
        cells: [Vec<Cell>; COUNT + 1],
    ) -> io::Result<()> {
        let dir = path.parent().unwrap();
        std::fs::create_dir_all(dir)?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        for (n, ids) in updated.iter().enumerate() {
            for id in ids {
                if n == GLOBAL {
                    writeln!(file, "4 {id}")?
                } else if n >= 4 {
                    writeln!(file, "clip{n} {id}")?
                } else {
                    writeln!(file, "{n} {id}")?
                }
            }
        }
        for (n, grid) in cells.iter().enumerate() {
            let tag = if n == GLOBAL {
                "@dock".to_string()
            } else {
                format!("@clip{n}")
            };
            for (id, c) in updated[n].iter().zip(grid) {
                writeln!(file, "{tag} {id} {} {}", c.col, c.row)?;
            }
        }
        file.persist(path)?;
        self.1 = cells;
        self.0 = updated;
        Ok(())
    }
}
// Resolve aliases only on explicit pin/launch, never on every paint.
pub fn resolve(id: &str) -> Option<gio::DesktopAppInfo> {
    if !valid(id) {
        return None;
    }
    if let Some(app) = desktop(id) {
        return Some(app);
    }
    let stem = id.strip_suffix(".desktop").unwrap_or(id);
    let mut matches = gio::AppInfo::all()
        .into_iter()
        .filter_map(|app| app.downcast::<gio::DesktopAppInfo>().ok())
        .filter(|app| {
            app.id().is_some_and(|s| {
                s.eq_ignore_ascii_case(id)
                    || s.strip_suffix(".desktop")
                        .is_some_and(|name| name.eq_ignore_ascii_case(id))
            }) || app
                .startup_wm_class()
                .is_some_and(|s| s.eq_ignore_ascii_case(stem))
                || app
                    .string("Exec")
                    .and_then(|s| gio::glib::shell_parse_argv(s.as_str()).ok())
                    .is_some_and(|args| {
                        args.first()
                            .and_then(|exe| Path::new(exe).file_name())
                            .and_then(|s| s.to_str())
                            .is_some_and(|s| s.eq_ignore_ascii_case(stem))
                    })
        });
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}
pub fn canonical(id: String) -> String {
    resolve(&id)
        .and_then(|a| a.id())
        .and_then(|s| s.strip_suffix(".desktop").map(str::to_owned))
        .unwrap_or(id)
}

// Look up the launcher once per click. Never use a window title to identify an app.
pub fn window_matcher(pin: &str) -> impl Fn(&str) -> bool + '_ {
    let entry = desktop(pin);
    let class = entry.as_ref().and_then(|app| app.startup_wm_class());
    let executable = entry.as_ref().map(|app| app.executable());
    move |id| {
        if id.is_empty() {
            return false;
        }
        pin.eq_ignore_ascii_case(id)
            || entry
                .as_ref()
                .and_then(|app| app.id())
                .is_some_and(|name| name.eq_ignore_ascii_case(id))
            || class
                .as_ref()
                .is_some_and(|name| name.eq_ignore_ascii_case(id))
            || (executable
                .as_ref()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
                .is_some_and(|name| name.eq_ignore_ascii_case(id))
                && canonical(id.to_string()).eq_ignore_ascii_case(pin))
    }
}

// A session bus activation can open on the host display. Prefer the desktop
// entry's own Exec through GIO when available, leaving the file unchanged.
fn nested_entry(app: gio::DesktopAppInfo) -> gio::DesktopAppInfo {
    if !app.boolean("DBusActivatable") || app.string("Exec").is_none() {
        return app;
    }
    let key = gio::glib::KeyFile::new();
    if let Some(path) = app.filename() {
        if key
            .load_from_file(path, gio::glib::KeyFileFlags::NONE)
            .is_ok()
        {
            key.set_boolean("Desktop Entry", "DBusActivatable", false);
            return gio::DesktopAppInfo::from_keyfile(&key).unwrap_or(app);
        }
    }
    app
}

#[cfg(feature = "smoke-test")]
pub fn launch(id: &str, socket: &std::ffi::OsStr, display: Option<&crate::x11::Endpoint>) {
    let _ = try_launch(id, socket, display);
}

pub fn try_launch(
    id: &str,
    socket: &std::ffi::OsStr,
    display: Option<&crate::x11::Endpoint>,
) -> bool {
    resolve(id).is_some_and(|app| launch_entry(id, app, socket, display, false))
}

pub fn new_window(id: &str, socket: &std::ffi::OsStr, display: Option<&crate::x11::Endpoint>) {
    if let Some(app) = resolve(id) {
        launch_entry(id, app, socket, display, true);
    } else {
        eprintln!("No desktop entry for {id}");
    }
}

// A D-Bus success does not necessarily reach LaterStep's idle timer.
fn firefox_idle(context: &gio::AppLaunchContext, snap: Option<&str>) {
    if snap == Some("firefox")
        && !context
            .environment()
            .iter()
            .any(|v| v.as_encoded_bytes().starts_with(b"MOZ_WAKE_LOCK_TYPE="))
    {
        context.setenv("MOZ_WAKE_LOCK_TYPE", "WaylandIdleInhibit");
    }
}

#[test]
fn firefox_idle_only_for_snap_without_override() {
    let ctx = gio::AppLaunchContext::new();
    let key = "MOZ_WAKE_LOCK_TYPE";
    ctx.unsetenv(key);
    let before = ctx.environment();
    firefox_idle(&ctx, None);
    firefox_idle(&ctx, Some("other"));
    assert_eq!(ctx.environment(), before);
    firefox_idle(&ctx, Some("firefox"));
    assert!(ctx
        .environment()
        .contains(&"MOZ_WAKE_LOCK_TYPE=WaylandIdleInhibit".into()));
    ctx.setenv(key, "FreeDesktopPortal");
    firefox_idle(&ctx, Some("firefox"));
    assert!(ctx
        .environment()
        .contains(&"MOZ_WAKE_LOCK_TYPE=FreeDesktopPortal".into()));
}

fn launch_entry(
    id: &str,
    app: gio::DesktopAppInfo,
    socket: &std::ffi::OsStr,
    display: Option<&crate::x11::Endpoint>,
    new_window: bool,
) -> bool {
    let app = nested_entry(app);
    let context = gio::AppLaunchContext::new();
    context.unsetenv("WAYLAND_SOCKET");
    context.unsetenv("XDG_ACTIVATION_TOKEN");
    context.setenv("XDG_SESSION_TYPE", "wayland");
    context.setenv("MOZ_ENABLE_WAYLAND", "1");
    firefox_idle(&context, app.string("X-SnapInstanceName").as_deref());
    context.setenv("WAYLAND_DISPLAY", socket);
    let sandboxed = app.has_key("X-Flatpak") || app.has_key("X-SnapInstanceName");
    let key = id.strip_suffix(".desktop").unwrap_or(id);
    let native = crate::appearance::desktop().frames.mode(key) == crate::headerbar::Mode::Csd;
    for (k, v) in crate::appearance::get().launch_vars(sandboxed || native) {
        context.setenv(k, v);
    }
    // The private host bus is normally outside the package sandbox. Let
    // the toolkit use Wayland input or its packaged fallback instead.
    if crate::appearance::get().mozc && sandboxed {
        for key in [
            "IBUS_ADDRESS",
            "IBUS_ADDRESS_FILE",
            "GTK_IM_MODULE",
            "QT_IM_MODULE",
            "QT_IM_MODULES",
        ] {
            context.unsetenv(key);
        }
    }
    context.unsetenv("DISPLAY");
    context.unsetenv("XAUTHORITY");
    if let Some(endpoint) = display {
        if let Some(auth) = &endpoint.auth {
            context.setenv("XAUTHORITY", auth);
        }
        context.setenv("DISPLAY", &endpoint.name);
        context.setenv("GDK_BACKEND", "wayland,x11");
        context.setenv("QT_QPA_PLATFORM", "wayland;xcb");
    }
    if native {
        context.unsetenv("GTK_THEME");
    }
    if !sandboxed {
        crate::headerbar::prepare(&context, key, &app);
    }
    if new_window {
        // Only explicit window actions, never a private window or a new tab.
        if let Some(action) = app
            .list_actions()
            .into_iter()
            .find(|s| s.eq_ignore_ascii_case("new-window") || s.eq_ignore_ascii_case("NewWindow"))
        {
            app.launch_action(&action, Some(&context));
            return true;
        }
    }
    if let Err(err) = app.launch(&[], Some(&context)) {
        eprintln!("{id}: {err}");
        return false;
    }
    true
}
#[test]
fn persistence() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cfg/pins");
    let mut pins = Pins::load(&path).unwrap();
    assert_eq!(pins.0[GLOBAL], [CENTER]);
    pins.toggle(&path, GLOBAL, CENTER).unwrap();
    assert_eq!(Pins::load(&path).unwrap(), Pins::default());
    for n in [0, 2, GLOBAL] {
        pins.toggle(&path, n, "app").unwrap();
    }
    pins.toggle(&path, 2, "app").unwrap();
    assert_eq!(pins.0[0], ["app"]);
    assert!(pins.0[2].is_empty());
    assert_eq!(Pins::load(&path).unwrap(), pins);
}
#[test]
fn invalid_ids() {
    for id in ["", "../foo", "foo\n1 bar", "/bin/sh", "a b"] {
        assert!(!valid(id))
    }
}

#[test]
fn move_and_reload() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pins");
    let mut pins = Pins::default();
    for id in ["a", "b", "c"] {
        pins.toggle(&path, GLOBAL, id).unwrap()
    }
    pins.exchange(&path, (GLOBAL, 0), (GLOBAL, 2)).unwrap();
    assert_eq!(pins.0[GLOBAL], ["c", "b", "a"]);
    assert_eq!(Pins::load(&path).unwrap(), pins);
    assert!(pins.exchange(&path, (GLOBAL, 0), (GLOBAL, 3)).is_err());
    assert!(pins.exchange(dir.path(), (GLOBAL, 2), (GLOBAL, 0)).is_err());
    assert_eq!(Pins::load(&path).unwrap(), pins);
}

// MATE installs an XDG entry on some systems. Also recognize a manual env
// wrapper without treating an arbitrary command argument as the executable.
fn auth_entry(app: &gio::DesktopAppInfo) -> bool {
    let Some(args) = app
        .commandline()
        .and_then(|line| gio::glib::shell_parse_argv(line).ok())
    else {
        return false;
    };
    let mut words = args.iter();
    let mut exe = words.next();
    if exe.and_then(|s| Path::new(s).file_name()) == Some("env".as_ref()) {
        exe = words.find(|word| !word.as_encoded_bytes().contains(&b'='));
    }
    exe.and_then(|s| Path::new(s).file_name())
        == Some("polkit-mate-authentication-agent-1".as_ref())
}

// User entries shadow system files even when hidden or no longer executable.
fn startup_entries(dirs: impl IntoIterator<Item = std::path::PathBuf>) -> Vec<gio::DesktopAppInfo> {
    let mut seen = std::collections::HashSet::new();
    let mut result = vec![];
    for root in dirs {
        let Ok(files) = std::fs::read_dir(root.join("autostart")) else {
            continue;
        };
        for file in files.flatten() {
            let path = file.path();
            if path.extension().is_none_or(|e| e != "desktop")
                || !seen.insert(file.file_name())
                || !path.is_file()
            {
                continue;
            }
            let Some(app) = gio::DesktopAppInfo::from_filename(&path) else {
                continue;
            };
            if app.is_hidden()
                || auth_entry(&app)
                || !app.shows_in(Some("LaterStep"))
                || (app.has_key("X-GNOME-Autostart-enabled")
                    && !app.boolean("X-GNOME-Autostart-enabled"))
                || app.has_key("AutostartCondition")
                || app.string("Exec").is_none()
            {
                continue;
            }
            result.push(app);
        }
    }
    result
}
// Shared launchers such as flatpak or env can represent unrelated programs.
fn startup_identity(app: &gio::DesktopAppInfo) -> std::ffi::OsString {
    let exe = app.executable();
    if matches!(
        exe.file_name().and_then(|s| s.to_str()),
        Some("env" | "flatpak" | "snap" | "sh" | "bash" | "python3" | "java")
    ) {
        return app.commandline().unwrap_or(exe).into_os_string();
    }
    gio::glib::find_program_in_path(&exe)
        .unwrap_or(exe)
        .into_os_string()
}
pub fn autostart(
    socket: std::ffi::OsString,
    display: Option<crate::x11::Endpoint>,
    restore: Vec<String>,
) {
    std::thread::spawn(move || {
        use crate::appearance::Autostart;
        let policy = crate::resume::Policy::load();
        let mut dirs = vec![];
        if policy.scope != Autostart::Disabled {
            dirs.push(gio::glib::user_config_dir());
        }
        if policy.scope == Autostart::All {
            dirs.extend(gio::glib::system_config_dirs());
        }
        let mut entries = startup_entries(dirs);
        entries.retain(|app| {
            app.filename()
                .and_then(|p| p.file_name()?.to_str().map(String::from))
                .is_some_and(|name| !policy.excluded.contains(&name))
        });
        crate::session::record(&format!("autostart=eligible count={}", entries.len()));
        let mut launched = std::collections::HashSet::new();
        for app in entries {
            launched.insert(startup_identity(&app));
            launch_entry("autostart", app, &socket, display.as_ref(), false);
        }
        if policy.scope != Autostart::Disabled {
            for id in crate::login_apps::enabled() {
                let Some(app) = crate::login_apps::installed(&id) else {
                    continue;
                };
                if !auth_entry(&app) && launched.insert(startup_identity(&app)) {
                    launch_entry(&id, app, &socket, display.as_ref(), false);
                }
            }
        }
        for id in restore {
            let Some(app) = resolve(&id) else { continue };
            if !app.is_hidden() && !auth_entry(&app) && launched.insert(startup_identity(&app)) {
                launch_entry(&id, app, &socket, display.as_ref(), false);
            }
        }
    });
}

#[test]
fn startup_precedence() {
    let temp = tempfile::tempdir().unwrap();
    let dirs = ["user", "system"].map(|s| temp.path().join(s));
    for d in &dirs {
        std::fs::create_dir_all(d.join("autostart")).unwrap();
    }
    for (dir, name, flags) in [
        (1, "masked", ""),
        (0, "masked", "Hidden=true"),
        (0, "foreign", "OnlyShowIn=GNOME;"),
        (1, "disabled", "X-GNOME-Autostart-enabled=false"),
        (0, "missing", "TryExec=/invalid/laterstep-missing"),
        (1, "visible", "OnlyShowIn=LaterStep;\nNoDisplay=true"),
    ] {
        std::fs::write(
            dirs[dir].join(format!("autostart/{name}.desktop")),
            format!(
                "[Desktop Entry]\nType=Application\nName={name}\nExec=/usr/bin/true\n{flags}\n"
            ),
        )
        .unwrap();
    }
    std::fs::write(
        dirs[0].join("autostart/agent.desktop"),
        "[Desktop Entry]\nType=Application\nName=Agent\nExec=/usr/bin/env GDK_BACKEND=wayland /usr/libexec/polkit-mate-authentication-agent-1\n",
    ).unwrap();
    let apps = startup_entries(dirs);
    assert_eq!(apps.len(), 1);
    assert_eq!(apps[0].name(), "visible");
}

#[test]
fn dock_layout_migrates_and_keeps_holes() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("pins");
    std::fs::write(&path, "4 first\n4 second\n0 clip\n").unwrap();
    let mut pins = Pins::load(&path).unwrap();
    assert_eq!(pins.cells(GLOBAL), [Cell::new(0, 0), Cell::new(0, 1)]);
    pins.place(&path, GLOBAL, "second", Cell::new(1, 0))
        .unwrap();
    pins.place(&path, GLOBAL, "third", Cell::new(2, 0)).unwrap();
    pins.place(&path, GLOBAL, "fourth", Cell::new(2, 1))
        .unwrap();
    pins.toggle(&path, GLOBAL, "second").unwrap();
    assert_eq!(
        pins.cells(GLOBAL),
        [Cell::new(0, 0), Cell::new(2, 0), Cell::new(2, 1)]
    );
    assert!(pins.place(&path, GLOBAL, "other", Cell::new(2, 0)).is_err());
    assert!(pins
        .place(&path.join("bad"), GLOBAL, "third", Cell::new(1, 0))
        .is_err());
    assert_eq!(Pins::load(&path).unwrap(), pins);
    assert_eq!(pins.0[0], ["clip"]);
}

#[test]
fn clip_grids_keep_workspace_holes_and_import_lists() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pins");
    std::fs::write(&path, "0 a\n0 b\n1 a\n@clip0 a 0 0\n@clip1 a 2 0\n").unwrap();
    let mut p = Pins::load(&path).unwrap();
    assert_eq!(p.cells(0), [Cell::new(0, 1), Cell::new(0, 2)]);
    assert!(p.place(&path, 0, "b", Cell::default()).is_err());
    p.place(&path, 0, "a", Cell::new(1, 0)).unwrap();
    p.place(&path, 0, "c", Cell::new(1, 1)).unwrap();
    p.toggle(&path, 0, "a").unwrap();
    assert_eq!(p.cells(0), [Cell::new(0, 2), Cell::new(1, 1)]);
    assert_eq!(p.cells(1), [Cell::new(2, 0)]);
    assert_eq!(Pins::load(&path).unwrap(), p);
}

#[test]
fn dock_and_extra_workspaces_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pins");
    std::fs::write(&path, "4 launcher\n@dock launcher 2 3\n").unwrap();
    let mut pins = Pins::load(&path).unwrap();
    pins.place(&path, 4, "notes", Cell::new(1, 2)).unwrap();
    assert_eq!(pins.0[GLOBAL], ["launcher"]);
    assert_eq!(pins.0[4], ["notes"]);
    assert_eq!(Pins::load(&path).unwrap(), pins);
}

#[test]
fn transfer_handles_duplicate_and_write_failure() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pins");
    std::fs::write(&path, "0 a\n0 b\n1 a\n").unwrap();
    let mut p = Pins::load(&path).unwrap();
    let slot = Cell::new(2, 1);
    assert!(p
        .transfer(&path.join("bad"), 0, GLOBAL, "a", Some(slot))
        .is_err());
    assert_eq!(Pins::load(&path).unwrap(), p);
    p.transfer(&path, 0, GLOBAL, "a", Some(slot)).unwrap();
    assert_eq!(p.0[0], ["b"]);
    assert_eq!(p.cells(0), [Cell::new(0, 2)]);
    assert_eq!(p.cells(GLOBAL), [slot]);
    assert!(p.transfer(&path, GLOBAL, 1, "a", None).is_err());
    assert_eq!(Pins::load(&path).unwrap(), p);
    p.transfer(&path, GLOBAL, 0, "a", None).unwrap();
    assert!(p.0[GLOBAL].is_empty());
    assert_eq!(p.0[0], ["b", "a"]);
    assert_eq!(p.0[1], ["a"]);
    assert_eq!(Pins::load(&path).unwrap(), p);
}

#[test]
fn exchange_preserves_gaps_and_rejects_stale_undo() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pins");
    let mut p = Pins::default();
    for scope in [GLOBAL, 1] {
        for (i, id) in ["a", "b", "c", "d"].iter().enumerate() {
            p.place(&path, scope, id, Cell::new(i, i + 1)).unwrap();
        }
        let before = p.clone();
        p.exchange(&path, (scope, 0), (scope, 3)).unwrap();
        assert_eq!(p.0[scope], ["d", "b", "c", "a"]);
        assert_eq!(p.cells(scope), before.cells(scope));
        assert_eq!(Pins::load(&path).unwrap(), p);
        p.restore_layout(&path, &before).unwrap();
        assert_eq!(p, before);
    }
    p.toggle(&path, GLOBAL, "e").unwrap();
    let original = p.clone();
    assert!(p.exchange(&path, (GLOBAL, 4), (1, 0)).is_err());
    assert_eq!(p, original);
    p.toggle(&path, GLOBAL, "a").unwrap();
    let before = p.clone();
    p.exchange(&path, (GLOBAL, 3), (1, 0)).unwrap();
    assert_eq!(p.0[GLOBAL], ["b", "c", "d", "a"]);
    assert_eq!(p.0[1], ["e", "b", "c", "d"]);
    assert_eq!(p.1, before.1);
    let mut outside = Pins::load(&path).unwrap();
    outside.toggle(&path, 0, "later").unwrap();
    assert!(p.restore_layout(&path, &before).is_err());
    assert_eq!(Pins::load(&path).unwrap(), outside);
}
