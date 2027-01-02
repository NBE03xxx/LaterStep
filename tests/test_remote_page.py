import ast
import os
import runpy
import tempfile
import textwrap
import unittest
from pathlib import Path

SRC = Path(__file__).resolve().parents[1] / "src"
page = runpy.run_path(str(SRC / "remote_page.py"))


class RemotePage(unittest.TestCase):
    def test_status_timer_is_separate_from_video_options(self):
        parse = page["remote_status"]
        options = "standard 1024x576 1280x720 1920x1080 2560x1440"
        for state, seconds, text in (("waiting", 300, "05:00"), ("auth", 159, "02:39"),
                                     ("retry", 90, "01:30"), ("permission", 9, "00:09")):
            self.assertEqual(parse(f"{state} {options} {seconds}"),
                             (state, options.split(), "   " + text))
        for state in ("idle", "waiting", "auth_expired", "retry_expired", "control", "view"):
            self.assertEqual(parse(f"{state} {options}"), (state, options.split(), ""))

    def test_windows_run_command(self):
        for w, h in [(1024, 640), (1280, 720), (1920, 1080), (2560, 1600)]:
            self.assertEqual(page["windows_command"]((w, h)),
                             f"mstsc /v:127.0.0.1:43389 /w:{w} /h:{h} /prompt")
        self.assertEqual(page["windows_command"]((0, 0)), "")

    def test_command(self):
        forward = page["ssh_forward"]
        for value in ("guest@pc", "a-b@host.example", "demo@192.0.2.3", "demo@2001:db8::1"):
            self.assertEqual(forward(value), "ssh -N -o ExitOnForwardFailure=yes "
                             "-o ServerAliveInterval=5 -o ServerAliveCountMax=3 "
                             "-L 127.0.0.1:43389:127.0.0.1:43389 " + value)

    def test_reject_invalid_destinations(self):
        for value in ("", "user", "user@", "-x@host", "u@@host", "a b@host", "u@host\n",
                      "u@a;b", "u@-arg", "u@host:22", "u@a..b", "u@192.0.2.999",
                      "u@127.0.0.1", "u@::1", "u@fe80::1%a", "u@host$var", "u@a&b"):
            self.assertIsNone(page["ssh_forward"](value), value)

    def test_profile(self):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "LaterStep.rdp"
            page["save_rdp_profile"](path, (1280, 800))
            raw = path.read_bytes()
            self.assertTrue(raw.startswith(b"\xff\xfe"))
            lines = raw.decode("utf-16").split("\r\n")
            self.assertEqual(lines.pop(), "")
            fields = dict(row.split(":", 1) for row in lines)
            self.assertEqual(len(lines), len(fields))
            self.assertEqual(fields["full address"], "s:127.0.0.1:43389")
            self.assertEqual(fields["username"], "s:laterstep")
            self.assertEqual(fields["desktopwidth"], "i:1280")
            self.assertEqual(fields["desktopheight"], "i:800")
            self.assertEqual(fields["authentication level"], "i:2")
            for name in ("enablecredsspsupport", "prompt for credentials"):
                self.assertEqual(fields[name], "i:1")
            for name in ("redirectclipboard", "autoreconnection enabled"):
                self.assertEqual(fields[name], "i:0")
            self.assertFalse(any("password" in k or "certificate" in k for k in fields))
            with self.assertRaises(FileExistsError):
                page["save_rdp_profile"](path, (1280, 800))
            self.assertEqual(path.read_bytes(), raw)

    def test_video_sizes(self):
        with tempfile.TemporaryDirectory() as d:
            for width, height in [(1024, 576), (1280, 720), (1920, 1080), (2560, 1440),
                                  (1024, 640), (1280, 800), (1920, 1200), (2560, 1600), (3840, 2160)]:
                path = Path(d) / f"{width}x{height}.rdp"
                page["save_rdp_profile"](path, (width, height))
                lines = path.read_text(encoding="utf-16").splitlines()
                self.assertIn(f"desktopwidth:i:{width}", lines)
                self.assertIn(f"desktopheight:i:{height}", lines)
            for invalid in [(0, 0), (1366, 768), (4096, 2161)]:
                with self.assertRaises(ValueError):
                    page["save_rdp_profile"](Path(d) / "invalid.rdp", invalid)

    @unittest.skipUnless(os.getenv("LATERSTEP_TEST_PACKAGE_GUI") == "1", "needs a private GTK display")
    def test_quality_control(self):
        from unittest.mock import Mock
        ui = dict(tr=lambda s: s, print=Mock())
        for name in ("settings_window", "remote_page"):
            exec((SRC / (name + ".py")).read_text(), ui)
        widgets = (SRC / "preferences.py").read_text()
        exec(widgets[widgets.index("def box("):widgets.index("DEFAULT_LAYOUT =")], ui)
        container = ui["box"](True)
        sharing, update = ui["connection_guide"](container)
        choice = container.get_first_child().get_last_child()
        ssh, rdp, verify = [section for section in container if isinstance(section, ui["Gtk"].Expander)]
        ssh_fields = list(ssh.get_child())
        target = ssh_fields[1].get_first_child()
        target.set_text("guest@pc")
        self.assertEqual(ssh_fields[2].get_text(), page["ssh_forward"]("guest@pc"))
        mstsc = list(rdp.get_child())[2]
        self.assertIn("Get-FileHash -Algorithm SHA256", list(verify.get_child())[2].get_text())
        spec = "standard 1024x576 1280x720 1920x1080 2560x1440".split()
        self.assertTrue(update(spec, True))
        self.assertEqual(mstsc.get_text(), page["windows_command"]((1280, 720)))
        self.assertEqual(choice.get_active_id(), "standard")
        self.assertIn("1280×720", choice.get_selected_item().get_string())
        model = choice.get_model()
        update(spec, True)
        self.assertIs(choice.get_model(), model)
        # A different host aspect ratio updates the choices without changing the preset.
        self.assertTrue(update("standard 1024x640 1280x800 1920x1200 2560x1600".split(), True))
        self.assertIn("1280×800", choice.get_selected_item().get_string())
        self.assertEqual(mstsc.get_text(), page["windows_command"]((1280, 800)))
        self.assertTrue(update(spec, True))
        self.assertIn("1280×720", choice.get_selected_item().get_string())
        ui["print"].assert_not_called()
        choice.set_active_id("light")
        ui["print"].assert_called_once_with("remote quality", "light", flush=True)
        self.assertFalse(choice.is_sensitive())
        spec[0] = "light"
        update(spec, True)
        self.assertTrue(choice.is_sensitive())
        self.assertIn("1024×576", choice.get_selected_item().get_string())
        sharing(True)
        self.assertEqual(target.get_text(), "")
        self.assertEqual(ssh_fields[2].get_text(), "")
        self.assertFalse(ssh.get_sensitive() or rdp.get_sensitive())
        self.assertTrue(verify.get_sensitive())
        update(spec, False)
        self.assertFalse(choice.is_sensitive())
        self.assertFalse(update(["light"] + ["0x0"] * 4, True))
        self.assertEqual(mstsc.get_text(), "")

    def test_translation(self):
        messages = dict(line.split("\t", 1) for line in (SRC / "messages.en.tsv").read_text().splitlines())
        source = (SRC / "preferences.py").read_text()
        remote = source[source.index("    def session_remote_page"):source.index("    def remote_page")]
        for code in (textwrap.dedent(remote), (SRC / "remote_page.py").read_text()):
            for node in ast.walk(ast.parse(code)):
                if isinstance(node, ast.Constant) and isinstance(node.value, str) and any("ぁ" <= c <= "鿿" for c in node.value):
                    self.assertTrue(node.value in messages, node.value)
