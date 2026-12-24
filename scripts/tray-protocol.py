"""Exercise the SNI bridge against a local fake application on a private bus."""
import os
import subprocess
import sys

import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

DBusGMainLoop(set_as_default=True)
app = dbus.SessionBus(private=True)
app.set_exit_on_disconnect(False)
loop = GLib.MainLoop()
service = "org.kde.StatusNotifierItem.LaterStepTest"
item_interface = "org.kde.StatusNotifierItem"
watcher = "org.kde.StatusNotifierWatcher"
app.request_name(service)
seen = []
process = subprocess.Popen(
    [sys.executable, "-I", "src/tray.py", "hidden-*"],
    stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True
)


class Item(dbus.service.Object):
    state = "Active"
    ident = "visible"

    @dbus.service.method("org.freedesktop.DBus.Properties", in_signature="s", out_signature="a{sv}")
    def GetAll(self, interface):
        return {"Id": "hidden-test" if self.hidden else self.ident, "Status": self.state,
                "IconPixmap": dbus.Array([(1, 1, dbus.ByteArray(b"\xff\xff\x00\x00"))],
                                         signature="(iiay)")}

    @dbus.service.signal(item_interface, signature="s")
    def NewStatus(self, state):
        pass

    @dbus.service.method(item_interface, in_signature="ii", out_signature="")
    def Activate(self, x, y):
        seen.append("activate")


class Cloud(dbus.service.Object):
    @dbus.service.method("org.freedesktop.DBus.ObjectManager", out_signature="a{oa{sa{sv}}}")
    def GetManagedObjects(self):
        return {root + "/Folder/7": {"org.freedesktop.CloudProviders.Account": {}}}

    @dbus.service.method("org.gtk.Actions", out_signature="as")
    def List(self):
        return ["openmaindialog"]

    @dbus.service.method("org.gtk.Actions", in_signature="sava{sv}")
    def Activate(self, name, params, properties):
        seen.append(str(name))


root = "/com/nextcloudgmbh/Nextcloud"
app.request_name("com.nextcloudgmbh.Nextcloud")
manager = Cloud(app, root)
folder = Cloud(app, root + "/Folder/7")
visible = Item(app, "/StatusNotifierItem")
visible.hidden = False
hidden = Item(app, "/Hidden")
hidden.hidden = True


def handle(line):
    op, *args = line.split("\t")
    seen.append(op)
    if op == "ready":
        obj = app.get_object(watcher, "/StatusNotifierWatcher", introspect=False)
        for name in (app.get_unique_name(), service, service, "/Hidden"):
            obj.RegisterStatusNotifierItem(name, dbus_interface=watcher, timeout=1)
        services = obj.Get(watcher, "RegisteredStatusNotifierItems",
                           dbus_interface="org.freedesktop.DBus.Properties", timeout=1)
        assert len(services) == 2
    elif op == "item":
        assert args[0] == "1" and args[3] == "//8AAA=="
        if args[4] == "0":
            process.stdin.write("activate 1 0 1 10 20\n")
            process.stdin.flush()
        else:
            app.close()
    elif op == "done":
        if visible.ident == "visible":
            visible.ident = "Nextcloud"
        else:
            visible.state = "NeedsAttention"
        visible.NewStatus(visible.state)
    elif op == "remove" and args[0] == "1":
        loop.quit()


buffer = b""


def receive(fd, condition):
    global buffer
    data = os.read(fd, 4096)
    if not data:
        loop.quit()
        return False
    buffer += data
    while b"\n" in buffer:
        line, buffer = buffer.split(b"\n", 1)
        handle(line.decode())
    return True


GLib.io_add_watch(process.stdout.fileno(), GLib.PRIORITY_DEFAULT,
                  GLib.IO_IN | GLib.IO_HUP, receive)
GLib.timeout_add_seconds(6, loop.quit)
try:
    loop.run()
finally:
    process.stdin.close()
    process.wait(timeout=3)
assert seen.count("openmaindialog") == 1, seen
assert seen.count("item") == 3 and seen.count("activate") == 1 and seen.count("remove") >= 2, seen
print("PASS SNI name and path registration, deduplication, filtering, activation, Nextcloud dialog, attention and exit")
