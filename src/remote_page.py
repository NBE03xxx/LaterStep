"""Connection aids for the local settings window. No credential transport."""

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


def save_rdp_profile(path):
    # Fixed loopback endpoint, matching the negotiated desktop in server.py.
    # Do not export the SSH destination, secrets or a trust exception.
    settings = (
        "full address:s:127.0.0.1:43389", "username:s:laterstep",
        "screen mode id:i:1", "desktopwidth:i:1280", "desktopheight:i:800",
        "prompt for credentials:i:1", "enablecredsspsupport:i:1",
        "authentication level:i:2", "autoreconnection enabled:i:0",
        "redirectclipboard:i:0", "redirectprinters:i:0", "redirectsmartcards:i:0",
        "drivestoredirect:s:", "audiomode:i:2",
    )
    with open(path, "xb") as out:
        out.write(b"\xff\xfe" + ("\r\n".join(settings) + "\r\n").encode("utf-16-le"))


def connection_guide(page):
    def step(title, text):
        section = Gtk.Expander(label=tr(title))
        items = box(True, 6)
        items.set_margin_top(6)
        items.set_margin_start(14)
        items.append(label(tr(text), "detail"))
        section.set_child(items)
        page.append(section)
        return section, items

    ssh, first = step("1　接続元で SSH 転送を開始",
                      "この PC の SSH ユーザー名とホスト名または IP を入力します。接続元でコマンドを実行し、SSH のホスト鍵を確認して端末を開いたままにします。")
    row = box(False, 6)
    target = Gtk.Entry(placeholder_text="user@host", max_length=320, hexpand=True)
    copy = Gtk.Button(label=tr("コマンドをコピー"), sensitive=False)
    row.append(target)
    row.append(copy)
    first.append(row)
    preview = label("", "detail")
    preview.set_wrap_mode(Pango.WrapMode.CHAR)
    preview.set_selectable(True)
    first.append(preview)
    status = label("", "detail")
    first.append(status)

    def changed(entry):
        command = ssh_forward(entry.get_text())
        copy.set_sensitive(bool(command))
        preview.set_text(command or "")
        status.set_text(tr("user@host の形式で指定してください。") if entry.get_text() and not command else "")
        status.set_visible(bool(status.get_text()))

    def copy_command(button):
        command = ssh_forward(target.get_text())
        if command:
            button.get_clipboard().set(command)
            status.set_text(tr("この PC にコピーしました。接続元の端末で実行してください。"))
            status.set_visible(True)

    target.connect("changed", changed)
    changed(target)
    copy.connect("clicked", copy_command)

    rdp, second = step("2　RDP の準備と Windows 用ファイルの保存",
                       "Windows には下のファイルを転送します。Remmina では RDP・NLA・1280×800 を選びます。準備ができたらこの PC で待受を開始し、5分以内に接続します。")
    second.append(label("127.0.0.1:43389  ·  laterstep"))
    export = Gtk.Button(label=tr("Windows 用 .rdp を保存…"), halign=Gtk.Align.START)
    second.append(export)
    result = label("", "detail")
    result.set_visible(False)
    second.append(result)

    def choose(button):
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
                    save_rdp_profile(path)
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
    third.append(label(tr("Windows では証明書を DER 形式で保存し、PowerShell で確認できます。詳しくは F1 を押してください。"), "detail"))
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

    return sharing
