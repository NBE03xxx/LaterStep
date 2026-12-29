"""Independent startup preferences, sharing the composer's appearance file."""
import re

BUTTON_STYLES = {"standard": tr("標準（アプリ本来のデザイン）"), "maker": tr("Window Maker 風"),
                 "next": tr("NeXTSTEP 風"), "flat": tr("フラット"), "color": tr("丸形カラー")}

EXTRA_PAGES = [("ワークスペース", "view-grid"), ("アプリメニュー", "view-list"),
               ("窓の装飾", "window-new"), ("通知", "preferences-system-notifications"),
               ("視覚効果", "preferences-desktop-effects")]


def read_preferences(path):
    file = GLib.KeyFile.new()
    if path.exists():
        file.load_from_file(str(path), GLib.KeyFileFlags.KEEP_COMMENTS | GLib.KeyFileFlags.KEEP_TRANSLATIONS)
    return file


class DesktopPage:
    def __init__(self, owner, page, index):
        self.owner = owner
        self.page = page
        self.path = (Path(sys.argv[17]) / "appearance.ini").resolve()
        self.group = "Effects" if index == 4 else "Desktop"
        self.controls = {}
        self.defaults = {}
        self.apps = {}
        self.menu = index == 1
        self.loading = False
        self.message = label(tr("保存した内容は次回ログイン時に反映されます。"), "detail")
        page.append(label(tr(EXTRA_PAGES[index][0]), "heading"))
        page.append(self.message)
        if index == 0:
            self.number("Count", tr("面数"), 4, 9)
            page.append(label(tr("空欄は標準名。面数を減らしても名前、ピン、背景は残ります。"), "detail"))
            for i in range(1, 10):
                entry = Gtk.Entry(max_length=20, placeholder_text=tr("ワークスペース {number}").format(number=i))
                row(page, str(i), entry)
                self.bind(f"Name{i}", entry, "", "changed")
        elif self.menu:
            page.append(label(tr("各カテゴリで優先項目を先に表示します。Dock と Clip は変更しません。"), "detail"))
            self.search = Gtk.SearchEntry(placeholder_text=tr("名前またはアプリ ID"))
            page.append(self.search)
            self.search.connect("search-changed", self.filter)
            self.defaults = {"Hidden": "", "First": ""}
            self.toggle("RememberApps", tr("ランチャーの使用履歴をログアウトまで保持（最大20件）"), False)
        elif index == 2:
            choice = combo(BUTTON_STYLES)
            row(page, tr("デザイン"), choice)
            self.bind("ButtonStyle", choice, "standard", "changed")
            self.sample = Gtk.Stack()
            row(page, tr("見本"), self.sample)
            standard = box()
            for action in ("minimize", "maximize", "restore", "close"):
                standard.append(Gtk.Image.new_from_icon_name(f"window-{action}-symbolic"))
            self.sample.add_named(standard, "standard")
            for key in list(BUTTON_STYLES)[1:]:
                if not os.environ.get("LATERSTEP_BUTTON_PREVIEWS"):
                    self.sample.add_named(label(tr("見本を読み込めません")), key)
                    continue
                picture = Gtk.Picture()
                picture.set_size_request(120, 30)
                picture.set_halign(Gtk.Align.START)
                self.sample.add_named(picture, key)
            page.append(label(tr("LaterStep と対応する GTK アプリに適用します。"), "detail"))
            page.append(label(tr("配置と表示（LaterStep のタイトルバーのみ）"), "heading"))
            self.toggle("Left", tr("ボタンを左端に配置"), False)
            self.toggle("Minimize", tr("最小化ボタンを表示"), True)
            self.toggle("Maximize", tr("最大化・復元ボタンを表示"), True)
            page.append(label(tr("GTK 4 のヘッダーバー"), "heading"))
            for ident, title in (("org.gnome.Nautilus", "ファイル（Nautilus）"),
                                 ("org.gnome.TextEditor", "テキストエディター"),
                                 ("org.gnome.Software", "ソフトウェア")):
                widget = combo({"auto": "自動（従来の表示）", "hybrid": "LaterStep ＋ アプリ", "csd": "アプリ標準"})
                row(page, tr(title), widget)
                self.bind("Frame" + ident, widget, "auto", "changed")
            page.append(label(tr("LaterStep から新しく起動した対応アプリが対象です。"), "detail"))
        elif index == 3:
            self.toggle("Banners", tr("ログイン時にバナーを表示する"), True)
            self.number("Seconds", tr("標準秒数"), 6, 60)
            self.number("History", tr("履歴の上限（件）"), 20, 100)
            page.append(label(tr("アプリ指定の秒数を優先します。重要な通知は標準で自動消去しません。"), "detail"))
        else:
            self.toggle("MenuTransparency", tr("メニューを半透明にする"), False)
            self.toggle("MenuBlur", tr("メニューの背後をぼかす"), False)
            page.append(label(tr("ぼかしは描画負荷が増えます。軽さを優先する場合は両方を無効にします。"), "detail"))
        file = read_preferences(self.path)
        values = self.defaults.copy()
        for key, default in self.defaults.items():
            try:
                method = {bool: file.get_boolean, int: file.get_integer, str: file.get_string}[type(default)]
                value = method(self.group, key)
                if type(default) is int and not 1 <= value <= self.controls[key].get_adjustment().get_upper():
                    continue
                values[key] = value
            except GLib.Error:
                pass
        self.load(values)
        self.saved = self.values()

    def bind(self, key, widget, default, signal):
        self.controls[key] = widget
        self.defaults[key] = default
        widget.connect(signal, self.changed)

    def number(self, key, title, value, maximum):
        spin = Gtk.SpinButton.new_with_range(1, maximum, 1)
        row(self.page, title, spin)
        self.bind(key, spin, value, "value-changed")

    def toggle(self, key, title, value):
        widget = Gtk.CheckButton(label=title)
        self.page.append(widget)
        self.bind(key, widget, value, "toggled")

    def changed(self, *_):
        if "ButtonStyle" in self.controls:
            self.sample.set_visible_child_name(self.controls["ButtonStyle"].get_active_id() or "standard")
        if "Count" in self.controls:
            for i in range(1, 10):
                self.controls[f"Name{i}"].set_sensitive(i <= self.controls["Count"].get_value_as_int())
        if not self.loading and hasattr(self, "saved"):
            self.owner.refresh()

    def populate(self):
        if "ButtonStyle" in self.controls:
            mode = self.owner.saved_design[0]
            palette = self.owner.saved_design[7 if mode == "dark" else 8]
            root = os.environ.get("LATERSTEP_BUTTON_PREVIEWS")
            for key in list(BUTTON_STYLES)[1:]:
                if root:
                    path = Path(root) / f"{mode}-{palette}-{key}.png"
                    sample = self.sample.get_child_by_name(key)
                    if palette == "custom":
                        sample.set_filename(None)
                    sample.set_filename(str(path))
        if not self.menu or self.apps:
            return
        for app in sorted(Gio.AppInfo.get_all(), key=lambda a: a.get_name().casefold()):
            ident = app.get_id() or ""
            if not app.should_show() or not ident.endswith(".desktop"):
                continue
            key = ident[:-8]
            if not re.fullmatch(r"[A-Za-z0-9_+-][A-Za-z0-9._+-]{0,238}", key) or key in self.apps:
                continue
            choice = combo({"Normal": tr("通常"), "First": tr("優先"), "Hidden": tr("非表示")})
            line = box()
            choice.set_hexpand(False)
            title = label(app.get_name())
            title.set_hexpand(True)
            title.set_wrap(False)
            title.set_ellipsize(Pango.EllipsizeMode.END)
            title.set_tooltip_text(ident)
            line.append(title)
            line.append(choice)
            self.page.append(line)
            self.apps[key] = (choice, line, (key + " " + app.get_name()).casefold())
            choice.connect("changed", self.changed)
        self.load(self.saved)

    def filter(self, search):
        for _, line, text in self.apps.values():
            line.set_visible(search.get_text().casefold() in text)

    def load(self, values):
        self.loading = True
        if self.menu:
            self.lists = {k: set(filter(None, v.split(";"))) for k, v in values.items() if k in ("Hidden","First")}
            for key, (choice, _, _) in self.apps.items():
                choice.set_active_id(next((k for k, ids in self.lists.items() if key in ids), "Normal"))
        for key, w in self.controls.items():
            if key.startswith("Frame"):
                w.set_active_id(values[key] if values[key] in w.keys else "auto")
                continue
            if key == "ButtonStyle":
                w.set_active_id(values[key] if values[key] in BUTTON_STYLES else "standard")
                continue
            setter = w.set_active if isinstance(w, Gtk.CheckButton) else w.set_value if isinstance(w, Gtk.SpinButton) else w.set_text
            setter(values[key])
        self.loading = False
        self.changed()

    def values(self):
        if self.menu:
            return {"RememberApps": self.controls["RememberApps"].get_active(), **{k: ";".join(sorted((ids - self.apps.keys()) | {
                key for key, (choice, _, _) in self.apps.items() if choice.get_active_id() == k}))
                    for k, ids in self.lists.items()}}
        return {key: w.get_active_id() if key == "ButtonStyle" or key.startswith("Frame") else
                w.get_active() if isinstance(w, Gtk.CheckButton) else
                w.get_value_as_int() if isinstance(w, Gtk.SpinButton) else w.get_text().strip()
                for key, w in self.controls.items()}

    def save(self):
        try:
            file = read_preferences(self.path)
            values = self.values()
            for key, value in values.items():
                setter = {bool: file.set_boolean, int: file.set_integer, str: file.set_string}[type(value)]
                setter(self.group, key, value)
            atomic_text(self.path, file.to_data()[0])
            self.saved = values
            if "Count" in values:
                design = self.owner.design
                design.scope.replace_options(design.workspace_options(len(design.walls)), design.scope.get_active_id())
            if "ButtonStyle" in values:
                self.owner.themes.button = None
            self.message.set_text(tr("保存しました。次回ログイン時に反映されます。"))
            self.owner.refresh()
        except (OSError, GLib.Error, ValueError):
            self.message.set_text(tr("設定を保存できませんでした。"))


class ThemePage:
    def __init__(self, owner, page):
        self.owner = owner
        self.button = None
        self.folder = Path(sys.argv[17]) / "themes"
        page.append(label(tr("テーマ"), "heading"))
        page.append(label(tr("外観と背景の現在の選択を保存します。画像は元の場所を参照します。"), "detail"))
        self.name = Gtk.Entry(max_length=32, placeholder_text=tr("テーマ名"))
        save = Gtk.Button(label=tr("新規保存"))
        save.connect("clicked", self.store)
        row(page, tr("新しいテーマ"), self.name).append(save)
        self.choices = combo({p.stem: p.stem for p in sorted(self.folder.glob("*.json")) if valid_name(p.stem)}, max_chars=20)
        self.choices.set_active(0)
        load = Gtk.Button(label=tr("読み込む"))
        load.connect("clicked", self.load)
        row(page, tr("保存済み"), self.choices).append(load)
        page.append(label(tr("読み込んだ内容を「外観」「背景」で確認し、「保存」で適用します。"), "detail"))
        page.append(Gtk.Separator())
        page.append(label(tr("現在の配色、窓のボタン、全ワークスペースの壁紙画像を1ファイルにまとめます。"), "detail"))
        bar = box()
        for text, exporting in [("書き出す", True), ("取り込む", False)]:
            action = Gtk.Button(label=tr(text))
            action.connect("clicked", lambda _, flag=exporting: self.transfer(flag))
            bar.append(action)
        page.append(bar)
        self.message = label("")
        page.append(self.message)

    def store(self, *_):
        name = self.name.get_text().strip()
        if not valid_name(name) or self.owner.design.error(self.owner.saved_design):
            self.message.set_text(tr("テーマ名と背景の設定を確認してください。"))
            return
        try:
            path = self.folder / (name + ".json")
            if path.exists() or path.is_symlink():
                self.message.set_text(tr("すでにある名前です。別の名前を入力してください。"))
                return
            atomic_text(path, json.dumps(self.owner.design.values(), ensure_ascii=False))
            self.choices.append(name, name)
            self.choices.set_active_id(name)
            self.message.set_text(tr("テーマを保存しました。"))
        except OSError:
            self.message.set_text(tr("テーマを保存できませんでした。"))

    def load(self, *_):
        name = self.choices.get_active_id()
        if not name:
            return
        design = self.owner.design
        old = design.values()
        try:
            path = self.folder / (name + ".json")
            if path.is_symlink() or not path.is_file() or path.stat().st_size > 131072:
                raise ValueError
            data = json.loads(path.read_text(encoding="utf-8"))
            # Historical records have 15 style fields, before the two accents.
            previous = len(old) - 2
            if isinstance(data, list):
                if len(data) == previous + 1 and data[13] in ("follow", "auto"):
                    del data[13]
                    if data[0] == "auto":
                        data[0] = STYLE_DEFAULT[0]
                if len(data) in (previous - 4, previous - 3):
                    data[10:10] = old[10:13]
                    if len(data) == previous - 1:
                        data.insert(14, old[16])
                if len(data) == previous:
                    data[13:13] = old[13:15]
            if (not isinstance(data, list) or len(data) != len(old)
                    or not all(isinstance(v, str) and all(c.isprintable() for c in v) for v in data)
                    or not all(map(valid_name, data[:len(STYLE_DEFAULT)]))
                    or not all(re.fullmatch("[0-9a-fA-F]{6}", v) for v in data[13:15])
                    or data[7] not in design.catalog or data[8] not in design.catalog
                    or data[10] not in design.pin_catalog or data[11] not in design.pin_catalog
                    or data[12] not in design.pin_fill.keys):
                raise ValueError
            for i, wall in enumerate(data[len(STYLE_DEFAULT):]):
                if i and not wall:
                    continue
                mode, first, last, image = wall.split("|", 3)
                if (mode not in MODES_WALL or not all(re.fullmatch("[a-fA-F0-9]{6}", v) for v in (first, last))
                        or len(image.encode()) > 4096 or (mode in IMAGES and not os.path.isabs(image))):
                    raise ValueError
            design.select(data)
            if design.values() != tuple(data):
                raise ValueError
            self.button = None
            self.message.set_text(tr("読み込みました。適用するには「保存」を押してください。"))
        except (OSError, ValueError, OverflowError, RecursionError):
            design.select(old)
            self.message.set_text(tr("読み込めません。テーマの形式と必要なフォントなどを確認してください。"))
        self.owner.refresh()

    def transfer(self, exporting):
        dialog = Gtk.FileChooserDialog(title=tr("書き出す" if exporting else "取り込む"),
            transient_for=self.owner.win, modal=True,
            action=Gtk.FileChooserAction.SAVE if exporting else Gtk.FileChooserAction.OPEN)
        dialog.add_buttons(tr("キャンセル"), Gtk.ResponseType.CANCEL, tr("選択"), Gtk.ResponseType.ACCEPT)
        if exporting:
            dialog.set_current_name(self.title() + ".laterstep")
        def chosen(chooser, response):
            file = chooser.get_file()
            chooser.destroy()
            if response != Gtk.ResponseType.ACCEPT:
                return
            try:
                if not file or not file.get_path():
                    raise ValueError
                path = Path(file.get_path())
                if exporting:
                    atomic_text(path, self.pack())
                    self.message.set_text(tr("テーマを書き出しました。"))
                else:
                    self.preview(path)
            except (ValueError, OSError, GLib.Error, RecursionError, OverflowError, TypeError):
                self.message.set_text(tr("テーマの形式、画像、ファイルのサイズを確認してください。"))
        dialog.connect("response", chosen)
        dialog.present()

    def title(self):
        name = self.name.get_text().strip() or self.choices.get_active_id() or "LaterStep"
        return name if valid_name(name) and len(name) <= 32 else "LaterStep"

    def pack(self):
        d = self.owner.design
        if d.error(self.owner.saved_design):
            raise ValueError
        images, walls, known = {}, [], {}
        total = 0
        for wall in d.walls:
            if not wall:
                walls.append("")
                continue
            mode, a, b, path = wall.split("|", 3)
            key = ""
            if mode in IMAGES:
                if path not in known:
                    fmt, w, h = GdkPixbuf.Pixbuf.get_file_info(path)
                    if not fmt or fmt.get_name() not in ("jpeg","png") or not 0 < w*h <= 64000000:
                        raise ValueError
                    pix = GdkPixbuf.Pixbuf.new_from_file(path)
                    raw = bytes(pix.save_to_bufferv("png", [], [])[1])
                    key = hashlib.sha256(raw).hexdigest()
                    known[path] = key
                    if key not in images:
                        total += len(raw)
                        if total > 32 * 1024**2:
                            raise ValueError
                        images[key] = base64.b64encode(raw).decode()
                key = known[path]
            walls.append("|".join((mode,a,b,key)))
        button = self.button or self.owner.extra["窓の装飾"].values()["ButtonStyle"]
        return json.dumps(dict(format="LaterStep-1", name=self.title(), style=d.style(),
                               walls=walls, images=images, button=button), ensure_ascii=False)

    def unpack(self, path, folder):
        if not path.is_file() or path.stat().st_size > 44 * 1024**2:
            raise ValueError
        obj = json.loads(path.read_text(encoding="utf-8"))
        if not isinstance(obj, dict) or obj.get("format") != "LaterStep-1":
            raise ValueError
        name, style, walls, images, button = (obj.get(k) for k in ("name","style","walls","images","button"))
        d = self.owner.design
        if (not isinstance(name,str) or not valid_name(name) or len(name)>32
                or not isinstance(style,list) or len(style)!=len(STYLE_DEFAULT)
                or not all(isinstance(x,str) and valid_name(x) for x in style)
                or not isinstance(walls,list) or len(walls)!=len(d.walls) or not walls[0]
                or not isinstance(images,dict) or not isinstance(button,str) or button not in BUTTON_STYLES
                or style[0] not in ("dark","light") or style[9] not in ("true","false")
                or not 8<=int(style[3])<=16 or not 12<=int(style[6])<=96
                or not 100<=int(style[16])<=150 or style[15] not in d.icon_size.keys
                or any(x not in d.catalog for x in style[7:9])
                or any(x not in d.pin_catalog for x in style[10:12])
                or style[12] not in d.pin_fill.keys
                or any(not re.fullmatch("[0-9a-fA-F]{6}", x) for x in style[13:15])):
            raise ValueError
        seen = set()
        total = 0
        for i, wall in enumerate(walls):
            if not isinstance(wall,str):
                raise ValueError
            if not wall:
                continue
            mode, a, b, key = wall.split("|")
            if mode not in MODES_WALL or not all(re.fullmatch("[a-fA-F0-9]{6}", x) for x in (a,b)):
                raise ValueError
            if mode not in IMAGES:
                if key:
                    raise ValueError
                continue
            if not re.fullmatch("[a-f0-9]{64}",key) or not isinstance(images.get(key),str):
                raise ValueError
            target = folder / (key+".png")
            if key not in seen:
                raw = base64.b64decode(images[key], validate=True)
                total += len(raw)
                if (total>32*1024**2 or hashlib.sha256(raw).hexdigest()!=key
                        or not raw.startswith(b"\x89PNG\r\n\x1a\n")):
                    raise ValueError
                target.write_bytes(raw)
                fmt,w,h = GdkPixbuf.Pixbuf.get_file_info(str(target))
                if not fmt or fmt.get_name()!="png" or not 0<w*h<=64000000:
                    raise ValueError
                GdkPixbuf.Pixbuf.new_from_file_at_scale(str(target), 320, 180, True)
                seen.add(key)
            walls[i] = "|".join((mode,a,b,str(target)))
        if seen!=images.keys():
            raise ValueError
        missing = []
        current = d.style()
        for i in (1, 2, 4, 5):
            if style[i] not in d.available[i] and style[i] != current[i]:
                missing.append(style[i])
                style[i] = current[i]
        return name, style+walls, button, missing

    def preview(self, path):
        temp = tempfile.TemporaryDirectory()
        folder = Path(temp.name)
        try:
            name, values, button, missing = self.unpack(path, folder)
        except Exception:
            temp.cleanup()
            raise
        dialog = Gtk.Dialog(title=tr("見本"), transient_for=self.owner.win, modal=True)
        dialog.add_buttons(tr("キャンセル"),Gtk.ResponseType.CANCEL,tr("取り込む"),Gtk.ResponseType.ACCEPT)
        area = dialog.get_content_area()
        area.set_spacing(10)
        area.append(label(name+"  ·  "+values[2]+"  ·  "+BUTTON_STYLES[button], "heading"))
        mode = values[0]
        dark = mode=="dark"
        palette = values[7 if dark else 8]
        chip = Gtk.DrawingArea(content_width=320,content_height=32)
        def draw(_,cr,w,h):
            if palette=="custom":
                Gdk.cairo_set_source_rgba(cr,color(values[13 if dark else 14]))
                cr.paint()
            else:
                self.owner.design.paint_tile(cr,self.owner.design.catalog[palette][mode],True,w,h,
                                             "vertical" if values[9]=="true" else "solid")
        chip.set_draw_func(draw)
        area.append(chip)
        pictures = Gtk.Grid(column_spacing=6, row_spacing=6)
        area.append(pictures)
        for i, pic in enumerate(sorted(folder.glob("*.png"))):
            pix = GdkPixbuf.Pixbuf.new_from_file_at_scale(str(pic), 76, 68, True)
            pictures.attach(Gtk.Picture.new_for_pixbuf(pix), i % 5, i // 5, 1, 1)
        if missing:
            area.append(label(tr("未導入のため現在の設定を使います。")+" "+", ".join(missing),"detail"))
        area.append(label(tr("取り込み後、「保存」で適用します。窓の装飾は次回ログイン時に反映されます。"),"detail"))
        def finish(_,response):
            dialog.destroy()
            try:
                if response==Gtk.ResponseType.ACCEPT:
                    self.accept(folder,name,values,button)
            except (ValueError,OSError,GLib.Error):
                self.message.set_text(tr("テーマを保存できませんでした。"))
            finally:
                temp.cleanup()
        dialog.connect("response",finish)
        dialog.present()

    def accept(self, folder, name, values, button):
        dest = self.folder / "images"
        old = self.owner.design.values()
        try:
            for pic in folder.glob("*.png"):
                dest.mkdir(parents=True, exist_ok=True, mode=0o700)
                if dest.is_symlink():
                    raise ValueError
                with tempfile.TemporaryDirectory(dir=dest) as staging:
                    copy = Path(staging) / pic.name
                    copy.write_bytes(pic.read_bytes())
                    copy.replace(dest / pic.name)
            data = [s.replace(str(folder) + "/", str(dest) + "/") for s in values]
            self.owner.design.select(data)
            if self.owner.design.values() != tuple(data):
                raise ValueError
        except Exception:
            self.owner.design.select(old)
            raise
        self.button = button
        self.name.set_text(name)
        self.owner.refresh()
        self.message.set_text(tr("取り込み後、「保存」で適用します。窓の装飾は次回ログイン時に反映されます。"))
