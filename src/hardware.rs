//! Original artwork at 68 logical pixels. Lighting comes from the upper left.
use cairo::{Context, LinearGradient};
use std::f64::consts::{PI, TAU};

fn rgb(c: u32) -> (f64, f64, f64) {
    let channel = |shift: u32| ((c >> shift) & 255) as f64 / 255.;
    (channel(16), channel(8), channel(0))
}
fn color(cr: &Context, c: u32) {
    let (r, g, b) = rgb(c);
    cr.set_source_rgb(r, g, b);
}
pub(super) fn metal(cr: &Context, y: f64, h: f64, stops: &[(f64, u32)]) {
    let g = LinearGradient::new(0., y, 0., y + h);
    for &(t, c) in stops {
        let (r, gc, b) = rgb(c);
        g.add_color_stop_rgb(t, r, gc, b);
    }
    cr.set_source(&g).unwrap();
}
pub(super) fn plate(cr: &Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    cr.new_sub_path();
    for (i, (cx, cy)) in [
        (x + w - r, y + h - r),
        (x + r, y + h - r),
        (x + r, y + r),
        (x + w - r, y + r),
    ]
    .into_iter()
    .enumerate()
    {
        let a = i as f64 * PI / 2.;
        cr.arc(cx, cy, r, a, a + PI / 2.);
    }
    cr.close_path();
    cr.fill().unwrap();
}
pub(super) fn console(cr: &Context) {
    cr.save().unwrap();
    cr.set_source_rgba(0., 0., 0., 0.45);
    plate(cr, 7., 9., 55., 54., 5.);
    metal(
        cr,
        5.,
        55.,
        &[
            (0., 0xfbf8e9),
            (0.12, 0x858986),
            (0.45, 0xbfc2bc),
            (0.9, 0x575958),
            (1., 0x222525),
        ],
    );
    plate(cr, 6., 5., 55., 55., 4.);
    color(cr, 0x141618);
    plate(cr, 8., 7., 51., 51., 3.);
    metal(
        cr,
        8.,
        49.,
        &[(0., 0x565859), (0.4, 0x363839), (1., 0x242629)],
    );
    plate(cr, 9., 8., 49., 49., 2.);
    for (x, y) in [(12., 11.), (55., 11.), (12., 54.), (55., 54.)] {
        metal(cr, y - 1.6, 3.2, &[(0., 0xffffff), (1., 0x414343)]);
        plate(cr, x - 1.6, y - 1.6, 3.2, 3.2, 1.6);
        color(cr, 0x272623);
        cr.set_line_width(0.75);
        cr.move_to(x - 1., y + 0.6);
        cr.line_to(x + 1., y - 0.6);
        cr.stroke().unwrap();
    }
    for (x, y) in [(19., 23.), (33.5, 42.), (48., 29.)] {
        for i in 0..=10 {
            color(cr, 0xccc5ac);
            let w = if i % 5 == 0 { 3.5 } else { 2. };
            cr.rectangle(x - 2. - w, 14. + 3.6 * i as f64, w, 0.85);
            cr.fill().unwrap();
        }
        color(cr, 0x747474);
        plate(cr, x - 1.5, 13., 3., 40., 1.5);
        color(cr, 0x080808);
        plate(cr, x - 1.5, 12., 3., 39.7, 1.5);
        cr.set_source_rgba(0., 0., 0., 0.65);
        plate(cr, x - 5., y - 5., 12., 17., 1.5);
        metal(
            cr,
            y - 7.,
            15.,
            &[
                (0., 0xfff9df),
                (0.12, 0xb0ab9d),
                (0.31, 0x827f79),
                (0.5, 0xaaa79f),
                (0.82, 0xfdf9e9),
                (0.87, 0xc1bcaf),
                (1., 0x5c5956),
            ],
        );
        plate(cr, x - 5.5, y - 7., 11., 15., 1.2);
        for off in [-4.7, -3., 3., 4.7] {
            color(cr, 0x645f55);
            cr.rectangle(x - 4., y + off, 8., 0.55);
            cr.fill().unwrap();
        }
        color(cr, 0x51260e);
        plate(cr, x - 5.5, y - 1.4, 11., 2.8, 0.2);
        color(cr, 0xff7926);
        plate(cr, x - 5., y - 1., 10., 1.6, 0.2);
    }
    cr.restore().unwrap();
}
pub(super) fn paperclip(cr: &Context) {
    cr.save().unwrap();
    wire(cr, true);
    cr.translate(32., 34.);
    cr.rotate(-0.15);
    cr.set_source_rgba(0., 0., 0., 0.38);
    plate(cr, -18., -14., 41., 41., 1.);
    color(cr, 0xb8ac90);
    plate(cr, -19., -16., 40., 41., 0.5);
    metal(
        cr,
        -18.,
        41.,
        &[(0., 0xfffce9), (0.7, 0xece4c9), (1., 0xd5c59d)],
    );
    plate(cr, -20., -18., 40., 41., 0.5);
    color(cr, 0x91a0aa);
    for y in [-7., -1., 5., 11., 17.] {
        cr.rectangle(-19., y, 38., 0.65);
        cr.fill().unwrap();
    }
    color(cr, 0xc48673);
    cr.rectangle(-13., -18., 0.7, 41.);
    cr.fill().unwrap();
    cr.restore().unwrap();
    wire(cr, false);
}
fn wire(cr: &Context, back: bool) {
    cr.save().unwrap();
    cr.translate(29., 29.);
    cr.rotate(0.49);
    cr.set_line_cap(cairo::LineCap::Round);
    // The right leg disappears behind the paper.
    for (dx, dy, width, c, alpha) in [
        (2., 1.7, 5., 0x241908, 0.23),
        (1., 1., 4.2, 0x241908, 0.4),
        (0., 0., 3.9, 0x252525, 1.),
        (-0.25, -0.15, 3., 0x848889, 1.),
        (-0.65, -0.4, 1.55, 0xe5ebf0, 1.),
        (-0.85, -0.5, 0.65, 0xffffff, 1.),
    ] {
        cr.save().unwrap();
        cr.translate(dx, dy);
        if back {
            cr.move_to(10., 7.);
            cr.line_to(10., -14.);
            cr.arc_negative(0., -14., 10., TAU, PI);
        } else {
            cr.move_to(-10., -14.);
            cr.line_to(-10., 12.);
            cr.arc_negative(-2.5, 12., 7.5, PI, 0.);
            cr.line_to(5., -12.);
            cr.arc_negative(0., -12., 5., TAU, PI);
            cr.line_to(-5., 8.);
        }
        cr.set_line_width(width);
        let (r, g, b) = rgb(c);
        cr.set_source_rgba(r, g, b, alpha);
        cr.stroke().unwrap();
        cr.restore().unwrap();
    }
    cr.restore().unwrap();
}

// Matching instrument windows in the original 68 x 30 status slots.
pub(super) fn indicator(
    style: &crate::design::Style,
    cr: &Context,
    item: super::status::Item,
    label: &str,
) {
    cr.save().unwrap();
    color(cr, 0x14191e);
    plate(cr, 3., 3., 62., 25., 4.);
    metal(
        cr,
        2.,
        24.,
        &[
            (0., 0xf8f6e7),
            (0.12, 0x969b98),
            (0.6, 0x5f6667),
            (1., 0xb7bab1),
        ],
    );
    plate(cr, 2., 2., 62., 24., 4.);
    color(cr, 0x101418);
    plate(cr, 4., 4., 58., 20., 3.);
    metal(
        cr,
        5.,
        18.,
        &[(0., 0x060d10), (0.46, 0x1b282a), (1., 0x0b1417)],
    );
    plate(cr, 5., 5., 56., 18., 2.);
    if matches!(
        item,
        super::status::Item::Battery
            | super::status::Item::Bluetooth
            | super::status::Item::Volume
            | super::status::Item::Notifications
    ) {
        cr.save().unwrap();
        let caption;
        if item == super::status::Item::Notifications {
            caption = label;
            let quiet = label.starts_with('−');
            let lit = !quiet && label != "0";
            // Brass bell with a rolled lip, clapper and upper-left reflection.
            color(cr, 0x070b0e);
            plate(cr, 9., 18., 16., 3., 1.4);
            color(cr, 0x987242);
            plate(cr, 14., 6., 4., 4., 2.);
            plate(cr, 14., 18., 4., 4., 2.);
            let bell = cairo::LinearGradient::new(9., 0., 23., 0.);
            for (at, shade) in [
                (0., 0x8f602e),
                (0.32, 0xffefbd),
                (0.57, 0xe5a754),
                (0.9, 0x815024),
                (1., 0xfdd985),
            ] {
                let (r, g, b) = rgb(shade);
                bell.add_color_stop_rgb(at, r, g, b);
            }
            cr.set_source(&bell).unwrap();
            cr.move_to(9., 18.);
            cr.curve_to(13., 16., 9., 8., 16., 8.);
            cr.curve_to(23., 8., 19., 16., 23., 18.);
            cr.fill().unwrap();
            plate(cr, 8., 17., 16., 2., 1.);
            if quiet {
                color(cr, 0xff8661);
                cr.set_line_width(2.);
                cr.move_to(9., 7.);
                cr.line_to(23., 21.);
                cr.stroke().unwrap();
            }
            color(cr, if lit { 0xffce79 } else { 0xb2c5cc });
        } else if item == super::status::Item::Volume {
            caption = label;
            // Brushed metal speaker cone, rubber surround and a lit sound wave.
            let muted = label == "MUTE";
            color(cr, 0x050809);
            plate(cr, 8., 10., 10., 10., 2.);
            metal(
                cr,
                7.,
                14.,
                &[(0., 0xf2f4e3), (0.48, 0xa6b5b8), (1., 0x545e65)],
            );
            plate(cr, 7., 10., 6., 8., 1.);
            cr.move_to(11., 10.);
            cr.line_to(17., 6.);
            cr.line_to(17., 22.);
            cr.line_to(11., 18.);
            cr.fill().unwrap();
            color(cr, 0xdee4dc);
            plate(cr, 16., 6., 1., 16., 0.5);
            cr.set_line_width(1.6);
            cr.set_line_cap(cairo::LineCap::Round);
            if muted {
                color(cr, 0xff986d);
                cr.move_to(20., 11.);
                cr.line_to(24., 17.);
                cr.move_to(20., 17.);
                cr.line_to(24., 11.);
                cr.stroke().unwrap();
            } else {
                let n = label
                    .trim_end_matches('%')
                    .parse::<u32>()
                    .unwrap_or_default();
                for (r, min) in [(4., 1), (7., 50)] {
                    color(cr, if n >= min { 0x91ebdc } else { 0x45504e });
                    cr.arc(17., 14., r, -0.67, 0.67);
                    cr.stroke().unwrap();
                }
                color(cr, 0x91ebdc);
            }
        } else if item == super::status::Item::Battery {
            let charging = label.starts_with('+');
            caption = label.trim_start_matches('+');
            let pct = caption.trim_end_matches('%').parse::<u8>().unwrap_or(0);
            metal(
                cr,
                8.,
                12.,
                &[(0., 0xe7efe6), (0.6, 0x819697), (1., 0xbacaca)],
            );
            plate(cr, 7., 8., 16., 12., 2.);
            plate(cr, 23., 12., 2., 4., 0.7);
            color(cr, 0x061012);
            plate(cr, 8., 9., 14., 10., 1.);
            color(
                cr,
                if charging {
                    0x75f4ad
                } else if pct <= 15 {
                    0xff895a
                } else {
                    0xffcc76
                },
            );
            if charging {
                cr.move_to(16., 8.);
                for (x, y) in [(11., 15.), (15., 15.), (14., 20.), (19., 12.), (15., 12.)] {
                    cr.line_to(x, y);
                }
                cr.fill().unwrap();
            } else {
                for i in 0..u32::from(pct).div_ceil(25) {
                    plate(cr, 9. + 3. * f64::from(i), 10., 2., 8., 0.5);
                }
            }
        } else {
            caption = label;
            let on = label == "ON";
            metal(
                cr,
                6.,
                16.,
                &[
                    (0., if on { 0x62ccff } else { 0x879192 }),
                    (1., if on { 0x154883 } else { 0x364347 }),
                ],
            );
            plate(cr, 9., 6., 14., 16., 6.);
            color(cr, if on { 0xffffff } else { 0xb9c2c5 });
            cr.set_line_width(1.35);
            cr.set_line_join(cairo::LineJoin::Round);
            cr.move_to(12.5, 10.5);
            for (x, y) in [
                (19., 17.),
                (16., 19.5),
                (16., 8.5),
                (19., 11.),
                (12.5, 17.5),
            ] {
                cr.line_to(x, y);
            }
            cr.stroke().unwrap();
        }
        let layout = super::functions::create_layout(cr);
        layout.set_font_description(Some(&super::pango::FontDescription::from_string(
            "Sans Bold 8",
        )));
        layout.set_text(caption);
        let (w, h) = layout.pixel_size();
        cr.move_to(43. - f64::from(w) / 2., 14. - f64::from(h) / 2.);
        super::functions::show_layout(cr, &layout);
        cr.restore().unwrap();
    } else if item == super::status::Item::Ime {
        color(cr, 0x9dd3cf);
        cr.translate(5., 0.);
        super::text(style, cr, "IME", 30, 4, 20, true);
        cr.translate(30., 0.);
        color(cr, 0x506367);
        plate(cr, 0., 7., 1., 14., 0.5);
        color(cr, 0xffd296);
        let layout = super::functions::create_layout(cr);
        layout.set_font_description(Some(&super::pango::FontDescription::from_string(
            "Sans Bold 11",
        )));
        layout.set_text(label);
        let (w, h) = layout.pixel_size();
        cr.move_to(13. - w as f64 / 2., 14. - h as f64 / 2.);
        super::functions::show_layout(cr, &layout);
    } else if item == super::status::Item::Clock {
        // Seven-segment amber display. Inactive segments remain faintly visible.
        for (x, digit) in [9., 20., 38., 49.]
            .into_iter()
            .zip(label.chars().filter(|c| *c != ':'))
        {
            let mask = digit.to_digit(10).map_or(0x40, |n| {
                [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f][n as usize]
            });
            for (bit, (dx, y, angle)) in [
                (4., 7., 0.),
                (8., 10.5, PI / 2.),
                (8., 17.5, PI / 2.),
                (4., 21., 0.),
                (0., 17.5, PI / 2.),
                (0., 10.5, PI / 2.),
                (4., 14., 0.),
            ]
            .into_iter()
            .enumerate()
            {
                cr.save().unwrap();
                cr.translate(x + dx, y);
                cr.rotate(angle);
                let length = if angle == 0. { 3.8 } else { 3.3 };
                cr.move_to(-length, 0.);
                for (a, b) in [
                    (-length + 1., -1.),
                    (length - 1., -1.),
                    (length, 0.),
                    (length - 1., 1.),
                    (-length + 1., 1.),
                ] {
                    cr.line_to(a, b);
                }
                color(
                    cr,
                    if mask & (1 << bit) != 0 {
                        0xffc269
                    } else {
                        0x35312b
                    },
                );
                cr.fill().unwrap();
                cr.restore().unwrap();
            }
        }
        color(cr, 0xffc269);
        for y in [10., 16.] {
            plate(cr, 32., y, 2., 2., 0.4);
        }
    } else {
        let ink = match label {
            "不明" => 0xbfc5c7,
            "未接続" => 0xffb96a,
            _ => 0x87f1ca,
        };
        color(cr, ink);
        if label == "Wi-Fi" {
            cr.set_line_width(1.7);
            cr.set_line_cap(cairo::LineCap::Round);
            for radius in [5., 9.] {
                cr.arc(15., 19., radius, PI * 1.24, PI * 1.76);
                cr.stroke().unwrap();
            }
            plate(cr, 13.5, 17.5, 3., 3., 1.5);
        } else {
            color(cr, 0x060a0b);
            plate(cr, 9., 10., 8., 8., 4.);
            color(cr, ink);
            plate(cr, 10., 11., 6., 6., 3.);
            color(cr, 0xffffff);
            plate(cr, 11., 12., 2., 1., 0.5);
        }
        cr.save().unwrap();
        let left = if label == "Wi-Fi" { 23 } else { 17 };
        cr.translate(left as f64, 0.);
        color(cr, 0xe0f5ed);
        super::text(style, cr, crate::i18n::tr(label), 62 - left, 4, 20, true);
        cr.restore().unwrap();
    }
    cr.set_source_rgba(0.85, 0.94, 1., 0.07);
    plate(cr, 5., 5., 56., 8., 2.);
    cr.restore().unwrap();
}

pub(super) fn instrument(cr: &Context, face: crate::instruments::Face, width: i32) {
    use crate::instruments::Face;
    let small = width < 48;
    let steel = &[
        (0., 0xfff9e6),
        (0.19, 0x8d989c),
        (0.48, 0xd2d5ce),
        (0.85, 0x62696b),
        (1., 0x252a2d),
    ];
    let circle = |x, y, r| {
        cr.arc(x, y, r, 0., TAU);
        cr.fill().unwrap();
    };
    let line = |x, y, u, v, weight, c| {
        color(cr, c);
        cr.set_line_width(weight);
        cr.move_to(x, y);
        cr.line_to(u, v);
        cr.stroke().unwrap();
    };
    let text = |value: &str, y, size, c| {
        color(cr, c);
        cr.select_font_face(
            "DejaVu Sans Mono",
            cairo::FontSlant::Normal,
            cairo::FontWeight::Bold,
        );
        cr.set_font_size(size);
        let e = cr.text_extents(value).unwrap();
        cr.move_to(34. - e.width() / 2. - e.x_bearing(), y);
        cr.show_text(value).unwrap();
    };
    let hand = |turn: f64, length: f64, weight, c| {
        let (x, y) = (turn * TAU).sin_cos();
        line(
            34. - x * 3.,
            34. + y * 3.,
            34. + x * length,
            34. - y * length,
            weight,
            c,
        );
    };
    cr.save().unwrap();
    cr.set_line_cap(cairo::LineCap::Round);
    if let Face::Picker(sample) = face {
        let swatch = sample.map_or(0x829ca6, |[r, g, b]| u32::from_be_bytes([0, r, g, b]));
        color(cr, 0x192229);
        plate(cr, 4., 4., 60., 60., 3.);
        color(cr, swatch);
        plate(cr, 6., 6., 56., 56., 2.);
        let show_code = !small && sample.is_some();
        cr.save().unwrap();
        if show_code {
            cr.translate(7., 0.);
            cr.scale(0.8, 0.8);
        }
        // Glass tube, metal collar and rubber bulb, lit from the upper left.
        cr.translate(16., 48.);
        cr.rotate(-PI / 4.);
        line(1., 2., 31., 2., 8., 0x26313a);
        line(0., 0., 32., 0., 5., 0xf0f9fb);
        color(cr, 0x17212b);
        plate(cr, 4., -6., 31., 13., 3.);
        metal(cr, -5., 10., steel);
        plate(cr, 5., -5., 29., 10., 2.);
        line(0., 0., 17., 0., 2.5, 0x00789a);
        for x in [19., 23., 27.] {
            line(x, 1., x, 4., 1.2, 0x26323d);
        }
        metal(
            cr,
            -8.,
            16.,
            &[
                (0., 0x121820),
                (0.26, 0x647180),
                (0.55, 0x303946),
                (1., 0x0b1016),
            ],
        );
        plate(cr, 30., -8., 23., 16., 8.);
        color(cr, 0x121920);
        plate(cr, 28., -11., 7., 22., 2.);
        metal(cr, -10., 20., steel);
        plate(cr, 29., -10., 5., 20., 1.);
        cr.restore().unwrap();
        if let Some(rgb) = sample.filter(|_| !small) {
            color(cr, 0x12181c);
            plate(cr, 5., 46., 58., 17., 2.);
            text(&crate::picker::hex(rgb), 59., 12., 0xf7fafd);
        }
    } else if let Face::Drawer(open) = face {
        // Walnut index cabinet with a brass label holder and a steel pull.
        color(cr, 0x1b1410);
        plate(cr, 6., 8., 57., 54., 3.);
        metal(
            cr,
            6.,
            52.,
            &[(0., 0xe0ac72), (0.1, 0x956139), (1., 0x492717)],
        );
        plate(cr, 5., 6., 56., 53., 2.);
        for (y, h) in [(10., 18.), (31., 24.)] {
            color(cr, 0x281911);
            plate(cr, 8., y, 50., h, 1.);
            let top = if open && y > 30. {
                for (dy, paper) in [(2., 0xd8ab59), (5., 0xfff2c8), (8., 0xc39b58)] {
                    color(cr, paper);
                    plate(cr, 12., y + dy, 42., 10., 1.);
                }
                y + 11.
            } else {
                y + 1.
            };
            metal(
                cr,
                top,
                17.,
                &[
                    (0., 0xf3bc82),
                    (0.15, 0xb27543),
                    (0.8, 0x7f4022),
                    (1., 0x462816),
                ],
            );
            plate(
                cr,
                10.,
                top,
                46.,
                if open || y < 30. { 16. } else { 21. },
                1.,
            );
            for dy in [3., 6., 11.] {
                line(12., top + dy, 53., top + dy, 0.6, 0x93512c);
            }
            metal(
                cr,
                top + 2.,
                8.,
                &[(0., 0xffe4a0), (0.5, 0xcb9949), (1., 0x603b1e)],
            );
            plate(cr, 21., top + 2., 24., 8., 1.);
            color(cr, 0xffedbd);
            plate(cr, 24., top + 4., 18., 4., 0.);
            line(25., top + 13., 41., top + 13., 4., 0x442411);
            metal(cr, top + 10., 5., steel);
            plate(cr, 25., top + 10., 16., 5., 2.);
        }
    } else if let Face::Trash = face {
        // Brushed steel bin, recessed flutes and a raised lid.
        cr.save().unwrap();
        cr.translate(34., 0.);
        cr.rotate(-PI / 2.);
        metal(cr, -22., 44., steel);
        plate(cr, -58., -20., 40., 40., 5.);
        cr.restore().unwrap();
        for x in [21., 29., 37., 45.] {
            line(x, 25., x, 52., 3., 0x4c5661);
            line(x + 1., 25., x + 1., 52., 1., 0xdbe1de);
        }
        line(15., 20., 53., 20., 3., 0x242933);
        metal(cr, 7., 9., steel);
        plate(cr, 25., 6., 18., 9., 3.);
        metal(cr, 12., 9., steel);
        plate(cr, 10., 12., 48., 8., 3.);
    } else if let Face::KeepAwake(on) = face {
        metal(cr, 8., 43., steel);
        plate(cr, 5., 8., 58., 43., 4.);
        color(cr, 0x151d26);
        plate(cr, 8., 11., 52., 37., 2.);
        color(cr, if on { 0x255779 } else { 0x343a41 });
        plate(cr, 11., 14., 46., 31., 1.);
        let glow = if on { 0xffcd58 } else { 0x929ca5 };
        for i in 0..8 {
            let (x, y) = (i as f64 * PI / 4.).sin_cos();
            line(
                34. + 10. * x,
                29. + 10. * y,
                34. + 13. * x,
                29. + 13. * y,
                2.,
                glow,
            );
        }
        color(cr, glow);
        circle(34., 29., 7.);
        metal(cr, 50., 10., steel);
        plate(cr, 29., 51., 10., 8., 1.);
        plate(cr, 18., 57., 32., 4., 1.);
    } else if let Face::Calendar(date) = face {
        calendar(cr, date, small);
    } else if let Face::Clock(time) = face {
        cr.set_source_rgba(0., 0., 0., 0.48);
        circle(35., 36., 30.);
        metal(cr, 4., 60., steel);
        circle(34., 34., 30.);
        color(cr, 0x222830);
        circle(34., 34., 27.);
        metal(
            cr,
            8.,
            52.,
            &[(0., 0xb9b9af), (0.18, 0xfffbee), (1., 0xd5ccad)],
        );
        circle(34., 34., 25.);
        for i in 0..60 {
            if i % 5 != 0 && (small || width < 68) {
                continue;
            }
            let (x, y) = (i as f64 * TAU / 60.).sin_cos();
            let r = if i % 15 == 0 {
                17.
            } else if i % 5 == 0 {
                19.
            } else {
                21.5
            };
            line(
                34. + x * r,
                34. - y * r,
                34. + x * 23.,
                34. - y * 23.,
                if i % 5 == 0 { 2. } else { 0.7 },
                0x333334,
            );
        }
        if let Some(m) = time {
            hand(m as f64 / 720., 13., 4.5, 0x1d2532);
            hand(m as f64 / 60., 19., 2.6, 0x1d2532);
            color(cr, 0xac361c);
            circle(34., 34., 2.6);
        }
    } else {
        cr.set_source_rgba(0., 0., 0., 0.48);
        plate(cr, 5., 9., 60., 54., 5.);
        metal(cr, 6., 54., steel);
        plate(cr, 4., 6., 60., 54., 5.);
        color(cr, 0x12181c);
        plate(cr, 7., 9., 54., 47., 3.);
        metal(
            cr,
            10.,
            45.,
            &[(0., 0x0a1015), (0.55, 0x273438), (1., 0x10191f)],
        );
        plate(cr, 8., 10., 52., 45., 2.);
        match face {
            Face::Timer(s, ticking) => {
                let ink = if s == 0 {
                    0xff714e
                } else if ticking {
                    0x9ffaaf
                } else {
                    0xffcf69
                };
                if small {
                    text(&format!("{:02}", s / 60), 31., 24., ink);
                    text(&format!("{:02}", s % 60), 52., 24., ink);
                } else {
                    text("TIMER", 21., 9., 0xc5cfd1);
                    text(&format!("{:02}:{:02}", s / 60, s % 60), 40., 16., ink);
                    for i in 0..12 {
                        color(cr, if i * 5 < s % 60 { ink } else { 0x445052 });
                        plate(cr, 11. + 4. * i as f64, 46., 2.5, 4., 0.5);
                    }
                }
            }
            Face::Memory(percent, _) => {
                text(
                    "RAM",
                    if small { 28. } else { 22. },
                    if small { 16. } else { 13. },
                    0xc1d4d9,
                );
                if !small {
                    for i in 0..10 {
                        color(
                            cr,
                            if percent.is_some_and(|v| v > i * 10) {
                                if i >= 8 {
                                    0xff9f43
                                } else {
                                    0x78e1b4
                                }
                            } else {
                                0x374349
                            },
                        );
                        plate(cr, 10. + 5. * f64::from(i), 26., 3.5, 10., 0.5);
                    }
                }
                text(
                    &percent.map_or_else(|| "---".into(), |v| format!("{v}%")),
                    53.,
                    if small { 19. } else { 15. },
                    0xa6eed7,
                );
            }
            Face::Cpu(percent, _) => {
                if !small {
                    for i in 0..=16 {
                        let (x, y) = ((i as f64 - 8.) * 0.112).sin_cos();
                        let r = if i % 4 == 0 { 22. } else { 25. };
                        line(
                            34. + x * r,
                            42. - y * r,
                            34. + x * 28.,
                            42. - y * 28.,
                            1.6,
                            if i >= 13 { 0xff7551 } else { 0xdddcc0 },
                        );
                    }
                    if let Some(v) = percent {
                        let (x, y) = ((v as f64 - 50.) * 0.018).sin_cos();
                        line(34., 39., 34. + x * 25., 42. - y * 25., 1.8, 0xff9f43);
                    }
                    color(cr, 0xb5b6ad);
                    circle(34., 38., 2.5);
                } else {
                    text("CPU", 27., 15., 0xdddcc0);
                }
                let value = percent.map_or_else(|| "---".into(), |v| format!("{v}%"));
                text(&value, 53., if small { 20. } else { 14. }, 0xa6eed7);
            }
            _ => unreachable!(),
        }
    }
    if matches!(
        face,
        Face::Calendar(None)
            | Face::Clock(None)
            | Face::Cpu(_, false)
            | Face::Memory(_, false)
            | Face::Timer(_, false)
    ) {
        color(cr, 0x1e242a);
        circle(54., 54., 9.);
        color(cr, 0xffc458);
        cr.move_to(51., 49.);
        cr.line_to(59., 54.);
        cr.line_to(51., 59.);
        cr.fill().unwrap();
    }
    cr.restore().unwrap();
}

// A tear-off paper pad, with steel binding rings and an exposed page edge.
fn calendar(cr: &Context, date: Option<(i32, i32, i32)>, small: bool) {
    cr.set_source_rgba(0., 0., 0., 0.5);
    plate(cr, 8., 10., 55., 54., 3.);
    for i in (0..=2).rev() {
        color(cr, 0x756b56);
        plate(cr, 6., 8. + i as f64 * 2., 55., 51., 2.);
        color(cr, 0xdad1b9);
        plate(cr, 6., 8. + i as f64 * 2., 55., 50., 2.);
    }
    metal(
        cr,
        19.,
        39.,
        &[(0., 0xafa794), (0.14, 0xfffdf2), (1., 0xede5d0)],
    );
    plate(cr, 6., 18., 55., 40., 1.);
    metal(
        cr,
        6.,
        16.,
        &[(0., 0xe67453), (0.22, 0xc93728), (1., 0x831d19)],
    );
    plate(cr, 6., 6., 55., 16., 2.);
    for x in [13., 54.] {
        color(cr, 0x561a14);
        plate(cr, x - 3., 9., 6., 6., 3.);
        metal(
            cr,
            3.,
            10.,
            &[(0., 0x323b47), (0.28, 0xffffff), (1., 0x707881)],
        );
        plate(cr, x - 2., 3., 4., 10., 2.);
    }
    let Some((month, day, weekday)) = date else {
        return;
    };
    let en = crate::i18n::language() == "en";
    let month = if en {
        [
            "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
        ][month as usize - 1]
            .to_string()
    } else {
        format!("{month}月")
    };
    let week = if en {
        ["MON", "TUE", "WED", "THU", "FRI", "SAT", "SUN"]
    } else {
        [
            "月曜日",
            "火曜日",
            "水曜日",
            "木曜日",
            "金曜日",
            "土曜日",
            "日曜日",
        ]
    };
    let ink = match weekday {
        6 => 0x235295,
        7 => 0xb9251c,
        _ => 0x19212a,
    };
    let label = |s: &str, y: f64, size: i32, c| {
        let layout = super::functions::create_layout(cr);
        layout.set_font_description(Some(&super::pango::FontDescription::from_string(&format!(
            "Sans Bold {size}px"
        ))));
        layout.set_text(s);
        let (w, h) = layout.pixel_size();
        color(cr, c);
        cr.move_to((34. - w as f64 / 2.).round(), (y - h as f64 / 2.).round());
        super::functions::show_layout(cr, &layout);
    };
    label(&month, 14., 12, 0xfff9eb);
    label(
        &day.to_string(),
        if small { 40. } else { 34. },
        if small { 32 } else { 25 },
        ink,
    );
    if !small {
        label(week[weekday as usize - 1], 51., 11, ink);
    }
}
