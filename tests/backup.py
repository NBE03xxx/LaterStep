"""Exercise snapshots in a disposable configuration directory."""
from pathlib import Path
import runpy
import sys
import tempfile
import unittest
from unittest.mock import patch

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

    def test_interrupted_commit_keeps_undo(self):
        marker = self.root / "restore.in-progress"
        unlink = Path.unlink

        def interrupt(path, **kwargs):
            if path == marker:
                raise InterruptedError()
            unlink(path, **kwargs)

        with patch.object(Path, "unlink", interrupt), self.assertRaises(InterruptedError):
            backup["apply_pending"](self.root)
        self.assertFalse(self.pending.exists())
        self.assertTrue(marker.exists())
        self.assertEqual(self.pin.read_text(), "4 example\n")
        undo = self.root / "before-restore.json"
        backup["queue_restore"](self.root, undo.read_text())
        self.assertFalse(marker.exists())
        backup["apply_pending"](self.root)
        self.assertEqual(self.pin.read_text(), "4 changed\n")
        self.assertEqual(backup["unpack_snapshot"](undo.read_text())["pins"], "4 example\n")

    def test_interrupted_install_retries_original_snapshot(self):
        with patch.dict(backup["apply_pending"].__globals__,
                        install_snapshot=lambda *_: sys.exit(1)), self.assertRaises(SystemExit):
            backup["apply_pending"](self.root)
        self.pin.write_text("partial")
        with self.assertRaises(FileExistsError):
            backup["queue_restore"](self.root, self.pending.read_text())
        backup["apply_pending"](self.root)
        undo = self.root / "before-restore.json"
        self.assertEqual(backup["unpack_snapshot"](undo.read_text())["pins"], "4 changed\n")
        self.assertEqual(self.pin.read_text(), "4 example\n")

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
