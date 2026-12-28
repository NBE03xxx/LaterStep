"""Offline package ordering and recovery tests with temporary settings."""
from pathlib import Path
import runpy
import shutil
import subprocess
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
local_version = runpy.run_path(str(ROOT / "scripts/session-version.py"))["local_version"]
update = runpy.run_path(str(ROOT / "scripts/session-update.py"))


class UpdateTest(unittest.TestCase):
    def test_version_order(self):
        versions = ["0.1.0~local20261225000000",
                    local_version("0.1.0-beta.1", 0), local_version("0.1.0-beta.1", 1),
                    local_version("0.1.0-beta.2", 0), local_version("0.1.0-beta.10", 0),
                    local_version("0.1.0-rc.1", 0), local_version("0.1.0", 0),
                    "0.1.0", local_version("0.1.1-beta.1", 0),
                    local_version("0.2.0-rc.1", 0), local_version("0.2.0", 0), "0.2.0"]
        for old, new in zip(versions, versions[1:]):
            subprocess.run(["dpkg", "--compare-versions", old, "lt", new], check=True)
        with self.assertRaises(ValueError):
            local_version("0.1.0-nightly", 0)

    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        self.cfg = self.root / "laterstep"
        self.cfg.mkdir()
        self.dest = self.root / "previous"
        self.old = self.root / "old"
        self.new = self.root / "new"
        self.arch = update["run"]("dpkg", "--print-architecture")
        for directory, version in [(self.old, "1"), (self.new, "2")]:
            meta = directory / "DEBIAN"
            meta.mkdir(parents=True)
            (meta / "control").write_text(
                f"Package: laterstep-session\nVersion: {version}\nArchitecture: {self.arch}\n"
                "Description: fixture\nMaintainer: Test <test@example.org>\n")
            subprocess.run(["dpkg-deb", "--root-owner-group", "--build", ".", update["DEB"]], cwd=directory,
                           stdout=subprocess.DEVNULL, check=True)
            (directory / (update["DEB"] + ".sha256")).write_text(
                subprocess.check_output(["sha256sum", update["DEB"]], cwd=directory, text=True))

    def prepare(self):
        update["prepare"](self.cfg, self.old, self.new, self.dest, "1", self.arch)

    def restore(self, version="1"):
        update["restore"](self.cfg, self.dest, version, self.arch)

    def test_restore(self):
        pins = self.cfg / "pins"
        pins.write_text("4 example\n")
        self.prepare()
        with self.assertRaises(FileExistsError):
            self.prepare()
        pins.write_text("4 updated\n")
        with self.assertRaises(ValueError):
            self.restore("2")
        self.restore()
        self.assertEqual(pins.read_text(), "4 updated\n")
        with self.assertRaises(FileExistsError):
            self.restore()
        update["backup"]["apply_pending"](self.cfg)
        self.assertEqual(pins.read_text(), "4 example\n")
        self.assertIn("updated", (self.cfg / "before-restore.json").read_text())

    def test_corruption(self):
        self.prepare()
        (self.dest / "settings.json").write_text("invalid")
        with self.assertRaises(ValueError):
            self.restore()
        self.assertFalse((self.cfg / "restore.pending").exists())
        (self.new / update["DEB"]).write_bytes(b"bad")
        with self.assertRaisesRegex(ValueError, "Checksum"):
            self.prepare()

    def test_interrupted_backup(self):
        with patch.object(shutil, "copyfile", side_effect=OSError("no space")):
            with self.assertRaises(OSError):
                self.prepare()
        self.assertFalse(self.dest.exists())
        self.assertTrue((self.old / update["DEB"]).is_file())
