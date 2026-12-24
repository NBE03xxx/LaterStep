//! LaterStep-only launchers. The compositor serializes changes from all three UI paths.
use super::*;
use gio::prelude::*;
use std::{collections::BTreeMap, io};

const FILE: &str = "login-apps.conf";
type Entries = BTreeMap<String, bool>;

fn parse(data: &str) -> io::Result<Entries> {
    let mut entries = Entries::new();
    for line in data.lines().filter(|l| !l.is_empty()) {
        let (on, id) = line.split_once(' ').ok_or(io::ErrorKind::InvalidData)?;
        if !pins::valid(id)
            || id == pins::CENTER
            || !matches!(on, "+" | "-")
            || entries.insert(id.into(), on == "+").is_some()
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
    }
    Ok(entries)
}

fn load() -> io::Result<Entries> {
    match std::fs::read_to_string(equipment::path(FILE)) {
        Ok(s) => parse(&s),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Entries::new()),
        Err(e) => Err(e),
    }
}

pub fn installed(id: &str) -> Option<gio::DesktopAppInfo> {
    if id == pins::CENTER {
        return None;
    }
    let app = pins::desktop(id)?;
    (!app.is_hidden() && app.should_show()).then_some(app)
}

pub fn enabled() -> Vec<String> {
    load()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(id, on)| on.then_some(id))
        .collect()
}

fn edit(action: &str, id: &str) -> io::Result<&'static str> {
    let mut entries = load()?;
    let message = match action {
        "add" => {
            let Some(app) = installed(id) else {
                return Ok("起動可能なアプリの登録が見つかりません");
            };
            let Some(key) = app
                .id()
                .and_then(|s| s.strip_suffix(".desktop").map(String::from))
                .filter(|k| pins::valid(k))
            else {
                return Ok("このアプリは登録できません");
            };
            if entries.insert(key, true) == Some(true) {
                return Ok("すでに手動登録されています");
            }
            if resume::Policy::load().scope == appearance::Autostart::Disabled {
                "登録しました。自動起動全体がオフになっています"
            } else {
                "ログイン時に起動するアプリに追加しました"
            }
        }
        "remove" if entries.remove(id).is_some() => "手動登録を削除しました",
        "enable" | "disable" if entries.contains_key(id) => {
            entries.insert(id.into(), action == "enable");
            "手動登録を変更しました"
        }
        _ => return Ok("登録が変更されました。一覧を確認してください"),
    };
    let data = entries
        .iter()
        .map(|(id, on)| format!("{} {id}", if *on { "+" } else { "-" }))
        .collect::<Vec<_>>()
        .join("\n");
    equipment::persist(FILE, &data)?;
    Ok(message)
}
pub fn change(action: &str, id: &str) -> &'static str {
    edit(action, id).unwrap_or("手動登録を保存できませんでした")
}

impl App {
    pub fn add_login_app(&mut self, id: &str) {
        self.local_notice("自動起動", change("add", id));
    }
    pub fn session_target(&self, p: Pos) -> bool {
        use smithay::reexports::wayland_server::Resource;
        let Some(pid) = self.preferences.session_pid else {
            return false;
        };
        let Some((i, _, _)) = self.hit(p.to_f64()) else {
            return false;
        };
        let v = &self.views[i];
        v.app_id() == pins::CENTER
            && v.rect().contains(p)
            && v.surface
                .client()
                .and_then(|c| c.get_credentials(&self.dh).ok())
                .is_some_and(|cred| cred.pid as u32 == pid)
    }
}

#[test]
fn only_launchers_with_an_explicit_state() {
    let list = parse("+ example\n- org.test.Other\n").unwrap();
    assert!(list["example"] && !list["org.test.Other"]);
    for bad in [
        "+ ../example",
        "? app",
        "+ a\n- a",
        "+ example --run",
        "+ org.laterstep.ControlCenter",
    ] {
        assert!(parse(bad).is_err());
    }
}
