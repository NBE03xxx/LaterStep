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
        write!(output, "{} {}", p.id, p.name).unwrap();
        for c in p
            .dark
            .into_iter()
            .chain(p.light)
            .chain(p.pin_colors(true))
            .chain(p.pin_colors(false))
        {
            write!(output, " {c:06x}").unwrap();
        }
        output.push('\n');
    }
    output
}
