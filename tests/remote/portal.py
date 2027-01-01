"""RemoteDesktop fixture. Run only via probe.sh on a private bus."""
import ctypes
import threading
import os
import subprocess
import sys

from gi.repository import Gio, GLib

if not __debug__ or os.environ.get('XDG_CURRENT_DESKTOP') != 'LaterStepProbe' or len(sys.argv) != 2:
    raise SystemExit('Use bash tests/remote/probe.sh')
bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
desktop = 'org.freedesktop.portal.Desktop'
root = '/org/freedesktop/portal/desktop'
remote = 'org.freedesktop.portal.RemoteDesktop'
v = GLib.Variant

def main():
    register = getattr(bus, 'register_object_with_closures2', None) or bus.register_object
    probe = ctypes.CDLL(sys.argv[1])
    backend = 'org.freedesktop.impl.portal.RemoteDesktop'
    name = 'org.freedesktop.impl.portal.desktop.laterstep_probe'
    selected = set()
    active = set()

    sessions = {}
    closed = threading.Event()
    session_api = Gio.DBusNodeInfo.new_for_xml(
        '<node><interface name="org.freedesktop.impl.portal.Session">'
        '<method name="Close"/></interface></node>')

    def close(conn, sender, path, interface, op, args, reply):
        probe.stop_probe()
        closed.set()
        active.discard(path)
        selected.discard(path)
        reply.return_value(None)
        conn.unregister_object(sessions.pop(path))

    def method(conn, sender, path, interface, op, args, reply):
        values = args.unpack()
        if op == 'ConnectToEIS' and values[0] in active:
            active.remove(values[0])
            fd = probe.start_probe()
            assert fd >= 0
            reply.return_value_with_unix_fd_list(v('(h)', (0,)), Gio.UnixFDList.new_from_array([fd]))
            return
        result = {}
        if op == 'CreateSession':
            sessions[values[1]] = register(values[1], session_api.interfaces[0],
                                                        close, None, None)
            assert sessions[values[1]] != 0
        elif op == 'SelectDevices' and values[-1].get('types') == 3:
            selected.add(values[1])
        elif op == 'Start' and values[1] in selected:
            selected.remove(values[1])
            active.add(values[1])
            result['devices'] = v('u', 3)
        else:
            reply.return_dbus_error('org.freedesktop.portal.Error.NotAllowed', 'denied')
            return
        reply.return_value(v('(ua{sv})', (0, result)))

    def props(conn, sender, path, interface, prop):
        return v('u', {'version': 2, 'AvailableDeviceTypes': 3}[prop])

    def signature(method, ins, outs):
        fields = ''.join(f'<arg type="{t}" direction="{direction}"/>'
                         for direction, types in [('in', ins), ('out', outs)] for t in types)
        return f'<method name="{method}">{fields}</method>'

    spec = f'<node><interface name="{backend}">'
    for op, ins in [('CreateSession', 'oos'), ('SelectDevices', 'oos'), ('Start', 'ooss')]:
        spec += signature(op, [*ins, 'a{sv}'], ['u', 'a{sv}'])
    spec += signature('ConnectToEIS', ['o', 's', 'a{sv}'], ['h'])
    for prop in ('version', 'AvailableDeviceTypes'):
        spec += f'<property name="{prop}" type="u" access="read"/>'
    node = Gio.DBusNodeInfo.new_for_xml(spec + '</interface></node>')
    register(root, node.interfaces[0], method, props, None)
    bus.call_sync('org.freedesktop.DBus', '/org/freedesktop/DBus', 'org.freedesktop.DBus',
                  'RequestName', v('(su)', (name, 4)), None, 0, 3000, None)
    loop = GLib.MainLoop()

    responses = {}

    def received(conn, sender, path, interface, signal, args):
        responses[path] = args.unpack()

    def request(op, args):
        context = GLib.MainContext.new()
        context.push_thread_default()
        sub = bus.signal_subscribe(desktop, 'org.freedesktop.portal.Request', 'Response',
                                   None, None, 0, received)
        try:
            path = bus.call_sync(desktop, root, remote, op, args, None, 0, 5000, None).unpack()[0]
            while path not in responses:
                context.iteration(True)
            code, result = responses.pop(path)
            assert code == 0
            return result
        finally:
            bus.signal_unsubscribe(sub)
            context.pop_thread_default()

    def client():
        session = request('CreateSession', v('(a{sv})', ({
            'session_handle_token': v('s', 'probe')},)))['session_handle']

        def connect():
            return bus.call_with_unix_fd_list_sync(desktop, root, remote, 'ConnectToEIS',
                    v('(oa{sv})', (session, {})), None, 0, 3000, None, None)

        def expect_denial():
            try:
                connect()
            except GLib.Error as err:
                assert Gio.DBusError.get_remote_error(err) in ('org.freedesktop.DBus.Error.Failed',
                        'org.freedesktop.DBus.Error.AccessDenied'), err
                print('Denied:', Gio.DBusError.get_remote_error(err))
            else:
                raise AssertionError('unexpected input access')

        expect_denial()
        request('SelectDevices', v('(oa{sv})', (session, {'types': v('u', 3)})))
        assert request('Start', v('(osa{sv})', (session, '', {})))['devices'] == 3
        handle, fds = connect()
        assert fds.get_length() == 1
        fd = fds.get(handle.unpack()[0])
        del fds
        probe.run_probe(fd)
        print('PASS RemoteDesktop FD, pointer, key press and release')
        bus.call_sync(desktop, session, 'org.freedesktop.portal.Session', 'Close',
                      None, None, 0, 3000, None)
        assert closed.wait(2)
        expect_denial()
        print("PASS Session.Close disconnected EI sender")

    from concurrent.futures import ThreadPoolExecutor
    with subprocess.Popen(['/usr/libexec/xdg-desktop-portal']) as xdp:
        try:
            with ThreadPoolExecutor(1) as pool:
                def begin():
                    subprocess.run(['gdbus', 'wait', '--session', '--timeout', '5', desktop], check=True)
                    client()
                task = pool.submit(begin)
                task.add_done_callback(lambda _: GLib.idle_add(loop.quit))
                loop.run()
                task.result()
        finally:
            xdp.terminate()


if __name__ == "__main__":
    main()
