//! Only the compositor sees the magnified pixels. A pin gets one confirmed RGB value.
use super::*;
use smithay::backend::{
    allocator::Fourcc,
    renderer::{element::memory::MemoryRenderBuffer, gles::GlesTarget, ExportMem, Texture},
};
use smithay::utils::{Buffer, Rectangle};

type Pixel = [u8; 3];
type Grid = [Pixel; 81];
type Mapping = <GlesRenderer as ExportMem>::TextureMapping;
pub struct Picker {
    pub serial: u64,
    pos: Point<f64, Logical>,
    grid: Option<Grid>,
    confirm: bool,
    pressed: bool,
}
impl Picker {
    pub fn new(serial: u64, p: Pos) -> Self {
        Self {
            serial,
            pos: p.to_f64(),
            grid: None,
            confirm: false,
            pressed: false,
        }
    }
    pub fn motion(&mut self, p: Point<f64, Logical>) {
        if !self.confirm && self.pos != p {
            self.pos = p;
            self.grid = None;
        }
    }
    pub fn request(&self, area: outputs::Area, scale: f64) -> Option<Sample> {
        (self.grid.is_none() && area.contains(self.pos.to_i32_floor())).then(|| {
            let p = (self.pos - area.loc.to_f64())
                .to_physical(scale)
                .to_i32_floor();
            Sample(p.x, p.y)
        })
    }
    pub fn overlay(&self, area: outputs::Area) -> Option<(Pos, MemoryRenderBuffer)> {
        let p = self.pos.to_i32_floor();
        if !area.contains(p) {
            return None;
        }
        let right = p.x - area.loc.x < area.size.w / 2;
        let x = if right { 20 } else { 154 };
        let panel = if right { 44 } else { 0 };
        let y = (p.y - area.loc.y - 64).clamp(0, (area.size.h - 128).max(0));
        let top = area.loc.y + y;
        let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 174, 128).ok()?;
        {
            let c = cairo::Context::new(&surface).ok()?;
            let rect = |x: i32, y: i32, w: i32, h: i32, [r, g, b]: Pixel| {
                c.set_source_rgb(r as f64 / 255., g as f64 / 255., b as f64 / 255.);
                c.rectangle(x as f64, y as f64, w as f64, h as f64);
                let _ = c.fill();
            };
            let white = [255; 3];
            let black = [12, 16, 20];
            let cy = p.y - top;
            for (d, col) in [(1, black), (0, white)] {
                for start in [-19, 11] {
                    rect(x + start - d, cy - d, 8 + 2 * d, 1 + 2 * d, col);
                    rect(x - d, cy + start - d, 1 + 2 * d, 8 + 2 * d, col);
                }
            }
            if let Some(g) = self.grid {
                rect(panel, 0, 130, 128, white);
                rect(panel + 1, 1, 128, 126, black);
                for (i, rgb) in g.iter().enumerate() {
                    rect(
                        panel + 20 + i as i32 % 9 * 10,
                        6 + i as i32 / 9 * 10,
                        10,
                        10,
                        *rgb,
                    );
                }
                rect(panel + 58, 44, 14, 14, black);
                rect(panel + 59, 45, 12, 12, white);
                rect(panel + 60, 46, 10, 10, g[40]);
                rect(panel + 10, 103, 18, 18, g[40]);
                c.set_source_rgb(1., 1., 1.);
                c.select_font_face(
                    "monospace",
                    cairo::FontSlant::Normal,
                    cairo::FontWeight::Bold,
                );
                c.set_font_size(17.);
                c.move_to((panel + 36) as f64, 118.);
                let _ = c.show_text(&hex(g[40]));
            }
        }
        let data = surface.data().ok()?;
        Some((
            (p.x - x, top).into(),
            MemoryRenderBuffer::from_slice(
                &data,
                Fourcc::Argb8888,
                (174, 128),
                1,
                Transform::Normal,
                None,
            ),
        ))
    }
}
pub(crate) fn hex([r, g, b]: Pixel) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

pub struct Sample(i32, i32);
pub struct Readback(Sample, Mapping, bool);
impl Sample {
    fn region(&self, w: i32, h: i32) -> (Rectangle<i32, Buffer>, Self) {
        let x = self.0.clamp(0, w - 1);
        let y = self.1.clamp(0, h - 1);
        let left = (x - 4).clamp(0, w - 9);
        let top = (y - 4).clamp(0, h - 9);
        (
            Rectangle::new((left, top).into(), (9, 9).into()),
            Self(x - left, y - top),
        )
    }
    pub fn copy(
        &self,
        r: &mut GlesRenderer,
        fb: &GlesTarget<'_>,
        flip: bool,
    ) -> outputs::Result<Readback> {
        let size = fb.size();
        if size.w < 9 || size.h < 9 {
            return Err("small framebuffer".into());
        }
        let (mut rect, local) = self.region(size.w, size.h);
        if flip {
            rect.loc.y = size.h - rect.loc.y - 9;
        }
        Ok(Readback(
            local,
            r.copy_framebuffer(fb, rect, Fourcc::Abgr8888)?,
            flip,
        ))
    }
    fn grid(&self, mut read: impl FnMut(usize, usize) -> Pixel) -> Grid {
        std::array::from_fn(|i| {
            read(
                (self.0 + i as i32 % 9 - 4).clamp(0, 8) as usize,
                (self.1 + i as i32 / 9 - 4).clamp(0, 8) as usize,
            )
        })
    }
    #[cfg(feature = "kms")]
    pub fn pixman(&self, bytes: &[u8], w: usize, h: usize, stride: usize) -> outputs::Result<Grid> {
        if w < 9 || h < 9 || stride < w * 4 || bytes.len() < stride * h {
            return Err("small framebuffer".into());
        }
        let (rect, local) = self.region(w as i32, h as i32);
        Ok(local.grid(|x, y| {
            let i = (rect.loc.y as usize + y) * stride + (rect.loc.x as usize + x) * 4;
            [bytes[i + 2], bytes[i + 1], bytes[i]]
        }))
    }
}
impl Readback {
    pub fn map(self, r: &mut GlesRenderer) -> outputs::Result<Grid> {
        let data = r.map_texture(&self.1)?;
        if data.len() < 324 {
            return Err("short read".into());
        }
        Ok(self.0.grid(|x, y| {
            let i = ((if self.2 { 8 - y } else { y }) * 9 + x) * 4;
            [data[i], data[i + 1], data[i + 2]]
        }))
    }
}
impl App {
    pub fn pick_button(&mut self, p: Point<f64, Logical>, button: u32, state: ButtonState) -> bool {
        let Some(tool) = self.picker.as_mut() else {
            return false;
        };
        if button != LEFT {
            self.picker = None;
            if state == ButtonState::Pressed {
                self.shell.pressed = Some(button);
            }
        } else if state == ButtonState::Pressed {
            tool.pressed = true;
        } else if tool.pressed {
            tool.motion(p);
            tool.confirm = true;
        }
        self.dirty = true;
        true
    }
    pub fn picked(&mut self, result: outputs::Result<Grid>) {
        let Some(tool) = self.picker.as_mut() else {
            return;
        };
        if self.lock.active {
            self.picker = None;
            return;
        }
        match result {
            Ok(grid) => tool.grid = Some(grid),
            Err(_) => {
                self.picker = None;
                self.local_notice("スポイト", "色を取得できませんでした。");
            }
        }
        self.pick_redraw = true;
    }
    pub fn finish_pick(&mut self) {
        if let Some(tool) = &self.picker {
            if let Some(grid) = tool.grid.filter(|_| tool.confirm) {
                if !self.lock.active && self.options.send_color(tool.serial, grid[40]) {
                    self.clipboard.copy_color(hex(grid[40]));
                } else if !self.lock.active {
                    self.local_notice("スポイト", "色を取得できませんでした。");
                }
                self.picker = None;
                self.dirty = true;
            }
        }
    }
}

#[test]
fn corners_and_rgb() {
    for (x, y) in [(0, 0), (100, 61), (56, 18)] {
        let (r, s) = Sample(x, y).region(101, 62);
        let grid = s.grid(|a, b| [(r.loc.x + a as i32) as u8, (r.loc.y + b as i32) as u8, 255]);
        assert_eq!(grid[40], [x as u8, y as u8, 255]);
    }
    assert_eq!(hex([0, 12, 255]), "#000CFF");
}

#[cfg(all(test, feature = "kms"))]
#[test]
fn pixman_uses_stride_and_bgr() {
    let mut data = vec![0; 48 * 10];
    data[9 * 48 + 40..9 * 48 + 44].copy_from_slice(&[1, 2, 3, 255]);
    let s = Sample(10, 9);
    assert_eq!(s.pixman(&data, 11, 10, 48).unwrap()[40], [3, 2, 1]);
    assert!(s.pixman(&data[..100], 11, 10, 48).is_err());
}
