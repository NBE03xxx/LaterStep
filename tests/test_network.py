"""No system bus, hardware or real credentials needed."""
from pathlib import Path
import re
import unittest
from unittest.mock import Mock

SRC = Path(__file__).resolve().parents[1] / "src"


class Messages(unittest.TestCase):
    def test_translations(self):
        keys = {line.split("\t")[0] for line in (SRC / "messages.en.tsv").read_text().splitlines()}
        labels = re.findall(r'tr\("([^"]+)"\)', (SRC / "network.py").read_text())
        self.assertFalse(set(labels + ["Wi-Fi の接続・切断…", "有線の接続・切断…", "ネットワークの詳細設定…"]) - keys)


class Networks(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.ns = {"__name__": "network"}
        try:
            import gi
            gi.require_version("Gtk", "4.0")
            gi.require_version("NM", "1.0")
        except (ImportError, ValueError):
            raise unittest.SkipTest("GTK and NM introspection required")
        exec((SRC / "settings_i18n.py").read_text(), cls.ns)
        cls.ns["_MESSAGES"] = {}
        exec((SRC / "network.py").read_text(), cls.ns)

    def ap(self, name, strength=70, flags=0, private=False):
        ap = Mock()
        ap.get_ssid.return_value = self.ns["GLib"].Bytes.new(name)
        ap.get_strength.return_value = strength
        ap.get_wpa_flags.return_value = 0
        ap.get_rsn_flags.return_value = flags
        ap.get_flags.return_value = int(private)
        return ap

    def test_dedup_and_selection(self):
        device = Mock()
        secure = self.ns["Security"].KEY_MGMT_PSK
        active = self.ap(b"test", 30, secure)
        same = self.ap(b"test", 80, secure)
        public = self.ap(b"test")
        other = self.ap(b"second", 85)
        device.get_active_access_point.return_value = active
        device.get_access_points.return_value = [self.ap(b""), same, public, other, active]
        self.assertEqual(self.ns["choices"](device), [active, other, public])
        device.get_active_access_point.return_value = None
        self.assertEqual(self.ns["choices"](device), [other, same, public])

    def test_connection_settings(self):
        flags = self.ns["Security"]
        for flag, expected in [(flags.KEY_MGMT_PSK, "wpa-psk"), (flags.KEY_MGMT_SAE, "sae"), (0, "open")]:
            ap = self.ap(b"demo", flags=flag)
            profile = self.ns["new_wifi"](ap, "unit test")
            self.assertEqual(profile.get_setting_connection().get_num_permissions(), 1)
            sec = profile.get_setting_wireless_security()
            self.assertEqual(sec.get_key_mgmt() if sec else "open", expected)
            self.assertEqual(profile.get_setting_wireless().get_ssid().get_data(), b"demo")
            profile.normalize()
            self.assertTrue(profile.verify())

    def test_unsupported_and_invalid(self):
        flags = self.ns["Security"]
        for ap in [self.ap(b"a", private=True), self.ap(b"a", flags=flags.KEY_MGMT_802_1X),
                   self.ap(b"a", flags=flags.KEY_MGMT_PSK), self.ap(b"a", flags=flags.KEY_MGMT_SAE)]:
            with self.assertRaises(ValueError):
                self.ns["new_wifi"](ap, "")
        self.assertFalse(self.ns["valid_key"]("wpa-psk", "z"*64))
        self.assertTrue(self.ns["valid_key"]("wpa-psk", "a"*64))

    def test_read_only(self):
        window = Mock(read_only=True)
        obj = Mock()
        self.ns["NetworkWindow"].request(window, obj, "disconnect")
        self.assertFalse(obj.mock_calls)

    def confirmation(self, action, profile=None, ap=None):
        # Exercise the actual confirmation callbacks with no GTK display or bus.
        window = Mock(busy=False, asking=False, read_only=False, wifi=ap is not None)
        window.devices.return_value = [window.device]
        window.device.get_access_points.return_value = [ap]
        window.device.get_available_connections.return_value = [profile]
        window.client.wireless_get_enabled.return_value = True
        window.secret = None
        window.clear.side_effect = lambda: self.ns["NetworkWindow"].clear_secret(window)
        window.render.side_effect = lambda *_: window.clear()
        buttons = {}
        def make_button(title, callback):
            buttons[title] = callback
            return Mock()
        from unittest.mock import patch
        with patch.dict(self.ns, tr=lambda s: s, button=make_button, label=Mock(), Gtk=Mock()):
            self.ns["NetworkWindow"].confirm(window, action, "demo", profile, ap)
        return window, buttons

    def test_cancel_and_stale(self):
        for action in ["disconnect", "radio", "connect"]:
            window, buttons = self.confirmation(action)
            buttons["キャンセル"]()
            window.request.assert_not_called()
        window, buttons = self.confirmation("disconnect")
        window.device.get_active_connection.return_value = None
        buttons["一時切断"]()
        window.request.assert_not_called()

    def test_disconnect_and_radio(self):
        window, buttons = self.confirmation("disconnect")
        buttons["一時切断"]()
        window.request.assert_called_once_with(window.device, "disconnect")
        window, buttons = self.confirmation("radio")
        buttons["demo"]()
        args = window.request.call_args.args
        self.assertEqual(args[1], "dbus_set_property")
        self.assertEqual(args[4], "WirelessEnabled")
        self.assertFalse(args[5].unpack())

    def test_saved_or_wired(self):
        for ap in [None, self.ap(b"test")]:
            profile = Mock()
            window, buttons = self.confirmation("connect", profile, ap)
            buttons["接続する"]()
            window.request.assert_called_once_with(window.client, "activate_connection",
                                                   profile, window.device, ap.get_path() if ap else None)

    def test_password_cancel(self):
        ap = self.ap(b"test", flags=self.ns["Security"].KEY_MGMT_PSK)
        window, buttons = self.confirmation("connect", ap=ap)
        entry = window.secret
        buttons["キャンセル"]()
        entry.set_text.assert_called_once_with("")
        window.request.assert_not_called()
