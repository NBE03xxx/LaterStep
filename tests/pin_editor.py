    win.present()
    def exercise():
        if os.environ.get("LATERSTEP_MESSAGES"):
            assert win.get_title().endswith(" · Properties")
            assert login.get_label() == "Start at Login"
            assert save.get_label() == "Save"
        else:
            assert win.get_title().endswith(" · 個別設定")
        defaults()
        assert not login.get_active()
        if dedicated:
            assert kind.get_active_id() == "clock" and not entry.get_visible()
            selected = os.environ.get("LATERSTEP_TEST_BUILTIN", "x11")
            if os.environ.get("LATERSTEP_EXTERNAL_TEST") == "builtin":
                assert not external
                selected = "picker"
                assert kinds[selected] == ("Color Picker" if os.environ.get("LATERSTEP_MESSAGES") else "カラーピッカー")
            elif os.environ.get("LATERSTEP_EXTERNAL_TEST"):
                selected, = external
                assert selected.startswith("@external:eyedropper:1:")
            kind.set_active_id(selected)
            assert entry.get_visible() == (selected == "x11")
            assert duration.get_visible() == (selected == "timer")
            if selected == "timer":
                minutes.set_value(0)
                seconds.set_value(0)
                submit()
                assert message.get_text()
                seconds.set_value(3)
            assert login.get_visible() == (selected != "trash")
            login.set_active(selected != "trash" and not os.environ.get("LATERSTEP_EXTERNAL_TEST"))
        else:
            assert not login.get_visible()
            entry.set_text("/bin/true")
            target.set_active(2)
            image.set_text(os.environ["LATERSTEP_PIN_EDIT_TEST"])
        submit()
        return False
    GLib.timeout_add(300, exercise)
