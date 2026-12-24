"""Exercise snapshots in a disposable configuration directory."""
from pathlib import Path
import runpy
import tempfile
import unittest

backup = runpy.run_path(str(Path(__file__).resolve().parents[1] / "src/backup.py"))


class SettingsTest(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        self.pin = self.root / "pins"
        self.pin.write_text("4 example\n")
        self.pending = self.root / "restore.pending"
        self.pending.write_text(backup["snapshot"](self.root))
        self.pin.write_text("4 changed\n")

    def test_round_trip(self):
        screen = self.root / "displays.conf"
        screen.write_text("screen")
        new = self.root / "windows.conf"
        new.write_text("日本語")
        backup["apply_pending"](self.root)
        self.assertEqual(screen.read_text(), "screen")
        self.assertFalse(new.exists())
        self.assertEqual(self.pin.read_text(), "4 example\n")
        undo = self.root / "before-restore.json"
        self.pending.write_text(undo.read_text())
        backup["apply_pending"](self.root)
        self.assertEqual(self.pin.read_text(), "4 changed\n")
        self.assertEqual(new.read_text(), "日本語")

    def test_legacy_keeps_manual_launchers(self):
        import hashlib
        import json
        files = backup["unpack_snapshot"](self.pending.read_text())
        del files["login-apps.conf"]
        payload = json.dumps(files)
        self.pending.write_text(hashlib.sha256(payload.encode()).hexdigest() + "\n" + payload)
        manual = self.root / "login-apps.conf"
        manual.write_text("+ editor\n")
        backup["apply_pending"](self.root)
        self.assertEqual(manual.read_text(), "+ editor\n")

    def test_damaged(self):
        self.pending.write_text(self.pending.read_text() + "x")
        with self.assertRaises(ValueError):
            backup["apply_pending"](self.root)
        self.assertEqual(self.pin.read_text(), "4 changed\n")

    def test_symlink(self):
        (self.root / "idle.conf").symlink_to(self.pin)
        with self.assertRaises(ValueError):
            backup["apply_pending"](self.root)
        self.assertEqual(self.pin.read_text(), "4 changed\n")


if __name__ == "__main__":
    unittest.main()
