//! A persistent render target for each output. KMS scans the GPU buffer directly.
use super::*;
use smithay::backend::{
    allocator::{
        dmabuf::{AsDmabuf, Dmabuf},
        gbm::{GbmBuffer, GbmBufferFlags, GbmDevice},
    },
    egl::{EGLContext, EGLDevice, EGLDisplay},
    renderer::{
        element::memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
        gles::ffi,
    },
};
use smithay::utils::Rectangle;
use std::ffi::CStr;
fn hardware_candidate(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    !lower.is_empty()
        && ![
            "llvmpipe",
            "softpipe",
            "swrast",
            "swiftshader",
            "software rasterizer",
        ]
        .iter()
        .any(|s| lower.contains(s))
}
#[test]
fn reject_software_gles() {
    for name in [
        "",
        "llvmpipe (LLVM 22)",
        "virgl (softpipe)",
        "SwiftShader Device",
    ] {
        assert!(!hardware_candidate(name));
    }
    assert!(hardware_candidate("AMD Radeon 860M Graphics"));
}
pub struct Gpu {
    pub virgl: bool,
    pub(super) renderer: GlesRenderer,
    device: GbmDevice<Arc<OwnedFd>>,
}
impl Gpu {
    pub fn new(fd: BorrowedFd<'_>) -> Result<Self> {
        let device = GbmDevice::new(Arc::new(fd.try_clone_to_owned()?))?;
        // SAFETY: the GBM device is owned by the display; the context and renderer stay on this thread.
        let display = unsafe { EGLDisplay::new(device.clone())? };
        if EGLDevice::device_for_display(&display).is_ok_and(|d| d.is_software()) {
            return Err("EGL software device".into());
        }
        let context = EGLContext::new(&display)?;
        let mut renderer = unsafe { GlesRenderer::new(context)? };
        let name = renderer.with_context(|gl| {
            // SAFETY: the current GL context owns this NUL-terminated string.
            let p = unsafe { gl.GetString(ffi::RENDERER) };
            if p.is_null() {
                return String::new();
            }
            unsafe { CStr::from_ptr(p.cast()) }
                .to_string_lossy()
                .into_owned()
        })?;
        if !hardware_candidate(&name) {
            return Err(format!("hardware GLES unavailable ({name})").into());
        }
        println!("GL_RENDERER={name}");
        Ok(Self {
            device,
            renderer,
            virgl: name.starts_with("virgl"),
        })
    }
    pub fn retire(mut self) {
        use smithay::backend::renderer::Renderer;
        let _ = self.renderer.cleanup_texture_cache();
        let _ = self.renderer.with_context(|gl| {
            // SAFETY: with_context has made the virgl context current.
            unsafe { gl.Finish() };
        });
        drop(self);
        // SAFETY: this thread owned the only EGL renderer, now dropped.
        unsafe { smithay::backend::egl::ffi::egl::ReleaseThread() };
    }
    pub fn target(&mut self, w: u32, h: u32) -> Result<Target> {
        let flags = GbmBufferFlags::SCANOUT | GbmBufferFlags::RENDERING | GbmBufferFlags::LINEAR;
        let bo = GbmBuffer::from_bo(
            self.device
                .create_buffer_object(w, h, DrmFourcc::Xrgb8888, flags)?,
            false,
        );
        let mut dma = bo.export()?;
        // Reject unsupported DMA-BUF imports before changing the active mode.
        self.renderer.bind(&mut dma)?;
        Ok(Target::Gpu { bo, dma })
    }
}
pub enum Target {
    Cpu(Image<'static, 'static>),
    Gpu { bo: GbmBuffer, dma: Dmabuf },
}
pub struct Sample<'a> {
    pub buffer: &'a MemoryRenderBuffer,
    pub pos: (f64, f64),
    pub size: (i32, i32),
    pub source: (f64, f64),
}
pub enum Marker<'a> {
    Pointer(&'a [cursor::Pointer]),
    Benchmark(&'a SolidColorBuffer),
}
pub struct Scene<'a> {
    pub age: usize,
    pub app: &'a mut App,
    pub offset: Pos,
    pub scale: f64,
    pub marker: Marker<'a>,
    pub cursor: Point<f64, Logical>,
    pub sample: Option<Sample<'a>>,
}
impl Scene<'_> {
    fn paint<R: effects::Backdrop + Bind<B>, B>(
        &mut self,
        renderer: &mut R,
        buffer: &mut B,
        tracker: &mut OutputDamageTracker,
    ) -> Result<Vec<Rectangle<i32, Physical>>>
    where
        R::TextureId: Send + Clone + 'static,
        R::Error: 'static,
    {
        let mut elements = self.app.scene(renderer, self.offset, self.scale);
        if let Some(sample) = &self.sample {
            let el = MemoryRenderBufferRenderElement::from_buffer(
                renderer,
                sample.pos,
                sample.buffer,
                None,
                Some(Rectangle::from_size(sample.source.into())),
                Some(sample.size.into()),
                Kind::Unspecified,
            )?;
            elements.push(el.into());
        }
        self.app
            .menu_backdrop(renderer, &mut elements, self.offset, self.scale);
        let location = self.cursor - self.offset.to_f64();
        let cursor = match self.marker {
            Marker::Benchmark(marker) => SolidColorRenderElement::from_buffer(
                marker,
                location.to_physical(self.scale).to_i32_round(),
                self.scale,
                1.,
                Kind::Cursor,
            )
            .into(),
            Marker::Pointer(pointers) => {
                let index = if self.app.moving_cursor() {
                    resize::EDGES.len() + 1
                } else {
                    resize::EDGES
                        .iter()
                        .position(|e| Some(*e) == self.app.resize_edge())
                        .map_or(0, |i| i + 1)
                };
                let pointer = &pointers[index];
                let pos = (location - pointer.hotspot.to_f64()).to_physical(self.scale);
                MemoryRenderBufferRenderElement::from_buffer(
                    renderer,
                    pos,
                    &pointer.image,
                    None,
                    None,
                    None,
                    Kind::Cursor,
                )?
                .into()
            }
        };
        if self.app.picker.is_none() {
            elements.insert(0, cursor);
        }
        let mut fb = renderer.bind(buffer)?;
        let frame = tracker.render_output(
            renderer,
            &mut fb,
            self.age,
            &elements,
            self.app.desktop_color(),
        )?;
        frame.sync.wait()?;
        Ok(frame.damage.cloned().unwrap_or_default())
    }
}
impl Target {
    pub fn sample_color(
        &mut self,
        gpu: Option<&mut Gpu>,
        sample: picker::Sample,
    ) -> Result<[[u8; 3]; 81]> {
        match self {
            Self::Cpu(image) => {
                // SAFETY: as in capture, Pixman owns all rows after frame completion.
                let data = unsafe {
                    std::slice::from_raw_parts(
                        image.data().cast::<u8>(),
                        image.stride() * image.height(),
                    )
                };
                sample.pixman(data, image.width(), image.height(), image.stride())
            }
            Self::Gpu { dma, .. } => {
                let renderer = &mut gpu.ok_or("GPU unavailable")?.renderer;
                let fb = renderer.bind(dma)?;
                let pending = sample.copy(renderer, &fb, false)?;
                drop(fb);
                pending.map(renderer)
            }
        }
    }
    pub fn capture(&mut self, gpu: Option<&mut Gpu>, stream: &mut share::Stream) -> Result<()> {
        match self {
            Self::Cpu(image) => {
                // SAFETY: Pixman owns the full image and drawing has completed.
                let data = unsafe {
                    std::slice::from_raw_parts(
                        image.data().cast::<u8>(),
                        image.stride() * image.height(),
                    )
                };
                stream.pixman(data, image.stride());
                Ok(())
            }
            Self::Gpu { dma, .. } => {
                let renderer = &mut gpu.ok_or("GPU unavailable")?.renderer;
                let fb = renderer.bind(dma)?;
                let pixels = stream.copy(renderer, &fb)?;
                stream.submit(renderer, pixels, false)
            }
        }
    }
    pub fn draw(
        &mut self,
        cpu: &mut PixmanRenderer,
        gpu: Option<&mut Gpu>,
        tracker: &mut OutputDamageTracker,
        mut scene: Scene<'_>,
    ) -> Result<Vec<Rectangle<i32, Physical>>> {
        match self {
            Self::Cpu(image) => scene.paint(cpu, image, tracker),
            Self::Gpu { dma, .. } => {
                scene.paint(&mut gpu.ok_or("GPU context lost")?.renderer, dma, tracker)
            }
        }
    }
}
