"""Exercise the real media decision path against a private in-memory object tree."""
import base64
import unittest
from unittest.mock import patch
from src.media import BLOCK, DRIVE, FS, Media, media_kind, removal, volumes


def partition(name):
    return {BLOCK: {"Drive": "/drive", "HintSystem": False, "IdUUID": name},
            FS: {"MountPoints": [b"/media/" + name.encode() + b"\0"]}}


class MediaTest(unittest.TestCase):
    def setUp(self):
        self.drive = {"MediaAvailable": True, "ConnectionBus": "usb", "CanPowerOff": True,
                      "RotationRate": 0, "Removable": False}
        self.objects = {"/drive": {DRIVE: self.drive}, "/a": partition("a"), "/b": partition("b")}
        m = self.media = Media.__new__(Media)
        m.session = m.bus = self
        m.busy = set()
        m.entries = {1: ("/a", "/drive", "a", "/media/a", "a", "drive-harddisk-solidstate")}
        m.snapshot = lambda success, error: success(self.objects)
        m.changed = lambda: None
        self.messages = []
        m.emit = lambda *args: self.messages.append(args)
        self.calls = []
        self.fail_method = None

    def call_async(self, dest, path, interface, method, signature, args, success, error, **kwargs):
        self.calls.append((path, method, args))
        if method == self.fail_method:
            return error(Exception("DeviceBusy"))
        if method == "Unmount":
            self.assertEqual(args, ({},))
            self.objects[path][FS]["MountPoints"] = []
        if method == "Mount":
            self.objects[path][FS]["MountPoints"] = [b"/media/a\0"]
            return error(Exception("AlreadyMounted"))
        success()

    def test_filter(self):
        self.assertEqual(len(list(volumes(self.objects))), 2)
        self.assertEqual(media_kind(self.drive), "drive-harddisk-solidstate")
        for bus in ("", "ata", "virtio"):
            self.drive["ConnectionBus"] = bus
            self.assertFalse(list(volumes(self.objects)))
        self.drive["ConnectionBus"] = "usb"
        self.objects["/a"][BLOCK]["HintSystem"] = True
        self.objects["/b"][FS]["MountPoints"] = [b"/boot/efi\0"]
        self.assertFalse(list(volumes(self.objects)))
        self.assertIsNone(removal(self.objects, "/drive"))

    def test_all_volumes_before_safe(self):
        self.media.request(1, "remove", "-")
        self.assertEqual([(p, m) for p, m, _ in self.calls],
                         [("/a", "Unmount"), ("/b", "Unmount"), ("/drive", "PowerOff")])
        self.assertEqual(self.messages, [("media-result", "safe")])

    def test_busy_and_failed_poweroff(self):
        for method in ("Unmount", "PowerOff"):
            self.fail_method = method
            self.media.request(1, "remove", "-")
            self.assertEqual(self.calls[-1][1], method)
            self.assertEqual(self.messages[-1], ("media-result", "busy"))
            self.assertFalse(self.media.busy)
            self.assertIn(1, self.media.entries)

    def test_shared_power_and_unsupported(self):
        self.drive["SiblingId"] = "shared"
        self.objects["/other"] = {DRIVE: self.drive.copy()}
        self.assertIsNone(removal(self.objects, "/drive"))
        self.drive["CanPowerOff"] = False
        self.media.request(1, "remove", "-")
        self.assertFalse(self.calls)
        self.assertEqual(self.messages[-1][1], "unsupported")
        self.drive.update(Ejectable=True, Optical=True)
        self.assertEqual(removal(self.objects, "/drive")[0], "Eject")

    def test_recycled_device(self):
        self.objects["/a"][BLOCK]["IdUUID"] = "another"
        self.media.request(1, "remove", "-")
        self.assertFalse(self.calls)
        self.media.removed("/drive", [DRIVE])
        self.assertFalse(self.media.entries)

    def test_automounter_wins(self):
        self.objects["/a"][FS]["MountPoints"] = []
        with patch("src.media.Gio.AppInfo.launch_default_for_uri_async") as launch:
            self.media.request(1, "open", "-")
            self.assertEqual(launch.call_args.args[0], "file:///media/a")
            self.assertEqual(len(self.calls), 1)

    def test_copy_only_mounted_local_writable(self):
        data = base64.b64encode(b"file:///tmp/test%20file\r\n")
        self.media.request(1, "copy", data)
        self.assertEqual(self.calls[-1][1:], ("CopyURIs", (["file:///tmp/test%20file"], "file:///media/a", {})))
        self.assertEqual(self.messages[-1][1], "handed")
        self.media.request(1, "copy", base64.b64encode(b"https://example.org"))
        self.objects["/a"][BLOCK]["ReadOnly"] = True
        self.media.request(1, "copy", data)
        self.objects["/a"][BLOCK]["ReadOnly"] = False
        self.objects["/a"][FS]["MountPoints"] = []
        self.media.request(1, "copy", data)
        self.assertEqual(len(self.calls), 1)


class UnknownTest(unittest.TestCase):
    def setUp(self):
        self.block = {"Drive": "/drive", "HintSystem": False, "Size": 32000000000,
                      "Device": b"/dev/fake\0", "DeviceNumber": 8}
        self.drive = {"ConnectionBus": "usb", "Model": "Trial", "MediaAvailable": True,
                      "CanPowerOff": True}
        self.objects = {"/drive": {DRIVE: self.drive}, "/disk": {BLOCK: self.block}}
        self.events = []
        m = self.media = Media.__new__(Media)
        m.counter = m.generation = 0
        m.entries = {}
        m.busy = set()
        m.changed = lambda: None
        m.emit = lambda *args: self.events.append(args)
        m.snapshot = lambda reply, fail: reply(self.objects)
        m.refresh()

    def test_blank_and_reprobe(self):
        self.assertTrue(self.events[-1][-1].startswith("unknown:32"))
        self.assertEqual(self.events[-1][2], "Trial")
        self.media.request(1, "open", "-")
        self.media.request(1, "copy", "-")
        self.assertEqual(self.events[-2:], [("media-result", "failed")] * 2)
        self.objects["/disk"][FS] = {"MountPoints": []}
        self.media.request(1, "remove", "-")
        self.assertEqual(self.events[-1], ("media-result", "failed"))
        self.media.refresh()
        self.assertEqual(self.events[-1][1::3], (2, 0))
        self.media.removed("/disk", [BLOCK])
        del self.objects["/disk"][FS]
        self.media.refresh()
        self.assertEqual(list(self.media.entries), [3])

    def test_partitions_and_encryption(self):
        from src.media import UD
        self.objects["/part"] = {BLOCK: dict(self.block, IdUsage="crypto"), UD+".Partition": {}}
        self.media.refresh()
        self.assertTrue(self.events[-1][-1].startswith("encrypted:"))
        self.assertEqual(list(self.media.entries), [1])
        self.assertIsNone(removal(self.objects, "/drive"))
        self.objects["/other"] = {BLOCK: self.block.copy(), UD+".Partition": {}, FS: {}}
        self.assertEqual([v[0] for v in volumes(self.objects)], ["/other"])

    def test_protected_devices(self):
        for k, v in (("HintIgnore", True), ("HintSystem", True), ("IdUsage", "raid"),
                     ("CryptoBackingDevice", "/encrypted")):
            with patch.dict(self.block, {k: v}):
                self.assertFalse(list(volumes(self.objects)))
        for k, v in (("MediaAvailable", False), ("ConnectionBus", "ata")):
            with patch.dict(self.drive, {k: v}):
                self.assertFalse(list(volumes(self.objects)))
        self.objects["/hidden"] = {BLOCK: dict(self.block, HintIgnore=True)}
        self.assertFalse(list(volumes(self.objects)))

    def test_disks_selection(self):
        import stat
        from types import SimpleNamespace
        with patch("src.media.os.stat", return_value=SimpleNamespace(st_mode=stat.S_IFBLK, st_rdev=8)), \
                patch("src.media.os.access", return_value=False) as access, \
                patch("src.media.Gio.Subprocess.new") as launch:
            self.media.request(1, "disks", "-")
            self.assertEqual(self.events[-1], ("media-result", "missing-disks"))
            access.return_value = True
            self.block["DeviceNumber"] = 9
            self.media.request(1, "disks", "-")
            launch.assert_not_called()
            self.block["DeviceNumber"] = 8
            self.media.request(1, "disks", "-")
            self.assertEqual(launch.call_args.args[0], ["/usr/bin/gnome-disks", "--block-device=/dev/fake"])
            self.assertFalse(self.media.busy)
