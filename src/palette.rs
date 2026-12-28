//! Shared by the compositor and the external GTK editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub id: &'static str,
    name: &'static str,
    // Active top/bottom, inactive top/bottom, bevel light/shadow.
    pub dark: [u32; 6],
    pub light: [u32; 6],
}

const TEAL: Palette = Palette {
    id: "teal",
    name: "ティール",
    dark: [0x2e8c8f, 0x0a4754, 0x617087, 0x2f394a, 0xbdccdb, 0x0e121c],
    light: [0x348b90, 0x155460, 0xf2f7fc, 0xb0bfcf, 0xffffff, 0x425766],
};

pub fn tile_colors(dark: bool) -> [u32; 6] {
    let [a, b, _, _, light, shadow] = TEAL.dark;
    let [_, _, c, d, _, _] = if dark { TEAL.dark } else { TEAL.light };
    [a, b, c, d, light, shadow]
}

pub static ALL: &[Palette] = &[
    TEAL,
    Palette {
        id: "graphite",
        name: "グラファイト",
        dark: [0x767b81, 0x292c30, 0x575a60, 0x25272b, 0xcbcdd0, 0x101113],
        light: [0x81858b, 0x404347, 0xf7f7f7, 0xbcbec1, 0xffffff, 0x4d5055],
    },
    Palette {
        id: "navy",
        name: "ネイビー",
        dark: [0x446eaa, 0x152e58, 0x586987, 0x28334a, 0xbacbe7, 0x0a1122],
        light: [0x547fb8, 0x1d406e, 0xf1f6ff, 0xadbfdd, 0xffffff, 0x374968],
    },
    Palette {
        id: "forest",
        name: "フォレスト",
        dark: [0x518356, 0x1b442f, 0x5d7168, 0x2b3933, 0xc3d8c9, 0x0b1811],
        light: [0x598d60, 0x285034, 0xf3f9f0, 0xb1c8b7, 0xffffff, 0x42594b],
    },
    Palette {
        id: "bordeaux",
        name: "ボルドー",
        dark: [0xa45267, 0x511d35, 0x76616b, 0x3d2d37, 0xdfc2cd, 0x200d15],
        light: [0xb36278, 0x652039, 0xfff5f7, 0xd6b9c3, 0xffffff, 0x654450],
    },
];

pub fn find(id: &str) -> Option<&'static Palette> {
    ALL.iter().find(|p| p.id == id)
}

impl Palette {
    pub fn pin_colors(&self, dark: bool) -> [u32; 6] {
        // Tint the neutral face with the accent while keeping a distinct drag highlight.
        let [a, b, c, d, light, shadow] = if dark { self.dark } else { self.light };
        let tint = |base: u32, accent: u32| {
            [0, 8, 16].into_iter().fold(0u32, |color, shift| {
                let channel = |rgb: u32| (rgb >> shift) & 255u32;
                color | (((2 * channel(base) + channel(accent)) / 3) << shift)
            })
        };
        [a, b, tint(c, a), tint(d, b), light, shadow]
    }
}

pub fn catalog() -> String {
    use std::fmt::Write;
    let mut output = String::new();
    for p in ALL {
        writeln!(output, "{} {}{}", p.id, p.name, p.preview()).unwrap();
    }
    output
}

pub(crate) fn blend(a: u32, b: u32, percent: u32) -> u32 {
    [0, 8, 16].into_iter().fold(0, |rgb, shift| {
        let x = (a >> shift) & 255u32;
        let y = (b >> shift) & 255u32;
        rgb | (((x * (100 - percent) + y * percent + 50) / 100) << shift)
    })
}

pub fn parse_rgb(value: &str) -> Option<u32> {
    (value.len() == 6 && value.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| u32::from_str_radix(value, 16).ok())
        .flatten()
}

pub fn luminance(rgb: u32) -> f64 {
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

pub fn ink(rgb: u32) -> u32 {
    if luminance(rgb) > 0.179 {
        0
    } else {
        0xffffff
    }
}

pub fn custom([dark, light]: [u32; 2]) -> Palette {
    fn derive(base: u32, dark: bool) -> [u32; 6] {
        let tint = |other, percent| blend(base, other, percent);
        // Keep both ends on the same side of the black/white contrast threshold.
        let (a, b) = if ink(base) == 0 {
            let bottom = tint(0, 12);
            (
                tint(0xffffff, 24),
                if ink(bottom) == 0 { bottom } else { base },
            )
        } else {
            let top = tint(0xffffff, 12);
            (if ink(top) != 0 { top } else { base }, tint(0, 26))
        };
        let (c, d) = if dark {
            (tint(0x404858, 85), tint(0x222730, 89))
        } else {
            (tint(0xffffff, 93), tint(0xc5cbd5, 84))
        };
        [a, b, c, d, tint(0xffffff, 72), tint(0, 80)]
    }
    Palette {
        id: "custom",
        name: "カスタム",
        dark: derive(dark, true),
        light: derive(light, false),
    }
}

impl Palette {
    pub fn preview(&self) -> String {
        use std::fmt::Write;
        let mut out = String::new();
        for colors in [
            self.dark,
            self.light,
            self.pin_colors(true),
            self.pin_colors(false),
        ] {
            for c in colors {
                write!(out, " {c:06x}").unwrap();
            }
        }
        if self.id == "custom" {
            for c in [self.dark[0], self.light[0]] {
                write!(out, " {:06x}", ink(c)).unwrap();
            }
        }
        out
    }
}

#[test]
fn custom_contrast_at_both_ends() {
    for r in (0..=255).step_by(17) {
        for g in (0..=255).step_by(17) {
            for b in (0..=255).step_by(17) {
                let base = (r << 16) | (g << 8) | b;
                let p = custom([base, base]);
                for colors in [p.dark, p.light] {
                    let [a, b, _, _, light, shadow] = colors;
                    assert_ne!(a, b);
                    assert!(luminance(light) > luminance(shadow));
                    let text = luminance(ink(a));
                    for end in [a, b] {
                        let bg = luminance(end);
                        assert!((text.max(bg) + 0.05) / (text.min(bg) + 0.05) >= 4.5);
                    }
                }
            }
        }
    }
}
