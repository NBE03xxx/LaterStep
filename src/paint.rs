use super::*;
#[path = "hardware.rs"]
mod hardware;

fn rgb(color: u32) -> [f64; 3] {
    [16, 8, 0].map(|shift| ((color >> shift) & 255u32) as f64 / 255.)
}

fn solid(cr: &cairo::Context, color: u32) {
    let [r, g, b] = rgb(color);
    cr.set_source_rgb(r, g, b);
}

pub(crate) fn fill_source(cr: &cairo::Context, w: i32, h: i32, top: u32, bottom: u32, fill: &str) {
    let [r, g, b] = rgb(top);
    let [x, y, z] = rgb(bottom);
    if fill != "solid" {
        let (dx, dy) = match fill {
            "horizontal" => (w, 0),
            "diagonal" => (w, h),
            _ => (0, h),
        };
        let grad = cairo::LinearGradient::new(0., 0., dx as f64, dy as f64);
        grad.add_color_stop_rgb(0., r, g, b);
        grad.add_color_stop_rgb(1., x, y, z);
        cr.set_source(&grad).unwrap();
    } else {
        cr.set_source_rgb((r + x) / 2., (g + y) / 2., (b + z) / 2.);
    }
}

const CALENDAR_CENTER: i32 = -1;

// Mirror the button strip on the opposite side. Keep at least one row
// height for text in narrow windows, without shrinking the drag target.
fn heading_span(width: i32, buttons: i32, height: i32) -> (i32, i32) {
    let pad = buttons.abs().min((width - height).max(0));
    (if buttons > 0 { pad } else { 0 }, width - pad)
}

#[test]
fn heading_center_includes_button_strip() {
    for h in [24, 36, 48] {
        for n in 1..=3 {
            for side in [-1, 1] {
                let buttons = n * h;
                let origin = if side < 0 { buttons } else { 0 };
                let (start, span) = heading_span(801 - buttons, side * buttons, h);
                assert_eq!(2 * (origin + start) + span, 801);
                assert!(start >= 0 && start + span <= 801 - buttons);
            }
        }
    }
    assert_eq!(heading_span(36, 108, 36), (0, 36));
}
fn text(
    settings: &design::Style,
    cr: &cairo::Context,
    s: &str,
    w: i32,
    y: i32,
    h: i32,
    small: bool,
) {
    let layout = functions::create_layout(cr);
    let size = if small {
        (settings.size - 2).clamp(7, 9)
    } else {
        settings.size.min(13)
    };
    let font = if small {
        pango::FontDescription::from_string(&format!("{} Bold {size}", settings.font))
    } else {
        settings.scaled_font(size)
    };
    layout.set_font_description(Some(&font));
    layout.set_single_paragraph_mode(true);
    let centered = small
        || y == launcher::CAPTION_Y
        || y == CALENDAR_CENTER
        || w == SIDE
        || (w == row_height() && matches!(s, "□" | "❐" | "−" | "＋" | "×"));
    let inset = if centered { 4 } else { 8 };
    layout.set_width((w - inset * 2).max(1) * pango::SCALE);
    layout.set_ellipsize(pango::EllipsizeMode::End);
    if centered {
        layout.set_alignment(pango::Alignment::Center);
    }
    layout.set_text(s);
    let y = if y == CALENDAR_CENTER { 0 } else { y };
    cr.move_to(inset as f64, (y + (h - layout.pixel_size().1) / 2) as f64);

    functions::show_layout(cr, &layout);
}
// Original vector artwork in logical tile coordinates. The two corner
// triangles match the switch targets in Tile::action_at.
fn draw_clip(style: &design::Style, cr: &cairo::Context, number: usize, folded: bool) {
    use std::f64::consts::PI;
    cr.save().unwrap();
    // Raised corner buttons with recessed triangular arrows.
    for _ in 0..2 {
        cr.move_to(42., 2.);
        cr.line_to(65., 2.);
        cr.line_to(65., 25.);
        cr.close_path();
        hardware::metal(
            cr,
            2.,
            23.,
            &[(0., 0x97958c), (0.5, 0x535555), (1., 0x282a2c)],
        );
        cr.fill().unwrap();
        cr.move_to(42., 2.);
        cr.line_to(65., 25.);
        cr.set_line_width(1.3);
        cr.set_source_rgb(0.84, 0.9, 0.94);
        cr.stroke().unwrap();
        cr.move_to(53., 5.);
        cr.line_to(62., 5.);
        cr.line_to(62., 14.);
        cr.close_path();
        hardware::metal(cr, 5., 9., &[(0., 0x0f1012), (1., 0x303338)]);
        cr.fill().unwrap();
        cr.translate(67., 67.);
        cr.rotate(PI);
    }
    cr.restore().unwrap();
    hardware::paperclip(cr);
    cr.save().unwrap();
    hardware::metal(cr, 42., 22., &[(0., 0x363737), (1., 0xd9d6c5)]);
    hardware::plate(cr, 41., 42., 23., 22., 3.);
    hardware::metal(
        cr,
        43.,
        20.,
        &[(0., 0x111214), (0.5, 0x373838), (1., 0x131416)],
    );
    hardware::plate(cr, 42., 43., 21., 20., 2.);
    cr.translate(42., 0.);
    cr.set_source_rgb(0.97, 1., 1.);
    text(style, cr, &number.to_string(), 21, 43, 20, true);
    cr.restore().unwrap();
    if folded {
        cr.set_source_rgb(1., 0.74, 0.26);
        cr.rectangle(28., 59., 11., 3.);
        cr.fill().unwrap();
    }
}

impl Label {
    pub(super) fn paint(
        &self,
        scale: i32,
        image_icon: Option<cairo::ImageSurface>,
        style: &design::Style,
    ) -> MemoryRenderBuffer {
        let mut image = self.surface(scale, image_icon, style);
        let size = (image.width(), image.height());
        let pixels = image.data().unwrap();
        MemoryRenderBuffer::from_slice(
            &pixels,
            Fourcc::Argb8888,
            size,
            scale,
            Transform::Normal,
            None,
        )
    }
    fn draw_search(&self, cr: &cairo::Context, style: &design::Style) {
        use std::f64::consts::TAU;
        let (w, h) = (self.width as f64, self.height as f64);
        let [accent, _, _, _, light, shadow] = style.colors();
        let inset = 5.5_f64.min(w / 4.);
        cr.rectangle(inset, 3.5, w - inset * 2., h - 7.);
        solid(cr, if style.dark { shadow } else { light });
        cr.fill_preserve().unwrap();
        solid(
            cr,
            if self.active {
                accent
            } else if style.dark {
                light
            } else {
                shadow
            },
        );
        cr.set_line_width(1.);
        cr.stroke().unwrap();

        let [red, green, blue] = rgb(if style.dark { 0xf4f7fc } else { 0x121a25 });
        cr.set_source_rgba(red, green, blue, 0.7);
        let unit = h / 30.;
        cr.set_line_width(1.7 * unit);
        cr.set_line_cap(cairo::LineCap::Round);
        cr.arc(19. * unit, 14. * unit, 5. * unit, 0., TAU);
        cr.move_to(22.5 * unit, 17.5 * unit);
        cr.line_to(26.5 * unit, 21.5 * unit);
        cr.stroke().unwrap();
        let hint = self.text.is_empty();
        let value = if hint {
            crate::i18n::tr("アプリケーションを検索")
        } else {
            &self.text
        };
        cr.set_source_rgba(red, green, blue, if hint { 0.68 } else { 1. });
        let offset = (28. * unit).round() as i32;
        if hint && self.active {
            cr.set_line_width(1.5);
            cr.move_to(offset as f64 + 4., h * 0.23);
            cr.line_to(offset as f64 + 4., h * 0.77);
            cr.stroke().unwrap();
        }
        cr.translate(offset as f64, 0.);
        let layout = functions::create_layout(cr);
        layout.set_font_description(Some(&style.scaled_font(style.size.min(13))));
        layout.set_single_paragraph_mode(true);
        layout.set_width((self.width - offset - 20).max(1) * pango::SCALE);
        layout.set_ellipsize(if hint {
            pango::EllipsizeMode::End
        } else {
            pango::EllipsizeMode::Start
        });
        layout.set_text(value);
        cr.move_to(7., ((self.height - layout.pixel_size().1) / 2) as f64);
        functions::show_layout(cr, &layout);
    }
    fn surface(
        &self,
        scale: i32,
        image_icon: Option<cairo::ImageSurface>,
        style: &design::Style,
    ) -> cairo::ImageSurface {
        let square = self.icon.is_some() || self.clip.is_some();
        let h = if square { self.width } else { self.height };
        let w = self.width;
        let image =
            cairo::ImageSurface::create(cairo::Format::ARgb32, w * scale, h * scale).unwrap();
        {
            image.set_device_scale(scale as f64, scale as f64);
            let cr = cairo::Context::new(&image).unwrap();
            let ([a, b, c, d, light, shadow], fill) = if self.menu || self.use_palette {
                (
                    style.colors(),
                    if style.gradient { "vertical" } else { "solid" },
                )
            } else if self.pin_background {
                (style.pin_colors(), style.pin_fill)
            } else {
                (design::palette::tile_colors(style.dark), "vertical")
            };
            let (top, bottom) = if self.active && !self.search_field {
                (a, b)
            } else {
                (c, d)
            };
            fill_source(&cr, w, h, top, bottom, fill);
            let alpha = if self.menu {
                match (appearance::get().transparency, appearance::get().blur) {
                    (true, true) => 0.62,
                    (true, false) => 0.84,
                    (false, true) => 0.78,
                    _ => 1.,
                }
            } else {
                1.
            };
            cr.paint_with_alpha(alpha).unwrap();
            if self.note {
                solid(&cr, if style.dark { d } else { c });
                cr.paint_with_alpha(alpha).unwrap();
                let layout = functions::create_layout(&cr);
                let mut font = style.scaled_font((style.size.min(13) - 2).max(8));
                font.set_weight(pango::Weight::Normal);
                layout.set_font_description(Some(&font));
                layout.set_width((w - 14).max(1) * pango::SCALE);
                layout.set_alignment(pango::Alignment::Center);
                layout.set_wrap(pango::WrapMode::WordChar);
                layout.set_text(&self.text);
                while layout.pixel_size().1 > h - 3 && font.size() > 6 * pango::SCALE {
                    font.set_size(font.size() - pango::SCALE / 2);
                    layout.set_font_description(Some(&font));
                }
                let [r, g, b] = rgb(if style.dark { 0xf4f7fc } else { 0x101928 });
                cr.set_source_rgba(r, g, b, 0.78);
                cr.move_to(7., ((h - layout.pixel_size().1) / 2) as f64);
                functions::show_layout(&cr, &layout);
                return image;
            }
            if self.search_field {
                self.draw_search(&cr, style);
                return image;
            }
            if let Some(button) = self
                .button
                .filter(|_| appearance::desktop().buttons != buttons::Style::Standard)
            {
                cr.translate((w - 24) as f64 / 2., (h - 24) as f64 / 2.);
                buttons::draw(
                    &cr,
                    appearance::desktop().buttons,
                    button,
                    buttons::Finish::new(style.colors(), style.dark, self.active),
                );
                return image;
            }
            let rect = |x: i32, y: i32, width: i32, height: i32| {
                cr.rectangle(x as f64, y as f64, width as f64, height as f64);
                cr.fill().unwrap();
            };
            solid(&cr, light);
            rect(0, 0, w, 1);
            rect(0, 1, 1, h - 1);
            solid(&cr, shadow);
            rect(0, h - 2, w, 2);
            rect(w - 2, 0, 2, h);
            if self.outlined {
                solid(
                    &cr,
                    if self.active || style.dark {
                        light
                    } else {
                        shadow
                    },
                );
                cr.set_line_width(1.);
                cr.rectangle(2.5, 2.5, (w - 6) as f64, (h - 6) as f64);
                cr.stroke().unwrap();
            }
            let pin_width = w;
            let ratio = if square { w as f64 / SIDE as f64 } else { 1. };
            cr.scale(ratio, ratio);
            let w = if square { SIDE } else { w };
            if self.tray {
                hardware::metal(
                    &cr,
                    2.,
                    26.,
                    &[(0., 0xd5d6ce), (0.18, 0x868d8f), (1., 0x272c31)],
                );
                hardware::plate(&cr, 2., 2., 29., 25., 3.);
                hardware::metal(&cr, 3., 23., &[(0., 0x12191f), (1., 0x495158)]);
                hardware::plate(&cr, 3., 3., 27., 23., 2.);
                if let Some(img) = image_icon {
                    let (sx, sy) = img.device_scale();
                    let (iw, ih) = (img.width() as f64 / sx, img.height() as f64 / sy);
                    let factor = 22. / iw.max(ih);
                    cr.translate((33. - iw * factor) / 2., (29. - ih * factor) / 2.);
                    cr.scale(factor, factor);
                    cr.set_source_surface(&img, 0., 0.).unwrap();
                    cr.paint().unwrap();
                } else {
                    cr.set_source_rgb(1., 1., 1.);
                    text(
                        style,
                        &cr,
                        &self.text.chars().take(2).collect::<String>(),
                        w,
                        0,
                        H,
                        true,
                    );
                }
            } else if let Some(face) = self.instrument {
                hardware::instrument(&cr, face, pin_width);
            } else if let Some(item) = self.status {
                hardware::indicator(style, &cr, item, &self.text);
            } else if let Some((n, folded)) = self.clip {
                draw_clip(style, &cr, n, folded);
            } else if self.icon.as_ref().is_some_and(|(id, _)| id == pins::CENTER) {
                hardware::console(&cr);
            } else if let Some((_, badge)) = &self.icon {
                let center = if *badge == 0 { SIDE / 2 } else { 25 };
                if let Some(img) = image_icon {
                    let density = if self.custom {
                        let extent = if img.format() == cairo::Format::Rgb24 {
                            pin_options::DOCKAPP_SIZE
                        } else {
                            42.
                        };
                        img.width().max(img.height()) as f64 / extent
                    } else {
                        scale as f64 * ratio
                    };
                    img.set_device_scale(density, density);
                    cr.save().unwrap();
                    cr.translate(
                        (SIDE as f64 - img.width() as f64 / density) / 2.,
                        center as f64 - img.height() as f64 / density / 2.,
                    );
                    cr.set_source_surface(&img, 0., 0.).unwrap();
                    cr.paint().unwrap();
                    cr.restore().unwrap();
                } else {
                    cr.set_source_rgb(0.17, 0.24, 0.32);
                    cr.save().unwrap();
                    cr.translate(0., (center - 25) as f64);
                    rect(14, 7, 39, 36);
                    cr.set_source_rgb(0.60, 0.85, 0.88);
                    rect(15, 8, 37, 6);
                    cr.set_source_rgb(0.98, 0.99, 1.);
                    text(
                        style,
                        &cr,
                        &self.text.chars().take(2).collect::<String>(),
                        w,
                        15,
                        26,
                        true,
                    );
                    cr.restore().unwrap();
                }
                if let Some(used) = self.usage {
                    cr.set_source_rgb(0.12, 0.14, 0.16);
                    rect(8, 59, w - 16, 3);
                    if used >= 90 {
                        cr.set_source_rgb(0.97, 0.57, 0.2);
                    } else {
                        cr.set_source_rgb(0.38, 0.78, 0.68);
                    }
                    rect(8, 59, (w - 16) * i32::from(used) / 100, 3);
                }
                if *badge > 0 {
                    cr.set_source_rgb(0.08, 0.12, 0.17);
                    rect(3, 48, w - 7, 16);
                    cr.set_source_rgb(0.98, 0.99, 1.);
                    text(style, &cr, &self.text, w, 47, 17, true);
                    cr.set_source_rgb(0.05, 0.17, 0.22);
                    rect(3, 3, 16, 16);
                    cr.set_source_rgb(0.98, 0.99, 1.);
                    text(style, &cr, &badge.to_string(), 22, 3, 16, true);
                    if self.group_count > 1 {
                        let count = if self.group_count > 999 {
                            "999+".into()
                        } else {
                            self.group_count.to_string()
                        };
                        let width = 12 + count.len() as i32 * 8;
                        cr.save().unwrap();
                        cr.translate((w - width - 3) as f64, 3.);
                        cr.set_source_rgb(0.12, 0.08, 0.04);
                        rect(0, 0, width, 18);
                        cr.set_source_rgb(1., 0.75, 0.32);
                        rect(1, 1, width - 2, 16);
                        cr.set_source_rgb(0.12, 0.08, 0.04);
                        text(style, &cr, &count, width, 0, 18, true);
                        cr.restore().unwrap();
                    }
                } else {
                    cr.set_source_rgb(1., 0.75, 0.32);
                    cr.arc(9., 9., 4., 0., std::f64::consts::TAU);
                    cr.fill().unwrap();
                }
            } else {
                if let Some(ink) = style
                    .custom_ink()
                    .filter(|_| self.active && (self.menu || self.use_palette))
                {
                    solid(&cr, ink);
                } else if self.active || style.dark {
                    cr.set_source_rgb(0.98, 0.99, 1.);
                } else {
                    cr.set_source_rgb(0.08, 0.12, 0.17);
                }
                let w = if let Some(symbol) = self.symbol.filter(|_| w > 2 * h) {
                    symbol.draw(&cr, h);
                    cr.translate(h as f64, 0.);
                    w - h
                } else {
                    w
                };
                if self.hint_rows > 1 {
                    let step = h / i32::from(self.hint_rows);
                    for (index, line) in self.text.lines().enumerate() {
                        cr.save().unwrap();
                        cr.translate(0., (index as i32 * step) as f64);
                        if index > 0 {
                            cr.push_group();
                        }
                        text(style, &cr, line, w, 0, step, false);
                        if index > 0 {
                            cr.pop_group_to_source().unwrap();
                            cr.paint_with_alpha(0.88).unwrap();
                        }
                        cr.restore().unwrap();
                    }
                } else if let Some(buttons) = self.heading_buttons {
                    let (start, span) = heading_span(w, buttons, h);
                    cr.translate(start as f64, 0.);
                    text(style, &cr, &self.text, span, CALENDAR_CENTER, h, false);
                } else if let Some((detail, arrow)) = &self.detail {
                    text(style, &cr, &self.text, w / 2, 0, h, false);
                    cr.translate((w / 2) as f64, 0.);
                    text(style, &cr, detail, w - w / 2 - h, 0, h, false);
                    cr.translate((w - w / 2 - h) as f64, 0.);
                    if *arrow {
                        text(style, &cr, "›", h, CALENDAR_CENTER, h, false);
                    }
                } else if let Some(value) = self.slider {
                    let (start, len) = panels::Slider::track(w, h);
                    text(style, &cr, &self.text, start, 0, h, false);
                    cr.save().unwrap();
                    solid(&cr, shadow);
                    rect(start, h / 2 - 3, len, 6);
                    let offset = len * value as i32 / 100;
                    solid(&cr, if style.dark { light } else { b });
                    rect(start, h / 2 - 3, offset, 6);
                    rect(start + offset - 3, h / 4, 7, h / 2);
                    cr.restore().unwrap();
                    cr.translate((w - start) as f64, 0.);
                    text(
                        style,
                        &cr,
                        &format!("{value}%"),
                        start,
                        CALENDAR_CENTER,
                        h,
                        false,
                    );
                } else if self.menu_icon.is_some() && h > row_height() {
                    if let Some(img) = image_icon {
                        img.set_device_scale(scale as f64, scale as f64);
                        cr.save().unwrap();
                        cr.set_source_surface(&img, (w - 48) as f64 / 2., 4.)
                            .unwrap();
                        cr.paint().unwrap();
                        cr.restore().unwrap();
                    } else {
                        text(style, &cr, "◇", w, 4, 48, false);
                    }
                    text(
                        style,
                        &cr,
                        &self.text,
                        w,
                        launcher::CAPTION_Y,
                        h - launcher::CAPTION_Y,
                        false,
                    );
                } else if self.menu_icon.is_some() {
                    if let Some(img) = image_icon {
                        img.set_device_scale(scale as f64, scale as f64);
                        cr.save().unwrap();
                        cr.set_source_surface(&img, 6., f64::from((h - 22) / 2))
                            .unwrap();
                        cr.paint().unwrap();
                        cr.restore().unwrap();
                    }
                    cr.translate(28., 0.);
                    text(style, &cr, &self.text, w - 28, 0, h, false);
                } else if self.code_row {
                    // Never ellipsize a credential. Fit the complete row even on narrow displays.
                    let layout = functions::create_layout(&cr);
                    let mut font = pango::FontDescription::from_string("Monospace Bold");
                    font.set_absolute_size(f64::from(h) * 0.74 * f64::from(pango::SCALE));
                    layout.set_font_description(Some(&font));
                    layout.set_text(&self.text);
                    let (tw, th) = layout.pixel_size();
                    let fit = (f64::from((w - 16).max(1)) / f64::from(tw.max(1)))
                        .min(f64::from(h) / f64::from(th.max(1)))
                        .min(1.);
                    cr.translate(
                        (f64::from(w) - fit * f64::from(tw)) / 2.,
                        (f64::from(h) - fit * f64::from(th)) / 2.,
                    );
                    cr.scale(fit, fit);
                    cr.move_to(0., 0.);
                    functions::show_layout(&cr, &layout);
                } else if self.calendar_cell {
                    text(style, &cr, &self.text, w, CALENDAR_CENTER, h, false);
                } else if let Some((name, mark)) = self
                    .menu
                    .then(|| {
                        self.text
                            .strip_suffix("  ›")
                            .map(|s| (s, "›"))
                            .or_else(|| self.text.strip_suffix("    ×").map(|s| (s, "×")))
                    })
                    .flatten()
                {
                    text(style, &cr, name.trim_end(), w - h, 0, h, false);
                    cr.translate((w - h) as f64, 0.);
                    text(style, &cr, mark, h, CALENDAR_CENTER, h, false);
                } else {
                    text(style, &cr, &self.text, w, 0, h, false);
                }
            }
        }
        image
    }
}

#[test]
#[ignore = "export built-in icon previews into target"]
fn export_icons() {
    appearance::init().unwrap();
    for scale in [1, 3] {
        for (name, action) in [
            ("notice", Control::Status(status::Item::Notifications)),
            ("quiet", Control::Status(status::Item::Notifications)),
            ("volume", Control::Status(status::Item::Volume)),
            ("mute", Control::Status(status::Item::Volume)),
            ("battery", Control::Status(status::Item::Battery)),
            ("charging", Control::Status(status::Item::Battery)),
            ("bluetooth", Control::Status(status::Item::Bluetooth)),
            ("bt-off", Control::Status(status::Item::Bluetooth)),
            ("ime", Control::Status(status::Item::Ime)),
            ("clock", Control::Status(status::Item::Clock)),
            ("wifi", Control::Status(status::Item::Network)),
            ("offline", Control::Status(status::Item::Network)),
            ("clip", Control::Clip),
            ("center", Control::Pin(pins::GLOBAL, 0)),
        ] {
            let mut tile = Tile::icon(action, pins::CENTER.into(), 0, String::new(), false);
            if matches!(action, Control::Status(_)) {
                let text = match name {
                    "notice" => "3",
                    "quiet" => "− 12",
                    "volume" => "75%",
                    "mute" => "MUTE",
                    "battery" => "100%",
                    "charging" => "+85%",
                    "bluetooth" => "ON",
                    "bt-off" => "OFF",
                    "ime" => "あ",
                    "clock" => "23:06",
                    "wifi" => "Wi-Fi",
                    _ => "未接続",
                };
                tile = Tile::new(0, 0, SIDE, text.into(), false, action);
            }
            if name == "clip" {
                tile.label.icon = None;
                tile.label.clip = Some((1, false));
            }
            let mut image = tile
                .label
                .surface(scale, None, &appearance::get().design.style);
            let mut data = image.data().unwrap().to_vec();
            for pixel in data.chunks_exact_mut(4) {
                pixel.swap(0, 2);
            }
            gdk_pixbuf::Pixbuf::from_mut_slice(
                data,
                gdk_pixbuf::Colorspace::Rgb,
                true,
                8,
                SIDE * scale,
                image.height(),
                4 * SIDE * scale,
            )
            .savev(format!("target/{name}-{scale}.png"), "png", &[])
            .unwrap();
        }
    }
}

#[test]
#[ignore = "uses the local application registry and icon theme"]
fn profile_menu() {
    use std::time::Instant;
    appearance::init().unwrap();
    for pass in 1..=3 {
        let start = Instant::now();
        let list = apps::entries();
        let lookup = start.elapsed();
        let mut labels = list
            .iter()
            .take(12)
            .map(|app| Label {
                instrument: None,
                usage: None,
                group_count: 0,
                button: None,
                use_palette: false,
                pin_background: false,
                menu: true,
                calendar_cell: false,
                code_row: false,
                heading_buttons: None,
                note: false,
                search_field: false,
                slider: None,
                symbol: None,
                detail: None,
                hint_rows: 1,
                outlined: false,
                tray: false,
                status: None,
                clip: None,
                width: 298,
                height: H,
                text: app.name.clone(),
                active: false,
                custom: false,
                menu_icon: None,
                icon: None,
            })
            .collect::<Vec<_>>();
        let paint =
            |items: &[Label], load: &mut dyn FnMut(&str, i32) -> Option<cairo::ImageSurface>| {
                let begin = Instant::now();
                for label in items {
                    let icon = label.image_key(1).and_then(|(id, size)| load(id, size));
                    std::hint::black_box(label.paint(1, icon, &appearance::get().design.style));
                }
                begin.elapsed().as_micros()
            };
        // Warm the font cache as in the parent menu.
        paint(&labels, &mut apps::icon);
        let plain = paint(&labels, &mut apps::icon);
        for (label, app) in labels.iter_mut().zip(&list) {
            label.menu_icon = Some(app.id.clone());
        }
        let mut store = icons::Store::default();
        let placeholder = paint(&labels, &mut |id, size| store.get(id, size));
        let mut loaded = 0;
        let icons = paint(&labels, &mut |id, size| {
            let icon = apps::icon(id, size);
            loaded += usize::from(icon.is_some());
            store.insert((id.to_owned(), size), icon.clone());
            icon
        });
        let cached = paint(&labels, &mut |id, size| store.get(id, size));
        println!(
            "pass={pass} entries={} entries_us={} rows={} plain_us={plain} with_icons_us={icons} loaded={loaded} placeholder_us={placeholder} cached_us={cached}",
            list.len(),
            lookup.as_micros(),
            labels.len()
        );
    }
}

#[test]
fn palette_faces_have_optional_gradient() {
    for p in design::palette::ALL {
        for [a, b, c, d, _, _] in [p.dark, p.light] {
            for (top, bottom) in [(a, b), (c, d)] {
                for gradient in [false, true] {
                    let mut image =
                        cairo::ImageSurface::create(cairo::Format::ARgb32, 1, 32).unwrap();
                    let cr = cairo::Context::new(&image).unwrap();
                    fill_source(
                        &cr,
                        1,
                        32,
                        top,
                        bottom,
                        if gradient { "vertical" } else { "solid" },
                    );
                    cr.paint().unwrap();
                    drop(cr);
                    let pixels = image.data().unwrap();
                    assert_eq!(pixels[..4] != pixels[124..], gradient);
                }
            }
        }
    }
}

#[test]
fn pin_fill_directions_and_scope() {
    let file = gio::glib::KeyFile::new();
    let mut style = design::Design::load(&file).unwrap().style;
    let tile = |action| Tile::icon(action, String::new(), 0, String::new(), false).label;
    let pin = tile(Control::Pin(pins::GLOBAL, 0));
    let running = tile(Control::Raise(0, 0));
    let pixels = |label: &Label, style: &design::Style| {
        label.surface(1, None, style).data().unwrap().to_vec()
    };
    let original = pixels(&running, &style);
    assert!(original == pixels(&pin, &style));
    style.dark_pin = design::palette::find("forest").copied();
    for (fill, across, down) in [
        ("solid", false, false),
        ("vertical", false, true),
        ("horizontal", true, false),
        ("diagonal", true, true),
    ] {
        style.pin_fill = fill;
        let data = pixels(&pin, &style);
        let sample = |x: usize, y: usize| {
            let i = (y * pin.width as usize + x) * 4;
            &data[i..i + 4]
        };
        assert_eq!(sample(4, 4) != sample(16, 4), across);
        assert_eq!(sample(4, 4) != sample(4, 16), down);
        assert!(data == pixels(&tile(Control::Pin(0, 0)), &style));
        assert!(data != original && pixels(&running, &style) == original);
    }
}

#[test]
fn text_hints_follow_the_palette_without_menu_transparency() {
    let mut style = design::Design::load(&gio::glib::KeyFile::new())
        .unwrap()
        .style;
    let ghost = Tile::icon(Control::Hint, String::new(), 0, String::new(), true);
    assert!(!ghost.label.use_palette);
    let custom = design::palette::custom([0xffec44, 0x220044]);
    for palette in design::palette::ALL.iter().chain([&custom]) {
        style.dark_palette = *palette;
        style.light_palette = *palette;
        for dark in [false, true] {
            style.dark = dark;
            for gradient in [false, true] {
                style.gradient = gradient;
                for active in [false, true] {
                    let hint = Tile::text_hint(0, 0, 120, "候補".into(), active);
                    assert!(!hint.label.menu && !hint.in_menu);
                    let bar = Tile::new(0, 0, 120, "候補".into(), active, Control::Move(0));
                    let pixels =
                        |tile: Tile| tile.label.surface(1, None, &style).data().unwrap().to_vec();
                    assert!(pixels(hint) == pixels(bar));
                }
            }
        }
    }
}

#[test]
fn icon_pixels_and_clip_hit_regions_share_the_selected_size() {
    let file = gio::glib::KeyFile::new();
    for n in (24..=256).step_by(8).chain([68]) {
        file.set_integer("Appearance", "IconSize", n);
        let style = design::Design::load(&file).unwrap().style;
        fit_icons(
            style.icon_size,
            &[outputs::Area::from_size((1920, 1080).into())],
        );
        let mut tile = Tile::icon(Control::Clip, "test".into(), 0, String::new(), false);
        assert_eq!(tile.rect.size.w, n);
        assert_eq!(tile.label.image_key(2), Some(("test", (84 * n + 34) / 68)));
        tile.label.icon = None;
        tile.label.clip = Some((1, false));
        let inset = 6.min(n / 8);
        let arrow = Pos::from((n - 1 - inset, inset));
        assert!(!tile.outer_edge(arrow, std::slice::from_ref(&tile)));
        assert_eq!(tile.action_at(arrow, 0), Control::Switch(1));
        assert_eq!(tile.action_at((n / 2, n / 2).into(), 0), Control::Clip);
        for scale in [1, 2] {
            let image = tile.label.surface(scale, None, &style);
            assert_eq!((image.width(), image.height()), (scale * n, scale * n));
        }
    }
    fit_icons(256, &[outputs::Area::from_size((800, 600).into())]);
    assert!(side() * 3 + H <= 600);
    fit_icons(SIDE, &[]);
    for n in [0, 23, 25, 257] {
        file.set_integer("Appearance", "IconSize", n);
        assert!(design::Design::load(&file).is_err());
    }
}

// A transparent caption over swaylock. It never receives input.
pub(super) fn lock_prompt(width: i32, scale: i32, style: &design::Style) -> MemoryRenderBuffer {
    let h = row_height();
    let mut image =
        cairo::ImageSurface::create(cairo::Format::ARgb32, width * scale, h * scale).unwrap();
    let cr = cairo::Context::new(&image).unwrap();
    cr.scale(scale as f64, scale as f64);
    solid(&cr, 0xffffff);
    text(
        style,
        &cr,
        crate::i18n::tr("パスワードを入力して Enter"),
        width,
        CALENDAR_CENTER,
        h,
        false,
    );
    drop(cr);
    let pixels = image.data().unwrap();
    MemoryRenderBuffer::from_slice(
        &pixels,
        Fourcc::Argb8888,
        (width * scale, h * scale),
        scale,
        Transform::Normal,
        None,
    )
}

// Keep a single miniature of the layout for the duration of the selection.
pub(super) fn column_panel(
    size: Size<i32, Logical>,
    selected: i32,
    scale: i32,
    style: &design::Style,
) -> MemoryRenderBuffer {
    let mut image =
        cairo::ImageSurface::create(cairo::Format::ARgb32, size.w * scale, size.h * scale).unwrap();
    let cr = cairo::Context::new(&image).unwrap();
    cr.scale(scale as f64, scale as f64);
    let [a, b, c, d, light, shadow] = style.colors();
    let w = size.w / 3;
    let h = size.h;
    let rect = |x: i32, y: i32, width: i32, height: i32, color| {
        solid(&cr, color);
        cr.rectangle(x as f64, y as f64, width as f64, height as f64);
        cr.fill().unwrap();
    };
    rect(0, 0, size.w, h, shadow);
    rect(1, 1, size.w - 3, h - 3, light);
    rect(2, 2, size.w - 4, h - 4, 0x202830);
    for i in 0..3 {
        let x = i * w;
        let active = i == selected;
        if active {
            rect(x + 3, 5, w - 6, h - 10, 0xffca47);
        }
        rect(x + 6, 8, w - 12, h - 16, shadow);
        let (top, bottom) = if active { (a, b) } else { (c, d) };
        fill_source(
            &cr,
            w,
            h,
            top,
            bottom,
            if style.gradient { "vertical" } else { "solid" },
        );
        cr.rectangle((x + 7) as f64, 9., (w - 14) as f64, (h - 18) as f64);
        cr.fill().unwrap();
        rect(
            x + 7,
            21,
            w - 14,
            h - 30,
            if style.dark { 0x36404a } else { 0xe4e8ed },
        );
        rect(x + 7, 20, w - 14, 1, shadow);
        // A tiny window with a title strip and column number.
        solid(&cr, if active { 0xffca47 } else { 0x9daaba });
        if !style.dark {
            solid(&cr, if active { 0x182430 } else { 0x657381 });
        }
        cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
        cr.set_font_size(24.);
        let text = (i + 1).to_string();
        let ext = cr.text_extents(&text).unwrap();
        cr.move_to(
            (x + w / 2) as f64 - ext.width() / 2. - ext.x_bearing(),
            (h / 2 + 6) as f64 - ext.height() / 2. - ext.y_bearing(),
        );
        cr.show_text(&text).unwrap();
    }
    drop(cr);
    let pixels = image.data().unwrap();
    MemoryRenderBuffer::from_slice(
        &pixels,
        Fourcc::Argb8888,
        (size.w * scale, size.h * scale),
        scale,
        Transform::Normal,
        None,
    )
}
