//! Optional menu backdrop. Render only the covered rectangle, never the lock screen.
use super::*;
use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            element::{
                memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
                Element, Id, RenderElement,
            },
            utils::CommitCounter,
            ExportMem, Frame, ImportAll, ImportMem, Offscreen,
        },
    },
    utils::{Buffer, Physical, Rectangle},
};

pub trait Backdrop: ImportAll + ImportMem + ExportMem + Offscreen<Self::Canvas> {
    type Canvas;
}
impl Backdrop for GlesRenderer {
    type Canvas = smithay::backend::renderer::gles::GlesTexture;
}
#[cfg(feature = "kms")]
impl Backdrop for smithay::backend::renderer::pixman::PixmanRenderer {
    type Canvas = smithay::reexports::pixman::Image<'static, 'static>;
}
type Rect = Rectangle<i32, Physical>;
#[derive(PartialEq)]
struct Layer(
    Id,
    CommitCounter,
    Rect,
    Rectangle<f64, Buffer>,
    Transform,
    f32,
);
pub struct Cache {
    rect: Rect,
    layers: Vec<Layer>,
    buffer: MemoryRenderBuffer,
}

// Two separable sliding sums, with edge replication. Images are opaque RGBA.
fn blur(data: &[u8], w: usize, h: usize, r: usize) -> Vec<u8> {
    let mut tmp = vec![0; data.len()];
    let mut result = vec![0; data.len()];
    fn pass(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
        for y in 0..h {
            let mut sum = [0u32; 3];
            let at = |x: usize| 4 * (y * w + x.min(w - 1));
            for x in 0..=2 * r {
                for c in 0..3 {
                    sum[c] += u32::from(src[at(x.saturating_sub(r)) + c]);
                }
            }
            for x in 0..w {
                let off = (x * h + y) * 4;
                for c in 0..3 {
                    dst[off + c] = (sum[c] / (2 * r + 1) as u32) as u8;
                    sum[c] -= u32::from(src[at(x.saturating_sub(r)) + c]);
                    sum[c] += u32::from(src[at(x + r + 1) + c]);
                }
                dst[off + 3] = 255;
            }
        }
    }
    pass(data, &mut tmp, w, h, r);
    pass(&tmp, &mut result, h, w, r);
    result
}

impl App {
    pub fn menu_backdrop<R: Backdrop>(
        &mut self,
        renderer: &mut R,
        scene: &mut Vec<scene::Element<R>>,
        offset: Pos,
        scale: f64,
    ) where
        R::TextureId: Send + Clone + 'static,
    {
        if !appearance::get().blur || self.lock.active || self.shell.menu.is_none() {
            self.backdrop = None;
            return;
        }
        if !self
            .areas
            .iter()
            .any(|a| a.loc == offset && a.contains(self.shell.menu.unwrap()))
        {
            return;
        }
        let Some((area, index)) = self.shell.menu_region(offset) else {
            return;
        };
        let rect = area.to_physical_precise_round(scale);
        if index > scene.len() || rect.is_empty() {
            return;
        }
        let lower = &scene[index..];
        let layers: Vec<_> = lower
            .iter()
            .filter_map(|e| {
                let geo = e.geometry(scale.into());
                geo.overlaps(rect).then(|| {
                    Layer(
                        e.id().clone(),
                        e.current_commit(),
                        geo,
                        e.src(),
                        e.transform(),
                        e.alpha(),
                    )
                })
            })
            .collect();
        if !self
            .backdrop
            .as_ref()
            .is_some_and(|old| old.rect == rect && old.layers == layers)
        {
            self.backdrop = None;
            match render(renderer, lower, rect, scale, self.desktop_color()) {
                Ok(buffer) => {
                    self.backdrop = Some(Cache {
                        rect,
                        layers,
                        buffer,
                    })
                }
                Err(e) => {
                    eprintln!("menu backdrop: {e}");
                    return;
                }
            }
        }
        if let Some(cache) = &self.backdrop {
            if let Ok(el) = MemoryRenderBufferRenderElement::from_buffer(
                renderer,
                rect.loc.to_f64(),
                &cache.buffer,
                None,
                None,
                Some(area.size),
                Kind::Unspecified,
            ) {
                scene.insert(index, el.into());
            }
        }
    }
}
fn render<R: Backdrop>(
    renderer: &mut R,
    elements: &[scene::Element<R>],
    rect: Rect,
    scale: f64,
    bg: Color32F,
) -> Result<MemoryRenderBuffer, R::Error>
where
    R::TextureId: Send + Clone + 'static,
{
    let (w, h) = (rect.size.w, rect.size.h);
    let format = Fourcc::Abgr8888;
    let mut canvas = renderer.create_buffer(format, (w, h).into())?;
    let mut fb = renderer.bind(&mut canvas)?;
    let mut frame = renderer.render(&mut fb, rect.size, Transform::Normal)?;
    frame.clear(bg, &[Rectangle::from_size(rect.size)])?;
    for element in elements.iter().rev() {
        let mut dst = element.geometry(scale.into());
        if let Some(mut clip) = dst.intersection(rect) {
            clip.loc -= dst.loc;
            dst.loc -= rect.loc;
            element.draw(&mut frame, element.src(), dst, &[clip], &[])?;
        }
    }
    let sync = frame.finish()?;
    renderer.wait(&sync)?;
    let mapping = renderer.copy_framebuffer(&fb, Rectangle::from_size((w, h).into()), format)?;
    let pixels = renderer.map_texture(&mapping)?;
    let blurred = blur(
        pixels,
        w as usize,
        h as usize,
        (scale * 6.).round() as usize,
    );
    Ok(MemoryRenderBuffer::from_slice(
        &blurred,
        format,
        (w, h),
        1,
        Transform::Normal,
        None,
    ))
}
#[test]
fn blur_spreads_both_axes_and_keeps_flat_colors() {
    let mut data = vec![0; 36];
    data[16] = 252;
    let result = blur(&data, 3, 3, 1);
    for px in result.chunks_exact(4) {
        assert_eq!(px, [28, 0, 0, 255]);
    }
    assert_eq!(blur(&[42, 78, 18, 255], 1, 1, 6), [42, 78, 18, 255]);
}
