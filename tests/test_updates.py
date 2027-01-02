"""Release lookup, private state and the authenticated package handoff."""
import io
import json
from pathlib import Path
import runpy
import tempfile
import unittest
from unittest.mock import Mock, patch

ROOT = Path(__file__).resolve().parents[1]


class UpdateChecks(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.base = Path(work.name)
        self.cli = runpy.run_path(str(ROOT / "scripts/session-update.py"))
        self.check = self.cli["updates"]["check"]
        self.env = self.check.__globals__
        self.env["require_platform"] = Mock()
        self.env.update(STATE=self.base / "state", OFF=self.base / "off")

    def test_stable(self):
        newer = self.env["newer"]
        self.assertTrue(newer("0.2.10", "0.2.9"))
        for bad in ("0.2.2", "0.2.3", "0.2.4-rc.1", "0.4.1", "0.3.01", "0.2.04", "../0.2.4"):
            self.assertFalse(newer(bad, "0.2.3"))
        self.assertFalse(newer("0.2.4", "0.2.3~stable~local"))
        data = dict(tag_name="v0.2.4", draft=False, prerelease=False)
        self.env["fetch"] = lambda *_: json.dumps(data)
        self.assertEqual(self.env["latest"](), "0.2.4")
        for flags in ({"draft": True}, {"prerelease": True}, {"tag_name": "v0.2.4-beta"}):
            with patch.dict(data, flags), self.assertRaises(ValueError):
                self.env["latest"]()

    def test_transition(self):
        newer = self.env["newer"]
        self.assertTrue(newer("0.3.0", "0.2.10"))
        self.assertTrue(newer("0.3.10", "0.3.9"))
        self.assertFalse(newer("0.2.99", "0.3.0"))
        self.env["latest"] = Mock(return_value="0.3.0")
        self.assertEqual(self.check("0.2.10", True), "0.3.0")
        self.assertEqual(self.check("0.2.10", True), "")
        self.env["require_platform"].side_effect = self.env["UnsupportedUpdate"]("OS")
        with self.assertRaises(self.env["UnsupportedUpdate"]):
            self.check("0.2.10")
        self.assertEqual(self.env["latest"].call_count, 2)
        mod = self.cli["updates"]
        with patch.dict(mod, require_platform=Mock(), latest=Mock(), download=Mock()):
            with self.assertRaisesRegex(ValueError, "confirm-migration"):
                self.cli["online"](self.base, "0.2.10", "amd64", "0.3.0")
            mod["latest"].assert_not_called()
            mod["download"].assert_not_called()

    def test_bridge(self):
        newer = self.env["newer"]
        self.assertTrue(newer("0.4.10", "0.4.9"))
        self.assertTrue(newer("0.3.4", "0.3.3"))
        self.assertTrue(self.env["migration"]("0.4.7", "0.5.0"))
        self.assertTrue(newer("0.5.10", "0.5.9"))
        for bad in ("0.6.0", "0.5.0-rc.1", "0.5.01"):
            self.assertFalse(newer(bad, "0.4.7"))
        for bad in ("0.5.0", "0.4.01", "0.4.0-rc.1", "0.4.0~dev1", "0.4.0000000000"):
            self.assertFalse(newer(bad, "0.3.4"))
        self.assertFalse(self.env["migration"]("0.4.0", "0.4.1"))
        self.env["fetch"] = Mock(return_value=json.dumps(
            dict(tag_name="v0.4.0", draft=False, prerelease=False)))
        self.assertEqual(self.check("0.3.4", True), "0.4.0")
        self.assertEqual(self.check("0.3.4", True), "")
        self.assertEqual(self.check("0.3.4"), "0.4.0")
        with self.assertRaises(self.env["UnsupportedUpdate"]):
            self.check("0.2.10")
        with patch.dict(self.cli["updates"], require_platform=Mock(), latest=Mock(), download=Mock()) as mod:
            with self.assertRaisesRegex(ValueError, "0.4.*confirm-migration"):
                self.cli["online"](self.base, "0.3.4", "amd64", "0.4.0")
            mod["latest"].assert_not_called()
            mod["download"].assert_not_called()

    def test_next_series(self):
        self.env["fetch"] = Mock(return_value=json.dumps(
            dict(tag_name="v0.5.0", draft=False, prerelease=False)))
        for installed in ("0.2.10", "0.3.4"):
            with self.assertRaises(self.env["UnsupportedUpdate"]):
                self.check(installed)
        self.assertEqual(self.check("0.4.7", True), "0.5.0")
        self.assertEqual(self.check("0.4.7", True), "")
        self.assertEqual(self.check("0.5.0", True), "")

    def test_platform(self):
        require = self.cli["updates"]["require_platform"]
        with patch("platform.freedesktop_os_release", return_value={"ID":"ubuntu", "VERSION_ID":"26.04"}) as os_info:
            require("amd64")
            with self.assertRaises(ValueError):
                require("arm64")
            for system, version in [("debian", "13"), ("ubuntu", "24.04")]:
                os_info.return_value = {"ID": system, "VERSION_ID": version}
                with self.assertRaises(ValueError):
                    require("amd64")

    def test_once_private_and_opt_out(self):
        request = self.env["latest"] = Mock(return_value="0.2.4")
        self.env["OFF"].touch()
        self.assertEqual(self.check("0.2.3", True), "")
        request.assert_not_called()
        self.assertEqual(self.check("0.2.3"), "0.2.4")
        self.env["OFF"].unlink()
        self.assertEqual(self.check("0.2.3", True), "0.2.4")
        self.assertEqual(self.check("0.2.3", True), "")
        self.assertEqual(self.check("0.2.4", True), "")
        request.return_value = "0.2.5"
        self.assertEqual(self.check("0.2.3", True), "0.2.5")
        request.side_effect = OSError("offline")
        with self.assertRaises(OSError):
            self.check("0.2.3")
        self.assertEqual(self.env["read_state"]("latest")["version"], "0.2.5")
        for _ in range(22):
            self.env["record"]("0.2.3", "0.2.4", self.base)
        self.assertEqual(len(self.env["read_state"]("history")["entries"]), 20)
        for name in ("latest", "history"):
            self.assertEqual((self.env["STATE"]/name).stat().st_mode & 0o777, 0o600)

    def test_same_version_history(self):
        for action in ("rdp-add", "rdp-remove"):
            self.env["record"]("0.4.5", "0.4.5", self.base, rdp_change=action)
        snapshot = self.env["history_entries"]()
        self.assertEqual([row[4] for row in snapshot], ["rdp-remove", "rdp-add"])
        self.env["forget_updates"](snapshot, 0)
        self.assertEqual(self.env["history_entries"](), snapshot[1:])
        with self.assertRaises(ValueError):
            self.env["record"]("0.4.5", "0.4.6", self.base, rdp_change="rdp-remove")

    def test_history_snapshot(self):
        self.env["record"]("0.2.4", "0.2.5", self.base)
        snapshot = self.env["history_entries"]()
        self.env["record"]("0.2.5", "0.2.6", self.base)
        with self.assertRaises(ValueError):
            self.env["forget_updates"](snapshot, None)
        self.env["forget_updates"](self.env["history_entries"](), 0)
        self.assertEqual(self.env["history_entries"](), snapshot)
        self.env["forget_updates"](snapshot, None)
        self.assertEqual(self.env["history_entries"](), [])
        self.assertTrue(self.base.is_dir())

    def test_backup_discovery_and_changes(self):
        path = self.base / "LaterStep-rollback-before-0.2.5-tmp12345678"
        path.mkdir(mode=0o700)
        for name in self.env["ROLLBACK_FILES"]:
            (path / name).write_text("fixture")
        folders = self.env["rollback_folders"]
        with patch.dict("os.environ", HOME=str(self.base)):
            (self.base / "LaterStep-rollback-before-0.2.6").symlink_to(path)
            self.assertEqual(list(folders()), [path])
            expected = folders()[path]
            other = path / "other"
            other.touch()
            self.assertFalse(folders())
            other.unlink()
            settings = path / "settings.json"
            settings.write_text("changed")
            with self.assertRaises(ValueError):
                self.env["trash_rollback"](path, expected)
            settings.unlink()
            settings.symlink_to(path / "laterstep-session.deb")
            self.assertFalse(folders())

    def test_transfer(self):
        files = []
        self.env["fetch"] = lambda url, limit: files.append(url) or b"file"
        folder = self.base / "new"
        self.env["download"]("0.2.4", folder)
        self.assertEqual(len(files), 4)
        self.assertTrue(all(url.startswith(self.env["RELEASES"]+"download/v0.2.4/") for url in files))
        data = self.cli["payload"](folder, "0.2.4")
        target = self.base / "received"
        self.cli["receive"](io.BytesIO(data), target, "0.2.4")
        self.assertEqual(self.cli["payload"](target, "0.2.4"), data)
        for i, bad in enumerate((b"", data[:-1], data+b"x", b"\xff"*4)):
            with self.assertRaises(ValueError):
                self.cli["receive"](io.BytesIO(bad), self.base/str(i), "0.2.4")
        with self.assertRaises(ValueError):
            self.cli["receive"](io.BytesIO(data), self.base/"bad", "../../test")

    def test_apt_permissions(self):
        work = self.base/"work"
        work.mkdir(mode=0o700)
        old, new = work/"old", work/"new"
        old.mkdir(mode=0o700)
        new.mkdir(mode=0o700)
        deb = new/self.cli["DEB"]
        deb.touch(mode=0o600)
        self.cli["expose_package"](new)
        self.assertEqual([f.stat().st_mode & 0o777 for f in (old, work, new, deb)],
                         [0o700, 0o711, 0o711, 0o644])

    def test_version_change_stops_before_download(self):
        mod = self.cli["updates"]
        with patch.dict(mod, require_platform=Mock(), latest=lambda: "0.2.5", download=Mock()) as env:
            with self.assertRaises(ValueError):
                self.cli["online"](self.base, "0.2.3", "amd64", "0.2.4")
            env["download"].assert_not_called()
