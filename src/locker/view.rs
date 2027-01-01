use crate::design::{
    palette::{blend, find, luminance, parse_rgb},
    Style,
};
use crate::i18n::tr;
use pangocairo::pango;

// Pass only resolved colors to the private client. No settings or wallpaper access.
pub(crate) fn theme(style: &Style) -> String {
    let pin = if style.dark {
        style.dark_pin
    } else {
        style.light_pin
    };
    let [_, _, top, bottom, light, shadow] = pin
        .unwrap_or(*find("graphite").unwrap())
        .pin_colors(style.dark);
    let fill = if style.gradient {
        style.pin_fill
    } else {
        "solid"
    };
    let accent = style.colors()[0];
    format!(
        "{fill},{top:06x},{bottom:06x},{light:06x},{shadow:06x},{accent:06x},{}",
        if style.dark { "dark" } else { "light" }
    )
}

pub(super) struct Panel {
    fill: &'static str,
    top: u32,
    bottom: u32,
    light: u32,
    shadow: u32,
    accent: u32,
    dark: bool,
}
impl Panel {
    pub(super) fn parse(value: &str) -> Option<Self> {
        let [fill, top, bottom, light, shadow, accent, mode]: [&str; 7] =
            value.split(',').collect::<Vec<_>>().try_into().ok()?;
        let fill = ["vertical", "horizontal", "diagonal", "solid"]
            .into_iter()
            .find(|f| *f == fill)?;
        let dark = match mode {
            "dark" => true,
            "light" => false,
            _ => return None,
        };
        // Keep even very bright custom tints legible across the entire face.
        let face = |hex| {
            let mut color = parse_rgb(hex)?;
            while if dark {
                luminance(color) > 0.145
            } else {
                luminance(color) < 0.42
            } {
                color = blend(color, if dark { 0 } else { 0xffffff }, 10);
            }
            Some(color)
        };
        Some(Self {
            fill,
            top: face(top)?,
            bottom: face(bottom)?,
            light: parse_rgb(light)?,
            shadow: parse_rgb(shadow)?,
            accent: parse_rgb(accent)?,
            dark,
        })
    }

    pub(super) fn draw(
        &self,
        w: i32,
        h: i32,
        now: &gio::glib::DateTime,
        user: &str,
        count: usize,
        checking: bool,
        failed: bool,
        caps: bool,
    ) -> Result<cairo::ImageSurface, cairo::Error> {
        let img = cairo::ImageSurface::create(cairo::Format::ARgb32, w, h)?;
        let cr = cairo::Context::new(&img)?;
        cr.translate(w as f64 / 2., h as f64 / 2.);
        let scale = (w as f64 / 420.).min(h as f64 / 420.).min(1.);
        cr.scale(scale, scale);
        let color = |v: u32| {
            cr.set_source_rgb(
                (v >> 16) as f64 / 255.,
                ((v >> 8) & 255) as f64 / 255.,
                (v & 255) as f64 / 255.,
            )
        };
        let rect = |x: f64, y: f64, a: f64, b: f64, c: u32| {
            color(c);
            cr.rectangle(x, y, a, b);
            cr.fill()
        };
        let label = |s: &str, y: f64, size: f64, bold: bool, tint: u32| {
            let l = pangocairo::functions::create_layout(&cr);
            let mut font = pango::FontDescription::from_string("Sans");
            font.set_absolute_size(size * pango::SCALE as f64);
            if bold {
                font.set_weight(pango::Weight::Bold);
            }
            l.set_font_description(Some(&font));
            l.set_text(s);
            l.set_width(320 * pango::SCALE);
            l.set_ellipsize(pango::EllipsizeMode::End);
            l.set_alignment(pango::Alignment::Center);
            cr.move_to(-160., y - l.pixel_size().1 as f64 / 2.);
            color(tint);
            pangocairo::functions::show_layout(&cr, &l);
        };
        let (ink, field, field_ink, warning, error) = if self.dark {
            (0xffffff, 0x15181c, 0xf4f6fa, 0xffdc83, 0xffbcaf)
        } else {
            (0x101217, 0xfafafa, 0x15181c, 0x502900, 0x680016)
        };
        let muted = blend(ink, self.bottom, 12);
        let accent = blend(self.accent, ink, 32);
        // Raised square face with the same light direction and fill as a Dock pin.
        cr.save()?;
        cr.translate(-185., -185.);
        crate::shell::fill_source(&cr, 370, 370, self.top, self.bottom, self.fill);
        cr.rectangle(0., 0., 370., 370.);
        cr.fill()?;
        cr.restore()?;
        rect(-185., -185., 370., 2., self.light)?;
        rect(-185., -183., 2., 368., self.light)?;
        rect(-185., 182., 370., 3., self.shadow)?;
        rect(182., -185., 3., 370., self.shadow)?;
        label(&now.format("%H:%M").unwrap(), -119., 54., false, ink);
        label(
            &now.format(tr("%m月%d日")).unwrap(),
            -69.,
            16.,
            false,
            muted,
        );
        rect(-146., -39., 292., 1., self.shadow)?;
        rect(-146., -38., 292., 1., self.light)?;
        label(user, -9., 20., true, ink);
        // Recess the field and keep the focus stripe visible even on a custom face.
        rect(-148., 14., 296., 52., self.light)?;
        rect(-148., 14., 295., 51., self.shadow)?;
        rect(-146., 16., 292., 48., field)?;
        rect(-146., 61., 292., 3., if failed { error } else { accent })?;
        if count == 0 {
            label(
                if checking {
                    tr("認証中…")
                } else {
                    tr("パスワード")
                },
                39.,
                16.,
                false,
                blend(field_ink, field, 18),
            );
        } else {
            label(&"●".repeat(count.min(18)), 39., 14., false, field_ink);
        }
        if !checking {
            label(
                if failed {
                    tr("認証に失敗しました。再入力してください")
                } else {
                    tr("パスワードを入力して Enter で解除")
                },
                89.,
                14.,
                false,
                if failed { error } else { ink },
            );
        }
        if caps {
            label(tr("Caps Lock が有効です"), 120., 14., true, warning);
        }
        label("LaterStep", 155., 12., true, muted);
        Ok(img)
    }
}

#[test]
fn lock_panel_tracks_pin_and_mode() {
    use crate::design::{palette, Design};
    let mut style = Design::load(&gio::glib::KeyFile::new()).unwrap().style;
    let panel = |s: &Style| Panel::parse(&theme(s)).unwrap();
    let base = panel(&style);
    assert_eq!(base.top, find("graphite").unwrap().pin_colors(true)[2]);
    assert!(Panel::parse("invalid").is_none());
    for dark in [true, false] {
        style.dark = dark;
        for (i, fill) in ["vertical", "horizontal", "diagonal", "solid"]
            .into_iter()
            .enumerate()
        {
            style.pin_fill = fill;
            let p = if i == 0 {
                None
            } else if i == 1 {
                find("forest").copied()
            } else {
                Some(palette::custom([0xffffff, 0]))
            };
            style.dark_pin = p;
            style.light_pin = p;
            let v = panel(&style);
            assert_eq!(v.fill, fill);
            assert_eq!(v.dark, dark);
            for rgb in [v.top, v.bottom] {
                assert!(if dark {
                    luminance(rgb) <= 0.145
                } else {
                    luminance(rgb) >= 0.42
                });
            }
            let now = gio::glib::DateTime::now_local().unwrap();
            let mut img = v
                .draw(420, 420, &now, "tester", 0, false, i == 1, i == 1)
                .unwrap();
            let stride = img.stride() as usize;
            let bytes = img.data().unwrap();
            let pixel = |x: usize, y: usize| {
                let start = y * stride + x * 4;
                u32::from_ne_bytes(bytes[start..start + 4].try_into().unwrap())
            };
            assert_eq!(pixel(0, 0), 0);
            assert_eq!(pixel(25, 100), 0xff000000 | v.light);
            assert_eq!(pixel(394, 100), 0xff000000 | v.shadow);
            let corner = pixel(36, 36);
            assert_eq!(
                corner != pixel(381, 36),
                matches!(fill, "horizontal" | "diagonal")
            );
            assert_eq!(
                corner != pixel(36, 381),
                matches!(fill, "vertical" | "diagonal")
            );
        }
    }
    style.gradient = false;
    style.pin_fill = "vertical";
    assert_eq!(panel(&style).fill, "solid");
}
