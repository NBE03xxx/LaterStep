"""Connection aids for the local settings window. No credential transport."""

def remote_status(reply):
    state, *spec = reply.split()
    remaining = ""
    if state in ("waiting", "auth", "retry", "permission") and len(spec) == 6:
        seconds = int(spec.pop())
        remaining = f"   {seconds // 60:02d}:{seconds % 60:02d}"
    return state, spec, remaining


def windows_command(size):
    width, height = size
    if not width or not height:
        return ""
    return f"mstsc /v:127.0.0.1:43389 /w:{width} /h:{height} /prompt"


def ssh_forward(destination):
    import ipaddress
    import re
    # The same text is pasted into a POSIX shell or PowerShell. Do not
    # accept options, quoting, command separators or shell expansions.
    user, _, host = destination.partition("@")
    if not re.fullmatch(r"[A-Za-z_][A-Za-z0-9_.-]{0,63}", user):
        return None
    try:
        address = ipaddress.ip_address(host)
    except ValueError:
        if (len(host) > 253 or re.fullmatch(r"[0-9.]+", host)
                or not all(re.fullmatch(r"[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?", part)
                           for part in host.split("."))):
            return None
    else:
        if "%" in host or address.is_unspecified or address.is_multicast or address.is_loopback:
            return None
    return ("ssh -N -o ExitOnForwardFailure=yes -o ServerAliveInterval=5 "
            "-o ServerAliveCountMax=3 -L 127.0.0.1:43389:127.0.0.1:43389 " + destination)


def save_rdp_profile(path, size):
    width, height = size
    if not (200 <= width <= 4096 and 200 <= height <= 2160 and width % 4 == 0):
        raise ValueError("unsupported video size")
    # Fixed loopback endpoint, matching the negotiated desktop in server.py.
    # Do not export the SSH destination, secrets or a trust exception.
    settings = (
        "full address:s:127.0.0.1:43389", "username:s:laterstep",
        "screen mode id:i:1", f"desktopwidth:i:{width}", f"desktopheight:i:{height}",
        "prompt for credentials:i:1", "enablecredsspsupport:i:1",
        "authentication level:i:2", "autoreconnection enabled:i:0",
        "redirectclipboard:i:0", "redirectprinters:i:0", "redirectsmartcards:i:0",
        "drivestoredirect:s:", "audiomode:i:2",
    )
    with open(path, "xb") as out:
        out.write(b"\xff\xfe" + ("\r\n".join(settings) + "\r\n").encode("utf-16-le"))


def connection_guide(page):
    def command_row(items, command):
        code = label(command, "detail")
        code.add_css_class("monospace")
        code.set_wrap_mode(Pango.WrapMode.CHAR)
        code.set_selectable(True)
        items.append(code)
        row = box(False, 8)
        copy = Gtk.Button(label=tr("コマンドをコピー"))
        copied = label(tr("この PC にコピーしました。"), "detail")
        copied.set_visible(False)
        row.append(copy)
        row.append(copied)
        items.append(row)

        def clicked(button):
            if code.get_text():
                button.get_clipboard().set(code.get_text())
                copied.set_visible(True)

        copy.connect("clicked", clicked)

        def refresh(value):
            code.set_text(value)
            copy.set_sensitive(bool(value))
            copied.set_visible(False)

        refresh(command)
        return refresh

    def step(title, text):
        section = Gtk.Expander(label=tr(title))
        items = box(True, 6)
        items.set_margin_top(6)
        items.set_margin_start(14)
        items.append(label(tr(text), "detail"))
        section.set_child(items)
        page.append(section)
        return section, items

    row = box(False, 12)
    row.append(label(tr("共有画面の画質"), "heading"))
    choice = SettingsChoice(sensitive=False)
    row.append(choice)
    page.append(row)
    page.append(label(tr("この PC の画面の縦横比に自動で合わせます。解像度は変わりません。転送サイズが変わったら接続ファイルを作り直してください。"), "detail"))
    page.append(Gtk.Separator())
    page.append(label(tr("接続方法"), "heading"))
    presets = {"light": tr("軽量"), "standard": tr("標準"), "high": tr("高画質"), "native": tr("元の解像度")}
    video = None
    previous = None

    def select_quality(widget):
        widget.set_sensitive(False)
        export.set_sensitive(False)
        print("remote quality", widget.get_active_id(), flush=True)

    handler = choice.connect("changed", select_quality)

    def update_quality(spec, idle):
        nonlocal video, previous
        if len(spec) != 5 or spec[0] not in presets:
            choice.set_sensitive(False)
            export.set_sensitive(False)
            set_mstsc("")
            previous = None
            return False
        if spec != previous or choice.get_active_id() != spec[0]:
            sizes = dict(zip(presets, spec[1:]))
            options = {key: title + "   " + sizes[key].replace("x", "×")
                       if sizes[key] != "0x0" else title + "   —" for key, title in presets.items()}
            with choice.handler_block(handler):
                choice.replace_options(options, spec[0])
            video = tuple(map(int, sizes[spec[0]].split("x")))
            set_mstsc(windows_command(video))
            result.set_visible(False)
            previous = spec
        choice.set_sensitive(idle)
        export.set_sensitive(idle and all(video))
        return all(video)

    ssh, first = step("1　接続元で SSH 転送を開始",
                      "この PC の SSH 接続先を入力します。接続元の端末でコマンドを1行で実行し、ホスト鍵を照合してください。認証後に何も表示されなくても、端末は開いたままにします。")
    row = box(False, 6)
    target = Gtk.Entry(placeholder_text="user@host", max_length=320, hexpand=True)
    row.append(target)
    first.append(row)
    set_ssh = command_row(first, "")
    status = label("", "detail")
    first.append(status)

    def changed(entry):
        command = ssh_forward(entry.get_text())
        set_ssh(command or "")
        status.set_text(tr("user@host の形式で指定してください。") if entry.get_text() and not command else "")
        status.set_visible(bool(status.get_text()))

    target.connect("changed", changed)
    changed(target)

    rdp, second = step("2　RDP の準備と Windows 用ファイルの保存",
                       "Windows では .rdp を渡すか、下のコマンドを Win＋R で実行します。Remmina では RDP・NLA と上記の転送サイズを指定します。待受を開始してから5分以内に接続してください。")
    second.append(label("127.0.0.1:43389  ·  laterstep"))
    set_mstsc = command_row(second, "")
    export = Gtk.Button(label=tr("Windows 用 .rdp を保存…"), halign=Gtk.Align.START)
    second.append(export)
    result = label("", "detail")
    result.set_visible(False)
    second.append(result)

    def choose(button):
        size = video
        dialog = Gtk.FileChooserDialog(title=tr("Windows 用 .rdp を保存…"), transient_for=page.get_root(),
                                       modal=True, action=Gtk.FileChooserAction.SAVE)
        dialog.add_buttons(tr("キャンセル"), Gtk.ResponseType.CANCEL, tr("保存"), Gtk.ResponseType.ACCEPT)
        dialog.set_current_name("LaterStep.rdp")

        def selected(window, response):
            file = window.get_file() if response == Gtk.ResponseType.ACCEPT else None
            window.destroy()
            if not file:
                return
            path = file.get_path()
            if not path or not path.lower().endswith(".rdp"):
                message = "この PC に拡張子 .rdp で保存してください。"
            else:
                try:
                    save_rdp_profile(path, size)
                    message = "保存しました。今回のパスワードや証明書は含まれません。"
                except FileExistsError:
                    message = "同名のファイルがあります。別の名前で保存してください。"
                except OSError:
                    message = "保存できませんでした。保存先を確認してください。"
            result.set_text(tr(message))
            result.set_visible(True)

        dialog.connect("response", selected)
        dialog.present()

    export.connect("clicked", choose)
    verify, third = step("3　証明書を照合して、この PC で許可",
                         "接続情報の SHA-256 を上段から順に全64桁照合します。不一致や確認できない場合は中止してください。")
    third.append(label(tr("Windows では「証明書の表示」から今回の証明書を DER 形式で新規保存します。別の PowerShell で保存先に合わせてパスを変更し、実行してください。"), "detail"))
    command_row(third, r"""(Get-FileHash -Algorithm SHA256 "$HOME\Downloads\rdp.cer").Hash -replace '(.{8})','$1 '""")
    third.append(label(tr("30秒以内に Alt＋Shift＋Y で閲覧、Alt＋Shift＋R で操作を許可します。Esc で拒否できます。"), "detail"))
    steps = (ssh, rdp, verify)

    def expand(section, _):
        if section.get_expanded():
            for other in steps:
                if other != section:
                    other.set_expanded(False)

    for section in steps:
        section.connect("notify::expanded", expand)
    # Clear the form before starting, including starts via the keyboard.
    def sharing(active):
        if ssh.get_sensitive() == (not active):
            return
        ssh.set_sensitive(not active)
        rdp.set_sensitive(not active)
        if not active:
            return
        target.set_text("")
        for section in steps:
            section.set_expanded(False)
        result.set_visible(False)

    return sharing, update_quality


class RemotePackages:
    """Optional package controls. Keep connection controls first when installed."""
    def __init__(self, updates, page, sharing):
        self.sharing = sharing
        self.updates = updates
        self.valid = self.idle = self.available = self.simulated = False
        self.change = None
        self.demo = updates.preview and os.getenv("LATERSTEP_PACKAGE_PREVIEW") == "1"
        self.demo_version = "0.4.4"
        self.demo_checked = False
        self.demo_backup = False
        if self.demo:
            page.append(label(tr("試験表示です。パッケージや設定は変更しません。"), "detail"))
        self.separator = Gtk.Separator()
        page.append(self.separator)
        self.version = label("")
        page.append(self.version)
        self.hint = label("", "detail")
        page.append(self.hint)
        self.actions = box()
        page.append(self.actions)
        self.add = Gtk.Button(label=tr("インストール…"))
        self.lookup = Gtk.Button(label=tr("更新を確認"))
        self.upgrade = Gtk.Button(label=tr("まとめて更新…"))
        self.remove = Gtk.Button(label=tr("削除…"))
        for button in (self.add, self.lookup, self.upgrade, self.remove):
            self.actions.append(button)
        self.lookup.connect("clicked", lambda *_: updates.start(False))
        self.add.connect("clicked", lambda *_: self.ask(updates.installed, True))
        self.remove.connect("clicked", lambda *_: self.ask(updates.installed, False))
        self.upgrade.connect("clicked", lambda *_: self.ask(updates.target, True))
        self.question = box(True)
        page.append(self.question)
        self.prompt = label("")
        self.question.append(self.prompt)
        row = box()
        self.question.append(row)
        self.back = Gtk.Button(label=tr("キャンセル"))
        self.back.connect("clicked", lambda *_: self.cancel())
        self.accept = Gtk.Button()
        self.accept.connect("clicked", lambda *_: self.apply())
        row.append(self.back)
        row.append(self.accept)
        self.message = label("")
        page.append(self.message)
        self.cancel()

    def state(self, idle, available):
        if (idle, available) == (self.idle, self.available):
            return
        self.idle, self.available = idle, available
        if not idle:
            self.updates.confirm(False)
        self.sensitivity()

    def sensitivity(self):
        u = self.updates
        self.sharing.set_visible(self.available and not self.change)
        self.separator.set_visible(self.available and not self.change)
        self.hint.set_visible(not self.change)
        enabled = self.idle and self.valid and not u.busy
        self.actions.set_sensitive(enabled)
        self.accept.set_sensitive(enabled)
        u.install.set_sensitive(self.idle)
        u.accept_update.set_sensitive(self.idle)
        u.restore.set_sensitive(enabled)
        u.management.set_sensitive(self.idle and not u.busy and not u.question.get_visible())

    def refresh(self, addon, supported):
        u = self.updates
        self.valid = supported and not u.relogin and (not u.paired or addon == u.installed)
        self.version.set_text("laterstep-rdp    " + (addon if u.paired else tr("未導入")))
        self.add.set_visible(not u.paired)
        self.remove.set_visible(u.paired)
        self.lookup.set_visible(u.paired)
        self.upgrade.set_visible(bool(u.paired and u.target))
        if u.incomplete:
            text = tr("導入状態を確認できません。dpkg --audit の結果と退避先を確認してください。")
        elif not supported:
            text = tr("Ubuntu 26.04 amd64 の正式版で利用できます。")
        elif u.relogin:
            text = u.versions.get_text()
        elif not self.valid:
            text = tr("本体と追加パッケージの導入状態を確認してください。")
        elif not u.paired:
            text = tr("別の PC からログイン中の画面を閲覧・操作できます。接続ごとにこの PC で許可します。導入しても自動では待ち受けません。")
        elif u.target:
            text = tr("本体とリモートアクセスを一緒に更新します。") + "  " + u.installed + " → " + u.target
        else:
            text = tr("本体と同じ版を使います。変更する前に待受と共有を停止してください。")
        self.hint.set_text(text)
        self.sensitivity()

    def ask(self, target, want):
        if not target or not self.actions.is_sensitive():
            return
        self.change = (target, want, None)
        self.message.set_text("")
        self.accept.remove_css_class("destructive-action")
        if not want:
            text = tr("リモートアクセスだけを削除します。本体と設定は残ります。")
            action = "削除する"
            self.accept.add_css_class("destructive-action")
        elif self.updates.paired:
            text = self.updates.update_notice(target).rstrip()
            action = "取得して更新"
        else:
            text = tr("リモートアクセスを追加します。再ログイン後、手動で待受を開始できます。")
            action = "インストールする"
        versions = self.updates.installed + " → " + target if self.updates.paired and want else target
        self.prompt.set_text(text + "\nlaterstep-rdp  " + versions + "\n" +
                             tr("GitHub から取得し、署名と依存関係を確認します。現在のパッケージと設定を退避してから管理者認証を求めます。"))
        self.accept.set_label(tr(action))
        self.actions.set_visible(False)
        self.question.set_visible(True)
        self.sensitivity()
        self.back.grab_focus()

    def cancel(self):
        self.change = None
        self.actions.set_visible(True)
        self.question.set_visible(False)
        self.sensitivity()

    def apply(self):
        if self.change and self.accept.is_sensitive():
            self.updates.start(True, self.change)

    def simulate(self, change):
        self.demo_backup = self.simulated and not change[2]
        self.demo_version, self.simulated, _ = change
        self.state(True, self.simulated)
        self.updates.refresh()
