use super::*;
use smithay::backend::input::KeyState;

#[derive(Default)]
pub struct Check {
    stage: u8,
    frame_snap: bool,
    pub frame_sample: u8,
    pub frame_us: Vec<u128>,
    press: Option<Pos>,
    origin: Option<Pos>,
    next: u32,
    repeated: bool,
    resize_start: Option<std::time::Instant>,
    expected: Option<Size<i32, Logical>>,
    paste_step: u8,
    checked_pin_bar: u8,
    display_rx: Option<std::sync::mpsc::Receiver<String>>,
    initial_outputs: String,
    ime_result: Option<std::sync::mpsc::Receiver<bool>>,
}

fn first_icon(app: &App) -> Pos {
    let screen = app.areas[0].size;
    let y = screen.h - 46;
    let x = (0..screen.w)
        .find(|&x| matches!(app.control((x, y).into()), Some(shell::Control::Raise(..))))
        .unwrap();
    assert_eq!(x, 0);
    (x + 34, y).into()
}

fn check_settings_bar(app: &mut App, id: &str) {
    use shell::Control;
    let v = &app.views[0];
    assert_eq!(v.app_id(), id);
    assert!(v.settings_bar && v.can_shade());
    let r = v.rect();
    let mid = r.loc + Pos::from((r.size.w / 2, -shell::H / 2));
    let buttons = [
        Control::Close(0),
        Control::Maximize(0),
        Control::Minimize(0),
    ];
    assert_eq!(app.control(mid), Some(Control::Move(0)));
    for (i, action) in buttons.into_iter().enumerate() {
        let offset = shell::H * i as i32 + shell::H / 2;
        let x = if appearance::desktop().left {
            offset
        } else {
            r.size.w - offset
        };
        let p = r.loc + Pos::from((x, -shell::H / 2));
        assert!(app.areas.iter().any(|a| a.contains(p)));
        assert_eq!(app.control(p), Some(action));
    }
    let surface = app.views[0].surface.clone();
    for folded in [true, false] {
        app.window_action(&surface, shell::WindowAction::Shade);
        assert_eq!(app.views[0].folded(), folded);
    }
    println!("PASS shared settings bar {id}, move, controls and shade");
}

impl Check {
    pub fn step(&mut self, app: &mut App, time: u32) -> bool {
        #[cfg(feature = "remote-session")]
        if let Ok(mode) = std::env::var("LATERSTEP_SLEEP_RDP_TEST") {
            if app.layout.is_empty() {
                return false;
            }
            crate::remote_session::check_sleep(app, &mode);
            return true;
        }
        if std::env::var_os("LATERSTEP_DRAWER_TEST").is_some() {
            return app.check_drawer(&mut self.stage, time);
        }
        if std::env::var_os("LATERSTEP_SOAK").is_some() {
            // Only in the test binary. Wait for a batch, then return before teardown.
            match self.stage {
                0 if !app.views.is_empty() => {
                    self.next = time + 1800;
                    self.stage = 1;
                }
                1 if time >= self.next => {
                    assert!(app.views.len() >= 2);
                    app.perform(workspace::Action::Cycle, time);
                    app.perform(workspace::Action::Switch(1), time);
                    assert_eq!(app.workspace, 1);
                    self.next = time + 500;
                    self.stage = 2;
                }
                2 if time >= self.next => {
                    app.perform(workspace::Action::Switch(0), time);
                    assert_eq!(app.workspace, 0);
                    assert!(!app.views.is_empty());
                    println!("soak-return windows={}", app.views.len());
                    self.stage = 3;
                }
                3 if app.views.is_empty() => self.stage = 0,
                _ => {}
            }
            return false;
        }
        if std::env::var("LATERSTEP_LAUNCHER_TEST").as_deref() == Ok("client") {
            return self.launcher_client(app, time);
        }
        if std::env::var_os("LATERSTEP_LAUNCHER_TEST").is_some() {
            return app.check_launcher(&mut self.stage, &mut self.next, time);
        }
        if let Ok(id) = std::env::var("LATERSTEP_FRAME_TEST") {
            if !self.repeated {
                pins::launch(&id, &app.shell.socket, None);
                self.repeated = true;
                self.next = time + 1200;
                return false;
            }
            if self.frame_snap {
                return self.snap_window(app, time);
            }
            if time < self.next {
                return false;
            }
            let Some(v) = app.views.first() else {
                return false;
            };
            if v.rect().size.w < 200 {
                return false;
            }
            let surface = v.surface.clone();
            let hybrid = std::env::var_os("LATERSTEP_EXPECT_FRAME").is_some();
            assert_eq!(v.app_id(), id);
            assert_eq!(v.hybrid_bar, hybrid);
            assert_eq!(v.decorated(), hybrid && !v.fullscreen());
            if self.frame_sample < 33 {
                self.frame_sample += 1;
                app.views[0].origin.x += if self.frame_sample % 2 == 1 { 8 } else { -8 };
                app.dirty = true;
                return false;
            }
            if self.frame_sample == 33 {
                self.frame_sample += 1;
                app.views[0].origin.x -= 8;
                self.frame_us.sort();
                let memory = std::fs::read_to_string("/proc/self/smaps_rollup").unwrap();
                let pss = memory
                    .lines()
                    .find(|line| line.starts_with("Pss:"))
                    .unwrap();
                println!(
                    "frame sample {id} hybrid={hybrid} draw_us={} {pss}",
                    self.frame_us[16]
                );
                return false;
            }
            let r = v.rect();
            println!("frame test {id} stage={} hybrid={hybrid} {r:?}", self.stage);
            match self.stage {
                0 => {
                    self.origin = Some(r.loc);
                    self.expected = Some(r.size);
                    app.fullscreen_window(&surface, true, None);
                }
                1 | 4 => {
                    assert_eq!(r, app.areas[0]);
                    app.fullscreen_window(&surface, false, None);
                }
                2 | 6 => {
                    assert_eq!(Some(r.loc), self.origin);
                    assert_eq!(Some(r.size), self.expected);
                    if self.stage == 6 {
                        println!("PASS {id} hybrid={hybrid} fullscreen, maximize and restore");
                        if !hybrid {
                            return true;
                        }
                        self.frame_snap = true;
                        self.stage = 0;
                        return false;
                    }
                    app.maximize_window(&surface, true);
                }
                3 | 5 => {
                    assert_eq!(
                        r,
                        window_state::work_area(
                            &app.areas,
                            0,
                            hybrid,
                            app.reservations(&app.areas)
                        )
                    );
                    if self.stage == 3 {
                        app.fullscreen_window(&surface, true, None);
                    } else {
                        app.maximize_window(&surface, false);
                    }
                }
                _ => unreachable!(),
            }
            self.stage += 1;
            self.next = time + 450;
            return false;
        }
        if std::env::var_os("LATERSTEP_REBOOT_TEST").is_some() {
            return false;
        }
        if std::env::var_os("LATERSTEP_SETTINGS_BAR_TEST").is_some() {
            return self.settings_bar(app, time);
        }
        if let Ok(mode) = std::env::var("LATERSTEP_EXTERNAL_TEST") {
            return self.check_picker(app, time, mode == "builtin");
        }
        if std::env::var_os("LATERSTEP_INSTRUMENT_TEST").is_some() {
            return self.instruments(app, time);
        }
        if std::env::var_os("LATERSTEP_PIN_EDIT_TEST").is_some() {
            use shell::Control;
            let n = pins::GLOBAL;
            let p = Pos::from((app.shell.size.w - 34, 34));
            let id = "example";
            if self.stage != self.checked_pin_bar
                && app.views.first().is_some_and(|v| v.rect().size.w > 100)
            {
                check_settings_bar(app, "org.laterstep.PinSettings");
                self.checked_pin_bar = self.stage;
            }
            let run = |app: &mut App, scope, index, action| {
                app.activate(Control::PinMenu(scope, index), p, time);
                app.activate(action, p, time);
            };
            match self.stage {
                0 => {
                    for scope in [0, n] {
                        app.shell.pins.toggle(&pins::path(), scope, id).unwrap();
                    }
                    run(app, 0, 0, Control::EditPin);
                }
                1 | 2 => {
                    let scope = if self.stage == 1 { 0 } else { n };
                    if app.options.image(scope, id).is_none() || !app.views.is_empty() {
                        return false;
                    }
                    assert_eq!(self.checked_pin_bar, self.stage);
                    let opt = app.options.get(scope, id);
                    assert_eq!(opt.command, "/bin/true");
                    assert_eq!(opt.destination, 2);
                    if self.stage == 1 {
                        assert_eq!(app.options.get(n, id), Default::default());
                        run(app, n, 1, Control::EditPin);
                    } else {
                        app.activate(Control::Pin(n, 1), p, time);
                        assert_eq!(app.workspace, 1);
                        run(app, n, 0, Control::AddDockApp);
                    }
                }
                3 => {
                    if app.shell.pins.0[n].len() != 3 || !app.views.is_empty() {
                        return false;
                    }
                    let dock = &app.shell.pins.0[n][2];
                    assert_eq!(self.checked_pin_bar, 3);
                    assert!(app.options.get(n, dock).dockapp);
                    assert!(app.options.get(n, dock).autostart);
                    app.activate(Control::Pin(n, 2), p, time);
                }
                4 => {
                    let dock = app.shell.pins.0[n][2].clone();
                    if app.options.image(n, &dock).is_none() {
                        return false;
                    }
                    assert!(app.options.running(n, &dock));
                    app.activate(Control::Pin(n, 2), Pos::from((p.x, 170)), time);
                    self.next = time + 650;
                }
                5 => {
                    if time < self.next {
                        app.dirty = true;
                        return false;
                    }
                    let dock = app.shell.pins.0[n][2].clone();
                    assert!(app.options.running(n, &dock));
                    for action in ["off", "on"] {
                        app.dockapp_preferences(&format!("{action} {n}:{dock}"));
                        assert_eq!(app.options.get(n, &dock).autostart, action == "on");
                        assert!(app.options.running(n, &dock));
                        assert!(app.options.image(n, &dock).is_some());
                    }
                    let ws = app.workspace;
                    app.toggle_pin(ws, "swap-test");
                    let from = Pos::from((p.x, 170)).to_f64();
                    let to = Pos::from((34, 102)).to_f64();
                    app.motion(from, time);
                    app.button(from, LEFT, ButtonState::Pressed, time);
                    app.motion(to, time);
                    app.button(to, LEFT, ButtonState::Released, time);
                    assert!(app.options.running(ws, &dock));
                    assert!(app.options.image(ws, &dock).is_some());
                    assert!(app.options.get(ws, &dock).autostart);
                    assert!(!app.options.running(n, &dock));
                    run(app, ws, 0, Control::UndoPin);
                    assert!(app.options.running(n, &dock));
                    assert!(app.options.image(n, &dock).is_some());
                    assert!(!app.options.running(ws, &dock));
                    println!("PASS live DockApp exchange and undo");
                    run(app, n, 2, Control::StopDockApp);
                    assert!(app.options.get(n, &dock).autostart);
                    assert!(!app.options.running(n, &dock));
                    run(app, n, 2, Control::Unpin);
                    assert_eq!(app.shell.pins.0[n].len(), 2);
                    println!("PASS pin editor, custom command, destination, image, wmclock start and stop, cleanup");
                    return true;
                }
                _ => unreachable!(),
            }
            self.stage += 1;
            app.dirty = true;
            return false;
        }
        if std::env::var_os("LATERSTEP_DESKTOP_TEST").is_some() {
            let policy = appearance::desktop();
            assert!(app.preferences.current.group_minimized);
            assert!(app.preferences.current.classic_menu);
            assert_eq!(workspace::count(), 7);
            assert_eq!(policy.name(6), "7  資料");
            assert!(policy.left && appearance::get().transparency);
            assert_eq!(policy.limit, 33);
            assert!(policy.remember_apps);
            assert_eq!(policy.buttons, buttons::Style::Color);
            let apps = apps::entries();
            assert_eq!(apps[0].id, "probe-menu");
            assert!(!apps.iter().any(|a| a.id == "probe-dock"));
            for (code, expected) in [(16u32, 6), (17, 6), (10, 0)] {
                for (k, state) in [
                    (64, KeyState::Pressed),
                    (code, KeyState::Pressed),
                    (code, KeyState::Released),
                    (64, KeyState::Released),
                ] {
                    app.key(k.into(), state, time);
                }
                assert_eq!(app.workspace, expected);
            }
            println!("PASS desktop restart, workspace names and bindings, app priority and visibility, effects and history");
            return true;
        }
        if let Ok(mode) = std::env::var("LATERSTEP_RESUME_TEST") {
            if mode.starts_with("dockapps") {
                let id = "clock";
                for n in [pins::GLOBAL, 0, 8] {
                    assert!(app.options.get(n, id).autostart);
                }
                assert!(!app.options.get(1, id).autostart);
                assert!(!app.options.running(1, id) && !app.options.running(8, id));
                assert_eq!(app.workspace, 0);
                if mode == "dockapps" {
                    if [0, pins::GLOBAL]
                        .iter()
                        .any(|&n| app.options.image(n, id).is_none())
                    {
                        return false;
                    }
                    for n in [0, pins::GLOBAL] {
                        assert!(app.options.running(n, id));
                        app.stop_dockapp(n, id);
                        assert!(app.options.get(n, id).autostart);
                    }
                } else {
                    assert!(!app.options.running(0, id) && !app.options.running(pins::GLOBAL, id));
                    if time < 1800 {
                        return false;
                    }
                }
                println!("PASS {mode} Dock and Clip login policy");
                return true;
            }
            if mode == "recover" || mode == "backup" {
                if time < 1200 {
                    return false;
                }
                assert!(app.views.is_empty() && app.resume.pending.is_empty());
                assert_eq!(app.workspace, 0);
                println!("PASS {mode} without autostart");
                return true;
            }
            if mode == "minimized" {
                if app.minimized[2].is_empty() {
                    return false;
                }
                assert_eq!(app.minimized[2].len(), 1);
                assert!(app.views.is_empty());
                app.save_session();
                println!("PASS minimized on another workspace");
                return true;
            }
            if time < 1400 {
                return false;
            }
            if self.stage == 0 {
                assert_eq!(app.workspace, 1);
                assert!(app.views.is_empty() && app.resume.pending.is_empty());
                assert_eq!(app.parked[2].len(), 1);
                app.perform(workspace::Action::Switch(2), time);
                self.stage = 1;
                return false;
            }
            let v = &app.views[0];
            if v.anchor.is_some() {
                return false;
            }
            assert!(v.rect().size.w > 540);
            assert_eq!(
                v.saved.unwrap(),
                outputs::Area::new((153, 105).into(), (540, 360).into())
            );
            app.perform(workspace::Action::Switch(1), time);
            app.save_session();
            println!("PASS restored workspace, saved position and maximization");
            return true;
        }
        if std::env::var_os("LATERSTEP_CHOOSER_TEST").is_some() {
            let Some(v) = app.views.last().filter(|v| !v.rect().is_empty()) else {
                return false;
            };
            let key = match (self.stage, v.title().as_str()) {
                (0, "LaterStep-SaveFile") => 36u32,
                (1, "LaterStep-OpenFile") => 36,
                (2, "LaterStep-Cancel") => 9,
                _ => return false,
            };
            if !self.repeated {
                self.repeated = true;
                self.next = time + 700;
            }
            if time >= self.next {
                app.key(key.into(), KeyState::Pressed, time);
                app.key(key.into(), KeyState::Released, time);
                self.stage += 1;
                self.repeated = false;
            }
            return false;
        }
        if let Ok(mode) = std::env::var("LATERSTEP_FULLSCREEN_TEST") {
            return self.fullscreen(app, time, mode == "video");
        }
        if std::env::var_os("LATERSTEP_GEOMETRY_TEST").is_some() {
            if let Some(v) = app.views.last().filter(|v| !v.rect().is_empty()) {
                println!("GTK geometry {:?} {:?}", v.app_id(), v.rect());
                if !v.decorated()
                    && v.rect() == outputs::Area::new((215, 107).into(), (740, 530).into())
                {
                    println!("PASS GTK geometry");
                    return true;
                }
            }
            return false;
        }
        if std::env::var_os("LATERSTEP_RULE_TEST").is_some() {
            return self.window_rules(app, time);
        }
        if std::env::var_os("LATERSTEP_WINDOW_TEST").is_some() {
            return self.window_operations(app, time);
        }
        if std::env::var_os("LATERSTEP_VM_IDLE").is_some() {
            return false;
        }
        if std::env::var_os("LATERSTEP_SNAP_TEST").is_some()
            && std::env::var_os("LATERSTEP_X11_TEST").is_none()
        {
            return self.snap_window(app, time);
        }
        if std::env::var_os("LATERSTEP_VM_DISPLAY").is_some() {
            return self.display_trial(app, time);
        }
        if std::env::var_os("LATERSTEP_MEDIA_TEST").is_some() {
            app.check_media(time);
            return true;
        }
        if std::env::var_os("LATERSTEP_PREFS_TEST").is_some() {
            return self.preferences(app, time);
        }
        if std::env::var_os("LATERSTEP_NOTICE_TEST").is_some() {
            return app.check_notices(&mut self.stage, time);
        }
        if let Ok(toolkit) = std::env::var("LATERSTEP_TRANSFER_TEST") {
            if toolkit == "keep" {
                if app.clipboard.test_ready() {
                    for (code, state) in [
                        (133, KeyState::Pressed),
                        (50, KeyState::Pressed),
                        (54, KeyState::Pressed),
                        (54, KeyState::Released),
                        (50, KeyState::Released),
                        (133, KeyState::Released),
                    ] {
                        app.key((code as u32).into(), state, time);
                    }
                }
                return false;
            }
            if toolkit == "files" || toolkit == "code" {
                let code = toolkit == "code";
                if time < self.next
                    || (self.stage == 0
                        && (app.views.len() != 2
                            || app.views.iter().any(|v| v.window.geometry().size.w < 200)))
                {
                    return false;
                }
                if code
                    && self.stage == 1
                    && app
                        .views
                        .last()
                        .and_then(|v| v.window.x11_surface())
                        .is_some_and(|x| x.title().contains("before.txt"))
                {
                    if self.paste_step < 2 {
                        let key = if self.paste_step == 1 { 39u32 } else { 55u32 };
                        for k in [37, key] {
                            app.key(k.into(), KeyState::Pressed, time);
                        }
                        for k in [key, 37] {
                            app.key(k.into(), KeyState::Released, time);
                        }
                        self.paste_step += 1;
                        self.next = time + 500;
                        return false;
                    }
                }
                let from = Pos::from((180, 200)).to_f64();
                let to = Pos::from(if code { (905, 326) } else { (630, 200) }).to_f64();
                if code
                    && self.stage > 6
                    && app
                        .views
                        .iter()
                        .filter_map(|v| v.window.x11_surface())
                        .any(|x| {
                            x.title().contains("two.txt") || x.title().contains("日本語 #1.txt")
                        })
                {
                    println!("PASS VS Code file drop");
                    return true;
                }
                match self.stage {
                    0 => {
                        app.views[0].relocate((96, 96).into());
                        app.views[1].relocate((520, 96).into());
                        app.dirty = true;
                    }
                    1 => {
                        app.motion(from, time);
                        app.button(from, LEFT, ButtonState::Pressed, time);
                    }
                    2 => app.motion((240., 200.).into(), time),
                    3 => app.motion((280., 200.).into(), time),
                    4 => app.motion(to, time),
                    5 => app.motion((to.x + 1., to.y).into(), time),
                    6 => app.button(to, LEFT, ButtonState::Released, time),
                    12 if !code => return true,
                    56 => return true,
                    _ => (),
                }
                self.stage += 1;
                let delay = if code && self.stage == 1 {
                    5500
                } else if !code
                    && (3..=6).contains(&self.stage)
                    && std::env::var_os("LATERSTEP_FAST_DROP").is_some()
                {
                    20
                } else {
                    200
                };
                self.next = time + delay;
                return false;
            }
        }
        if let Ok(toolkit) = std::env::var("LATERSTEP_SCROLL_TEST") {
            if toolkit == "copy" || toolkit == "ptyxis" {
                return self.browser_copy(app, time, toolkit == "ptyxis");
            }
            if toolkit == "browser" {
                return self.browser_scroll(app, time);
            }
            return self.scroll_popup(app, time, toolkit == "qt");
        }
        if std::env::var_os("LATERSTEP_LOGIN_TEST").is_some() {
            if time < self.next {
                return false;
            }
            let mapped = |name: &str| {
                app.views
                    .iter()
                    .any(|v| v.app_id().eq_ignore_ascii_case(name) && v.window.bbox().size.w > 100)
            };
            match self.stage {
                0 if !app.shell.ime.starting() && app.shell.tray.ready => {
                    app.activate(shell::Control::Editor, (100, 100).into(), time);
                    self.stage = 1;
                }
                1 if mapped("org.gnome.TextEditor") => {
                    println!("PASS editor mapped at {time} ms");
                    self.next = time + 600;
                    self.stage = 2;
                }
                2 if app.shell.ime.label() != "—" => {
                    app.activate(
                        shell::Control::SetIme(shell::ime::Mode::Hiragana),
                        (100, 100).into(),
                        time,
                    );
                    self.stage = 3;
                }
                3 if app.shell.ime.label() == "あ" => {
                    self.stage = 4;
                    self.next = time + 200;
                }
                4..=12 => {
                    // nihongo, Space, Return
                    let code = [57u32, 31, 43, 32, 57, 42, 32, 65, 36][self.stage as usize - 4];
                    for state in [KeyState::Pressed, KeyState::Released] {
                        app.key(code.into(), state, time);
                    }
                    self.next = time + 150;
                    self.stage += 1;
                }
                13 => {
                    for code in [37u32, 39] {
                        app.key(code.into(), KeyState::Pressed, time);
                    }
                    for code in [39u32, 37] {
                        app.key(code.into(), KeyState::Released, time);
                    }
                    self.next = time + 600;
                    self.stage = 14;
                }
                14 => {
                    let saved =
                        std::fs::read_to_string(gio::glib::home_dir().join("input.txt")).unwrap();
                    assert!(saved.trim() == "日本語");
                    println!("PASS editor Japanese conversion");
                    pins::launch(
                        "org.gnome.Ptyxis",
                        &app.shell.socket,
                        app.x11.display.as_ref(),
                    );
                    self.stage = 15;
                }
                15 if mapped("org.gnome.Ptyxis") => {
                    println!("PASS terminal mapped at {time} ms");
                    let id = "org.gnome.Ptyxis";
                    let terminal = app
                        .views
                        .iter()
                        .find(|v| v.app_id() == id)
                        .unwrap()
                        .window
                        .clone();
                    for (scope, index, x) in [(0, 0, 34), (pins::GLOBAL, 1, app.shell.size.w - 34)]
                    {
                        app.shell.pins.toggle(&pins::path(), scope, id).unwrap();
                        let editor = app
                            .views
                            .iter()
                            .position(|v| v.app_id() == "org.gnome.TextEditor")
                            .unwrap();
                        app.focus(editor);
                        let point = Pos::from((x, 102));
                        let pin = shell::Control::Pin(scope, index);
                        if app.control(point) != Some(pin) {
                            app.perform(workspace::Action::Panels, time);
                        }
                        assert_eq!(app.control(point), Some(pin));
                        app.motion(point.to_f64(), time);
                        for state in [ButtonState::Pressed, ButtonState::Released] {
                            app.button(point.to_f64(), LEFT, state, time);
                        }
                        let raised = app.views.last().unwrap();
                        assert_eq!(raised.window, terminal);
                        assert_eq!(
                            app.seat.get_keyboard().unwrap().current_focus(),
                            Some(raised.focus_target())
                        );
                        app.shell.pins.toggle(&pins::path(), scope, id).unwrap();
                    }
                    println!("PASS Clip and Dock raise the existing Ptyxis window over the editor");
                    self.stage = 16;
                }
                16 | 17 if app.views.len() == (18 - self.stage) as usize => {
                    for code in [64u32, 70] {
                        app.key(code.into(), KeyState::Pressed, time);
                    }
                    for code in [70u32, 64] {
                        app.key(code.into(), KeyState::Released, time);
                    }
                    self.stage += 1;
                }
                18 if app.views.is_empty() => {
                    println!("PASS Alt+F4 closes terminal and editor");
                    return true;
                }
                _ => (),
            }
            return false;
        }
        if let Ok(mode) = std::env::var("LATERSTEP_DEVICE_TEST") {
            return self.devices(app, time, &mode);
        }
        if let Ok(mode) = std::env::var("LATERSTEP_POWER_TEST") {
            if self.stage == 0 {
                self.stage = 1;
                self.power_menu(app, time, &mode);
            } else if mode == "missing" && app.lock.failed {
                assert!(!app.lock.active && app.power.timeout().is_none());
                println!("PASS failed lock cancels suspend");
                return true;
            }
            return false;
        }
        if std::env::var_os("LATERSTEP_WAKE_FAIL_TEST").is_some() {
            match self.stage {
                0 => {
                    app.cast.active = true;
                    app.sleep_event(true, None);
                    assert!(app.lock.active && app.lock.requested && !app.cast.active);
                    // Resume may already be queued when the launch fails.
                    app.sleep_event(false, None);
                    assert!(app.lock.active && app.lock.input_blocked());
                    println!("PASS queued sleep and resume revoked sharing before launch");
                    self.stage = 1;
                }
                1 if app.lock.failed => {
                    assert!(app.lock.active && app.lock.input_blocked());
                    app.lock.simulate_missing_frame();
                    self.stage = 2;
                }
                2 if app.lock.failed && !app.lock.requested => {
                    assert!(app.lock.active && app.lock.input_blocked());
                    app.lock.simulate_missing_frame();
                    self.stage = 3;
                }
                3 if app.lock.resume_timeout().is_none() => {
                    assert!(app.lock.active && app.lock.input_blocked() && !app.lock.requested);
                    println!("PASS shield after failed locker launch");
                    return true;
                }
                _ => {}
            }
            app.dirty = true;
            return false;
        }
        if std::env::var_os("LATERSTEP_WAKE_TEST").is_some() {
            let keyboard = app.seat.get_keyboard().unwrap();
            match self.stage {
                0 => {
                    app.lock.requested = true;
                    self.stage = 1;
                }
                1 if app.lock.ready(&app.layout) && app.lock.confirmation.is_none() => {
                    assert!(app.lock.prompt_ready(&app.layout, &keyboard));
                    app.sleep_event(true, None);
                    assert!(!app.lock.prompt_ready(&app.layout, &keyboard));
                    app.key(38u32.into(), KeyState::Pressed, time);
                    assert!(app.consumed.contains(&38u32.into()));
                    app.key(38u32.into(), KeyState::Released, time);
                    assert!(keyboard.current_focus().is_none());
                    smithay::wayland::session_lock::SessionLockHandler::unlock(app);
                    assert!(app.lock.active);
                    self.next = time + 1200;
                    self.stage = 2;
                    println!("resume-test=shield");
                }
                2 if time >= self.next => {
                    assert!(app.lock.active && app.lock.input_blocked());
                    app.cast.paused = true;
                    app.sleep_event(false, None);
                    app.check_resume();
                    assert!(app.lock.input_blocked() && app.lock.resume_timeout().is_none());
                    assert!(keyboard.current_focus().is_none());
                    app.cast.paused = false;
                    app.key(38u32.into(), KeyState::Pressed, time);
                    assert!(app.consumed.contains(&38u32.into()));
                    app.key(38u32.into(), KeyState::Released, time);
                    self.stage = 3;
                }
                3 if !app.lock.input_blocked() => {
                    assert!(app.lock.active && keyboard.current_focus().is_some());
                    assert!(app.lock.prompt_ready(&app.layout, &keyboard));
                    app.sleep_event(true, None);
                    app.sleep_event(false, None);
                    app.lock.simulate_missing_frame();
                    self.stage = 4;
                }
                4 if !app.lock.input_blocked() => {
                    assert!(app.lock.active && app.lock.ready(&app.layout));
                    app.lock.simulate_missing_frame();
                    self.stage = 5;
                }
                5 if app.lock.resume_timeout().is_none() => {
                    assert!(app.lock.active && app.lock.input_blocked() && !app.lock.requested);
                    assert!(!app.lock.prompt_ready(&app.layout, &keyboard));
                    app.lock.requested = true;
                    self.stage = 6;
                }
                6 if !app.lock.input_blocked() => {
                    assert!(app.lock.active && app.lock.prompt_ready(&app.layout, &keyboard));
                    println!("PASS resume shield, input gate, focus, recovery and retry limit");
                    return true;
                }
                _ => {}
            }
            app.dirty = true;
            return false;
        }
        if std::env::var_os("LATERSTEP_LOCK_TEST").is_some() {
            return false;
        }
        if std::env::var_os("LATERSTEP_PORTAL_TEST").is_some() {
            #[cfg(feature = "remote-preview")]
            if app.cast.input.is_some()
                && app.seat.get_keyboard().unwrap().modifier_state().shift
                && app.seat.get_pointer().unwrap().is_grabbed()
            {
                if self.stage == 6 {
                    app.key(50u32.into(), KeyState::Pressed, time);
                    assert!(app.cast.input.is_none());
                    assert!(app.seat.get_keyboard().unwrap().modifier_state().shift);
                    app.key(50u32.into(), KeyState::Released, time);
                    assert!(!app.seat.get_keyboard().unwrap().modifier_state().shift);
                } else if self.stage == 7 {
                    app.lock.sleeping = true;
                    app.pump_remote(time);
                    assert!(app.cast.input.is_none());
                    app.lock.sleeping = false;
                } else if self.stage == 8 {
                    let layout = app
                        .layout
                        .iter()
                        .zip(&app.areas)
                        .map(|((name, scale), area)| (name.clone(), scale + 0.25, *area))
                        .collect();
                    app.layout_outputs(layout);
                    assert!(app.cast.input.is_none());
                } else if self.stage == 9 {
                    // Consume the nested logout result here so the fixture can
                    // inspect releases and continue to the final lock test.
                    assert!(app.power.request(crate::power::Action::Logout));
                    assert!(app.process_power());
                    assert!(app.cast.input.is_none());
                } else if self.stage == 10 {
                    app.cast
                        .request
                        .as_ref()
                        .unwrap()
                        .revoked
                        .store(true, std::sync::atomic::Ordering::Release);
                    app.pump_remote(time);
                    assert!(app.cast.input.is_none());
                }
            }
            if app.cast.asking() {
                let keys: &[u32] = if std::env::var_os("LATERSTEP_RDP_PREVIEW").is_some()
                    && app.cast.request.as_ref().unwrap().devices != 0
                {
                    &[64, 50, 27]
                } else if self.stage == 0 {
                    &[9]
                } else if self.stage >= 2 && app.cast.request.as_ref().unwrap().devices != 0 {
                    &[64, 50, 27]
                } else {
                    &[64, 50, 29]
                };
                for k in keys {
                    app.key((*k).into(), KeyState::Pressed, time);
                }
                for k in keys.iter().rev() {
                    app.key((*k).into(), KeyState::Released, time);
                }
                self.stage += 1;
            }
            return false;
        }
        if std::env::var_os("LATERSTEP_STATE_TEST").is_some() {
            return self.window_state(app, time);
        }
        if std::env::var_os("LATERSTEP_RESIZE_TEST").is_some() {
            if std::env::var_os("LATERSTEP_CLIENT_RESIZE").is_some() {
                return self.client_resize(app, time);
            }
            return self.edges(app, time);
        }
        if std::env::var_os("LATERSTEP_CSD_TEST").is_some() {
            return self.csd(app, time);
        }
        if std::env::var_os("LATERSTEP_X11_TEST").is_some() {
            return self.x11(app, time);
        }
        let shortcut = |app: &mut App, code: u32, shift: bool| {
            app.key(64u32.into(), KeyState::Pressed, time);
            if shift {
                app.key(50u32.into(), KeyState::Pressed, time);
            }
            app.key(code.into(), KeyState::Pressed, time);
            app.key(code.into(), KeyState::Released, time);
            if shift {
                app.key(50u32.into(), KeyState::Released, time);
            }
            app.key(64u32.into(), KeyState::Released, time);
        };
        let keyboard = app.seat.get_keyboard().unwrap();
        let click = |app: &mut App, x: i32, y: i32, b: u32| {
            let s = app.shell.scale;
            let p = pointer_position((x as f64 * s, y as f64 * s), s);
            app.motion(p, time);
            app.button(p, b, ButtonState::Pressed, time);
            app.button(p, b, ButtonState::Released, time);
        };
        if std::env::var_os("LATERSTEP_TRAY_TEST").is_some() {
            use shell::Control;
            let x = app.shell.size.w - 62;
            let at = |app: &App, y| app.control((x, y).into());
            match self.stage {
                0 if matches!(at(app, 190), Some(Control::Tray(_))) => {
                    assert_eq!(app.shell.tray.identifiers(), "laterstep-test");
                    app.shell.tray.filter(&["laterstep-test".into()]);
                    app.dirty = true;
                    assert_eq!(at(app, 160), None);
                    assert_eq!(at(app, 190), None);
                    assert_eq!(app.shell.tray.identifiers(), "laterstep-test");
                    app.shell.tray.filter(&[]);
                    assert_eq!(at(app, 160), Some(Control::TrayFold));
                    click(app, x, 160, LEFT);
                    assert_eq!(at(app, 190), None);
                    click(app, x, 160, LEFT);
                    click(app, x, 190, RIGHT);
                    println!("PASS autostart, registration, collapse and expand");
                }
                1 if matches!(at(app, 235), Some(Control::TrayRun(..))) => {
                    click(app, x, 235, LEFT);
                    println!("PASS AppIndicator menu click");
                }
                2 if at(app, 160).is_none() && at(app, 190).is_none() => {
                    println!("PASS removal on exit");
                    return true;
                }
                _ => return false,
            }
            self.stage += 1;
            return false;
        }
        if std::env::var_os("LATERSTEP_IME_TEST").is_some() {
            use shell::{status::Item, Control};
            let x = app.shell.size.w - 40;
            let y = 160;
            let toolkit = std::env::var("LATERSTEP_IME_CLIENT").unwrap_or_else(|_| "gtk4".into());
            let x11 = std::env::var("LATERSTEP_IME_BACKEND").as_deref() == Ok("x11");
            let mode = app.shell.ime.label();
            if time < self.next {
                return false;
            }
            match self.stage {
                0 => {
                    assert_eq!(app.control((x, y).into()), Some(Control::Status(Item::Ime)));
                    self.next = time + 1200;
                }
                1 => {
                    if app.shell.ime.starting() || x11 && app.x11.display.is_none() {
                        return false;
                    }
                    let desktop = match toolkit.as_str() {
                        "code" => Some("com.microsoft.VSCode"),
                        "google-chrome" | "brave-browser" => Some(toolkit.as_str()),
                        "flatpak" | "firefox" => Some("laterstep-input-test"),
                        _ => None,
                    };
                    if let Some(id) = desktop {
                        pins::launch(id, &app.shell.socket, app.x11.display.as_ref());
                        self.stage = 2;
                        return false;
                    }
                    use std::process::Command;
                    let mut cmd = match toolkit.as_str() {
                        "gtk3" => {
                            let mut c = Command::new("/usr/bin/python3");
                            c.args(["-I", "tests/ime-gtk.py"]);
                            c
                        }
                        "qt5" | "qt6" | "xim" => Command::new(format!("target/ime-{toolkit}")),
                        _ => {
                            let mut c = Command::new("zenity");
                            c.args(["--entry", "--title=LaterStep IME test"]);
                            c
                        }
                    };
                    cmd.env_remove("WAYLAND_SOCKET")
                        .env_remove("DISPLAY")
                        .env("WAYLAND_DISPLAY", &app.shell.socket)
                        .envs(appearance::get().vars());
                    if x11 {
                        let endpoint = app.x11.display.as_ref().unwrap();
                        if let Some(auth) = &endpoint.auth {
                            cmd.env("XAUTHORITY", auth);
                        }
                        cmd.env("DISPLAY", &endpoint.name)
                            .env("GDK_BACKEND", "x11")
                            .env("QT_QPA_PLATFORM", "xcb");
                    }
                    let client = cmd.stdout(std::process::Stdio::piped()).spawn().unwrap();
                    let (sender, receiver) = std::sync::mpsc::channel();
                    self.ime_result = Some(receiver);
                    std::thread::spawn(move || {
                        let output = client.wait_with_output().unwrap();
                        let _ = sender.send(
                            output.status.success() && output.stdout == "日本語\n".as_bytes(),
                        );
                    });
                }
                2 if !app.views.is_empty() && mode == "A" && app.shell.ime.input_ready() => {
                    if !self.repeated {
                        self.repeated = true;
                        self.next = time
                            + if matches!(
                                toolkit.as_str(),
                                "code" | "google-chrome" | "brave-browser" | "firefox"
                            ) {
                                2400
                            } else {
                                400
                            };
                        return false;
                    }
                    if toolkit == "firefox" && !app.views.last().unwrap().title().contains("IME") {
                        return false;
                    }
                    let via_x11 = app.views.last().unwrap().window.x11_surface().is_some();
                    if std::env::var("LATERSTEP_IME_BACKEND").as_deref() != Ok("auto") {
                        assert_eq!(via_x11, x11);
                    }
                    println!("IME backend x11={via_x11}");
                    for state in [KeyState::Pressed, KeyState::Released] {
                        app.key(100u32.into(), state, time);
                    }
                    println!("PASS direct input");
                }
                3 if mode == "あ"
                    && matches!(
                        toolkit.as_str(),
                        "code" | "google-chrome" | "brave-browser" | "firefox" | "xim"
                    ) =>
                {
                    self.stage = 11;
                    self.next = time + 300;
                    return false;
                }
                3 if mode == "あ" => {
                    click(app, x, y, RIGHT);
                    assert_eq!(
                        app.control((x, y + 100).into()),
                        Some(Control::SetIme(shell::ime::Mode::Katakana))
                    );
                    click(app, x, y + 100, LEFT);
                    println!("PASS hiragana");
                }
                4..=6 => {
                    if mode != ["ア", "ｱ", "Ａ"][self.stage as usize - 4] {
                        return false;
                    }
                    click(app, x, y, RIGHT);
                    click(app, x, y + 10 + self.stage as i32 * shell::H, LEFT);
                }
                7 if mode == "a" => click(app, x, y, LEFT),
                8 if mode == "A" => {
                    println!("PASS six IME modes");
                    click(app, x, y, LEFT);
                }
                9 if mode == "あ" => {
                    for state in [KeyState::Pressed, KeyState::Released] {
                        app.key(102u32.into(), state, time);
                    }
                }
                10 if mode == "A" => {
                    for state in [KeyState::Pressed, KeyState::Released] {
                        let toggle = if std::env::var("XKB_DEFAULT_LAYOUT").as_deref() == Ok("jp") {
                            49u32
                        } else {
                            93
                        };
                        app.key(toggle.into(), state, time);
                    }
                }
                11 if mode == "あ" => {
                    println!("PASS repeated toggle");
                    self.next = time + 200;
                }
                21 if matches!(
                    toolkit.as_str(),
                    "google-chrome" | "brave-browser" | "firefox"
                ) =>
                {
                    // Firefox publishes the document title asynchronously.
                    let converted = app.views.last().unwrap().title().contains("Converted");
                    let reconvert = std::env::var_os("LATERSTEP_RECONVERT_TEST").is_some();
                    if !converted && (!reconvert || time < self.next + 1500) {
                        return false;
                    }
                    if reconvert && time < self.next + 600 {
                        return false;
                    }
                    if converted {
                        println!("PASS {toolkit} Japanese conversion");
                    } else {
                        println!("Initial conversion not confirmed by page");
                    }
                    if reconvert {
                        println!("IME after commit: {}", app.text_input.selection_state());
                        self.press = Some(app.shell.ime.test_caret(app.views.last().unwrap()));
                        for code in [37u32, 38] {
                            app.key(code.into(), KeyState::Pressed, time);
                        }
                        for code in [38u32, 37] {
                            app.key(code.into(), KeyState::Released, time);
                        }
                        self.stage = 26;
                        self.next = time + 1000;
                        return false;
                    }
                    self.stage = 23;
                    self.next = time + 150;
                    return false;
                }
                30 => {
                    let p = self.press.unwrap().to_f64();
                    app.motion(p, time);
                    app.button(p, LEFT, ButtonState::Released, time);
                    self.stage = 26;
                    self.next = time + 800;
                    return false;
                }
                26..=28 => {
                    if self.stage == 26 {
                        if self.paste_step == 0
                            && (toolkit == "firefox"
                                || std::env::var_os("LATERSTEP_TEST_MOUSE").is_some())
                        {
                            println!("Testing selection by drag");
                            let pos = self.press.unwrap();
                            let start = (pos + Pos::from((60, 0))).to_f64();
                            app.motion(start, time);
                            app.button(start, LEFT, ButtonState::Pressed, time);
                            self.press = Some(pos - Pos::from((110, 0)));
                            self.stage = 30;
                            self.paste_step = 1;
                            self.next = time + 200;
                            return false;
                        }
                        if self.paste_step < 2 && std::env::var_os("LATERSTEP_TEST_COPY").is_some()
                        {
                            for code in [37u32, 54] {
                                app.key(code.into(), KeyState::Pressed, time);
                            }
                            for code in [54u32, 37] {
                                app.key(code.into(), KeyState::Released, time);
                            }
                            self.paste_step = 2;
                            self.next = time + 500;
                            return false;
                        }
                        println!("IME after select: {}", app.text_input.selection_state());
                        println!(
                            "Page selection: {}",
                            app.views.last().unwrap().title().contains("Selected")
                        );
                    } else if self.stage == 27 {
                        app.shell
                            .ime
                            .check_candidates(app.views.last().unwrap(), &app.areas);
                    }
                    let code = [100u32, 65, 36][self.stage as usize - 26];
                    for state in [KeyState::Pressed, KeyState::Released] {
                        app.key(code.into(), state, time);
                    }
                    self.next = time + 350;
                }
                29 => {
                    if !app.views.last().unwrap().title().contains("Reconverted") {
                        return false;
                    }
                    println!("PASS {toolkit} reconversion");
                    self.stage = 23;
                    self.next = time + 150;
                    return false;
                }
                23 | 24 => {
                    let code = if self.stage == 23 {
                        23u32
                    } else {
                        assert!(
                            !app.text_input.enabled(),
                            "IME still active for password field"
                        );
                        38
                    };
                    for state in [KeyState::Pressed, KeyState::Released] {
                        app.key(code.into(), state, time);
                    }
                    self.next = time + 450;
                }
                25 => {
                    if !app.views.last().unwrap().title().contains("Direct") {
                        return false;
                    }
                    println!("PASS direct key in password field");
                    return true;
                }
                21 if toolkit == "code" => {
                    for code in [37u32, 39] {
                        app.key(code.into(), KeyState::Pressed, time);
                    }
                    for code in [39u32, 37] {
                        app.key(code.into(), KeyState::Released, time);
                    }
                    self.next = time + 900;
                }
                12..=21 => {
                    if self.stage == 19 && toolkit != "xim" {
                        app.shell
                            .ime
                            .check_candidates(app.views.last().unwrap(), &app.areas);
                    }
                    // Type nihongo, convert, commit, and accept the GTK dialog.
                    let code =
                        [57u32, 31, 43, 32, 57, 42, 32, 65, 36, 36][self.stage as usize - 12];
                    for state in [KeyState::Pressed, KeyState::Released] {
                        app.key(code.into(), state, time);
                    }
                    self.next = time + 130;
                }
                22 if toolkit == "code" => {
                    let saved =
                        std::fs::read_to_string(gio::glib::home_dir().join("input.txt")).unwrap();
                    assert!(saved.trim() == "日本語");
                    println!("PASS Electron Japanese conversion");
                    return true;
                }
                22 if toolkit == "flatpak" => {
                    if std::fs::read_to_string(gio::glib::home_dir().join("input.txt"))
                        .is_ok_and(|s| s.trim() == "日本語")
                    {
                        println!("PASS Flatpak Japanese conversion");
                        return true;
                    }
                    return false;
                }
                22 => {
                    if let Ok(ok) = self.ime_result.as_ref().unwrap().try_recv() {
                        assert!(ok);
                        println!("PASS {toolkit} Japanese conversion");
                        return true;
                    }
                    app.dirty = true;
                    return false;
                }
                _ => return false,
            }
            self.stage += 1;
            app.dirty = true;
            return false;
        }
        if std::env::var_os("LATERSTEP_NETWORK_TEST").is_some() {
            use shell::Control;
            let x = app.shell.size.w - 40;
            match self.stage {
                0 | 3 if app.views.is_empty() => click(app, x, 20, LEFT),
                1 | 4 => {
                    let pos = app.menu_target(Control::Status(shell::status::Item::Network));
                    click(app, pos.x, pos.y, LEFT);
                    let action = if self.stage == 1 {
                        Control::WifiConnections
                    } else {
                        Control::WiredConnections
                    };
                    let pos = app.menu_target(action);
                    click(app, pos.x, pos.y, LEFT);
                }
                2 | 5 if !app.views.is_empty() && app.views[0].window.geometry().size.w > 100 => {
                    check_settings_bar(app, "org.laterstep.Network");
                    app.views[0].close();
                }
                6 if app.views.is_empty() => {
                    println!("PASS read-only Wi-Fi and Ethernet windows");
                    return true;
                }
                _ => return false,
            }
            self.stage += 1;
            return false;
        }
        if std::env::var_os("LATERSTEP_SETTINGS_TEST").is_some() {
            let x = app.shell.size.w - 40;
            match self.stage {
                0 => click(app, x, 20, LEFT),
                1 => {
                    let pos = app.menu_target(shell::Control::Status(shell::status::Item::Network));
                    click(app, pos.x, pos.y, LEFT);
                    let pos = app.menu_target(shell::Control::NetworkSettings);
                    click(app, pos.x, pos.y, LEFT);
                }
                2 if !app.views.is_empty() => {
                    assert_eq!(app.views[0].app_id(), "nm-connection-editor");
                    app.views[0].close();
                }
                3 if app.views.is_empty() => {
                    println!("PASS network settings open and close");
                    return true;
                }
                _ => return false,
            }
            self.stage += 1;
            return false;
        }
        let drag = |app: &mut App, x: i32, y: i32, to_x: i32, to_y: i32| {
            let from = Pos::from((x, y)).to_f64();
            let to = Pos::from((to_x, to_y)).to_f64();
            app.motion(from, time);
            app.button(from, LEFT, ButtonState::Pressed, time);
            app.motion(to, time);
            app.button(to, LEFT, ButtonState::Released, time);
        };
        match self.stage {
            1 => {
                assert!(app.views.is_empty() && keyboard.current_focus().is_none());
                use shell::{status::Item, Control};
                let x = app.shell.size.w - 40;
                assert_eq!(app.shell.pins.0[pins::GLOBAL], [pins::CENTER]);
                let cfg = &appearance::get().status;
                let disabled = std::env::var("LATERSTEP_TEST_STATUS").unwrap_or_default();
                assert_eq!(cfg.enabled, disabled != "Enabled");
                assert_eq!(cfg.clock, disabled != "Clock");
                assert_eq!(cfg.network, disabled != "Network");
                assert_eq!(app.clock_timeout().is_some(), cfg.enabled && cfg.clock);
                let mut y = 100;
                for (enabled, item) in [(cfg.clock, Item::Clock), (cfg.network, Item::Network)] {
                    if cfg.enabled && enabled {
                        assert_eq!(app.control((x, y).into()), Some(Control::Status(item)));
                        if item == Item::Clock {
                            click(app, x, y, LEFT);
                            let p = app.menu_target(Control::Month(1));
                            click(app, p.x, p.y, LEFT);
                            app.menu_target(Control::Month(2));
                            click(app, x, y + 5, LEFT);
                            assert!(app.shell.menu.is_none());
                            println!("PASS calendar navigation and dismissal");
                        }
                        if item == Item::Network {
                            click(app, x, y, LEFT);
                            assert_eq!(app.control((x, y + 5).into()), Some(Control::Dismiss));
                            assert_eq!(app.control((x, y + 35).into()), Some(Control::Dismiss));
                            assert_eq!(
                                app.control((x, y + 65).into()),
                                Some(Control::WifiConnections)
                            );
                            assert_eq!(
                                app.control((x, y + 95).into()),
                                Some(Control::WiredConnections)
                            );
                            assert_eq!(
                                app.control((x, y + 125).into()),
                                Some(Control::NetworkSettings)
                            );
                            click(app, x, y + 5, LEFT);
                            assert!(app.shell.menu.is_none());
                            println!("PASS network status menu and dismissal");
                        }
                        y += shell::H;
                    }
                }
                assert_eq!(app.control((x, y).into()), None);
                click(app, x, 20, LEFT);
                for control in [
                    Control::PowerMenu,
                    Control::LockScreen,
                    Control::Status(shell::status::Item::Network),
                    Control::Devices,
                    Control::Help,
                    Control::Preferences,
                ] {
                    assert_eq!(app.control(app.menu_target(control)), Some(control));
                }
                let pos = app.menu_target(Control::Dismiss);
                click(app, pos.x, pos.y, LEFT);
                click(app, x, 20, RIGHT);
                let pos = app.menu_target(Control::ManageDock);
                click(app, pos.x, pos.y, LEFT);
                assert_eq!(app.control((x, 155).into()), Some(Control::Unpin));
                click(app, x, 155, LEFT);
                assert!(app.shell.pins.0[pins::GLOBAL].is_empty());
                click(app, 120, 10, RIGHT);
                app.menu_target(Control::Help);
                let pos = app.menu_target(Control::Center);
                click(app, pos.x, pos.y, LEFT);
                let pos = app.menu_target(Control::PinCenter);
                click(app, pos.x, pos.y, LEFT);
                assert_eq!(
                    pins::Pins::load(&pins::path()).unwrap().0[pins::GLOBAL],
                    [pins::CENTER]
                );
                let path = pins::path();
                let original = std::fs::read(&path).unwrap();
                let side = shell::SIDE;
                for (id, col, y) in [("first", 1, 40), ("second", 2, 40), ("third", 2, 108)] {
                    app.shell.pins.toggle(&path, app.workspace, id).unwrap();
                    app.dirty = true;
                    drag(app, 46, 110, x - col * side, y);
                    assert!(app.shell.pins.0[app.workspace].is_empty());
                    app.dirty = true;
                }
                let baseline = app.shell.pins.clone();
                drag(app, x, 40, x - 2 * side, 108);
                assert_eq!(
                    app.shell.pins.0[pins::GLOBAL],
                    ["third", "first", "second", pins::CENTER]
                );
                assert_eq!(pins::Pins::load(&path).unwrap(), app.shell.pins);
                click(app, x, 40, RIGHT);
                let undo = app.menu_target(Control::UndoPin);
                click(app, undo.x, undo.y, LEFT);
                assert_eq!(app.shell.pins, baseline);
                click(app, x - side, 40, RIGHT);
                assert_eq!(app.control((x - side, 205).into()), Some(Control::Unpin));
                click(app, x - side, 205, LEFT);
                assert_eq!(
                    app.shell.pins.0[pins::GLOBAL],
                    [pins::CENTER, "second", "third"]
                );
                assert_eq!(pins::Pins::load(&path).unwrap(), app.shell.pins);
                assert_eq!(app.control((x - side, 40).into()), None);
                for (i, y) in [(1, 40), (2, 108)] {
                    assert_eq!(
                        app.control((x - 2 * side, y).into()),
                        Some(Control::Pin(pins::GLOBAL, i))
                    );
                }
                drag(app, x - 2 * side, 108, x - side, 40);
                assert_eq!(
                    app.control((x - side, 40).into()),
                    Some(Control::Pin(pins::GLOBAL, 2))
                );
                let layout = app.shell.pins.0.clone();
                click(app, x, 40, RIGHT);
                let pos = app.menu_target(Control::ManageDock);
                click(app, pos.x, pos.y, LEFT);
                assert_eq!(app.control((x, 85).into()), Some(Control::FoldDock));
                click(app, x, 85, LEFT);
                assert_eq!(app.control((x, 40).into()), Some(Control::ExpandDock));
                assert_eq!(app.control((x - side, 40).into()), None);
                click(app, x, 40, LEFT);
                assert_eq!(app.shell.pins.0, layout);
                assert_eq!(
                    app.control((x - side, 40).into()),
                    Some(Control::Pin(pins::GLOBAL, 2))
                );
                println!("PASS Dock fold, expand and preserve holes");
                println!("PASS Dock left-left-down, gap, reload and move");
                std::fs::write(&path, original).unwrap();
                app.shell.pins = pins::Pins::load(&path).unwrap();
                // Continue with a pre-existing editor pin for the drag tests.
                app.shell.pins.0[pins::GLOBAL] = vec![pins::EDITOR.into()];
                app.dirty = true;
                shortcut(app, 10, false);
            }
            2 => {
                assert_eq!(app.views.len(), 2);
                assert_eq!(app.views[1].window.geometry().size, self.expected.unwrap());
                shortcut(app, 11, true);
            }
            3 => {
                assert_eq!(app.views.len(), 1);
                shortcut(app, 11, false);
            }
            4 => {
                assert_eq!(app.workspace, 1);
                assert_eq!(app.views.len(), 1);
                assert_eq!(keyboard.current_focus(), Some(app.views[0].focus_target()));
                assert_eq!(app.views[0].window.geometry().size, self.expected.unwrap());
                if app.areas.len() > 1 {
                    shortcut(app, 114, true);
                    assert!(app.areas[1].contains(app.views[0].origin));
                    assert!(app
                        .hit((app.views[0].origin + Pos::from((30, 30))).to_f64())
                        .is_some());
                    println!("PASS move to second output and hit");
                }
                println!("PASS workspace switch, cycle, send and restore");
                let v = &app.views[0];
                let start = v.origin;
                let p = (start + v.window.geometry().loc + Pos::from((20, -15))).to_f64();
                app.button(p, LEFT, ButtonState::Pressed, time);
                let end = p - Point::from((12., 10.));
                app.motion(end, time);
                app.button(end, LEFT, ButtonState::Released, time);
                assert_eq!(app.views[0].origin, start - Pos::from((12, 10)));
                click(app, 46, 46, RIGHT);
                assert!(app.shell.menu.is_some());
                click(app, 120, 46 + 2 * shell::H + 10, LEFT);
            }
            5 => {
                assert_eq!(app.workspace, 2);
                if app.areas.len() > 1 {
                    shortcut(app, 11, false);
                    shortcut(app, 113, true);
                    assert!(app.areas[0].contains(app.views[0].origin));
                    shortcut(app, 12, false);
                    println!("PASS return to first output");
                }
                click(app, 150, 32, RIGHT);
            }
            6 => {
                assert!(app.shell.menu.is_some());
                let pos = app.menu_target(shell::Control::Spaces);
                click(app, pos.x, pos.y, LEFT);
                let pos = app.menu_target(shell::Control::Switch(0));
                click(app, pos.x, pos.y, LEFT);
            }
            7 => {
                assert_eq!(app.workspace, 0);
                assert!(app.shell.menu.is_none());
                assert_eq!(
                    app.control((app.shell.size.w - 40, 20).into()),
                    Some(shell::Control::Pin(pins::GLOBAL, 0))
                );
                shortcut(app, 65, true);
                let Pos { x: first, y, .. } = first_icon(app);
                assert_eq!(
                    app.control((first, y).into()),
                    Some(shell::Control::Raise(1, 0))
                );
                click(app, first, y, LEFT);
            }
            8 => {
                assert_eq!(app.workspace, 1);
                assert_eq!(app.views[0].window.geometry().size, self.expected.unwrap());
                println!("PASS title drag, Clip, desktop menu and Dock");
                let x = app.shell.size.w - 40;
                let focus = keyboard.current_focus();
                shortcut(app, 65, true);
                let Pos { x: first, y, .. } = first_icon(app);
                drag(app, first, y, first + shell::SIDE, y);
                assert_eq!(
                    app.control((first + shell::SIDE, y).into()),
                    Some(shell::Control::Raise(1, 0))
                );
                assert_eq!(keyboard.current_focus(), focus);
                drag(app, first + shell::SIDE, y, first, y);
                let dest = Pos::from((x, 110)).to_f64();
                app.button(
                    Pos::from((first, y)).to_f64(),
                    LEFT,
                    ButtonState::Pressed,
                    time,
                );
                app.motion(dest, time);
                app.key(9u32.into(), KeyState::Pressed, time);
                app.key(9u32.into(), KeyState::Released, time);
                app.button(dest, LEFT, ButtonState::Released, time);
                assert_eq!(app.shell.pins.0[pins::GLOBAL], [pins::EDITOR]);
                drag(app, first, y, x - 100, 110);
                assert_eq!(app.shell.pins.0[pins::GLOBAL], [pins::EDITOR]);
                drag(app, first, y, x, 110);
                drag(app, first, y, x, 40);
                assert_eq!(keyboard.current_focus(), focus);
                assert_eq!(app.shell.pins.0[pins::GLOBAL], [pins::EDITOR, "qt6ct"]);
                assert!(app.shell.menu.is_none());
                println!("PASS Dock drag, duplicate, outside and Escape");
                assert_eq!(app.shell.pins.0[pins::GLOBAL].len(), 2);
                assert_eq!(pins::Pins::load(&pins::path()).unwrap(), app.shell.pins);
                click(app, first, y, RIGHT);
                assert!(app.shell.menu.is_some());
                click(app, 4, 4, LEFT);
                assert!(app.shell.menu.is_none());
                assert_eq!(app.shell.pins.0[pins::GLOBAL].len(), 2);
                let original = std::fs::read(pins::path()).unwrap();
                drag(app, x, 60, 46, 46);
                assert_eq!(app.shell.pins.0[pins::GLOBAL], ["qt6ct"]);
                assert_eq!(app.shell.pins.0[1], [pins::EDITOR]);
                assert_eq!(pins::Pins::load(&pins::path()).unwrap(), app.shell.pins);
                let moved = app.shell.pins.clone();
                let undo = |app: &mut App| {
                    click(app, 46, 110, RIGHT);
                    let p = app.menu_target(shell::Control::UndoPin);
                    click(app, p.x, p.y, LEFT);
                    assert!(app.shell.menu.is_none());
                    assert_eq!(pins::Pins::load(&pins::path()).unwrap(), app.shell.pins);
                };
                undo(app);
                assert_eq!(std::fs::read(pins::path()).unwrap(), original);
                drag(app, x, 60, 46, 46);
                assert_eq!(app.shell.pins, moved);
                let left = pin_options::Options {
                    destination: 2,
                    ..Default::default()
                };
                let right = pin_options::Options {
                    destination: 3,
                    ..Default::default()
                };
                app.options.save(1, pins::EDITOR, left.clone()).unwrap();
                app.options
                    .save(pins::GLOBAL, "qt6ct", right.clone())
                    .unwrap();
                let options_path = equipment::path("pin-options.ini");
                let options_before = std::fs::read(&options_path).unwrap();
                let failure = app.options.transfer(
                    &[
                        (1, pins::GLOBAL, pins::EDITOR.into()),
                        (pins::GLOBAL, 1, "qt6ct".into()),
                    ],
                    || Err(std::io::ErrorKind::PermissionDenied.into()),
                );
                assert!(failure.is_err());
                assert_eq!(app.options.get(1, pins::EDITOR), left);
                assert_eq!(app.options.get(pins::GLOBAL, "qt6ct"), right);
                let saved = gio::glib::KeyFile::new();
                saved
                    .load_from_file(&options_path, gio::glib::KeyFileFlags::NONE)
                    .unwrap();
                assert!(saved.has_group(&format!("Clip2 {}", pins::EDITOR)));
                assert!(saved.has_group("Dock qt6ct"));
                assert!(!saved.has_group("Clip2 qt6ct"));
                // A subsequent edit on disk must not be lost during a transfer.
                std::fs::write(&options_path, b"[Dock qt6ct]\nOptions=invalid\n").unwrap();
                drag(app, 46, 110, x, 110);
                assert_eq!(app.shell.pins, moved);
                assert_eq!(
                    std::fs::read(&options_path).unwrap(),
                    b"[Dock qt6ct]\nOptions=invalid\n"
                );
                std::fs::write(&options_path, options_before).unwrap();
                drag(app, 46, 110, x, 110);
                assert_eq!(app.shell.pins.0[1], ["qt6ct"]);
                assert_eq!(app.shell.pins.0[pins::GLOBAL], [pins::EDITOR]);
                assert_eq!(app.options.get(1, "qt6ct"), right);
                assert_eq!(app.options.get(pins::GLOBAL, pins::EDITOR), left);
                assert_eq!(app.options.get(1, pins::EDITOR), Default::default());
                assert_eq!(pins::Pins::load(&pins::path()).unwrap(), app.shell.pins);
                undo(app);
                assert_eq!(app.shell.pins, moved);
                assert_eq!(app.options.get(1, pins::EDITOR), left);
                assert_eq!(app.options.get(pins::GLOBAL, "qt6ct"), right);
                app.options
                    .save(1, pins::EDITOR, Default::default())
                    .unwrap();
                app.options
                    .save(pins::GLOBAL, "qt6ct", Default::default())
                    .unwrap();
                drag(app, x, 110, 46, 110);
                assert_eq!(app.shell.pins.0[1], ["qt6ct"]);
                undo(app);
                assert_eq!(app.shell.pins, moved);
                println!("PASS bidirectional pin exchange, properties and single undo");
                drag(app, 46, 110, x, 40);
                assert!(app.shell.pins.0[1].is_empty());
                assert_eq!(app.shell.pins.0[pins::GLOBAL], ["qt6ct", pins::EDITOR]);
                // Also exercise a pre-existing pair of independent registrations.
                assert_eq!(
                    app.shell.pins.cells(pins::GLOBAL),
                    [pins::Cell::new(0, 1), pins::Cell::new(0, 0)]
                );
                std::fs::write(pins::path(), original).unwrap();
                app.shell.pins = pins::Pins::load(&pins::path()).unwrap();
                app.shell
                    .pins
                    .toggle(&pins::path(), 1, pins::EDITOR)
                    .unwrap();
                app.dirty = true;
                drag(app, x, 40, 46, 46);
                assert_eq!(app.shell.pins.0[pins::GLOBAL].len(), 2);
                println!("PASS move between Dock and Clip, retain duplicate");
                click(app, 46, 46, LEFT);
                assert_ne!(
                    app.control((30, 110).into()),
                    Some(shell::Control::Pin(1, 0))
                );
                click(app, 46, 46, LEFT);
                println!("PASS Clip menu, attach, duplicate and collapse");
                assert_eq!(app.shell.pins.0[1], [pins::EDITOR]);
            }
            9 => {
                assert_eq!(
                    app.control((30, 110).into()),
                    Some(shell::Control::Pin(1, 0))
                );
                assert_eq!(app.shell.pins.0[pins::GLOBAL][1], "qt6ct");
                let x = app.shell.size.w - 40;
                drag(app, x, 102, x, 34);
                assert_eq!(
                    pins::Pins::load(&pins::path()).unwrap().0[pins::GLOBAL],
                    ["qt6ct", pins::EDITOR]
                );
                drag(app, x, 34, x, 102);
                drag(app, x, 60, 400, 300);
                assert!(app.shell.gesture.is_none());
                let p = first_icon(app);
                drag(app, p.x, p.y, 46, 175);
                assert_eq!(app.shell.pins.0[1], [pins::EDITOR, "qt6ct"]);
                drag(app, 30, 180, 30, 110);
                assert_eq!(app.shell.pins.0[1], ["qt6ct", pins::EDITOR]);
                click(app, 30, 110, RIGHT);
                let p = app.menu_target(shell::Control::UndoPin);
                click(app, p.x, p.y, LEFT);
                assert_eq!(app.shell.pins.0[1], [pins::EDITOR, "qt6ct"]);
                drag(app, 30, 180, 30, 110);
                for cancel in 0..4 {
                    click(app, 30, 110, RIGHT);
                    assert_eq!(
                        app.control((30, 155).into()),
                        Some(shell::Control::NewWindow)
                    );
                    let unpin = app.menu_target(shell::Control::Unpin);
                    let cancel_at = app.menu_target(shell::Control::Cancel);
                    assert_eq!(app.shell.pins.0[1], ["qt6ct", pins::EDITOR]);
                    match cancel {
                        0 => click(app, cancel_at.x, cancel_at.y, LEFT),
                        1 => click(app, 4, 4, LEFT),
                        2 => click(app, unpin.x, unpin.y, RIGHT),
                        _ => {
                            app.key(9u32.into(), KeyState::Pressed, time);
                            app.key(9u32.into(), KeyState::Released, time);
                        }
                    }
                    assert!(app.shell.menu.is_none());
                    assert_eq!(app.shell.pins.0[1], ["qt6ct", pins::EDITOR]);
                    assert_eq!(pins::Pins::load(&pins::path()).unwrap(), app.shell.pins);
                }
                click(app, 30, 110, RIGHT);
                let unpin = app.menu_target(shell::Control::Unpin);
                click(app, unpin.x, unpin.y, LEFT);
                assert_eq!(app.shell.pins.0[1], [pins::EDITOR]);
                assert_eq!(app.shell.pins.0[pins::GLOBAL], [pins::EDITOR, "qt6ct"]);
                println!("PASS Clip unpin confirmation and four cancel paths");
                println!("PASS reorder Dock, Clip, windows and cancel");
                // The existing qt6ct window would be raised on a left click.
                click(app, x, 130, RIGHT);
                assert_eq!(
                    app.control((x, 175).into()),
                    Some(shell::Control::NewWindow)
                );
                click(app, x, 175, LEFT);
            }
            10 => {
                if app.views.len() != 2 || app.views[1].window.bbox().size.w == 0 {
                    return false;
                }
                let id = app.views[1].app_id();
                if std::env::var_os("LATERSTEP_EXPECT_QT").is_some() {
                    assert_eq!(id, "qt6ct");
                } else {
                    assert!(id.to_ascii_lowercase().contains("zenity"));
                }
                assert_eq!(pins::canonical("LaterStepTestAlias".into()), "qt6ct");
                assert_eq!(pins::canonical("qt6ct.desktop".into()), "qt6ct");
                println!("PASS launcher {id}");
                app.views[1].close();
            }
            11 => {
                if app.views.len() != 1 {
                    return false;
                }
                shortcut(app, 65, true);
                click(app, 58, 8, RIGHT);
                assert_eq!(app.parked[2].len(), 1);
                assert!(app.views.is_empty());
                click(app, 58, 8, LEFT);
            }
            12 => {
                assert_eq!(app.workspace, 2);
                assert!(app.control((30, 110).into()).is_none());
                click(app, 8, 58, LEFT);
                shortcut(app, 65, true);
                let x = app.shell.size.w - 40;
                // Clear both pins through the confirmation menu, then move
                // from Clip to an empty Dock and append from the running row.
                for y in [40, 108] {
                    click(app, x, y, RIGHT);
                    click(app, x, y + if y == 108 { 195 } else { 165 }, LEFT);
                }
                assert!(app.shell.pins.0[pins::GLOBAL].is_empty());
                // Removing the first Clip pin leaves the second in its saved cell.
                assert_eq!(
                    app.control((30, 180).into()),
                    Some(shell::Control::Pin(1, 0))
                );
                let from = Pos::from((30, 180)).to_f64();
                app.motion(from, time);
                app.button(from, LEFT, ButtonState::Pressed, time);
                app.motion(Pos::from((x, 40)).to_f64(), time);
            }
            13 => {
                let x = app.shell.size.w - 40;
                assert!(app.shell.gesture.is_some());
                assert!(app.shell.pins.0[pins::GLOBAL].is_empty());
                app.button(
                    Pos::from((x, 40)).to_f64(),
                    LEFT,
                    ButtonState::Released,
                    time,
                );
                assert!(app.shell.pins.0[1].is_empty());
                assert_eq!(app.shell.pins.0[pins::GLOBAL], [pins::EDITOR]);
                let running = first_icon(app);
                drag(app, running.x, running.y, x, 40);
                assert_eq!(app.shell.pins.0[pins::GLOBAL], [pins::EDITOR, "qt6ct"]);
                assert_eq!(pins::Pins::load(&pins::path()).unwrap(), app.shell.pins);
                println!("PASS empty Dock, move from Clip, append and reload");
                let saved = app.shell.pins.0.clone();
                for cancel in 0..4 {
                    click(app, x, 130, RIGHT);
                    assert_eq!(app.control((x, 325).into()), Some(shell::Control::Unpin));
                    assert_eq!(app.shell.pins.0, saved);
                    assert_eq!(pins::Pins::load(&pins::path()).unwrap().0, saved);
                    match cancel {
                        0 => click(app, x, 295, LEFT),
                        1 => click(app, 4, 4, LEFT),
                        2 => click(app, x, 325, RIGHT),
                        _ => {
                            app.key(9u32.into(), KeyState::Pressed, time);
                            app.key(9u32.into(), KeyState::Released, time);
                        }
                    }
                    assert!(app.shell.menu.is_none());
                    assert_eq!(app.shell.pins.0, saved);
                }
                click(app, x, 130, RIGHT);
            }
            14 => {
                let x = app.shell.size.w - 40;
                assert_eq!(app.control((x, 325).into()), Some(shell::Control::Unpin));
                click(app, x, 325, LEFT);
                println!("PASS Dock unpin confirmation, cancel, outside, right click and Escape");
                assert_eq!(app.shell.pins.0[pins::GLOBAL], [pins::EDITOR]);
                assert!(app.shell.pins.0[1].is_empty());
                assert_eq!(pins::Pins::load(&pins::path()).unwrap(), app.shell.pins);
                println!("PASS pins, persistence, Clip isolation and send");
                let entries = &app.shell.apps;
                assert!(!entries.iter().any(|e| e.id == "laterstep-hidden"));
                assert_eq!(entries[0].id, "qt6ct");
                assert_eq!(apps::caption("qt6ct"), entries[0].name);
                let scale = app.shell.scale.ceil() as i32;
                for size in [22, 42] {
                    assert!(app.shell.icons.get("qt6ct", size * scale).is_some());
                }
                println!("PASS async catalog and cached menu and Dock icons");
                click(app, 120, 4, RIGHT);
                let pos = app.menu_target(shell::Control::Applications(0));
                click(app, pos.x, pos.y, LEFT);
                assert_eq!(
                    app.control((150, 44).into()),
                    Some(shell::Control::Group(0))
                );
                for key in ["Settings", "Utility", "Game"] {
                    let group = apps::GROUPS.iter().position(|g| g.0 == key).unwrap();
                    app.activate(shell::Control::Group(group), (120, 4).into(), time);
                    assert_eq!(
                        app.control((150, 44).into()) == Some(shell::Control::Launch(0)),
                        key != "Game"
                    );
                    click(app, 150, 14, LEFT);
                    assert_eq!(
                        app.control((150, 44).into()),
                        Some(shell::Control::Group(0))
                    );
                }
                println!("PASS category filters and back");
                click(app, 150, 44, LEFT);
            }
            15 => {
                assert_eq!(
                    app.control((150, 44).into()),
                    Some(shell::Control::Launch(0))
                );
                click(app, 150, 44, RIGHT);
                assert_eq!(app.shell.pins.0[pins::GLOBAL], [pins::EDITOR, "qt6ct"]);
                for pass in 0..2 {
                    click(app, 120, 4, RIGHT);
                    let pos = app.menu_target(shell::Control::Applications(0));
                    click(app, pos.x, pos.y, LEFT);
                    assert_eq!(
                        app.control((150, 44).into()),
                        Some(shell::Control::Group(0))
                    );
                    click(app, 150, 44, LEFT);
                    assert_eq!(app.shell.apps[0].id, "qt6ct");
                    if pass == 0 {
                        click(app, 150, 44, RIGHT);
                        assert_eq!(app.control((150, 209).into()), Some(shell::Control::Cancel));
                        click(app, 150, 209, LEFT);
                        assert_eq!(app.shell.pins.0[pins::GLOBAL], [pins::EDITOR, "qt6ct"]);
                    }
                }
                click(app, 150, 44, LEFT);
            }
            16 => {
                if app.views.len() != 1 || app.views[0].window.bbox().size.w == 0 {
                    return false;
                }
                println!("PASS application menu, hidden entry, theme icons, pin and launch");
                return true;
            }
            _ => {}
        }
        if self.stage > 0 {
            self.stage += 1;
            return false;
        }
        if app.views.len() != 2 || app.views.iter().any(|v| v.window.bbox().size.w == 0) {
            return false;
        }
        if let Some(size) = self.expected {
            println!(
                "actual {:?} expected {:?}",
                app.views[1].window.geometry().size,
                size
            );
            if app.views[1].window.geometry().size == size {
                println!(
                    "resize_to_submit_us={}",
                    self.resize_start.unwrap().elapsed().as_micros()
                );
                println!("PASS focus, move, resize {size:?}");
                let before = keyboard.current_focus();
                shortcut(app, 44, true);
                assert_ne!(before, keyboard.current_focus());
                shortcut(app, 44, true);
                assert_eq!(before, keyboard.current_focus());
                shortcut(app, 11, false);
                self.stage = 1;
                return false;
            }
            return false;
        }
        let original = app.views[1].surface.clone();
        app.key(64u32.into(), KeyState::Pressed, time);
        for code in [23u32, 9] {
            app.key(code.into(), KeyState::Pressed, time);
            app.key(code.into(), KeyState::Released, time);
            assert_eq!(app.views[1].surface, original);
            assert_eq!(app.switching.is_some(), code == 23);
        }
        app.key(64u32.into(), KeyState::Released, time);
        shortcut(app, 23, false);
        assert_eq!(app.views[0].surface, original);
        shortcut(app, 23, true);
        assert_eq!(app.views[1].surface, original);
        println!("PASS Alt+Tab, reverse and Escape");
        let v = &app.views[0];
        let start = v.origin;
        let surface = v.focus_target();
        let mut p = (start + v.window.geometry().loc + Pos::from((15, 15))).to_f64();
        println!(
            "two mapped windows {:?}, {:?}, hit {:?}",
            v.window.geometry(),
            app.views[1].window.geometry(),
            app.hit(p).map(|h| h.0)
        );

        assert_eq!(keyboard.current_focus(), Some(app.views[1].focus_target()));
        // XKB keycode for left Alt (evdev 56 + 8).
        let alt = |app: &mut App, state| {
            keyboard.input::<(), _>(
                app,
                64u32.into(),
                state,
                SERIAL_COUNTER.next_serial(),
                time,
                |_, _, _| FilterResult::Forward,
            )
        };
        alt(app, KeyState::Pressed);
        for button in [LEFT, RIGHT] {
            if button == RIGHT {
                self.resize_start = Some(std::time::Instant::now());
            }
            app.motion(p, time);
            app.button(p, button, ButtonState::Pressed, time);
            assert_eq!(keyboard.current_focus(), Some(surface.clone()));
            p += Point::from((24., 16.));
            app.motion(p, time);
            app.button(p, button, ButtonState::Released, time);
            assert_eq!(app.views[1].origin, start + Pos::from((24, 16)));
        }
        alt(app, KeyState::Released);
        let size = app.views[1].window.geometry().size;
        self.expected = Some((size.w + 24, size.h + 16).into());
        false
    }
}

impl Check {
    pub fn x11(&mut self, app: &mut App, time: u32) -> bool {
        if !self.repeated && std::env::var_os("LATERSTEP_X11_LAZY_TEST").is_some() {
            if time < 600 {
                return false;
            }
            assert!(app.x11.wm.is_none());
            self.repeated = true;
            let i = app
                .shell
                .apps
                .iter()
                .position(|e| e.id == "laterstep-unknown.desktop")
                .expect("desktop ID in menu");
            assert_eq!(apps::caption(&app.shell.apps[i].id), "Test X11");
            assert_eq!(
                pins::canonical("laterstep-unknown.desktop.desktop".into()),
                app.shell.apps[i].id
            );
            app.activate(shell::Control::Launch(i), (100, 100).into(), time);
            println!("PASS launch ID ending in .desktop");
        }
        if std::env::var_os("LATERSTEP_SNAP_TEST").is_some() {
            return self.snap_window(app, time);
        }
        let ready = app
            .views
            .iter()
            .all(|v| v.window.x11_surface().is_some() && v.window.bbox().size.w > 0);
        if !ready {
            return false;
        }
        let k = app.seat.get_keyboard().unwrap();
        match self.stage {
            0 if app.views.len() == 2 => {
                if std::env::var_os("LATERSTEP_GROUP_TEST").is_some() {
                    app.check_minimized_groups(time);
                    return true;
                }
                if std::env::var_os("LATERSTEP_SWITCH_LOAD").is_some() {
                    let windows: Vec<_> = app.views.iter().map(|v| v.surface.clone()).collect();
                    assert_eq!(app.workspace, 0);
                    for _ in 0..500 {
                        app.perform(workspace::Action::Switch(1), time);
                        assert_eq!(app.workspace, 1);
                        assert!(app.views.is_empty());
                        app.perform(workspace::Action::Switch(0), time);
                        assert_eq!(app.workspace, 0);
                        assert!(app.views.iter().map(|v| &v.surface).eq(&windows));
                    }
                    println!("PASS 1000 workspace switches with two X11 windows");
                    return true;
                }
                if std::env::var_os("LATERSTEP_PLACEMENT_TEST").is_some() {
                    app.check_placement(time);
                    return true;
                }
                if std::env::var_os("LATERSTEP_PIN_MENU_TEST").is_some() {
                    let id = "laterstep-unknown.desktop";
                    for scope in [pins::GLOBAL, 0] {
                        app.shell.pins.toggle(&pins::path(), scope, id).unwrap();
                    }
                    let first = app.views[0].window.clone();
                    let point = (app.shell.size.w - 34, 102).into();
                    app.activate(shell::Control::PinMenu(pins::GLOBAL, 1), point, time);
                    let list = Pos::from((point.x, point.y + 75));
                    assert_eq!(app.control(list), Some(shell::Control::PinWindows(0)));
                    app.activate(shell::Control::PinWindows(0), list, time);
                    let top = Pos::from((list.x, list.y + 45));
                    assert_eq!(app.control(top), Some(shell::Control::PickWindow(0)));
                    app.menu_key(113, time);
                    assert_eq!(app.control(list), Some(shell::Control::PinWindows(0)));
                    app.activate(shell::Control::PinWindows(0), list, time);
                    assert_eq!(app.control(top), Some(shell::Control::PickWindow(0)));
                    app.activate(shell::Control::PickWindow(0), top, time);
                    assert_eq!(app.views.last().unwrap().window, first);
                    println!("PASS pin window list and selection");
                    app.perform(workspace::Action::Minimize, time);
                    let x = app.shell.size.w - 34;
                    for col in [x, 34] {
                        let p = Pos::from((col, 102));
                        app.motion(p.to_f64(), time);
                        app.button(p.to_f64(), RIGHT, ButtonState::Pressed, time);
                        app.button(p.to_f64(), RIGHT, ButtonState::Released, time);
                        let q = Pos::from((col, 147));
                        assert_eq!(app.control(q), Some(shell::Control::NewWindow));
                        app.motion(q.to_f64(), time);
                        app.button(q.to_f64(), LEFT, ButtonState::Pressed, time);
                        app.button(q.to_f64(), LEFT, ButtonState::Released, time);
                        assert_eq!(app.minimized[0].len(), 1);
                    }
                    self.stage = 5;
                    return false;
                }
                let order: Vec<_> = app.views.iter().map(View::focus_target).collect();
                let click = |app: &mut App, p: Pos, b| {
                    app.motion(p.to_f64(), time);
                    app.button(p.to_f64(), b, ButtonState::Pressed, time);
                    app.button(p.to_f64(), b, ButtonState::Released, time);
                };
                if std::env::var_os("LATERSTEP_X11_LAZY_TEST").is_some() {
                    let id = "laterstep-unknown.desktop";
                    app.shell
                        .pins
                        .toggle(&pins::path(), pins::GLOBAL, id)
                        .unwrap();
                    let pos = Pos::from((app.shell.size.w - 34, 102));
                    let rect = app.views[0].rect();
                    app.perform(workspace::Action::Minimize, time);
                    app.perform(workspace::Action::Minimize, time);
                    assert!(app.window_for_pin("other-app").is_none());
                    assert_eq!(app.control(pos), Some(shell::Control::Pin(pins::GLOBAL, 1)));
                    click(app, pos, LEFT);
                    assert_eq!(app.views.len(), 1);
                    assert_eq!(app.views[0].rect(), rect);
                    assert_eq!(k.current_focus(), Some(order[0].clone()));
                    click(app, pos, LEFT);
                    assert_eq!(app.views.len(), 2);
                    assert_eq!(k.current_focus(), Some(order[1].clone()));
                    assert_eq!(app.window_for_pin(id), Some(shell::Control::Raise(0, 1)));
                    app.perform(workspace::Action::Switch(1), time);
                    assert_eq!(app.window_for_pin(id), Some(shell::Control::Raise(0, 1)));
                    app.activate(shell::Control::Pin(pins::GLOBAL, 1), pos, time);
                    assert_eq!(app.workspace, 0);
                    assert_eq!(k.current_focus(), Some(order[1].clone()));
                    println!("PASS Dock raises existing X11 window across workspaces");
                    app.shell
                        .pins
                        .toggle(&pins::path(), pins::GLOBAL, id)
                        .unwrap();
                    app.dirty = true;
                    println!(
                        "PASS Dock restore X11 class, last minimized first and original geometry"
                    );
                }
                click(app, (45, 45).into(), RIGHT);
                let menu = Pos::from((110, 45 + 5 * shell::H + 10));
                assert_eq!(app.control(menu), Some(shell::Control::Desktop));
                click(app, menu, LEFT);
                assert!(app.views.is_empty() && k.current_focus().is_none());
                app.perform(workspace::Action::Switch(1), time);
                assert_eq!(app.desktop_label(), crate::i18n::tr("デスクトップを表示"));
                app.perform(workspace::Action::Switch(0), time);
                for (code, state) in [
                    (133, KeyState::Pressed),
                    (40, KeyState::Pressed),
                    (40, KeyState::Released),
                    (133, KeyState::Released),
                ] {
                    app.key((code as u32).into(), state, time);
                }
                assert_eq!(
                    app.views.iter().map(View::focus_target).collect::<Vec<_>>(),
                    order
                );
                assert_eq!(k.current_focus(), Some(order[1].clone()));
                app.perform(workspace::Action::Minimize, time);
                let corner = Pos::from((app.shell.size.w - 1, app.shell.size.h - 1));
                for i in 0..5 {
                    app.edge_motion(
                        corner.to_f64(),
                        Some((corner.to_f64(), (5., 5.).into())),
                        time + i * 10,
                    );
                }
                assert_eq!(app.control(corner), Some(shell::Control::Desktop));
                assert_eq!(app.views.len(), 1);
                click(app, corner, LEFT);
                assert_eq!(app.minimized[0].len(), 2);
                app.perform(workspace::Action::Desktop, time);
                assert_eq!(app.views.len(), 1);
                app.perform(workspace::Action::Restore, time);
                println!("PASS desktop Clip, Super+D, corner and prior minimization");
                let first = &app.views[0];
                let x = first.window.x11_surface().unwrap();
                assert_ne!(
                    x.window_id(),
                    app.views[1].window.x11_surface().unwrap().window_id()
                );
                assert_eq!(x.title(), "First");
                println!(
                    "X11 paired {:?} {:?}",
                    first.window.geometry(),
                    app.views[1].window.geometry()
                );
                let origin = first.origin;
                let p = (origin + Pos::from((30, -12))).to_f64();
                let end = p + Point::from((24., 20.));
                app.button(p, LEFT, ButtonState::Pressed, time);
                app.motion(end, time);
                app.button(end, LEFT, ButtonState::Released, time);
                assert_eq!(app.views[1].origin, origin + Pos::from((24, 20)));
                assert_eq!(k.current_focus(), Some(app.views[1].focus_target()));
                {
                    use smithay::xwayland::xwm::XwmHandler;
                    let first = app.views[1].window.x11_surface().unwrap().clone();
                    let other = app.views[0].window.x11_surface().unwrap().clone();
                    let start = app.views[1].origin;
                    let click = (start + Pos::from((40, 35))).to_f64();
                    app.button(click, LEFT, ButtonState::Pressed, time);
                    XwmHandler::move_request(app, other.xwm_id().unwrap(), other, 0);
                    assert!(app.drag.is_none());
                    let id = first.xwm_id().unwrap();
                    XwmHandler::move_request(app, id, first.clone(), 3);
                    assert!(app.drag.is_none());
                    XwmHandler::move_request(app, id, first.clone(), 1);
                    let to = click + Point::from((15., 12.));
                    app.motion(to, time);
                    app.button(to, LEFT, ButtonState::Released, time);
                    assert_eq!(app.views[1].origin, start + Pos::from((15, 12)));
                    assert!(!app.seat.get_pointer().unwrap().is_grabbed());
                    XwmHandler::move_request(app, id, first.clone(), 0);
                    assert!(app.drag.is_none());
                    app.button(to, LEFT, ButtonState::Pressed, time);
                    XwmHandler::move_request(app, id, first, 0);
                    assert!(app.drag.is_some());
                    app.button(to, LEFT, ButtonState::Released, time);
                    assert!(app.drag.is_none());
                    self.origin = Some(app.views[1].origin);
                    println!("PASS X11 move request and reject unrelated window");
                }
                let p = (app.views[1].origin + Pos::from((70, 60))).to_f64();
                app.key(64u32.into(), KeyState::Pressed, time);
                app.button(p, RIGHT, ButtonState::Pressed, time);
                let end = p + Point::from((20., 12.));
                app.motion(end, time);
                app.button(end, RIGHT, ButtonState::Released, time);
                app.key(64u32.into(), KeyState::Released, time);
                self.stage = 1;
            }
            // X11 position notifications and Wayland buffer commits can arrive
            // in either order. Check both against the original requested move.
            1 if app.views.len() == 2
                && Some(app.views[1].origin) == self.origin
                && app.views[1].window.bbox().size == Size::from((260, 132)) =>
            {
                assert_eq!(app.views[0].window.bbox().size, Size::from((260, 140)));
                let v = &app.views[1];
                let x = v.window.x11_surface().unwrap().clone();
                smithay::xwayland::xwm::XwmHandler::maximize_request(app, x.xwm_id().unwrap(), x);
                self.stage = 3;
            }
            3 if app.views[1].window.bbox().size.w == app.areas[0].size.w - 4 => {
                use smithay::xwayland::xwm::XwmHandler;
                let x = app.views[1].window.x11_surface().unwrap().clone();
                let id = x.xwm_id().unwrap();
                XwmHandler::minimize_request(app, id, x.clone());
                assert_eq!(app.views.len(), 1);
                assert_eq!(k.current_focus(), Some(app.views[0].focus_target()));
                XwmHandler::unminimize_request(app, id, x.clone());
                assert!(app.views[1].saved.is_some());
                XwmHandler::unmaximize_request(app, id, x);
                self.stage = 4;
            }
            4 if app.views[1].window.bbox().size == Size::from((260, 132))
                && Some(app.views[1].origin) == self.origin =>
            {
                assert_eq!(
                    app.views[1].window.x11_surface().unwrap().geometry().loc,
                    self.origin.unwrap()
                );
                println!("PASS X11 maximize, minimize and restore");
                app.perform(workspace::Action::Send(1), time);
                assert_eq!(app.views.len(), 1);
                assert_eq!(app.parked[1].len(), 1);
                app.perform(workspace::Action::Switch(1), time);
                app.views[0].close();
                self.stage = 2;
            }
            5 if app.views.len() == 3 => {
                assert_eq!(
                    app.views
                        .iter()
                        .filter(|v| v.title() == "NewWindow")
                        .count(),
                    2
                );
                assert_eq!(app.minimized[0].len(), 1);
                assert_eq!(pins::Pins::load(&pins::path()).unwrap(), app.shell.pins);
                println!(
                    "PASS rootless Dock and Clip new-window actions preserve minimized window"
                );
                return true;
            }
            2 if app.views.is_empty() => {
                app.perform(workspace::Action::Switch(0), time);
                assert_eq!(app.views.len(), 1);
                assert_eq!(app.views[0].window.x11_surface().unwrap().title(), "Second");
                println!("PASS rootless two windows, focus, move, resize, workspace and close");
                return true;
            }
            _ => {}
        }
        false
    }
}

impl Check {
    fn csd(&mut self, app: &mut App, time: u32) -> bool {
        if time < self.next {
            return false;
        }
        let Some(v) = app.views.last() else {
            return false;
        };
        let g = v.window.geometry();
        if g.size.w < 240 || g.size.h < 100 {
            return false;
        }
        let ptr = app.seat.get_pointer().unwrap();
        self.next = time + 140;
        match self.stage {
            0 => {
                println!("CSD {} {:?} {:?}", v.app_id(), g, v.origin);
                self.origin = Some(v.origin);
                self.press = Some(v.origin + g.loc + Pos::from((g.size.w / 2, 22)));
                self.next = time + 500;
            }
            1 => {
                let p = self.press.unwrap().to_f64();
                app.motion(p, time);
                app.button(p, LEFT, ButtonState::Pressed, time);
                let surface = app.views.last().unwrap().surface.clone();
                app.client_drag(&surface, Some(SERIAL_COUNTER.next_serial()), None);
                assert!(app.drag.is_none(), "invalid serial accepted");
            }
            2 | 3 => {
                let n = self.stage as i32 - 1;
                app.motion(
                    (self.press.unwrap() + Pos::from((24 * n, 16 * n))).to_f64(),
                    time,
                );
            }
            4 => {
                let origin = self.origin.unwrap();
                assert!(app.drag.is_some(), "no move request from title bar");
                assert_eq!(v.origin, origin + Pos::from((48, 32)));
                let p = (self.press.unwrap() + Pos::from((48, 32))).to_f64();
                app.button(p, LEFT, ButtonState::Released, time);
                assert!(app.drag.is_none() && !ptr.is_grabbed());
                app.motion(p + Point::from((30., 30.)), time);
                assert_eq!(
                    app.views.last().unwrap().origin,
                    origin + Pos::from((48, 32))
                );
                if !self.repeated {
                    self.repeated = true;
                    self.stage = 0;
                    return false;
                }
                println!("PASS client title drag and release");
                return true;
            }
            _ => unreachable!(),
        }
        self.stage += 1;
        false
    }
}

impl Check {
    fn edges(&mut self, app: &mut App, time: u32) -> bool {
        if time < self.next {
            return false;
        }
        let Some(v) = app.views.last() else {
            return false;
        };
        let g = v.window.geometry();
        if g.size.w < 240 || g.size.h < 100 {
            return false;
        }
        if self.stage == 0 {
            println!("resize test {} decorated={}", v.app_id(), v.decorated());

            self.next = time + 500;
            self.stage = 1;
            return false;
        }
        if let Some(size) = self.expected {
            if v.anchor.is_some() {
                return false;
            }
            assert_eq!(g.size, size);
            assert_eq!(v.origin + g.loc, self.origin.unwrap());
            assert!(!v.top().current_state().states.contains(smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State::Resizing));
            self.expected = None;
        }
        let Some(&edge) = resize::EDGES.get(self.stage as usize - 1) else {
            println!("PASS eight resize directions and opposite anchors");
            return true;
        };
        let (x, y) = resize::direction(edge);
        let title = if v.decorated() { shell::H } else { 0 };
        let axis = |d: i32, len: i32| match d {
            -1 => -1,
            1 => len,
            _ => len / 2,
        };
        // Large windows can extend beyond a scaled output. Keep the tested
        // handle on screen and clear of the Dock and Clip.
        let offset = Pos::from((axis(x, g.size.w), axis(y, g.size.h + title) - title));
        let p = v.origin + g.loc + offset;
        let screen = app.areas[0].size;
        let p = Pos::from((p.x.clamp(100, screen.w - 100), p.y.clamp(16, screen.h - 16)));
        let loc = p - offset;
        app.views.last_mut().unwrap().relocate(loc - g.loc);
        println!("test edge={edge:?} at {p:?}");
        app.motion(p.to_f64(), time);
        assert_eq!(app.resize_edge(), Some(edge));
        app.button(p.to_f64(), LEFT, ButtonState::Pressed, time);
        let end = p + Pos::from((8 * x, 8 * y));
        app.motion(end.to_f64(), time);
        assert_eq!(app.resize_edge(), Some(edge));
        app.button(end.to_f64(), LEFT, ButtonState::Released, time);
        self.expected = Some((g.size.w + x.abs() * 8, g.size.h + y.abs() * 8).into());
        self.origin =
            Some(loc + Pos::from((if x < 0 { -8 } else { 0 }, if y < 0 { -8 } else { 0 })));
        self.stage += 1;
        self.next = time + 150;
        false
    }
}

impl Check {
    // Press in the middle, where only the toolkit can initiate a resize.
    fn client_resize(&mut self, app: &mut App, time: u32) -> bool {
        if time < self.next {
            return false;
        }
        let Some(v) = app.views.last() else {
            return false;
        };
        let g = v.window.geometry();
        if g.size.w < 100 {
            return false;
        }
        let qt = std::env::var("LATERSTEP_CLIENT_RESIZE").unwrap() == "qt";
        self.next = time + 200;
        match self.stage {
            0 => {
                self.next = time + 500;
            }
            1 | 4 => {
                let p = v.origin + g.loc + Pos::from((g.size.w / 2, g.size.h / 2));
                self.press = Some(p);
                self.origin = Some(v.origin + g.loc);
                let size = if self.stage == 1 {
                    if qt {
                        (440, 340)
                    } else {
                        (460, 360)
                    }
                } else {
                    (320, 240)
                };
                self.expected = Some(size.into());
                app.motion(p.to_f64(), time);
                app.button(p.to_f64(), LEFT, ButtonState::Pressed, time);
            }
            2 | 5 => {
                assert_eq!(app.resize_edge(), Some(resize::Edge::BottomRight));
                let delta = if self.stage == 2 { 60 } else { -300 };
                let end = (self.press.unwrap() + Pos::from((delta, delta))).to_f64();
                app.motion(end, time);
                app.button(end, LEFT, ButtonState::Released, time);
            }
            3 | 6 => {
                if v.anchor.is_some() {
                    return false;
                }
                println!("client size {:?}", g.size);
                assert_eq!(Some(g.size), self.expected);
                assert_eq!(Some(v.origin + g.loc), self.origin);
                assert!(!app.seat.get_pointer().unwrap().is_grabbed());
                if self.stage == 6 {
                    println!("PASS toolkit resize and size limits");
                    return true;
                }
            }
            _ => unreachable!(),
        }
        self.stage += 1;
        false
    }
}

impl Check {
    fn fullscreen(&mut self, app: &mut App, time: u32, video: bool) -> bool {
        use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State;
        if time < self.next {
            return false;
        }
        let Some(v) = app.views.last() else {
            return false;
        };
        let r = v.rect();
        if r.size.w < 240 || v.anchor.is_some() {
            return false;
        }
        let full = v.window.x11_surface().map_or_else(
            || v.top().current_state().states.contains(State::Fullscreen),
            |x| x.is_fullscreen(),
        );
        let area = *app.areas.last().unwrap();
        let normal = Some(r.loc) == self.origin && Some(r.size) == self.expected;
        if video && self.stage == 0 && !self.repeated && v.title().contains("VideoReady") {
            self.repeated = true;
            self.next = time + 800;
            return false;
        }
        if video
            && !v.title().contains(if self.stage == 1 {
                "VideoPlaying"
            } else {
                "VideoReady"
            })
        {
            return false;
        }
        match self.stage {
            0 => {
                self.origin = Some(r.loc);
                self.expected = Some(r.size);
            }
            1 | 4 => {
                if !full || r != area {
                    return false;
                }
                assert!(
                    v.fullscreen() && !v.decorated() && v.allowed(resize::Edge::Left).is_none()
                );
                let hidden = app.hidden_panels();
                assert!(hidden.dock);
                assert_eq!(hidden.clip, app.areas.len() == 1);
                assert_eq!(hidden.running, app.areas.len() == 1);
                assert_eq!(
                    app.seat.get_keyboard().unwrap().current_focus(),
                    Some(v.focus_target())
                );
                assert_eq!(v.saved.is_some(), self.stage == 4);
            }
            2 | 6 => {
                if full || v.fullscreen() || v.saved.is_some() || !normal {
                    return false;
                }
                if video || self.stage == 6 {
                    println!("PASS fullscreen and restore video={video}");
                    return true;
                }
            }
            3 | 5 => {
                if full
                    || v.fullscreen()
                    || v.saved.is_none()
                    || r != window_state::work_area(
                        &app.areas,
                        0,
                        v.decorated(),
                        app.reservations(&app.areas),
                    )
                {
                    return false;
                }
            }
            _ => unreachable!(),
        }
        println!("fullscreen step={} rect={r:?}", self.stage);
        let p = (r.loc + Pos::from((r.size.w / 2, r.size.h / 2))).to_f64();
        app.motion(p, time);
        app.button(p, LEFT, ButtonState::Pressed, time);
        app.button(p, LEFT, ButtonState::Released, time);
        self.next = time + 400;
        self.stage += 1;
        false
    }
    fn window_state(&mut self, app: &mut App, time: u32) -> bool {
        use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State;
        let key = |app: &mut App, code: u32| {
            for (k, s) in [
                (64, KeyState::Pressed),
                (code, KeyState::Pressed),
                (code, KeyState::Released),
                (64, KeyState::Released),
            ] {
                app.key(k.into(), s, time);
            }
        };
        let click = |app: &mut App, p: Pos| {
            app.motion(p.to_f64(), time);
            app.button(p.to_f64(), LEFT, ButtonState::Pressed, time);
            app.button(p.to_f64(), LEFT, ButtonState::Released, time);
        };
        if time < self.next {
            return false;
        }
        if self.stage == 3 {
            if !app.views.is_empty() {
                return false;
            }
            assert!(app.seat.get_keyboard().unwrap().current_focus().is_none());
            assert_eq!(app.minimized[0].len(), 1);
            key(app, 11);
            if app.preferences.current.panels == edge::Mode::Auto {
                app.perform(workspace::Action::Panels, time);
            }
            let p = first_icon(app);
            assert_eq!(app.control(p), Some(shell::Control::Raise(0, 0)));
            click(app, p);
            assert_eq!(app.workspace, 0);
            assert!(app.views.last().unwrap().saved.is_some());
            assert!(app.minimized[0].is_empty());
            if app.views[0].app_id() == "org.laterstep.WindowStateProbe" {
                let id = app.views[0].app_id();
                let surface = app.views[0].surface.clone();
                app.shell
                    .pins
                    .toggle(&pins::path(), pins::GLOBAL, &id)
                    .unwrap();
                app.perform(workspace::Action::Minimize, time);
                app.perform(workspace::Action::Switch(1), time);
                app.perform(workspace::Action::Panels, time);
                let pos = Pos::from((app.shell.size.w - 34, 102));
                assert_eq!(app.control(pos), Some(shell::Control::Pin(pins::GLOBAL, 1)));
                click(app, pos);
                assert_eq!(app.workspace, 0);
                assert!(app.minimized[0].is_empty());
                assert_eq!(app.views[0].surface, surface);
                assert!(app.views[0].saved.is_some());
                app.shell
                    .pins
                    .toggle(&pins::path(), pins::GLOBAL, &id)
                    .unwrap();
                app.shell.pins.toggle(&pins::path(), 0, &id).unwrap();
                app.perform(workspace::Action::Minimize, time);
                app.perform(workspace::Action::Panels, time);
                let clip = Pos::from((34, 102));
                assert_eq!(app.control(clip), Some(shell::Control::Pin(0, 0)));
                click(app, clip);
                assert!(app.minimized[0].is_empty());
                assert_eq!(app.views[0].surface, surface);
                assert!(app.views[0].saved.is_some());
                app.shell.pins.toggle(&pins::path(), 0, &id).unwrap();
                println!("PASS Clip restore Wayland maximized");
                app.dirty = true;
                println!("PASS Dock restore Wayland across workspaces, maximized");
            }
            self.next = time + 200;
            self.stage = 4;
            return false;
        }
        let Some(v) = app.views.last() else {
            return false;
        };
        let r = v.rect();
        if r.size.w < 240 || v.anchor.is_some() {
            return false;
        }
        let client = v.app_id() == "org.laterstep.WindowStateProbe";
        let bar = |n| {
            let offset = shell::H * n + 15;
            r.loc
                + Pos::from((
                    if appearance::desktop().left {
                        offset
                    } else {
                        r.size.w - offset
                    },
                    -15,
                ))
        };
        let initial_max = std::env::var_os("LATERSTEP_START_MAXIMIZED").is_some();
        if initial_max && !v.decorated() {
            return false;
        }
        if v.decorated() {
            for (n, action) in [
                (0, shell::Control::Close(0)),
                (1, shell::Control::Maximize(0)),
                (2, shell::Control::Minimize(0)),
            ] {
                assert!(app.areas.iter().any(|a| a.contains(bar(n))));
                assert_eq!(app.control(bar(n)), Some(action));
            }
        }
        match self.stage {
            0 => {
                if initial_max {
                    assert!(v.saved.is_some());
                    click(app, bar(1));
                }
                self.next = time + 500;
            }
            1 => {
                if app.preferences.current.panels == edge::Mode::Overlap {
                    let origin = v.origin;
                    let size = app.areas[0].size;
                    let offset = v.window.geometry().loc;
                    let cases = [
                        (
                            (size.w - 36, 46),
                            (size.w - 1, 100),
                            (10., 0.),
                            shell::Control::Pin(pins::GLOBAL, 0),
                        ),
                        ((46, 46), (0, 100), (-10., 0.), shell::Control::Clip),
                        (
                            (46, size.h - 46),
                            (100, size.h - 1),
                            (0., 10.),
                            shell::Control::Raise(0, 0),
                        ),
                    ];
                    for (loc, corner, delta, action) in cases {
                        let pos = Pos::from(loc);
                        assert_eq!(app.control(pos), Some(action));
                        app.views[0].relocate(pos - Pos::from((40, 30)) - offset);
                        app.dirty = true;
                        assert_eq!(app.control(pos), None);
                        assert!(app.hit(pos.to_f64()).is_some());
                        let edge = Pos::from(corner).to_f64();
                        for i in 0..5 {
                            app.edge_motion(edge, Some((edge, delta.into())), time + i * 10);
                        }
                        if app.preferences.current.dwell {
                            std::thread::sleep(std::time::Duration::from_millis(360));
                            app.expire_reveal(time + 360);
                        }
                        assert_eq!(app.control(pos), Some(action));
                        app.edge_motion((300., 300.).into(), None, time + 400);
                        assert_eq!(app.control(pos), None);
                        app.views[0].relocate(origin);
                        app.dirty = true;
                        assert_eq!(app.control(pos), Some(action));
                    }
                    println!("PASS window over all panels, edge reveal and uncover");
                }
                let v = &app.views[0];
                self.origin = Some(r.loc);
                self.expected = Some(r.size);
                println!("normal {} {r:?}", v.app_id());
                if client {
                    click(app, r.loc + Pos::from((100, 100)));
                } else if v.decorated() {
                    click(app, bar(1));
                } else {
                    key(app, 76);
                }
            }
            2 if v.saved.is_none() => return false,
            2 => {
                println!("maximized {r:?}");
                assert!(v.top().current_state().states.contains(State::Maximized));
                let margin = if app.preferences.current.panels == edge::Mode::Always {
                    70
                } else {
                    2
                };
                assert_eq!(r.loc.x, margin);
                assert_eq!(r.size.w, app.areas[0].size.w - 2 * margin);
                assert_eq!(r.loc.y + r.size.h, app.areas[0].size.h - margin);
                assert!(v.allowed(resize::Edge::Right).is_none());
                if app.areas.len() == 1 {
                    assert_eq!(
                        app.clock_timeout().is_some(),
                        app.preferences.current.panels == edge::Mode::Always
                    );
                }
                let decorated = v.decorated();
                check_reveal(app, time);
                assert_eq!(app.views[0].rect(), r);
                if client {
                    click(app, r.loc + Pos::from((100, 100)));
                } else if decorated {
                    click(app, bar(2));
                } else {
                    key(app, 75);
                }
            }
            4 => {
                assert_eq!(
                    app.seat.get_keyboard().unwrap().current_focus(),
                    Some(v.focus_target())
                );
                assert!(v.top().current_state().states.contains(State::Maximized));
                if client {
                    click(app, r.loc + Pos::from((100, 100)));
                } else if v.decorated() {
                    click(app, bar(1));
                } else {
                    key(app, 76);
                }
            }
            _ if v.saved.is_some() => return false,
            _ => {
                println!("restored {r:?}");
                assert!(!v.top().current_state().states.contains(State::Maximized));
                assert_eq!(Some(r.loc), self.origin);
                assert_eq!(Some(r.size), self.expected);
                key(app, 75);
                key(app, 71);
                assert_eq!(app.views.last().unwrap().rect(), r);
                println!("PASS maximize, minimize, restore from lower left");
                return true;
            }
        }
        self.stage += 1;
        false
    }
}

fn check_reveal(app: &mut App, time: u32) {
    use shell::Control;
    let size = app.areas[0].size;
    let right = size.w - 1;
    let bottom = size.h - 1;
    let checks = [
        (
            (right, 100),
            (10., 0.),
            (right - 30, 30),
            Control::Pin(pins::GLOBAL, 0),
        ),
        (
            (100, bottom),
            (0., 10.),
            (46, bottom - 40),
            Control::Raise(0, 0),
        ),
        ((0, 100), (-10., 0.), (30, 22), Control::Clip),
    ];
    let always = app.preferences.current.panels == edge::Mode::Always;
    for (corner, delta, position, control) in checks {
        let p = Pos::from(corner).to_f64();
        assert_eq!(app.control(position.into()) == Some(control), always);
        app.edge_motion(p, Some(((200., 200.).into(), delta.into())), time);
        assert!(app.reveal.shown.is_none());
        for i in 1..=5 {
            app.edge_motion(p, Some((p, delta.into())), time + i * 10);
        }
        if app.preferences.current.dwell && !always {
            assert!(app.reveal.shown.is_none());
            assert!(app.reveal.timeout().is_some());
            std::thread::sleep(std::time::Duration::from_millis(360));
            app.expire_reveal(time + 360);
        }
        assert_eq!(app.control(position.into()), Some(control));
        for (_, _, other, action) in checks {
            if action != control && !always {
                assert_ne!(app.control(other.into()), Some(action));
            }
        }
        app.edge_motion(Pos::from(position).to_f64(), None, time + 400);
        assert_eq!(app.control(position.into()), Some(control));
        app.edge_motion((300., 300.).into(), None, time + 410);
        assert_eq!(app.control(position.into()) == Some(control), always);
    }
    if !always {
        for code in [64u32, 50, 65] {
            app.key(code.into(), KeyState::Pressed, time);
        }
        for code in [65u32, 50, 64] {
            app.key(code.into(), KeyState::Released, time);
        }
        for (_, _, position, control) in checks {
            assert_eq!(app.control(position.into()), Some(control));
        }
        app.key(9u32.into(), KeyState::Pressed, time);
        app.key(9u32.into(), KeyState::Released, time);
        assert!(!app.reveal.all);
        let p = (0., 100.).into();
        app.edge_motion(p, None, time);
        assert!(app.reveal.timeout().is_some());
        app.edge_motion((300., 300.).into(), None, time + 10);
        assert!(app.reveal.timeout().is_none());
    }
    println!(
        "PASS panel visibility, input and reveal {:?}",
        app.preferences.current.panels
    );
}

impl Check {
    fn power_menu(&self, app: &mut App, time: u32, mode: &str) {
        use power::Action::*;
        use shell::Control;
        let x = app.shell.size.w - 40;
        let click = |app: &mut App, x: i32, y: i32| {
            let p = Pos::from((x, y)).to_f64();
            app.motion(p, time);
            app.button(p, LEFT, ButtonState::Pressed, time);
            app.button(p, LEFT, ButtonState::Released, time);
        };
        let open = |app: &mut App| {
            click(app, x, 20);
            let pos = app.menu_target(Control::PowerMenu);
            click(app, pos.x, pos.y);
        };
        open(app);
        let power = app.menu_target(Control::PowerMenu);
        let logout = app.menu_target(Control::AskPower(Logout));
        assert_eq!(app.control(logout), Some(Control::AskPower(Logout)));
        assert_eq!(
            app.control(logout + Pos::from((0, shell::H))),
            Some(Control::Dismiss)
        );
        for key in [9, 113] {
            app.menu_key(key, time);
            app.menu_target(Control::Devices);
            assert_eq!(app.menu_target(Control::PowerMenu), power);
            click(app, power.x, power.y);
        }
        click(app, power.x, power.y);
        app.menu_target(Control::Devices);
        for item in [shell::status::Item::Network, shell::status::Item::Bluetooth] {
            let pos = app.menu_target(Control::Status(item));
            click(app, pos.x, pos.y);
            assert_eq!(app.menu_target(Control::Dismiss).y, pos.y + shell::H / 2);
            app.menu_key(113, time);
            assert_eq!(app.menu_target(Control::Status(item)), pos);
        }
        click(app, 4, 4);
        app.power.direct = true;
        for (row, action) in [Suspend, Logout, Reboot, PowerOff].into_iter().enumerate() {
            let y = power.y - (3 - row as i32) * shell::H;
            for cancel in 0..4 {
                open(app);
                assert_eq!(app.menu_target(Control::PowerMenu), power);
                let pos = app.menu_target(Control::AskPower(action));
                assert_eq!(pos.y, y);
                assert!(pos.x > power.x);
                let x = pos.x;
                assert_eq!(app.control((x, y).into()), Some(Control::AskPower(action)));
                click(app, x, y);
                assert_eq!(
                    app.control((x, y + 105).into()),
                    Some(Control::ConfirmPower(action))
                );
                if cancel == 1 {
                    for (dy, highlighted) in [
                        (75, [true, false, true, false]),
                        (45, [true, false, false, false]),
                        (105, [true, false, false, true]),
                        (-5, [true, false, false, false]),
                    ] {
                        app.motion(Pos::from((x, y + dy)).to_f64(), time);
                        assert_eq!(
                            app.menu_highlights(),
                            highlighted,
                            "{action:?} y offset {dy}"
                        );
                    }
                }
                match cancel {
                    0 => click(app, x, y),
                    1 => click(app, x, y + 75),
                    2 => click(app, 4, 4),
                    _ => {
                        app.key(9u32.into(), KeyState::Pressed, time);
                        app.key(9u32.into(), KeyState::Released, time);
                    }
                }
                assert!(app.shell.menu.is_none());
                assert!(!app.process_power() && !app.lock.requested);
            }
        }
        let bottom = app.areas.last().unwrap().size.h - 5;
        app.activate(Control::PowerMenu, (x, bottom).into(), time);
        assert_eq!(
            app.control((x, bottom).into()),
            Some(Control::AskPower(PowerOff))
        );
        click(app, x, bottom);
        assert_ne!(
            app.control((x, bottom).into()),
            Some(Control::ConfirmPower(PowerOff))
        );
        click(app, x, bottom);
        assert!(!app.process_power());
        println!("PASS cancel, repeated click, outside and Escape for four actions");
        if mode == "logout" {
            app.power.direct = false;
            open(app);
            let pos = app.menu_target(Control::AskPower(Logout));
            click(app, pos.x, pos.y);
            let pos = app.menu_target(Control::ConfirmPower(Logout));
            click(app, pos.x, pos.y);
        } else {
            for action in [Reboot, PowerOff, Suspend] {
                open(app);
                let pos = app.menu_target(Control::AskPower(action));
                click(app, pos.x, pos.y);
                let pos = app.menu_target(Control::ConfirmPower(action));
                click(app, pos.x, pos.y);
                if action != Suspend {
                    assert!(!app.process_power());
                }
            }
        }
    }
}

impl Check {
    fn devices(&mut self, app: &mut App, time: u32, mode: &str) -> bool {
        use shell::{devices::Action, Control};
        let right = app.shell.size.w;
        let click = |app: &mut App, x, y| {
            let p = Pos::from((x, y)).to_f64();
            app.motion(p, time);
            app.button(p, LEFT, ButtonState::Pressed, time);
            app.button(p, LEFT, ButtonState::Released, time);
        };
        let x = right - 40;
        if mode == "audio" {
            let item = shell::status::Item::Volume;
            let expected = ["100%", "37%", "MUTE", "37%"][self.stage as usize];
            if app.indicator_label(item).as_deref() != Some(expected) {
                return false;
            }
            println!("audio-stage={} level={expected}", self.stage);
            if self.stage < 3 {
                self.stage += 1;
                return false;
            }
            assert_eq!(app.control((x, 155).into()), Some(Control::Status(item)));
            click(app, x, 155);
            assert_eq!(app.menu_highlights().len(), 5);
            for (dx, control) in [
                (45, Control::Device(Action::Volume(false))),
                (15, Control::Device(Action::Volume(true))),
                (160, Control::EditVolume),
            ] {
                assert_eq!(app.control((right - dx, 200).into()), Some(control));
            }
            assert_eq!(
                app.control((x, 230).into()),
                Some(Control::Device(Action::Mute))
            );
            click(app, right - 160, 200);
            assert!(app.volume_key(12));
            assert!(app.volume_key(16));
            assert!(app.volume_key(9));
            assert_eq!(app.menu_highlights().len(), 5);
            click(app, 4, 4);
            assert!(app.shell.menu.is_none());
            println!("PASS external volume, mute, unmute and audio-only menu");
            return true;
        }
        if mode == "status" {
            use shell::status::Item;
            if self.stage == 0 {
                let Some(radio) = app.indicator_target(Item::Bluetooth) else {
                    return false;
                };
                if app.indicator_target(Item::Battery).is_none() {
                    return false;
                }
                let x = radio.x;
                click(app, x, radio.y);
                assert_eq!(app.menu_highlights().len(), 3);
                assert_eq!(
                    app.control((x, radio.y + 75).into()),
                    Some(Control::BluetoothSettings)
                );
                match app.control((x, radio.y + 45).into()) {
                    Some(Control::AskBluetoothOff) => {
                        click(app, x, radio.y + 45);
                        assert_eq!(
                            app.control((x, radio.y + 120).into()),
                            Some(Control::Cancel)
                        );
                        click(app, x, radio.y + 120);
                        assert!(app.shell.menu.is_none());
                        click(app, x, radio.y);
                        click(app, x, radio.y + 45);
                        assert_eq!(
                            app.control((x, radio.y + 150).into()),
                            Some(Control::Device(Action::Bluetooth(false)))
                        );
                        click(app, x, radio.y + 150);
                    }
                    Some(Control::Device(Action::Bluetooth(true))) => click(app, x, radio.y + 45),
                    other => panic!("unexpected Bluetooth control: {other:?}"),
                }
                // The smoke build rejects writes. The error must stay in the quick menu.
                self.stage = 1;
                return false;
            }
            if app.menu_highlights().len() != 4 {
                return false;
            }
            assert!(app.device_timeout().is_none());
            click(app, 4, 4);
            assert!(app.shell.menu.is_none());
            let battery = app.indicator_target(Item::Battery).unwrap();
            click(app, battery.x, battery.y);
            if std::env::var_os("LATERSTEP_TEST_PROFILES").is_some() {
                assert!((4..=5).contains(&app.menu_highlights().len()));
                let choices = [45, 75, 105]
                    .map(|dy| app.control((battery.x, battery.y + dy).into()).unwrap());
                assert_eq!(
                    choices
                        .iter()
                        .filter(|c| matches!(c, Control::SetProfile(_)))
                        .count(),
                    2
                );
                assert_eq!(
                    choices
                        .iter()
                        .filter(|c| matches!(c, Control::Dismiss))
                        .count(),
                    1
                );
                println!("PASS profile choices: {choices:?}");
            } else if app.shell.menu.is_some() {
                assert!((3..=5).contains(&app.menu_highlights().len()));
            }
            if app.shell.menu.is_some() {
                click(app, 4, 4);
            }
            assert!(app.shell.menu.is_none());
            println!("PASS Bluetooth-only menu, blocked write, dismissal and battery shortcut");
            return true;
        }
        match self.stage {
            0 => {
                click(app, x, 20);
                let pos = app.menu_target(Control::Devices);
                click(app, pos.x, pos.y);
                assert_eq!(app.menu_target(Control::Center).y, pos.y + shell::H / 2);
                app.menu_key(113, time);
                assert_eq!(app.menu_target(Control::Devices), pos);
                click(app, pos.x, pos.y);
            }
            1 if app.device_timeout().is_some() => {
                let header = app.menu_target(Control::Center);
                let top = header.y - shell::H / 2;
                let right = header.x + 336 / 2;
                let x = header.x;
                for (dy, make) in [
                    (top + 45, Action::Volume as fn(bool) -> Action),
                    (top + 105, Action::Brightness),
                ] {
                    assert_eq!(
                        app.control((right - 45, dy).into()),
                        Some(Control::Device(make(false)))
                    );
                    assert_eq!(
                        app.control((right - 15, dy).into()),
                        Some(Control::Device(make(true)))
                    );
                }
                assert_eq!(
                    app.control((x, top + 75).into()),
                    Some(Control::Device(Action::Mute))
                );
                assert_eq!(app.control((x, top + 135).into()), Some(Control::Readout));
                assert_eq!(
                    app.control((right - 160, top + 45).into()),
                    Some(Control::EditVolume)
                );
                click(app, right - 160, top + 45);
                let key = |app: &mut App, code: u32| {
                    for state in [KeyState::Pressed, KeyState::Released] {
                        app.key(code.into(), state, time);
                    }
                };
                for code in [10, 19, 10, 36] {
                    key(app, code);
                }
                assert!(app.volume_key(22)); // 101 was rejected
                key(app, 9);
                assert!(!app.volume_key(36));
                assert!(app.shell.menu.is_some());
                click(app, right - 160, top + 45);
                for code in [12, 79, 104] {
                    key(app, code);
                } // 37, keypad Enter
                assert!(!app.volume_key(22));
                assert!(app.shell.menu.is_some());
                println!("PASS volume entry, cancel, mute, backlight and battery controls");
                if mode == "manager" {
                    assert_eq!(
                        app.control((x, top + 195).into()),
                        Some(Control::BluetoothSettings)
                    );
                    click(app, x, top + 195);
                    self.next = time + 2200;
                } else {
                    if app.control((x, top + 165).into()) == Some(Control::AskBluetoothOff) {
                        click(app, x, top + 165);
                        assert_eq!(app.control((x, top + 165).into()), Some(Control::Dismiss));
                        assert_eq!(
                            app.control((x, top + 270).into()),
                            Some(Control::Device(Action::Bluetooth(false)))
                        );
                        assert_eq!(app.control((x, top + 240).into()), Some(Control::Cancel));
                        click(app, x, top + 240);
                        assert!(app.shell.menu.is_none() && app.device_timeout().is_none());
                        println!("PASS Bluetooth cancel closes all menus");
                    } else {
                        click(app, 4, 4);
                    }
                    assert!(app.device_timeout().is_none() && app.shell.menu.is_none());
                    println!("PASS device refresh stopped");
                    return true;
                }
            }
            2 if time >= self.next && !app.views.is_empty() => {
                let Some(manager) = app
                    .views
                    .iter()
                    .find(|v| v.app_id() == "blueman-manager" && v.window.bbox().size.w > 300)
                else {
                    return false;
                };
                println!(
                    "Bluetooth window {} {:?}",
                    manager.app_id(),
                    manager.window.bbox().size
                );
                manager.close();
            }
            3 if app.views.is_empty() => {
                println!("PASS Bluetooth manager opened and closed");
                return true;
            }
            _ => return false,
        }
        self.stage += 1;
        false
    }
}

impl Check {
    fn browser_copy(&mut self, app: &mut App, time: u32, terminal: bool) -> bool {
        if time < self.next {
            return false;
        }
        let Some(owner) = app.views.iter().find(|v| {
            v.window
                .x11_surface()
                .is_some_and(|x| x.title().contains("CopyTest"))
        }) else {
            return false;
        };
        if owner
            .window
            .x11_surface()
            .unwrap()
            .title()
            .contains("CopyTest-PASS")
        {
            let source = if terminal { "Ptyxis" } else { "context menu" };
            println!("PASS XWayland Chromium {source} copy and paste");
            return true;
        }
        let rect = owner.rect();
        self.next = time + 300;
        if terminal && self.stage < 4 {
            match self.stage {
                0 => {
                    let Some(i) = app
                        .views
                        .iter()
                        .position(|v| v.app_id().to_lowercase().contains("ptyxis"))
                    else {
                        return false;
                    };
                    app.focus(i);
                    self.next = time + 2200;
                }
                1 | 2 => {
                    // Ptyxis: Ctrl+Shift+A, then Ctrl+Shift+C.
                    let key = if self.stage == 1 { 38u32 } else { 54 };
                    for k in [37, 50, key] {
                        app.key(k.into(), KeyState::Pressed, time);
                    }
                    for k in [key, 50, 37] {
                        app.key(k.into(), KeyState::Released, time);
                    }
                }
                3 if !app.clipboard.test_ready() => return false,
                3 => {
                    let i = app
                        .views
                        .iter()
                        .position(|v| v.surface == owner.surface)
                        .unwrap();
                    app.focus(i);
                }
                _ => unreachable!(),
            }
            self.stage += 1;
            return false;
        }
        match (terminal, self.stage) {
            (false, 0) => (),
            (false, 1 | 2) => {
                let (pos, b) = if self.stage == 1 {
                    (
                        rect.loc + Pos::from((rect.size.w / 2, rect.size.h / 2)),
                        RIGHT,
                    )
                } else {
                    let Some(menu) = app
                        .views
                        .iter()
                        .find(|v| !v.managed() && v.rect().size.w > 90)
                    else {
                        return false;
                    };
                    (menu.rect().loc + Pos::from((65, 31)), LEFT)
                };
                let focus = app.seat.get_keyboard().unwrap().current_focus();
                app.motion(pos.to_f64(), time);
                if !self.repeated {
                    self.repeated = true;
                    return false;
                }
                self.repeated = false;
                app.button(pos.to_f64(), b, ButtonState::Pressed, time);
                assert!(
                    app.seat.get_keyboard().unwrap().current_focus() == focus,
                    "menu stole focus"
                );
                app.button(pos.to_f64(), b, ButtonState::Released, time);
            }
            (false, 3) | (true, 4) => {
                for (code, state) in [
                    (37u32, KeyState::Pressed),
                    (55, KeyState::Pressed),
                    (55, KeyState::Released),
                    (37, KeyState::Released),
                ] {
                    app.key(code.into(), state, time);
                }
            }
            _ => return false,
        }
        self.stage += 1;
        false
    }

    fn browser_scroll(&mut self, app: &mut App, time: u32) -> bool {
        use smithay::backend::input::AxisSource::Wheel;
        if time < self.next {
            return false;
        }
        let Some(v) = app.views.last() else {
            return false;
        };
        let Some(x) = v.window.x11_surface() else {
            return false;
        };
        let g = v.window.geometry();
        if g.size.w < 300 || g.size.h < 200 || !x.title().contains("WheelTest") {
            return false;
        }
        if x.title().contains("WheelTest-PASS") {
            println!("PASS XWayland Chromium wheel in both panes");
            return true;
        }
        // Move once per pane, then turn the wheel with a stationary pointer.
        if self.stage % 5 == 0 {
            let col = if self.stage == 0 { 1 } else { 3 };
            let p = v.origin + g.loc + Pos::from((g.size.w * col / 4, g.size.h / 2));
            app.motion(p.to_f64(), time);
        } else {
            app.scroll(time, Wheel, [None, Some(15.)], [None, Some(120.)]);
        }
        self.next = time + 200;
        self.stage = (self.stage + 1) % 10;
        false
    }

    fn scroll_popup(&mut self, app: &mut App, time: u32, qt: bool) -> bool {
        use smithay::backend::input::AxisSource::{Finger, Wheel};
        if time < self.next {
            return false;
        }
        let Some(v) = app.views.last() else {
            return false;
        };
        if v.window.bbox().size.w < 200 {
            return false;
        }
        let p = (v.origin + v.window.geometry().loc + Pos::from((160, 120))).to_f64();
        let click = |app: &mut App, pos, b| {
            app.motion(pos, time);
            app.button(pos, b, ButtonState::Pressed, time);
            app.button(pos, b, ButtonState::Released, time);
        };
        let popup = PopupManager::popups_for_surface(&v.surface).next();
        match self.stage {
            0 => {
                app.motion((45., 45.).into(), time);
                for (units, expected) in [(-60., 0), (-60., 1), (120., 0)] {
                    app.scroll(time, Wheel, [None, Some(units / 8.)], [None, Some(units)]);
                    assert_eq!(app.workspace, expected);
                }
                println!("PASS Clip wheel and high resolution detents");
                app.motion(p, time);
            }
            1..=4 => {
                app.motion(p, time);
                match self.stage {
                    1 => app.scroll(time, Wheel, [None, Some(15.)], [None, Some(120.)]),
                    2 => app.scroll(time, Wheel, [Some(-15.), None], [Some(-120.), None]),
                    3 => app.scroll(time, Finger, [Some(3.), Some(6.)], [None; 2]),
                    _ => app.scroll(time, Finger, [Some(0.); 2], [None; 2]),
                }
            }
            5 | 7 | 9 if popup.is_none() => click(app, p, if qt { RIGHT } else { LEFT }),
            6 | 8 | 10 if popup.is_some() => {
                let (surface, loc) = popup.unwrap();
                let g = surface.geometry();
                if g.size.w <= 0 || g.size.h <= 0 {
                    return false;
                }
                let point = (v.origin
                    + v.window.geometry().loc
                    + loc
                    + Pos::from((g.size.w / 2, g.size.h / 2)))
                .to_f64();
                assert_eq!(
                    app.hit(point).map(|h| h.1),
                    Some(surface.wl_surface().clone())
                );
                println!("mapped popup stage={} geometry={g:?}", self.stage);
                match self.stage {
                    6 => click(app, point, LEFT),
                    8 => click(app, (600., 480.).into(), LEFT),
                    _ => {
                        for state in [KeyState::Pressed, KeyState::Released] {
                            app.key(9u32.into(), state, time);
                        }
                    }
                }
            }
            11 if popup.is_none() && app.popup_grab.is_none() => {
                assert_eq!(
                    app.seat.get_keyboard().unwrap().current_focus(),
                    Some(v.focus_target())
                );
                println!("PASS popup selection, outside click, Escape and focus");
                return true;
            }
            _ => return false,
        }
        self.next = time + 250;
        self.stage += 1;
        false
    }
}

impl Check {
    fn settings_bar(&mut self, app: &mut App, time: u32) -> bool {
        if time < self.next {
            return false;
        }
        let open = |app: &mut App| app.activate(shell::Control::Preferences, (50, 50).into(), time);
        if self.stage == 0 {
            open(app);
            self.stage = 1;
            return false;
        }
        if self.stage == 5 {
            if !app.preferences.open && app.views.is_empty() {
                println!("PASS settings title actions, maximize, restore, minimize and close");
                return true;
            }
            return false;
        }
        let Some(v) = app.views.first().filter(|v| !v.rect().is_empty()) else {
            return false;
        };
        let r = v.rect();
        let action = |app: &mut App, i: i32| {
            let r = app.views[0].rect();
            let dx = shell::H * i + shell::H / 2;
            let x = if appearance::desktop().left {
                dx
            } else {
                r.size.w - dx
            };
            let point = (r.loc + Pos::from((x, -shell::H / 2))).to_f64();
            app.motion(point, time);
            app.button(point, LEFT, ButtonState::Pressed, time);
            app.button(point, LEFT, ButtonState::Released, time);
        };
        match self.stage {
            1 => {
                let compact = app.areas[0].size.w < 870;
                assert_eq!(v.saved.is_some(), compact);
                if compact && r.loc.y < shell::H {
                    return false;
                }
                check_settings_bar(app, pins::CENTER);
                if !compact {
                    let from = (r.loc + Pos::from((r.size.w / 2, -shell::H / 2))).to_f64();
                    let delta = Pos::from((32, 14));
                    let to = from + delta.to_f64();
                    app.motion(from, time);
                    app.button(from, LEFT, ButtonState::Pressed, time);
                    app.motion(to, time);
                    app.button(to, LEFT, ButtonState::Released, time);
                    assert_eq!(app.views[0].rect().loc, r.loc + delta);
                    action(app, 1);
                }
            }
            2 => {
                assert!(v.saved.is_some());
                assert_eq!(r.loc.y, shell::H + 2);
                check_settings_bar(app, pins::CENTER);
                action(app, 1);
            }
            3 => {
                assert!(v.saved.is_none());
                action(app, 2);
                assert!(app.views.is_empty());
                open(app);
            }
            4 => action(app, 0),
            _ => unreachable!(),
        }
        self.stage += 1;
        self.next = time + 350;
        false
    }

    fn preferences(&mut self, app: &mut App, time: u32) -> bool {
        use shell::Control;
        let x = app.shell.size.w - 40;
        let click = |app: &mut App, y: i32| {
            let p = Pos::from((x, y)).to_f64();
            app.motion(p, time);
            app.button(p, LEFT, ButtonState::Pressed, time);
            app.button(p, LEFT, ButtonState::Released, time);
        };
        let config = app.preferences.current;
        match self.stage {
            0 => {
                for n in [1, 2] {
                    app.shell.pins.toggle(&pins::path(), n, "clock").unwrap();
                    app.options
                        .save(
                            n,
                            "clock",
                            pin_options::Options {
                                command: "wmclock -12".into(),
                                dockapp: true,
                                autostart: n == 1,
                                ..Default::default()
                            },
                        )
                        .unwrap();
                }
                click(app, 20);
                let pos = app.menu_target(Control::Preferences).to_f64();
                app.motion(pos, time);
                app.button(pos, LEFT, ButtonState::Pressed, time);
                app.button(pos, LEFT, ButtonState::Released, time);
            }
            1 if app.views.len() == 1 && app.views[0].rect().size.w > 100 => {
                check_settings_bar(app, pins::CENTER);
                app.minimize_window(&app.views[0].surface.clone());
                app.activate(Control::Preferences, (x, 185).into(), time);
                assert_eq!(app.views.len(), 1);
                if app.views[0].saved.is_none() {
                    app.toggle_maximize(0);
                }
            }
            2 if config.panels == edge::Mode::Always && app.views[0].rect().loc.x == 70 => {
                assert_eq!(app.hidden_panels(), edge::Panels::default());
                assert_eq!(
                    app.control((x, 30).into()),
                    Some(Control::Pin(pins::GLOBAL, 0))
                );
            }
            3 if config.panels == edge::Mode::Auto && app.views[0].rect().loc.x == 2 => {
                assert!(config.dwell);
                assert_eq!(app.hidden_panels(), edge::Panels::ALL);
                assert_ne!(
                    app.control((x, 30).into()),
                    Some(Control::Pin(pins::GLOBAL, 0))
                );
            }
            4 if config.panels == edge::Mode::Maximized => {
                assert!(config.dwell);
                assert_eq!(app.hidden_panels(), edge::Panels::ALL);
            }
            5..=9 if !app.views.is_empty() => {
                let r = app.views[0].rect();
                let size = app.areas[0].size;
                let margins = (
                    r.loc.x,
                    size.w - r.loc.x - r.size.w,
                    size.h - r.loc.y - r.size.h,
                );
                let drag = |app: &mut App, from: i32, to: i32| {
                    let a = Pos::from((from, 30)).to_f64();
                    let b = Pos::from((to, 30)).to_f64();
                    app.motion(a, time);
                    app.button(a, LEFT, ButtonState::Pressed, time);
                    app.motion(b, time);
                    app.button(b, LEFT, ButtonState::Released, time);
                };
                match (self.stage, margins) {
                    (5, (2, 70, 2)) if config.always.dock => {
                        assert_eq!(
                            app.control((x, 30).into()),
                            Some(Control::Pin(pins::GLOBAL, 0))
                        );
                        drag(app, x, x - shell::SIDE);
                    }
                    (6, (2, 138, 2)) => {
                        assert_eq!(
                            app.control((x - shell::SIDE, 30).into()),
                            Some(Control::Pin(pins::GLOBAL, 0))
                        );
                        drag(app, x - shell::SIDE, x);
                    }
                    (7, (2, 70, 2)) => {}
                    (8, (70, 2, 2)) if config.always.clip => {
                        assert_eq!(app.control((30, 22).into()), Some(Control::Clip));
                        assert!(app.hidden_panels().running);
                    }
                    (9, (2, 2, 70)) if config.always.running => {
                        assert_eq!(app.control(first_icon(app)), Some(Control::Raise(0, 0)));
                        assert!(app.hidden_panels().clip);
                    }
                    _ => return false,
                }
                println!("PASS individual panel margins {margins:?}");
            }
            10 if app.preferences.session_pid.is_some() && self.paste_step == 0 => {
                app.check_login_drags(time);
                self.paste_step = 1;
                return false;
            }
            10 if !app.preferences.open && app.views.is_empty() => {
                assert_eq!(self.paste_step, 1);
                assert_eq!(
                    config,
                    preferences::Settings {
                        media: "start",
                        group_minimized: true,
                        classic_menu: true,
                        corner: false,
                        layout: placement::Layout::parse("bottom,17,0,left,0,0,right,0,0,0")
                            .unwrap(),
                        ..preferences::Settings::parse("maximized", "dwell", "running").unwrap()
                    }
                );
                assert_eq!(app.preferences.input.speed, 115);
                if std::env::var("LATERSTEP_TEST_STICK").as_deref() == Ok("middle") {
                    let stick = app.preferences.input.stick.as_ref().unwrap();
                    assert_eq!(stick.speed, 145);
                    assert!(!stick.scroll);
                }
                assert_eq!(app.preferences.input.rate, 30);
                assert!(!app.preferences.input.snap);
                assert!(!app.preferences.design.style.dark);
                let style = &app.preferences.design.style;
                assert_eq!(style.dark_palette.id, "custom");
                assert_eq!(style.light_palette.id, "custom");
                assert_eq!(style.accents, [0xffec44, 0x220044]);
                assert!(!style.gradient);
                assert_eq!(app.preferences.design.wall(0).mode, "horizontal");
                assert_eq!(app.preferences.design.wall(1).first, 0xac7621);
                assert!(app.preferences.status.clock);
                assert_eq!(
                    app.preferences.status.wire()[1],
                    "Network,IME,Clock,Volume,Battery,Bluetooth,Bell,Tray"
                );
                assert!(app.placement.editing);
                let from = app.group_track(edge::Panel::Running).pos(0, 0) + Pos::from((34, 34));
                let to = from + Pos::from((0, 50));
                app.button(from.to_f64(), LEFT, ButtonState::Pressed, time);
                assert!(app.placement.drag.is_some());
                app.motion(to.to_f64(), time);
                app.button(to.to_f64(), LEFT, ButtonState::Released, time);
                assert_eq!(app.layout().get(edge::Panel::Running).offset, 50);
                println!("PASS placement and empty group editing");
                println!("PASS preferences launch, restore, live panel visibility, maximized margins and exit");
                return true;
            }
            _ => return false,
        }
        self.stage += 1;
        false
    }
}

impl Check {
    fn display_trial(&mut self, app: &mut App, time: u32) -> bool {
        if time < self.next || app.preferences.displays.connected.is_empty() {
            return false;
        }
        let d = &app.preferences.displays;
        match self.stage {
            0 | 2 => {
                if self.stage == 0 {
                    self.initial_outputs = d.catalog()
                } else {
                    assert_eq!(self.initial_outputs, d.catalog());
                    assert!(d.trial.is_none() && d.saved.is_empty());
                    println!("PASS display timeout and rollback");
                }
                let mut profiles: Vec<_> = d
                    .connected
                    .iter()
                    .rev()
                    .map(|m| m.current.clone())
                    .collect();
                let p = &mut profiles[0];
                let m = d.connected.last().unwrap();
                p.mode = m
                    .modes
                    .iter()
                    .find(|s| s.starts_with("800x600@"))
                    .expect("800x600")
                    .clone();
                p.scale = 120;
                p.turn = 1;
                let command = format!(
                    "test {}",
                    profiles
                        .iter()
                        .map(|p| p.wire())
                        .collect::<Vec<_>>()
                        .join(" ")
                );
                println!("display {}", command);
                let (tx, rx) = std::sync::mpsc::channel();
                app.equipment_request(&command, tx);
                self.display_rx = Some(rx);
            }
            1 | 3 => {
                let Ok(answer) = self.display_rx.as_ref().unwrap().try_recv() else {
                    return false;
                };
                assert_eq!(answer, "test");
                assert_eq!(app.areas[0].size, (600, 800).into());
                if self.stage == 1 {
                    self.next = time + 15500;
                } else {
                    let (tx, rx) = std::sync::mpsc::channel();
                    app.equipment_request("keep", tx);
                    assert_eq!(rx.recv().unwrap(), "keep");
                    assert_eq!(
                        equipment::Displays::load().saved,
                        app.preferences.displays.saved
                    );
                    println!("PASS display confirmation and persistence");
                    return true;
                }
            }
            _ => unreachable!(),
        }
        self.stage += 1;
        false
    }
}

impl Check {
    fn snap_window(&mut self, app: &mut App, time: u32) -> bool {
        if std::env::var_os("LATERSTEP_X11_TEST").is_some() && app.views.len() < 2 {
            return false;
        }
        if time < self.next {
            return false;
        }
        let Some(v) = app.views.last() else {
            return false;
        };
        let rect = v.rect();
        if rect.size.w < 200 || rect.size.h < 100 {
            return false;
        }
        let size = app.areas[0].size;
        let target = Pos::from((size.w - 1, size.h / 2));
        self.next = time + 180;
        let title = rect.loc + Pos::from((rect.size.w / 2, if v.decorated() { -15 } else { 22 }));
        match self.stage {
            0 => {
                println!(
                    "snap probe limits={:?} decorated={}",
                    v.limits(),
                    v.decorated()
                );
                self.expected = Some(rect.size);
                self.next = time + 450;
            }
            1 | 5 => {
                if self.stage == 5 {
                    assert_eq!(rect.loc, self.origin.unwrap());
                    assert!((rect.size.w - size.w / 2).abs() <= 5);
                    assert!(v.unsnapped.is_some());
                }
                self.press = Some(title);
                app.motion(title.to_f64(), time);
                app.button(title.to_f64(), LEFT, ButtonState::Pressed, time);
            }
            2 | 6 => {
                app.motion((self.press.unwrap() + Pos::from((-32, 24))).to_f64(), time);
            }
            3 => {
                assert!(app.drag.is_some());
                app.preferences.input.snap = false;
                app.motion(target.to_f64(), time);
                assert!(app.drag.as_ref().unwrap().preview.is_none());
                app.preferences.input.snap = true;
                app.motion(Pos::from((0, 0)).to_f64(), time);
                let v = app.views.last().unwrap();
                let min = v.limits().0;
                let quarter = app.drag.as_ref().unwrap().preview;
                let work =
                    window_state::work_area(&app.areas, 0, false, app.reservations(&app.areas));
                let bar = if v.decorated() {
                    shell::row_height()
                } else {
                    0
                };
                if min.h + bar > work.size.h / 2 - 1 || min.w > work.size.w / 2 - 1 {
                    assert!(quarter.is_none());
                    println!("PASS corner rejected by minimum size {min:?}");
                } else {
                    assert!(quarter.is_some());
                }
                app.motion(self.press.unwrap().to_f64(), time);
                assert!(app.drag.as_ref().unwrap().preview.is_none());
                app.motion(target.to_f64(), time);
                let (r, _) = app.drag.as_ref().unwrap().preview.expect("half preview");
                self.origin = Some(r.loc);
            }
            4 => app.button(target.to_f64(), LEFT, ButtonState::Released, time),
            7 => {
                let pos = Pos::from((size.w / 2, size.h / 3)).to_f64();
                app.motion(pos, time);
                app.button(pos, LEFT, ButtonState::Released, time);
            }
            8 => {
                assert!(app.drag.is_none() && v.unsnapped.is_none());
                assert_eq!(rect.size, self.expected.unwrap());
                println!("PASS snap preview, cancellation, right half, drag to restore");
                self.press = Some(title);
                app.motion(title.to_f64(), time);
                app.button(title.to_f64(), LEFT, ButtonState::Pressed, time);
            }
            9 => {
                app.motion((self.press.unwrap() + Pos::from((-32, 24))).to_f64(), time);
            }
            10 => {
                let min = v.limits().0;
                let work =
                    window_state::work_area(&app.areas, 0, false, app.reservations(&app.areas));
                let center = Pos::from((size.w / 2, 0)).to_f64();
                app.motion(center, time);
                let half = app.drag.as_ref().unwrap().preview;
                // An arrival, even a fast one, must still allow top-half placement.
                let up = (0., -12.).into();
                app.edge_motion(center, Some((target.to_f64(), up)), time);
                for i in 1..=3 {
                    app.edge_motion(center, Some((center, up)), time + i);
                    assert!(app.drag.as_ref().unwrap().selector.panel.is_none());
                    assert_eq!(app.drag.as_ref().unwrap().preview, half);
                }
                app.edge_motion(center, Some((center, up)), time + 4);
                let panel = app.drag.as_ref().unwrap().selector.panel;
                if min.w <= (work.size.w - 4) / 3 {
                    let panel = panel.unwrap();
                    for i in [0, 2, 1] {
                        let at =
                            (panel.loc + Pos::from((panel.size.w * (2 * i + 1) / 6, 40))).to_f64();
                        app.edge_motion(at, None, time);
                        app.motion(at, time);
                        let (r, _) = app.drag.as_ref().unwrap().preview.unwrap();
                        assert_eq!(r.loc.x, work.loc.x + (work.size.w - 4) * i / 3 + 2 * i);
                    }
                    app.edge_motion(target.to_f64(), None, time);
                    app.motion(target.to_f64(), time);
                    assert!(app.drag.as_ref().unwrap().selector.panel.is_none());
                    println!("PASS top pressure, three column choices and exit");
                } else {
                    assert!(panel.is_none());
                    assert_eq!(app.drag.as_ref().unwrap().preview, half);
                }
                app.motion(center, time);
                app.key(37u32.into(), KeyState::Pressed, time);
                let column = app.drag.as_ref().unwrap().preview;
                app.key(37u32.into(), KeyState::Released, time);
                assert_eq!(app.drag.as_ref().unwrap().preview, half);
                app.key(37u32.into(), KeyState::Pressed, time);
                assert_eq!(app.drag.as_ref().unwrap().preview, column);
                app.motion(target.to_f64(), time);
                assert!(app.drag.as_ref().unwrap().preview.is_none());
                for i in [0, 2, 1] {
                    app.motion(
                        Pos::from(((2 * i + 1) * size.w / 6, size.h - 1)).to_f64(),
                        time,
                    );
                    let preview = app.drag.as_ref().unwrap().preview;
                    let width = (work.size.w - 4) * (i + 1) / 3 - (work.size.w - 4) * i / 3;
                    if min.w > width {
                        assert!(preview.is_none());
                    } else {
                        let (r, bar) = preview.unwrap();
                        assert_eq!(r.size.w, width);
                        assert_eq!(r.size.h + bar, work.size.h);
                        assert_eq!(r.loc.x, work.loc.x + (work.size.w - 4) * i / 3 + 2 * i);
                    }
                }
                assert_eq!(app.drag.as_ref().unwrap().preview, column);
                app.button(
                    Pos::from((size.w / 2, size.h - 1)).to_f64(),
                    LEFT,
                    ButtonState::Released,
                    time,
                );
                app.key(37u32.into(), KeyState::Released, time);
                let Some((r, _)) = column else {
                    println!("PASS thirds rejected by minimum width {min:?}");
                    return true;
                };
                self.origin = Some(r.loc);
                self.expected = Some(r.size);
                self.next = time + 450;
            }
            11 => {
                assert_eq!(rect.loc, self.origin.unwrap());
                assert_eq!(rect.size, self.expected.unwrap());
                assert!(v.unsnapped.is_some());
                println!("PASS thirds preview, modifier change and center placement");
                return true;
            }
            _ => unreachable!(),
        }
        self.stage += 1;
        false
    }
}

impl Check {
    fn window_operations(&mut self, app: &mut App, time: u32) -> bool {
        use shell::WindowAction::*;
        use workspace::Action;
        if app.views.len() != 2 || app.views.iter().any(|v| v.rect().size.w < 120) {
            return false;
        }
        let click = |app: &mut App, p: Pos, b| {
            app.motion(p.to_f64(), time);
            app.button(p.to_f64(), b, ButtonState::Pressed, time);
            app.button(p.to_f64(), b, ButtonState::Released, time);
        };
        let choose = |app: &mut App, action| {
            let p = app.menu_point(action);
            assert_eq!(app.control(p), Some(shell::Control::Window(action)));
            click(app, p, LEFT);
            assert!(app.shell.menu.is_none());
        };
        let decorated = app
            .views
            .iter()
            .position(View::can_shade)
            .expect("missing server decoration");
        if self.stage == 0 {
            app.focus(decorated);
        }
        let v = app.views.last().unwrap();
        let target = v.surface.clone();
        let rect = v.rect();
        let title = rect.loc + Pos::from((32, -15));
        let body = rect.loc + Pos::from((24, 24));
        if self.stage == 0 {
            click(app, title, RIGHT);
            choose(app, Shade);
            self.stage = 1;
            app.dirty = true;
            return false;
        }
        assert!(app.views.last().unwrap().folded());
        assert!(app.seat.get_keyboard().unwrap().current_focus().is_none());
        assert!(!app.hit(body.to_f64()).is_some_and(|(_, s, _)| s == target));
        app.preferences.input.shade = true;
        for _ in 0..2 {
            click(app, title, LEFT);
        }
        assert!(!app.views.last().unwrap().folded());
        assert_eq!(app.views.last().unwrap().rect(), rect);
        for _ in 0..2 {
            click(app, title, LEFT);
        }
        assert!(app.views.last().unwrap().folded());
        click(app, title, RIGHT);
        choose(app, Shade);
        click(app, title, RIGHT);
        choose(app, Above);
        app.focus(0);
        assert_ne!(app.views.last().unwrap().surface, target);
        assert_eq!(app.front_first().next().unwrap().1.surface, target);
        assert_eq!(app.hit(body.to_f64()).unwrap().1, target);
        for (k, s) in [
            (64u32, KeyState::Pressed),
            (65, KeyState::Pressed),
            (65, KeyState::Released),
            (64, KeyState::Released),
        ] {
            app.key(k.into(), s, time);
        }
        assert_eq!(
            app.shell.window_target.as_ref(),
            Some(&app.views.last().unwrap().surface)
        );
        choose(app, Sticky);
        let sticky = app.views.last().unwrap().surface.clone();
        app.perform(Action::Switch(1), time);
        assert_eq!(app.views.len(), 1);
        assert_eq!(app.views[0].surface, sticky);
        app.perform(Action::Switch(0), time);
        assert_eq!(app.views.len(), 2);
        app.perform(Action::WindowMenu, time);
        choose(app, Sticky);
        app.perform(Action::Switch(1), time);
        assert!(app.views.is_empty());
        app.perform(Action::Switch(0), time);
        app.perform(Action::WindowMenu, time);
        choose(app, Minimize);
        assert_eq!(app.views.len(), 1);
        app.perform(Action::Restore, time);
        assert_eq!(app.views.len(), 2);
        app.perform(Action::WindowMenu, time);
        choose(app, Sticky);
        app.focus(0);
        app.perform(Action::Minimize, time);
        app.perform(Action::Switch(1), time);
        assert_eq!(app.views.len(), 1);
        app.activate(shell::Control::Raise(0, 0), title, time);
        assert_eq!(app.views.len(), 2);
        assert_eq!(app.views.last().unwrap().surface, target);
        app.focus(0);
        assert!(app.views.last().unwrap().sticky);
        app.perform(Action::Minimize, time);
        app.perform(Action::Switch(1), time);
        app.perform(Action::Restore, time);
        assert_eq!(app.views.len(), 1);
        assert_eq!(app.views[0].surface, sticky);
        app.perform(Action::Send(2), time);
        assert!(!app.parked[2][0].sticky);
        println!("PASS window operations: shade, focus, stacking, Alt+Space, sticky and minimize");
        true
    }
}

impl Check {
    fn window_rules(&mut self, app: &mut App, time: u32) -> bool {
        use shell::WindowAction::*;
        if app.views.len() != 2 || app.views.iter().any(|v| v.rect().is_empty()) {
            return false;
        }
        let v = &app.views[0];
        println!("initial {:?} {:?}", v.app_id(), v.rect());
        assert_eq!(
            v.rect(),
            outputs::Area::new((174, 82).into(), (760, 660).into())
        );
        let first = v.surface.clone();
        let button = |app: &mut App, action| {
            app.perform(workspace::Action::WindowMenu, time);
            let p = app.menu_point(action);
            app.activate(app.control(p).unwrap(), p, time);
        };
        let anchor = Pos::from((858, 115));
        let other = &mut app.views[1];
        other.relocate(anchor - other.window.geometry().loc);
        let title = Pos::from((220, 67));
        assert!(app.views[0].can_shade());
        app.pointer_motion(title.to_f64(), time);
        assert_ne!(app.views.last().unwrap().surface, first);
        app.preferences.input.follow = true;
        app.pointer_motion((222., 67.).into(), time);
        assert_eq!(app.views.last().unwrap().surface, first);
        app.motion((861., 110.).into(), time);
        assert_eq!(app.views.last().unwrap().surface, first);
        app.preferences.input.attract = true;
        app.button(title.to_f64(), LEFT, ButtonState::Pressed, time);
        assert!(app.drag.is_some());
        let p = Pos::from((title.x - 82, title.y));
        app.pointer_motion(p.to_f64(), time);
        assert_eq!(app.views.last().unwrap().rect().loc.x, 96);
        app.key(50u32.into(), KeyState::Pressed, time);
        app.pointer_motion(p.to_f64(), time);
        assert_eq!(app.views.last().unwrap().rect().loc.x, 92);
        app.key(50u32.into(), KeyState::Released, time);
        app.pointer_motion(p.to_f64(), time);
        app.button(p.to_f64(), LEFT, ButtonState::Released, time);
        assert_eq!(app.views.last().unwrap().rect().loc.x, 96);
        button(app, Remember);
        let stored = std::fs::read_to_string(equipment::path("windows.conf")).unwrap();
        assert!(stored.contains("\t96\t82\t760\t660"));
        assert!(geometry::Book::load().contains(&app.views.last().unwrap().app_id()));
        button(app, Forget);
        assert!(std::fs::read_to_string(equipment::path("windows.conf"))
            .unwrap()
            .trim()
            .is_empty());
        println!(
            "PASS window rules: output fallback, focus, attraction, Shift, remember and forget"
        );
        true
    }
}

impl Check {
    fn launcher_client(&mut self, app: &mut App, time: u32) -> bool {
        if time < self.next {
            return false;
        }
        let home = gio::glib::home_dir();
        let tap = |app: &mut App, key: u32| {
            app.key(key.into(), KeyState::Pressed, time);
            app.key(key.into(), KeyState::Released, time);
        };
        self.next = time + 400;
        match self.stage {
            0 => {
                if app.shell.ime.starting() {
                    return false;
                }
                if let Ok(backend) = std::env::var("LATERSTEP_BRAVE_FIRST") {
                    if !home.join("browser-started").exists() {
                        std::fs::write(home.join("browser-started"), "").unwrap();
                        assert!(pins::try_launch(
                            "ls-browser",
                            &app.shell.socket,
                            app.x11.display.as_ref()
                        ));
                        return false;
                    }
                    if !app.views.iter().any(|v| {
                        v.managed()
                            && v.app_id().to_lowercase().contains("brave")
                            && v.window.x11_surface().is_some() == (backend == "x11")
                    }) {
                        return false;
                    }
                }
                pins::launch("ls-client", &app.shell.socket, app.x11.display.as_ref());
            }
            1 => {
                if !home.join("ready").exists() || app.views.is_empty() {
                    return false;
                }
                assert_eq!(
                    app.views.last().unwrap().window.x11_surface().is_some(),
                    std::env::var("LATERSTEP_CLIENT_BACKEND").unwrap() == "x11"
                );
                let v = app.views.last().unwrap();
                if let Some(x) = v.window.x11_surface().cloned() {
                    use smithay::xwayland::xwm::XwmHandler;
                    let normal = x.geometry();
                    assert!(v.saved.is_none());
                    x.set_maximized(true).unwrap();
                    XwmHandler::unmaximize_request(app, x.xwm_id().unwrap(), x.clone());
                    assert!(!x.is_maximized(), "stale X11 maximization");
                    assert_eq!(x.geometry(), normal);
                }
                tap(app, 36);
            }
            2 => {
                assert!(home.join("ok1").exists(), "initial Enter");
                tap(app, 133);
                assert!(app.shell.launcher.is_some());
            }
            3 => {
                if !app.shell.ime.input_ready() {
                    return false;
                }
                tap(app, 61); // slash activates search
                app.shell.ime.command("mode 1".into());
            }
            4..=12 => {
                tap(
                    app,
                    [57, 31, 43, 32, 57, 42, 32, 65, 36][self.stage as usize - 4],
                );
                self.next = time + 160;
            }
            13 => {
                if !app.converted_search() {
                    return false;
                }
                tap(app, 9);
                assert!(app.shell.launcher.is_none());
                tap(app, 36);
            }
            14 => {
                assert!(home.join("ok2").exists(), "Enter after Japanese search");
                tap(app, 133);
            }
            15 => {
                tap(app, 133);
                tap(app, 36);
            }
            16..=17 => {
                assert!(home.join("ok3").exists(), "Enter after Super");
                let r = app.views.last().unwrap().rect();
                let p = (r.loc + Pos::from((r.size.w - 32, 20))).to_f64();
                app.motion(p, time);
                app.button(
                    p,
                    LEFT,
                    if self.stage == 16 {
                        ButtonState::Pressed
                    } else {
                        ButtonState::Released
                    },
                    time,
                );
            }
            18 => {
                let v = app.views.last().unwrap();
                assert!(v.saved.is_some(), "maximize button");
                assert_eq!(v.rect().size, (1276, 796).into());
                if let Some(x) = v.window.x11_surface().cloned() {
                    use smithay::xwayland::xwm::XwmHandler;
                    let before = x.geometry();
                    XwmHandler::configure_request(
                        app,
                        x.xwm_id().unwrap(),
                        x.clone(),
                        Some(100),
                        None,
                        Some(720),
                        Some(480),
                        None,
                    );
                    assert_eq!(x.geometry(), before, "late configure during maximization");
                }
                std::fs::write(home.join("unmaximize"), "").unwrap();
            }
            19..=22 => {
                let r = app.views.last().unwrap().rect();
                let p = (r.loc + Pos::from((250, 20))).to_f64();
                app.motion(p, time);
                app.button(
                    p,
                    LEFT,
                    if self.stage % 2 == 1 {
                        ButtonState::Pressed
                    } else {
                        ButtonState::Released
                    },
                    time,
                );
                if self.stage < 22 {
                    self.next = time + 75;
                }
            }
            23 => {
                let v = app.views.last().unwrap();
                assert!(v.saved.is_some(), "double click");
                assert_eq!(v.rect().size, (1276, 796).into());
                std::fs::write(home.join("unmaximize"), "").unwrap();
            }
            24 => {
                let v = app.views.last().unwrap();
                assert!(v.saved.is_none());
                assert_eq!(v.rect().size, (720, 480).into());
                app.key(64u32.into(), KeyState::Pressed, time);
                tap(app, 76);
                app.key(64u32.into(), KeyState::Released, time);
            }
            25..=26 => {
                let v = app.views.last().unwrap();
                assert!(v.saved.is_some());
                let r = v.rect();
                let p = (r.loc + Pos::from((r.size.w - 100, 20))).to_f64();
                app.motion(p, time);
                app.button(
                    p,
                    LEFT,
                    if self.stage == 25 {
                        ButtonState::Pressed
                    } else {
                        ButtonState::Released
                    },
                    time,
                );
            }
            _ => {
                let hidden = &app.minimized[app.workspace];
                assert_eq!(hidden.len(), 1, "minimize button");
                assert!(hidden[0].saved.is_some());
                assert_eq!(hidden[0].title(), "minimize");
                if std::env::var_os("LATERSTEP_BRAVE_FIRST").is_some() {
                    assert!(app.views.iter().any(|v| v.managed()
                        && v.app_id().to_lowercase().contains("brave")
                        && v.saved.is_none()));
                }
                app.unminimize(app.workspace, 0);
                assert_eq!(app.views.last().unwrap().title(), "minimize");
                println!("PASS launcher Enter, maximize button, double click, restore and Alt F10");
                println!("PASS minimize button and restore");
                return true;
            }
        }
        self.stage += 1;
        false
    }
}

impl Check {
    fn instruments(&mut self, app: &mut App, time: u32) -> bool {
        use instruments::Face;
        use shell::Control::*;
        let n = pins::GLOBAL;
        let p = Pos::from((app.shell.size.w - 34, 34));
        let face =
            |app: &App, i: usize| app.options.widget(n, &app.shell.pins.0[n][i]).unwrap().face;
        match self.stage {
            0..=6 => {
                if app.options.widgets.len() != self.stage as usize || !app.views.is_empty() {
                    return false;
                }
                app.activate(PinMenu(n, 0), p, time);
                app.activate(AddDockApp, p, time);
            }
            7 => {
                if app.options.widgets.len() != 7
                    || !app.views.is_empty()
                    || !matches!(face(app, 4), Face::Calendar(Some(_)))
                    || !matches!(face(app, 3), Face::Cpu(Some(_), true))
                {
                    return false;
                }
                assert!(matches!(face(app, 1), Face::Clock(Some(_))));
                assert!(matches!(face(app, 2), Face::Timer(3, false)));
                assert!(matches!(face(app, 5), Face::Memory(Some(_), true)));
                assert_eq!(face(app, 6), Face::Trash);
                for state in [true, false] {
                    app.activate(Pin(n, 7), p, time);
                    assert_eq!(face(app, 7), Face::KeepAwake(state));
                }
                for ticking in [true, false, true] {
                    app.activate(Pin(n, 2), p, time);
                    assert!(matches!(face(app,2), Face::Timer(3,state) if state==ticking));
                }
                println!("PASS seven built-in DockApps, keep screen on, CPU and RAM samples, timer start, pause and resume");
                app.activate(FoldDock, p, time);
                self.next = time + 3400;
            }
            8 => {
                let timeout = app.instrument_timeout().unwrap();
                assert!(timeout > std::time::Duration::from_secs(1));
                println!("PASS folded Dock wakes only for timer expiry");
            }
            9 => {
                if time < self.next && !matches!(face(app, 2), Face::Timer(0, false)) {
                    return false;
                }
                assert!(matches!(face(app, 2), Face::Timer(0, false)));
                assert!(app.instrument_timeout().is_none());
                assert!(app.notice_timeout().is_some());
                app.activate(ExpandDock, p, time);
            }
            10 => {
                assert!(app.instrument_timeout().is_some());
                for i in 1..=7 {
                    app.stop_dockapp(n, &app.shell.pins.0[n][i].clone());
                }
                assert!(app.options.widgets.values().all(|w| !w.active));
                app.start_login_dockapps();
                assert!(app
                    .options
                    .widgets
                    .values()
                    .all(|w| w.active == (w.face != Face::Trash)));
                assert!(matches!(face(app, 2), Face::Timer(3, true)));
                println!("PASS built-in DockApp login handler");
                for i in (1..=7).rev() {
                    app.activate(PinMenu(n, i), p, time);
                    app.activate(Unpin, p, time);
                }
                assert!(app.options.widgets.is_empty());
                println!("PASS timer expiry, notification, idle suspension and cleanup");
                return true;
            }
            _ => unreachable!(),
        }
        app.dirty = true;
        self.stage += 1;
        false
    }
}

impl Check {
    fn check_picker(&mut self, app: &mut App, time: u32, builtin: bool) -> bool {
        use shell::Control::*;
        let n = pins::GLOBAL;
        let p = Pos::from((app.shell.size.w - 34, 34));
        let point = Point::from((300., 300.));
        match self.stage {
            0 => {
                app.activate(PinMenu(n, 0), p, time);
                app.activate(AddDockApp, p, time);
            }
            1 => {
                if !app.views.is_empty() || app.shell.pins.0[n].len() < 2 {
                    return false;
                }
                let id = &app.shell.pins.0[n][1];
                assert!(!app.options.running(n, id));
                assert!(!app.options.get(n, id).autostart);
                app.activate(Pin(n, 1), p, time);
                assert!(app.picker.is_some());
                app.pointer_motion(point, time);
            }
            2 => {
                let id = &app.shell.pins.0[n][1];
                if builtin {
                    assert!(matches!(
                        app.options.widget(n, id).unwrap().face,
                        instruments::Face::Picker(None)
                    ));
                } else if !app
                    .options
                    .image(n, id)
                    .is_some_and(|image| image.format() == cairo::Format::Rgb24)
                {
                    return false;
                }
                app.button(point, RIGHT, ButtonState::Pressed, time);
                app.button(point, RIGHT, ButtonState::Released, time);
                assert!(app.picker.is_none() && !app.clipboard.test_color());
                app.activate(Pin(n, 1), p, time);
                app.pointer_motion(point, time);
            }
            3 => {
                app.button(point, LEFT, ButtonState::Pressed, time);
                app.button(point, LEFT, ButtonState::Released, time);
            }
            4 => {
                if !app.clipboard.test_color() {
                    app.dirty = true;
                    return false;
                }
                assert!(app.picker.is_none());
                if builtin {
                    let id = &app.shell.pins.0[n][1];
                    assert!(matches!(
                        app.options.widget(n, id).unwrap().face,
                        instruments::Face::Picker(Some([0x33, 0x66, 0x99]))
                    ));
                }
                app.activate(PinMenu(n, 1), p, time);
                app.activate(StopDockApp, p, time);
                assert!(!app.options.running(n, &app.shell.pins.0[n][1]));
                app.activate(PinMenu(n, 1), p, time);
                app.activate(Unpin, p, time);
                println!(
                    "PASS {} DockApp discovery, explicit launch, cancel, color copy and stop",
                    if builtin { "builtin" } else { "external" }
                );
                return true;
            }
            _ => unreachable!(),
        }
        self.stage += 1;
        app.dirty = true;
        false
    }
}
