//! Offscreen compositor benchmark. Never acquire a seat or change a display mode.
use super::*;
use smithay::{
    backend::renderer::element::memory::MemoryRenderBuffer,
    reexports::rustix::time::{clock_gettime, ClockId},
};
use std::{
    fs,
    time::{Duration, Instant},
};
const W: i32 = 1920;
const H: i32 = 1080;
const N: usize = 300;
fn cpu_us() -> i64 {
    let t = clock_gettime(ClockId::ProcessCPUTime);
    t.tv_sec * 1_000_000 + t.tv_nsec / 1000
}
fn pss() -> Result<u64> {
    let text = fs::read_to_string("/proc/self/smaps_rollup")?;
    Ok(text
        .lines()
        .find_map(|s| s.strip_prefix("Pss:"))
        .and_then(|s| s.split_whitespace().next())
        .ok_or("missing PSS")?
        .parse()?)
}
fn resources() {
    let mut seen = std::collections::HashSet::new();
    for entry in fs::read_dir("/proc/self/fdinfo")
        .into_iter()
        .flatten()
        .flatten()
    {
        let Ok(info) = fs::read_to_string(entry.path()) else {
            continue;
        };
        if let Some(id) = info.lines().find(|l| l.starts_with("drm-client-id:")) {
            if seen.insert(id.to_owned()) {
                for line in info.lines().filter(|l| {
                    l.starts_with("drm-memory-")
                        || l.starts_with("drm-engine-gfx:")
                        || l.starts_with("drm-resident-")
                }) {
                    println!("{line}");
                }
            }
        }
    }
}
pub fn run(app: &mut App) -> Result<()> {
    let policy = std::env::var("LATERSTEP_RENDERER")?;
    let start = Instant::now();
    let mut cpu = PixmanRenderer::new()?;
    let mut gpu = match policy.as_str() {
        "pixman" => None,
        "gpu" => {
            let node = std::env::var("LATERSTEP_RENDER_NODE")
                .unwrap_or_else(|_| "/dev/dri/renderD128".into());
            let number = node
                .strip_prefix("/dev/dri/renderD")
                .ok_or("Expected a DRM render node")?;
            number.parse::<u32>()?;
            let file = fs::OpenOptions::new().read(true).write(true).open(node)?;
            Some(Gpu::new(file.as_fd())?)
        }
        _ => return Err("Set LATERSTEP_RENDERER to gpu or pixman".into()),
    };
    // Only allocate a private dumb buffer. No modeset, framebuffer registration, or master ioctl.
    let mut copy = if policy == "pixman" {
        if let Ok(path) = std::env::var("LATERSTEP_BENCH_CARD") {
            path.strip_prefix("/dev/dri/card")
                .ok_or("Expected a DRM card node")?
                .parse::<u32>()?;
            let card = Card(
                fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .open(path)?
                    .into(),
            );
            let buffer = card.create_dumb_buffer((W as u32, H as u32), DrmFourcc::Xrgb8888, 32)?;
            Some((card, buffer))
        } else {
            None
        }
    } else {
        None
    };
    let mut target = if let Some(g) = gpu.as_mut() {
        g.target(W as u32, H as u32)?
    } else {
        Target::Cpu(cpu.create_buffer(DrmFourcc::Xrgb8888, (W, H).into())?)
    };
    app.layout_outputs(vec![(
        "Bench".into(),
        1.,
        Area::new((0, 0).into(), (W, H).into()),
    )]);
    if std::env::var_os("LATERSTEP_BENCH_MENU").is_some() {
        app.shell.menu = Some((500, 260).into());
    }
    let mut tracker = OutputDamageTracker::new((W, H), 1., Transform::Normal);
    let marker = SolidColorBuffer::new((9, 9), [1., 0.65, 0.1, 1.]);
    let mut pixels = vec![0; 1024 * 640 * 4];
    for (i, p) in pixels.chunks_exact_mut(4).enumerate() {
        p.copy_from_slice(&[(i % 256) as u8, (i / 1024 % 256) as u8, 150, 255]);
    }
    let buffer = MemoryRenderBuffer::from_slice(
        &pixels,
        DrmFourcc::Argb8888,
        (1024, 640),
        1,
        Transform::Normal,
        None,
    );
    drop(pixels);
    println!("dumb_copy={}", copy.is_some());
    let mut draw = |phase: &str, i: usize| -> Result<()> {
        let step = (i as i32 % 120 - 60).abs();
        let (pos, size) = match phase {
            "move" => (
                (120. + step as f64 * 10., 80. + step as f64 * 4.),
                (1024, 640),
            ),
            "resize" | "closed" => ((150., 100.), (800 + step * 8, 500 + step * 5)),
            _ => ((150., 100.), (1024, 640)),
        };
        if phase == "closed" {
            if app.backdrop.is_some() != appearance::get().blur {
                return Err("unexpected menu backdrop state".into());
            }
            app.shell.menu = None;
        }
        let scene = Scene {
            age: 1,
            app,
            offset: (0, 0).into(),
            scale: 1.,
            marker: render::Marker::Benchmark(&marker),
            cursor: (100., 51.).into(),
            sample: Some(render::Sample {
                buffer: &buffer,
                pos,
                size,
                source: (1024., 640.),
            }),
        };
        let damage = target.draw(&mut cpu, gpu.as_mut(), &mut tracker, scene)?;
        if let (Some((card, buffer)), Target::Cpu(image)) = (&mut copy, &target) {
            copy_damage(card, buffer, image, &damage)?;
        }
        if damage.is_empty() {
            return Err("benchmark frame was not drawn".into());
        }
        Ok(())
    };
    draw("init", 0)?;
    println!(
        "renderer={policy} size={W}x{H} init_us={} pss_kib={}",
        start.elapsed().as_micros(),
        pss()?
    );
    let idle = cpu_us();
    std::thread::sleep(Duration::from_secs(1));
    println!("idle_cpu_us={}", cpu_us() - idle);
    for phase in ["move", "resize"] {
        for i in 0..60 {
            draw(phase, i)?;
        }
        resources();
        let mut elapsed = Vec::with_capacity(N);
        let c = cpu_us();
        let wall = Instant::now();
        for i in 60..N + 60 {
            let t = Instant::now();
            draw(phase, i)?;
            elapsed.push(t.elapsed().as_nanos());
        }
        let wall_us = wall.elapsed().as_micros();
        let cpu = cpu_us() - c;
        elapsed.sort_unstable();
        println!(
            "phase={phase} n={N} wall_us={wall_us} cpu_us={cpu} p50_ns={} p95_ns={} pss_kib={}",
            elapsed[N / 2],
            elapsed[N * 95 / 100 - 1],
            pss()?
        );
        resources();
    }
    if std::env::var_os("LATERSTEP_BENCH_MENU").is_some() {
        draw("closed", N + 59)?;
        if app.backdrop.is_some() {
            return Err("menu backdrop retained after close".into());
        }
    }
    // Check orientation and color in the actual scanout storage after the timed runs.
    let verify = |bytes: &[u8], stride: usize| {
        let at = 53 * stride + 102 * 4;
        let rgb = &bytes[at..at + 3];
        println!("marker_bgr={rgb:?}");
        let inside = 240 * stride + 300 * 4;
        let sample = &bytes[inside..inside + 3];
        println!("sample_bgr={sample:?}");
        rgb[0] < 35
            && rgb[1] > 150
            && rgb[1] < 180
            && rgb[2] > 245
            && sample[2].abs_diff(150) <= 1
            && sample[0].abs_diff(121) <= 1
            && sample[1].abs_diff(113) <= 1
    };
    let valid = match target {
        Target::Gpu { bo, .. } => bo.map(0, 0, W as u32, H as u32, |m| {
            verify(m.buffer(), m.stride() as usize)
        })?,
        Target::Cpu(image) => {
            // SAFETY: the owned, initialized image is unbound for the entire read.
            let bytes = unsafe {
                std::slice::from_raw_parts(
                    image.data().cast::<u8>(),
                    image.stride() * image.height(),
                )
            };
            verify(bytes, image.stride())
        }
    };
    if let Some((card, mut buffer)) = copy {
        let pitch = buffer.pitch() as usize;
        if !verify(&card.map_dumb_buffer(&mut buffer)?, pitch) {
            return Err("incorrect dumb buffer".into());
        }
        card.destroy_dumb_buffer(buffer)?;
    }
    if !valid {
        return Err("unexpected rendered pixel".into());
    }
    Ok(())
}
