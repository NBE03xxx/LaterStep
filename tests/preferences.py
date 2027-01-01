# Loaded after the GTK view only in a smoke-test build.
def check_english_pages(view):
    import re

    # App names and font families are supplied by the system. Text entered by
    # the user is deliberately excluded from this check.
    external = {app.get_name() for app in Gio.AppInfo.get_all()}
    external.update(app.get_display_name() for app in Gio.AppInfo.get_all())
    external.update(f.get_name() for f in view.win.get_pango_context().list_families())
    japanese = re.compile(r"[ぁ-んァ-ヶ一-龠]")
    untranslated = set()

    def inspect_text(text):
        if text and text not in external and japanese.search(text):
            untranslated.add(text)

    def inspect(widget):
        if isinstance(widget, Gtk.Label):
            inspect_text(widget.get_text())
        elif isinstance(widget, (Gtk.Button, Gtk.CheckButton)):
            inspect_text(widget.get_label())
        elif isinstance(widget, (Gtk.Entry, Gtk.SearchEntry)):
            inspect_text(widget.get_placeholder_text())
        elif isinstance(widget, Gtk.DropDown) and isinstance(widget.get_model(), Gtk.StringList):
            model = widget.get_model()
            for index in range(model.get_n_items()):
                inspect_text(model.get_string(index))
        inspect_text(widget.get_tooltip_text())
        child = widget.get_first_child()
        while child:
            inspect(child)
            child = child.get_next_sibling()

    inspect_text(view.win.get_title())
    for tab in view.tabs:
        inspect(tab)
        tab.set_active(True)
        inspect(view.stack.get_visible_child())
    assert not untranslated, sorted(untranslated)
    print(f"PASS English text across {len(view.tabs)} settings pages", file=sys.stderr)


def exercise():
    view = application.dialog
    if view.busy:
        return True
    step = next(steps)
    if step == "locale":
        view.receive("about")
        page = view.updates
        assert view.tabs[18].get_active() and not view.save.get_visible()
        assert page.automatic.get_active()
        page.automatic.set_active(False)
        assert (view.session.root / "disable-update-check").is_file()
        page.automatic.set_active(True)
        assert not (view.session.root / "disable-update-check").exists()
        page.installed, page.target = "0.2.10", "0.3.0"
        page.install.emit("clicked")
        assert "0.2.10 → 0.3.0" in page.prompt.get_text() and "0.3" in page.prompt.get_text().split("\n")[1]
        page.confirm(False)
        page.installed, page.target = "0.3.4", "0.4.0"
        page.install.emit("clicked")
        text = page.prompt.get_text()
        assert text.startswith("0.3.4 → 0.4.0\n") and "0.4" in text.split("\n")[1]
        assert "Remote Access" in text or "リモートアクセス" in text
        page.confirm(False)
        page.installed, page.target = "0.2.10", "0.2.11"
        page.install.emit("clicked")
        assert "0.3" not in page.prompt.get_text()
        print("PASS migration and patch prompts", file=sys.stderr)
        assert page.question.get_visible()
        page.question.get_last_child().get_first_child().emit("clicked")
        assert not page.question.get_visible() and not page.installing
        print("PASS update route, opt-out, opt-in and cancel", file=sys.stderr)
        view.tabs[19].set_active(True)
        assert not view.help.get_visible() and not view.save.get_visible()
        view.tabs[18].set_active(True)
        assert view.help.get_visible()
        if os.getenv("LATERSTEP_FIXTURE_HOME"):
            assert Path.home() == Path(os.environ["LATERSTEP_FIXTURE_HOME"])
            assert STATE == Path.home() / "state/laterstep/updates"
            assert page.rows[0][0] == "2026-12-26"
            assert len(page.folders) == len(page.rows) == 3
            page.history.set_active(1)
            page.remove.emit("clicked")
            page.cancel.emit("clicked")
            assert len(history_entries()) == 3
            page.remove.emit("clicked")
            page.accept.emit("clicked")
            assert [r[1] for r in page.rows] == ["0.2.6", "0.2.4"] and len(page.folders) == 3
            path = Path.home() / "LaterStep-rollback-before-0.2.5"
            assert (path / "settings.json").read_text() == "TEST"
            page.backups.set_active_id(path)
            page.trash.emit("clicked")
            page.cancel.emit("clicked")
            assert path.exists()
            page.trash.emit("clicked")
            page.accept.emit("clicked")
            assert not path.exists() and len(page.folders) == len(page.rows) == 2
            assert (Path.home() / "data/Trash/files" / path.name / "settings.json").is_file()
            page.clear.emit("clicked")
            page.accept.emit("clicked")
            assert not page.rows and not page.remove.get_sensitive() and len(page.folders) == 2
            print("PASS update cleanup, cancellation, isolated Trash and Help", file=sys.stderr)
        if os.environ.get("LATERSTEP_MESSAGES"):
            check_english_pages(view)
        view.tabs[0].set_active(True)
        return True
    if step == "always":
        for i, key, value in [(12, "Count", 7), (13, "probe-menu", "First"), (14, "Left", True),
                              (15, "History", 33), (16, "MenuTransparency", True)]:
            view.tabs[i].set_active(True)
            page = view.current_extra
            if i == 12:
                page.controls[key].set_value(value)
                page.controls["Name7"].set_text("資料")
            elif i == 13:
                assert view.design.scope.get_model().get_string(7) == "7  資料"
                assert not page.values()["RememberApps"]
                page.controls["RememberApps"].set_active(True)
                choice, line, _ = page.apps[key]
                name = line.get_first_child()
                assert name.get_label() == "000 probe-menu" and name.get_xalign() == 0
                assert name.get_hexpand() and not name.get_wrap()
                assert line.get_last_child() == choice and not choice.get_hexpand()
                choice.set_active_id(value)
                page.apps["probe-dock"][0].set_active_id("Hidden")
            elif i == 14:
                for mode in ("hybrid", "auto", "csd"):
                    assert page.controls["Frameorg.gnome.Nautilus"].set_active_id(mode)
                    assert page.values()["Frameorg.gnome.Nautilus"] == mode
                    assert page.values()["Frameorg.gnome.TextEditor"] == "auto"
                for style in BUTTON_STYLES:
                    page.controls["ButtonStyle"].set_active_id(style)
                    assert page.values()["ButtonStyle"] == style
                    assert page.sample.get_visible_child_name() == style
                    if style != "standard":
                        assert page.sample.get_visible_child().get_paintable() is not None
                page.controls[key].set_active(value)
                print("PASS five window button previews", file=sys.stderr)
            elif i == 15:
                page.controls[key].set_value(value)
            else:
                page.controls[key].set_active(value)
            assert view.save.get_sensitive()
            view.save.emit("clicked")
            assert not view.save.get_sensitive()
            view.reset.emit("clicked")
            assert view.save.get_sensitive()
            view.revert.emit("clicked")
            assert page.values() == page.saved
        view.tabs[17].set_active(True)
        view.themes.name.set_text("試験")
        view.themes.store()
        view.design.gradient.set_active(False)
        view.themes.load()
        assert view.design.values() == view.saved_design
        d = view.design
        d.hex.set_text("#F9Dc52")
        d.inputs[0].set_active_id("light")
        d.swatch.set_rgba(color("220044"))
        d.swatch.emit("color-set")
        assert d.style()[7:9] == ("custom", "custom")
        assert d.style()[13:15] == ("f9dc52", "220044")
        d.pin_choices["dark"].set_active_id("custom")
        view.themes.name.set_text("配色")
        view.themes.store()
        d.select(view.saved_design)
        view.themes.load()
        assert d.style()[7:9] == ("custom", "custom")
        assert d.style()[10] == "custom"
        assert d.style()[13:15] == ("f9dc52", "220044")
        view.themes.choices.set_active_id("試験")
        view.themes.load()
        assert view.design.values() == view.saved_design
        print("PASS custom color theme and restoration", file=sys.stderr)
        # Older themes must preserve the current pin settings and missing text scale.
        path = view.themes.folder / "試験.json"
        original = list(view.saved_design)
        view.design.pin_choices["dark"].set_active_id("forest")
        view.design.pin_fill.set_active_id("horizontal")
        previous = original.copy()
        path.write_text(json.dumps(original[:13]+original[15:]), encoding="utf-8")
        view.design.hex.set_text("#02a1bc")
        view.themes.load()
        assert view.design.style()[13] == "02a1bc" and view.design.style()[7] == "teal"
        view.design.select(original)
        del previous[13:15]
        previous.insert(13, "auto")
        previous[0] = "auto"
        path.write_text(json.dumps(previous), encoding="utf-8")
        view.themes.load()
        assert view.design.values() == ("dark", *original[1:])
        view.design.pin_choices["dark"].set_active_id("forest")
        view.design.pin_fill.set_active_id("horizontal")
        for omit_scale in (False, True):
            legacy = original.copy()
            if omit_scale:
                del legacy[len(STYLE_DEFAULT)-1]
            del legacy[10:15]
            path.write_text(json.dumps(legacy), encoding="utf-8")
            view.design.gradient.set_active(False)
            view.themes.load()
            assert view.design.gradient.get_active()
            assert view.design.style()[10:13] == ("forest", "classic", "horizontal")
        path.write_text(json.dumps(original), encoding="utf-8")
        view.themes.load()
        assert view.design.values() == view.saved_design
        view.tabs[0].set_active(True)
        assert view.values() == ("overlap", "pressure", "none", "true", "false", "modern", "end")
        view.tabs[6].set_active(True)
        view.positions[0][0].set_active_id("left")
        view.positions[0][1].set_value(25)
        view.angle.set_active(0)
        assert view.layout() == "left,25,0,right,0,0,bottom,0,0,0"
        view.revert.emit("clicked")
        assert view.layout() == DEFAULT_LAYOUT
        view.tabs[0].set_active(True)
        view.buttons["always"].set_active(True)
    elif step == "auto":
        assert view.saved == ("always", "pressure", "none", "true", "false", "modern", "end")
        view.buttons["clip"].set_active(False)
        assert view.values() == ("overlap", "pressure", "dock,running", "true", "false", "modern", "end")
        view.revert.emit("clicked")
        assert view.checked() == set(PANELS)
        view.buttons["auto"].set_active(True)
        view.tabs[1].set_active(True)
        view.buttons["dwell"].set_active(True)
        view.corner.set_active(False)
    elif step == "maximized":
        assert view.saved == ("auto", "dwell", "none", "false", "false", "modern", "end")
        view.tabs[0].set_active(True)
        view.menu_style.set_active_id("classic")
        view.media.set_active_id("start")
        view.group_minimized.set_active(True)
        view.revert.emit("clicked")
        assert view.menu_style.get_active_id() == "modern"
        assert view.media.get_active_id() == "end"
        assert not view.group_minimized.get_active()
        view.menu_style.set_active_id("classic")
        view.media.set_active_id("start")
        view.group_minimized.set_active(True)
        view.buttons["maximized"].set_active(True)
    elif step in PANELS:
        view.tabs[2].set_active(True)
        for name in PANELS:
            view.buttons[name].set_active(name == step)
    elif step == "status":
        view.tabs[3].set_active(True)
        return True
    elif step == "edit":
        page = view.indicators
        assert not page.apps["offline"].get_active()
        page.populate(["Nextcloud", "dropbox-client-*"], page.hidden())
        page.apps["Nextcloud"].set_active(False)
        page.apps["offline"].set_active(True)
        view.revert.emit("clicked")
        assert page.apps["Nextcloud"].get_active() and not page.apps["offline"].get_active()
        page.controls["Clock"][1].set_active(True)
        page.controls["Bell"][1].set_active(False)
        distance = 2 * (page.controls["Clock"][0].get_height()+page.rows.get_spacing())
        for signal in ("drag-begin", "drag-update", "drag-end"):
            page.drags["Clock"].emit(signal, 0, 0 if signal == "drag-begin" else distance)
        assert page.order[2] == "Clock"
        page.apps["Nextcloud"].set_active(False)
        page.master.set_active(False)
    elif step == "restore":
        page = view.indicators
        assert view.saved_status == page.values() and not page.master.get_active()
        page.master.set_active(True)
        page.populate([], page.hidden())
        assert not page.apps["Nextcloud"].get_active()
        page.apps["Nextcloud"].set_active(True)
    elif step == "style":
        view.tabs[4].set_active(True)
        appearance = view.stack.get_child_by_name("外観")
        assert view.menu_style.get_parent() == appearance.get_first_child()
        assert not view.menu_style.is_ancestor(view.stack.get_child_by_name("背景"))
        d = view.design
        english = bool(os.environ.get("LATERSTEP_MESSAGES"))
        assert view.win.get_title() == ("Desktop Settings" if english else "デスクトップ設定")
        assert view.save.get_label() == ("Save" if english else "保存")
        assert view.buttons["overlap"].get_label() == (
            "Hide Behind Windows" if english else "窓と重なった部分を隠す"
        )
        assert d.choices["teal"].get_label() == ("Teal" if english else "ティール")
        assert view.indicators.controls["Volume"][1].get_label() == ("Volume" if english else "音量")
        assert d.inputs[0].get_selected_item().get_string() == ("Dark" if english else "ダーク")
        assert d.style() == STYLE_DEFAULT and len(d.choices) == 6
        assert d.lock_value() == "solid|142431|142431|"
        before_lock = d.values()
        d.lock_image(os.path.abspath("docs/preferences.png"))
        assert d.lock_value().startswith("fill|") and view.save.get_sensitive()
        assert d.values() == before_lock
        d.lock_image("/dev/null/not-an-image")
        assert d.lock_value().endswith("preferences.png")
        d.lock_image("")
        assert not view.save.get_sensitive()
        d.hex.set_text("#xyz")
        assert not view.save.get_sensitive() and view.revert.get_sensitive()
        view.revert.emit("clicked")
        assert not d.invalid_accent
        assert d.icon_size.set_active_id("48") and view.save.get_sensitive()
        view.revert.emit("clicked")
        assert d.style() == STYLE_DEFAULT and not view.save.get_sensitive()
        assert view.win.has_css_class("night")
        d.inputs[0].set_active_id("light")
        assert not view.win.has_css_class("night")
        assert set(d.inputs[0].keys) == {"dark", "light"}
        print("PASS settings window follows desktop", file=sys.stderr)
        assert d.choices["teal"].get_active()
        for mode, choice in (("dark", "graphite"), ("light", "bordeaux")):
            d.inputs[0].set_active_id(mode)
            assert d.choices["teal"].get_active()
            for key, button in d.choices.items():
                button.set_active(True)
                assert d.palettes[mode] == key
            d.choices[choice].set_active(True)
        for n in ("24", "256", "68", "80"):
            assert d.icon_size.set_active_id(n) and d.style()[-2] == n
        d.gradient.set_active(False)
        for fill in ("horizontal", "vertical", "solid", "diagonal"):
            assert d.pin_fill.set_active_id(fill)
            assert d.style()[12] == fill
        d.pin_choices["dark"].set_active_id("navy")
        d.pin_choices["light"].set_active_id("forest")
        for mode, key in (("dark", "graphite"), ("light", "bordeaux")):
            d.inputs[0].set_active_id(mode)
            assert d.choices[key].get_active() and not d.gradient.get_active()
        d.inputs[0].set_active_id("dark")
        d.hex.set_text("ffec44")
        d.inputs[0].set_active_id("light")
        d.hex.set_text("#220044")
        d.pin_choices["light"].set_active_id("custom")
        view.design.inputs[3].set_value(12)
        view.design.inputs[6].set_value(32)
        d.lock_color.set_rgba(color("345678"))
        d.lock_image(os.path.abspath("docs/clip.png"))
        d.text_scale.set_text("127")
        assert view.save.get_sensitive() and d.style()[-1] == "127"
    elif step == "wall":
        assert view.saved_design[10:13] == ("navy", "custom", "diagonal")
        assert view.design.ink == {"dark": (0,0,0), "light": (1,1,1)}
        assert view.saved_design[13:15] == ("ffec44", "220044")
        view.tabs[14].set_active(True)
        assert view.extra["窓の装飾"].sample.get_child_by_name("maker").get_paintable() is not None
        print("PASS custom palette preview and save", file=sys.stderr)
        assert view.saved_design[0] == "light" and view.saved_design[len(STYLE_DEFAULT)-2:len(STYLE_DEFAULT)] == ("80", "127")
        view.tabs[5].set_active(True)
        d = view.design
        d.mode.set_active_id("horizontal")
        d.scope.set_active(1)
        assert d.inherit.get_active()
        d.inherit.set_active(False)
        d.mode.set_active_id("tile")
        assert not view.save.get_sensitive()
        d.path = os.path.abspath("docs/preferences.png")
        d.mode.set_active_id("fit")
        assert d.pix and d.walls[1].startswith("fit|")
        prior = d.values()
        theme = view.themes
        packed = theme.pack()
        assert d.path not in packed
        assert view.saved_lock == "fill|345678|345678|" + os.path.abspath("docs/clip.png")
        assert "clip.png" not in packed
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            path = root / "test.laterstep"
            path.write_text(packed)
            name, data, button, missing = theme.unpack(path, root)
            assert button == "color" and data[18].startswith("fit|")
            assert Path(data[18].split("|",3)[3]).exists()
            obj = json.loads(packed)
            obj["style"][2] = "LaterStep Missing Font"
            path.write_text(json.dumps(obj))
            assert obj["style"][2] in theme.unpack(path, root)[3]
            theme.preview(path)
            dialog = next(w for w in Gtk.Window.list_toplevels() if isinstance(w, Gtk.Dialog) and w.get_visible())
            dialog.response(Gtk.ResponseType.CANCEL)
            assert d.values() == prior and theme.button is None
            obj["walls"][1] = "fit|111111|222222|../file"
            path.write_text(json.dumps(obj))
            try:
                theme.unpack(path,root)
            except ValueError:
                pass
            else:
                raise AssertionError("unsafe image path accepted")
            obj["walls"][1] = json.loads(packed)["walls"][1]
            obj["button"] = "flat"
            path.write_text(json.dumps(obj))
            theme.preview(path)
            dialog = next(w for w in Gtk.Window.list_toplevels() if isinstance(w, Gtk.Dialog) and w.get_visible())
            dialog.response(Gtk.ResponseType.ACCEPT)
            assert theme.button == "flat" and d.style()[2] == prior[2]
            theme.accept(root, name, data, button)
            assert Path(d.walls[1].split("|",3)[3]).exists()
            d.select(prior)
        print("PASS portable theme and invalid image reference",file=sys.stderr)
        colors = wallpaper_colors(d.pix)
        assert 1 < len(colors) <= 5
        for line in d.suggestions:
            assert line.get_first_child().get_tooltip_text() == "#" + colors[0].upper()
        d.suggestions[1].get_first_child().emit("clicked")
        assert view.tabs[4].get_active() and d.choices["custom"].get_active()
        assert d.accents == {"dark": "ffec44", "light": colors[0]}
        assert d.values()[15:] == prior[15:]
        d.suggestions[0].get_last_child().emit("clicked")
        assert d.accents["light"] == colors[-1]
        d.hex.set_text("#220044")
        assert d.values() == prior
        d.scope.set_active(0)
        assert d.sampled_pix is None
        d.suggestions[0].get_first_child().emit("clicked")
        assert view.tabs[5].get_active()
        d.scope.set_active(1)
        assert d.sampled_pix is d.pix
        print("PASS wallpaper color suggestions", file=sys.stderr)
    elif step == "override":
        d = view.design
        assert view.saved_design[len(STYLE_DEFAULT)+1].startswith("fit|")
        d.inherit.set_active(True)
        d.scope.set_active(2)
        d.inherit.set_active(False)
        d.mode.set_active_id("solid")
        d.colors[0].set_rgba(color("ac7621"))
        d.colors[0].emit("color-set")
    elif step == "equipment":
        d = view.hardware
        view.tabs[7].set_active(True)
        assert not d.test.get_sensitive()
        d.catalog("A:1920x1200@60000:120:0:1920x1200@60000:1920x1200@60000,1920x1200@75000,1280x800@60000 B:800x600@60000:180:1:800x600@60000:800x600@60000")
        d.mode.set_active_id("1280x800")
        d.scale.set_value(125)
        d.turn.set_active_id("3")
        d.output.set_active(1)
        import cairo
        canvas = cairo.ImageSurface(cairo.FORMAT_ARGB32, 600, 110)
        d.draw_map(None, cairo.Context(canvas), 600, 110)
        center = lambda i: sum(d.boxes[i][:2])/2
        d.begin_map(None, center(1), 30)
        d.end_map(None, center(0)-center(1), 0)
        assert d.names == ["B","A"]
        assert d.monitors["A"][:3] == ["1280x800@60000","150","3"], d.monitors["A"][:3]
        d.catalog("")
        view.tabs[8].set_active(True)
        if os.getenv("LATERSTEP_TEST_STICK") in ("middle", "motion"):
            assert d.stick and not d.custom.get_active()
            assert d.stick_fields[-1].get_visible() == (os.getenv("LATERSTEP_TEST_STICK") == "middle")
            d.stick.set_expanded(True)
            d.custom.set_active(True)
            d.stick_fields[0].set_value(145)
            d.stick_fields[2].set_value(120)
            expected = d.saved + ",145,true,120,100,false,true"
            assert d.input_wire() == expected and view.save.get_sensitive()
            d.load_input(d.saved)
            assert not d.custom.get_active() and d.input_wire() == d.saved
            d.load_input(expected)
            assert d.input_wire() == expected
            d.custom.set_active(False)
            assert d.input_wire() == d.saved
        else:
            assert d.stick is None
            hidden = d.saved + ",120,false,50,90,true,false"
            d.load_input(hidden)
            assert d.input_wire() == hidden
            d.load_input(d.saved)
        if os.getenv("LATERSTEP_TEST_STICK") == "middle":
            d.custom.set_active(True)
            d.stick_fields[3].set_value(85)
            d.stick_fields[4].set_active(True)
            d.stick_fields[5].set_active(False)
            assert not d.stick_fields[3].is_sensitive()
        print("PASS trackpoint settings", file=sys.stderr)
        d.controls[0].set_value(115)
        d.controls[13].set_active(False)
        for w in d.controls[14:17]:
            w.set_active(True)
        view.tabs[9].set_active(True)
        d.controls[10].set_active_id("40")
        assert not view.save.get_sensitive()
        d.controls[10].set_active_id("38")
        d.controls[8].set_active_id("jp")
        d.controls[6].set_value(30)
        assert view.save.get_sensitive()
    elif step == "power":
        view.tabs[10].set_active(True)
        d = view.hardware
        assert d.power_wire() == "0,0,0,0,0,0,15"
        d.load_power("10,5,30,5,2,15,20")
        view.revert.emit("clicked")
        assert d.power_wire() == d.power_saved
        d.load_power("10,5,30,5,2,15,20")
        assert view.save.get_sensitive()
    elif step == "session":
        view.tabs[11].set_active(True)
        s = view.session
        assert s.values() == ("user", False, frozenset())
        s.scope.set_active_id("off")
        view.revert.emit("clicked")
        assert s.values() == s.saved
        s.entries["example.desktop"][0].set_active(False)
        s.chooser.set_selected(s.ids.index("probe-manual"))
        s.add.emit("clicked")
        s.restore.set_active(True)
        assert view.save.get_sensitive()
        s.actions["backup"].emit("clicked")
        assert s.note.get_text() == tr("バックアップを作成しました")
        s.actions["restore"].emit("clicked")
        assert not (s.root / "restore.pending").exists()
        assert s.note.get_text() == (
            tr("次回ログイン時に設定を置き換えます。")
            + tr(" 確定するには同じボタンをもう一度押してください。")
        )
        s.actions["restore"].emit("clicked")
        assert (s.root / "restore.pending").exists()
        s.actions["cancel"].emit("clicked")
        assert not (s.root / "restore.pending").exists()
    elif step == "manual-disable":
        s = view.session
        assert set(s.dock_items)=={"1:clock","2:clock"}
        assert s.dock_items["1:clock"].get_active() and not s.dock_items["2:clock"].get_active()
        assert "-12" not in s.dock_items["1:clock"].get_label()
        s.dock_actions.get_first_child().emit("clicked")
        assert set(s.manual_items) == {"probe-manual", "probe-dock", "probe-menu", "probe-clip"}
        check, remove, confirm, cancel, yes = s.manual_items["probe-manual"]
        assert check.get_active()
        check.set_active(False)
        return True
    elif step == "dockapps-off":
        s = view.session
        assert all(w.get_active() for w in s.dock_items.values())
        s.dock_actions.get_last_child().emit("clicked")
        return True
    elif step == "manual-remove":
        s = view.session
        check, remove, confirm, cancel, yes = s.manual_items["probe-manual"]
        assert not any(w.get_active() for w in s.dock_items.values())
        s.dock_items["2:clock"].set_active(True)
        assert not check.get_active()
        remove.emit("clicked")
        assert confirm.get_visible()
        cancel.emit("clicked")
        assert not confirm.get_visible() and "probe-manual" in s.manual_items
        remove.emit("clicked")
        yes.emit("clicked")
        return True
    elif step == "placement":
        assert not view.session.dock_items["1:clock"].get_active()
        assert view.session.dock_items["2:clock"].get_active()
        print("PASS DockApp batch and individual changes",file=sys.stderr)
        assert "probe-manual" not in view.session.manual_items
        assert view.hardware.power_saved == "10,5,30,5,2,15,20"
        suffix = ",false,true,true,true"
        if os.getenv("LATERSTEP_TEST_STICK") == "middle":
            suffix += ",145,true,120,85,true,false"
        assert view.hardware.saved.startswith("115,") and view.hardware.saved.endswith(suffix)
        view.tabs[6].set_active(True)
        view.positions[0][0].set_active_id("bottom")
        view.positions[0][1].set_value(17)
        view.angle.set_active(0)
        assert not view.edit.get_sensitive()
    else:
        assert view.saved_layout == "bottom,17,0,left,0,0,right,0,0,0"
        assert view.saved_design[len(STYLE_DEFAULT)+1] == "" and view.saved_design[len(STYLE_DEFAULT)+2].startswith("solid|ac7621|")
        assert view.saved == ("maximized", "dwell", "running", "false", "true", "classic", "start")
        view.reset.emit("clicked")
        assert view.design.style() == STYLE_DEFAULT
        assert view.design.lock_value() == "solid|142431|142431|"
        assert view.values() == ("overlap", "pressure", "none", "true", "false", "modern", "end")
        view.revert.emit("clicked")
        assert view.values() == view.saved
        assert view.design.values() == view.saved_design
        assert view.design.lock_value() == view.saved_lock
        assert view.edit.get_sensitive()
        view.edit.emit("clicked")
        return False
    view.save.emit("clicked")
    return True


steps = iter(["locale", "always", "auto", "maximized", "dock", "clip", "running", "status", "edit", "restore", "style", "wall", "override", "equipment", "power", "session", "manual-disable", "dockapps-off", "manual-remove", "placement", "close"])
GLib.timeout_add(650, exercise)
application.run([])
