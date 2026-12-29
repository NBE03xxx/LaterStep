//! Startup policy. Keep inactive workspace slots intact across changes.
use crate::{pins, workspace::COUNT};
use gio::glib::KeyFile;
use std::collections::HashSet;

pub struct Desktop {
    pub frames: crate::headerbar::Rules,
    pub count: usize,
    names: [String; COUNT],
    pub hidden: HashSet<String>,
    pub first: HashSet<String>,
    pub remember_apps: bool,
    pub left: bool,
    pub buttons: crate::buttons::Style,
    pub minimize: bool,
    pub maximize: bool,
    pub seconds: u64,
    pub limit: usize,
    pub banners: bool,
}
impl Desktop {
    pub fn load(file: &KeyFile) -> Self {
        let number = |key, default, lo, hi| {
            file.integer("Desktop", key)
                .ok()
                .filter(|v| (lo..=hi).contains(v))
                .unwrap_or(default)
        };
        let flag = |key, default| file.boolean("Desktop", key).unwrap_or(default);
        let ids = |key| {
            file.string("Desktop", key)
                .unwrap_or_default()
                .split(';')
                .filter(|id| pins::valid(id))
                .map(str::to_owned)
                .collect()
        };
        Self {
            frames: crate::headerbar::Rules::read(file),
            count: number("Count", 4, 1, COUNT as i32) as usize,
            names: std::array::from_fn(|i| {
                file.string("Desktop", &format!("Name{}", i + 1))
                    .unwrap_or_default()
                    .trim()
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(20)
                    .collect()
            }),
            hidden: ids("Hidden"),
            first: ids("First"),
            remember_apps: flag("RememberApps", false),
            left: flag("Left", false),
            buttons: crate::buttons::Style::parse(
                file.string("Desktop", "ButtonStyle")
                    .as_deref()
                    .unwrap_or(""),
            ),
            minimize: flag("Minimize", true),
            maximize: flag("Maximize", true),
            seconds: number("Seconds", 6, 1, 60) as u64,
            limit: number("History", 20, 1, 100) as usize,
            banners: flag("Banners", true),
        }
    }
    pub fn name(&self, i: usize) -> String {
        if self.names[i].is_empty() {
            crate::i18n::tr("ワークスペース {number}").replace("{number}", &(i + 1).to_string())
        } else {
            format!("{}  {}", i + 1, self.names[i])
        }
    }
}
#[test]
fn policy() {
    let f = KeyFile::new();
    f.set_integer("Desktop", "Count", 1);
    f.set_string("Desktop", "Name9", "  資料  ");
    f.set_integer("Desktop", "History", 0);
    f.set_string("Desktop", "Hidden", "a;../bad;b");
    let d = Desktop::load(&f);
    assert_eq!(d.count, 1);
    assert_eq!(d.name(8), "9  資料");
    assert_eq!(d.limit, 20);
    assert_eq!(d.hidden.len(), 2);
    f.set_integer("Desktop", "Count", 10);
    assert_eq!(Desktop::load(&f).count, 4);
}
