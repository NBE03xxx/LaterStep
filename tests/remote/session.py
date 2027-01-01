"""Private portal client shared by the two nested previews."""
import time
from gi.repository import Gio, GLib

desktop = 'org.freedesktop.portal.Desktop'
remote = 'org.freedesktop.portal.RemoteDesktop'
screen = 'org.freedesktop.portal.ScreenCast'
root = '/org/freedesktop/portal/desktop'
bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
v = GLib.Variant
responses = {}
closed = set()
context = GLib.MainContext.default()


def wait_for(predicate, timeout=5):
    end = time.monotonic() + timeout
    while not predicate():
        assert time.monotonic() < end, 'Timeout waiting for test event'
        context.iteration(False)
        time.sleep(.003)


def pause(seconds):
    end = time.monotonic() + seconds
    wait_for(lambda: time.monotonic() >= end, seconds + 1)


def response(conn, sender, path, interface, name, args):
    if name == 'Closed':
        closed.add(path)
    else:
        responses[path] = args.unpack()


for interface, name in [('Session','Closed'), ('Request','Response')]:
    bus.signal_subscribe(desktop,'org.freedesktop.portal.'+interface,name,None,None,0,response)


def request(method, args, expected=0):
    iface = screen if method == 'SelectSources' else remote
    path = bus.call_sync(desktop,root,iface,method,args,None,0,5000,None).unpack()[0]
    wait_for(lambda: path in responses, 38)
    code, result = responses.pop(path)
    assert code == expected, (method,code)
    return result


def connect(session):
    handle, fds = bus.call_with_unix_fd_list_sync(desktop,root,remote,'ConnectToEIS',
        v('(oa{sv})',(session,{})),None,0,5000,None,None)
    assert fds.get_length() == 1
    return fds.get(handle.unpack()[0])


def denied(session):
    try:
        connect(session)
    except GLib.Error as exc:
        assert Gio.DBusError.is_remote_error(exc)
        return
    raise AssertionError('Unexpected input FD')
