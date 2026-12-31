"""Session-bus bridge for the LaterStep tray. No application command execution."""
import base64
import itertools
import os
import socket
import stat
import threading
import struct
import sys

import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

WATCH = "org.kde.StatusNotifierWatcher"
PATH = "/StatusNotifierWatcher"
ITEM = "org.kde.StatusNotifierItem"
MENU = "com.canonical.dbusmenu"
PROPS = "org.freedesktop.DBus.Properties"
DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
loop = GLib.MainLoop()
serial = itertools.count(1)
items = {}
hidden = set(sys.argv[1:])


def send(*args):
    print(*args, sep="\t", flush=True)


def clean(value):
    return " ".join(str(value)[:200].split())


def call(owner, path, iface, method, signature="", args=(), reply=None, error=None):
    bus.call_async(owner, path, iface, method, signature, args,
                   reply or (lambda *_: None), error or (lambda _: None),
                   timeout=2, byte_arrays=True)


def theme_png(directory, name):
    # Chromium and Dropbox supply private icon roots outside the theme.
    if not directory or not os.path.isabs(directory) or name.startswith(".") or "/" in name:
        return ""
    for sub in ("", "hicolor/64x64/status", "hicolor/48x48/status", "hicolor/32x32/status",
                "hicolor/24x24/status", "hicolor/22x22/status", "hicolor/16x16/status"):
        path = os.path.join(directory, sub, name + ".png")
        try:
            fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
            with os.fdopen(fd, "rb") as file:
                info = os.fstat(fd)
                if not stat.S_ISREG(info.st_mode) or not 24 <= info.st_size <= 1048576:
                    continue
                data = file.read(1048576)
        except OSError:
            continue
        if not data.startswith(b"\x89PNG\r\n\x1a\n") or len(data) < 24:
            continue
        w, h = struct.unpack(">II", data[16:24])
        if not (0 < w == h <= 512):
            continue
        import gi
        gi.require_version("GdkPixbuf", "2.0")
        from gi.repository import GdkPixbuf
        try:
            loader = GdkPixbuf.PixbufLoader.new_with_type("png")
            loader.write(data)
            loader.close()
            icon = loader.get_pixbuf()
            if not icon:
                continue
            if w > 66:
                icon = icon.scale_simple(66, 66, GdkPixbuf.InterpType.BILINEAR)
            if not icon.get_has_alpha():
                icon = icon.add_alpha(False, 0, 0, 0)
            rgba = icon.get_pixels()
            argb = bytearray(len(rgba))
            for channel in range(4):
                argb[(channel + 1) % 4::4] = rgba[channel::4]
            return base64.b64encode(argb).decode("ascii")
        except GLib.Error:
            continue
    return ""


def image(props):
    prefix = "AttentionIcon" if props.get("Status") == "NeedsAttention" else "Icon"
    for key in (prefix, "Icon"):
        pixmaps = [(w, data) for w, h, data in props.get(key + "Pixmap", ())
                   if 0 < w == h <= 256 and len(data) == 4*w*h]
        if pixmaps:
            width, data = min(pixmaps, key=lambda pair: abs(pair[0] - 66))
            return "", base64.b64encode(data).decode("ascii")
        name = clean(props.get(key + "Name", ""))
        if name and "/" not in name:
            return name, theme_png(props.get("IconThemePath"), name)
    return "", ""


# A headless Dropbox daemon may survive logout without publishing an SNI.
# Use only its local status query, never an operation on synced files.
def dropbox_status(path):
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as client:
        client.settimeout(1)
        client.connect(path)
        client.sendall(b"get_dropbox_status\ndone\n")
        with client.makefile("rb") as stream:
            if stream.readline(256) == b"ok\n":
                for _ in range(20):
                    line = stream.readline(4096)
                    if not line or line == b"done\n":
                        break
                    if line.startswith(b"status\t"):
                        return clean(line.decode("utf-8", "replace").split("\t")[1])
    return ""


class Dropbox:
    visible = False
    pending = None

    def __init__(self):
        self.path = os.path.expanduser("~/.dropbox/command_socket")

    def refresh(self):
        show = False
        if not any(i.dropbox for i in items.values()):
            try:
                with open(os.path.expanduser("~/.dropbox/dropbox.pid")) as f:
                    pid = int(f.read(24))
                with open(f"/proc/{pid}/comm") as f:
                    show = (f.read().strip() == "dropbox" and
                            stat.S_ISSOCK(os.stat(self.path).st_mode) and
                            not is_hidden(f"dropbox-client-{pid}"))
            except (ValueError, OSError):
                pass
        if show != self.visible:
            self.visible = show
            if show:
                send("item", 0, "Dropbox", "dropbox", "", 0)
            else:
                send("remove", 0)
                self.pending = None
        return True

    def request(self, token):
        if not self.visible:
            return
        busy = self.pending is not None
        self.pending = token
        if not busy:
            threading.Thread(target=self.query, daemon=True).start()

    def query(self):
        try:
            status = dropbox_status(self.path)
        except OSError:
            status = ""
        GLib.idle_add(self.reply, status)

    def reply(self, status):
        if self.pending is not None:
            send("menu", self.pending, 0, "off", status or os.environ.get("LATERSTEP_SYNC_ERROR", "同期状態を取得できません"))
            self.pending = None


def is_hidden(ident):
    return ident in hidden or any(key.endswith("*") and ident.startswith(key[:-1]) for key in hidden)


class Item:
    dropbox = False
    nextcloud = False

    def __init__(self, owner, path):
        self.owner = owner
        self.path = path
        self.key = owner + path
        self.number = next(serial)
        self.menu = None
        self.only_menu = False
        self.pending = False
        self.again = False
        self.last = None
        self.signals = [
            bus.add_signal_receiver(self.changed, dbus_interface=interface,
                                    bus_name=owner, path=path)
            for interface in (ITEM, PROPS)
        ]

    def changed(self, *_):
        if self.pending:
            self.again = True
            return
        self.pending = True
        call(self.owner, self.path, PROPS, "GetAll", "s", (ITEM,),
             self.received, lambda _: self.received({}))

    def received(self, props):
        if items.get(self.key) is not self:
            return
        self.pending = False
        if self.again:
            self.again = False
            self.changed()
        if not props:
            return
        ident = clean(props.get("Id", ""))
        self.menu = props.get("Menu")
        if self.menu and not str(self.menu).startswith("/"):
            self.menu = None
        self.only_menu = bool(props.get("ItemIsMenu"))
        self.nextcloud = ident == "Nextcloud"
        self.dropbox = ident.lower().startswith("dropbox-client-") or ident.lower() == "dropbox"
        if self.dropbox and fallback and fallback.visible:
            fallback.refresh()
        if is_hidden(ident) or props.get("Status") == "Passive":
            send("remove", self.number)
            self.last = None
            return
        title = clean(props.get("Title", "")) or ident or "Tray"
        name, pixels = image(props)
        state = (title, name or ident, pixels, int(props.get("Status") == "NeedsAttention"), int(self.nextcloud), ident)
        if state != self.last:
            self.last = state
            send("item", self.number, *state)

    def layout(self, parent, token):
        if not self.menu or self.menu == "/NO_DBUSMENU":
            send("empty", token)
            return

        def show(_revision, root):
            rows = []
            for index, props, children in root[2][:128]:
                if not props.get("visible", True) or props.get("type") == "separator":
                    continue
                label = clean(props.get("label", "")).replace("_", "")
                if not label:
                    continue
                if props.get("toggle-state") == 1:
                    label = "✓  " + label
                kind = "sub" if children or props.get("children-display") == "submenu" else "run"
                if not props.get("enabled", True):
                    kind = "off"
                rows.extend((index, kind, label))
            send("menu", token, *rows)

        def get(*_):
            call(self.owner, self.menu, MENU, "GetLayout", "iias", (parent, 1, []),
                 show, lambda _: send("empty", token))

        call(self.owner, self.menu, MENU, "AboutToShow", "i", (parent,), get, get)

    def command(self, operation, value, token, x, y):
        if operation == "activate" and self.nextcloud:
            # Nextcloud exposes an explicit show action via CloudProviders.
            # Older builds and accounts without this object use SNI activation.
            def standard(*_):
                if items.get(self.key) is self:
                    self.command("standard", value, token, x, y)

            name = "com.nextcloudgmbh.Nextcloud"
            root = "/com/nextcloudgmbh/Nextcloud"
            def folders(objects):
                path = next((p for p, interfaces in objects.items()
                             if p.startswith(root + "/Folder/") and
                             "org.freedesktop.CloudProviders.Account" in interfaces), None)
                if path is None:
                    standard()
                    return

                def actions(names):
                    if "openmaindialog" not in names:
                        standard()
                        return
                    call(name, path, "org.gtk.Actions", "Activate", "sava{sv}",
                         ("openmaindialog", [], {}), lambda *_: send("done", token), standard)

                call(name, path, "org.gtk.Actions", "List", reply=actions, error=standard)

            call(name, root, "org.freedesktop.DBus.ObjectManager", "GetManagedObjects",
                 reply=folders, error=standard)
        elif operation == "run" and self.menu:
            call(self.owner, self.menu, MENU, "Event", "isvu",
                 (value, "clicked", dbus.Int32(0, variant_level=1), 0))
        elif operation in ("activate", "standard") and not self.only_menu:
            call(self.owner, self.path, ITEM, "Activate", "ii", (x, y),
                 lambda *_: send("done", token), lambda _: self.layout(0, token))
        elif self.menu and self.menu != "/NO_DBUSMENU":
            self.layout(value, token)
        else:
            call(self.owner, self.path, ITEM, "ContextMenu", "ii", (x, y))
            send("done", token)


def add(service, sender=None):
    if service.startswith("/"):
        owner, path = sender, service
    else:
        name, _, tail = service.partition("/")
        # Qt can register its unique connection name directly.
        dbus.validate_bus_name(name)
        owner = name if name.startswith(":") else str(bus.get_name_owner(name))
        path = "/" + tail if tail else "/StatusNotifierItem"
    if not owner or (sender and sender != owner):
        return None
    dbus.validate_object_path(path)
    key = owner + path
    if key not in items and len(items) < 128:
        items[key] = Item(owner, path)
        items[key].changed()
        return key
    return None


def remove(key):
    item = items.pop(key, None)
    if item:
        for signal in item.signals:
            signal.remove()
        send("remove", item.number)
        if watcher:
            watcher.StatusNotifierItemUnregistered(key)


class Watcher(dbus.service.Object):
    @dbus.service.method(WATCH, "s", "", sender_keyword="sender")
    def RegisterStatusNotifierItem(self, service, sender=None):
        key = add(service, sender)
        if key:
            self.StatusNotifierItemRegistered(key)

    @dbus.service.method(WATCH, "s", "", sender_keyword="sender")
    def RegisterStatusNotifierHost(self, service, sender=None):
        self.StatusNotifierHostRegistered()

    @dbus.service.method(PROPS, "s", "a{sv}")
    def GetAll(self, interface):
        return {"RegisteredStatusNotifierItems": dbus.Array(list(items), signature="s"),
                "IsStatusNotifierHostRegistered": True, "ProtocolVersion": dbus.Int32(0)}

    @dbus.service.method(PROPS, "ss", "v")
    def Get(self, interface, prop):
        return self.GetAll(interface)[prop]

    @dbus.service.signal(WATCH, "s")
    def StatusNotifierItemRegistered(self, key):
        pass

    @dbus.service.signal(WATCH, "s")
    def StatusNotifierItemUnregistered(self, key):
        pass

    @dbus.service.signal(WATCH, "")
    def StatusNotifierHostRegistered(self):
        pass


def vanished(name, old, new):
    if not new and name.startswith(":"):
        for key, item in list(items.items()):
            if item.owner == name:
                remove(key)


def receive(fd, condition):
    global buffer, tray_enabled
    data = os.read(fd, 4096)
    if not data:
        loop.quit()
        return False
    buffer += data
    while b"\n" in buffer:
        line, buffer = buffer.split(b"\n", 1)
        if line == b"enable-tray":
            if not tray_enabled:
                start_tray()
                tray_enabled = True
            continue
        if line.startswith(b"media "):
            if media:
                _, number, op, payload = line.decode().split()
                media.request(int(number), op, payload)
            continue
        op, number, value, token, x, y = line.decode().split()
        if number == "0" and fallback:
            fallback.request(token)
            continue
        item = next((i for i in items.values() if i.number == int(number)), None)
        if item:
            item.command(op, int(value), token, int(x), int(y))
    return True


buffer = b""
watcher = None
fallback = None
def start_tray():
    global watcher, fallback
    bus.add_signal_receiver(vanished, "NameOwnerChanged", dbus_interface="org.freedesktop.DBus",
                            bus_name="org.freedesktop.DBus")
    host = "org.kde.StatusNotifierHost.LaterStep_" + str(os.getpid())
    bus.request_name(host, dbus.bus.NAME_FLAG_DO_NOT_QUEUE)
    if bus.request_name(WATCH, dbus.bus.NAME_FLAG_DO_NOT_QUEUE) == dbus.bus.REQUEST_NAME_REPLY_PRIMARY_OWNER:
        watcher = Watcher(bus, PATH)
    else:
        # Respect another host's watcher on shared desktop sessions.
        aliases = {}

        def register(service):
            try:
                key = add(service)
                if key:
                    aliases[service] = key
            except (ValueError, dbus.DBusException):
                pass

        def unregister(service):
            remove(aliases.pop(service, service))

        bus.add_signal_receiver(register, "StatusNotifierItemRegistered", WATCH, WATCH, PATH)
        bus.add_signal_receiver(unregister, "StatusNotifierItemUnregistered", WATCH, WATCH, PATH)
        call(WATCH, PATH, WATCH, "RegisterStatusNotifierHost", "s", (host,))
        call(WATCH, PATH, PROPS, "Get", "ss", (WATCH, "RegisteredStatusNotifierItems"),
             lambda entries: [register(name) for name in entries])
    if os.environ.get("LATERSTEP_SESSION") == "1" and not is_hidden("dropbox"):
        fallback = Dropbox()
        GLib.timeout_add_seconds(5, fallback.refresh)


if __name__ == "__main__":
    GLib.io_add_watch(0, GLib.PRIORITY_DEFAULT, GLib.IO_IN | GLib.IO_HUP, receive)
    tray_enabled = os.getenv("LATERSTEP_TRAY_DISABLED") != "1"
    if tray_enabled:
        start_tray()
    media = None
    if "Media" in globals() and os.getenv("LATERSTEP_MEDIA") == "1":
        try:
            media = Media(bus, send)
        except dbus.DBusException:
            pass
    send("ready")
    loop.run()
