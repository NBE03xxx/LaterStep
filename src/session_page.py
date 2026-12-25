class SessionPage:
    def __init__(self, owner, page):
        self.owner = owner
        self.root = Path(sys.argv[17])
        self.path = self.root / "session.conf"
        self.confirm = None
        self.scope = SettingsChoice()
        page.append(label(tr("ログイン時の自動起動"), "heading"))
        for key, name in (("user", tr("利用者の登録のみ")), ("all", tr("システムの登録も含める")), ("off", tr("自動起動しない"))):
            self.scope.append(key, name)
        page.append(self.scope)
        page.append(label(tr("チェックを外すと LaterStep でのみ自動起動を止めます。"), "detail"))
        page.append(label(tr("アプリ側の登録"), "heading"))
        self.entries = {}
        seen = set()
        for folder in [self.root.parent, *map(Path, GLib.get_system_config_dirs())]:
            for path in sorted((folder / "autostart").glob("*.desktop")):
                name = path.name
                if name in seen or not name.isprintable():
                    continue
                seen.add(name)
                try:
                    info = Gio.DesktopAppInfo.new_from_filename(str(path))
                except (TypeError, GLib.Error):
                    continue
                if (not info or info.get_is_hidden() or not info.get_show_in("LaterStep")
                        or info.has_key("AutostartCondition") or not info.get_string("Exec")
                        or (info.has_key("X-GNOME-Autostart-enabled")
                            and not info.get_boolean("X-GNOME-Autostart-enabled"))):
                    continue
                try:
                    _, command = GLib.shell_parse_argv(info.get_string("Exec"))
                except GLib.Error:
                    continue
                if command and Path(command[0]).name == "env":
                    command = [word for word in command[1:] if "=" not in word]
                if command and Path(command[0]).name == "polkit-mate-authentication-agent-1":
                    continue
                item = Gtk.CheckButton(label=info.get_display_name())
                item.set_tooltip_text(name)
                item.connect("toggled", self.changed)
                self.entries[name] = (item, folder != self.root.parent)
                page.append(item)
        self.empty = label(tr("対象の登録はありません。"), "detail")
        page.append(self.empty)
        self.build_manual(page)
        self.build_dockapps(page)
        page.append(Gtk.Separator())
        self.restore = Gtk.CheckButton(label=tr("ログアウト時のワークスペースとアプリを復元する"))
        page.append(self.restore)
        page.append(label(tr("「位置とサイズを記憶」したアプリを次回ログイン時に各1回開きます。文書や未保存の内容は保存しません。自動起動とは独立した設定です。"), "detail"))
        self.restore.connect("toggled", self.changed)
        self.scope.connect("changed", self.changed)
        page.append(Gtk.Separator())
        page.append(label(tr("保存済みのデスクトップ設定"), "heading"))
        page.append(label(tr("画面の解像度、壁紙の画像ファイル、作業内容は含みません。復元は次回ログイン時に適用します。"), "detail"))
        self.actions = {}
        for action, title in (("backup", tr("バックアップを作成")), ("restore", tr("バックアップを復元")),
                              ("undo", tr("復元前の設定に戻す")), ("cancel", tr("復元予約を取り消す"))):
            button = Gtk.Button(label=title)
            button.connect("clicked", self.action, action)
            self.actions[action] = button
            page.append(button)
        self.note = label("", "detail")
        page.append(self.note)
        self.saved = (sys.argv[18], False, frozenset())
        try:
            if self.path.exists():
                mode, restore, *excluded = self.path.read_text(encoding="utf-8").splitlines()
                if mode not in ("user", "all", "off") or restore not in ("true", "false"):
                    raise ValueError()
                if any("/" in n or not n.isprintable() or not n.endswith(".desktop") for n in excluded):
                    raise ValueError()
                self.saved = mode, restore == "true", frozenset(excluded)
        except (ValueError, OSError):
            self.saved = ("off", False, frozenset())
            self.note.set_text(tr("設定を読み込めないため自動起動を停止しました。"))
        self.load(self.saved)
        self.update_actions()

    def build_dockapps(self, page):
        page.append(Gtk.Separator())
        page.append(label("DockApp", "heading"))
        page.append(label(tr("次回ログイン時にピン内で起動します。変更は個別設定にもすぐに保存され、実行中の DockApp は停止しません。"), "detail"))
        self.dock_items = {}
        self.dock_rows = box(True, 4)
        page.append(self.dock_rows)
        self.dock_actions = box()
        page.append(self.dock_actions)
        for action, title in (("on", tr("すべてオン")), ("off", tr("すべてオフ"))):
            button = Gtk.Button(label=title)
            button.connect("clicked", lambda _, a=action: self.request_dockapps(a, *self.dock_items))
            self.dock_actions.append(button)
        self.dock_note = label("", "detail")
        page.append(self.dock_note)
        self.dock_monitor = Gio.File.new_for_path(str(self.root / "pin-options.ini")).monitor_file(
            Gio.FileMonitorFlags.NONE, None)
        self.dock_monitor.connect("changed", self.refresh_dockapps)

    def refresh_dockapps(self, *_):
        if getattr(self.owner, "session_page", False):
            self.request_dockapps("list")

    def request_dockapps(self, action, *keys):
        if action != "list":
            self.dock_rows.set_sensitive(False)
            self.dock_actions.set_sensitive(False)
        print("dockapps", action, *keys, flush=True)

    def show_dockapps(self, data):
        result, *rows = data.split("\n")
        while self.dock_rows.get_first_child():
            self.dock_rows.remove(self.dock_rows.get_first_child())
        self.dock_items.clear()
        for row in rows:
            key, active, name = row.split("\t", 2)
            check = Gtk.CheckButton(label=name, active=active == "true")
            check.connect("toggled", lambda w, k=key: self.request_dockapps(
                "on" if w.get_active() else "off", k))
            self.dock_rows.append(check)
            self.dock_items[key] = check
        if not rows:
            self.dock_rows.append(label(tr("登録された DockApp はありません。"), "detail"))
        self.dock_actions.set_visible(bool(rows))
        self.dock_actions.set_sensitive(True)
        self.dock_rows.set_sensitive(True)
        if result != "list":
            self.dock_note.set_text({"saved": tr("保存しました。"), "stale": tr("登録が変更されたか、個別設定が開いています。閉じてからもう一度お試しください。"),
                                     "error": tr("保存できませんでした。")}[result])

    def build_manual(self, page):
        page.append(Gtk.Separator())
        page.append(label(tr("手動登録  ·  LaterStep のみ"), "heading"))
        page.append(label(tr("一覧から追加するか、Dock・Clip・アプリメニューからこのウィンドウへドラッグします。手動登録の変更はすぐに保存されます。"), "detail"))
        self.manual = self.root / "login-apps.conf"
        self.catalog = {}
        self.chooser = Gtk.DropDown(enable_search=True, hexpand=True)
        self.add = Gtk.Button(label=tr("＋ 追加"))
        self.add.connect("clicked", self.add_selected)
        row = box()
        row.append(self.chooser)
        row.append(self.add)
        page.append(row)
        self.rows = box(True, 4)
        page.append(self.rows)
        self.off_hint = label(tr("自動起動全体がオフの間は、手動登録と DockApp も起動しません。"), "detail")
        page.append(self.off_hint)
        self.message = label("", "detail")
        page.append(self.message)
        self.monitor = Gio.File.new_for_path(str(self.manual)).monitor_file(Gio.FileMonitorFlags.NONE, None)
        self.monitor.connect("changed", lambda *_: self.reload_manual())

    def open_manual(self):
        self.dock_note.set_text("")
        self.request_dockapps("list")
        self.message.set_text("")
        if not self.catalog:
            import re
            for app in Gio.AppInfo.get_all():
                name = app.get_id() or ""
                stem = name.removesuffix(".desktop")
                if (app.should_show() and name.endswith(".desktop") and stem != "org.laterstep.ControlCenter"
                        and re.fullmatch(r"[A-Za-z0-9_+\-][A-Za-z0-9_.+\-]{0,238}", stem)):
                    self.catalog[stem] = app.get_display_name()
            self.ids = sorted(self.catalog, key=lambda k: (self.catalog[k].casefold(), k))
            self.chooser.set_model(Gtk.StringList.new([self.catalog[k] for k in self.ids]))
            self.add.set_sensitive(bool(self.ids))
        self.reload_manual()

    def add_selected(self, *_):
        i = self.chooser.get_selected()
        if i < len(self.ids):
            self.request_manual("add", self.ids[i])

    def request_manual(self, action, key):
        print("login", action, key, flush=True)

    def reload_manual(self):
        while self.rows.get_first_child():
            self.rows.remove(self.rows.get_first_child())
        self.manual_items = {}
        try:
            data = self.manual.read_text(encoding="utf-8") if self.manual.exists() else ""
            for line in data.splitlines():
                if not line:
                    continue
                state, key = line.split(" ", 1)
                if state not in ("+", "-") or not key.isascii() or not key.isprintable():
                    raise ValueError()
                row = box()
                name = self.catalog.get(key, key + tr("（未検出）"))
                check = Gtk.CheckButton(label=name, hexpand=True, active=state == "+")
                check.set_tooltip_text(key)
                check.connect("toggled", lambda w, k=key: self.request_manual(
                    "enable" if w.get_active() else "disable", k))
                row.append(check)
                remove = Gtk.Button(label=tr("削除…"))
                row.append(remove)
                self.rows.append(row)
                confirm = box()
                confirm.append(label(tr("このアプリの手動登録を削除しますか？")))
                cancel = Gtk.Button(label=tr("キャンセル"))
                yes = Gtk.Button(label=tr("削除する"))
                confirm.append(cancel)
                confirm.append(yes)
                confirm.set_visible(False)
                self.rows.append(confirm)
                remove.connect("clicked", lambda _, c=confirm: c.set_visible(True))
                cancel.connect("clicked", lambda _, c=confirm: c.set_visible(False))
                yes.connect("clicked", lambda _, k=key: self.request_manual("remove", k))
                self.manual_items[key] = check, remove, confirm, cancel, yes
        except (ValueError, OSError):
            self.message.set_text(tr("手動登録を読み込めませんでした"))
            return
        if not self.manual_items:
            self.rows.append(label(tr("手動登録はありません。"), "detail"))

    def clear_confirmation(self):
        if self.confirm is not None:
            self.note.set_text("")
            self.confirm = None

    def changed(self, *_):
        self.clear_confirmation()
        scope = self.scope.get_active_id()
        self.off_hint.set_visible(scope == "off")
        count = 0
        for item, system in self.entries.values():
            visible = scope == "all" or (scope == "user" and not system)
            item.set_visible(visible)
            count += visible
        self.empty.set_visible(not count and scope != "off")
        if hasattr(self.owner, "session"):
            self.owner.refresh()

    def values(self):
        excluded = self.missing.union(k for k, (b, _) in self.entries.items() if not b.get_active())
        return self.scope.get_active_id(), self.restore.get_active(), excluded

    def load(self, settings):
        scope, restore, excluded = settings
        self.missing = excluded.difference(self.entries)
        self.scope.set_active_id(scope)
        self.restore.set_active(restore)
        for name, (button, _) in self.entries.items():
            button.set_active(name not in excluded)
        self.changed()

    def save(self):
        mode, restore, excluded = self.values()
        try:
            atomic_text(self.path, "\n".join([mode, str(restore).lower(), *sorted(excluded)]) + "\n")
        except OSError:
            self.owner.status.set_text(tr("保存できませんでした"))
            return
        self.saved = self.values()
        self.owner.refresh()
        self.owner.status.set_text(tr("保存しました。次回ログイン時に反映します"))

    def update_actions(self):
        pending = (self.root / "restore.pending").exists()
        if pending:
            self.note.set_text(tr("次回ログイン時の復元を予約しました"))
        self.actions["cancel"].set_visible(pending)
        self.actions["restore"].set_sensitive(not pending and (self.root / "backup.json").is_file())
        self.actions["undo"].set_visible(not pending and (self.root / "before-restore.json").is_file())
        self.actions["backup"].set_sensitive(not pending)

    def action(self, button, action):
        backup = self.root / "backup.json"
        pending = self.root / "restore.pending"
        if action != "cancel" and (action != "backup" or backup.exists()) and self.confirm != action:
            self.confirm = action
            self.note.set_text((tr("前のバックアップを上書きします。") if action == "backup" else
                                tr("次回ログイン時に設定を置き換えます。")) + tr(" 確定するには同じボタンをもう一度押してください。"))
            return
        self.confirm = None
        try:
            if action == "backup":
                atomic_text(backup, snapshot(self.root))
                self.note.set_text(tr("バックアップを作成しました"))
            elif action == "cancel":
                pending.unlink(missing_ok=True)
                self.note.set_text(tr("復元予約を取り消しました"))
            else:
                source = backup if action == "restore" else self.root / "before-restore.json"
                data = source.read_text(encoding="utf-8")
                unpack_snapshot(data)
                atomic_text(pending, data)
                self.note.set_text(tr("次回ログイン時の復元を予約しました"))
        except (ValueError, OSError):
            self.note.set_text(tr("設定ファイルを確認してください。操作を完了できませんでした。"))
        self.update_actions()
