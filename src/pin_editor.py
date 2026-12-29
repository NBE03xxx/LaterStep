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

    dedicated = sys.argv[1] == "dockapp"
    caption("DockApp" if dedicated else name).add_css_class("title-3")
    kinds = {"clock": tr("アナログ時計"), "timer": tr("タイマー"),
             "cpu": tr("CPU メーター"), "calendar": tr("日めくりカレンダー"),
             "memory": tr("メモリメーター"), "trash": tr("ゴミ箱"),
             "keep-awake": tr("消灯抑制"),
             "picker": tr("カラーピッカー"), "x11": "X11 DockApp"}
    drawer = sys.argv[2:3] == ["drawer"]
    if drawer or sys.argv[2:3] == ["add"]:
        kinds["drawer"] = tr("引き出し")
    if drawer:
        kinds = {"drawer": tr("引き出し")}
    external = discover_dockapps() if dedicated and not drawer else {}
    for token, (title, _, _, picker) in external.items():
        kinds[token] = tr("外部") + " · " + title + (" · " + tr("スポイト") if picker else "")
    kind = SettingsChoice(max_chars=42)
    code = command.removeprefix("@laterstep:") if dedicated and command.startswith("@laterstep:") else "x11"
    if dedicated and command.startswith("@external:"):
        code = command
        if code not in external:
            kinds[code] = tr("登録情報が変更または削除されました")
    kind.replace_options(kinds, code if code.startswith("@external:") else code.split(":")[0])
    if dedicated:
        column.append(kind)
    kind.set_sensitive(not drawer)
    drawer_title = caption(tr("引き出しの名前"))
    drawer_name = Gtk.Entry(max_length=48, placeholder_text=tr("引き出し"))
    column.append(drawer_name)
    close = Gtk.CheckButton(label=tr("ピンをクリックしたら閉じる"), active=True)
    column.append(close)
    leave = Gtk.CheckButton(label=tr("マウスが離れたら自動的に閉じる"), active=True)
    column.append(leave)
    if drawer:
        _, flag, title = code.split(":", 2)
        drawer_name.set_text(title)
        close.set_active(flag.removesuffix(",manual") == "true")
        leave.set_active(not flag.endswith(",manual"))
        caption(tr("収納したピン"))
        contents = Gtk.ScrolledWindow(max_content_height=140, propagate_natural_height=True)
        contents.set_child(Gtk.Label(label="\n".join(spaces) or tr("空です"), xalign=0, wrap=True, selectable=True))
        column.append(contents)
        spaces.clear()
    duration = Gtk.Box(spacing=6)
    column.append(duration)
    minutes = Gtk.SpinButton.new_with_range(0, 99, 1)
    seconds = Gtk.SpinButton.new_with_range(0, 59, 1)
    total = int(code.split(":")[1]) if code.startswith("timer:") else 300
    for spin, value, unit in [(minutes, total // 60, "分"), (seconds, total % 60, "秒")]:
        spin.set_numeric(True)
        spin.set_value(value)
        duration.append(spin)
        duration.append(Gtk.Label(label=tr(unit)))
    command_title = caption(tr("起動コマンド"))
    entry = Gtk.Entry(text=command if code == "x11" else "wmclock", max_length=2048, placeholder_text=tr("空欄でアプリ標準の起動方法を使用"))
    column.append(entry)
    arguments = caption(tr("引数は引用符で囲めます。シェル展開は行いません。"))
    arguments.add_css_class("dim-label")
    target_title = caption(tr("起動先"))
    target = SettingsChoice()
    for text in [tr("現在のワークスペース"), *spaces]:
        target.append_text(text)
    target.set_active(int(destination))
    column.append(target)
    image_title = caption(tr("アイコン画像"))
    line = Gtk.Box(spacing=6)
    column.append(line)
    preview = Gtk.Image(pixel_size=48)
    line.append(preview)
    image = Gtk.Entry(text=icon, hexpand=True, placeholder_text=tr("空欄で標準画像を使用"))
    line.append(image)
    choose = Gtk.Button(label=tr("選択…"))
    line.append(choose)
    dock = Gtk.CheckButton(label=tr("X11 DockApp としてピン内に表示"), active=mode == "true")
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
        if dedicated:
            kind.set_active_id("drawer" if drawer else "clock")
            drawer_name.set_text("")
            close.set_active(True)
            leave.set_active(True)
            minutes.set_value(5)
            seconds.set_value(0)
        entry.set_text("wmclock" if dedicated else "")
        target.set_active(0)
        image.set_text("")
        preview.clear()
        dock.set_active(dedicated)
        login.set_active(False)
        message.set_text("")

    def submit(*_):
        cmd = entry.get_text().strip()
        builtin = dedicated and kind.get_active_id() != "x11"
        selected = kind.get_active_id()
        if builtin and selected.startswith("@external:"):
            if selected not in external:
                message.set_text(tr("種類を選び直してください。"))
                return
            cmd = selected
        elif builtin:
            cmd = "@laterstep:" + kind.get_active_id()
            if selected == "drawer":
                cmd += ":" + str(close.get_active()).lower()
                cmd += ("" if leave.get_active() else ",manual") + ":" + drawer_name.get_text().strip()
            if kind.get_active_id() == "timer":
                minutes.update()
                seconds.update()
                length = minutes.get_value_as_int() * 60 + seconds.get_value_as_int()
                if not length:
                    message.set_text(tr("1秒以上の時間を設定してください。"))
                    return
                cmd += ":" + str(length)
        elif cmd or dock.get_active():
            try:
                args = GLib.shell_parse_argv(cmd)[1]
                if not args or not shutil.which(args[0]):
                    raise ValueError
            except (ValueError, GLib.Error):
                message.set_text(tr("実行ファイルと引数を確認してください。"))
                return
        if (not builtin or selected == "drawer") and not picture():
            message.set_text(tr("PNG、JPEG、SVG、XPM の画像を選択してください。"))
            return
        icon_path = external[cmd][2] if cmd in external else ("" if builtin and selected != "drawer" else image.get_text())
        data = [cmd, "0" if builtin else str(target.get_active()), icon_path, str(dock.get_active()).lower(),
                str(dock.get_active() and login.get_active()).lower()]
        if any("\n" in s or "\r" in s for s in data):
            return
        print(base64.b64encode("\n".join(data).encode()).decode(), flush=True)
        win.close()

    def update(*_):
        choice = kind.get_active_id() if dedicated else "x11"
        duration.set_visible(choice == "timer")
        for widget in [command_title, entry, arguments, target_title, target, image_title, line, dock]:
            widget.set_visible(choice == "x11")
        for widget in [drawer_title, drawer_name, close, leave]:
            widget.set_visible(choice == "drawer")
        if choice == "drawer":
            image_title.set_visible(True)
            line.set_visible(True)
        if choice in external:
            _, argv, _, pick = external[choice]
            notice = tr("利用者権限で実行します。信頼できるものだけを追加してください。")
            if pick:
                notice += " " + tr("クリックして選んだ色を渡します。")
            hint.set_text(notice + "\n" + choice.split(":")[1] + " · " + shlex.join(argv))
        elif choice.startswith("@external:"):
            hint.set_text(tr("種類を選び直してください。"))
        else:
            hint.set_text(tr({
                "drawer": "ピンを重ねて収納し、クリックで開閉します。",
                "clock": "現在時刻を分単位で表示します。",
                "timer": "左クリックで開始・一時停止・再開します。終了時に通知します。",
                "calendar": "月・日・曜日を表示し、日付が変わると更新します。",
                "picker": "ピンをクリックし、画面上の色を左クリックすると色コードをコピーします。",
                "memory": "メモリの使用率を約1秒ごとに表示します。",
                "trash": "左クリックでゴミ箱を開きます。",
                "keep-awake": "クリックで自動消灯だけを切り替えます。ロックとスリープは有効です。",
                "cpu": "CPU 全体の使用率を約1秒ごとに表示します。",
                "x11": "専用のコマンドが必要です。左クリックで開始、右クリックから停止できます。",
            }[choice]))
        message.set_text("")
        target.set_sensitive(not dock.get_active())
        hint.set_visible(dock.get_active())
        login.set_visible(dock.get_active() and choice not in ("trash", "drawer"))
        if not login.get_visible():
            login.set_active(False)
    kind.connect("changed", update)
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
