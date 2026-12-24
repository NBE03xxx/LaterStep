"""Exercise the actual GDBus service and nested desktop on a private bus."""
import os
import subprocess
import tempfile

import dbus
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

NAME = 'org.freedesktop.Notifications'
DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
assert not bus.name_has_owner(NAME)


def wait_for(s):
    for line in server.stdout:
        print(line, end='', flush=True)
        if line.startswith(s):
            return
    raise RuntimeError(s)


with tempfile.TemporaryDirectory() as work:
    os.environ.update(XDG_CONFIG_HOME=work, XDG_CACHE_HOME=work, XDG_STATE_HOME=work)
    server = subprocess.Popen(['target/laterstep-smoke'], stdout=subprocess.PIPE, text=True)
    try:
        wait_for('notice-ready')
        api = dbus.Interface(bus.get_object(NAME, '/org/freedesktop/Notifications'), NAME)
        assert api.GetServerInformation()[0] == 'LaterStep'
        assert {'body', 'actions'} <= set(api.GetCapabilities())
        closed = []
        api.connect_to_signal('NotificationClosed', lambda i, r: closed.append((i, r)))

        def send(i, timeout):
            return api.Notify('probe', i, '', 'test', '', [], {'transient': True}, timeout)

        first = send(0, 0)
        assert first != 0 and send(first, 0) == first
        api.CloseNotification(first)
        second = send(0, 120)
        loop = GLib.MainLoop()
        GLib.timeout_add(750, loop.quit)
        loop.run()
        assert closed == [(first, 3), (second, 1)], closed
        for name, step in [('probeA', 'notice-quiet'), ('probeA', 'notice-muted'),
                           ('probeA', 'notice-filtered'), ('probeB', 'notice-resumed'),
                           ('probeA', 'notice-action-ready')]:
            subprocess.run(['notify-send', '-a', name, '-t', '0', 'LaterStep-test', '通知の確認'], check=True)
            wait_for(step)
        invoked = []
        api.connect_to_signal('ActionInvoked', lambda i, key: invoked.append((i, key)))
        actions = ['default', 'Activate', 'read-moz', 'Mark read', 'incomplete']
        resident = api.Notify('action-probe', 0, '', 'test', '', actions, {'resident': True}, 0)
        wait_for('notice-resident')
        api.CloseNotification(resident)
        normal = api.Notify('default-probe', 0, '', 'test', '', actions, {}, 0)
        wait_for('PASS notification')
        GLib.timeout_add(300, loop.quit)
        loop.run()
        assert invoked == [(resident, 'read-moz'), (normal, 'default')], invoked
        assert closed[-2:] == [(resident, 3), (normal, 2)], closed
        assert server.wait(timeout=4) == 0
    finally:
        if server.poll() is None:
            server.kill()
            server.wait()
