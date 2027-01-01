from gi.repository import Gio, GLib
import os, signal, subprocess, sys, time
bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
desktop = 'org.freedesktop.portal.Desktop'
root = '/org/freedesktop/portal/desktop'
backend = bus.call_sync('org.freedesktop.impl.portal.desktop.laterstep', root,
                        'org.freedesktop.DBus.Introspectable', 'Introspect',
                        None, None, 0, 5000, None).unpack()[0]
assert 'org.freedesktop.impl.portal.ScreenCast' in backend
assert 'org.freedesktop.impl.portal.RemoteDesktop' not in backend
print('PASS ordinary portal has no remote input interface')
screen = 'org.freedesktop.portal.ScreenCast'
v = GLib.Variant
settings = 'org.freedesktop.portal.Settings'
namespace = 'org.gnome.desktop.interface'
result = bus.call_sync(desktop, root, settings, 'ReadAll',
                       v('(as)', ([namespace],)), None, 0, 5000, None).unpack()[0]
assert result[namespace]['text-scaling-factor'] == 1.25
result = bus.call_sync(desktop, root, settings, 'ReadAll',
                       v('(as)', (['org.freedesktop.appearance'],)), None, 0, 5000, None).unpack()[0]
assert result['org.freedesktop.appearance']['color-scheme'] == 1, result
print('PASS portal color scheme')
result = bus.call_sync(desktop, root, settings, 'ReadAll',
                       v('(as)', (['org.laterstep.missing'],)), None, 0, 5000, None).unpack()[0]
assert result == {}
print('PASS portal text scaling and namespace filter')
responses = {}
def received(conn, sender, path, interface, signal, args):
    responses[path] = args.unpack()
bus.signal_subscribe(desktop,'org.freedesktop.portal.Request','Response',None,None,0,received)
def call(method, args):
    return bus.call_sync(desktop, root, screen, method, args, None, 0, 5000, None).unpack()[0]
def request(method, args, expected=0):
    path = call(method,args)
    while path not in responses:
        GLib.MainContext.default().iteration(True)
    code, result = responses.pop(path)
    assert code == expected,(method,code,result)
    return result
def nodes():
    return subprocess.check_output(['pw-link','-o'],text=True)
for i in range(3):
    session = request('CreateSession',v('(a{sv})',({'session_handle_token':v('s','test'+str(i))},)))['session_handle']
    request('SelectSources',v('(oa{sv})',(session,{'types':v('u',1),'cursor_mode':v('u',1)})))
    assert 'LaterStep-' not in nodes()
    result = request('Start',v('(osa{sv})',(session,'',{})),int(i == 0))
    if i == 0:
        assert 'LaterStep-' not in nodes()
        print('PASS portal denial')
        continue
    node = result['streams'][0][0]
    assert 'LaterStep-' in nodes()
    value, fds = bus.call_with_unix_fd_list_sync(desktop,root,screen,'OpenPipeWireRemote',v('(oa{sv})',(session,{})),None,0,5000,None,None)
    assert fds.get_length()==1
    print('PASS approved stream',node,'remote fd')
    if i == 1:
        bus.call_sync(desktop,session,'org.freedesktop.portal.Session','Close',None,None,0,5000,None)
    else:
        os.kill(int(sys.argv[1]), signal.SIGUSR1)
    for _ in range(50):
        if 'LaterStep-' not in nodes():break
        time.sleep(.05)
    assert 'LaterStep-' not in nodes()
    print('PASS portal close' if i == 1 else 'PASS local stop')
