//! Desktop entries and icon decoding share one worker. Only the event-loop
//! thread touches the shell and its rendered tile buffers.
use crate::{apps, outputs::Result, App};
use cairo::{ImageSurface, ImageSurfaceDataOwned};
use gio::glib;
use smithay::reexports::calloop::{channel, LoopHandle};
use std::{
    collections::{HashSet, VecDeque},
    sync::mpsc,
};

const LIMIT: usize = 128;
const BYTES: usize = 4 * 1024 * 1024;
type Key = (String, i32);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reload {
    Open,
    Changed,
    Manual,
}

enum Request {
    Catalog(Reload),
    Icon(Key),
}
enum Reply {
    Catalog(Vec<apps::Entry>, Reload),
    Icon(Key, Option<ImageSurfaceDataOwned>),
}

#[derive(Default)]
pub struct Store {
    worker: Option<Worker>,
    manual: bool,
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

// The same thread decodes icons and dispatches GIO notifications. Wake the
// context on requests and disconnect so an idle desktop never needs polling.
struct Worker {
    tx: Option<mpsc::Sender<Request>>,
    context: glib::MainContext,
}

impl Worker {
    fn send(&self, request: Request) -> bool {
        let sent = self.tx.as_ref().is_some_and(|tx| tx.send(request).is_ok());
        self.context.wakeup();
        sent
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.tx.take();
        self.context.wakeup();
    }
}

fn serve(
    context: &glib::MainContext,
    requests: mpsc::Receiver<Request>,
    results: channel::Sender<Reply>,
) {
    let monitor = gio::AppInfoMonitor::get();
    let queued = std::rc::Rc::new(std::cell::Cell::new(false));
    let changes = results.clone();
    monitor.connect_changed(move |_| {
        if queued.replace(true) {
            return;
        }
        let queued = queued.clone();
        let changes = changes.clone();
        glib::MainContext::ref_thread_default().spawn_local(async move {
            glib::timeout_future(std::time::Duration::from_millis(200)).await;
            queued.set(false);
            // Enumerating again also arms GIO for the next change.
            let _ = changes.send(Reply::Catalog(apps::entries(), Reload::Changed));
        });
    });
    loop {
        context.iteration(false);
        let request = match requests.try_recv() {
            Ok(request) => request,
            Err(mpsc::TryRecvError::Empty) => {
                context.iteration(true);
                continue;
            }
            Err(mpsc::TryRecvError::Disconnected) => break,
        };
        let reply = match request {
            Request::Catalog(kind) => Reply::Catalog(apps::entries(), kind),
            Request::Icon(key) => {
                let image = apps::icon(&key.0, key.1).and_then(|s| s.take_data().ok());
                Reply::Icon(key, image)
            }
        };
        if results.send(reply).is_err() {
            break;
        }
    }
}

impl Store {
    pub fn start(&mut self, handle: LoopHandle<'static, App>) -> Result<()> {
        let (tx, requests) = mpsc::channel();
        let (results, rx) = channel::channel();
        handle.insert_source(rx, |event, _, app| match event {
            channel::Event::Msg(Reply::Catalog(entries, kind)) => {
                app.dirty |= app.shell.receive_catalog(entries, kind);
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
        let context = glib::MainContext::new();
        let ctx = context.clone();
        std::thread::Builder::new()
            .name("desktop-icons".into())
            .spawn(move || {
                ctx.with_thread_default(|| serve(&ctx, requests, results))
                    .expect("private icon context");
            })?;
        self.worker = Some(Worker {
            tx: Some(tx),
            context,
        });
        self.refresh();
        Ok(())
    }

    pub fn refresh(&mut self) {
        if !self.refreshing {
            self.refreshing = self
                .worker
                .as_ref()
                .is_some_and(|tx| tx.send(Request::Catalog(Reload::Open)));
        }
    }

    pub fn reload(&mut self) {
        if !self.manual {
            self.manual = self
                .worker
                .as_ref()
                .is_some_and(|tx| tx.send(Request::Catalog(Reload::Manual)));
        }
    }

    pub fn received(&mut self, kind: Reload) {
        if kind == Reload::Open {
            self.refreshing = false;
            return;
        }
        if kind == Reload::Manual {
            self.manual = false;
        }
        // Results arrive in worker order, including cached misses.
        self.ready.clear();
        self.bytes = 0;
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
            if tx.send(Request::Icon(key.clone())) {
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
            worker: Some(Worker {
                tx: Some(tx),
                context: glib::MainContext::new(),
            }),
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
            worker: Some(Worker {
                tx: Some(tx),
                context: glib::MainContext::new(),
            }),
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
    fn registration_changes_drop_cached_icons_and_misses() {
        let mut store = Store::default();
        store.insert(("missing".into(), 32), None);
        store.insert(
            ("found".into(), 32),
            Some(ImageSurface::create(cairo::Format::ARgb32, 32, 32).unwrap()),
        );
        store.received(Reload::Open);
        assert_eq!(store.ready.len(), 2);
        store.received(Reload::Changed);
        assert!(store.ready.is_empty());
        assert_eq!(store.bytes, 0);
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
