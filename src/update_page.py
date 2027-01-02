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
        self.packages = None
        self.paired = False
        self.waiting = None
        self.recovery = None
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
        self.prompt.set_wrap_mode(Pango.WrapMode.WORD_CHAR)
        self.question.append(self.prompt)
        buttons = box()
        self.question.append(buttons)
        self.cancel_update = Gtk.Button(label=tr("キャンセル"))
        self.cancel_update.connect("clicked", lambda *_: self.confirm(False))
        buttons.append(self.cancel_update)
        self.accept_update = Gtk.Button(label=tr("取得して更新"))
        self.accept_update.connect("clicked", lambda *_: self.start(True))
        buttons.append(self.accept_update)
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
        self.restore = Gtk.Button(label=tr("パッケージを戻す…"))
        self.restore.set_visible(False)
        self.restore.set_halign(Gtk.Align.START)
        self.restore.connect("clicked", lambda *_: self.confirm(True, self.recovery))
        self.management.append(self.restore)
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
        self.recovery = None
        if (path and self.packages and self.packages.valid
                and (not self.packages.demo or self.packages.demo_backup)):
            try:
                version, want = bundle_backup(path)
                if ((version == self.installed and self.paired != want)
                        or (self.paired and want and newer(self.installed, version))):
                    self.recovery = (version, want, path)
            except (OSError, ValueError):
                pass
        self.restore.set_visible(self.recovery is not None)

    def history_title(self, row):
        date, old, new, destination, *action = row
        if old != new:
            return f"{date}    {old} → {new}"
        # Older releases only recorded the versions. Consult an independently
        # inventoried backup, never open a path supplied by the history file.
        if not action:
            folder = next((p for p in self.folders if str(p) == destination), None)
            if folder:
                try:
                    version, had = bundle_backup(folder)
                    if version == old:
                        action = ["rdp-remove" if had else "rdp-add"]
                except (OSError, ValueError):
                    pass
        if action == ["rdp-add"]:
            title = tr("リモートアクセスを追加")
        elif action == ["rdp-remove"]:
            title = tr("リモートアクセスを削除")
        else:
            title = tr("パッケージの変更")
        return f"{title}  {new}    {date}"

    def refresh_records(self):
        self.rows = history_entries()
        self.folders = rollback_folders()
        items = {i: self.history_title(row) for i, row in enumerate(self.rows[:20])
                 if isinstance(row, list) and len(row) in (4, 5) and all(isinstance(x, str) for x in row)}
        self.history.replace_options(items or {None: tr("更新履歴はありません")})
        for widget in (self.history, self.remove, self.clear):
            widget.set_sensitive(bool(items))
        selected = self.backups.get_active_id()
        items = {path: f"{path.name}    {sum(f[3] for f in files[1:]) / 1048576:.1f} MiB"
                 for path, files in self.folders.items()}
        self.backups.replace_options(items or {None: tr("退避先はありません")}, selected)
        self.backups.set_sensitive(bool(items))
        self.trash.set_sensitive(bool(items))
        self.show_location(self.backups)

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
            status = subprocess.check_output(
                ["/usr/bin/dpkg-query", "-W", "-f=${db:Status-Status} ${Version}", "laterstep-session"],
                stderr=subprocess.DEVNULL, text=True, timeout=3)
            installed = package_version(status) or "—"
        except ValueError:
            installed = "?"
        except (OSError, subprocess.SubprocessError):
            installed = "—"
        supported = True
        try:
            require_platform()
        except UnsupportedUpdate:
            supported = False
        if self.preview and os.getenv("LATERSTEP_MIGRATION_PREVIEW") == "1":
            running = installed = "0.3.4"
        if self.packages and self.packages.demo:
            running = installed = self.packages.demo_version
            supported = True
        self.installed = installed
        pending = newer(installed, running) or newer(running, installed)
        self.relogin = pending
        self.versions.set_text(tr("起動中") + "  " + running + "     " + tr("導入済み") + "  " + installed
                               + ("\n" + tr("再ログインすると更新が反映されます。") if pending else ""))
        cache = read_state("latest")
        if self.packages and self.packages.demo:
            cache = {"checked": "TEST", "version": "0.4.5"} if self.packages.demo_checked else {}
        version = cache.get("version")
        known = isinstance(version, str) and VERSION.fullmatch(version)
        eligible = supported and VERSION.fullmatch(installed)
        self.lookup.set_sensitive(bool(eligible) and not (self.preview and os.getenv("LATERSTEP_MIGRATION_PREVIEW") == "1"))
        self.target = (version if eligible and known and not pending and not self.lookup_failed
                       and newer(version, installed) else None)
        try:
            addon = addon_version() if eligible and installed.startswith(RDP_SERIES) else None
        except (OSError, ValueError, subprocess.SubprocessError):
            addon = "?"
        if self.packages and self.packages.demo:
            addon = installed if self.packages.simulated else None
        self.incomplete = installed == "?" or addon == "?"
        if installed == "?":
            addon = "?"
        self.paired = addon is not None
        if self.paired and (not self.packages or addon != installed):
            self.target = None
        if self.packages:
            self.packages.refresh(addon, bool(eligible and installed.startswith(RDP_SERIES) and (running == installed or pending)))
        self.install.set_visible(bool(self.target))
        self.notes.set_visible(bool(known) and cache.get("checked") != "TEST")
        if known:
            self.notes.set_uri(RELEASES + "tag/v" + version)
        text = tr("最終確認") + "  " + str(cache.get("checked", "—"))
        if known:
            text += "\n" + tr("公開版") + "  " + version
        if self.incomplete:
            text += "\n" + tr("導入状態を確認できません。dpkg --audit の結果と退避先を確認してください。")
        elif not eligible:
            text += "\n" + tr("更新対象は Ubuntu 26.04 amd64 用の 0.2 系・0.3 系・0.4 系・0.5 系の正式版です。")
        elif known and installed == version and not self.lookup_failed:
            text += "    " + tr("最新です")
        if self.paired and not self.incomplete:
            if addon != installed:
                text += "\n" + tr("本体と追加パッケージの導入状態を確認してください。")
            elif self.packages and self.target:
                text += "\n" + tr("本体とリモートアクセスを一緒に更新します。")
            elif not self.packages:
                text += "\n" + tr("リモートアクセスを導入済みです。ログアウト後に本体と一緒に更新してください。")
        self.info.set_text(text)
        self.refresh_records()

    def update_notice(self, target):
        paired = tr("本体とリモートアクセスを一緒に更新します。") if self.paired else ""
        if not migration(self.installed, target):
            return paired + "\n" if paired else ""
        if target.startswith("0.5."):
            return "\n".join([
                tr("0.5 系へ移行し、設定を引き継ぎます。リモートログインは自動で有効になりません。"),
                paired or tr("本体のみを更新します。"),
                tr("旧版に戻すには、退避先とヘルプの復旧手順を使います。"),
            ]) + "\n"
        if target.startswith("0.4."):
            return tr("0.4 系に移行します。設定を引き継ぎ、本体だけを更新します。リモートアクセスは別途導入できます。") + "\n"
        return tr("0.3 系に移行します。変更内容を確認してください。設定は引き継がれます。旧版に戻すには退避先とヘルプの復旧手順を使います。") + "\n"

    def confirm(self, show, recovery=None):
        self.selected_recovery = recovery
        self.pending = None
        self.review.set_visible(False)
        self.management.set_visible(True)
        self.management.set_sensitive(not (self.busy or show))
        self.actions.set_sensitive(not self.busy)
        self.actions.set_visible(not show)
        self.question.set_visible(show)
        if self.packages:
            self.packages.cancel()
        if show:
            self.message.set_text("")
            self.cancel_update.grab_focus()
        if show and recovery:
            version, want, path = recovery
            self.prompt.set_text(f"{self.installed} → {version}\n{path.name}\n"
                                 + tr("退避したパッケージに戻します。現在の設定を維持します。") + "\n"
                                 + tr("本体とリモートアクセス" if want else "本体のみ") + "\n"
                                 + tr("現在の版を GitHub から取得して退避し、署名を確認してから管理者認証を求めます。"))
            self.accept_update.set_label(tr("パッケージを戻す"))
        elif show and self.target:
            self.accept_update.set_label(tr("取得して更新"))
            notice = self.update_notice(self.target)
            self.prompt.set_text(f"{self.installed} → {self.target}\n" + notice + tr(
                "作業を保存してください。署名を確認し、旧版と設定を退避してから管理者認証を求めます。更新中は設定を変更しないでください。"))

    def message_both(self, text):
        self.message.set_text(tr(text))
        if self.packages:
            self.packages.message.set_text(tr(text))

    def start(self, install, change=None):
        if self.busy:
            return
        if install:
            if self.packages and not self.packages.idle:
                return
            if change is None:
                if not self.question.get_visible():
                    return
                change = self.selected_recovery or (self.target, self.paired, None)
            if not change[0]:
                return
        if self.preview and install:
            self.confirm(False)
            if self.packages and self.packages.demo:
                self.packages.simulate(change)
                self.message_both("試験表示です。パッケージや設定は変更しません。")
            else:
                self.message_both("試験画面のためインストールは行いません。")
            return
        self.busy = True
        self.installing = install
        self.confirm(False)
        self.message_both("変更を準備しています…" if install else "確認しています…")
        if install and self.packages:
            # The compositor decides at the instant of the click, independently
            # of the last status sent to the page.
            self.waiting = change
            print("remote manage", flush=True)
        else:
            self.work(change)

    def authorized(self, ready):
        if self.waiting is None:
            return
        change, self.waiting = self.waiting, None
        if not ready:
            self.busy = self.installing = False
            self.refresh()
            self.message_both("この PC で待受・共有を停止してから操作してください。")
            return
        self.work(change)

    def work(self, change):
        installed, paired = self.installed, self.paired
        demo = self.packages and self.packages.demo

        def run_update():
            result = 1
            try:
                if change:
                    target, want, saved = change
                    if paired or want:
                        command = ["/usr/bin/laterstep-update", "manage", installed, target, "--confirm"]
                        if paired:
                            command.append("--had-rdp")
                        if want:
                            command.append("--with-rdp")
                        if saved:
                            command.extend(["--saved", str(saved)])
                    else:
                        command = ["/usr/bin/laterstep-update", "upgrade", target]
                    if migration(installed, target):
                        command.append("--confirm-migration")
                    result = subprocess.run(command,
                                            env={**os.environ, "XDG_CONFIG_HOME": str(self.root.parent)},
                                            stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                            stderr=subprocess.DEVNULL).returncode
                else:
                    if not demo:
                        check(installed)
                    result = 0
            except UnsupportedUpdate:
                result = 65
            except (OSError, http.client.HTTPException):
                result = 69
            except (ValueError, subprocess.SubprocessError):
                result = 1
            finally:
                GLib.idle_add(self.finish, result)
        threading.Thread(target=run_update, daemon=True).start()

    def finish(self, result):
        install = self.installing
        if install and self.packages:
            print("remote done", flush=True)
        if not install and self.packages and self.packages.demo:
            self.packages.demo_checked = True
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
            text = ("変更できませんでした。通信・署名・依存関係と「LaterStep について」の退避先を確認してください。"
                    if install else "公開版の情報を確認できませんでした。")
        else:
            text = "再ログインすると更新が反映されます。" if install else "確認しました"
        if install and not result and self.relogin:
            # Both pages already show the pending version and sign-in notice.
            self.message.set_text("")
            if self.packages:
                self.packages.message.set_text("")
            return False
        self.message_both(text)
        if not install and not result and self.packages and not self.target and not self.relogin:
            self.packages.message.set_text(self.info.get_text())
        return False
