"""Appearance and wallpaper pages, embedded before preferences.py."""

import re

STYLE_DEFAULT = ("dark", "Yaru-prussiangreen", "Sans", "10", "Yaru", "Yaru", "24",
                 "teal", "teal", "true", "classic", "classic", "vertical", "286e99", "794fa0", "68", "100")
WALL_DEFAULT = "auto|172430|426880|"
MODES_WALL = {"auto": "配色に合わせる", "solid": "単色", "vertical": "グラデーション（縦）",
              "horizontal": "グラデーション（横）", "diagonal": "グラデーション（斜め）",
              "fit": "画像全体を収める", "fill": "画面いっぱいに拡大・縮小",
              "stretch": "画面に合わせて伸縮", "center": "原寸で中央に配置", "tile": "タイル状に並べる"}
IMAGES = {"fit", "fill", "stretch", "center", "tile"}


def wallpaper_colors(pix):
    """Rank small RGB clusters by visible area and chroma, then skip near duplicates."""
    sample = pix.scale_simple(64, 64, GdkPixbuf.InterpType.BILINEAR)
    data, stride, channels = sample.get_pixels(), sample.get_rowstride(), sample.get_n_channels()
    bins = {}
    for y in range(64):
        for x in range(64):
            i = y * stride + x * channels
            r, g, b = data[i:i+3]
            weight = data[i+3] if channels == 4 else 255
            if not weight:
                continue
            bucket = bins.setdefault((r >> 5, g >> 5, b >> 5), [0, 0, 0, 0])
            bucket[0] += weight
            bucket[1] += weight * r
            bucket[2] += weight * g
            bucket[3] += weight * b
    ranked = []
    for weight, *sums in bins.values():
        rgb = tuple(round(v / weight) for v in sums)
        ranked.append((weight * (64 + max(rgb) - min(rgb)), rgb))
    chosen = []
    for _, rgb in sorted(ranked, reverse=True):
        if all(sum((a-b)**2 for a, b in zip(rgb, other)) >= 54**2 for other in chosen):
            chosen.append(rgb)
            if len(chosen) == 5:
                break
    return [bytes(rgb).hex() for rgb in chosen]


def valid_name(s):
    return (s.strip() and len(s.encode()) <= 100 and not s.startswith(".")
            and all(c.isalnum() or c in " ._-" for c in s))


def installed(folder, markers, *, files=False):
    from pathlib import Path
    roots = [Path.home() / ("."+folder)]
    roots.extend(Path(d)/folder for d in [GLib.get_user_data_dir(), *GLib.get_system_data_dirs()])
    check = Path.is_file if files else Path.exists
    result = set()
    for root in roots:
        try:
            for entry in root.iterdir():
                if valid_name(entry.name) and any(check(entry / marker) for marker in markers):
                    result.add(entry.name)
        except OSError:
            continue
    return result


def gtk_themes(current):
    versions = {v: installed("themes", [f"gtk-{v}.0/gtk.css"], files=True) for v in ("3", "4")}
    names = {name for name in versions["3"] | versions["4"]
             if name not in ("LaterStepButtons", "LaterStepFrame") and not name.endswith("-dark")}
    choices = {}
    for name in sorted(names | {current, STYLE_DEFAULT[1]}):
        supported = "・".join(v for v, found in versions.items() if name in found)
        # Keep the version visible even if a long name is ellipsized.
        tag = f"GTK {supported}" if supported else tr("未確認")
        choices[name] = f"［{tag}］{name}"
    return choices


def combo(options, max_chars=None):
    widget = SettingsChoice(hexpand=True, max_chars=max_chars)
    for key, title in options.items():
        widget.append(key, tr(title))
    return widget


def row(parent, name, value):
    line = box()
    title = label(tr(name))
    title.set_size_request(94, -1)
    line.append(title)
    line.append(value)
    parent.append(line)
    return line


def color(value):
    rgba = Gdk.RGBA()
    rgba.parse("#"+value)
    return rgba


def hex_value(button):
    c = button.get_rgba()
    return "".join(f"{round(v*255):02x}" for v in (c.red, c.green, c.blue))


class DesignPages:
    def __init__(self, view, style_page, wall_page, compact, initial):
        self.view = view
        self.loading = True
        self.pix = None
        self.file = None
        self.invalid = set()
        self.sample = Gtk.DrawingArea(content_width=228, content_height=136)
        self.sample.set_draw_func(self.paint_style)
        columns = box(compact, 14 if compact else 22)
        style_page.append(columns)
        preview = box(True, 7)
        columns.append(preview)
        preview.append(label(tr("配色"), "heading"))
        preview.append(self.sample)
        self.suggestions = [box(spacing=4), box(spacing=4)]
        preview.append(label(tr("壁紙から配色を作る"), "heading"))
        preview.append(self.suggestions[0])
        self.catalog = {}
        self.pin_catalog = {}
        pin_names = {"classic": "従来の配色"}
        self.choices = {}
        self.chips = []
        group = None
        for line in sys.argv[11].splitlines():
            key, name, *codes = line.split()
            colors = [tuple(int(c[i:i+2], 16)/255 for i in (0, 2, 4)) for c in codes]
            self.catalog[key] = {"dark": colors[:6], "light": colors[6:12]}
            self.pin_catalog[key] = {"dark": colors[12:18], "light": colors[18:24]}
            pin_names[key] = name
            button = Gtk.CheckButton(label=tr(name), hexpand=True)
            if group is None:
                group = button
            else:
                button.set_group(group)
            button.connect("toggled", self.pick, key)
            self.choices[key] = button
            line_box = box()
            line_box.append(button)
            chip = Gtk.DrawingArea(content_width=74, content_height=18, valign=Gtk.Align.CENTER)
            chip.set_draw_func(self.paint_chip, key)
            click = Gtk.GestureClick(button=1)
            click.connect("released", lambda *_, b=button: b.set_active(True))
            chip.add_controller(click)
            self.chips.append(chip)
            line_box.append(chip)
            preview.append(line_box)
        self.catalog["custom"] = self.catalog["teal"].copy()
        self.pin_catalog["custom"] = self.pin_catalog["teal"].copy()
        pin_names["custom"] = "カスタム"
        self.ink = {"dark": (1,1,1), "light": (1,1,1)}
        self.edit_mode = None
        self.invalid_accent = False
        custom = Gtk.CheckButton(label=tr("カスタム"), hexpand=True)
        custom.set_group(group)
        custom.connect("toggled", self.pick, "custom")
        self.choices["custom"] = custom
        self.swatch = Gtk.ColorButton(use_alpha=False, title=tr("基調色"))
        self.swatch.set_tooltip_text(tr("基調色"))
        self.swatch.connect("color-set", lambda b: self.set_accent(hex_value(b)))
        line = box()
        line.append(custom)
        line.append(self.swatch)
        preview.append(line)
        self.hex = Gtk.Entry(width_chars=8, max_width_chars=9, placeholder_text="#286e99")
        self.hex.connect("changed", self.type_accent)
        row(preview, "基調色", self.hex)
        self.gradient = Gtk.CheckButton(label=tr("グラデーションを使う（両モード共通）"))
        self.gradient.connect("toggled", self.change_style)
        preview.append(self.gradient)
        self.pin_catalog["classic"] = self.catalog["teal"].copy()
        self.pin_catalog["classic"]["light"] = (self.catalog["teal"]["dark"][:2]
            + self.catalog["teal"]["light"][2:4] + self.catalog["teal"]["dark"][4:])
        settings = box(True, 8)
        settings.set_hexpand(True)
        columns.append(settings)
        themes = gtk_themes(initial[1])
        fonts = {f.get_name() for f in view.win.get_pango_context().list_families() if valid_name(f.get_name())}
        options = [{"dark": "ダーク", "light": "ライト"}, themes, fonts, (8, 16),
                   installed("icons", ["index.theme"]), installed("icons", ["cursors"]), (12, 96)]
        titles = ["モード", "GTK テーマ", "フォント", "文字サイズ", "アイコン", "カーソル", "サイズ"]
        self.available = {i: set(options[i]) for i in (1, 2, 4, 5)}
        self.inputs = []
        for title, choices, value, default in zip(titles, options, initial, STYLE_DEFAULT):
            if isinstance(choices, tuple):
                widget = Gtk.SpinButton.new_with_range(*choices, 1)
                widget.connect("value-changed", self.change_style)
            else:
                if isinstance(choices, set):
                    choices = {name: name for name in sorted(choices | {value, default})}
                widget = combo(choices, max_chars=21)
                if choices is themes:
                    widget.connect("changed", lambda w: w.set_tooltip_text(
                        w.get_selected_item().get_string() if w.get_selected_item() else None))
                    widget.set_tooltip_text(widget.get_selected_item().get_string())
                widget.connect("changed", self.change_style)
            if title in ("モード", "フォント", "アイコン"):
                group = {"モード":"モードとテーマ", "フォント":"文字", "アイコン":"アイコンとカーソル"}[title]
                heading = label(tr(group), "heading")
                if self.inputs:
                    heading.set_margin_top(10)
                settings.append(heading)
            line = row(settings, "カーソル寸法" if title == "サイズ" else title, widget)
            if isinstance(choices, tuple):
                line.append(label("pt" if title == "文字サイズ" else "px"))
            self.inputs.append(widget)
        self.icon_size = combo({str(n): f"{n} px" + (tr("（標準）") if n == 68 else "")
                                for n in sorted([68, *range(24, 257, 8)])})
        self.icon_size.connect("changed", self.change_style)
        icon_line = row(settings, "アイコン寸法", self.icon_size)
        settings.reorder_child_after(icon_line, self.inputs[4].get_parent())
        self.text_scale = Gtk.SpinButton.new_with_range(100, 150, 5)
        self.text_scale.set_numeric(True)
        self.text_scale.connect("changed", self.change_style)
        self.text_scale.connect("value-changed", self.change_style)
        scale_line = row(settings, "文字の拡大率", self.text_scale)
        scale_line.append(label("%"))
        settings.reorder_child_after(scale_line, self.inputs[3].get_parent())
        hints = Gtk.Expander(label=tr("設定の反映時期と表示倍率"))
        style_page.append(hints)
        details = box(True, 8)
        details.set_margin_top(8)
        hints.set_child(details)
        details.append(label(tr("表示倍率は変わりません。ファイル（Nautilus）などの GTK アプリは再ログイン後に反映されます。独自の描画を使うアプリではアプリ内のズームをお試しください。"), "detail"))
        details.append(label(tr("アイコンを標準（68 px）より小さくしても、読みやすさを保つためステータスの各項目の幅は68 pxのままです。"), "detail"))
        details.append(label(tr("Dock・Clip・実行中アイコンの寸法は保存後すぐに変わります。アイコンテーマ、カーソル、GTK・Qt アプリへの反映は再ログイン後です。"), "detail"))

        style_page.append(Gtk.Separator())
        style_page.append(label(tr("Dock と Clip のピン背景"), "heading"))
        self.pin_fill = combo({key: MODES_WALL[key] for key in ("solid", "vertical", "horizontal", "diagonal")})
        self.pin_fill.connect("changed", self.change_style)
        self.pin_choices = {}
        self.pin_samples = []
        for mode, title in (("dark", "ダーク"), ("light", "ライト")):
            choice = combo(pin_names)
            choice.connect("changed", self.change_style)
            self.pin_choices[mode] = choice
            sample = Gtk.DrawingArea(content_width=48, content_height=48)
            sample.set_draw_func(self.paint_pin, mode)
            self.pin_samples.append(sample)
            row(style_page, title, choice).append(sample)
        row(style_page, "共通の塗り方", self.pin_fill)

        style_page.append(Gtk.Separator())
        style_page.append(label(tr("ロック画面"), "heading"))
        self.lock_color = Gtk.ColorButton(use_alpha=False)
        self.lock_color.connect("color-set", lambda *_: self.view.refresh())
        line = row(style_page, "背景色", self.lock_color)
        self.lock_preview = Gtk.Picture(width_request=68, height_request=42)
        line.append(self.lock_preview)
        choose = Gtk.Button(label=tr("背景画像を選択"))
        choose.connect("clicked", lambda *_: self.open_image(lock=True))
        line.append(choose)
        self.solid = Gtk.Button(label=tr("単色に戻す"))
        self.solid.connect("clicked", lambda *_: self.lock_image(""))
        line.append(self.solid)
        self.lock_caption = label("", "detail")
        self.lock_caption.set_ellipsize(Pango.EllipsizeMode.MIDDLE)
        style_page.append(self.lock_caption)
        style_page.append(label(tr("画像が読めないときは背景色を使います。"), "detail"))
        self.set_lock(view.saved_lock)

        wall_page.append(label(tr("デスクトップの背景"), "heading"))
        self.scope = combo(self.workspace_options(len(initial)-len(STYLE_DEFAULT)), max_chars=25)
        self.scope.set_active(0)
        row(wall_page, "設定対象", self.scope)
        self.scope.connect("changed", self.display_wall)
        self.inherit = Gtk.CheckButton(label=tr("共通の背景を使う"))
        self.inherit.connect("toggled", self.inheritance)
        wall_page.append(self.inherit)
        columns = box(compact, 14)
        wall_page.append(columns)
        left = box(True)
        columns.append(left)
        self.canvas = Gtk.DrawingArea(content_width=246, content_height=154)
        self.canvas.set_draw_func(self.draw)
        left.append(self.canvas)
        left.append(label(tr("配置の見本"), "detail"))
        self.edit = box(True)
        self.edit.set_hexpand(True)
        columns.append(self.edit)
        self.mode = combo(MODES_WALL)
        self.mode.connect("changed", self.change_wall)
        row(self.edit, "表示方法", self.mode)
        self.colors = [Gtk.ColorButton(use_alpha=False) for _ in range(2)]
        self.swatches = []
        for title, button in zip(("背景色", "終了色"), self.colors):
            button.set_hexpand(True)
            button.connect("color-set", self.change_wall)
            self.swatches.append(row(self.edit, title, button))
        self.choose = Gtk.Button(label=tr("画像を選ぶ…"))
        self.choose.connect("clicked", self.open_image)
        self.edit.append(self.choose)
        self.caption = label("", "detail")
        self.caption.set_ellipsize(Pango.EllipsizeMode.MIDDLE)
        self.caption.set_max_width_chars(28)
        self.edit.append(self.caption)
        wall_page.append(label(tr("壁紙から配色を作る"), "heading"))
        wall_page.append(self.suggestions[1])
        wall_page.append(label(tr("色を選ぶと「外観」で配色を試せます。配色はすべてのワークスペースに適用されます。"), "detail"))
        wall_page.append(Gtk.Separator())
        wall_page.append(label(tr("PNG・JPEG（最大6,400万画素）を使用できます。画像を移動・削除すると背景色で表示します。"), "detail"))
        self.select(initial)

    def request_palette(self):
        print("palette", self.accents["dark"], self.accents["light"], flush=True)

    def receive_palette(self, values):
        if values[:2] != [self.accents["dark"], self.accents["light"]]:
            return
        colors = [tuple(int(c[i:i+2], 16)/255 for i in (0,2,4)) for c in values[2:]]
        self.catalog["custom"] = {"dark": colors[:6], "light": colors[6:12]}
        self.pin_catalog["custom"] = {"dark": colors[12:18], "light": colors[18:24]}
        self.ink = {"dark": colors[24], "light": colors[25]}
        for area in [self.sample, *self.pin_samples]:
            area.queue_draw()

    def sync_accent(self, mode):
        self.edit_mode = mode
        self.invalid_accent = False
        value = self.accents[mode]
        self.swatch.set_rgba(color(value))
        self.hex.handler_block_by_func(self.type_accent)
        self.hex.set_text("#"+value.upper())
        self.hex.handler_unblock_by_func(self.type_accent)

    def type_accent(self, entry):
        value = entry.get_text().strip().removeprefix("#")
        self.invalid_accent = not re.fullmatch("[0-9a-fA-F]{6}", value)
        if self.invalid_accent:
            self.view.refresh()
        else:
            self.set_accent(value.lower(), typed=True)

    def set_accent(self, value, typed=False):
        self.accents[self.edit_mode] = value
        if typed:
            self.swatch.set_rgba(color(value))
        else:
            self.sync_accent(self.edit_mode)
        self.request_palette()
        self.choices["custom"].set_active(True)
        self.change_style()

    def pick(self, button, key):
        if not self.loading and button.get_active():
            if self.invalid_accent:
                self.sync_accent(self.edit_mode)
            self.palettes[self.inputs[0].get_active_id()] = key
            self.change_style(button)

    def paint_chip(self, area, cr, w, h, key):
        self.paint_face(cr, key, True, w//2, h)
        cr.translate(w//2, 0)
        self.paint_face(cr, key, False, w-w//2, h)

    def paint_face(self, cr, key, active, w, h):
        colors = self.catalog[key][self.inputs[0].get_active_id()]
        self.paint_tile(cr, colors, active, w, h, "vertical" if self.gradient.get_active() else "solid")

    def paint_pin(self, area, cr, w, h, mode):
        key = self.pin_choices[mode].get_active_id()
        self.paint_tile(cr, self.pin_catalog[key][mode], False, w, h, self.pin_fill.get_active_id())

    def paint_tile(self, cr, colors, active, w, h, fill):
        import cairo
        a, b, c, d, light, shadow = colors
        top, bottom = (a, b) if active else (c, d)
        if fill != "solid":
            grad = cairo.LinearGradient(0, 0, 0 if fill == "vertical" else w, 0 if fill == "horizontal" else h)
            grad.add_color_stop_rgb(0, *top)
            grad.add_color_stop_rgb(1, *bottom)
            cr.set_source(grad)
        else:
            cr.set_source_rgb(*((x+y)/2 for x, y in zip(top, bottom)))
        cr.rectangle(0, 0, w, h)
        cr.fill()
        cr.set_source_rgb(*light)
        cr.rectangle(0, 0, w, 1)
        cr.rectangle(0, 1, 1, h-1)
        cr.fill()
        cr.set_source_rgb(*shadow)
        cr.rectangle(0, h-2, w, 2)
        cr.rectangle(w-2, 0, 2, h)
        cr.fill()

    def paint_style(self, area, cr, w, h):
        from gi.repository import PangoCairo
        style = self.style()
        mode, _, font, size = style[:4]
        points = min(int(size), 13) * int(style[-1]) / 100
        dark = mode == "dark"
        cr.set_source_rgb(*((.09,.14,.19) if dark else (.74,.81,.84)))
        cr.paint()
        for i, title in enumerate(("LaterStep", "アプリケーション", "デスクトップ設定")):
            y = (h-126)//2 + i*42
            active = i != 1
            cr.save()
            cr.translate(12, y)
            self.paint_face(cr, self.palettes[mode], active, w-24, 42)
            cr.restore()
            ink = (.98,.99,1) if dark or active else (.08,.12,.17)
            if active and self.palettes[mode] == "custom":
                ink = self.ink[mode]
            cr.set_source_rgb(*ink)
            layout = PangoCairo.create_layout(cr)
            layout.set_font_description(Pango.FontDescription.from_string(f"{font} Bold {points}"))
            layout.set_width((w-40)*Pango.SCALE)
            layout.set_ellipsize(Pango.EllipsizeMode.END)
            layout.set_text(tr(title), -1)
            cr.move_to(20, y+(42-layout.get_pixel_size()[1])/2)
            PangoCairo.show_layout(cr, layout)

    def typed_scale(self):
        text = self.text_scale.get_text()
        if len(text) == 3 and text.isascii() and text.isdecimal() and 100 <= int(text) <= 150:
            return int(text)
        return None

    def style(self):
        base = tuple(str(w.get_value_as_int()) if isinstance(w, Gtk.SpinButton) else w.get_active_id()
                     for w in self.inputs)
        scale = self.typed_scale() or self.text_scale.get_value_as_int()
        return (*base, self.palettes["dark"], self.palettes["light"], str(self.gradient.get_active()).lower(),
                self.pin_choices["dark"].get_active_id(), self.pin_choices["light"].get_active_id(),
                self.pin_fill.get_active_id(), self.accents["dark"], self.accents["light"],
                self.icon_size.get_active_id(), str(scale))

    def update_preview(self):
        dark = self.inputs[0].get_active_id() == "dark"
        win = self.view.win
        if dark != win.has_css_class("night"):
            (win.add_css_class if dark else win.remove_css_class)("night")
        mode = self.inputs[0].get_active_id()
        if mode != self.edit_mode:
            self.sync_accent(mode)
        self.choices[self.palettes[mode]].set_active(True)
        for chip in self.chips + self.pin_samples:
            chip.queue_draw()
        self.sample.queue_draw()

    def change_style(self, *_):
        if not self.loading:
            self.update_preview()
            self.canvas.queue_draw()
            self.view.refresh()

    def select(self, values):
        self.loading = True
        if values[1] not in self.inputs[1].keys:
            self.inputs[1].replace_options(gtk_themes(values[1]), values[1])
        for widget, value in zip(self.inputs, values):
            if isinstance(widget, Gtk.SpinButton):
                widget.set_value(int(value))
            else:
                widget.set_active_id(value)
        self.walls = list(values[len(STYLE_DEFAULT):])
        dark, light, gradient, dark_pin, light_pin, fill, dark_rgb, light_rgb, icon_size, text_scale = values[len(self.inputs):len(STYLE_DEFAULT)]
        self.palettes = {"dark": dark, "light": light}
        self.accents = {"dark": dark_rgb, "light": light_rgb}
        self.edit_mode = None
        self.request_palette()
        self.gradient.set_active(gradient == "true")
        self.pin_choices["dark"].set_active_id(dark_pin)
        self.pin_choices["light"].set_active_id(light_pin)
        self.pin_fill.set_active_id(fill)
        self.icon_size.set_active_id(icon_size)
        self.text_scale.set_value(int(text_scale))
        self.update_preview()
        self.display_wall()

    def values(self):
        return (*self.style(), *self.walls)

    @staticmethod
    def workspace_options(count):
        prefs = read_preferences(Path(sys.argv[17]) / "appearance.ini")
        scopes = {"0": tr("すべてのワークスペース")}
        for i in range(1, count):
            try:
                name = prefs.get_string("Desktop", f"Name{i}").strip()[:20]
            except GLib.Error:
                name = ""
            scopes[str(i)] = f"{i}  {name}" if name else tr("ワークスペース {number}").format(number=i)
        return scopes

    def display_wall(self, *_):
        self.loading = True
        index = self.scope.get_active()
        self.inherit.set_visible(index > 0)
        self.inherit.set_active(not self.walls[index])
        self.edit.set_sensitive(bool(self.walls[index]))
        mode, c1, c2, self.path = (self.walls[index] or self.walls[0]).split("|", 3)
        self.mode.set_active_id(mode)
        for button, value in zip(self.colors, (c1, c2)):
            button.set_rgba(color(value))
        self.loading = False
        self.preview_wall()

    def inheritance(self, *_):
        if not self.loading:
            self.walls[self.scope.get_active()] = "" if self.inherit.get_active() else self.walls[0]
            self.display_wall()
            self.view.refresh()

    def change_wall(self, *_):
        if self.loading:
            return
        self.walls[self.scope.get_active()] = "|".join([self.mode.get_active_id(), *map(hex_value, self.colors), self.path])
        self.preview_wall()
        self.view.refresh()

    def use_wall_color(self, button, value):
        self.set_accent(value)
        self.view.tabs[4].set_active(True)
        self.choices["custom"].grab_focus()

    def update_suggestions(self, pix):
        if hasattr(self, "sampled_pix") and self.sampled_pix is pix:
            return
        self.sampled_pix = pix
        colors = wallpaper_colors(pix) if pix else []
        for line in self.suggestions:
            while child := line.get_first_child():
                line.remove(child)
            if not colors:
                if line is self.suggestions[0]:
                    link = Gtk.Button(label=tr("背景画像を選ぶ…"))
                    link.connect("clicked", lambda *_: self.view.tabs[5].set_active(True))
                    line.append(link)
                else:
                    line.append(label(tr("色を抽出できる画像を選んでください。"), "detail"))
            for value in colors:
                chip = Gtk.DrawingArea(content_width=30, content_height=24)
                chip.set_draw_func(self.paint_suggestion, color(value))
                button = Gtk.Button(child=chip, tooltip_text="#" + value.upper())
                button.add_css_class("suggestion")
                button.update_property([Gtk.AccessibleProperty.LABEL], ["#" + value.upper()])
                button.connect("clicked", self.use_wall_color, value)
                line.append(button)

    @staticmethod
    def paint_suggestion(area, cr, w, h, rgba):
        Gdk.cairo_set_source_rgba(cr, rgba)
        cr.paint()

    def preview_wall(self):
        mode = self.mode.get_active_id()
        self.swatches[0].set_visible(mode != "auto")
        self.swatches[1].set_visible(mode in ("vertical", "horizontal", "diagonal"))
        self.caption.set_visible(mode in IMAGES)
        self.caption.set_tooltip_text(self.path)
        self.caption.set_text(os.path.basename(self.path) or tr("画像を選択してください"))
        if mode in IMAGES and self.path != self.file:
            self.file = self.path
            self.pix = None
            if self.path:
                try:
                    fmt, w, h = GdkPixbuf.Pixbuf.get_file_info(self.path)
                    if fmt and fmt.get_name() in ("png", "jpeg") and 0 < w*h <= 64000000:
                        self.original = w, h
                        self.pix = GdkPixbuf.Pixbuf.new_from_file_at_scale(self.path, 800, 800, True)
                except (GLib.Error, TypeError):
                    pass
        if mode in IMAGES and self.path:
            if self.pix:
                self.invalid.discard(self.path)
            else:
                self.invalid.add(self.path)
                self.caption.set_text(tr("画像を読み込めません"))
        self.update_suggestions(self.pix if mode in IMAGES else None)
        self.canvas.queue_draw()

    def error(self, saved):
        if self.invalid_accent:
            return "基調色は6桁の16進数で入力してください（例：#286E99）。"
        if self.typed_scale() is None:
            return "文字の拡大率は100〜150%の整数で入力してください。"
        for i, (wall, old) in enumerate(zip(self.walls, saved[len(STYLE_DEFAULT):])):
            if not wall or wall == old:
                continue
            mode, _, _, path = wall.split("|", 3)
            if mode in IMAGES and (not path or path in self.invalid):
                target = tr("ワークスペース {number}").format(number=i) if i else tr("共通背景")
                return tr("{target}の画像を選んでください").format(target=target)
        return None

    def lock_value(self):
        shade = hex_value(self.lock_color)
        return "|".join(("fill" if self.lock_path else "solid", shade, shade, self.lock_path))

    def set_lock(self, value):
        mode, shade, _, path = value.split("|", 3)
        self.lock_color.set_rgba(color(shade))
        self.lock_image(path if mode == "fill" else "", loading=True)

    def lock_image(self, path, loading=False):
        pix = None
        if path:
            try:
                if os.path.isfile(path) and path.isprintable() and len(path.encode()) <= 4096:
                    fmt, w, h = GdkPixbuf.Pixbuf.get_file_info(path)
                    if fmt and fmt.get_name() in ("png", "jpeg") and 0 < w*h <= 64000000:
                        pix = GdkPixbuf.Pixbuf.new_from_file_at_scale(path, 68, 42, True)
            except (GLib.Error, TypeError, ValueError):
                pass
            if not pix and not loading:
                self.lock_caption.set_text(tr("画像を読み込めません"))
                self.lock_caption.set_visible(True)
                return
        self.lock_path = path
        self.lock_preview.set_pixbuf(pix)
        self.lock_preview.set_visible(bool(pix))
        self.lock_caption.set_text(os.path.basename(path) if pix else tr("画像を読み込めません"))
        self.lock_caption.set_visible(bool(path))
        self.solid.set_sensitive(bool(path))
        if not loading:
            self.view.refresh()

    def open_image(self, *_, lock=False):
        dialog = Gtk.FileChooserDialog(title=tr("背景画像を選択"), transient_for=self.view.win,
                                       modal=True, action=Gtk.FileChooserAction.OPEN)
        dialog.add_buttons(tr("キャンセル"), Gtk.ResponseType.CANCEL, tr("選択"), Gtk.ResponseType.ACCEPT)
        images = Gtk.FileFilter()
        images.set_name("PNG / JPEG")
        images.add_mime_type("image/png")
        images.add_mime_type("image/jpeg")
        dialog.add_filter(images)

        def finish(chooser, response):
            file = chooser.get_file()
            chooser.destroy()
            if response == Gtk.ResponseType.ACCEPT and file and file.get_path():
                if lock:
                    return self.lock_image(file.get_path())
                self.path = file.get_path()
                self.file = None
                if self.mode.get_active_id() not in IMAGES:
                    self.mode.set_active_id("fill")
                self.change_wall()

        dialog.connect("response", finish)
        dialog.present()

    def draw(self, area, cr, w, h):
        import cairo
        mode = self.mode.get_active_id()
        first, last = (button.get_rgba() for button in self.colors)
        if mode == "auto":
            first = color("172430" if self.style()[0] == "dark" else "bdcfd6")
        Gdk.cairo_set_source_rgba(cr, first)
        cr.paint()
        if mode in IMAGES and self.pix:
            iw, ih = self.original
            sx, sy = w/iw, h/ih
            if mode == "stretch":
                dw, dh = w, h
            else:
                ratio = {"fit": min(sx,sy), "fill": max(sx,sy)}.get(mode, w/self.view.monitor_width)
                dw, dh = iw*ratio, ih*ratio
            if mode != "tile":
                cr.translate((w-dw)/2, (h-dh)/2)
                cr.rectangle(0, 0, dw, dh)
                cr.clip()
            cr.scale(dw/self.pix.get_width(), dh/self.pix.get_height())
            Gdk.cairo_set_source_pixbuf(cr, self.pix, 0, 0)
            cr.get_source().set_extend(cairo.EXTEND_REPEAT if mode == "tile" else cairo.EXTEND_PAD)
            cr.paint()
        elif mode in ("vertical", "horizontal", "diagonal"):
            gradient = cairo.LinearGradient(0, 0, 0 if mode == "vertical" else w, 0 if mode == "horizontal" else h)
            for i, c in enumerate((first, last)):
                gradient.add_color_stop_rgb(i, c.red, c.green, c.blue)
            cr.set_source(gradient)
            cr.paint()
