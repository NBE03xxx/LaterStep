"""Edit one launcher. Only the compositor writes the private settings file."""
import base64
import os
import shutil
import sys
import gi
gi.require_version("Gtk", "4.0")
from gi.repository import Gtk, GLib, GdkPixbuf, Gio

scope, name, command, destination, icon, mode, autostart, *spaces = sys.stdin.read().split("\n")
app = Gtk.Application(application_id="org.laterstep.PinSettings", flags=Gio.ApplicationFlags.NON_UNIQUE)


def open_editor(app):
    win = Gtk.ApplicationWindow(application=app, title=scope + " · " + tr("個別設定"), default_width=440)
    use_settings_frame(win)
    column = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=9)
    for side in ("top", "bottom", "start", "end"):
        getattr(column, "set_margin_" + side)(16)
    win.set_child(column)

    def caption(text):
        item = Gtk.Label(label=text, xalign=0, wrap=True, max_width_chars=42)
        column.append(item)
        return item

    caption(name).add_css_class("title-3")
    caption(tr("起動コマンド"))
    entry = Gtk.Entry(text=command, max_length=2048, placeholder_text=tr("空欄でアプリ標準の起動方法を使用"))
    column.append(entry)
    caption(tr("引数は引用符で囲めます。シェル展開は行いません。")).add_css_class("dim-label")
    caption(tr("起動先"))
    target = SettingsChoice()
    for text in [tr("現在のワークスペース"), *spaces]:
        target.append_text(text)
    target.set_active(int(destination))
    column.append(target)
    caption(tr("アイコン画像"))
    line = Gtk.Box(spacing=6)
    column.append(line)
    preview = Gtk.Image(pixel_size=48)
    line.append(preview)
    image = Gtk.Entry(text=icon, hexpand=True, placeholder_text=tr("空欄で標準画像を使用"))
    line.append(image)
    choose = Gtk.Button(label=tr("選択…"))
    line.append(choose)
    dock = Gtk.CheckButton(label=tr("X11 DockApp としてピン内に表示"), active=mode == "true")
    dedicated = sys.argv[1] == "dockapp"
    if dedicated:
        dock.set_active(True)
        dock.set_sensitive(False)
    column.append(dock)
    login = Gtk.CheckButton(label=tr("ログイン時に自動起動する"), active=autostart == "true")
    column.append(login)
    hint = caption(tr("専用のコマンドが必要です。左クリックで開始、右クリックから停止できます。"))
    message = caption("")
    message.add_css_class("error")
    buttons = Gtk.Box(spacing=8)
    column.append(buttons)
    reset, cancel, save = [Gtk.Button(label=tr(s)) for s in ["標準に戻す", "キャンセル", "保存"]]
    buttons.append(help_button(win, lambda: "pins"))
    for b in (reset, cancel, save):
        buttons.append(b)
    cancel.set_hexpand(True)
    cancel.set_halign(Gtk.Align.END)
    save.add_css_class("suggested-action")

    def picture(*_):
        path = image.get_text()
        preview.clear()
        if not path:
            return True
        try:
            if not os.path.isabs(path) or not os.path.isfile(path):
                return False
            fmt, w, h = GdkPixbuf.Pixbuf.get_file_info(path)
            if not fmt or fmt.get_name() not in ("png", "jpeg", "svg", "xpm") or not 0 < w*h <= 64000000:
                return False
            preview.set_from_pixbuf(GdkPixbuf.Pixbuf.new_from_file_at_scale(path, 48, 48, True))
            return True
        except (GLib.Error, TypeError):
            return False

    def browse(*_):
        dialog = Gtk.FileChooserDialog(title=tr("画像を選択"), transient_for=win, modal=True)
        dialog.add_buttons(tr("キャンセル"), Gtk.ResponseType.CANCEL, tr("選択"), Gtk.ResponseType.ACCEPT)
        def finish(dialog, response):
            if response == Gtk.ResponseType.ACCEPT and dialog.get_file():
                image.set_text(dialog.get_file().get_path() or "")
                picture()
            dialog.destroy()
        dialog.connect("response", finish)
        dialog.present()

    def defaults(*_):
        entry.set_text("wmclock" if dedicated else "")
        target.set_active(0)
        image.set_text("")
        preview.clear()
        dock.set_active(dedicated)
        login.set_active(False)
        message.set_text("")

    def submit(*_):
        cmd = entry.get_text().strip()
        if cmd or dock.get_active():
            try:
                args = GLib.shell_parse_argv(cmd)[1]
                if not args or not shutil.which(args[0]):
                    raise ValueError
            except (ValueError, GLib.Error):
                message.set_text(tr("実行ファイルと引数を確認してください。"))
                return
        if not picture():
            message.set_text(tr("PNG、JPEG、SVG、XPM の画像を選択してください。"))
            return
        data = [cmd, str(target.get_active()), image.get_text(), str(dock.get_active()).lower(),
                str(dock.get_active() and login.get_active()).lower()]
        if any("\n" in s or "\r" in s for s in data):
            return
        print(base64.b64encode("\n".join(data).encode()).decode(), flush=True)
        win.close()

    def update(*_):
        target.set_sensitive(not dock.get_active())
        hint.set_visible(dock.get_active())
        login.set_visible(dock.get_active())
        if not dock.get_active():
            login.set_active(False)
    dock.connect("toggled", update)
    reset.connect("clicked", defaults)
    choose.connect("clicked", browse)
    save.connect("clicked", submit)
    cancel.connect("clicked", lambda *_: win.close())
    update()
    picture()
    win.present()


app.connect("activate", open_editor)
app.run([])
