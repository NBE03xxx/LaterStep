"""Signed optional package boundaries. No installation, network or production key."""
import io
from pathlib import Path
import runpy
import subprocess as sp
import tempfile
import unittest
from unittest.mock import patch

cli = runpy.run_path(str(Path(__file__).resolve().parents[1]/"scripts/session-update.py"))


class BundleTests(unittest.TestCase):
    def test_signed_pair(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            key = folder/"test"
            sp.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-f", key], check=True)
            pub = key.with_suffix(".pub").read_text()
            (folder/"laterstep-release.pub").write_text(pub)
            control = folder/"data/DEBIAN"
            control.mkdir(parents=True)
            version = "0.4.0"
            core, addon = cli["release_names"](version, True)[-2:]
            header = ("Version: 0.4.0\nArchitecture: amd64\nX-LaterStep-Platform: ubuntu-26.04\n"
                      "Description: test\nMaintainer: Test <test@example.org>\n")

            def build(package, fields, name):
                (control/"control").write_text(f"Package: {package}\n" + fields)
                sp.run(["dpkg-deb","--build","--root-owner-group","data",name], cwd=folder, check=True)

            build("laterstep-session", header+"Provides: laterstep-rdp-abi-1\n", core)
            valid = header+"Depends: laterstep-rdp-abi-1, python3\n"
            stage = cli["stage"]
            with patch("platform.freedesktop_os_release", return_value={"ID":"ubuntu","VERSION_ID":"26.04"}), \
                    patch.dict(stage.__globals__, RELEASE_KEY=" ".join(pub.split()[:2])):
                for n, problem in enumerate(["ok","duplicate","missing","changed","wrong-abi","wrong-os",
                                              "wrong-name","wrong-arch","wrong-version","hook"]):
                    fields = {"wrong-abi":valid.replace("abi-1","abi-2"),
                              "wrong-os":valid.replace("ubuntu-26.04","debian-13"),
                              "wrong-arch":valid.replace("amd64","arm64"),
                              "wrong-version":valid.replace("0.4.0","0.4.1")}.get(problem, valid)
                    if problem == "hook":
                        (control/"postinst").write_text("#!/bin/sh\nexit 0\n")
                        (control/"postinst").chmod(0o755)
                    build("other" if problem=="wrong-name" else "laterstep-rdp", fields, addon)
                    sums = folder/"SHA256SUMS"
                    files = [core,addon] + ([addon] if problem=="duplicate" else [])
                    sums.write_bytes(sp.check_output(["sha256sum",*files],cwd=folder))
                    (folder/"SHA256SUMS.sig").unlink(missing_ok=True)
                    sp.run(["ssh-keygen","-Y","sign","-f",key,"-n","laterstep-release",sums],check=True)
                    if problem=="changed":
                        (folder/addon).write_bytes(b"changed")
                    if problem=="missing":
                        (folder/addon).unlink()
                    if not n:
                        data = cli["payload"](folder,version,True)
                        cli["receive"](io.BytesIO(data),folder/"copy",version,True)
                        self.assertEqual(stage(folder/"copy",folder/"ok","amd64",True),version)
                        with self.assertRaises(ValueError):
                            cli["receive"](io.BytesIO(data[:-1]),folder/"short",version,True)
                        with self.assertRaises(ValueError):
                            cli["receive"](io.BytesIO(data+b"!"),folder/"extra",version,True)
                    else:
                        with self.subTest(problem=problem), self.assertRaises(ValueError):
                            stage(folder,folder/str(n),"amd64",True)

    def test_plan(self):
        check = cli["check_bundle_plan"]
        changes = {"laterstep-session":("0.4.0","0.3.4"), "laterstep-rdp":("0.4.0",None)}
        plan = "Remv laterstep-rdp [0.4.0]\nInst laterstep-session [0.4.0] (0.3.4 local)\nConf laterstep-session (0.3.4 local)"
        check(plan, changes)
        for bad in (plan+"\nRemv other",plan+"\nInst lib (1 local)",plan.split("\n",1)[1],plan+"\n"+plan):
            with self.assertRaises(ValueError):
                check(bad,changes)

    def test_active_session(self):
        with patch.object(sp,"run",return_value=sp.CompletedProcess([],0)):
            with self.assertRaises(ValueError):
                cli["offline"]()

    def test_backup_inventory(self):
        updates = cli["updates"]
        with tempfile.TemporaryDirectory() as tmp, patch.object(Path, "home", return_value=Path(tmp)):
            dest = Path(tmp)/"LaterStep-rollback-before-0.3.4-tmpa1234567"
            dest.mkdir(mode=0o700)
            for name in updates["ROLLBACK_FILES"]:
                (dest/name).touch()
            self.assertIn(dest, updates["rollback_folders"]())
            for name in cli["release_names"]("0.4.0", False):
                (dest/name).touch()
            self.assertIn(dest, updates["rollback_folders"]())
            (dest/"laterstep-rdp_0.4.0_amd64.deb").touch()
            identity = updates["rollback_folders"]()[dest]
            (dest/"laterstep-rdp_0.4.1_amd64.deb").touch()
            self.assertNotIn(dest, updates["rollback_folders"]())
            with self.assertRaises(ValueError):
                updates["trash_rollback"](dest, identity)

    def test_cancel_and_apt_error_keep_backup(self):
        from types import SimpleNamespace
        from unittest.mock import Mock
        bundle = cli["bundle"]
        for failure in (1, 100):
            with self.subTest(status=failure), tempfile.TemporaryDirectory() as tmp:
                home = Path(tmp)
                for name in cli["release_names"]("0.4.0", True):
                    (home/name).touch()

                def stage(source, dest, arch, want):
                    dest.mkdir()
                    for suffix in ("", ".sha256"):
                        (dest/(cli["DEB"]+suffix)).touch()
                    return "0.4.0"

                record = Mock()
                args = SimpleNamespace(old=home, new=home, with_rdp=False, confirm=True, rollback=False)
                with patch.dict(bundle.__globals__, offline=Mock(), addon_version=lambda: "0.4.0",
                                stage=stage, bundle_plan=Mock(), inspect=lambda *_: "0.4.0",
                                check_root=Mock(), payload=Mock(return_value=b""),
                                updates=dict(cli["updates"], require_platform=Mock(), record=record),
                                backup=dict(cli["backup"], snapshot=lambda _: "{}")), \
                        patch.object(Path, "home", return_value=home), \
                        patch.object(sp, "run", side_effect=sp.CalledProcessError(failure, "sudo")), \
                        self.assertRaises(sp.CalledProcessError):
                    bundle(home, args, "0.4.0", "amd64")
                record.assert_not_called()
                dest, = home.glob("LaterStep-rollback-before-*")
                self.assertEqual((dest/"settings.json").read_text().strip(), "{}")
                self.assertTrue((dest/"laterstep-rdp_0.4.0_amd64.deb").is_file())
