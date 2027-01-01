"""Only for scripts/remote-preview.sh. One maximized test surface on a private bus."""
import ctypes
import os
import signal
import sys
import gi

gi.require_version('Gtk', '4.0')
from gi.repository import Gtk

if not __debug__ or os.environ.get('LATERSTEP_REMOTE_PREVIEW') != '1' or not os.environ['WAYLAND_DISPLAY'].startswith('laterstep-'):
    raise SystemExit('Use scripts/remote-preview.sh')
auto = sys.argv[1] == 'auto'
server = int(sys.argv[2])
client = ctypes.CDLL('./target/phase61/sender.so')
from session import closed, connect, denied, desktop, bus, pause, request, v, wait_for

window = Gtk.Window(title='LaterStep — RemoteDesktop')
label = Gtk.Label()
label.set_valign(Gtk.Align.END)
label.set_margin_bottom(65)
window.set_child(label)
window.set_decorated(False)
window.fullscreen_on_monitor(window.get_display().get_monitors().get_item(int(os.environ.get('LATERSTEP_OUTPUTS','1'))-1))
window.present()
keys = set()
held = set()
counts = [0,0,0]
key = Gtk.EventControllerKey()
def press(controller, value, code, state):
    if code in (38,49,100,101,102,50):
        keys.add(code)
        held.add(code)
    return False

key.connect('key-pressed',press)
key.connect('key-released',lambda ctrl,value,code,state: held.discard(code))
window.add_controller(key)
click = Gtk.GestureClick()
def count(index):
    counts[index] += 1
    return True

positions = []
def clicked(gesture, n, x, y):
    positions.append((round(x),round(y)))
    count(0)

click.connect('pressed',clicked)
click.connect('released',lambda *a: count(1))
window.add_controller(click)
wheel = Gtk.EventControllerScroll.new(Gtk.EventControllerScrollFlags.VERTICAL)
wheel.connect('scroll',lambda *a:count(2))
window.add_controller(wheel)
pause(1)
for i, text in enumerate(['① Esc で拒否','② Alt＋Shift＋Y で閲覧のみ','③ Alt＋Shift＋R で操作を許可',
                          '切断試験','停止試験','現地操作','スリープ状態','画面構成変更','ログアウト','許可取消','ロック試験']):
    label.set_label('LaterStep   遠隔操作の試験\n\n'+text)
    pause(.3 if auto else 1)
    session = request('CreateSession',v('(a{sv})',({'session_handle_token':v('s','test'+str(i))},)))['session_handle']
    request('SelectDevices',v('(oa{sv})',(session,{'types':v('u',3)})))
    request('SelectSources',v('(oa{sv})',(session,{'types':v('u',1),'cursor_mode':v('u',1)})))
    denied(session)
    result = request('Start',v('(osa{sv})',(session,'',{})),int(i==0))
    if i == 0:
        print('PASS denied')
        continue
    w,h = result['streams'][0][1]['size']
    print('stream',w,h,'devices',result.get('devices'))
    assert result['devices']==(0 if i==1 else 3)
    if i==1:
        denied(session)
        label.set_label('閲覧のみ   入力は許可されていません')
        pause(.3 if auto else 2)
    else:
        client.connect_input(connect(session))
        denied(session)
        pause(.25 if auto else 1.2)
        keys.clear()
        counts[:]=[0,0,0]
        if os.environ.get('LATERSTEP_REMOTE_IME_TEST')=='1':
            entry = Gtk.Entry()
            window.set_child(entry)
            entry.grab_focus()
            pause(1)
            for index in range(11):
                client.kana_step(index)
                pause(.3)
            wait_for(lambda:entry.get_text()=='日本語')
            print('PASS Japanese conversion')
            bus.call_sync(desktop,session,'org.freedesktop.portal.Session','Close',None,None,0,3000,None)
            client.finish_input(0)
            break
        client.demo(w//2,h//2)
        pause(.7)
        print('events',len(keys),counts)
        assert positions[-1]==(w//2+10,h//2-8), positions[-1]
        assert len(keys)==5 and not held and counts==[1,1,1]
        if not auto:
            label.set_label('遠隔操作の試験に合格しました\n\nこの画面をクリックして共有を停止してください')
            wait_for(lambda:session in closed,30)
            client.finish_input(0)
            print('PASS local stop')
            break
        client.hold()
        wait_for(lambda: 50 in keys and counts[0]==2)
    if i==3:
        client.finish_input(1)
        wait_for(lambda:session in closed)
    elif i in (5,6,7,8,9):
        wait_for(lambda:session in closed)
        client.finish_input(0)
    elif i in (4,10):
        os.kill(server,signal.SIGUSR1 if i==4 else signal.SIGUSR2)
        wait_for(lambda:session in closed)
        client.finish_input(0)
    else:
        bus.call_sync(desktop,session,'org.freedesktop.portal.Session','Close',None,None,0,3000,None)
        if i==2:
            client.finish_input(0)
    if i>=2:
        wait_for(lambda: not held and counts[1]==2)
    denied(session)
    print('PASS stage',i)
    pause(.3)
window.destroy()
print('PASS RemoteDesktop')
