//! Desktop entries and icon decoding share one worker. Only the event-loop
//! thread touches the shell and its rendered tile buffers.
use crate::{apps, outputs::Result, App};
use cairo::{ImageSurface, ImageSurfaceDataOwned};
use smithay::reexports::calloop::{channel, LoopHandle};
use std::{
    collections::{HashSet, VecDeque},
    sync::mpsc,
};

const LIMIT: usize = 128;
const BYTES: usize = 4 * 1024 * 1024;
type Key = (String, i32);

enum Request {
    Catalog,
    Icon(Key),
}
enum Reply {
    Catalog(Vec<apps::Entry>),
    Icon(Key, Option<ImageSurfaceDataOwned>),
}

#[derive(Default)]
pub struct Store {
    worker: Option<mpsc::Sender<Request>>,
    refreshing: bool,
    pending: HashSet<Key>,
    // Rapid paging can saturate the worker. Retain the most recent requests
    // so the currently visible page does not stay on placeholders.
    postponed: VecDeque<Key>,
    // Most recently used at the back. Missing icons also occupy a slot.
    ready: VecDeque<(Key, Option<ImageSurface>)>,
    bytes: usize,
}

fn bytes(image: &Option<ImageSurface>) -> usize {
    image
        .as_ref()
        .map_or(0, |s| s.stride() as usize * s.height() as usize)
}

impl Store {
    pub fn start(&mut self, handle: LoopHandle<'static, App>) -> Result<()> {
        let (tx, requests) = mpsc::channel();
        let (results, rx) = channel::channel();
        handle.insert_source(rx, |event, _, app| match event {
            channel::Event::Msg(Reply::Catalog(entries)) => {
                app.shell.icons.refreshing = false;
                app.dirty |= app.shell.catalog(entries);
            }
            channel::Event::Msg(Reply::Icon(key, image)) => {
                let available = image.is_some();
                app.shell.icons.completed(&key);
                if available {
                    app.dirty |= app.shell.invalidate_icon(&key.0, key.1);
                }
                app.shell
                    .icons
                    .insert(key, image.map(|data| data.into_inner()));
            }
            channel::Event::Closed => eprintln!("Icon worker stopped"),
        })?;
        std::thread::Builder::new()
            .name("desktop-icons".into())
            .spawn(move || {
                for request in requests {
                    let reply = match request {
                        Request::Catalog => Reply::Catalog(apps::entries()),
                        Request::Icon(key) => {
                            let image = apps::icon(&key.0, key.1).and_then(|s| s.take_data().ok());
                            Reply::Icon(key, image)
                        }
                    };
                    if results.send(reply).is_err() {
                        break;
                    }
                }
            })?;
        self.worker = Some(tx);
        self.refresh();
        Ok(())
    }

    pub fn refresh(&mut self) {
        if !self.refreshing {
            self.refreshing = self
                .worker
                .as_ref()
                .is_some_and(|tx| tx.send(Request::Catalog).is_ok());
        }
    }

    pub(crate) fn insert(&mut self, key: Key, icon: Option<ImageSurface>) {
        self.bytes += bytes(&icon);
        self.ready.push_back((key, icon));
        while self.ready.len() > LIMIT || self.bytes > BYTES {
            let (_, old) = self.ready.pop_front().unwrap();
            self.bytes -= bytes(&old);
        }
    }

    fn completed(&mut self, key: &Key) {
        self.pending.remove(key);
        if let Some(next) = self.postponed.pop_back() {
            self.request(next);
        }
    }

    fn request(&mut self, key: Key) {
        if self.pending.contains(&key) {
            return;
        }
        if self.pending.len() == LIMIT {
            self.postponed.retain(|item| item != &key);
            if self.postponed.len() == LIMIT {
                self.postponed.pop_front();
            }
            self.postponed.push_back(key);
        } else if let Some(tx) = &self.worker {
            if tx.send(Request::Icon(key.clone())).is_ok() {
                self.pending.insert(key);
            }
        }
    }

    pub fn get(&mut self, id: &str, size: i32) -> Option<ImageSurface> {
        if let Some(i) = self
            .ready
            .iter()
            .position(|((name, px), _)| name == id && *px == size)
        {
            let item = self.ready.remove(i).unwrap();
            let image = item.1.clone();
            self.ready.push_back(item);
            return image;
        }
        self.request((id.to_owned(), size));
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deduplicate_and_cache_misses() {
        let (tx, rx) = mpsc::channel();
        let mut store = Store {
            worker: Some(tx),
            ..Default::default()
        };
        for size in [22, 22, 42, 44, 42] {
            store.get("app", size);
        }
        assert_eq!(rx.try_iter().count(), 3);
        let key = ("app".to_owned(), 22);
        store.pending.remove(&key);
        store.insert(key, None);
        store.get("app", 22);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn retry_latest_page_after_burst() {
        let (tx, rx) = mpsc::channel();
        let mut store = Store {
            worker: Some(tx),
            ..Default::default()
        };
        for n in 0..LIMIT * 3 {
            store.get(&n.to_string(), 22);
        }
        assert_eq!(rx.try_iter().count(), LIMIT);
        assert_eq!(store.postponed.len(), LIMIT);
        store.completed(&("0".into(), 22));
        assert!(matches!(rx.try_recv(),Ok(Request::Icon((id,22))) if id==(LIMIT*3-1).to_string()));
    }

    #[test]
    fn bounded_lru() {
        let mut store = Store::default();
        for n in 0..LIMIT {
            store.insert((n.to_string(), 22), None);
        }
        store.get("0", 22);
        store.insert(("new".into(), 22), None);
        assert_eq!(store.ready.len(), LIMIT);
        let ((oldest, _), _) = store.ready.front().unwrap();
        assert_eq!(oldest, "2");
        for n in 0..LIMIT {
            let image = ImageSurface::create(cairo::Format::ARgb32, 126, 126).unwrap();
            store.insert((n.to_string(), 126), Some(image));
        }
        assert!(store.bytes <= BYTES);
        assert_eq!(store.ready.len(), BYTES / (126 * 126 * 4));
    }
}
