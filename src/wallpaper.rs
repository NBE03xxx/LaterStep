//! One background job at a time. Solid colours use the renderer clear operation.
use super::*;
use design::Wall;
use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            element::memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
            ImportAll, ImportMem,
        },
    },
    reexports::calloop::{channel, LoopHandle},
};

fn rgb(v: u32) -> (f64, f64, f64) {
    let c = |shift: u32| ((v >> shift) & 255) as f64 / 255.;
    (c(16), c(8), c(0))
}
impl App {
    pub fn desktop_color(&self) -> Color32F {
        let d = &self.preferences.design;
        let wall = d.wall(self.workspace);
        if self.lock.active {
            let (r, g, b) = rgb(d.lock_wall.first);
            return Color32F::new(r as f32, g as f32, b as f32, 1.);
        }
        if wall.mode == "auto" {
            if d.style.dark {
                Color32F::new(0.09, 0.14, 0.19, 1.)
            } else {
                Color32F::new(0.74, 0.81, 0.84, 1.)
            }
        } else {
            let (r, g, b) = rgb(wall.first);
            Color32F::new(r as f32, g as f32, b as f32, 1.)
        }
    }
}

pub fn info(path: &str) -> Option<(i32, i32)> {
    if !std::path::Path::new(path).is_file() {
        return None;
    }
    let (format, w, h) = gdk_pixbuf::Pixbuf::file_info(path)?;
    (matches!(format.name()?.as_str(), "png" | "jpeg")
        && w > 0
        && h > 0
        && i64::from(w) * i64::from(h) <= 64_000_000)
        .then_some((w, h))
}

fn render(wall: &Wall, size: Dimensions) -> Option<cairo::ImageSurface> {
    let original = if wall.image() {
        Some(info(&wall.path)?)
    } else {
        None
    };
    compose(wall, size, original, |w, h| {
        let pix = gdk_pixbuf::Pixbuf::from_file_at_scale(&wall.path, w, h, false).ok()?;
        apps::surface(&pix)
    })
}
fn compose(
    wall: &Wall,
    (w, h): Dimensions,
    original: Option<Dimensions>,
    decode: impl FnOnce(i32, i32) -> Option<cairo::ImageSurface>,
) -> Option<cairo::ImageSurface> {
    if w <= 0 || h <= 0 || i64::from(w) * i64::from(h) > 36_000_000 {
        return None;
    }
    let image = cairo::ImageSurface::create(cairo::Format::ARgb32, w, h).ok()?;
    let cr = cairo::Context::new(&image).ok()?;
    let (w, h) = (w as f64, h as f64);
    let (r, g, b) = rgb(wall.first);
    if wall.image() {
        cr.set_source_rgb(r, g, b);
        cr.paint().ok()?;
        let (iw, ih) = original?;
        let (iw, ih) = (iw as f64, ih as f64);
        let (sx, sy) = (w / iw, h / ih);
        let (dw, dh) = match wall.mode.as_str() {
            "stretch" => (w, h),
            "fit" => (iw * sx.min(sy), ih * sx.min(sy)),
            "fill" => (iw * sx.max(sy), ih * sx.max(sy)),
            _ => (iw, ih),
        };
        // Bound decoding even for very wide images cropped to a portrait screen.
        let factor = (dw / iw)
            .max(dh / ih)
            .min(1.)
            .min((16_000_000. / (iw * ih)).sqrt());
        let src = decode((iw * factor).ceil() as i32, (ih * factor).ceil() as i32)?;
        let tile = wall.mode == "tile";
        if !tile {
            cr.translate(((w - dw) / 2.).floor(), ((h - dh) / 2.).floor());
            cr.rectangle(0., 0., dw, dh);
            cr.clip();
        }
        cr.scale(dw / src.width() as f64, dh / src.height() as f64);
        cr.set_source_surface(&src, 0., 0.).ok()?;
        cr.source().set_extend(if tile {
            cairo::Extend::Repeat
        } else {
            cairo::Extend::Pad
        });
    } else {
        let grad = cairo::LinearGradient::new(
            0.,
            0.,
            if wall.mode == "vertical" { 0. } else { w },
            if wall.mode == "horizontal" { 0. } else { h },
        );
        grad.add_color_stop_rgb(0., r, g, b);
        let (r, g, b) = rgb(wall.last);
        grad.add_color_stop_rgb(1., r, g, b);
        cr.set_source(&grad).ok()?;
    }
    cr.paint().ok()?;
    Some(image)
}

type Dimensions = (i32, i32);
struct Reply(Wall, Dimensions, Option<MemoryRenderBuffer>);
pub struct Cache {
    tx: channel::Sender<Reply>,
    busy: bool,
    current: Option<Wall>,
    buffers: std::collections::HashMap<Dimensions, Option<MemoryRenderBuffer>>,
}
impl Cache {
    // Re-open the image at a lock boundary even if the same path is used
    // for the wallpaper and has since been replaced or removed.
    pub fn invalidate(&mut self) {
        self.current = None;
        self.buffers.clear();
    }

    pub fn new(handle: LoopHandle<'static, App>) -> outputs::Result<Self> {
        let (tx, rx) = channel::channel();
        handle.insert_source(rx, |event, _, app| {
            if let channel::Event::Msg(Reply(wall, size, data)) = event {
                let cache = &mut app.preferences.background;
                cache.busy = false;
                if cache.current.as_ref() == Some(&wall) {
                    if data.is_some()
                        && (cfg!(feature = "smoke-test")
                            || std::env::var_os("LATERSTEP_STATS").is_some())
                    {
                        println!("background-ready {}", wall.mode);
                    }
                    cache.buffers.insert(size, data);
                }
                app.dirty = true;
            }
        })?;
        Ok(Self {
            tx,
            busy: false,
            current: None,
            buffers: Default::default(),
        })
    }
    pub fn append<R: ImportAll + ImportMem>(
        &mut self,
        wall: &Wall,
        renderer: &mut R,
        area: outputs::Area,
        scale: f64,
        scene: &mut Vec<scene::Element<R>>,
    ) where
        R::TextureId: Send + Clone + 'static,
    {
        if self.current.as_ref() != Some(wall) {
            self.current = Some(wall.clone());
            self.buffers.clear();
        }
        if matches!(wall.mode.as_str(), "auto" | "solid") {
            return;
        }
        let physical = area.size.to_physical_precise_round(scale);
        let size = (physical.w, physical.h);
        if let Some(buffer) = self.buffers.get(&size) {
            if let Some(buffer) = buffer {
                if let Ok(el) = MemoryRenderBufferRenderElement::from_buffer(
                    renderer,
                    (0., 0.),
                    buffer,
                    None,
                    None,
                    Some(area.size),
                    Kind::Unspecified,
                ) {
                    scene.push(el.into());
                }
            }
        } else if !self.busy {
            let tx = self.tx.clone();
            let wall = wall.clone();
            self.busy = std::thread::Builder::new()
                .name("wallpaper".into())
                .spawn(move || {
                    let buffer = render(&wall, size).and_then(|mut image| {
                        let pixels = image.data().ok()?;
                        Some(MemoryRenderBuffer::from_slice(
                            &pixels,
                            Fourcc::Argb8888,
                            size,
                            1,
                            Transform::Normal,
                            Some(vec![smithay::utils::Rectangle::from_size(size.into())]),
                        ))
                    });

                    let _ = tx.send(Reply(wall, size, buffer));
                })
                .is_ok();
        }
    }
    pub fn retain_outputs(&mut self, areas: &[outputs::Area], layout: &[(String, f64)]) {
        self.buffers.retain(|&size, _| {
            areas.iter().zip(layout).any(|(area, (_, scale))| {
                let p = area.size.to_physical_precise_round(*scale);
                size == (p.w, p.h)
            })
        });
    }
}

#[test]
fn wallpaper_geometry_and_missing_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("壁紙 | test.png");
    let pix = gdk_pixbuf::Pixbuf::new(gdk_pixbuf::Colorspace::Rgb, false, 8, 4, 2).unwrap();
    pix.fill(0xff0000ff);

    let mut wall = Wall {
        mode: "fit".into(),
        first: 0x0000ff,
        last: 0xff0000,
        path: path.to_str().unwrap().into(),
    };
    let pixel = |s: &mut cairo::ImageSurface, x: usize, y: usize| {
        let i = 4 * (x + 8 * y);
        u32::from_ne_bytes(s.data().unwrap()[i..i + 4].try_into().unwrap()) & 0xffffff
    };
    for mode in ["fit", "fill", "stretch", "center", "tile"] {
        wall.mode = mode.into();
        let mut s = compose(&wall, (8, 8), Some((4, 2)), |_, _| apps::surface(&pix)).unwrap();
        assert_eq!(pixel(&mut s, 4, 4), 0xff0000);
        assert_eq!(
            pixel(&mut s, 0, 0),
            if matches!(mode, "center" | "fit") {
                255
            } else {
                0xff0000
            }
        );
        assert_eq!(
            pixel(&mut s, 0, 3),
            if mode == "center" { 255 } else { 0xff0000 }
        );
    }
    drop(dir);
    assert!(render(&wall, (8, 8)).is_none());
    for mode in ["vertical", "horizontal", "diagonal"] {
        wall.mode = mode.into();
        let mut s = render(&wall, (8, 8)).unwrap();
        assert!(pixel(&mut s, 0, 0) < pixel(&mut s, 7, 7));
        assert_eq!(
            pixel(&mut s, 0, 0) == pixel(&mut s, 7, 0),
            mode == "vertical"
        );
    }
}
