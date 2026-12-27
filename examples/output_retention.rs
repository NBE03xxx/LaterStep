// Exercise the output's surface tracking in isolation, without drawing buffers.
use smithay::{
    output::{Output, PhysicalProperties, Subpixel},
    reexports::wayland_server::{
        protocol::wl_surface::{Request, WlSurface},
        Client, Dispatch, Display, DisplayHandle, Resource,
    },
};
use std::{os::unix::net::UnixStream, sync::Arc};
struct Fixture;
impl Dispatch<WlSurface, ()> for Fixture {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlSurface,
        _: Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut smithay::reexports::wayland_server::DataInit<'_, Self>,
    ) {
        unreachable!()
    }
}
fn rss() -> u64 {
    let s = std::fs::read_to_string("/proc/self/smaps_rollup").unwrap();
    s.lines()
        .find(|s| s.starts_with("Rss:"))
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap()
}
fn main() {
    let clean = match std::env::args().nth(1).as_deref() {
        Some("baseline") => false,
        Some("cleanup") => true,
        _ => {
            eprintln!("usage: output_retention baseline|cleanup");
            std::process::exit(2)
        }
    };
    println!("batch rss_KiB");
    let mut display = Display::<Fixture>::new().unwrap();
    let mut dh = display.handle();
    let output = Output::new(
        "probe".into(),
        PhysicalProperties {
            size: (0, 0).into(),
            subpixel: Subpixel::Unknown,
            make: "test".into(),
            model: "test".into(),
        },
    );

    for batch in 1..=2879 {
        let (server, peer) = UnixStream::pair().unwrap();
        let client = dh.insert_client(server, Arc::new(())).unwrap();
        let mut group = Vec::new();
        // Mirror the final four batches of scripts/beta-load.sh mixed.
        let count = match batch {
            2876 => 10,
            2877 => 30,
            2878 => 60,
            _ => 100,
        };
        for _ in 0..count {
            let s = client
                .create_resource::<WlSurface, (), Fixture>(&dh, 1, ())
                .unwrap();
            output.enter(&s);
            group.push(s);
        }
        // No client protocol traffic. Disconnect one synthetic client per batch.
        drop(peer);
        display.dispatch_clients(&mut Fixture).unwrap();
        display.flush_clients().unwrap();
        assert!(group.iter().all(|s| !s.is_alive()));
        drop(group);
        if clean {
            output.cleanup();
        }
        if matches!(batch, 1 | 573 | 574 | 1146 | 1147 | 2293 | 2294 | 2879) {
            println!("{batch} {}", rss());
        }
    }
    drop(output);
    println!("drop {}", rss());
}
