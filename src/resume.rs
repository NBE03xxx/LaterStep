//! Local login policy and one-shot restore of explicitly remembered applications.
use super::*;
use appearance::Autostart;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
};

pub struct Policy {
    pub scope: Autostart,
    pub excluded: BTreeSet<String>,
    pub restore: bool,
}
impl Policy {
    fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        let scope = match lines.next()? {
            "user" => Autostart::User,
            "all" => Autostart::All,
            "off" => Autostart::Disabled,
            _ => return None,
        };
        let restore = lines.next()?.parse().ok()?;
        let mut excluded = BTreeSet::new();
        for name in lines {
            if !name.ends_with(".desktop")
                || name.contains('/')
                || name.chars().any(char::is_control)
            {
                return None;
            }
            excluded.insert(name.to_owned());
        }
        Some(Self {
            scope,
            restore,
            excluded,
        })
    }
    pub fn load() -> Self {
        match fs::read_to_string(equipment::path("session.conf")) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self {
                scope: appearance::get().autostart,
                restore: false,
                excluded: Default::default(),
            },
            data => data
                .ok()
                .and_then(|s| Self::parse(&s))
                .unwrap_or_else(|| Self::parse("off\nfalse").unwrap()),
        }
    }
}

#[derive(Default, Debug, PartialEq)]
pub struct Window {
    pub space: usize,
    pub maximized: bool,
    pub minimized: bool,
}
#[derive(Default, Debug, PartialEq)]
pub struct Resume {
    pub active: usize,
    pub pending: BTreeMap<String, Window>,
}
fn space(n: &str) -> Option<usize> {
    n.parse::<usize>()
        .ok()
        .filter(|&n| n < workspace::COUNT)
        .map(|n| n.min(workspace::count() - 1))
}
impl Resume {
    fn parse(data: &str) -> Option<Self> {
        let mut lines = data.lines();
        let mut result = Self {
            active: space(lines.next()?)?,
            ..Default::default()
        };
        for line in lines {
            let [id, n, max, min]: [&str; 4] =
                line.split('\t').collect::<Vec<_>>().try_into().ok()?;
            if !pins::valid(id) || id == pins::CENTER || result.pending.len() >= 64 {
                return None;
            }
            let w = Window {
                space: space(n)?,
                maximized: max.parse().ok()?,
                minimized: min.parse().ok()?,
            };
            if result.pending.insert(id.to_string(), w).is_some() {
                return None;
            }
        }
        Some(result)
    }
    fn write(&self) -> String {
        use std::fmt::Write;
        let mut text = self.active.to_string();
        for (id, w) in &self.pending {
            write!(
                text,
                "\n{id}\t{}\t{}\t{}",
                w.space, w.maximized, w.minimized
            )
            .unwrap();
        }
        text
    }
    pub fn take(book: &geometry::Book) -> Self {
        let path = equipment::path("resume.conf");
        let Ok(data) = fs::read_to_string(&path) else {
            return Self::default();
        };
        if fs::remove_file(path).is_err() || !Policy::load().restore {
            return Self::default();
        }
        let mut result = Self::parse(&data).unwrap_or_default();
        result.pending.retain(|id, _| book.contains(id));
        result
    }
}
impl App {
    pub fn save_session(&self) {
        if !login() || !Policy::load().restore {
            return;
        }
        let mut result = Resume {
            active: self.workspace,
            ..Default::default()
        };
        for n in std::iter::once(self.workspace)
            .chain((0..workspace::COUNT).filter(|&n| n != self.workspace))
        {
            let stack = if n == self.workspace {
                &self.views
            } else {
                &self.parked[n]
            };
            for (views, minimized) in [(stack, false), (&self.minimized[n], true)] {
                for v in views.iter().rev() {
                    let Some(id) = v.placement_id() else { continue };
                    if id != pins::CENTER
                        && pins::valid(&id)
                        && self.geometry.contains(&id)
                        && result.pending.len() < 64
                    {
                        result.pending.entry(id).or_insert(Window {
                            space: n,
                            maximized: v.saved.is_some(),
                            minimized: minimized && !v.desktop_hidden,
                        });
                    }
                }
            }
        }
        if equipment::persist("resume.conf", &result.write()).is_err() {
            session::record("resume=save-error");
        } else {
            session::record(&format!("resume=saved count={}", result.pending.len()));
        }
    }
    pub fn resume_window(&mut self, i: usize, id: &str, normal: outputs::Area) {
        if self.resume.pending.is_empty() {
            return;
        }
        let Some(w) = self.resume.pending.remove(id) else {
            return;
        };
        let surface = &self.views[i].surface.clone();
        if w.maximized && self.views[i].saved.is_none() {
            self.maximize_window(surface, true);
            if self.views[i].saved.is_some() {
                self.views[i].saved = Some(normal);
            }
        }
        if w.space != self.workspace {
            let v = self.views.remove(i);
            if v.window.set_activated(false) {
                v.configure();
            }
            self.parked[w.space].push(v);
            self.restore_focus();
        }
        if w.minimized {
            self.minimize_window(surface);
        }
    }
}
pub fn login() -> bool {
    #[cfg(feature = "smoke-test")]
    if std::env::var_os("LATERSTEP_RESUME_TEST").is_some() {
        return true;
    }
    std::env::var("LATERSTEP_SESSION").as_deref() == Ok("1")
        && std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--drm"))
}

#[test]
fn strict_session_files() {
    let p = Policy::parse("user\ntrue\nfoo.desktop\n").unwrap();
    assert!(p.restore && p.excluded.contains("foo.desktop"));
    for bad in ["user", "all\nfalse\n../x.desktop", "all\n1", "bad\ntrue"] {
        assert!(Policy::parse(bad).is_none());
    }
    let data = "2\norg.test.Editor\t1\ttrue\tfalse\nxterm\t3\tfalse\ttrue";
    assert_eq!(Resume::parse(data).unwrap().write(), data);
    let reduced = Resume::parse("8\napp\t7\tfalse\ttrue").unwrap();
    assert_eq!(reduced.active, 3);
    assert_eq!(reduced.pending["app"].space, 3);
    for bad in [
        "9",
        "0\napp\t9\ttrue\tfalse",
        "0\n/bin/sh\t1\ttrue\tfalse",
        "0\napp\t0\ttrue\tfalse\napp\t1\tfalse\tfalse",
    ] {
        assert!(Resume::parse(bad).is_none());
    }
}

// A stale marker from this boot indicates an interrupted desktop session.
// Leave XDG registrations alone and skip automatic launches for one login.
pub fn prepare() -> bool {
    if !login() {
        return false;
    }
    let marker = equipment::path("session.active");
    let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap_or_default();
    let mut recovery = fs::read_to_string(marker).is_ok_and(|s| s.trim() == boot.trim());
    if equipment::persist("session.active", boot.trim()).is_err() {
        session::record("session=marker-error");
    }
    if equipment::path("restore.pending").exists() {
        let ok = std::process::Command::new("/usr/bin/python3")
            .args([
                "-I",
                "-c",
                concat!(
                    include_str!("backup.py"),
                    "\nimport sys\napply_pending(Path(sys.argv[1]))"
                ),
            ])
            .arg(equipment::path(""))
            .status()
            .is_ok_and(|s| s.success());
        session::record(if ok {
            "backup=restored"
        } else {
            "backup=failed"
        });
        recovery |= !ok;
    } else {
        // The restore committed or was cancelled before marker cleanup.
        let _ = fs::remove_file(equipment::path("restore.in-progress"));
    }
    recovery
}

pub fn quarantine(path: &std::path::Path) -> std::io::Result<()> {
    let dir = tempfile::Builder::new()
        .prefix("recovery-")
        .tempdir_in(path.parent().unwrap())?;
    fs::rename(path, dir.path().join(path.file_name().unwrap()))?;
    let _ = dir.keep();
    session::record("session=damaged-config-preserved");
    Ok(())
}
