//! Desktop preferences shared by the GTK editor and the compositor.
use crate::workspace;
use gio::glib::{self, KeyFile};
use pangocairo::pango;

#[path = "palette.rs"]
pub mod palette;

const STYLE_LEN: usize = 17;
const KEYS: [&str; STYLE_LEN] = [
    "Mode",
    "Theme",
    "Font",
    "FontSize",
    "Icons",
    "Cursor",
    "CursorSize",
    "DarkPalette",
    "LightPalette",
    "Gradient",
    "DarkPinPalette",
    "LightPinPalette",
    "PinFill",
    "DarkAccent",
    "LightAccent",
    "IconSize",
    "TextScale",
];
const DEFAULTS: [&str; STYLE_LEN] = [
    "dark",
    "Yaru-prussiangreen",
    "Sans",
    "10",
    "Yaru",
    "Yaru",
    "24",
    "teal",
    "teal",
    "true",
    "classic",
    "classic",
    "vertical",
    "286e99",
    "794fa0",
    "68",
    "100",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Style {
    pub dark: bool,
    pub theme: String,
    pub font: String,
    pub size: i32,
    pub icons: String,
    pub cursor: String,
    pub pixels: i32,
    pub dark_palette: palette::Palette,
    pub light_palette: palette::Palette,
    pub accents: [u32; 2],
    pub gradient: bool,
    pub dark_pin: Option<palette::Palette>,
    pub light_pin: Option<palette::Palette>,
    pub pin_fill: &'static str,
    pub icon_size: i32,
    pub text_scale: i32,
}
impl Style {
    pub fn scaled_font(&self, size: i32) -> pango::FontDescription {
        let mut font = pango::FontDescription::from_string(&format!("{} Bold", self.font));
        font.set_size(size * pango::SCALE * self.text_scale / 100);
        font
    }

    pub fn custom_ink(&self) -> Option<u32> {
        let p = if self.dark {
            self.dark_palette
        } else {
            self.light_palette
        };
        (p.id == "custom").then(|| palette::ink(self.colors()[0]))
    }
    pub fn colors(&self) -> [u32; 6] {
        if self.dark {
            self.dark_palette.dark
        } else {
            self.light_palette.light
        }
    }
    pub fn pin_colors(&self) -> [u32; 6] {
        match (self.dark, self.dark_pin, self.light_pin) {
            (true, Some(p), _) => p.pin_colors(true),
            (false, _, Some(p)) => p.pin_colors(false),
            _ => palette::tile_colors(self.dark),
        }
    }

    fn parse(values: [&str; STYLE_LEN]) -> Option<Self> {
        let [mode, theme, font, size, icons, cursor, pixels, dark, light, gradient, dark_pin, light_pin, pin_fill, dark_accent, light_accent, icon_size, text_scale] =
            values;
        let icon_size: i32 = icon_size.parse().ok()?;
        if icon_size != 68 && (!(24..=256).contains(&icon_size) || icon_size % 8 != 0) {
            return None;
        }
        if values.iter().any(|s| {
            s.trim().is_empty()
                || s.len() > 100
                || s.starts_with('.')
                || !s.chars().all(|c| c.is_alphanumeric() || " ._-".contains(c))
        }) {
            return None;
        }
        let accents = [
            palette::parse_rgb(dark_accent)?,
            palette::parse_rgb(light_accent)?,
        ];
        let lookup = |id: &str| {
            if id == "custom" {
                Some(palette::custom(accents))
            } else {
                palette::find(id).copied()
            }
        };
        let pin = |id: &str| match id {
            "classic" => Some(None),
            _ => lookup(id).map(Some),
        };
        Some(Self {
            dark_pin: pin(dark_pin)?,
            light_pin: pin(light_pin)?,
            pin_fill: ["vertical", "horizontal", "diagonal", "solid"]
                .into_iter()
                .find(|v| *v == pin_fill)?,
            dark: match mode {
                "dark" => true,
                "light" => false,
                _ => return None,
            },
            accents,
            dark_palette: lookup(dark)?,
            light_palette: lookup(light)?,
            icon_size,
            text_scale: text_scale
                .parse()
                .ok()
                .filter(|v| (100..=150).contains(v))?,
            gradient: gradient.parse().ok()?,
            theme: theme.into(),
            font: font.into(),
            icons: icons.into(),
            cursor: cursor.into(),
            size: size.parse().ok().filter(|v| (8..=16).contains(v))?,
            pixels: pixels.parse().ok().filter(|v| (12..=96).contains(v))?,
        })
    }
    fn fields(&self) -> [String; STYLE_LEN] {
        [
            if self.dark { "dark" } else { "light" }.into(),
            self.theme.clone(),
            self.font.clone(),
            self.size.to_string(),
            self.icons.clone(),
            self.cursor.clone(),
            self.pixels.to_string(),
            self.dark_palette.id.into(),
            self.light_palette.id.into(),
            self.gradient.to_string(),
            self.dark_pin.map_or("classic", |p| p.id).into(),
            self.light_pin.map_or("classic", |p| p.id).into(),
            self.pin_fill.into(),
            format!("{:06x}", self.accents[0]),
            format!("{:06x}", self.accents[1]),
            self.icon_size.to_string(),
            self.text_scale.to_string(),
        ]
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wall {
    pub mode: String,
    pub first: u32,
    pub last: u32,
    pub path: String,
}
impl Wall {
    pub fn image(&self) -> bool {
        matches!(
            self.mode.as_str(),
            "fit" | "fill" | "stretch" | "center" | "tile"
        )
    }
    fn parse(text: &str) -> Option<Self> {
        let mut parts = text.splitn(4, '|');
        let mode = parts.next()?;
        let color = |s: &str| {
            (s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                .then(|| u32::from_str_radix(s, 16).unwrap())
        };
        let wall = Self {
            mode: mode.into(),
            first: color(parts.next()?)?,
            last: color(parts.next()?)?,
            path: parts.next()?.into(),
        };
        if wall.path.chars().any(char::is_control) || wall.path.len() > 4096 {
            return None;
        }
        if wall.image() {
            if !std::path::Path::new(&wall.path).is_absolute() {
                return None;
            }
        } else if !matches!(
            mode,
            "auto" | "solid" | "horizontal" | "vertical" | "diagonal"
        ) {
            return None;
        }
        Some(wall)
    }
    fn encode(&self) -> String {
        format!(
            "{}|{:06x}|{:06x}|{}",
            self.mode, self.first, self.last, self.path
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Design {
    pub style: Style,
    pub lock_wall: Wall,
    common: Wall,
    spaces: [Option<Wall>; workspace::COUNT],
}
impl Design {
    pub fn load(file: &KeyFile) -> Result<Self, &'static str> {
        let mut values: [String; STYLE_LEN] = std::array::from_fn(|i| {
            file.string("Appearance", KEYS[i])
                .map(|s| s.to_string())
                .unwrap_or_else(|_| DEFAULTS[i].into())
        });
        // Preserve the other preferences from the former scheduled mode.
        if values[0] == "auto" {
            values[0] = DEFAULTS[0].into();
        }
        let read = |name: &str| {
            file.string("Background", name)
                .ok()
                .and_then(|s| Wall::parse(&s))
        };
        Ok(Self {
            style: Style::parse(values.each_ref().map(String::as_str)).ok_or(
                "Invalid appearance name, mode, palette, gradient, font size (8..16) cursor size (12..96) icon size (24..256) or text scale (100..150)",
            )?,
            lock_wall: read("LockScreen").filter(|w|matches!(w.mode.as_str(),"solid"|"fill")).unwrap_or_else(||Wall::parse("solid|142431|142431|").unwrap()),
            common: read("Default").unwrap_or_else(|| Wall::parse("auto|172430|426880|").unwrap()),
            spaces: std::array::from_fn(|i| read(&format!("Workspace{}", i + 1))),
        })
    }
    pub fn wall(&self, index: usize) -> &Wall {
        self.spaces[index].as_ref().unwrap_or(&self.common)
    }
    pub fn write(&self, file: &KeyFile) {
        let _ = file.remove_key("Appearance", "SettingsMode");
        for (key, val) in KEYS.into_iter().zip(self.style.fields()) {
            file.set_string("Appearance", key, &val);
        }
        file.set_string("Background", "LockScreen", &self.lock_wall.encode());
        file.set_string("Background", "Default", &self.common.encode());
        for (i, wall) in self.spaces.iter().enumerate() {
            let key = format!("Workspace{}", i + 1);
            if let Some(w) = wall {
                file.set_string("Background", &key, &w.encode());
            } else {
                let _ = file.remove_key("Background", &key);
            }
        }
    }
    pub fn wire(&self) -> String {
        let mut lines = self.style.fields().to_vec();
        lines.push(self.common.encode());
        lines.extend(
            self.spaces
                .iter()
                .map(|w| w.as_ref().map(Wall::encode).unwrap_or_default()),
        );
        lines.push(self.lock_wall.encode());
        glib::base64_encode(lines.join("\n").as_bytes()).into()
    }
    pub fn edited(&self, encoded: &str) -> Option<Self> {
        let data = String::from_utf8(glib::base64_decode(encoded)).ok()?;
        let lines: Vec<_> = data.split('\n').collect();
        if lines.len() != STYLE_LEN + 2 + workspace::COUNT {
            return None;
        }
        let mut next = Self {
            style: Style::parse(lines[..STYLE_LEN].try_into().ok()?)?,
            lock_wall: Wall::parse(lines.last()?)?,
            common: Wall::parse(lines[STYLE_LEN])?,
            spaces: Default::default(),
        };
        for (slot, text) in next.spaces.iter_mut().zip(&lines[STYLE_LEN + 1..]) {
            if !text.is_empty() {
                *slot = Some(Wall::parse(text)?);
            }
        }
        if !matches!(next.lock_wall.mode.as_str(), "solid" | "fill") {
            return None;
        }
        if next.lock_wall.image() && next.lock_wall.path != self.lock_wall.path {
            crate::wallpaper::info(&next.lock_wall.path)?;
        }
        // A removed wallpaper must not prevent unrelated preferences being saved.
        for (new, old) in std::iter::once((&next.common, Some(&self.common))).chain(
            next.spaces
                .iter()
                .zip(&self.spaces)
                .filter_map(|(n, o)| Some((n.as_ref()?, o.as_ref()))),
        ) {
            if new.image() && Some(new) != old {
                crate::wallpaper::info(&new.path)?;
            }
        }
        Some(next)
    }
}

#[test]
fn appearance_and_wallpaper_round_trip() {
    let f = KeyFile::new();
    let original = Design::load(&f).unwrap();
    assert_eq!(original.style.fields(), DEFAULTS);
    let mut changed = original.clone();
    assert_eq!(original.lock_wall.encode(), "solid|142431|142431|");
    changed.lock_wall = Wall::parse("fill|123456|123456|/dev/null/missing.png").unwrap();
    assert!(original.edited(&changed.wire()).is_none());
    assert_eq!(changed.edited(&changed.wire()), Some(changed.clone()));
    changed.lock_wall = Wall::parse("fit|123456|123456|/dev/null/missing.png").unwrap();
    assert!(changed.edited(&changed.wire()).is_none());
    changed.lock_wall = Wall::parse("solid|123456|123456|").unwrap();
    changed.style.dark = false;
    changed.style.font = "Noto Sans CJK JP".into();
    changed.style.text_scale = 127;
    changed.common = Wall::parse("horizontal|012345|abcdef|").unwrap();
    changed.spaces[1] = Wall::parse("fit|123456|789abc|/dev/null/missing.png");
    assert!(original.edited(&changed.wire()).is_none());
    changed.spaces[1] = Wall::parse("solid|aabbcc|112233|").into();
    assert_eq!(original.edited(&changed.wire()), Some(changed.clone()));
    changed.write(&f);
    assert_eq!(Design::load(&f).unwrap(), changed);
    assert_eq!(changed.wall(0), changed.wall(3));
    assert_eq!(changed.wall(1).first, 0xaabbcc);
    original.write(&f);
    assert_eq!(Design::load(&f).unwrap(), original);
    assert!(Wall::parse("solid|123|deadbe|").is_none());
    assert!(Wall::parse("fit|123456|789abc|relative.png").is_none());
    changed.style.text_scale = 151;
    assert!(original.edited(&changed.wire()).is_none());
    changed.style.text_scale = 127;
    changed.style.size = 17;
    assert!(original.edited(&changed.wire()).is_none());
    changed.style.size = 10;
    changed.style.icons = "../Yaru".into();
    assert!(original.edited(&changed.wire()).is_none());
}

#[test]
fn palette_settings_round_trip_and_validate() {
    let f = KeyFile::new();
    let original = Design::load(&f).unwrap();
    assert_eq!(palette::ALL.len(), 5);
    for p in palette::ALL {
        for dark in [false, true] {
            for gradient in [false, true] {
                let mut next = original.clone();
                next.style.dark = dark;
                next.style.gradient = gradient;
                if dark {
                    next.style.dark_palette = *p;
                } else {
                    next.style.light_palette = *p;
                }
                assert_eq!(next.style.colors(), if dark { p.dark } else { p.light });
                assert_eq!(original.edited(&next.wire()), Some(next.clone()));
                next.write(&f);
                assert_eq!(Design::load(&f).unwrap(), next);
            }
        }
    }
    for key in [
        "DarkPalette",
        "LightPalette",
        "Gradient",
        "DarkPinPalette",
        "LightPinPalette",
        "PinFill",
    ] {
        original.write(&f);
        f.set_string("Appearance", key, "unknown");
        assert!(Design::load(&f).is_err());
    }
}

#[test]
fn migrate_scheduled_appearance() {
    let file = KeyFile::new();
    for (key, value) in [
        ("Mode", "auto"),
        ("SettingsMode", "auto"),
        ("TextScale", "120"),
        ("LightPalette", "bordeaux"),
    ] {
        file.set_string("Appearance", key, value);
    }
    let d = Design::load(&file).unwrap();
    assert!(d.style.dark);
    assert_eq!(d.style.text_scale, 120);
    assert_eq!(d.style.light_palette.id, "bordeaux");
    d.write(&file);
    assert_eq!(file.string("Appearance", "Mode").unwrap(), "dark");
    assert!(!file.has_key("Appearance", "SettingsMode").unwrap());
}

#[test]
fn custom_palette_modes_and_pins() {
    let file = KeyFile::new();
    for (key, value) in [
        ("DarkPalette", "custom"),
        ("LightPalette", "custom"),
        ("DarkAccent", "FFEC44"),
        ("LightAccent", "220044"),
        ("LightPinPalette", "custom"),
    ] {
        file.set_string("Appearance", key, value);
    }
    let mut design = Design::load(&file).unwrap();
    assert_eq!(design.style.custom_ink(), Some(0));
    assert_eq!(design.style.pin_colors(), palette::tile_colors(true));
    design.style.dark = false;
    assert_eq!(design.style.custom_ink(), Some(0xffffff));
    assert_eq!(
        design.style.pin_colors(),
        palette::custom([0xffec44, 0x220044]).pin_colors(false)
    );
    assert_eq!(design.edited(&design.wire()), Some(design.clone()));
    design.write(&file);
    assert_eq!(Design::load(&file).unwrap(), design);
    for invalid in ["123", "+12345", "12345g", "ff000000", "１２３"] {
        file.set_string("Appearance", "DarkAccent", invalid);
        assert!(Design::load(&file).is_err());
    }
}
