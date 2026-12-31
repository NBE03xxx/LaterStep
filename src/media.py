"""Removable volumes in the existing GLib session bridge. No automount or polling."""
from collections import Counter
import os
import unicodedata
import dbus
from gi.repository import Gio, GLib

UD = "org.freedesktop.UDisks2"
ROOT = "/org/freedesktop/UDisks2"
DRIVE, BLOCK, FS = (UD + "." + key for key in ("Drive", "Block", "Filesystem"))
MANAGER = "org.freedesktop.DBus.ObjectManager"


def mount_path(fs):
    mounts = fs.get("MountPoints", [])
    return os.fsdecode(bytes(mounts[0]).rstrip(b"\0")) if mounts else ""


def media_kind(drive):
    if not drive.get("MediaAvailable"):
        return None
    medium = drive.get("Media", "")
    if drive.get("Optical") or medium.startswith("optical"):
        return "drive-optical"
    if medium.startswith("flash_sd") or drive.get("ConnectionBus") == "sdio":
        return "media-flash"
    if drive.get("ConnectionBus") != "usb":
        return None
    if drive.get("RotationRate", -1) > 0:
        return "drive-harddisk-usb"
    if drive.get("MediaRemovable") or medium.startswith("flash"):
        return "drive-removable-media-usb"
    return "drive-harddisk-solidstate" if drive.get("RotationRate") == 0 else "drive-harddisk-usb"


def system_mount(fs):
    # Even a USB disk can be the boot volume or host system data.
    for raw in fs.get("MountPoints", []):
        path = os.fsdecode(bytes(raw).rstrip(b"\0"))
        if path.strip("/").split("/", 1)[0] in {
                "", "boot", "home", "usr", "var", "etc", "root", "opt", "srv", "efi", "cdrom"}:
            return True
    return False


def volumes(objects):
    for path, obj in objects.items():
        block = obj.get(BLOCK, {})
        drive = objects.get(block.get("Drive"), {}).get(DRIVE, {})
        kind = media_kind(drive)
        if (not kind or FS not in obj or block.get("HintSystem", True)
                or system_mount(obj[FS]) or block.get("HintIgnore") or block.get("CryptoBackingDevice", "/") != "/"):
            continue
        yield path, block, drive, kind, mount_path(obj[FS])


def removal(objects, drive_path):
    """Reject hidden/system siblings, active swap, mapped devices and shared power."""
    drive = objects[drive_path][DRIVE]
    if drive.get("CanPowerOff") and media_kind(drive) not in ("drive-optical", "media-flash"):
        method = "PowerOff"
    else:
        method = "Eject" if drive.get("Ejectable") else None
    sibling = drive.get("SiblingId")
    if method == "PowerOff" and sibling and any(
            p != drive_path and o.get(DRIVE, {}).get("SiblingId") == sibling
            for p, o in objects.items()):
        return None
    mounted = []
    for path, obj in objects.items():
        b = obj.get(BLOCK, {})
        if b.get("Drive") != drive_path:
            continue
        if (b.get("HintSystem", True) or system_mount(obj.get(FS, {})) or b.get("HintIgnore") or b.get("IdUsage") in ("crypto", "raid")
                or obj.get(UD + ".Swapspace", {}).get("Active")):
            return None
        if mount_path(obj.get(FS, {})):
            mounted.append(path)
    return (method, mounted) if method else None


class Media:
    def __init__(self, session, emit):
        self.session = session
        self.emit = emit
        self.bus = dbus.SystemBus()
        self.entries = {}
        self.counter = 0
        self.timer = 0
        self.generation = 0
        self.busy = set()
        self.monitor = Gio.VolumeMonitor.get()
        for event in ("volume-added", "volume-removed", "mount-added", "mount-removed"):
            self.monitor.connect(event, self.changed)
        self.bus.add_signal_receiver(self.changed, "PropertiesChanged",
                                     "org.freedesktop.DBus.Properties", UD)
        self.bus.add_signal_receiver(self.changed, "InterfacesAdded", MANAGER, UD)
        self.bus.add_signal_receiver(self.removed, "InterfacesRemoved", MANAGER, UD)
        self.bus.add_signal_receiver(self.owner, "NameOwnerChanged", "org.freedesktop.DBus",
                                     "org.freedesktop.DBus", arg0=UD)
        self.changed()

    def owner(self, name, old, new):
        if old:
            self.entries.clear()
            self.emit("media")
        self.changed()

    def removed(self, path, interfaces):
        # Never reuse a menu target after a device node is recycled.
        if any(iface in interfaces for iface in (BLOCK, DRIVE, FS)):
            self.entries = {i: v for i, v in self.entries.items() if path not in v[:2]}
        self.changed()

    def changed(self, *_):
        self.generation += 1
        if not self.timer:
            self.timer = GLib.timeout_add(150, self.refresh)

    def snapshot(self, reply, error):
        self.bus.call_async(UD, ROOT, MANAGER, "GetManagedObjects", "", (), reply, error,
                            timeout=6, byte_arrays=True)

    def refresh(self):
        self.timer = 0
        generation = self.generation
        def update(objects):
            if self.generation != generation:
                return
            prior = {v[:3]: i for i, v in self.entries.items()}
            entries = {}
            for path, block, drive, kind, root in volumes(objects):
                key = (path, block["Drive"], block.get("IdUUID", ""))
                if key not in prior:
                    self.counter += 1
                    prior[key] = self.counter
                i = prior[key]
                name = block.get("IdLabel") or drive.get("Model") or path.rsplit("/", 1)[-1]
                name = "".join(c for c in str(name) if unicodedata.category(c)[0] != "C")
                name = " ".join(name.split())[:80] or path.rsplit("/", 1)[-1]
                entries[i] = (*key, root, name, kind)
            # Identical labels must remain distinguishable in removal prompts.
            names = Counter(v[4] for v in entries.values())
            for i, v in entries.items():
                if names[v[4]] > 1:
                    entries[i] = (*v[:4], v[0].rsplit("/", 1)[-1] + " · " + v[4], v[5])
            self.entries = entries
            self.emit("media", *[field for i, v in sorted(entries.items())
                                 for field in (i, v[4], v[5], int(bool(v[3])))])
            for i, v in entries.items():
                if v[3]:
                    Gio.File.new_for_path(v[3]).query_filesystem_info_async(
                        "filesystem::size,filesystem::used,filesystem::free", GLib.PRIORITY_DEFAULT,
                        None, self.capacity, (generation, i))
        self.snapshot(update, lambda _: update({}))
        return False

    def capacity(self, file, result, token):
        generation, i = token
        if self.generation != generation or i not in self.entries:
            return
        try:
            info = file.query_filesystem_info_finish(result)
            keys = ["filesystem::" + k for k in ("size", "used", "free")]
            if all(info.has_attribute(k) for k in keys):
                total, used, free = (info.get_attribute_uint64(k) for k in keys)
                if total and used <= total and free <= total:
                    self.emit("capacity", i, used * 100 // total,
                              GLib.format_size(used), GLib.format_size(free))
        except GLib.Error:
            pass

    def request(self, i, op, payload):
        if op == "refresh":
            self.changed()
            return
        if op not in ("open", "remove", "copy"):
            return
        entry = self.entries.get(i)
        if not entry or entry[1] in self.busy:
            self.emit("media-result", "busy")
            return
        path, drive, uuid, original = entry[:4]
        self.busy.add(drive)
        unmounted = set()

        def done(status=""):
            self.busy.discard(drive)
            if status:
                self.emit("media-result", status)
            self.changed()

        def fail(error):
            done("busy" if "Busy" in str(error) else "failed")

        def invoke(target, iface, method, reply, error=fail):
            self.bus.call_async(UD, target, iface, method, "a{sv}", ({},), reply, error, timeout=90)

        def open_folder(root):
            uri = Gio.File.new_for_path(root).get_uri()
            if op == "copy":
                import base64
                try:
                    text = base64.b64decode(payload, validate=True).decode()
                    files = [s for s in text.splitlines() if s and not s.startswith("#")]
                    if not files or not all(s.startswith("file:///") for s in files):
                        raise ValueError
                except ValueError:
                    return done("failed")
                self.session.call_async("org.gnome.Nautilus", "/org/gnome/Nautilus/FileOperations2",
                    "org.gnome.Nautilus.FileOperations2", "CopyURIs", "assa{sv}", (files, uri, {}),
                    lambda *_: done("handed"), fail, timeout=120)
            else:
                Gio.AppInfo.launch_default_for_uri_async(uri, None, None, launched)

        def launched(_, result):
            try:
                Gio.AppInfo.launch_default_for_uri_finish(result)
                done()
            except GLib.Error as error:
                fail(error)

        def checked(objects, mounted=False):
            current = self.entries.get(i)
            if not current or current[:3] != entry[:3]:
                return done("failed")
            match = next((v for v in volumes(objects) if v[0] == path), None)
            if not match or match[1]["Drive"] != drive or match[1].get("IdUUID", "") != uuid:
                return done("failed")
            root = match[4]
            if op == "remove":
                plan = removal(objects, drive)
                if not plan:
                    return done("unsupported")
                method, mounts = plan
                if mounts:
                    if mounts[0] in unmounted:
                        return done("busy")
                    unmounted.add(mounts[0])
                    return invoke(mounts[0], FS, "Unmount", lambda: self.snapshot(checked, fail))
                return invoke(drive, DRIVE, method, lambda: done("safe"))
            if op == "copy" and (not root or root != original or match[1].get("ReadOnly")):
                return done("failed")
            if root:
                return open_folder(root)
            if mounted:
                return done("failed")
            # An automounter may have won the race. Re-read the actual mount point.
            def retry(*_):
                self.snapshot(lambda snapshot: checked(snapshot, True), fail)
            invoke(path, FS, "Mount", retry, retry)

        self.snapshot(checked, fail)
