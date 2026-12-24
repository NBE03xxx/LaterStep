"""In-memory power profiles service for scripts/profiles.sh."""
import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

NAME = "org.freedesktop.UPower.PowerProfiles"
PROPS = "org.freedesktop.DBus.Properties"


class Profiles(dbus.service.Object):
    active = "balanced"

    @dbus.service.method(PROPS, in_signature="s", out_signature="a{sv}")
    def GetAll(self, interface):
        assert interface == NAME
        return {
            "ActiveProfile": self.active,
            "Profiles": dbus.Array(
                [{"Profile": x} for x in ("performance", "balanced", "power-saver")],
                signature="a{sv}",
            ),
        }

    @dbus.service.method(PROPS, in_signature="ssv", out_signature="")
    def Set(self, interface, key, value):
        assert interface == NAME and key == "ActiveProfile"
        if value == "performance":
            raise dbus.exceptions.DBusException("Denied by test service")
        self.active = str(value)


DBusGMainLoop(set_as_default=True)
name = dbus.service.BusName(NAME, bus=dbus.SessionBus(), do_not_queue=True)
service = Profiles(name, "/org/freedesktop/UPower/PowerProfiles")
print("ready", flush=True)
GLib.MainLoop().run()
