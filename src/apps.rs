//! Desktop entries shared by the application menu and the Dock.
use crate::{appearance, pins};
use gio::prelude::*;

pub const GROUPS: &[(&str, &str)] = &[
    ("", "すべて"),
    ("Network", "インターネット"),
    ("Office", "オフィス"),
    ("Development", "開発"),
    ("Graphics", "グラフィックス"),
    ("AudioVideo", "サウンドとビデオ"),
    ("Game", "ゲーム"),
    ("Education", "教育"),
    ("Science", "科学"),
    ("Settings", "設定"),
    ("System", "システム"),
    ("Utility", "アクセサリー"),
    ("Other", "その他"),
];
fn groups(raw: &str) -> u16 {
    let mut bits = 0;
    for name in raw.split(';').filter(|s| !s.is_empty()) {
        let key = match name {
            "Audio" | "Video" => "AudioVideo",
            s => s,
        };
        if let Some(i) = GROUPS.iter().position(|(id, _)| *id == key) {
            bits |= 1 << i;
        }
    }
    if bits == 0 {
        bits = 1 << (GROUPS.len() - 1);
    }
    bits | 1
}
#[test]
fn categories() {
    assert_eq!(groups("Video;AudioVideo;"), groups("Audio;"));
    assert_eq!(groups("Unknown;"), groups(""));
    assert_eq!(
        groups("System;Utility;"),
        groups("Utility;") | groups("System;")
    );
    assert_ne!(groups("Game;"), groups(""));
}
pub fn search_key(text: &str) -> String {
    use gio::glib::{casefold, normalize, NormalizeMode};
    casefold(normalize(text, NormalizeMode::AllCompose))
        .chars()
        .map(|c| match c {
            'ァ'..='ヶ' => char::from_u32(c as u32 - 0x60).unwrap(),
            other => other,
        })
        .collect()
}

#[test]
fn launcher_search() {
    assert_eq!(search_key("ＦireFOX ｴﾃﾞｨﾀ"), "firefox えでぃた");
    assert_eq!(search_key("ファイル"), search_key("ふぁいる"));
}

pub struct Entry {
    pub search: String,
    pub groups: u16,
    pub id: String,
    pub name: String,
}

pub fn entries() -> Vec<Entry> {
    let mut entries: Vec<_> = gio::AppInfo::all()
        .into_iter()
        .filter(|app| app.should_show())
        .filter_map(|app| {
            let id = app.id()?;
            let stem = id.strip_suffix(".desktop")?;
            pins::valid(stem).then(|| Entry {
                groups: groups(
                    app.downcast_ref::<gio::DesktopAppInfo>()
                        .and_then(|a| a.categories())
                        .as_deref()
                        .unwrap_or(""),
                ),
                search: {
                    let mut terms = vec![app.name().to_string(), stem.to_owned()];
                    if let Some(a) = app.downcast_ref::<gio::DesktopAppInfo>() {
                        terms.extend(
                            [a.string("Name"), a.generic_name(), a.description()]
                                .into_iter()
                                .flatten()
                                .chain(a.keywords())
                                .map(|s| s.to_string()),
                        );
                    }
                    search_key(&terms.join(" "))
                },
                id: stem.to_owned(),
                name: app.name().to_string(),
            })
        })
        .collect();
    let policy = appearance::desktop();
    entries.retain(|a| !policy.hidden.contains(&a.id));
    entries.sort_by_cached_key(|a| {
        (
            !policy.first.contains(&a.id),
            a.name.to_lowercase(),
            a.id.clone(),
        )
    });
    entries
}

pub fn caption(id: &str) -> String {
    if id.starts_with("org.laterstep.DockApp.") {
        return "DockApp".into();
    }
    if id == pins::CENTER {
        return crate::i18n::tr("コントロールセンター").into();
    }
    pins::desktop(id)
        .map(|a| a.name().to_string())
        .unwrap_or_else(|| id.rsplit('.').next().unwrap_or(id).to_owned())
}

fn lookup(key: &str, theme: &str, size: u16) -> Option<std::path::PathBuf> {
    if key.is_empty() || key.contains('/') || key.starts_with('.') {
        return None;
    }
    freedesktop_icons::lookup(key)
        .with_theme(theme)
        .with_size(size)
        .with_cache()
        .find()
}

pub fn icon(id: &str, size: i32) -> Option<cairo::ImageSurface> {
    let theme = &appearance::get().icons;
    // Only desktop entries can supply absolute paths. Wayland app IDs are untrusted.
    let registered = pins::desktop(id).and_then(|a| a.locale_string("Icon"));
    let path = registered
        .and_then(|name| {
            let path = std::path::Path::new(name.as_str());
            if path.is_absolute() {
                return path.is_file().then(|| path.to_owned());
            }
            lookup(&name, theme, size as u16)
        })
        .or_else(|| lookup(id, theme, size as u16))
        .or_else(|| {
            lookup(
                match id.to_ascii_lowercase().as_str() {
                    "qt6ct" => "preferences-system",
                    "zenity" | "org.gnome.zenity" => "system-help",
                    _ => "application-x-executable",
                },
                theme,
                size as u16,
            )
        })?;
    let pix = gdk_pixbuf::Pixbuf::from_file_at_scale(path, size, size, true).ok()?;
    surface(&pix)
}
pub fn surface(pix: &gdk_pixbuf::Pixbuf) -> Option<cairo::ImageSurface> {
    let mut image =
        cairo::ImageSurface::create(cairo::Format::ARgb32, pix.width(), pix.height()).ok()?;
    let channels = pix.n_channels() as usize;
    let bytes = pix.read_pixel_bytes();
    let stride = image.stride() as usize;
    {
        let mut data = image.data().ok()?;
        for y in 0..pix.height() as usize {
            for x in 0..pix.width() as usize {
                let start = y * pix.rowstride() as usize + x * channels;
                let rgb = &bytes[start..start + channels];
                let alpha = if channels == 4 { rgb[3] as u32 } else { 255 };
                let premul = |v: u8| (v as u32 * alpha + 127) / 255;
                let pixel =
                    (alpha << 24) | (premul(rgb[0]) << 16) | (premul(rgb[1]) << 8) | premul(rgb[2]);
                let off = y * stride + 4 * x;
                data[off..off + 4].copy_from_slice(&pixel.to_ne_bytes());
            }
        }
    }
    Some(image)
}

#[test]
fn untrusted_names() {
    for id in ["/tmp/icon.png", "../etc/foo", "x/y", ""] {
        assert!(lookup(id, "hicolor", 24).is_none());
    }
}
