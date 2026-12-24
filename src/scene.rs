use super::*;
use smithay::backend::renderer::element::solid::{SolidColorBuffer, SolidColorRenderElement};
use smithay::backend::renderer::{ImportAll, ImportMem};
use smithay::utils::{Physical, Rectangle};
smithay::backend::renderer::element::render_elements! {
 pub Element<R> where R: ImportAll + ImportMem;
 Label=smithay::backend::renderer::element::memory::MemoryRenderBufferRenderElement<R>,
 Surface=WaylandSurfaceRenderElement<R>,
 Border=SolidColorRenderElement,
}

#[derive(Default)]
pub struct Border(Option<[SolidColorBuffer; 4]>);
pub fn frame_color(dark: bool, active: bool) -> [f32; 4] {
    // A small change in value indicates focus, independent of the title bar accent.
    let grey = match (dark, active) {
        (true, true) => 0x50,
        (true, false) => 0x28,
        (false, true) => 0x70,
        (false, false) => 0xa0,
    } as f32
        / 255.;
    [grey, grey, grey, 1.]
}

// Snap the client and title to the output grid before adding a single device pixel.
fn frame(
    p: Pos,
    size: Size<i32, Logical>,
    title: i32,
    scale: f64,
) -> [Rectangle<i32, Physical>; 4] {
    let origin = p.to_physical_precise_round::<_, i32>(scale);
    let size = size.to_physical_precise_round::<_, i32>(scale);
    let x = origin.x;
    let y = (p - Pos::from((0, title)))
        .to_physical_precise_round::<_, i32>(scale)
        .y;
    let bottom = origin.y + size.h;
    [
        ((x - 1, y - 1), (size.w + 2, 1)),
        ((x - 1, bottom), (size.w + 2, 1)),
        ((x - 1, y), (1, bottom - y)),
        ((x + size.w, y), (1, bottom - y)),
    ]
    .map(|(point, size)| Rectangle::new(point.into(), size.into()))
}

pub fn window<R: ImportAll + ImportMem>(
    v: &mut View,
    color: [f32; 4],
    title: i32,
    renderer: &mut R,
    scene: &mut Vec<Element<R>>,
    scale: f64,
    offset: Pos,
) where
    R::TextureId: Send + Clone + 'static,
{
    let rect = v.window.geometry();
    if rect.size.w <= 0 || rect.size.h <= 0 {
        return;
    }
    let p = v.origin + rect.loc - offset;
    if !v.fullscreen() {
        outline(scene, &mut v.border, p, rect.size, title, scale, color);
    }
    scene.extend(render_elements_from_surface_tree::<_, Element<R>>(
        renderer,
        &v.surface,
        (v.origin - offset).to_physical_precise_round::<_, i32>(scale),
        scale,
        1.,
        Kind::Unspecified,
    ));
}
pub fn outline<R: ImportAll + ImportMem>(
    scene: &mut Vec<Element<R>>,
    border: &mut Border,
    p: Pos,
    size: Size<i32, Logical>,
    title: i32,
    scale: f64,
    color: [f32; 4],
) where
    R::TextureId: Send + Clone + 'static,
{
    let buffers = border
        .0
        .get_or_insert_with(|| std::array::from_fn(|_| SolidColorBuffer::new((1, 1), color)));
    for (buffer, edge) in buffers.iter_mut().zip(frame(p, size, title, scale)) {
        buffer.set_color(color);
        // Stretch the unit square to the physical edge, without scaling the stroke again.
        scene.push(
            SolidColorRenderElement::from_buffer(
                buffer,
                edge.loc,
                (edge.size.w as f64, edge.size.h as f64),
                1.,
                Kind::Unspecified,
            )
            .into(),
        );
    }
}

#[test]
fn single_pixel_frame_at_every_scale() {
    for scale in [1., 1.25, 1.5, 2., 3.] {
        for title in [0, shell::row_height()] {
            let p = Pos::from((-17, 83));
            let size = Size::from((501, 327));
            let [top, bottom, left, right] = frame(p, size, title, scale);
            let client = p.to_physical_precise_round::<_, i32>(scale);
            let extent = size.to_physical_precise_round::<_, i32>(scale);
            assert_eq!(top.size.h, 1);
            assert_eq!(bottom.size, top.size);
            assert_eq!(left.size.w, 1);
            assert_eq!(right.size, left.size);
            assert_eq!(left.loc.x + 1, client.x);
            assert_eq!(right.loc.x, client.x + extent.w);
            assert_eq!(top.loc.x + top.size.w, right.loc.x + 1);
            assert_eq!(left.loc.y, top.loc.y + 1);
            assert_eq!(bottom.loc.y, left.loc.y + left.size.h);
            assert_eq!(bottom.loc.y, client.y + extent.h);
            assert_eq!(top.loc.y + 1, ((p.y - title) as f64 * scale).round() as i32);
        }
    }
}
#[test]
fn neutral_frame_with_visible_focus() {
    for dark in [false, true] {
        assert_ne!(frame_color(dark, true), frame_color(dark, false));
        for active in [false, true] {
            let [r, g, b, a] = frame_color(dark, active);
            assert_eq!([r, g, b, a], [g, b, r, 1.]);
        }
    }
}
