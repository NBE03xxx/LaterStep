"""Updates are explicit. The settings process never runs as root."""
import threading
import subprocess


class UpdatePage:
    def __init__(self, page):
        # GTK may be using LaterStep's private client-config directory.
        # Use the session configuration root also used by SessionPage.
        self.root = Path(sys.argv[17])
        self.off = self.root / OFF.name
        self.preview = os.getenv("LATERSTEP_UPDATE_DRY_RUN") == "1"
        self.busy = self.installing = False
        self.target = None
        page.append(label(tr("LaterStep について"), "heading"))
        self.versions = label("")
        page.append(self.versions)
        self.automatic = Gtk.CheckButton(label=tr("ログイン時に一度だけ更新を確認する"))
        self.automatic.set_active(not self.off.exists())
        self.automatic.connect("toggled", self.toggle)
        page.append(self.automatic)
        page.append(label(tr("GitHub に接続し、新しい正式版があれば通知します。自動ではインストールしません。"), "detail"))
        self.info = label("")
        page.append(self.info)
        self.notes = Gtk.LinkButton.new_with_label(RELEASES, tr("変更内容を見る"))
        self.notes.set_halign(Gtk.Align.START)
        page.append(self.notes)
        self.actions = box()
        page.append(self.actions)
        self.lookup = Gtk.Button(label=tr("今すぐ確認"))
        self.lookup.connect("clicked", lambda *_: self.start(False))
        self.actions.append(self.lookup)
        self.install = Gtk.Button(label=tr("更新する…"))
        self.install.connect("clicked", lambda *_: self.confirm(True))
        self.actions.append(self.install)
        self.question = box(True)
        self.prompt = label("")
        self.question.append(self.prompt)
        buttons = box()
        self.question.append(buttons)
        cancel = Gtk.Button(label=tr("キャンセル"))
        cancel.connect("clicked", lambda *_: self.confirm(False))
        buttons.append(cancel)
        accept = Gtk.Button(label=tr("取得して更新"))
        accept.connect("clicked", lambda *_: self.start(True))
        buttons.append(accept)
        page.append(self.question)
        self.confirm(False)
        self.message = label("")
        page.append(self.message)
        page.append(label(tr("更新履歴と退避先"), "heading"))
        self.history = label("", "detail")
        self.history.set_selectable(True)
        self.history.set_wrap_mode(Pango.WrapMode.WORD_CHAR)
        page.append(self.history)

    def toggle(self, button):
        try:
            if button.get_active():
                self.off.unlink(missing_ok=True)
            else:
                self.off.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
                self.off.touch(mode=0o600, exist_ok=False)
        except OSError:
            button.set_active(not self.off.exists())
            self.message.set_text(tr("確認設定を保存できませんでした"))

    def refresh(self):
        if self.busy:
            return
        self.confirm(False)
        running = os.environ.get("LATERSTEP_RUNNING_VERSION", "—")
        try:
            installed = subprocess.check_output(
                ["/usr/bin/dpkg-query", "-W", "-f=${db:Status-Status} ${Version}", "laterstep-session"],
                stderr=subprocess.DEVNULL, text=True, timeout=3).removeprefix("installed ").strip()
        except (OSError, subprocess.SubprocessError):
            installed = "—"
        self.installed = installed
        pending = newer(installed, running)
        self.versions.set_text(tr("起動中") + "  " + running + "     " + tr("導入済み") + "  " + installed
                               + ("\n" + tr("再ログインすると更新が反映されます。") if pending else ""))
        cache = read_state("latest")
        version = cache.get("version")
        known = isinstance(version, str) and VERSION.fullmatch(version)
        self.target = version if known and newer(version, installed) and not pending else None
        self.install.set_visible(bool(self.target))
        self.notes.set_visible(bool(known) and cache.get("checked") != "TEST")
        if known:
            self.notes.set_uri(RELEASES + "tag/v" + version)
        text = tr("最終確認") + "  " + str(cache.get("checked", "—"))
        if known:
            text += "\n" + tr("公開版") + "  " + version
        if not VERSION.fullmatch(installed):
            text += "\n" + tr("手動更新は 0.2 系の正式版パッケージで利用できます。")
        elif known and installed == version:
            text += "    " + tr("最新です")
        self.info.set_text(text)
        entries = read_state("history").get("entries")
        rows = []
        for row in entries[:20] if isinstance(entries, list) else []:
            if isinstance(row, list) and len(row) == 4 and all(isinstance(x, str) for x in row):
                rows.append(f"{row[0]}    {row[1]} → {row[2]}\n{row[3]}")
        self.history.set_text("\n\n".join(rows) or tr("更新履歴はありません"))

    def confirm(self, show):
        self.actions.set_visible(not show)
        self.question.set_visible(show)
        if show:
            self.message.set_text("")
            self.prompt.set_text(f"{self.installed} → {self.target}\n" + tr(
                "作業を保存してください。署名を確認し、旧版と設定を退避してから管理者認証を求めます。更新中は設定を変更しないでください。"))

    def start(self, install):
        if self.busy or (install and (not self.target or not self.question.get_visible())):
            return
        if install and self.preview:
            self.confirm(False)
            self.message.set_text(tr("試験画面のためインストールは行いません。"))
            return
        self.busy = True
        self.installing = install
        self.confirm(False)
        self.actions.set_sensitive(False)
        self.message.set_text(tr("更新を準備しています…" if install else "確認しています…"))
        installed, target = self.installed, self.target

        def work():
            result = 1
            try:
                if install:
                    result = subprocess.run(["/usr/bin/laterstep-update", "upgrade", target],
                                            env={**os.environ, "XDG_CONFIG_HOME": str(self.root.parent)},
                                            stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                            stderr=subprocess.DEVNULL).returncode
                else:
                    check(installed)
                    result = 0
            except (OSError, ValueError, http.client.HTTPException):
                pass
            GLib.idle_add(self.finish, result)
        threading.Thread(target=work, daemon=True).start()

    def finish(self, result):
        install = self.installing
        self.busy = self.installing = False
        self.actions.set_sensitive(True)
        self.refresh()
        if result == 126:
            text = "認証をキャンセルしました"
        elif result:
            text = "更新を完了できませんでした。導入済みの版と通信状態を確認してください。" if install else "確認できませんでした。接続後にもう一度お試しください。"
        else:
            text = "再ログインすると更新が反映されます。" if install else "確認しました"
        self.message.set_text(tr(text))
        return False
