"""Public report output must not inherit private identifiers or arbitrary paths."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


CHECK = Path(__file__).resolve().parents[1] / "packaging/laterstep-check"


class ReportTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="PRIVATE-")
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.db = self.root / "var/lib/dpkg/status"
        self.db.parent.mkdir(parents=True)
        release = self.root / "usr/lib/os-release"
        release.parent.mkdir(parents=True)
        release.write_text('ID=ubuntu\nVERSION_ID="26.04"\nPRETTY_NAME="PRIVATE"\n')

    def report(self, version, session="wayland", locale="C"):
        self.db.write_text("Package: laterstep-session\nStatus: install ok installed\n"
                           f"Version: {version}\nArchitecture: amd64\n"
                           "Maintainer: PRIVATE\nDescription: PRIVATE\n\n"
                           "Package: ibus\nStatus: install ok installed\n"
                           "Version: 1:1.5.34-PRIVATE\nArchitecture: amd64\n"
                           "Maintainer: PRIVATE\nDescription: PRIVATE\n\n")
        return subprocess.run(
            [sys.executable, "-I", CHECK, "--report", "--root", self.root],
            env={**os.environ, "LC_ALL": locale, "XDG_SESSION_TYPE": session,
                 "HOME": str(self.root), "DISPLAY": "PRIVATE", "USER": "PRIVATE",
                 "WAYLAND_DISPLAY": "PRIVATE", "HOSTNAME": "PRIVATE"},
            capture_output=True, text=True)

    def test_limited_summary(self):
        for locale in ("C", "ja_JP.UTF-8"):
            result = self.report("0.1.0~preview.beta.1~local20261226010101", locale=locale)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stderr, "")
            self.assertEqual(result.stdout.splitlines()[:4], [
                "OS: Ubuntu 26.04", "Architecture: amd64", "Session: wayland",
                "laterstep-session: 0.1.0-beta.1"])
            self.assertIn("ibus: 1.5.34\n", result.stdout)
            self.assertIn("swaylock: unavailable\n", result.stdout)
            self.assertNotIn("PRIVATE", result.stdout)
            self.assertNotIn("20261226", result.stdout)

    def test_debian_trial(self):
        release = self.root / "usr/lib/os-release"
        release.write_text('ID=debian\nVERSION_ID="13"\nPRETTY_NAME="PRIVATE"\n')
        result = self.report("0.2.10~stable~local20261230123456+deb13")
        self.assertIn("OS: Debian 13\n", result.stdout)
        self.assertIn("laterstep-session: 0.2.10\n", result.stdout)
        self.assertNotIn("PRIVATE", result.stdout)
        release.write_text('ID=debian\nVERSION_ID="13PRIVATE"\n')
        self.assertIn("OS: unknown", self.report("0.2.10").stdout)

    def test_untrusted_metadata(self):
        result = self.report("1.0.0+PRIVATE", "wayland\nPRIVATE")
        self.assertIn("Session: unknown", result.stdout)
        self.assertIn("laterstep-session: unknown", result.stdout)
        self.assertNotIn("PRIVATE", result.stdout + result.stderr)

    def test_missing_package(self):
        result = self.report("0.1.0~stable~local20261226010101")
        self.assertIn("laterstep-session: 0.1.0\n", result.stdout)
        self.db.write_text("")
        result = subprocess.run([sys.executable, "-I", CHECK, "--report", "--root", self.root],
                                capture_output=True, text=True)
        self.assertEqual(result.returncode, 1)
        self.assertNotIn("PRIVATE", result.stdout + result.stderr)
