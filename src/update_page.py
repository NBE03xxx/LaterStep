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
        self.lookup_failed = False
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
        self.message = label("")
        page.append(self.message)
        self.management = box(True)
        page.append(self.management)
        self.history, self.remove = self.section("更新履歴", "削除…", "one")
        self.clear = Gtk.Button(label=tr("すべて削除…"))
        self.clear.connect("clicked", self.ask, "all")
        self.history.get_parent().append(self.clear)
        self.destination = self.detail()
        self.history.connect("changed", self.show_destination)
        self.backups, self.trash = self.section("退避先", "ゴミ箱へ…", "backup")
        self.location = self.detail()
        self.backups.connect("changed", self.show_location)
        self.review = box(True)
        page.append(self.review)
        self.warning = label("")
        self.warning.set_wrap_mode(Pango.WrapMode.WORD_CHAR)
        self.review.append(self.warning)
        buttons = box()
        self.review.append(buttons)
        self.cancel = Gtk.Button(label=tr("キャンセル"))
        self.cancel.connect("clicked", lambda *_: self.confirm(False))
        buttons.append(self.cancel)
        self.accept = Gtk.Button()
        self.accept.add_css_class("destructive-action")
        self.accept.connect("clicked", self.apply_removal)
        buttons.append(self.accept)
        self.confirm(False)

    def section(self, title, action, kind):
        self.management.append(label(tr(title), "heading"))
        row = box()
        self.management.append(row)
        choice = SettingsChoice(max_chars=32, hexpand=True)
        row.append(choice)
        button = Gtk.Button(label=tr(action))
        button.connect("clicked", self.ask, kind)
        row.append(button)
        return choice, button

    def detail(self):
        text = label("", "detail")
        text.set_selectable(True)
        text.set_wrap_mode(Pango.WrapMode.WORD_CHAR)
        self.management.append(text)
        return text

    def show_destination(self, choice):
        key = choice.get_active_id()
        self.destination.set_text(tr("更新時の退避先") + "  " + self.rows[key][3] if key is not None else "")

    def show_location(self, choice):
        path = choice.get_active_id()
        self.location.set_text(str(path) if path else "")

    def refresh_records(self):
        self.rows = history_entries()
        items = {i: f"{row[0]}    {row[1]} → {row[2]}" for i, row in enumerate(self.rows[:20])
                 if isinstance(row, list) and len(row) == 4 and all(isinstance(x, str) for x in row)}
        self.history.replace_options(items or {None: tr("更新履歴はありません")})
        for widget in (self.history, self.remove, self.clear):
            widget.set_sensitive(bool(items))
        selected = self.backups.get_active_id()
        self.folders = rollback_folders()
        items = {path: f"{path.name}    {sum(f[3] for f in files[1:]) / 1048576:.1f} MiB"
                 for path, files in self.folders.items()}
        self.backups.replace_options(items or {None: tr("退避先はありません")}, selected)
        self.backups.set_sensitive(bool(items))
        self.trash.set_sensitive(bool(items))

    def ask(self, button, kind):
        if self.busy or self.question.get_visible() or self.pending:
            return
        if kind == "backup":
            path = self.backups.get_active_id()
            self.pending = (trash_rollback, path, self.folders[path])
            text = str(path) + "\n" + tr("旧版と設定をゴミ箱へ移しますか？ 元に戻すまで、この退避先から復旧できません。更新履歴は残ります。")
            self.accept.set_label(tr("ゴミ箱へ移す"))
        else:
            index = self.history.get_active_id() if kind == "one" else None
            self.pending = (forget_updates, self.rows, index)
            text = tr("更新履歴をすべて削除しますか？") if index is None else (
                self.history.get_selected_item().get_string() + "\n" + tr("この更新履歴を削除しますか？"))
            text += "\n" + tr("退避した旧版と設定は残ります。")
            self.accept.set_label(tr("削除する"))
        self.warning.set_text(text)
        self.message.set_text("")
        self.actions.set_sensitive(False)
        self.management.set_visible(False)
        self.review.set_visible(True)
        self.cancel.grab_focus()

    def apply_removal(self, button):
        if not self.pending or self.busy:
            return
        action, target, expected = self.pending
        self.confirm(False)
        try:
            action(target, expected)
            result = "ゴミ箱へ移しました" if action is trash_rollback else "更新履歴を削除しました"
        except (OSError, ValueError, GLib.Error):
            result = "処理できませんでした。対象とアクセス権を確認してください。"
        self.refresh_records()
        self.message.set_text(tr(result))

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
        supported = True
        try:
            require_platform()
        except UnsupportedUpdate:
            supported = False
        if self.preview and os.getenv("LATERSTEP_MIGRATION_PREVIEW") == "1":
            running = installed = "0.3.4"
        self.installed = installed
        pending = newer(installed, running)
        self.versions.set_text(tr("起動中") + "  " + running + "     " + tr("導入済み") + "  " + installed
                               + ("\n" + tr("再ログインすると更新が反映されます。") if pending else ""))
        cache = read_state("latest")
        version = cache.get("version")
        known = isinstance(version, str) and VERSION.fullmatch(version)
        eligible = supported and VERSION.fullmatch(installed)
        self.lookup.set_sensitive(bool(eligible) and not (self.preview and os.getenv("LATERSTEP_MIGRATION_PREVIEW") == "1"))
        self.target = (version if eligible and known and not pending and not self.lookup_failed
                       and newer(version, installed) else None)
        paired = self.target and Path("/usr/libexec/laterstep/rdp/server.py").is_file()
        if paired:
            self.target = None
        self.install.set_visible(bool(self.target))
        self.notes.set_visible(bool(known) and cache.get("checked") != "TEST")
        if known:
            self.notes.set_uri(RELEASES + "tag/v" + version)
        text = tr("最終確認") + "  " + str(cache.get("checked", "—"))
        if known:
            text += "\n" + tr("公開版") + "  " + version
        if not eligible:
            text += "\n" + tr("更新対象は Ubuntu 26.04 amd64 用の 0.2 系・0.3 系・0.4 系の正式版です。")
        elif known and installed == version and not self.lookup_failed:
            text += "    " + tr("最新です")
        if paired:
            text += "\n" + tr("リモートアクセスを導入済みです。ログアウト後に本体と一緒に更新してください。")
        self.info.set_text(text)
        self.refresh_records()

    def confirm(self, show):
        self.pending = None
        self.review.set_visible(False)
        self.management.set_visible(True)
        self.management.set_sensitive(not (self.busy or show))
        self.actions.set_sensitive(not self.busy)
        self.actions.set_visible(not show)
        self.question.set_visible(show)
        if show and self.target:
            self.message.set_text("")
            notice = ""
            if migration(self.installed, self.target):
                if self.target.startswith("0.4."):
                    notice = tr("0.4 系に移行します。設定を引き継ぎ、本体だけを更新します。リモートアクセスは別途導入できます。") + "\n"
                else:
                    notice = tr("0.3 系に移行します。変更内容を確認してください。設定は引き継がれます。旧版に戻すには退避先とヘルプの復旧手順を使います。") + "\n"
            self.prompt.set_text(f"{self.installed} → {self.target}\n" + notice + tr(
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
        self.message.set_text(tr("更新を準備しています…" if install else "確認しています…"))
        installed, target = self.installed, self.target

        def work():
            result = 1
            try:
                if install:
                    command = ["/usr/bin/laterstep-update", "upgrade", target]
                    if migration(installed, target):
                        command.append("--confirm-migration")
                    result = subprocess.run(command,
                                            env={**os.environ, "XDG_CONFIG_HOME": str(self.root.parent)},
                                            stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                            stderr=subprocess.DEVNULL).returncode
                else:
                    check(installed)
                    result = 0
            except UnsupportedUpdate:
                result = 65
            except (OSError, http.client.HTTPException):
                result = 69
            except ValueError:
                result = 1
            GLib.idle_add(self.finish, result)
        threading.Thread(target=work, daemon=True).start()

    def finish(self, result):
        install = self.installing
        self.busy = self.installing = False
        self.lookup_failed = result not in (0, 126)
        self.refresh()
        if result == 65:
            text = "この環境または公開版は更新対象外です。"
        elif result == 69:
            text = "確認できませんでした。接続後にもう一度お試しください。"
        elif result == 126:
            text = "認証をキャンセルしました"
        elif result:
            text = "更新を完了できませんでした。導入済みの版と通信状態を確認してください。" if install else "公開版の情報を確認できませんでした。"
        else:
            text = "再ログインすると更新が反映されます。" if install else "確認しました"
        self.message.set_text(tr(text))
        return False
