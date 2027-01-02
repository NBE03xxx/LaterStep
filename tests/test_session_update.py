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
    def test_package_target(self):
        check = update["check_target"]
        trial = "0.2.10~stable~local20261230123456+deb13"
        with patch("platform.freedesktop_os_release", return_value={"ID":"ubuntu", "VERSION_ID":"26.04"}) as info:
            check("0.2.10", "")
            check("0.3.0", "ubuntu-26.04")
            for version, target in [(trial, ""), ("0.3.0", ""), ("0.4.0", ""), ("0.5.0", ""), ("0.4.0", "debian-13"), ("0.3.0", "debian-13")]:
                with self.assertRaisesRegex(ValueError, "target"):
                    check(version, target)
            info.return_value = {"ID":"debian", "VERSION_ID":"13"}
            check(trial, "")
            check(trial, "debian-13")
            for version, target in [("0.2.10", ""), ("0.3.0", "ubuntu-26.04"), (trial, "ubuntu-26.04")]:
                with self.assertRaisesRegex(ValueError, "target"):
                    check(version, target)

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
        os_release = patch("platform.freedesktop_os_release", return_value={"ID":"ubuntu", "VERSION_ID":"26.04"})
        os_release.start()
        self.addCleanup(os_release.stop)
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

    def test_live_plan(self):
        plan = "Inst laterstep-session [1] (2 local-deb [amd64])\nConf laterstep-session (2 local-deb [amd64])"
        update["check_plan"](plan, "1", "2")
        for extra in ("Inst other", "Remv other", "Conf other", "Purg other"):
            with self.assertRaises(ValueError):
                update["check_plan"](plan + "\n" + extra, "1", "2")
        with self.assertRaises(ValueError):
            update["check_plan"](plan, "1", "3")

    def test_signed_stage(self):
        key = self.root / "key"
        subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-f", key], check=True)
        pub = key.with_suffix(".pub").read_text()
        (self.old / "laterstep-release.pub").write_text(pub)
        name = "laterstep-session_0.2.1_amd64.deb"
        package = self.old / name
        (self.old / "DEBIAN/control").write_text(
            "Package: laterstep-session\nVersion: 0.2.1\nArchitecture: amd64\n"
            "Description: fixture\nMaintainer: Test <test@example.org>\n")
        subprocess.run(["dpkg-deb", "--root-owner-group", "--build", ".", name], cwd=self.old, check=True)
        sums = self.old / "SHA256SUMS"
        sums.write_bytes(subprocess.check_output(["sha256sum", name], cwd=self.old))
        subprocess.run(["ssh-keygen", "-Y", "sign", "-f", key, "-n", "laterstep-release", sums], check=True)
        stage = update["stage"]
        with self.assertRaisesRegex(ValueError, "key"):
            stage(self.old, self.root / "wrong", "amd64")
        with patch.dict(stage.__globals__, RELEASE_KEY=" ".join(pub.split()[:2])):
            self.assertEqual(stage(self.old, self.root / "valid", "amd64"), "0.2.1")
            package.write_bytes(b"changed")
            with self.assertRaisesRegex(ValueError, "Checksum"):
                stage(self.old, self.root / "changed", "amd64")
            sums.write_text("changed")
            with self.assertRaises(subprocess.CalledProcessError):
                stage(self.old, self.root / "invalid", "amd64")

    def test_signed_migration_and_recovery(self):
        self.check_migration("0.2.10", "0.3.0")

    def test_signed_bridge_and_recovery(self):
        self.check_migration("0.3.4", "0.4.0")

    def test_signed_remote_login_bridge(self):
        self.check_migration("0.4.7", "0.5.0")

    def check_migration(self, previous, target):
        from argparse import Namespace
        from unittest.mock import Mock
        key = self.root / "testkey"
        subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-f", key], check=True)
        pub = key.with_suffix(".pub").read_text()
        for folder, version in [(self.old, previous), (self.new, target)]:
            (folder / "laterstep-release.pub").write_text(pub)
            name = f"laterstep-session_{version}_amd64.deb"
            meta = folder / "DEBIAN/control"
            meta.write_text(f"Package: laterstep-session\nVersion: {version}\nArchitecture: amd64\n"
                            "Description: fixture\nMaintainer: Test <test@example.org>\n")
            if not version.startswith("0.2."):
                meta.write_text(meta.read_text() + "X-LaterStep-Platform: ubuntu-26.04\n")
            subprocess.run(["dpkg-deb", "--root-owner-group", "--build", ".", name], cwd=folder, check=True)
            sums = folder / "SHA256SUMS"
            sums.write_bytes(subprocess.check_output(["sha256sum", name], cwd=folder))
            if version.startswith(("0.4.", "0.5.")):
                # Only the core is requested, even when the signed release lists the add-on.
                with sums.open("a") as f:
                    f.write("a"*64 + f"  laterstep-rdp_{version}_amd64.deb\n")
            subprocess.run(["ssh-keygen", "-Y", "sign", "-f", key, "-n", "laterstep-release", sums], check=True)
        live = update["live"]
        args = Namespace(old=self.old, new=self.new, check_only=False, confirm_migration=False)
        pins = self.cfg / "pins"
        pins.write_text("4 example\n")
        mod = update["updates"]
        plan = Mock(return_value=["unused"])
        with patch.dict(live.__globals__, RELEASE_KEY=" ".join(pub.split()[:2]), apt_plan=plan, addon_version=lambda: None), \
                patch.dict(mod, require_platform=Mock()):
            with self.assertRaisesRegex(ValueError, "confirm-migration"):
                live(self.cfg, args, previous, "amd64")
            plan.assert_not_called()
            args.check_only = True
            live(self.cfg, args, previous, "amd64")
            plan.assert_called_once()
            old, new = self.root/"signed-old", self.root/"signed-new"
            self.assertEqual(update["stage"](self.old, old, "amd64"), previous)
            self.assertEqual(update["stage"](self.new, new, "amd64"), target)
            with self.assertRaisesRegex(ValueError, "architecture"):
                update["stage"](self.new, self.root/"wrong-arch", "arm64")
        dest = self.root / f"LaterStep-rollback-before-{target}"
        update["prepare"](self.cfg, old, new, dest, previous, "amd64")
        self.assertEqual(pins.read_text(), "4 example\n")
        with patch.object(Path, "home", return_value=self.root), \
                patch.dict(mod["record"].__globals__, STATE=self.root/"state"):
            mod["record"](previous, target, dest)
            self.assertEqual(mod["history_entries"]()[0][1:], [previous, target, str(dest)])
            self.assertIn(dest, mod["rollback_folders"]())
        pins.write_text("4 updated\n")
        update["restore"](self.cfg, dest, previous, "amd64")
        update["backup"]["apply_pending"](self.cfg)
        self.assertEqual(pins.read_text(), "4 example\n")

    def test_live_update_order(self):
        from argparse import Namespace
        from unittest.mock import Mock
        live = update["live"]
        args = Namespace(old=self.old, new=self.new, check_only=False, confirm_migration=False)
        calls = []
        def stage(source, target, arch):
            shutil.copytree(source, target)
            return "1" if source == self.old else "2"

        def invoke(command, **kwargs):
            calls.append(command[0])
            return subprocess.CompletedProcess(command, 0)

        def run(*command):
            if command[0] == "/usr/bin/apt-get":
                return "Inst laterstep-session [1] (2 local)\nConf laterstep-session (2 local)"
            return ""

        notify = Mock()
        def save(root, old, new, dest, installed, arch):
            dest.mkdir()
            (dest / "settings.json").write_text(update["backup"]["snapshot"](root))
            if change:
                (root / "pins").write_text("updated")

        checks = dict(update["updates"], record=Mock(), newer=Mock(return_value=True),
                      require_platform=Mock(), migration=Mock(return_value=False))
        with patch.dict(live.__globals__, stage=stage, prepare=save, run=run, expose_package=Mock(),
                        updates=checks, installed_version=lambda: "2", notify=notify), \
                patch.object(Path, "home", return_value=self.root), patch.object(subprocess, "run") as process:
            change = True
            with self.assertRaisesRegex(ValueError, "Settings changed"):
                live(self.cfg, args, "1", self.arch)
            process.assert_not_called()
            change = False
            args.check_only = True
            live(self.cfg, args, "1", self.arch)
            process.assert_not_called()
            args.check_only = False
            process.side_effect = subprocess.CalledProcessError(1, "apt")
            with self.assertRaises(subprocess.CalledProcessError):
                live(self.cfg, args, "1", self.arch)
            notify.assert_not_called()
            process.side_effect = invoke
            live(self.cfg, args, "1", self.arch)
            self.assertEqual(calls, ["/usr/bin/sudo", "/usr/bin/laterstep-check"])
            notify.assert_called_once_with("2")

    def test_notification_fallback(self):
        with patch.object(subprocess, "run", side_effect=FileNotFoundError), \
                patch("builtins.print") as printed:
            update["notify"]("0.2.2")
        self.assertIn("0.2.2", printed.call_args_list[0].args[0])
        self.assertIn("unavailable", printed.call_args_list[-1].args[0])

    def test_pending_restore_blocks_upgrade(self):
        for name in ("restore.pending", "restore.in-progress"):
            flag = self.cfg / name
            flag.touch()
            with self.assertRaisesRegex(ValueError, "pending restore"):
                update["check_root"](self.cfg)
            flag.unlink()
