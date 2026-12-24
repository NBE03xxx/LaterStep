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
            assert login.get_visible()
            login.set_active(True)
        else:
            assert not login.get_visible()
            entry.set_text("/bin/true")
            target.set_active(2)
            image.set_text(os.environ["LATERSTEP_PIN_EDIT_TEST"])
        submit()
        return False
    GLib.timeout_add(300, exercise)
