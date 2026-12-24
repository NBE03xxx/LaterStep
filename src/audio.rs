//! Monitor PipeWire changes without polling, retaining no client metadata.
use super::*;
use smithay::reexports::calloop::{channel, LoopHandle};
use std::{
    io::{BufRead, BufReader},
    process::{Command, Stdio},
    time::Duration,
};

#[derive(Default)]
struct Batch(bool);

impl Batch {
    // pw-dump -m emits a top-level array per batch. Only use it as an
    // invalidation signal: wpctl resolves the default sink and volume curve.
    fn changed(&mut self, line: &str) -> bool {
        if line == "]" {
            return std::mem::take(&mut self.0);
        }
        let key = line.trim_start();
        self.0 |= key.starts_with("\"channelVolumes\":")
            || key.starts_with("\"mute\":")
            || key.starts_with("\"volume\":")
            || key.contains("\"key\": \"default.audio.sink\"")
            || key.contains("\"media.class\": \"Audio/Sink\"");
        false
    }
}

pub(super) fn watch(handle: LoopHandle<'static, App>) -> outputs::Result<()> {
    if !std::path::Path::new("/usr/bin/wpctl").is_file()
        || !std::path::Path::new("/usr/bin/pw-dump").is_file()
    {
        return Ok(());
    }
    let (tx, rx) = channel::channel();
    handle.insert_source(rx, |event, _, app| {
        if let channel::Event::Msg(value) = event {
            app.update_sound(value);
        }
    })?;
    std::thread::Builder::new()
        .name("audio-status".into())
        .spawn(move || {
            let mut delay = 1;
            loop {
                // Ensure the monitor dies with the desktop even on abrupt exit.
                let child = Command::new("setpriv")
                    .args([
                        "--pdeathsig",
                        "TERM",
                        "stdbuf",
                        "-oL",
                        "pw-dump",
                        "-m",
                        "-N",
                    ])
                    .stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn();
                let _ = tx.send(devices::read_volume());
                let Ok(mut child) = child else { break };
                let mut batch = Batch::default();
                let mut line = String::new();
                let mut reader = BufReader::new(child.stdout.take().unwrap());
                while let Ok(n) = reader.read_line(&mut line) {
                    if n == 0 {
                        break;
                    }
                    delay = 1;
                    if batch.changed(line.trim_end()) && tx.send(devices::read_volume()).is_err() {
                        break;
                    }
                    line.clear();
                }
                let _ = child.kill();
                let _ = child.wait();
                if tx.send(None).is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_secs(delay));
                delay = (delay * 2).min(30);
            }
        })?;
    Ok(())
}

#[test]
fn audio_batch() {
    let mut batch = Batch::default();
    for line in [
        "[",
        "  \"mute\": true,",
        "  \"channelVolumes\": [0.4]",
        "    ]",
    ] {
        assert!(!batch.changed(line));
    }
    assert!(batch.changed("]"));
    assert!(!batch.changed("  \"application.name\": \"wpctl\""));
    assert!(!batch.changed("]"));
    assert!(!batch.changed(r#"{ "subject": 0, "key": "default.audio.sink" }"#));
    assert!(batch.changed("]"));
}
