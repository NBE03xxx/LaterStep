//! Software pointers for direct scanout, including seats without an icon theme.
use super::*;
use smithay::backend::renderer::element::memory::MemoryRenderBuffer;

pub struct Pointer {
    pub image: MemoryRenderBuffer,
    pub hotspot: Pos,
}

pub fn pointers() -> Result<Vec<Pointer>> {
    let config = appearance::get();
    let theme = xcursor::CursorTheme::load(&config.cursor_theme);
    let mut count = 0;
    let mut pointers = std::iter::once(None)
        .chain(resize::EDGES.map(Some))
        .map(|edge| {
            if let Some(pointer) = themed(&theme, edge, config.cursor_size) {
                count += 1;
                Ok(pointer)
            } else {
                draw(edge, false)
            }
        })
        .collect::<Result<Vec<_>>>()?;
    pointers.push(
        if let Some(icon) = load_names(&theme, ["move", "fleur", "all-scroll"], config.cursor_size)
        {
            count += 1;
            icon
        } else {
            draw(None, true)?
        },
    );
    println!(
        "cursor theme={} size={} loaded={count}/10",
        config.cursor_theme, config.cursor_size
    );
    Ok(pointers)
}

fn themed(theme: &xcursor::CursorTheme, edge: Option<resize::Edge>, size: i32) -> Option<Pointer> {
    use resize::Edge::*;
    let names = match edge {
        Some(Top) => ["n-resize", "top_side", "ns-resize"],
        Some(Bottom) => ["s-resize", "bottom_side", "ns-resize"],
        Some(Left) => ["w-resize", "left_side", "ew-resize"],
        Some(Right) => ["e-resize", "right_side", "ew-resize"],
        Some(TopLeft) => ["nw-resize", "top_left_corner", "nwse-resize"],
        Some(TopRight) => ["ne-resize", "top_right_corner", "nesw-resize"],
        Some(BottomLeft) => ["sw-resize", "bottom_left_corner", "nesw-resize"],
        Some(BottomRight) => ["se-resize", "bottom_right_corner", "nwse-resize"],
        _ => ["default", "left_ptr", "arrow"],
    };
    load_names(theme, names, size)
}
fn load_names(theme: &xcursor::CursorTheme, names: [&str; 3], size: i32) -> Option<Pointer> {
    names.iter().find_map(|name| {
        let path = theme.load_icon(name)?;
        let bytes = std::fs::read(path).ok()?;
        let frame = xcursor::parser::parse_xcursor(&bytes)?
            .into_iter()
            .filter(|f| {
                f.size > 0
                    && f.xhot < f.width
                    && f.yhot < f.height
                    && f.width <= 1024
                    && f.height <= 1024
            })
            .min_by_key(|f| f.size.abs_diff(size as u32 * 2))?;
        render_frame(frame, size).ok()
    })
}

fn render_frame(frame: xcursor::parser::Image, size: i32) -> Result<Pointer> {
    let scale = size as f64 / frame.size as f64;
    let dim = |n| ((n as f64 * scale).round() as i32).clamp(1, 512);
    let (w, h) = (dim(frame.width), dim(frame.height));
    // Xcursor stores premultiplied ARGB32 in little-endian file order.
    let source = cairo::ImageSurface::create_for_data(
        frame.pixels_rgba,
        cairo::Format::ARgb32,
        frame.width as i32,
        frame.height as i32,
        frame.width as i32 * 4,
    )?;
    let mut image = cairo::ImageSurface::create(cairo::Format::ARgb32, w * 2, h * 2)?;
    {
        let cr = cairo::Context::new(&image)?;
        cr.scale(
            2. * w as f64 / frame.width as f64,
            2. * h as f64 / frame.height as f64,
        );
        cr.set_source_surface(&source, 0., 0.)?;
        cr.paint()?;
    }
    let pixels = image.data()?;
    Ok(Pointer {
        image: MemoryRenderBuffer::from_slice(
            &pixels,
            DrmFourcc::Argb8888,
            (w * 2, h * 2),
            2,
            Transform::Normal,
            None,
        ),
        hotspot: (
            (frame.xhot as i32 * w / frame.width as i32),
            (frame.yhot as i32 * h / frame.height as i32),
        )
            .into(),
    })
}

fn draw(edge: Option<resize::Edge>, moving: bool) -> Result<Pointer> {
    let size = appearance::get().cursor_size;
    let mut image = cairo::ImageSurface::create(cairo::Format::ARgb32, size * 2, size * 2)?;
    let hotspot = if moving || edge.is_some() {
        size / 2
    } else {
        size / 12
    };
    {
        let cr = cairo::Context::new(&image)?;
        cr.scale(size as f64 / 12., size as f64 / 12.);
        cr.set_line_join(cairo::LineJoin::Round);
        if moving {
            cr.translate(12., 12.);
            cr.move_to(-1.5, -1.5);
            for _ in 0..4 {
                for (x, y) in [
                    (-1.5, -6.),
                    (-4.5, -6.),
                    (0., -11.),
                    (4.5, -6.),
                    (1.5, -6.),
                    (1.5, -1.5),
                ] {
                    cr.line_to(x, y);
                }
                cr.rotate(std::f64::consts::FRAC_PI_2);
            }
        } else if let Some(edge) = edge {
            let (x, y) = resize::direction(edge);
            cr.translate(12., 12.);
            cr.rotate((y as f64).atan2(x as f64));
            cr.move_to(-11., 0.);
            for (x, y) in [
                (-5., -5.),
                (-5., -1.6),
                (5., -1.6),
                (5., -5.),
                (11., 0.),
                (5., 5.),
                (5., 1.6),
                (-5., 1.6),
                (-5., 5.),
            ] {
                cr.line_to(x, y);
            }
        } else {
            cr.move_to(2., 2.);
            for (x, y) in [
                (2., 20.),
                (7., 15.),
                (11., 23.),
                (15., 21.),
                (11., 13.),
                (18., 13.),
            ] {
                cr.line_to(x, y);
            }
        }
        cr.close_path();
        cr.set_source_rgb(1., 1., 1.);
        cr.set_line_width(2.);
        cr.stroke_preserve()?;
        cr.set_source_rgb(0.04, 0.06, 0.08);
        cr.fill()?;
    }
    let pixels = image.data()?;
    Ok(Pointer {
        image: MemoryRenderBuffer::from_slice(
            &pixels,
            DrmFourcc::Argb8888,
            (size * 2, size * 2),
            2,
            Transform::Normal,
            None,
        ),
        hotspot: (hotspot, hotspot).into(),
    })
}
