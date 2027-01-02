"""GTK view for the private LaterStep settings pipe. No session bus registration."""
import base64
import os
import sys

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
gi.require_version("GdkPixbuf", "2.0")
gi.require_foreign("cairo")
from gi.repository import GdkPixbuf, Gdk, Gio, GLib, Gtk, Pango

MODES = {
    "overlap": ("窓と重なった部分を隠す", "最大化するとアイコンを隠します。"),
    "maximized": ("最大化したときだけ隠す", "通常の窓より手前に表示します。"),
    "always": ("すべて常に表示する", "右・左・下に余白を取ります。"),
    "auto": ("自動的に隠す", "呼び出したときだけ表示します。"),
}
PANELS = {
    "dock": ("Dock", "ピンの幅と状態表示の場所を確保します。"),
    "clip": ("Clip", "Clip と専用ピンの場所を確保します。"),
    "running": ("実行中アイコン", "実行中・最小化中の窓の場所を確保します。"),
}
REVEAL = {
    "pressure": ("画面端に押し込む", "端に着いた後、さらにマウスを動かします。"),
    "dwell": ("画面端で待つ", "端にポインターを約0.35秒置きます。"),
}
CSS = b"""
window.prefs, .prefs .frame-bg {background:#c3c9cf; color:#192631;}
.prefs .tabs {background:linear-gradient(#7a8996,#566370); padding:8px 12px; border-bottom:1px solid #344654;}
.prefs .frame-bg button {color:#192631; background:linear-gradient(#f6f8f9,#c0c8cf); border:1px solid #667582;
  border-top-color:white; border-left-color:white; border-radius:3px; padding:5px 13px; font-weight:bold;}
.prefs .frame-bg .tabs button {padding:3px 6px;}
.prefs .frame-bg button.suggestion {padding:3px; min-width:0; min-height:0;}
.prefs .frame-bg combobox button {padding:3px 6px;}
.prefs .frame-bg spinbutton button {padding:1px 3px;}
.prefs .frame-bg button:hover {background:#f3f9fc;}
.prefs .frame-bg button:checked, .prefs .frame-bg button:active, .prefs .frame-bg button.save:not(:disabled) {
  background:linear-gradient(#235870,#197785); color:white; border-color:#143844 #89b6c1 #a9d3db #143844;}
.prefs .frame-bg button:disabled {opacity:0.52;}
.prefs .category {color:white; font-weight:bold; margin:10px 0 3px;}
.prefs .heading {font-weight:bold; font-size:1.15em;}
.prefs .sheet {background:#e4e8eb; padding:14px; border:1px solid #74818c; border-bottom-color:white; border-right-color:white;}
.prefs .detail {font-size:0.92em; color:#425362;}
.prefs checkbutton {color:#132637; font-weight:bold; padding:3px;}
.prefs checkbutton:checked {background:#c4dce2; border-radius:3px;}
.prefs check, .prefs radio {background:white; border:1px solid #697884;}
.prefs check:checked, .prefs radio:checked {background:#176675; color:white;}
.prefs .footer {border-top:1px solid #87939e; padding:10px 14px;}
.prefs.compact .frame-bg button {padding:2px 4px; min-width:0; min-height:18px; font-size:12px;}
.prefs.compact .frame-bg .tabs button {padding:2px; font-size:11px;}
.prefs.compact .tabs, .prefs.compact .footer {padding:3px;}
.prefs .target {background:#84b5c1; border-radius:3px;}
.prefs .frame-bg button.move {padding:1px 5px; min-width:20px; min-height:24px;}
.prefs .error {color:#872600; font-weight:bold;}
.prefs entry, .prefs spinbutton, .prefs textview text, .prefs popover contents, .prefs listview {
  background:#f9fbfc; color:#192631;}
.prefs spinbutton text, .prefs entry text {color:inherit;}
.prefs listview row:selected, .prefs selection {background:#235870; color:white;}
window.prefs.night, .prefs.night .frame-bg {background:#242b31; color:#edf1f4;}
.prefs.night .tabs {background:linear-gradient(#3c4853,#242c33); border-color:#12171b;}
.prefs.night .sheet {background:#313b43; border-color:#151b21 #52616c #52616c #151b21;}
.prefs.night .detail {color:#c0ced8;}
.prefs.night .frame-bg button {
  color:#f2f6fa; background:linear-gradient(#53616d,#39444e);
  border-color:#76848f #1b2227 #1b2227 #76848f;}
.prefs.night .frame-bg button:hover {background:#586a78;}
.prefs.night .frame-bg button:checked, .prefs.night .frame-bg button:active,
.prefs.night .frame-bg button.save:not(:disabled) {
  background:linear-gradient(#276b78,#155463); color:white; border-color:#112d34 #70a4ad #70a4ad #112d34;}
.prefs.night checkbutton {color:#edf1f4;}
.prefs.night checkbutton:checked, .prefs.night .target {background:#235663;}
.prefs.night check, .prefs.night radio {background:#1f272d; border-color:#8998a3;}
.prefs.night check:checked, .prefs.night radio:checked {background:#176675; color:white;}
.prefs.night .footer {border-color:#53636e;}
.prefs.night .error {color:#ffb89e;}
.prefs.night entry, .prefs.night spinbutton, .prefs.night textview text,
.prefs.night popover contents, .prefs.night listview {background:#20272d; color:#f0f3f6;}
.prefs.night listview row:selected, .prefs.night selection {background:#286c7a; color:white;}
.prefs.night separator {background:#586672;}
"""


def box(vertical=False, spacing=8):
    return Gtk.Box(orientation=Gtk.Orientation.VERTICAL if vertical else Gtk.Orientation.HORIZONTAL,
                   spacing=spacing)


def label(text, style=None):
    item = Gtk.Label(label=text, xalign=0, wrap=True)
    if style:
        item.add_css_class(style)
    return item


DEFAULT_LAYOUT = "right,0,0,left,0,0,bottom,0,0,3"

def preview(area, cr, w, h, mode, maximized, edges, always, wire, hot):
    """Illustrate stacking and the three physical reveal targets."""
    def rect(x, y, width, height, color):
        cr.set_source_rgb(*(v / 255 for v in bytes.fromhex(color)))
        cr.rectangle(x, y, width, height)
        cr.fill()

    cr.scale(w / 208, h / 148)
    rect(0, 0, 208, 148, "162536")
    rect(2, 2, 204, 144, "223d58")
    rect(3, 3, 202, 142, "304c67")

    parts = wire.split(",")
    sides = dict(zip(PANELS, parts[0:9:3]))
    gaps = dict(zip(PANELS, [int(v)//6 for v in parts[1:9:3]]))
    def icons(visible):
        for i, (panel, edge) in enumerate(sides.items()):
            if panel not in visible:
                continue
            count = (3, 1, 2)[i]
            offset = min(int(parts[3*i+2])//6, (200 if edge == "bottom" else 104)-20*count)
            for n in range(count):
                a = 3+offset+n*20
                gap = gaps[panel]
                x, y = {"right": (185-gap, a), "left": (3+gap, a), "bottom": (a, 125-gap)}[edge]
                rect(x, y, 20, 20, "142433")
                rect(x, y, 19, 19, "ecf2f6")
                rect(x+1, y+1, 18, 18, "899aaa")
                rect(x+4, y+4, 11, 11, ("405366", "a65934", "537464")[i])
                rect(x+5, y+5, 9, 7, "e3ebef")
                rect(x+8, y+15, 4, 2, "ffbc53")
    if edges:
        icons(PANELS)
        for panel, side in sides.items():
            if panel not in always:
                rect(*{"left": (2, 33, 3, 80), "right": (203, 33, 3, 80),
                        "bottom": (32, 143, 144, 3)}[side], "ffbc53")
        if hot:
            corner = int(parts[-1])
            rect(196 if corner%2 else 2, 136 if corner>=2 else 2, 10, 10, "ffbc53")
        return
    if mode == "overlap" and not maximized:
        icons(PANELS.keys() - always)
    x, y, width, height = (54, 18, 137, 93)
    if maximized:
        margins = {sides[k]: 23+gaps[k] for k in always}
        x, y = 3+margins.get("left", 0), 3
        width = 205-margins.get("right", 0)-x
        height = 145-margins.get("bottom", 0)-y
    rect(x, y, width, height, "142432")
    rect(x+1, y+1, width-2, height-2, "edf1f4")
    rect(x+1, y+1, width-2, 12, "137183")
    rect(x+width-11, y+3, 8, 8, "d2dce5")
    for i, length in enumerate([.55, .74, .68, .37]):
        rect(x+10, y+26+i*9, int(width*length), 3, "b1bec9")
    icons(PANELS if mode == "maximized" and not maximized else always)


# Keep this bit order in sync with status::ITEMS, independent of display order.
INDICATORS = dict(Clock="時計", Network="ネットワーク", IME="入力モード", Volume="音量",
                  Battery="バッテリー", Bluetooth="Bluetooth", Bell="通知ベル", Tray="システムトレイ")


def decode_list(value):
    return [s for s in base64.b64decode(value[1:]).decode().split(";") if s]


class StatusPage:
    def __init__(self, page, compact, refresh):
        self.refresh = refresh
        self.loading = False
        self.known = set()
        self.apps = {}
        self.master = Gtk.CheckButton(label=tr("Dock にステータスを表示する"))
        page.append(self.master)
        self.master.connect("toggled", self.changed)
        columns = box(compact, 16)
        page.append(columns)
        left = box(True, 4)
        columns.append(left)
        left.append(label(tr("左の取っ手をドラッグして並べ替え"), "detail"))
        self.rows = box(True, 3)
        left.append(self.rows)
        self.controls = {}
        self.drags = {}
        for key, title in INDICATORS.items():
            row = box(spacing=4)
            self.rows.append(row)
            grip = Gtk.Label(label="⠿", width_request=27)
            grip.set_cursor_from_name("grab")
            grip.set_tooltip_text(tr("{item}を移動").format(item=tr(title)))
            drag = Gtk.GestureDrag()
            grip.add_controller(drag)
            drag.connect("drag-update", self.drag, key, False)
            drag.connect("drag-end", self.drag, key, True)
            drag.connect("cancel", lambda *_: self.highlight(None))
            self.drags[key] = drag
            row.append(grip)
            check = Gtk.CheckButton(label=tr(title), hexpand=True)
            check.connect("toggled", self.changed)
            row.append(check)
            up, down = Gtk.Button(label="↑"), Gtk.Button(label="↓")
            for button, delta, hint in [(up, -1, "{item}を上へ"), (down, 1, "{item}を下へ")]:
                button.add_css_class("move")
                button.set_tooltip_text(tr(hint).format(item=tr(title)))
                button.connect("clicked", lambda _, k=key, d=delta: self.move(k, d))
                row.append(button)
            self.controls[key] = row, check, up, down
        right = box(True)
        right.set_hexpand(True)
        columns.append(right)
        header = box()
        right.append(header)
        title = label(tr("トレイのアプリ"), "heading")
        title.set_hexpand(True)
        header.append(title)
        self.reload = Gtk.Button(label=tr("更新"))
        self.reload.connect("clicked", self.request)
        header.append(self.reload)
        right.append(label(tr("起動中のアプリと非表示にした項目を一覧に表示します。"), "detail"))
        self.listing = box(True, 4)
        right.append(self.listing)
        right.append(Gtk.Separator())
        right.append(label(tr("アイコンを隠してもアプリの実行や通知の受信は続きます。"), "detail"))
        right.append(label(tr("機器やサービスが利用できない項目は自動的に省略されます。"), "detail"))

    def request(self, *_):
        if self.reload.get_sensitive():
            self.reload.set_sensitive(False)
            print("list", flush=True)

    def changed(self, *_):
        if not self.loading:
            self.refresh()

    def highlight(self, target):
        for key, (row, *_) in self.controls.items():
            (row.add_css_class if key == target else row.remove_css_class)("target")

    def drag(self, gesture, dx, dy, key, finish):
        row = self.controls[key][0]
        delta = round(dy / (row.get_height() + self.rows.get_spacing()))
        idx = max(0, min(len(self.order)-1, self.order.index(key) + delta))
        self.highlight(None if finish else self.order[idx])
        if finish:
            self.move(key, delta)

    def move(self, key, delta):
        idx = max(0, min(len(self.order)-1, self.order.index(key) + delta))
        self.order.remove(key)
        self.order.insert(idx, key)
        self.arrange()
        self.changed()

    def arrange(self):
        prev = None
        for i, key in enumerate(self.order):
            row, _, up, down = self.controls[key]
            self.rows.reorder_child_after(row, prev)
            up.set_sensitive(i > 0)
            down.set_sensitive(i+1 < len(self.order))
            prev = row

    def hidden(self):
        return [key for key, check in self.apps.items() if not check.get_active()]

    def populate(self, active, hidden):
        self.known.update(hidden)
        self.apps.clear()
        while child := self.listing.get_first_child():
            self.listing.remove(child)
        keys = set(self.known)
        for ident in active:
            # A pre-existing wildcard stays a single rule when edited.
            if not any((k.endswith("*") and ident.startswith(k[:-1])) or
                       (k == "dropbox" and ident == "dropbox-client-*") for k in keys):
                keys.add(ident)
        for key in sorted(keys):
            title = "Dropbox" if key in ("dropbox", "dropbox-client-*") else key
            check = Gtk.CheckButton(active=key not in hidden)
            text = Gtk.Label(label=title, xalign=0, max_width_chars=24,
                             ellipsize=Pango.EllipsizeMode.END)
            check.set_child(text)
            check.set_tooltip_text(key)
            check.connect("toggled", self.changed)
            self.listing.append(check)
            self.apps[key] = check
        if not keys:
            self.listing.append(label(tr("表示できるアプリはありません。")))
        self.active = active
        self.reload.set_sensitive(True)

    def select(self, values):
        master, order, flags, hidden = values
        self.loading = True
        self.master.set_active(master == "1")
        self.order = order.split(",")
        self.arrange()
        for (_, check, *_), flag in zip(self.controls.values(), flags):
            check.set_active(flag == "1")
        self.populate(getattr(self, "active", []), decode_list(hidden))
        self.loading = False

    def values(self):
        flags = "".join(str(int(c.get_active())) for _, c, *_ in self.controls.values())
        encoded = base64.b64encode(";".join(self.hidden()).encode()).decode()
        return str(int(self.master.get_active())), ",".join(self.order), flags, "x"+encoded


HELP_TOPICS = {
    "リモートアクセス": "remote",
    "LaterStep について": "updates",
    "表示方法": "visibility", "呼び出し": "reveal", "常時表示": "always", "配置": "placement",
    "ワークスペース": "workspaces", "アプリメニュー": "apps", "ステータス": "status",
    "通知": "notices", "セッション": "session", "外観": "appearance", "背景": "background",
    "窓の装飾": "decoration", "視覚効果": "effects", "テーマ": "themes",
    "ディスプレイ": "display", "マウス": "mouse", "キーボード": "keyboard", "電源管理": "power",
}


class Preferences:
    def __init__(self, app, start_appearance=False):
        self.saved = (*sys.argv[1:4], sys.argv[9], sys.argv[19], sys.argv[20], os.environ.get("LATERSTEP_MEDIA_POSITION","end"))
        self.saved_layout = sys.argv[10]
        self.updating = False
        self.incoming = b""
        self.busy = False
        self.win = Gtk.ApplicationWindow(application=app, title=tr("デスクトップ設定"))
        use_settings_frame(self.win)
        self.win.add_css_class("prefs")
        self.win.set_default_size(900, 680)
        monitor = self.win.get_display().get_monitors().get_item(0)
        self.monitor_width = 1920
        compact = False
        if monitor:
            bounds = monitor.get_geometry()
            if bounds.width < 940 or bounds.height < 700:
                self.win.maximize()
            self.monitor_width = bounds.width * monitor.get_scale_factor()
            compact = bounds.width < 870
            if compact:
                self.win.add_css_class("compact")
        provider = Gtk.CssProvider()
        provider.load_from_data(CSS)
        Gtk.StyleContext.add_provider_for_display(self.win.get_display(), provider, 800)
        root = box(True, 0)
        root.add_css_class("frame-bg")
        self.win.set_child(root)
        body = box(compact, 0)
        root.append(body)
        tabs = box(True, 4)
        self.selector = SettingsChoice()
        if compact:
            body.append(self.selector)
        else:
            nav = Gtk.ScrolledWindow(propagate_natural_width=True, hexpand=False)
            nav.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
            nav.set_child(tabs)
            # A notification can open the last category before the first layout.
            self.navigation = nav.get_vadjustment()
            self.navigation.connect("changed", lambda adj: GLib.idle_add(self.reveal_info, adj))
            body.append(nav)
        tabs.add_css_class("tabs")
        scroll = Gtk.ScrolledWindow(vexpand=True)
        body.append(scroll)
        self.scroll = scroll
        scroll.set_hexpand(True)
        sheet = box(compact, 18)
        sheet.add_css_class("sheet")
        for side in ("top", "bottom", "start", "end"):
            getattr(sheet, "set_margin_" + side)(14)
        scroll.set_child(sheet)
        left = box(True)
        self.left = left
        sheet.append(left)
        left.append(label(tr("配置例"), "heading"))
        self.picture = Gtk.DrawingArea(content_width=208, content_height=148)
        self.picture.set_draw_func(self.draw)
        self.picture.set_halign(Gtk.Align.START)
        left.append(self.picture)
        self.maximized = Gtk.CheckButton(label=tr("最大化をプレビュー"))
        self.maximized.connect("toggled", lambda *_: self.picture.queue_draw())
        left.append(self.maximized)
        left.append(label(tr("常時表示のページでパネルごとに余白を選べます。"), "detail"))
        self.stack = Gtk.Stack(hexpand=True, hhomogeneous=False, vhomogeneous=False)
        if compact:
            sheet.prepend(self.stack)
        else:
            sheet.append(self.stack)
        self.buttons = {}
        self.tabs = []
        self.extra = {}
        self.current_extra = None
        self.hardware = Equipment(self)
        icon_theme = Gtk.IconTheme.get_for_display(self.win.get_display())
        fallbacks = {"transform-move": "object-flip-horizontal-symbolic",
                     "preferences-desktop-effects": "starred-symbolic"}
        for name, icon, options in [("表示方法", "preferences-desktop-display", MODES),
                                    ("呼び出し", "input-mouse", REVEAL),
                                    ("常時表示", "preferences-desktop", PANELS),
                                    ("ステータス", "utilities-system-monitor", {}),
                                    ("外観", "preferences-desktop-theme", {}),
                                    ("背景", "preferences-desktop-wallpaper", {}),
                                    ("配置", "transform-move", {}),
                                    ("ディスプレイ", "video-display", {}),
                                    ("マウス", "input-mouse", {}),
                                    ("キーボード", "input-keyboard", {}),
                                    ("電源管理", "battery", {}),
                                    ("セッション", "system-log-out", {}),
                                    *((title, icon, {}) for title, icon in EXTRA_PAGES),
                                    ("テーマ", "preferences-desktop-theme", {}),
                                    ("LaterStep について", "help-about", {}),
                                    ("ヘルプ", "help-browser", {}),
                                    *([("リモートアクセス", "network-workgroup", {})] if os.getenv("LATERSTEP_RDP_PAGE") in ("1", "session") else [])]:
            tab = Gtk.ToggleButton()
            content = box(False, 8)
            tab.set_hexpand(True)
            if icon in fallbacks and not icon_theme.has_icon(icon):
                symbolic = icon + "-symbolic"
                icon = symbolic if icon_theme.has_icon(symbolic) else fallbacks[icon]
            image = Gtk.Image.new_from_icon_name(icon)
            image.set_pixel_size(22)
            if not compact:
                content.append(image)
            content.append(Gtk.Label(label=tr(name), xalign=0))
            tab.set_child(content)
            if self.tabs:
                tab.set_group(self.tabs[0])
            self.tabs.append(tab)
            page = box(True, 5)
            self.stack.add_named(page, name)
            if options:
                page.append(label(tr(name), "heading"))
            elif name == "リモートアクセス":
                self.remote_page(page)
            elif name == "LaterStep について":
                self.updates = UpdatePage(page)
            elif name == "ヘルプ":
                page.append(label(tr("ヘルプ"), "heading"))
                page.append(label(tr("同梱のヘルプをブラウザーで開きます。設定画面では F1 で表示中の項目の説明を読めます。"), "detail"))
                for title, topic in [("ヘルプの目次", "home"), ("基本操作", "basics"),
                                     ("デスクトップ設定", "settings"), ("キーボードショートカット", "shortcuts"),
                                     ("困ったとき", "trouble")]:
                    button = Gtk.Button(label=tr(title))
                    button.connect("clicked", open_help_topic, topic)
                    page.append(button)
            elif name == "テーマ":
                self.themes = ThemePage(self, page)
            elif len(self.tabs) > 12:
                self.extra[name] = DesktopPage(self, page, len(self.tabs)-13)
            elif name == "ディスプレイ":
                self.hardware.build_display(page)
            elif name == "セッション":
                self.session = SessionPage(self, page)
            elif name == "電源管理":
                self.hardware.build_power(page)
            elif name == "マウス":
                mouse = page
            elif name == "キーボード":
                self.hardware.build_input(mouse, page)
            elif name == "配置":
                self.build_layout(page)
            elif name == "外観":
                style_page = page
                page.set_spacing(10 if compact else 14)
                self.menu_style = combo({"modern": "モダン", "classic": "クラシック"})
                self.menu_style.connect("changed", lambda *_: self.refresh() if not self.updating else None)
                row(page, "メニューの表示方法", self.menu_style)
                page.append(label(tr("デスクトップを右クリックすると、モダンでは同じ場所に、クラシックでは横に子メニューが開きます。"), "detail"))
                page.append(Gtk.Separator())
            elif name == "背景":
                *design, self.saved_lock = base64.b64decode(sys.argv[8]).decode().split("\n")
                self.saved_design = tuple(design)
                self.design = DesignPages(self, style_page, page, compact, self.saved_design)
            else:
                self.indicators = StatusPage(page, compact, self.refresh)
                self.indicators.select(sys.argv[4:8])
                self.saved_status = self.indicators.values()
            if options is PANELS:
                page.append(label(tr("選んだ場所は常に手前に表示し、最大化した窓と重ならないようにします。")))
            first = None
            for key, (title, hint) in options.items():
                button = Gtk.CheckButton(label=tr(title))
                if first and options is not PANELS:
                    button.set_group(first)
                else:
                    first = button
                self.buttons[key] = button
                page.append(button)
                detail = label(tr(hint), "detail")
                detail.set_margin_start(27)
                page.append(detail)
                button.connect("toggled", self.changed)
            if options is PANELS:
                page.append(Gtk.Separator())
                page.append(label(tr("選ばなかった場所には「表示方法」の設定が適用されます。"), "detail"))
            if options is MODES:
                page.append(Gtk.Separator())
                self.group_minimized = Gtk.CheckButton(label=tr("同じアプリの窓をまとめる"))
                self.group_minimized.connect("toggled", lambda *_: self.refresh() if not self.updating else None)
                page.append(self.group_minimized)
                page.append(label(tr("クリックで最小化した窓を順に戻し、すべて戻ると窓を切り替えます。"), "detail"))
                page.append(Gtk.Separator())
                self.media = combo({"end": "実行中アイコンの反対端", "start": "実行中アイコンの隣",
                                    "tl": "左上", "tr": "右上", "bl": "左下", "br": "右下", "off": "非表示"})
                self.media.connect("changed", lambda *_: self.refresh() if not self.updating else None)
                row(page, "リムーバブルメディア", self.media)
            if options is REVEAL:
                self.corner = Gtk.CheckButton(label=tr("デスクトップ表示・復元を有効にする"))
                self.corner.connect("toggled", self.changed)
                page.append(self.corner)
                self.angle = SettingsChoice()
                for title in (tr("左上"), tr("右上"), tr("左下"), tr("右下")):
                    self.angle.append_text(title)
                self.angle.connect("changed", lambda *_: self.layout_changed())
                page.append(self.angle)
                page.append(Gtk.Separator())
                page.append(label(tr("各辺の両端からアイコン1個分を除いた範囲で呼び出せます。")))
                page.append(label(tr("常に表示する場合は呼び出し不要です。GNOME 上の試作では待機操作を使います。"), "detail"))
            tab.connect("toggled", self.switch, name)
        groups = [("Dock と Clip", [0, 1, 2, 6]), ("デスクトップ", [12, 13, 3, 15, 11]), ("外観と背景", [4, 5, 14, 16, 17]), ("機器と電源", [7, 8, 9, 10]), ("その他", [18, 19])]
        if os.getenv("LATERSTEP_RDP_PAGE") in ("1", "session"):
            groups[-1][1].insert(0, 20)
        for group, indices in groups:
            heading = label(tr(group), "category")
            tabs.append(heading)
            for i in indices:
                tabs.append(self.tabs[i])
                name = self.tabs[i].get_child().get_last_child().get_text()
                self.selector.append(str(i), tr(group) + " / " + name)
        self.selector.connect("changed", lambda w: self.tabs[int(w.get_active_id())].set_active(True))

        footer = box()
        footer.add_css_class("footer")
        root.append(footer)
        self.help = help_button(self.win, lambda: "home" if self.stack.get_visible_child_name() == "ヘルプ"
                                else "settings-" + HELP_TOPICS[self.stack.get_visible_child_name()])
        footer.append(self.help)
        self.status = label("")
        self.status.set_hexpand(True)
        if compact:
            footer.set_spacing(3)
        self.status.set_ellipsize(Pango.EllipsizeMode.END)
        if compact:
            sheet.prepend(self.status)
        else:
            footer.append(self.status)
        self.reset = Gtk.Button(label=tr("初期値"))
        self.revert = Gtk.Button(label=tr("元に戻す"))
        self.save = Gtk.Button(label=tr("保存"))
        self.save.add_css_class("save")
        close = Gtk.Button(label=tr("閉じる"))
        for button in (self.reset, self.revert, self.save, close):
            footer.append(button)
        for w in self.hardware.controls:
            signal = "value-changed" if isinstance(w, Gtk.SpinButton) else "toggled" if isinstance(w, Gtk.CheckButton) else "changed"
            w.connect(signal, lambda *_: self.refresh())
        self.reset.connect("clicked", lambda *_: self.defaults())
        self.revert.connect("clicked", lambda *_: self.restore_page())
        self.save.connect("clicked", self.submit)
        close.connect("clicked", lambda *_: self.win.close())
        self.win.connect("close-request", lambda *_: self.busy or self.updates.installing)
        self.select(self.saved, self.saved_status, self.saved_design)
        show_updates = os.getenv("LATERSTEP_ABOUT") == "1" or self.updates.preview
        remote_first = os.getenv("LATERSTEP_RDP_PAGE") == "1" or (
            os.getenv("LATERSTEP_RDP_PAGE") == "session" and os.getenv("LATERSTEP_LOCALE_TEST") == "1"
            and os.getenv("LATERSTEP_LOCALE_PAGE") == "remote" and
            (not show_updates or os.getenv("LATERSTEP_PACKAGE_PREVIEW") == "1"))
        self.tabs[20 if remote_first else 18 if show_updates else 4 if start_appearance else 0].set_active(True)
        GLib.io_add_watch(0, GLib.IO_IN | GLib.IO_HUP | GLib.IO_ERR, self.reply)
        if self.updates.preview and self.tabs[18].get_active():
            self.updates.management.connect("map", lambda *_: print(
                "settings-cleanup-ready", file=sys.stderr, flush=True))
        if remote_first and hasattr(self, "navigation"):
            self.win.set_focus(self.tabs[20])
        self.win.present()

    def build_layout(self, page):
        page.append(label(tr("辺への配置"), "heading"))
        grid = Gtk.Grid(column_spacing=8, row_spacing=8)
        self.positions = []
        for col, title in enumerate((tr("対象"), tr("辺"), tr("離隔 (px)"))):
            grid.attach(label(title, "detail"), col, 0, 1, 1)
        for i, title in enumerate(("Dock", "Clip", tr("アプリ"))):
            edge = SettingsChoice()
            for key, caption in zip(("right", "left", "bottom"), (tr("右辺"), tr("左辺"), tr("底辺"))):
                edge.append(key, caption)
            gap = Gtk.SpinButton.new_with_range(0, 100, 1)
            self.positions.append((edge, gap))
            edge.connect("changed", self.swap, i)
            gap.connect("value-changed", lambda *_: self.layout_changed())
            for col, widget in enumerate((label(title), edge, gap)):
                grid.attach(widget, col, i+1, 1, 1)
        page.append(grid)
        page.append(label(tr("同じ辺を選ぶと、二つの列が入れ替わります。"), "detail"))
        reset = Gtk.Button(label=tr("初期配置に戻す"))
        reset.connect("clicked", lambda *_: self.set_layout(DEFAULT_LAYOUT[:-1]+str(self.angle.get_active())))
        page.append(reset)
        self.edit = Gtk.Button(label=tr("配置編集モード"))
        self.edit.connect("clicked", self.edit_mode)
        page.append(self.edit)
        page.append(label(tr("変更を保存してから編集できます。設定画面を閉じ、移動する列をドラッグしてください。Esc で中止します。"), "detail"))
        page.append(label(tr("四方向矢印が出る外周を左ドラッグすると全体を移動できます。Alt＋左ドラッグも使えます。"), "detail"))

    def edit_mode(self, *_):
        print("edit", flush=True)
        self.win.close()

    def set_layout(self, wire):
        self.updating = True
        fields = wire.split(",")
        self.edges = fields[:9:3]
        self.offsets = fields[2:9:3]
        for i, (edge, gap) in enumerate(self.positions):
            edge.set_active_id(self.edges[i])
            gap.set_value(int(fields[i*3+1]))
        self.angle.set_active(int(fields[9]))
        self.updating = False
        self.refresh()

    def layout_changed(self):
        if not self.updating and hasattr(self, "edges"):
            self.refresh()

    def swap(self, combo, i):
        if self.updating:
            return
        j = self.edges.index(combo.get_active_id())
        self.edges[i], self.edges[j] = self.edges[j], self.edges[i]
        self.offsets[i], self.offsets[j] = self.offsets[j], self.offsets[i]
        self.updating = True
        self.positions[j][0].set_active_id(self.edges[j])
        self.updating = False
        self.refresh()

    def layout(self):
        values = []
        for i, (_, gap) in enumerate(self.positions):
            values.extend([self.edges[i], str(gap.get_value_as_int()), self.offsets[i]])
        return ",".join([*values, str(self.angle.get_active())])

    def session_remote_page(self, page):
        page.set_spacing(12)
        sharing = box(True, 12)
        page.append(sharing)
        outer = page
        page = sharing
        page.append(label(tr("この画面を共有するには、接続のたびにこの PC で許可します。"), "detail"))
        page.append(Gtk.Separator())
        indicator = label("", "heading")
        page.append(indicator)
        actions = box(False, 8)
        page.append(actions)
        buttons = {}
        for cmd, title in [("start", "接続を待ち受ける"), ("details", "接続情報を表示"), ("stop", "待受・共有を停止")]:
            button = Gtk.Button(label=tr(title))
            button.connect("clicked", lambda _, op=cmd: send(op))
            actions.append(button)
            buttons[cmd] = button
        buttons["start"].add_css_class("save")
        note = label("", "detail")
        page.append(note)
        page.append(Gtk.Separator())
        set_sharing, set_quality = connection_guide(page)
        page.append(label(tr("Alt＋Shift＋F8 で待受を開始し、Alt＋Shift＋S で停止できます。"), "detail"))
        states = {
            "idle": ("停止中", "待受を開始すると、接続情報がこの PC に表示されます。"),
            "busy": ("利用できません", "ほかの画面共有や操作を終了してからお試しください。"),
            "starting": ("待受を準備中", "接続情報を準備しています。"),
            "waiting": ("接続待ち", "パスワードは今回限りです。接続情報の撮影や保存は避けてください。"),
            "auth": ("認証中", "接続元で証明書の指紋を確認してください。"),
            "retry": ("再接続待ち", "認証中に通信が途切れました。SSH 転送を維持し、自動再接続時も同じ証明書の指紋を照合してください。"),
            "permission": ("現地の許可待ち", "画面中央で共有範囲を選んでください。30秒で自動的に拒否します。"),
            "view": ("閲覧のみ", "接続元ではマウスとキーボードを操作できません。"),
            "control": ("遠隔操作中", "この PC のキー操作やクリックでも停止できます。"),
        }
        ended = {
            "start_failed": ("待受を開始できません", "ほかの待受を終了し、共有用パッケージの導入を確認してください。"),
            "port_busy": ("待受ポートを使用中", "この PC の 43389 番ポートが使用中です。ほかの待受や SSH 転送を確認してください。"),
            "request_failed": ("RDP 接続要求を受信できません", "接続元の SSH 転送と RDP の接続先を確認し、待受からやり直してください。"),
            "auth_expired": ("認証期限切れ", "認証時間は合計3分です。証明書の確認手順を準備し、新しい接続情報でやり直してください。"),
            "retry_expired": ("再接続期限切れ", "再接続を待ちましたが接続できませんでした。SSH 転送を確認し、待受からやり直してください。"),
            "wait_expired": ("待受期限切れ", "SSH 転送を確認し、もう一度待受を開始して5分以内に接続してください。"),
            "auth_failed": ("認証・接続の未完了", "新しく待受を開始し、今回のパスワードと証明書を確認してください。"),
            "approval_expired": ("許可期限切れ", "再度接続し、30秒以内にこの PC で許可してください。"),
            "declined": ("共有を許可せず終了", "共有する場合は待受からやり直してください。"),
            "disconnected": ("接続終了", "接続元の窓を閉じ、再接続時は SSH 転送を確認して待受からやり直してください。"),
            "stopped": ("停止中", "待受・共有を停止しました。次回は新しい接続情報を使います。"),
        }
        states.update(ended)

        packages = RemotePackages(self.updates, outer, sharing)
        self.updates.packages = packages

        def send(cmd):
            if cmd == "start":
                set_sharing(True)
            if cmd != "status":
                for b in buttons.values():
                    b.set_sensitive(False)
            print("remote", cmd, flush=True)

        def update(state):
            if state in ("managed", "blocked"):
                self.updates.authorized(state == "managed")
                return
            state, spec, remaining = remote_status(state)
            if packages.demo:
                state = "idle" if packages.simulated else "absent"
                sharing.set_sensitive(False)
            # A missing helper must not hide the package management page.
            available = packages.available if state == "busy" else state != "absent"
            packages.state(state in ("idle", "absent") or state in ended, available)
            if not available:
                return
            title, hint = states[state]
            indicator.set_text(tr(title) + remaining)
            note.set_text(tr(hint))
            stopped = state in ("idle", "busy") or state in ended
            valid_size = set_quality(spec, state == "idle" or state in ended)
            set_sharing(not stopped)
            if spec and not valid_size and state == "idle":
                note.set_text(tr("この画面寸法では共有できません。別の画質または解像度を選んでください。"))
            buttons["start"].set_visible(stopped)
            buttons["start"].set_sensitive(stopped and state != "busy" and valid_size)
            buttons["details"].set_visible(state in ("waiting", "auth", "retry"))
            buttons["details"].set_sensitive(True)
            buttons["stop"].set_visible(not stopped)
            buttons["stop"].set_sensitive(True)

        self.remote_update = update
        update("busy")
        # Only these two pages can request package changes. The pipe never carries credentials.
        timers = {}

        def mapped(widget):
            packages.state(False, False)
            if widget == outer:
                self.updates.refresh()
            send("status")
            timers[widget] = GLib.timeout_add(500, lambda: send("status") or True)

        for widget in (outer, self.stack.get_child_by_name("LaterStep について")):
            widget.connect("map", mapped)
            widget.connect("unmap", lambda w: GLib.source_remove(timers.pop(w)))

    def remote_page(self, page):
        page.append(label(tr("デスクトップ共有"), "heading"))
        if os.getenv("LATERSTEP_RDP_PAGE") == "session":
            return self.session_remote_page(page)
        from pathlib import Path
        directory = Path(os.environ["XDG_RUNTIME_DIR"])
        paired = os.getenv("LATERSTEP_XVFB_TEST") == "pair"
        page.append(label(tr("この PC 内で試験画面だけを共有します。認証は試験用の接続元が行います。") if paired else
                          tr("試験画面だけを共有します。接続には SSH と今回限りのパスワードが必要です。"), "detail"))
        once = Gtk.CheckButton(label=tr("今回だけ無人接続を許可する"))
        page.append(once)
        page.append(label(tr("通常は接続ごとに現地で確認します。無人接続では認証後すぐに画面の閲覧と操作が可能になります。"), "detail"))
        indicator = label("")
        page.append(indicator)
        actions = box(False, 8)
        page.append(actions)
        start = Gtk.Button(label=tr("接続を待ち受ける"))
        once.connect("toggled", lambda button: start.set_label(
            tr("無人接続を1回許可して待ち受ける") if button.get_active() else tr("接続を待ち受ける")))
        stop = Gtk.Button(label=tr("待受・共有を停止"))
        actions.append(start)
        actions.append(stop)
        page.append(label(tr("緑の PASS が出たら試験画面をクリックして停止してください。") if paired else
                          tr("接続情報は試験を起動した端末に表示します。遠隔操作中は現地のキーやクリックでも停止できます。"), "detail"))
        states = {"waiting": "接続待ち", "authenticating": "認証中", "permission": "現地の許可待ち",
                  "control": "遠隔操作中", "view": "閲覧のみ", "stopped": "停止中"}

        def refresh_remote():
            try:
                state = (directory / "rdp-state").read_text()
            except OSError:
                state = "stopped"
            indicator.set_text(tr(states.get(state, "停止中")))
            started = (directory / "rdp-start").exists()
            once.set_sensitive(not started)
            if started:
                once.set_active((directory / "rdp-start").read_text() == "unattended")
            start.set_sensitive(not started)
            stop.set_sensitive(started and not (directory / "rdp-stop").exists())
            return True

        def signal_remote(widget, flag):
            if flag == "rdp-start":
                # Publish the complete choice atomically without replacing a prior grant.
                import tempfile
                with tempfile.NamedTemporaryFile(dir=directory) as choice:
                    choice.write(b"unattended" if once.get_active() else b"confirm")
                    choice.flush()
                    try:
                        os.link(choice.name, directory / flag)
                    except FileExistsError:
                        pass
            else:
                (directory / flag).touch()
            refresh_remote()

        start.connect("clicked", signal_remote, "rdp-start")
        stop.connect("clicked", signal_remote, "rdp-stop")
        refresh_remote()
        GLib.timeout_add(500, refresh_remote)

    def reveal_info(self, adjustment):
        if getattr(self, "info_page", False):
            adjustment.set_value(adjustment.get_upper() - adjustment.get_page_size())

    def switch(self, tab, name):
        if tab.get_active():
            self.theme_page = name == "テーマ"
            self.current_extra = self.extra.get(name)
            if self.current_extra:
                self.current_extra.populate()
            self.session_page = name == "セッション"
            print("session open" if self.session_page else "session closed", flush=True)
            if self.session_page:
                self.session.open_manual()
            self.session.clear_confirmation()
            self.power_page = tab == self.tabs[10]
            self.input_page = tab in self.tabs[8:10]
            self.info_page = name in ("LaterStep について", "ヘルプ", "リモートアクセス")
            if hasattr(self, "navigation"):
                self.reveal_info(self.navigation)
            self.help.set_visible(name != "ヘルプ")
            if name == "LaterStep について":
                self.updates.refresh()
            self.display_page = tab == self.tabs[7]
            for w in (self.save, self.reset, self.revert):
                w.set_visible(not self.display_page and not self.info_page)
            self.save.set_label(tr("電源設定を保存" if self.power_page else "入力を保存" if self.input_page else "保存"))
            self.refresh()
            self.selector.set_active_id(str(self.tabs.index(tab)))
            self.scroll.get_vadjustment().set_value(0)
            status = tab == self.tabs[3]
            self.left.set_visible(tab in self.tabs[:3] or name == "配置")
            self.stack.set_visible_child_name(name)
            if status:
                self.indicators.request()
            self.maximized.set_visible(tab == self.tabs[0])
            self.picture.queue_draw()

    def draw(self, area, cr, w, h):
        preview(area, cr, w, h, self.values()[0],
                self.maximized.get_active() or self.tabs[2].get_active(),
                self.tabs[1].get_active(), self.checked(), self.layout(), self.corner.get_active())

    def checked(self):
        return {key for key in PANELS if self.buttons[key].get_active()}

    def values(self):
        mode, reveal = (next(k for k in group if self.buttons[k].get_active())
                        for group in (MODES, REVEAL))
        names = ",".join(k for k in PANELS if self.buttons[k].get_active())
        return (mode, reveal, "none" if mode == "always" else names or "none",
                str(self.corner.get_active()).lower(), str(self.group_minimized.get_active()).lower(), self.menu_style.get_active_id(), self.media.get_active_id())

    def restore_page(self):
        if self.theme_page:
            self.themes.button = None
            self.design.select(self.saved_design)
            return self.refresh()
        if self.current_extra:
            return self.current_extra.load(self.current_extra.saved)
        if self.session_page:
            return self.session.load(self.session.saved)
        if self.power_page:
            return self.hardware.load_power(self.hardware.power_saved)
        if self.input_page:
            self.hardware.load_input(self.hardware.saved)
        else:
            self.themes.button = None
            self.select(self.saved, self.saved_status, self.saved_design)

    def defaults(self):
        if self.theme_page:
            self.themes.button = None
            self.design.select((*STYLE_DEFAULT, WALL_DEFAULT, *([""]*(len(self.design.walls)-1))))
            return self.refresh()
        if self.current_extra:
            return self.current_extra.load(self.current_extra.defaults)
        if self.session_page:
            return self.session.load(("user", False, frozenset()))
        if self.power_page:
            return self.hardware.load_power(sys.argv[16])
        if self.input_page:
            self.hardware.load_input(sys.argv[13])
            return
        self.themes.button = None
        self.select(("overlap", "pressure", "none", "true", "false", "modern", "end"),
                    ("1", ",".join(INDICATORS), "1"*len(INDICATORS), "x"),
                    (*STYLE_DEFAULT, WALL_DEFAULT, *([""]*(len(self.design.walls)-1))))

        self.design.set_lock("solid|142431|142431|")
        self.set_layout(DEFAULT_LAYOUT)
        self.refresh()

    def select(self, values, indicators, design):
        self.design.set_lock(self.saved_lock)
        self.design.select(design)
        self.indicators.select(indicators)
        mode, reveal, names, corner, grouped, menu, media = values
        self.updating = True
        self.corner.set_active(corner == "true")
        self.group_minimized.set_active(grouped == "true")
        self.menu_style.set_active_id(menu)
        self.media.set_active_id(media)
        self.buttons[mode].set_active(True)
        self.buttons[reveal].set_active(True)
        for key in PANELS:
            self.buttons[key].set_active(mode == "always" or key in names.split(","))
        self.set_layout(self.saved_layout)

    def changed(self, button):
        if self.updating:
            return
        self.updating = True
        if button == self.buttons["always"]:
            for key in PANELS:
                self.buttons[key].set_active(button.get_active())
        elif self.buttons["always"].get_active() and len(self.checked()) < len(PANELS):
            self.buttons["overlap"].set_active(True)
        self.updating = False
        if button == self.corner or button.get_active() or button in (self.buttons[k] for k in PANELS):
            self.refresh()

    def refresh(self):
        if not hasattr(self, "edges"):
            return
        self.angle.set_sensitive(self.corner.get_active())
        dirty = (self.layout() != self.saved_layout or self.values() != self.saved or self.indicators.values() != self.saved_status
                 or self.design.lock_value() != self.saved_lock
                 or self.design.values() != self.saved_design or self.design.invalid_accent or self.themes.button is not None)
        error = self.design.error(self.saved_design)
        if self.current_extra:
            dirty, error = self.current_extra.values() != self.current_extra.saved, None
        elif getattr(self, "session_page", False):
            dirty, error = self.session.values() != self.session.saved, None
        elif getattr(self, "input_page", False):
            wire = self.hardware.input_wire()
            keys = [k for k in wire.split(",")[9:13] if k != "0"]
            error = "キーが重複しています" if len(set(keys)) != len(keys) else None
            dirty = wire != self.hardware.saved
        elif getattr(self, "power_page", False):
            dirty, error = self.hardware.power_wire() != self.hardware.power_saved, None
        elif getattr(self, "display_page", False) or getattr(self, "info_page", False):
            dirty, error = False, None
        self.save.set_sensitive(dirty and not error)
        self.revert.set_sensitive(dirty)
        self.edit.set_sensitive(not dirty)
        self.status.remove_css_class("error")
        if error:
            self.status.add_css_class("error")
        self.status.set_text(tr(error or ("未保存の変更" if dirty else "")))
        self.picture.queue_draw()

    def submit(self, *_):
        if self.busy:
            return
        if self.current_extra:
            return self.current_extra.save()
        if self.session_page:
            return self.session.save()
        if self.power_page:
            return self.hardware.request("idle "+self.hardware.power_wire())
        if self.input_page:
            self.hardware.request("input "+self.hardware.input_wire())
            return
        self.busy = True
        self.win.get_child().set_sensitive(False)
        encoded = base64.b64encode("\n".join((*self.design.values(), self.design.lock_value())).encode()).decode()
        if self.themes.button:
            encoded = self.themes.button + ":" + encoded
        print(*self.values(), self.layout(), *self.indicators.values(), encoded, flush=True)

    def reply(self, _, condition):
        if condition & (GLib.IO_HUP | GLib.IO_ERR):
            app = self.win.get_application()
            if app is not None:
                app.quit()
            return False
        self.incoming += os.read(0, 8192)
        while b"\n" in self.incoming:
            line, self.incoming = self.incoming.split(b"\n", 1)
            self.receive(line.decode())
        return True

    def receive(self, line):
        if line.startswith("remote "):
            self.remote_update(line[7:])
            return
        if line == "about":
            self.tabs[18].set_active(True)
            self.updates.refresh()
            return
        if line.startswith("palette "):
            self.design.receive_palette(line.split()[1:])
            return
        if line.startswith("dockapps "):
            self.session.show_dockapps(base64.b64decode(line[9:]).decode())
            return
        if line.startswith("login "):
            self.session.reload_manual()
            self.session.message.set_text(tr(line[6:]))
            return
        if line.startswith("hardware "):
            self.hardware.receive(line[9:])
            return
        if line.startswith("items "):
            self.indicators.populate(decode_list(line.split()[1]), self.indicators.hidden())
            return
        self.busy = False
        self.win.get_child().set_sensitive(True)
        if line == "ok":
            if self.themes.button:
                page = self.extra["窓の装飾"]
                page.saved["ButtonStyle"] = self.themes.button
                page.controls["ButtonStyle"].set_active_id(self.themes.button)
                self.themes.button = None
            self.saved_design = self.design.values()
            self.saved_lock = self.design.lock_value()
            self.saved_status = self.indicators.values()
            self.saved_layout = self.layout()
            self.saved = self.values()
            self.refresh()
            self.status.set_text(tr("保存しました"))
        else:
            self.status.add_css_class("error")
            self.status.set_text(tr("保存できませんでした"))


def activate(app):
    locale_test = os.environ.get("LATERSTEP_LOCALE_TEST") == "1"
    start_appearance = locale_test and os.environ.get("LATERSTEP_LOCALE_PAGE") == "appearance"
    app.dialog = Preferences(app, start_appearance)
    if locale_test:
        print("settings-ui-language=" + ("en" if tr("外観") == "Appearance" else "ja"), file=sys.stderr,
              flush=True)
        if app.dialog.stack.get_visible_child_name() == "外観":
            print("settings-start-page=appearance", file=sys.stderr, flush=True)


application = Gtk.Application(application_id="org.laterstep.ControlCenter",
                              flags=Gio.ApplicationFlags.NON_UNIQUE)
application.connect("activate", activate)
if __name__ == "__main__":
    application.run([])
