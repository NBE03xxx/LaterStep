"""Signed optional package boundaries. No installation, network or production key."""
import io
import os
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
            with self.assertRaises(ValueError):
                updates["bundle_backup"](dest)
            for name in cli["release_names"]("0.4.0", False):
                (dest/name).touch()
            self.assertIn(dest, updates["rollback_folders"]())
            (dest/"laterstep-rdp_0.4.0_amd64.deb").touch()
            identity = updates["rollback_folders"]()[dest]
            self.assertEqual(updates["bundle_backup"](dest), ("0.4.0", True))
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

    def test_managed_transitions(self):
        transition = cli["managed_transition"]
        old, new = "0.4.3", "0.4.4"
        for args in ((old, old, False, True, False), (old, old, True, False, False),
                     (old, new, True, True, False), (new, old, True, True, True)):
            transition(*args)
        for args in ((old, old, True, True, False), (old, new, False, True, False),
                     (old, new, True, False, False), (new, old, True, True, False),
                     (new, "0.3.4", True, True, True), (old, "0.4.5-rc", True, True, False)):
            with self.subTest(args=args), self.assertRaises(ValueError):
                transition(*args)

    def test_managed_sources(self):
        from contextlib import nullcontext
        from types import SimpleNamespace
        from unittest.mock import Mock
        manage = cli["manage"]
        old, new = "0.4.3", "0.4.4"
        args = SimpleNamespace(current=old, had=False, version=old, with_rdp=True, saved=None)
        bundle, fetch = Mock(), Mock()
        updates = dict(cli["updates"], latest=lambda: new, require_platform=Mock(), download=fetch)
        with patch.dict(manage.__globals__, package_lock=nullcontext, updates=updates,
                        addon_version=lambda: args.current if args.had else None, bundle=bundle):
            manage(None, args, old, "amd64")
            self.assertEqual(fetch.call_count, 1)
            self.assertTrue(fetch.call_args.args[2])
            self.assertEqual(bundle.call_args.args[1].old, bundle.call_args.args[1].new)
            fetch.reset_mock()
            args.had, args.version = True, new
            manage(None, args, old, "amd64")
            self.assertEqual([(c.args[0], c.args[2]) for c in fetch.call_args_list],
                             [(old, True), (new, True)])
            fetch.reset_mock()
            for current, target in ((new, old), (old, "0.4.5")):
                args.current, args.version = current, target
                with self.assertRaises(ValueError):
                    manage(None, args, current, "amd64")
            with self.assertRaises(ValueError):
                manage(None, args, new, "amd64")
            fetch.assert_not_called()

    def test_package_lock(self):
        import fcntl
        with tempfile.TemporaryDirectory() as tmp:
            original = os.open
            with patch.object(os, "open", side_effect=lambda _, flags: original(tmp, flags)), \
                    patch.object(sp, "run", return_value=sp.CompletedProcess([], 1)) as runner:
                fd = original(tmp, os.O_RDONLY)
                try:
                    fcntl.flock(fd, fcntl.LOCK_SH)
                    with self.assertRaises(BlockingIOError), cli["package_lock"]():
                        self.fail("should not change packages while sharing")
                    fcntl.flock(fd, fcntl.LOCK_UN)
                    with cli["package_lock"](), self.assertRaises(BlockingIOError):
                        fcntl.flock(fd, fcntl.LOCK_SH | fcntl.LOCK_NB)
                    runner.return_value = sp.CompletedProcess([], 0)
                    with self.assertRaises(ValueError), cli["package_lock"]():
                        self.fail("should not proceed while a helper is still running")
                finally:
                    os.close(fd)

    def test_download_addon_is_opt_in(self):
        download = cli["updates"]["download"]
        with tempfile.TemporaryDirectory() as tmp, patch.dict(download.__globals__, fetch=lambda *_: b""):
            for paired in (False, True):
                folder = Path(tmp)/str(paired)
                download("0.4.4", folder, paired)
                self.assertEqual(sorted(p.name for p in folder.iterdir()),
                                 sorted(cli["release_names"]("0.4.4", paired)))

    @unittest.skipUnless(os.getenv("LATERSTEP_TEST_PACKAGE_GUI") == "1",
                         "requires a private GTK display")
    def test_package_gui(self):
        import sys
        import time
        from unittest.mock import Mock
        src = Path(__file__).resolve().parents[1]/"src"
        with tempfile.TemporaryDirectory() as tmp, patch.dict(os.environ, HOME=tmp,
                XDG_STATE_HOME=tmp, XDG_CONFIG_HOME=tmp, LATERSTEP_PACKAGE_PREVIEW="1",
                LATERSTEP_UPDATE_DRY_RUN="1"), patch.object(sys, "argv", [tmp]*18):
            ui = dict(sys=sys, tr=lambda text: text)
            for path in ("settings_window", "updates", "update_page", "remote_page"):
                exec((src/(path+".py")).read_text(), ui)
            widgets = (src/"preferences.py").read_text()
            exec(widgets[widgets.index("def box("):widgets.index("DEFAULT_LAYOUT =")], ui)
            about = ui["UpdatePage"](ui["box"](True))
            panel = ui["RemotePackages"](about, ui["box"](True), ui["box"](True))
            about.packages = panel
            dest = Path(tmp)/"LaterStep-rollback-before-0.4.5"
            dest.mkdir(mode=0o700)
            for name in (*ui["ROLLBACK_FILES"], *cli["release_names"]("0.4.4", True)):
                (dest/name).touch()
            about.refresh()
            legacy = ["today", "0.4.4", "0.4.4", str(dest)]
            self.assertTrue(about.history_title(legacy).startswith("リモートアクセスを削除"))
            self.assertTrue(about.history_title([*legacy, "rdp-add"]).startswith("リモートアクセスを追加"))
            self.assertTrue(about.history_title([*legacy, "rdp-remove"]).startswith("リモートアクセスを削除"))
            with patch.dict(ui, bundle_backup=Mock(side_effect=AssertionError)):
                self.assertTrue(about.history_title(legacy[:3] + ["/unknown"]).startswith("パッケージの変更"))
            panel.state(True, False)
            self.assertTrue(panel.add.get_visible() and panel.add.is_sensitive())
            panel.add.emit("clicked")
            panel.back.emit("clicked")
            self.assertFalse(about.paired)
            panel.add.emit("clicked")
            panel.state(False, True)
            self.assertIsNone(panel.change)
            self.assertFalse(panel.accept.is_sensitive() or about.install.is_sensitive())
            panel.state(True, False)
            panel.add.emit("clicked")
            panel.accept.emit("clicked")
            self.assertTrue(about.paired)
            panel.lookup.emit("clicked")
            deadline = time.monotonic() + 3
            while about.busy and time.monotonic() < deadline:
                ui["GLib"].MainContext.default().iteration(False)
            self.assertEqual(about.target, "0.4.5")
            about.install.emit("clicked")
            self.assertIn("リモートアクセス", about.prompt.get_text())
            about.confirm(False)
            self.assertTrue(panel.sharing.get_visible())
            panel.upgrade.emit("clicked")
            self.assertFalse(panel.sharing.get_visible())
            panel.accept.emit("clicked")
            self.assertEqual(about.installed, "0.4.5")
            self.assertTrue(about.restore.get_visible())
            about.restore.emit("clicked")
            self.assertEqual(about.selected_recovery, ("0.4.4", True, dest))
            about.accept_update.emit("clicked")
            self.assertEqual(about.installed, "0.4.4")
            panel.remove.emit("clicked")
            panel.accept.emit("clicked")
            self.assertFalse(about.paired)
            self.assertTrue(panel.add.get_visible())
            about.preview = False
            about.work = Mock()
            about.start(True, ("0.4.4", True, None))
            self.assertIsNotNone(about.waiting)
            about.authorized(False)
            about.work.assert_not_called()
            self.assertFalse(about.busy)

            panel.demo = False
            about.installing = True
            os.environ["LATERSTEP_RUNNING_VERSION"] = "0.4.4"
            with patch.object(sp, "check_output", return_value="installed 0.4.5"), \
                    patch.dict(ui, addon_version=lambda: "0.4.5", require_platform=Mock()):
                about.finish(0)
            for labels in ((about.versions, about.info, about.message), (panel.hint, panel.message)):
                text = "".join(widget.get_text() for widget in labels)
                self.assertEqual(text.count("再ログイン"), 1)
                self.assertNotIn("Ubuntu", text)
                self.assertIn("0.4.5", text)
            self.assertFalse(panel.remove.is_sensitive())
