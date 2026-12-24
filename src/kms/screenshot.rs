//! A local, single-output snapshot on Print Screen. No portal or stream.
use super::*;
use gio::glib;
use smithay::backend::{
    allocator::Fourcc,
    renderer::{ExportMem, Texture},
};
use std::sync::Arc;

#[derive(Default)]
pub struct Screenshot {
    output: Option<String>,
    publish: Option<Box<dyn FnOnce(Vec<u8>) + Send>>,
    writing: std::sync::Weak<()>,
}

impl Screenshot {
    pub fn request(&mut self, name: String, clipboard: &mut clipboard::State) {
        if self.writing.upgrade().is_none() {
            self.output = Some(name);
            self.publish = Some(Box::new(clipboard.png()));
        }
    }
    pub fn cancel(&mut self) {
        self.output = None;
        self.publish = None;
    }
    pub(super) fn selected(&self, name: &str) -> bool {
        self.output.as_deref() == Some(name)
    }
    pub(super) fn capture(&mut self, target: &mut Target, gpu: Option<&mut Gpu>) -> Result<()> {
        let publish = self.publish.take().ok_or("missing screenshot request")?;
        self.cancel();
        let (w, h, rgba) = match target {
            Target::Cpu(image) => {
                let (w, h) = (image.width(), image.height());
                // SAFETY: the Pixman target owns all rows and painting has finished.
                let src = unsafe {
                    std::slice::from_raw_parts(image.data().cast::<u8>(), image.stride() * h)
                };
                let mut data = Vec::with_capacity(w * h * 4);
                for row in src.chunks_exact(image.stride()) {
                    for p in row[..w * 4].chunks_exact(4) {
                        data.extend_from_slice(&[p[2], p[1], p[0], 255]);
                    }
                }
                (w as i32, h as i32, data)
            }
            Target::Gpu { dma, .. } => {
                let renderer = &mut gpu.ok_or("GPU unavailable")?.renderer;
                let fb = renderer.bind(dma)?;
                let size = fb.size();
                let pixels = renderer.copy_framebuffer(
                    &fb,
                    smithay::utils::Rectangle::from_size(size),
                    Fourcc::Abgr8888,
                )?;
                drop(fb);
                (size.w, size.h, renderer.map_texture(&pixels)?.to_vec())
            }
        };
        let guard = Arc::new(());
        self.writing = Arc::downgrade(&guard);
        std::thread::Builder::new()
            .name("screenshot".into())
            .spawn(move || {
                let _guard = guard;
                let dir = glib::user_special_dir(glib::UserDirectory::Pictures)
                    .unwrap_or_else(|| glib::home_dir().join("Pictures"))
                    .join("Screenshots");
                let bytes = match encode(w, h, rgba) {
                    Ok(bytes) => bytes,
                    Err(e) => {
                        eprintln!("screenshot: {e}");
                        return;
                    }
                };
                let saved = save(&dir, &bytes);
                publish(bytes);
                match saved {
                    Ok(()) => {
                        session::record("screenshot=saved");
                        println!("screenshot=saved");
                    }
                    Err(e) => {
                        session::record("screenshot=failed");
                        eprintln!("screenshot: {e}");
                    }
                }
            })?;
        Ok(())
    }
}

fn encode(w: i32, h: i32, rgba: Vec<u8>) -> Result<Vec<u8>> {
    let mut pixels = rgba;
    for p in pixels.chunks_exact_mut(4) {
        let rgb = u32::from_be_bytes([0, p[0], p[1], p[2]]);
        p.copy_from_slice(&rgb.to_ne_bytes());
    }
    let image = cairo::ImageSurface::create_for_data(pixels, cairo::Format::Rgb24, w, h, w * 4)?;
    let mut bytes = Vec::new();
    image.write_to_png(&mut bytes)?;
    Ok(bytes)
}
fn save(dir: &std::path::Path, bytes: &[u8]) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let stamp = glib::DateTime::now_local()?.format("%Y-%m-%d_%H-%M-%S")?;
    let mut file = tempfile::Builder::new()
        .prefix(&format!("LaterStep-{stamp}-"))
        .suffix(".png")
        .tempfile_in(dir)?;
    std::io::Write::write_all(&mut file, bytes)?;
    file.keep()?;
    Ok(())
}

#[test]
fn private_png() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let data = vec![255, 0, 0, 255, 0, 0, 255, 255];
    save(dir.path(), &encode(1, 2, data).unwrap()).unwrap();
    let path = std::fs::read_dir(dir.path())
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_eq!(path.metadata().unwrap().permissions().mode() & 0o077, 0);
    let mut pix =
        cairo::ImageSurface::create_from_png(&mut std::fs::File::open(path).unwrap()).unwrap();
    assert_eq!((pix.width(), pix.height()), (1, 2));
    let bytes = pix.data().unwrap();
    for (p, expected) in bytes.chunks_exact(4).zip([0xff0000, 0x0000ff]) {
        assert_eq!(
            u32::from_ne_bytes(p.try_into().unwrap()) & 0xffffff,
            expected
        );
    }
}
