"""Provide fake UDisks objects on a disposable bus, never the host system bus."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile

import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

if sys.argv[1:] != ["private"]:
    raise SystemExit(subprocess.call(["dbus-run-session", "--", sys.executable, "-I", __file__, "private"]))

DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
ud = "org.freedesktop.UDisks2"
root = "/org/freedesktop/UDisks2"
drive = root + "/drives/Test"
block = root + "/block_devices/fake1"
manager = "org.freedesktop.DBus.ObjectManager"
bus.request_name(ud)
loop = GLib.MainLoop()
calls = []


class Manager(dbus.service.Object):
    @dbus.service.method(manager, out_signature="a{oa{sa{sv}}}")
    def GetManagedObjects(self):
        if "power" in calls:
            return {}
        paths = [] if "unmount" in calls else [dbus.ByteArray(os.fsencode(folder) + b"\0")]
        return {drive: {ud + ".Drive": {"ConnectionBus": "usb", "MediaAvailable": True,
                                         "CanPowerOff": True, "MediaRemovable": True}},
                block: {ud + ".Block": {"Drive": dbus.ObjectPath(drive), "HintSystem": False,
                                         "IdLabel": "Trial", "IdUUID": "demo"},
                        ud + ".Filesystem": {"MountPoints": dbus.Array(paths, signature="ay")}}}

    @dbus.service.signal(manager, signature="oas")
    def InterfacesRemoved(self, path, interfaces):
        pass


class Volume(dbus.service.Object):
    @dbus.service.method(ud + ".Filesystem", in_signature="a{sv}", out_signature="")
    def Unmount(self, options):
        assert not options
        calls.append("unmount")


class Device(dbus.service.Object):
    @dbus.service.method(ud + ".Drive", in_signature="a{sv}", out_signature="")
    def PowerOff(self, options):
        assert not options
        calls.append("power")
        objects.InterfacesRemoved(block, [ud + ".Block"])


def receive(fd, condition):
    data = os.read(fd, 65536)
    if not data:
        loop.quit()
        return False
    for line in data.decode().splitlines():
        if line == "media\t1\tTrial\tdrive-removable-media-usb\t1":
            calls.append("enumerate")
        elif line.startswith("capacity\t1\t") and "request" not in calls:
            calls.append("request")
            proc.stdin.write(b"media 1 remove -\n")
            proc.stdin.flush()
        elif line == "media-result\tsafe":
            calls.append("safe")
        elif line == "media" and "safe" in calls:
            calls.append("removed")
            loop.quit()
    return True


objects = Manager(bus, root)
volume = Volume(bus, block)
device = Device(bus, drive)
with tempfile.TemporaryDirectory() as folder:
    env = dict(os.environ, DBUS_SYSTEM_BUS_ADDRESS=os.environ["DBUS_SESSION_BUS_ADDRESS"],
               HOME=folder, LATERSTEP_SESSION="0", LATERSTEP_MEDIA="1",
               LATERSTEP_TRAY_DISABLED="1", GIO_USE_VOLUME_MONITOR="unix", GIO_USE_VFS="local")
    source = Path("src/media.py").read_text() + "\n" + Path("src/tray.py").read_text()
    with subprocess.Popen([sys.executable, "-I", "-c", source], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, env=env) as proc:
        GLib.io_add_watch(proc.stdout.fileno(), GLib.PRIORITY_DEFAULT, GLib.IO_IN | GLib.IO_HUP, receive)
        GLib.timeout_add_seconds(5, loop.quit)
        loop.run()
        proc.stdin.close()
        assert proc.wait(timeout=4) == 0
assert calls == ["enumerate", "request", "unmount", "power", "safe", "removed"], calls
print("PASS private media bus, capacity, non-forced unmount, power-off and removal")
