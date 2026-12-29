//! Freedesktop notifications. Only plain text is kept, for this session only.
use super::*;
use crate::i18n::tr;
use gio::{
    glib::{self, Variant},
    prelude::*,
    DBusConnection, DBusNodeInfo,
};
use smithay::reexports::calloop::{channel, LoopHandle};
use std::{
    collections::VecDeque,
    sync::mpsc,
    time::{Duration, Instant},
};

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
#[cfg(test)]
const LIMIT: usize = 20;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Action {
    Open(u32),
    Remove(u32),
    More(usize),
    Quiet,
    Commands(u64, usize),
    Invoke(u64, usize),
    Apps(usize),
    Mute(u32),
    Resume(usize),
}

#[derive(Default)]
pub(super) struct Inbox {
    connection: Option<DBusConnection>,
    entries: VecDeque<Entry>,
    last: u32,
    revision: u64,
    commands: Option<(u64, usize)>,
    page: usize,
    quiet: bool,
    apps_page: Option<usize>,
    muted: Vec<String>,
    settings_error: bool,
    banner: Option<u32>,
    update_id: Option<u32>,
}

struct Entry {
    id: u32,
    owner: String,
    revision: u64,
    actions: Vec<(String, String)>,
    resident: bool,
    app: String,
    title: String,
    body: String,
    deadline: Option<Instant>,
    transient: bool,
    unread: bool,
    live: bool,
}

fn clean(s: &str, limit: usize) -> String {
    s.chars()
        .take(limit)
        .map(|ch| {
            if ch.is_control() || matches!(ch,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}') {
                ' '
            } else {
                ch
            }
        })
        .collect::<String>()
        .trim()
        .to_owned()
}

impl Entry {
    fn parse(sender: &str, args: &Variant) -> Self {
        let text = |i, n| clean(args.child_value(i).str().unwrap_or(""), n);
        let app = text(0, 40);
        let summary = text(3, 120);
        let hints = glib::VariantDict::new(Some(&args.child_value(6)));
        // Keys are opaque and must be returned unchanged to the sending connection.
        let pairs = args.child_value(5);
        let mut actions = Vec::new();
        for i in 0..(pairs.n_children() / 2).min(16) {
            let key = pairs.child_value(2 * i);
            let key = key.str().unwrap_or("");
            if key.is_empty() || key.len() > 512 {
                continue;
            }
            let label = if key == "default" {
                tr("開く").to_owned()
            } else {
                clean(pairs.child_value(2 * i + 1).str().unwrap_or(""), 60)
            };
            if !label.is_empty() {
                actions.push((key.to_owned(), label));
            }
        }
        let critical = hints.lookup::<u8>("urgency").ok().flatten() == Some(2);
        let timeout = args.child_value(7).get::<i32>().unwrap_or(-1);
        let duration = match timeout {
            0 => None,
            n if n > 0 => Some(Duration::from_millis(n as u64)),
            _ if critical => None,
            _ => Some(Duration::from_secs(appearance::desktop().seconds)),
        };
        Self {
            id: args.child_value(1).get().unwrap_or(0),
            owner: sender.into(),
            actions,
            revision: 0,
            resident: hints
                .lookup::<bool>("resident")
                .ok()
                .flatten()
                .unwrap_or(false),
            app: app.clone(),
            title: if app.is_empty() {
                summary
            } else if summary.is_empty() {
                app
            } else {
                format!("{app}  ·  {summary}")
            },
            body: text(4, 512),
            deadline: duration.map(|d| Instant::now() + d),
            transient: hints
                .lookup::<bool>("transient")
                .ok()
                .flatten()
                .unwrap_or(false),
            live: true,
            unread: true,
        }
    }
}

fn muted_path() -> std::path::PathBuf {
    glib::user_config_dir().join("laterstep/muted-banners")
}

fn read_muted(path: &std::path::Path) -> std::io::Result<Vec<String>> {
    let data = match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        result => result?,
    };
    let mut names: Vec<_> = data
        .lines()
        .map(|line| clean(line, 40))
        .filter(|s| !s.is_empty())
        .collect();
    names.sort();
    names.dedup();
    Ok(names)
}

impl Inbox {
    fn set_muted(&mut self, path: &std::path::Path, app: &str, mute: bool) -> std::io::Result<()> {
        use std::io::Write;
        let mut names = read_muted(path)?;
        match (names.binary_search_by(|s| s.as_str().cmp(app)), mute) {
            (Ok(i), false) => {
                names.remove(i);
            }
            (Err(i), true) if !app.is_empty() => names.insert(i, app.to_owned()),
            _ => {
                self.muted = names;
                return Ok(());
            }
        }
        let folder = path.parent().unwrap();
        std::fs::create_dir_all(folder)?;
        let mut file = tempfile::NamedTempFile::new_in(folder)?;
        for name in &names {
            writeln!(file, "{name}")?;
        }
        file.persist(path)?;
        self.muted = names;
        Ok(())
    }

    pub(super) fn available(&self) -> bool {
        // A local update remains accessible without an external notification bus.
        self.connection.is_some() || self.update_id.is_some()
    }
    pub(super) fn count(&self) -> String {
        let n = self.entries.iter().filter(|e| e.unread).count();
        if self.quiet {
            format!("− {n}")
        } else {
            n.to_string()
        }
    }
    fn signal(&self, e: &Entry, reason: u32) {
        if e.live {
            if let Some(bus) = &self.connection {
                let _ = bus.emit_signal(
                    Some(&e.owner),
                    PATH,
                    NAME,
                    "NotificationClosed",
                    Some(&(e.id, reason).to_variant()),
                );
            }
        }
    }
    fn remove(&mut self, id: u32, reason: u32) {
        if let Some(i) = self.entries.iter().position(|n| n.id == id) {
            let e = self.entries.remove(i).unwrap();
            self.signal(&e, reason);
            if self.update_id == Some(id) {
                self.update_id = None;
            }
            if self.banner == Some(id) {
                self.banner = None;
            }
        }
    }
    fn push(&mut self, mut e: Entry, show: bool) -> u32 {
        if let Some(i) = self
            .entries
            .iter()
            .position(|old| old.live && old.id == e.id && old.owner == e.owner)
        {
            self.entries.remove(i);
        } else {
            if self.entries.len() >= appearance::desktop().limit {
                self.remove(self.entries.back().unwrap().id, 4);
            }
            loop {
                self.last = self.last.wrapping_add(1).max(1);
                if !self.entries.iter().any(|old| old.id == self.last) {
                    break;
                }
            }
            e.id = self.last;
        }
        self.revision = self.revision.wrapping_add(1);
        e.revision = self.revision;
        let id = e.id;
        if show && !self.quiet && !self.muted.contains(&e.app) {
            self.banner = Some(id);
        } else if !show || self.quiet || self.banner == Some(id) {
            self.banner = None;
        }
        self.entries.push_front(e);
        id
    }
    fn expire(&mut self, now: Instant) -> bool {
        let mut dirty = false;
        while let Some(i) = self
            .entries
            .iter()
            .position(|e| e.deadline.is_some_and(|d| d <= now))
        {
            let e = &self.entries[i];
            if e.transient {
                self.remove(e.id, 1);
                dirty = true;
            } else {
                self.signal(e, 1);
                if self.banner == Some(e.id) {
                    self.banner = None;
                    dirty = true;
                }
                dirty |= !e.actions.is_empty();

                self.entries[i].live = false;
                self.entries[i].deadline = None;
            }
        }
        dirty
    }
    // Never dispatch a stale button after a replacement, expiry or withdrawal.
    fn invoke(&mut self, id: u32, revision: u64, index: usize) {
        let Some(e) = self.entries.iter().find(|e| {
            e.id == id
                && e.revision == revision
                && e.live
                && e.deadline.is_none_or(|t| Instant::now() < t)
        }) else {
            return;
        };
        let Some((key, _)) = e.actions.get(index) else {
            return;
        };
        let Some(bus) = &self.connection else { return };
        if bus
            .emit_signal(
                Some(&e.owner),
                PATH,
                NAME,
                "ActionInvoked",
                Some(&(id, key.as_str()).to_variant()),
            )
            .is_ok()
            && !e.resident
        {
            self.remove(id, 2);
        }
    }
    pub(super) fn act(&mut self, action: Action, selected: u32) -> u32 {
        self.page = 0;
        self.banner = None;
        let commands = self.commands.take();
        let previous = self.apps_page.take().unwrap_or(0);
        let id = match action {
            Action::Commands(revision, page) => {
                self.commands = Some((revision, page));
                return selected;
            }
            Action::Invoke(revision, index) => {
                if commands.is_some_and(|(r, _)| r == revision) {
                    self.invoke(selected, revision, index);
                }
                return selected;
            }
            Action::Apps(page) => {
                self.apps_page = Some(page);
                return selected;
            }
            Action::Mute(_) | Action::Resume(_) => {
                let name = match action {
                    Action::Mute(id) => self
                        .entries
                        .iter()
                        .find(|e| e.id == id && id == selected)
                        .map(|e| e.app.clone()),
                    Action::Resume(i) => self.muted.get(i).cloned(),
                    _ => None,
                };
                if let Some(name) = name {
                    self.settings_error = self
                        .set_muted(&muted_path(), &name, matches!(action, Action::Mute(_)))
                        .is_err();
                }
                self.apps_page = Some(previous);
                return selected;
            }
            Action::More(page) => {
                self.page = page;
                selected
            }
            Action::Quiet => {
                self.quiet = !self.quiet;
                selected
            }
            Action::Remove(id) => {
                self.remove(id, 2);
                0
            }
            Action::Open(id) => id,
        };
        let i = self.entries.iter().position(|e| e.id == id).unwrap_or(0);
        if let Some(e) = self.entries.get_mut(i) {
            e.unread = false;
            e.id
        } else {
            0
        }
    }
    pub(super) fn menu(&self, tiles: &mut Vec<Tile>, p: Pos, area: outputs::Area, id: u32) {
        let width = scaled_menu_width(420, area.size.w);
        let rows = if let Some((revision, page)) = self.commands {
            self.command_rows(id, revision, page, area.size.h)
        } else if let Some(page) = self.apps_page {
            self.app_rows(id, page, area.size.h)
        } else {
            self.history_rows(id, width, area.size.h)
        };
        let x = p.x.clamp(area.loc.x, area.loc.x + area.size.w - width);
        let top =
            p.y.min((area.loc.y + area.size.h - rows.len() as i32 * row_height()).max(area.loc.y));
        for (i, (s, c)) in rows.into_iter().enumerate() {
            tiles.push(Tile::new(
                x,
                top + i as i32 * row_height(),
                width,
                s,
                i == 0,
                c,
            ));
        }
    }
    fn command_rows(
        &self,
        id: u32,
        revision: u64,
        page: usize,
        height: i32,
    ) -> Vec<(String, Control)> {
        let mut rows = vec![
            (tr("通知の操作     ×").into(), Control::Dismiss),
            (
                tr("‹  通知に戻る").into(),
                Control::Notice(Action::Open(id)),
            ),
        ];
        let Some(e) = self
            .entries
            .iter()
            .find(|e| e.id == id && e.revision == revision && e.live)
        else {
            rows.push((tr("この通知の操作は終了しました").into(), Control::Dismiss));
            return rows;
        };
        rows.push((e.title.clone(), Control::Dismiss));
        let size = (height / row_height() - 4).clamp(1, 10) as usize;
        let pages = e.actions.len().div_ceil(size).max(1);
        let page = page.min(pages - 1);
        for (i, (_, label)) in e.actions.iter().enumerate().skip(page * size).take(size) {
            rows.push((label.clone(), Control::Notice(Action::Invoke(revision, i))));
        }
        if pages > 1 {
            rows.push((
                format!("{}    {}/{}  ›", tr("次のページ"), page + 1, pages),
                Control::Notice(Action::Commands(revision, (page + 1) % pages)),
            ));
        }
        rows
    }
    fn app_rows(&self, id: u32, page: usize, height: i32) -> Vec<(String, Control)> {
        let mut rows = vec![
            (tr("アプリ別のバナー設定     ×").into(), Control::Dismiss),
            (
                tr("‹  通知に戻る").into(),
                Control::Notice(Action::Open(id)),
            ),
        ];
        if self.settings_error {
            rows.push((
                tr("設定ファイルを読み書きできません").into(),
                Control::Dismiss,
            ));
        }
        if let Some(e) = self
            .entries
            .iter()
            .find(|e| e.id == id && !e.app.is_empty() && !self.muted.contains(&e.app))
        {
            rows.push((
                format!("{}    {}", tr("停止する"), e.app),
                Control::Notice(Action::Mute(id)),
            ));
        }
        if self.muted.is_empty() {
            rows.push((tr("停止中のアプリはありません").into(), Control::Dismiss));
        } else {
            let size = (height / row_height() - rows.len() as i32 - 1).clamp(1, 10) as usize;
            let pages = self.muted.len().div_ceil(size);
            let page = page.min(pages - 1);
            for (i, name) in self.muted.iter().enumerate().skip(page * size).take(size) {
                rows.push((
                    format!("{}    {name}", tr("再開する")),
                    Control::Notice(Action::Resume(i)),
                ));
            }
            if pages > 1 {
                rows.push((
                    format!("{}    {}/{}  ›", tr("次のページ"), page + 1, pages),
                    Control::Notice(Action::Apps((page + 1) % pages)),
                ));
            }
        }
        rows
    }
    fn history_rows(&self, id: u32, width: i32, height: i32) -> Vec<(String, Control)> {
        let mut rows = vec![(tr("通知     ×").to_owned(), Control::Dismiss)];
        if let Some(i) = self.entries.iter().position(|e| e.id == id) {
            let e = &self.entries[i];
            rows.push((
                format!("{}/{}  {}", i + 1, self.entries.len(), e.title),
                Control::Dismiss,
            ));
            let columns = ((width - 20) / 16).max(1) as usize;
            let commands = !e.actions.is_empty() || self.update_id == Some(id);
            let lines = (height / row_height() - 8 - i32::from(commands)).clamp(1, 5) as usize;
            let chars: Vec<_> = e.body.chars().collect();
            let pages = chars.len().div_ceil(columns * lines).max(1);
            let page = self.page % pages;
            for chunk in chars.chunks(columns).skip(page * lines).take(lines) {
                rows.push((chunk.iter().collect(), Control::Dismiss));
            }
            if pages > 1 {
                let more = if page + 1 == pages {
                    tr("先頭に戻る")
                } else {
                    tr("続きを読む")
                };
                rows.push((
                    format!("{}  {}/{}    {more}  ›", tr("本文"), page + 1, pages),
                    Control::Notice(Action::More((page + 1) % pages)),
                ));
            }
            if self.update_id == Some(id) {
                rows.push((tr("LaterStep について").into(), Control::Updates));
            } else if commands {
                // Keep the row in place so that expiry cannot move "remove" under the pointer.
                rows.push(if e.live {
                    (
                        tr("通知の操作  ›").into(),
                        Control::Notice(Action::Commands(e.revision, 0)),
                    )
                } else {
                    (tr("操作期限が切れました").into(), Control::Dismiss)
                });
            }
            if i > 0 {
                rows.push((
                    tr("‹  新しい通知").into(),
                    Control::Notice(Action::Open(self.entries[i - 1].id)),
                ));
            }
            if let Some(old) = self.entries.get(i + 1) {
                rows.push((
                    tr("以前の通知  ›").into(),
                    Control::Notice(Action::Open(old.id)),
                ));
            }
            rows.push((
                tr("この通知を消す").into(),
                Control::Notice(Action::Remove(id)),
            ));
        } else if let Some(first) = self.entries.front() {
            rows.push((
                tr("最新の通知を読む").into(),
                Control::Notice(Action::Open(first.id)),
            ));
        } else {
            rows.push((tr("通知はありません").into(), Control::Dismiss));
        }
        rows.push((
            if self.quiet {
                tr("バナー表示を再開")
            } else {
                tr("バナー表示を一時停止")
            }
            .into(),
            Control::Notice(Action::Quiet),
        ));
        rows.push((
            tr("アプリ別のバナー設定  ›").into(),
            Control::Notice(Action::Apps(0)),
        ));
        rows
    }
    pub(super) fn read_update(&mut self) {
        if let Some(id) = self.update_id {
            if self.banner == Some(id) {
                self.banner = None;
            }
            if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
                entry.unread = false;
            }
        }
    }
    pub(super) fn overlay(&self, tiles: &mut Vec<Tile>, area: outputs::Area) {
        let Some(e) = self.entries.iter().find(|n| Some(n.id) == self.banner) else {
            return;
        };
        let w = scaled_menu_width(400, area.size.w - 96);
        if w < 140 {
            return;
        }
        let x = area.loc.x + area.size.w - 90 - w;
        for (i, s) in [&e.title, &e.body].into_iter().enumerate() {
            if i == 1 && s.is_empty() {
                break;
            }
            tiles.insert(
                0,
                Tile::new(
                    x,
                    12 + i as i32 * row_height(),
                    w,
                    s.clone(),
                    i == 0,
                    if self.update_id == Some(e.id) {
                        Control::Updates
                    } else {
                        Control::Notice(Action::Open(e.id))
                    },
                ),
            );
        }
    }
}

impl App {
    pub fn clipboard_notice(&mut self, message: &str) {
        self.local_notice("クリップボード", message)
    }
    pub fn update_notice(&mut self, version: &str) {
        if !self.preferences.status.notifications {
            return;
        }
        let show = !self.lock.active
            && !self.cast.active
            && !self.cast.asking()
            && appearance::desktop().banners;
        let inbox = &mut self.shell.status.inbox;
        let id = inbox.push(
            Entry {
                id: 0,
                owner: String::new(),
                revision: 0,
                actions: vec![],
                resident: false,
                app: "LaterStep".into(),
                title: format!("LaterStep {version}"),
                body: tr("更新があります。クリックして確認").into(),
                deadline: Some(Instant::now() + Duration::from_secs(8)),
                transient: false,
                unread: true,
                live: false,
            },
            show,
        );
        inbox.update_id = Some(id);
        self.dirty = true;
    }
    pub fn local_notice(&mut self, title: &str, message: &str) {
        if self.lock.active || self.cast.active || self.cast.asking() {
            return;
        }
        self.shell.status.inbox.push(
            Entry {
                id: 0,
                owner: String::new(),
                revision: 0,
                actions: vec![],
                resident: false,
                app: "LaterStep".into(),
                title: tr(title).into(),
                body: tr(message).into(),
                deadline: Some(Instant::now() + Duration::from_secs(2)),
                transient: true,
                unread: false,
                live: false,
            },
            true,
        );
        self.dirty = true;
    }
    pub fn notice_timeout(&self) -> Option<Duration> {
        self.shell
            .status
            .inbox
            .entries
            .iter()
            .filter_map(|n| n.deadline)
            .min()
            .map(|d| d.saturating_duration_since(Instant::now()))
    }
    pub fn update_notices(&mut self) {
        let inbox = &mut self.shell.status.inbox;
        if self.lock.active || self.cast.active || self.cast.asking() {
            inbox.banner = None;
            if matches!(self.shell.center, Some(CenterPage::Notices(_))) {
                self.shell.dismiss_menu();
                self.dirty = true;
            }
        }
        self.dirty |= self.shell.status.inbox.expire(Instant::now()) && !self.lock.active;
    }
}

enum Event {
    Ready(DBusConnection),
    Post(Entry, mpsc::Sender<u32>),
    Close(String, u32, mpsc::Sender<bool>),
}

pub fn start(handle: LoopHandle<'static, App>, direct: bool) -> outputs::Result<()> {
    let cfg = &appearance::get().status;
    let test = cfg!(feature = "smoke-test") && std::env::var_os("LATERSTEP_NOTICE_TEST").is_some();
    if !cfg.notifications
        || !(test || direct && std::env::var("LATERSTEP_SESSION").as_deref() == Ok("1"))
    {
        return Ok(());
    }
    let (tx, rx) = channel::channel();
    handle.insert_source(rx, |event, _, app| {
        let inbox = &mut app.shell.status.inbox;
        let show = !app.lock.active && !app.cast.active && !app.cast.asking();
        match event {
            channel::Event::Msg(Event::Ready(c)) => {
                inbox.connection = Some(c);
                inbox.quiet = !appearance::desktop().banners;
                match read_muted(&muted_path()) {
                    Ok(names) => inbox.muted = names,
                    Err(_) => inbox.settings_error = true,
                }
            }
            channel::Event::Msg(Event::Post(e, result)) => {
                let id = inbox.push(e, show && app.shell.menu.is_none());
                let _ = result.send(id);
            }
            channel::Event::Msg(Event::Close(owner, id, result)) => {
                let found = inbox
                    .entries
                    .iter()
                    .any(|e| e.live && e.id == id && e.owner == owner);
                if found {
                    inbox.remove(id, 3);
                }
                let _ = result.send(found);
                if !found {
                    return;
                }
            }
            channel::Event::Closed => {
                if inbox.connection.is_none() {
                    return;
                }
                *inbox = Inbox::default();
            }
        }
        app.dirty |= !app.lock.active;
    })?;
    std::thread::Builder::new()
        .name("notifications".into())
        .spawn(move || {
            let ctx = glib::MainContext::new();
            let _ = ctx.with_thread_default(|| {
                if let Err(e) = serve(tx) {
                    eprintln!("notifications: {e}");
                }
            });
        })?;
    Ok(())
}

fn serve(tx: channel::Sender<Event>) -> outputs::Result<()> {
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)?;
    bus.set_exit_on_close(false);
    let info = DBusNodeInfo::for_xml(include_str!("../portal/notifications.xml"))?
        .lookup_interface(NAME)
        .unwrap();
    let channel = tx.clone();
    let object = bus
        .register_object(PATH, &info)
        .method_call(move |_, sender, _, _, method, args, inv| {
            let sender = sender.unwrap_or_default();
            let wait = Duration::from_secs(2);
            match method {
                "GetCapabilities" => {
                    inv.return_value(Some(&(vec!["body", "actions"],).to_variant()))
                }
                "GetServerInformation" => inv.return_value(Some(
                    &("LaterStep", "LaterStep", env!("CARGO_PKG_VERSION"), "1.3").to_variant(),
                )),
                "Notify" => {
                    let (reply, rx) = mpsc::channel();
                    let _ = channel.send(Event::Post(Entry::parse(sender, &args), reply));
                    match rx.recv_timeout(wait) {
                        Ok(id) => inv.return_value(Some(&(id,).to_variant())),
                        Err(_) => inv
                            .return_dbus_error("org.freedesktop.DBus.Error.Failed", "Unavailable"),
                    }
                }
                "CloseNotification" => {
                    let (reply, rx) = mpsc::channel();
                    let _ = channel.send(Event::Close(
                        sender.into(),
                        args.child_value(0).get().unwrap_or(0),
                        reply,
                    ));
                    if rx.recv_timeout(wait) == Ok(true) {
                        inv.return_value(None);
                    } else {
                        inv.return_dbus_error(
                            "org.freedesktop.DBus.Error.InvalidArgs",
                            "Unknown notification",
                        );
                    }
                }
                _ => inv.return_dbus_error(
                    "org.freedesktop.DBus.Error.UnknownMethod",
                    "Unsupported method",
                ),
            }
        })
        .build()?;
    let result = bus.call_sync(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "RequestName",
        Some(&(NAME, 4u32).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        1500,
        gio::Cancellable::NONE,
    )?;
    if result.child_value(0).get::<u32>() != Some(1) {
        let _ = bus.unregister_object(object);
        return Ok(());
    }
    tx.send(Event::Ready(bus.clone()))
        .map_err(|_| "session closed")?;
    let context = glib::MainContext::ref_thread_default();
    while !bus.is_closed() {
        context.iteration(true);
    }
    Ok(())
}

#[cfg(feature = "smoke-test")]
impl App {
    pub fn check_notices(&mut self, stage: &mut u8, time: u32) -> bool {
        let contents = |app: &App| {
            app.panels()
                .iter()
                .any(|t| t.label.text.contains("LaterStep-test"))
        };
        let click = |app: &mut App, x: i32, y: i32| {
            let p = Pos::from((x, y)).to_f64();
            app.motion(p, time);
            app.button(p, LEFT, ButtonState::Pressed, time);
            app.button(p, LEFT, ButtonState::Released, time);
        };
        let choose = |app: &mut App, action: Action| {
            let tile = app
                .panels()
                .into_iter()
                .find(|t| t.action == Control::Notice(action))
                .unwrap();
            click(app, tile.rect.loc.x + 10, tile.rect.loc.y + 10);
        };
        let inbox = &self.shell.status.inbox;
        let x = self.shell.size.w - 40;
        match *stage {
            0 if inbox.available() => {
                assert_eq!(
                    self.control((x, 155).into()),
                    Some(Control::Status(status::Item::Notifications))
                );
                println!("notice-ready");
            }
            1 if std::env::var("LATERSTEP_NOTICE_TEST").as_deref() == Ok("tb")
                && inbox.count() == "1" =>
            {
                let e = &inbox.entries[0];
                assert_eq!(e.app, "Thunderbird");
                assert_eq!(inbox.banner, Some(e.id));
                let revision = e.revision;
                click(self, x, 155);
                choose(self, Action::Commands(revision, 0));
                choose(self, Action::Invoke(revision, 0));
                println!("PASS Thunderbird notification and action");
                return true;
            }
            1 if contents(self) => {
                assert_eq!(inbox.count(), "1");
                self.cast.active = true;
                assert!(!contents(self));
                self.cast.active = false;
                self.lock.active = true;
                assert!(!contents(self));
                self.lock.active = false;
                click(self, x - 160, 20);
                assert!(contents(self));
                assert_eq!(self.shell.status.inbox.count(), "0");
                self.cast.active = true;
                self.update_notices();
                assert!(self.shell.menu.is_none() && !contents(self));
                self.cast.active = false;
                click(self, x, 155);
                assert!(contents(self));
                assert_eq!(
                    self.control((x, 290).into()),
                    Some(Control::Notice(Action::Quiet))
                );
                click(self, x, 290);
                assert_eq!(self.shell.status.inbox.count(), "− 0");
                click(self, 5, 5);
                println!("notice-quiet");
            }
            2 if inbox.count() == "− 1" => {
                assert!(!contents(self));
                click(self, x, 155);
                assert!(contents(self));
                let id = self.shell.status.inbox.entries[0].id;
                self.activate(Control::Notice(Action::Remove(id)), (x, 155).into(), time);
                assert_eq!(self.shell.status.inbox.entries.len(), 1);
                choose(self, Action::Quiet);
                let first = self.shell.status.inbox.entries[0].id;
                choose(self, Action::Apps(0));
                choose(self, Action::Mute(first));
                assert_eq!(read_muted(&muted_path()).unwrap(), ["probeA"]);
                choose(self, Action::Open(first));
                choose(self, Action::Remove(first));
                click(self, 5, 5);
                println!("notice-muted");
            }
            3 if inbox.count() == "1" => {
                assert!(!contents(self));
                assert_eq!(inbox.entries[0].app, "probeA");
                println!("notice-filtered");
            }
            4 if inbox.count() == "2" => {
                assert!(contents(self));
                assert_eq!(inbox.entries[0].app, "probeB");
                click(self, x, 155);
                choose(self, Action::Apps(0));
                choose(self, Action::Resume(0));
                assert!(read_muted(&muted_path()).unwrap().is_empty());
                click(self, 5, 5);
                println!("notice-resumed");
            }
            5 if inbox.count() == "2" && contents(self) => {
                assert_eq!(inbox.entries[0].app, "probeA");
                println!("notice-action-ready");
            }
            6 if inbox
                .entries
                .front()
                .is_some_and(|e| e.app == "action-probe") =>
            {
                let e = &inbox.entries[0];
                let revision = e.revision;
                assert_eq!(e.actions[0].1, tr("開く"));
                click(self, x, 155);
                choose(self, Action::Commands(revision, 0));
                choose(self, Action::Invoke(revision, 1));
                assert!(self.shell.menu.is_none());
                assert!(self
                    .shell
                    .status
                    .inbox
                    .entries
                    .iter()
                    .any(|e| e.revision == revision));
                println!("notice-resident");
            }
            7 if inbox
                .entries
                .front()
                .is_some_and(|e| e.app == "default-probe") =>
            {
                let revision = inbox.entries[0].revision;
                click(self, x, 155);
                choose(self, Action::Commands(revision, 0));
                choose(self, Action::Invoke(revision, 0));
                assert!(!self
                    .shell
                    .status
                    .inbox
                    .entries
                    .iter()
                    .any(|e| e.revision == revision));
                println!("PASS notification banner, lock and sharing privacy, unread count, quiet mode, per-app settings, actions and dismissal");
                return true;
            }
            _ => return false,
        }
        *stage += 1;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn entry(owner: &str, id: u32) -> Entry {
        Entry {
            id,
            owner: owner.into(),
            actions: vec![],
            revision: 0,
            resident: false,
            app: owner.into(),
            title: "Title".into(),
            body: "Body".into(),
            deadline: None,
            transient: false,
            unread: true,
            live: true,
        }
    }
    #[test]
    fn update_shortcut_is_internal_and_survives_banner_expiry() {
        let mut inbox = Inbox::default();
        let mut notice = entry("", 0);
        notice.live = false;
        notice.deadline = Some(Instant::now());
        let id = inbox.push(notice, true);
        inbox.update_id = Some(id);
        assert!(inbox.available());
        let other = inbox.push(entry("LaterStep", id), true);
        assert_ne!(other, id);
        inbox.expire(Instant::now());
        assert!(inbox
            .history_rows(id, 400, 800)
            .iter()
            .any(|r| r.1 == Control::Updates));
        assert!(!inbox
            .history_rows(other, 400, 800)
            .iter()
            .any(|r| r.1 == Control::Updates));
        inbox.read_update();
        assert_eq!(inbox.banner, Some(other));
        assert!(!inbox.entries.iter().find(|e| e.id == id).unwrap().unread);
        inbox.remove(id, 2);
        assert_eq!(inbox.update_id, None);
        assert!(!inbox.available());
    }
    #[test]
    fn replacement_and_history_bound() {
        let mut inbox = Inbox::default();
        let first = inbox.push(entry(":1", 0), true);
        assert_ne!(first, 0);
        assert_eq!(inbox.push(entry(":1", first), true), first);
        assert_eq!(inbox.entries.len(), 1);
        assert_ne!(inbox.push(entry(":2", first), true), first);
        for _ in 0..LIMIT {
            inbox.push(entry(":1", 0), false);
        }
        assert_eq!(inbox.entries.len(), LIMIT);
        assert!(inbox.banner.is_none());
        assert!(!inbox.entries.iter().any(|e| e.id == first));
        assert_eq!(clean("日\n本\u{202e}語", 4), "日 本");
    }
    #[test]
    fn history_pages_and_unread() {
        let mut inbox = Inbox::default();
        let mut e = entry(":1", 0);
        e.body = format!("{}末尾", "字".repeat(125));
        let id = inbox.push(e, true);
        assert_eq!(inbox.act(Action::Open(0), 0), id);
        assert_eq!(inbox.count(), "0");
        let mut tiles = Vec::new();
        let area = outputs::Area::from_size((800, 600).into());
        inbox.menu(&mut tiles, (0, 0).into(), area, id);
        assert!(tiles
            .iter()
            .any(|t| t.action == Control::Notice(Action::More(1))));
        inbox.act(Action::More(1), id);
        tiles.clear();
        inbox.menu(&mut tiles, (0, 0).into(), area, id);
        assert!(tiles.iter().any(|t| t.label.text == "末尾"));
    }
    #[test]
    fn muted_senders_preserve_other_banners_and_history() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("muted");
        let mut inbox = Inbox::default();
        inbox.set_muted(&file, "A", true).unwrap();
        let mut inbox = Inbox {
            muted: read_muted(&file).unwrap(),
            ..Inbox::default()
        };
        let b = inbox.push(entry("B", 0), true);
        let mut a = entry("A", 0);
        a.owner = ":other".into();
        inbox.push(a, true);
        assert_eq!(inbox.banner, Some(b));
        assert_eq!(inbox.count(), "2");
        let mut replace = entry("B", b);
        replace.app = "A".into();
        inbox.push(replace, true);
        assert_eq!(inbox.banner, None);
        assert!(inbox.set_muted(&file.join("bad"), "A", false).is_err());
        assert_eq!(inbox.muted, ["A"]);
        inbox.set_muted(&file, "A", false).unwrap();
        assert!(read_muted(&file).unwrap().is_empty());
    }

    #[test]
    fn app_settings_page_without_history() {
        let mut inbox = Inbox {
            muted: (0..21).map(|n| format!("app{n}")).collect(),
            ..Inbox::default()
        };
        inbox.act(Action::Apps(1), 0);
        let rows = inbox.app_rows(0, 1, 8 * row_height());
        assert_eq!(rows.len(), 8);
        assert_eq!(rows[2].1, Control::Notice(Action::Resume(5)));
        assert_eq!(rows.last().unwrap().1, Control::Notice(Action::Apps(2)));
    }

    #[test]
    fn commands_are_bound_to_a_live_revision() {
        let mut inbox = Inbox::default();
        let mut e = entry("test", 0);
        e.actions.push(("default".into(), "開く".into()));
        let id = inbox.push(e, true);
        let old = inbox.revision;
        let visible = |inbox: &Inbox, r| {
            inbox
                .command_rows(id, r, 0, 400)
                .iter()
                .any(|(_, c)| matches!(c, Control::Notice(Action::Invoke(..))))
        };
        assert!(visible(&inbox, old));
        let now = Instant::now();
        let mut updated = entry("test", id);
        updated.deadline = Some(now);
        updated.actions.push(("other".into(), "Other".into()));
        assert_eq!(inbox.push(updated, true), id);
        assert!(!visible(&inbox, old));
        assert!(visible(&inbox, inbox.revision));
        let rows = inbox.history_rows(id, 420, 600);
        assert!(inbox.expire(now));
        assert!(!visible(&inbox, inbox.revision));
        let expired = inbox.history_rows(id, 420, 600);
        assert_eq!(rows.len(), expired.len());
        assert!(!expired
            .iter()
            .any(|(_, c)| matches!(c, Control::Notice(Action::Commands(..)))));
    }

    #[test]
    fn transient_expires_without_history() {
        let mut inbox = Inbox::default();
        let now = Instant::now();
        for transient in [true, false] {
            let mut note = entry(":1", 0);
            note.transient = transient;
            note.deadline = Some(now);
            inbox.push(note, true);
        }
        let permanent = inbox.push(entry(":1", 0), true);
        assert!(inbox.expire(now));
        assert_eq!(inbox.entries.len(), 2);
        assert!(!inbox.entries[1].live);
        assert_eq!(inbox.banner, Some(permanent));
    }
}
