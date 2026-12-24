//! One 24-unit drawing for compositor decorations, GTK and the settings preview.
use cairo::Context;
use std::{fs, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Standard,
    Maker,
    Next,
    Flat,
    Color,
}
impl Style {
    pub fn parse(key: &str) -> Self {
        match key {
            "maker" => Self::Maker,
            "next" => Self::Next,
            "flat" => Self::Flat,
            "color" => Self::Color,
            _ => Self::Standard,
        }
    }
}
#[derive(Clone, Copy, Hash, PartialEq, Eq, Debug)]
pub enum Button {
    Minimize,
    Maximize,
    Restore,
    Close,
}
const BUTTONS: [(Button, &str); 4] = [
    (Button::Minimize, "minimize"),
    (Button::Maximize, "maximize"),
    (Button::Restore, "restore"),
    (Button::Close, "close"),
];

fn blend(a: u32, b: u32, percent: u32) -> u32 {
    [0, 8, 16].into_iter().fold(0, |rgb, shift| {
        let x = (a >> shift) & 255u32;
        let y = (b >> shift) & 255u32;
        rgb | (((x * (100 - percent) + y * percent + 50) / 100) << shift)
    })
}

#[derive(Clone, Copy)]
pub struct Finish {
    face: u32,
    edge: u32,
    shadow: u32,
    ink: u32,
}
impl Finish {
    pub fn new([a, b, c, d, light, shadow]: [u32; 6], dark: bool, active: bool) -> Self {
        let base = if active {
            blend(a, b, 50)
        } else {
            blend(c, d, 50)
        };
        let face = blend(base, light, if dark { 10 } else { 57 });
        Self {
            face,
            edge: blend(face, light, if dark { 58 } else { 85 }),
            shadow: blend(base, shadow, 80),
            ink: if dark { 0xffffff } else { blend(shadow, 0, 70) },
        }
    }
}
pub fn draw(cr: &Context, style: Style, button: Button, finish: Finish) {
    let Finish {
        face,
        edge,
        shadow,
        ink,
    } = finish;
    let color = |c: u32| {
        let [r, g, b] = [16, 8, 0].map(|s| ((c >> s) & 255u32) as f64 / 255.);
        cr.set_source_rgb(r, g, b);
    };
    let square = |x: f64, y: f64, size: f64, c| {
        color(c);
        cr.rectangle(x, y, size, size);
        cr.fill().unwrap();
    };
    let bevel = |inset: f64, light, dark, face| {
        let size = 24. - 2. * inset;
        square(inset, inset, size, dark);
        square(inset, inset, size - 1., light);
        square(inset + 1., inset + 1., size - 2., face);
    };
    match style {
        Style::Standard => return,
        Style::Maker => {
            bevel(1., edge, shadow, face);
            bevel(2., blend(face, edge, 38), blend(face, shadow, 55), face);
            color(ink);
        }
        Style::Next => {
            bevel(1., shadow, edge, shadow);
            bevel(3., edge, blend(face, shadow, 48), face);
            color(ink);
        }
        Style::Flat => {
            square(
                2.,
                2.,
                20.,
                blend(face, if ink == 0xffffff { shadow } else { edge }, 32),
            );
            color(ink);
        }
        Style::Color => {
            let accent = match button {
                Button::Close => 0xf6766a,
                Button::Minimize => 0xf6c152,
                _ => 0x64cf86,
            };
            color(blend(accent, face, 22));
            cr.arc(12., 12., 10., 0., std::f64::consts::TAU);
            cr.fill().unwrap();
            color(0x25272b);
        }
    }
    cr.set_line_width(2.);
    match button {
        Button::Close => {
            cr.move_to(8., 8.);
            cr.line_to(16., 16.);
            cr.move_to(8., 16.);
            cr.line_to(16., 8.);
        }
        Button::Minimize => {
            cr.move_to(7., 15.);
            cr.line_to(17., 15.);
        }
        Button::Maximize => cr.rectangle(8., 8., 8., 8.),
        Button::Restore => {
            cr.set_line_width(1.5);
            cr.rectangle(7., 10., 7., 7.);
            cr.move_to(10., 9.);
            cr.line_to(10., 7.);
            cr.line_to(17., 7.);
            cr.line_to(17., 14.);
            cr.line_to(15., 14.);
        }
    }
    cr.stroke().unwrap();
}

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn png(path: &Path, style: Style, buttons: &[Button], finish: Finish) -> Result<()> {
    let image = cairo::ImageSurface::create(cairo::Format::ARgb32, 48 * buttons.len() as i32, 48)?;
    let cr = Context::new(&image)?;
    cr.scale(2., 2.);
    for &button in buttons {
        draw(&cr, style, button, finish);
        cr.translate(24., 0.);
    }
    image.write_to_png(&mut fs::File::create(path)?)?;
    Ok(())
}
pub fn previews() -> Result<tempfile::TempDir> {
    let dir = tempfile::tempdir()?;
    for palette in crate::design::palette::ALL {
        for (mode, colors) in [("dark", palette.dark), ("light", palette.light)] {
            let finish = Finish::new(colors, mode == "dark", true);
            for key in ["maker", "next", "flat", "color"] {
                png(
                    &dir.path().join(format!("{mode}-{}-{key}.png", palette.id)),
                    Style::parse(key),
                    &BUTTONS.map(|(b, _)| b),
                    finish,
                )?;
            }
        }
    }
    Ok(dir)
}

// GTK 4 paints the symbolic glyph on the image child. Keep the actual
// GtkWindowControls button (and its accessible action) intact.
fn rules(gtk4: bool) -> String {
    let mut css = String::new();
    for (_, name) in BUTTONS {
        let (window, class) = if name == "restore" {
            ("window.maximized ", "maximize")
        } else {
            ("window ", name)
        };
        if gtk4 {
            // Chrome samples a bare windowcontrols node for its own frame.
            // Only GTK controls with a real placement can fit our image border.
            let start = format!("{window}windowcontrols.start button.{class}");
            let end = format!("{window}windowcontrols.end button.{class}");
            css.push_str(&format!(
                r#"
{start} image, {end} image {{
  border: 12px solid transparent;
  border-image-source: url("{name}.png");
  border-image-slice: 50%;
  border-radius: 0;
  background: transparent;
  padding: 0; min-width: 0; min-height: 0;
  -gtk-icon-size: 0; -gtk-icon-filter: opacity(0);
}}
{start}:hover image, {end}:hover image {{ filter: brightness(1.15); }}
{start}:active image, {end}:active image {{ filter: brightness(0.8); }}
"#
            ));
        } else {
            let selector = format!("{window}.titlebar button.titlebutton:not(.appmenu).{class}");
            css.push_str(&format!(
                r#"
{selector}, {selector}:hover, {selector}:active, {selector}:backdrop {{
  background: transparent url("{name}.png") center center no-repeat;
  background-size: 24px 24px;
  min-width: 24px; min-height: 24px;
  border: none; border-radius: 0; box-shadow: none;
}}
{selector} image {{ opacity: 0; }}
{selector}:hover {{ opacity: 0.85; }}
{selector}:active {{ opacity: 0.65; }}
"#
            ));
        }
    }
    css
}

pub(crate) fn base_css(dir: &Path, theme: &str, version: &str, file: &str) -> Result<String> {
    let gtk4 = version == "4.0";
    let builtin = if gtk4 { "Default" } else { "Adwaita" };
    let fallback = format!("@import url(\"resource:///org/gtk/libgtk/theme/{builtin}/{file}\");\n");
    if matches!(theme, "Default" | "Adwaita") {
        return Ok(fallback);
    }
    let Some(folder) = [
        gio::glib::user_data_dir().join("themes"),
        gio::glib::home_dir().join(".themes"),
    ]
    .into_iter()
    .chain(
        gio::glib::system_data_dirs()
            .into_iter()
            .map(|p| p.join("themes")),
    )
    .map(|root| root.join(theme).join(format!("gtk-{version}")))
    .find(|p| p.join("gtk.css").is_file()) else {
        return Ok(fallback);
    };
    let file = if folder.join(file).is_file() {
        file
    } else {
        "gtk.css"
    };
    let resource = folder.join("gtk.gresource");
    if resource.is_file() {
        // Yaru stores CSS and relative images inside the theme resource.
        // GTK may unload the original resource when switching providers.
        let source = fs::read_to_string(folder.join(file))?;
        if let Some(key) = source
            .trim()
            .strip_prefix("@import url(\"resource://")
            .and_then(|s| s.strip_suffix("\");"))
        {
            let bundle = gio::Resource::load(&resource)?;
            let read = |key: &str| bundle.lookup_data(key, gio::ResourceLookupFlags::NONE);
            let css = String::from_utf8(read(key)?.to_vec())?;
            let base = key.rsplit_once('/').ok_or("invalid theme path")?.0;
            let assets = dir.join("assets");
            fs::create_dir(&assets)?;
            for name in css
                .split("url(\"assets/")
                .skip(1)
                .filter_map(|s| s.split('"').next())
            {
                if name.contains('/') || name.starts_with('.') {
                    continue;
                }
                let path = assets.join(name);
                if !path.exists() {
                    fs::write(path, read(&format!("{base}/assets/{name}"))?)?;
                }
            }
            return Ok(css);
        }
        std::os::unix::fs::symlink(resource, dir.join("gtk.gresource"))?;
    }
    let uri = gio::glib::filename_to_uri(folder.join(file), None)?;
    Ok(format!("@import url(\"{uri}\");\n"))
}

pub fn theme(style: Style, base: &str, dark: bool, finish: Finish) -> Result<tempfile::TempDir> {
    let dir = tempfile::Builder::new()
        .prefix("laterstep-buttons-")
        .tempdir()?;
    for version in ["3.0", "4.0"] {
        let folder = dir
            .path()
            .join(format!("themes/LaterStepButtons/gtk-{version}"));
        fs::create_dir_all(&folder)?;
        let file = if dark { "gtk-dark.css" } else { "gtk.css" };
        let mut css = base_css(&folder, base, version, file)?;
        css.push_str(&rules(version == "4.0"));
        for (button, name) in BUTTONS {
            png(
                &folder.join(format!("{name}.png")),
                style,
                &[button],
                finish,
            )?;
        }
        fs::write(folder.join(file), css)?;
    }
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gtk4_overlay_skips_unpositioned_browser_controls() {
        let css = rules(true);
        assert!(!css.contains("windowcontrols button"));
        for side in ["start", "end"] {
            for (window, button) in [
                ("window", "minimize"),
                ("window", "maximize"),
                ("window.maximized", "maximize"),
                ("window", "close"),
            ] {
                let selector = format!("{window} windowcontrols.{side} button.{button}");
                for state in ["", ":hover", ":active"] {
                    assert!(css.contains(&format!("{selector}{state} image")));
                }
            }
        }
    }

    #[test]
    fn glyphs_contrast_with_active_and_inactive_faces() {
        fn luminance(rgb: u32) -> f64 {
            let [r, g, b] = [16, 8, 0].map(|s| {
                let x = ((rgb >> s) & 255u32) as f64 / 255.;
                if x <= 0.04045 {
                    x / 12.92
                } else {
                    ((x + 0.055) / 1.055).powf(2.4)
                }
            });
            0.2126 * r + 0.7152 * g + 0.0722 * b
        }
        for palette in crate::design::palette::ALL {
            for (dark, colors) in [(true, palette.dark), (false, palette.light)] {
                let active = Finish::new(colors, dark, true);
                let inactive = Finish::new(colors, dark, false);
                assert_ne!(active.face, inactive.face);
                for finish in [active, inactive] {
                    let a = luminance(finish.face);
                    let b = luminance(finish.ink);
                    assert!(
                        (a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5,
                        "{}",
                        palette.id
                    );
                }
            }
        }
    }
    #[test]
    fn styles_have_distinct_previews_and_window_states() {
        assert_eq!(Style::parse("unknown"), Style::Standard);
        let samples = previews().unwrap();
        let mut seen = std::collections::HashSet::new();
        for key in ["maker", "next", "flat", "color"] {
            for palette in crate::design::palette::ALL {
                for mode in ["dark", "light"] {
                    assert!(seen.insert(
                        fs::read(
                            samples
                                .path()
                                .join(format!("{mode}-{}-{key}.png", palette.id))
                        )
                        .unwrap()
                    ));
                }
            }
            for dark in [false, true] {
                let dir = theme(
                    Style::parse(key),
                    "Default",
                    dark,
                    Finish::new(
                        if dark {
                            crate::design::palette::ALL[0].dark
                        } else {
                            crate::design::palette::ALL[0].light
                        },
                        dark,
                        true,
                    ),
                )
                .unwrap();
                let root = dir.path().to_owned();
                for version in ["3.0", "4.0"] {
                    let base = root.join(format!("themes/LaterStepButtons/gtk-{version}"));
                    let css = fs::read_to_string(base.join(if dark {
                        "gtk-dark.css"
                    } else {
                        "gtk.css"
                    }))
                    .unwrap();
                    assert!(css.contains("window.maximized"));
                    let mut images = std::collections::HashSet::new();
                    for (_, name) in BUTTONS {
                        let file = format!("{name}.png");
                        assert!(css.contains(&file));
                        assert!(images.insert(fs::read(base.join(file)).unwrap()));
                    }
                }
                drop(dir);
                assert!(!root.exists());
            }
        }
    }
}
