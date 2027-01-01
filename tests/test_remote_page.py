import ast
import runpy
import tempfile
import textwrap
import unittest
from pathlib import Path

SRC = Path(__file__).resolve().parents[1] / "src"
page = runpy.run_path(str(SRC / "remote_page.py"))


class RemotePage(unittest.TestCase):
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
            page["save_rdp_profile"](path)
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
                page["save_rdp_profile"](path)
            self.assertEqual(path.read_bytes(), raw)

    def test_translation(self):
        messages = dict(line.split("\t", 1) for line in (SRC / "messages.en.tsv").read_text().splitlines())
        source = (SRC / "preferences.py").read_text()
        remote = source[source.index("    def session_remote_page"):source.index("    def remote_page")]
        for code in (textwrap.dedent(remote), (SRC / "remote_page.py").read_text()):
            for node in ast.walk(ast.parse(code)):
                if isinstance(node, ast.Constant) and isinstance(node.value, str) and any("ぁ" <= c <= "鿿" for c in node.value):
                    self.assertTrue(node.value in messages, node.value)
