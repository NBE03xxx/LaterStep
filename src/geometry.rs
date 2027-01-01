//! Explicit per-application placement, relative to the selected logical output.
use super::*;
use outputs::Area;
use std::collections::BTreeMap;

const FILE: &str = "windows.conf";
#[derive(Clone, Debug, PartialEq)]
struct Record {
    output: String,
    rect: Area,
}
#[derive(Default, PartialEq, Debug)]
pub(crate) struct Book(BTreeMap<String, Record>);

fn identifier(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 512 && !s.chars().any(char::is_control)
}
impl Record {
    fn parse(line: &str) -> Option<(&str, Self)> {
        let [id, output, x, y, w, h]: [&str; 6] =
            line.split('\t').collect::<Vec<_>>().try_into().ok()?;
        let rect = Area::new(
            (x.parse::<i32>().ok()?, y.parse::<i32>().ok()?).into(),
            (w.parse::<i32>().ok()?, h.parse::<i32>().ok()?).into(),
        );
        if !identifier(id)
            || !identifier(output)
            || ![rect.loc.x, rect.loc.y]
                .iter()
                .all(|n| (-131072..=131072).contains(n))
            || ![rect.size.w, rect.size.h]
                .iter()
                .all(|n| (1..=32768).contains(n))
        {
            return None;
        }
        Some((
            id,
            Self {
                output: output.into(),
                rect,
            },
        ))
    }
}
impl Book {
    pub fn load() -> Self {
        let data = std::fs::read_to_string(equipment::path(FILE)).unwrap_or_default();
        Self::parse(&data)
    }
    fn parse(data: &str) -> Self {
        Self(
            data.lines()
                .filter_map(Record::parse)
                .map(|(k, v)| (k.to_owned(), v))
                .collect(),
        )
    }
    fn write(&self) -> String {
        use std::fmt::Write;
        let mut text = String::new();
        for (id, r) in &self.0 {
            let Area { loc, size } = r.rect;
            writeln!(
                text,
                "{id}\t{}\t{}\t{}\t{}\t{}",
                r.output, loc.x, loc.y, size.w, size.h
            )
            .unwrap();
        }
        text
    }
    pub fn contains(&self, id: &str) -> bool {
        self.0.contains_key(id)
    }
}
impl View {
    pub(crate) fn placement_id(&self) -> Option<String> {
        if let Some(x) = self.window.x11_surface() {
            if x.is_override_redirect() || x.is_popup() || x.is_transient_for().is_some() {
                return None;
            }
        } else if self.top().parent().is_some() {
            return None;
        }
        let id = self.app_id();
        identifier(&id).then_some(id)
    }
}
impl App {
    pub(crate) fn remember_window(&mut self, i: usize, forget: bool) {
        let v = &self.views[i];
        let Some(id) = v.placement_id() else { return };
        let mut next = Book(self.geometry.0.clone());
        if forget {
            next.0.remove(&id);
        } else {
            if self.areas.is_empty() || v.fullscreen() || v.saved.is_some() || v.folded() {
                return;
            }
            let mut rect = v.rect();
            let n = outputs::dominant(&self.areas, rect);
            rect.loc -= self.areas[n].loc;
            next.0.insert(
                id,
                Record {
                    output: self.layout[n].0.clone(),
                    rect,
                },
            );
        }
        let text = next.write();
        let message =
            if Book::parse(&text) == next && equipment::persist(FILE, text.trim_end()).is_ok() {
                self.geometry = next;
                if forget {
                    "記憶した配置を削除しました"
                } else {
                    "このアプリの位置とサイズを記憶しました"
                }
            } else {
                "配置を保存できませんでした"
            };
        self.local_notice("ウィンドウ", message);
    }
    pub(crate) fn restore_geometry(&mut self, surface: &WlSurface) {
        if self.areas.is_empty() {
            return;
        }
        let Some(i) = self
            .views
            .iter()
            .position(|v| !v.placement_checked && v.surface == *surface)
        else {
            return;
        };
        let v = &mut self.views[i];
        if v.window.bbox().is_empty() || v.rect().is_empty() {
            return;
        }
        v.placement_checked = true;
        // A cascaded client-decorated window can start below a small output.
        // Keep the input boundary intact. Fit only newly mapped main windows
        // on a single, controlled desktop, before any saved placement wins.
        #[cfg(feature = "remote-preview")]
        if self
            .cast
            .desktop
            .is_some_and(|area| self.areas.as_slice() == [area] && !area.contains_rect(v.rect()))
            && !v.decorated()
            && !v.fullscreen()
            && v.saved.is_none()
            && v.window.toplevel().is_some_and(|t| t.parent().is_none())
        {
            let available =
                window_state::work_area(&self.areas, 0, false, self.reservations(&self.areas));
            self.views[i].fit_initial(available);
        }
        let v = &self.views[i];
        if self.geometry.0.is_empty() {
            return;
        }
        let Some(id) = v.placement_id() else { return };
        let Some(r) = self.geometry.0.get(&id) else {
            return;
        };
        let n = self
            .layout
            .iter()
            .position(|(name, _)| name == &r.output)
            .unwrap_or(0);
        let mut rect = r.rect;
        rect.loc += self.areas[n].loc;
        let available = window_state::work_area(
            &self.areas,
            n,
            self.views[i].decorated(),
            self.reservations(&self.areas),
        );
        let v = &mut self.views[i];
        let target = window_state::fit_normal(rect, available, v.limits());
        if v.saved.is_some() {
            v.saved = Some(target);
        } else if v.fullscreen() {
            v.before_fullscreen = Some(target);
        } else if v.rect() != target {
            v.apply_geometry(target, false);
        }
        self.resume_window(i, &id, target);
    }
}

#[test]
fn records_ignore_invalid_entries_and_keep_relative_coordinates() {
    let data="app.id\tDP-1\t-5\t17\t1010\t610\ninvalid\nx\tDP-1\t0\t0\t0\t31\ny\tDP-1\t2147483647\t0\t100\t100\n";
    let b = Book::parse(data);
    assert_eq!(b.0.len(), 1);
    assert_eq!(b.0["app.id"].rect.loc, (-5, 17).into());
    assert_eq!(Book::parse(&b.write()), b);
    assert!(!identifier("foo\nbar"));
}
