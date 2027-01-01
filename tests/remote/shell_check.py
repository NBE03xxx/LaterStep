"""Exercise a disposable desktop through the actual RDP client."""
import os
from pathlib import Path
import time
from Xlib import X
from Xlib.ext import xtest


def prepare():
    assert os.environ["LS_SESSION_CHECK"] == "1"
    assert Path(os.environ["HOME"]) == Path(os.environ["XDG_RUNTIME_DIR"])
    apps = Path(os.environ['XDG_DATA_HOME'])/'applications'
    config = Path(os.environ['XDG_CONFIG_HOME'])/'laterstep'
    apps.mkdir(parents=True, exist_ok=True)
    config.mkdir(parents=True, exist_ok=True)
    if os.access("/usr/bin/ptyxis", os.X_OK):
        # No user systemd manager in the disposable runtime. Let the Ptyxis
        # agent use its direct spawn path, never the host session's bus.
        home = Path(os.environ["HOME"])
        tools = home / "terminal-bin"
        tools.mkdir()
        (home / "terminal.rc").write_text(
            ': > "$HOME/opened-Terminal"\n'
            'trap \': > "$HOME/closed-Terminal"\' EXIT\n')
        (apps / "org.gnome.Ptyxis.desktop").write_text(
            "[Desktop Entry]\nType=Application\nName=Terminal\nName[ja]=端末\n"
            "Icon=org.gnome.Ptyxis\nCategories=System;TerminalEmulator;\n"
            f"Path={home}\nExec=/usr/bin/env PATH={tools} /usr/bin/ptyxis --standalone "
            "-- /usr/bin/env PATH=/usr/local/bin:/usr/bin:/bin "
            f"/bin/bash --noprofile --rcfile {home}/terminal.rc\n")
    pins = ['4 org.laterstep.ControlCenter']
    for scope, name in [('4', 'Dock'), ('0', 'Clip'), ('0', 'Launcher')]:
        app = 'org.laterstep.ZZ' + name
        (apps/(app+'.desktop')).write_text(
            '[Desktop Entry]\nType=Application\nName=ZZ'+name+'\nIcon=utilities-terminal\n'
            'Categories=Utility;\nExec=/usr/bin/python3 "'+
            str(Path(__file__).resolve())+'" '+name+'\n')
        if name != 'Launcher':
            pins.append(scope + ' ' + app)
    (config/'pins').write_text('\n'.join(pins)+'\n')


def approve_and_switch(host):
    # Reproduce a viewer taking focus before the host receives key-up.
    assert not os.getenv("LS_LOCAL_HOST") and host is not None
    window = host.get_input_focus().focus
    chord = (64, 50, 27)
    for key in chord:
        xtest.fake_input(host, X.KeyPress, key)
    host.sync()
    time.sleep(.4)
    host.set_input_focus(host.screen().root, X.RevertToParent, X.CurrentTime)
    host.sync()
    time.sleep(.2)
    for key in reversed(chord):
        xtest.fake_input(host, X.KeyRelease, key)
    host.sync()
    host.set_input_focus(window, X.RevertToParent, X.CurrentTime)
    host.sync()


def exercise(client, host, click, keys, root):
    # Two disposable X servers, neither connected to the user's desktop.
    assert not os.getenv("LS_LOCAL_HOST") and host is not None

    def pixel(x, y, screen=client):
        return screen.screen().root.get_image(x, y, 1, 1, X.ZPixmap, 0xffffffff).data[:3]

    def wait(label, condition):
        until = time.monotonic() + 6
        while not condition():
            assert time.monotonic() < until, label
            time.sleep(.06)
        print("PASS", label, flush=True)

    def opened(name):
        return (root / ("opened-" + name)).exists()

    def move(x, y):
        xtest.fake_input(client, X.MotionNotify, x=x, y=y)
        client.sync()
        time.sleep(.12)

    def drag(x, y, dx, dy):
        move(x, y)
        xtest.fake_input(client, X.ButtonPress, 1)
        client.sync()
        time.sleep(.2)
        for i in range(1, 5):
            move(x + dx * i // 4, y + dy * i // 4)
        xtest.fake_input(client, X.ButtonRelease, 1)
        client.sync()

    wait("shared screen", lambda: pixel(320, 250) != bytes.fromhex("725531"))
    time.sleep(.8)
    wall = pixel(915, 510)
    assert wall == pixel(300, 204) == pixel(220, 170) and wall != bytes(3)
    click(client, 260, 155, 3)
    wait("background menu", lambda: pixel(300, 204) != wall)
    # Lock and power must leave the same menu open. Do not select a power action.
    for y in (440, 470):
        click(client, 350, y)
        time.sleep(.3)
        assert pixel(300, 204) != wall and pixel(600, 470) == wall
    keys(client, 64, 50, 39)
    time.sleep(.3)
    assert pixel(300, 204) != wall
    click(client, 350, 260)
    wait("search from menu", lambda: pixel(684, 160) != wall)
    keys(client, 9)
    wait("dismiss launcher", lambda: pixel(684, 160) == wall)
    click(client, 1245, 35)
    wait("mixer", lambda: pixel(760, 80) != wall)
    click(client, 760, 282)
    time.sleep(.4)
    assert pixel(760, 80) != wall
    keys(client, 9)
    wait("dismiss center", lambda: pixel(760, 80) == wall)
    click(client, 1245, 35, 3)
    wait("mixer context menu", lambda: pixel(1090, 85) != wall)
    keys(client, 9)
    wait("dismiss mixer menu", lambda: pixel(1090, 85) == wall)
    click(client, 1245, 102)
    wait("Dock launch", lambda: opened("Dock") and pixel(220, 170) != wall)
    time.sleep(.4)
    drag(210, 123, 240, 0)
    wait("window move", lambda: pixel(220, 170) == wall and pixel(570, 220) != wall)
    for label, x, y, dx, dy, px, py in [
        ("top edge", 550, 108, 0, -60, 550, 67),
        ("top right", 749, 108, 120, -60, 820, 67),
        ("right edge", 749, 205, 120, 0, 820, 210),
        ("bottom right", 749, 347, 120, 80, 820, 390),
        ("bottom edge", 550, 347, 0, 80, 550, 390),
        ("bottom left", 350, 347, -100, 80, 290, 390),
        ("left edge", 350, 205, -100, 0, 290, 210),
        ("top left", 350, 108, -100, -60, 290, 67),
    ]:
        # A corner resize can repaint the two edges in different updates.
        wait("background before " + label, lambda: pixel(px, py) == wall)
        drag(x, y, dx, dy)
        wait("grow " + label, lambda: pixel(px, py) != wall)
        drag(x + dx, y + dy, -dx, -dy)
        wait("shrink " + label, lambda: pixel(px, py) == wall)
    click(client, 696, 127)
    wait("maximize button", lambda: pixel(915, 510) != wall)
    keys(client, 64, 76)
    wait("unmaximize", lambda: pixel(915, 510) == wall and pixel(570, 220) != wall)
    click(client, 660, 127)
    wait("minimize button", lambda: pixel(570, 220) == wall)
    click(client, 34, 765)
    wait("restore from running icon", lambda: pixel(570, 220) != wall)
    keys(client, 64, 76)
    wait("Alt F10", lambda: pixel(915, 510) != wall)
    keys(client, 64, 76)
    wait("restore size", lambda: pixel(915, 510) == wall)
    keys(client, 64, 75)
    wait("Alt F9", lambda: pixel(570, 220) == wall)
    click(client, 34, 765)
    wait("restore again", lambda: pixel(570, 220) != wall)
    click(client, 731, 127)
    wait("close button", lambda: pixel(570, 220) == wall)
    (root / "opened-Dock").unlink()
    click(client, 1245, 102)
    wait("relaunch after close", lambda: opened("Dock") and pixel(220, 170) != wall)
    click(client, 32, 102)
    wait("Clip launch", lambda: opened("Clip"))
    time.sleep(.5)
    keys(client, 133)
    wait("Super", lambda: pixel(915, 510) != wall)
    for code in (61, 52, 52, 46, 36):  # / zzl Enter
        keys(client, code)
        time.sleep(.18)
    wait("launch search result", lambda: opened("Launcher"))
    time.sleep(.6)
    # GTK draws the previous close button. The settings title is drawn by LaterStep.
    click(client, 1245, 35, 3)
    wait("reopen mixer menu", lambda: pixel(1090, 85) != wall)
    click(client, 1090, 108)
    wait("settings title", lambda: pixel(210, 59) != wall)
    # Keep four windows open so the next cascade would put the bottom
    # of an 80x24 terminal outside the shared output and block input.
    if (root / "terminal.rc").exists():
        click(client, 1245, 35, 3)
        wait("terminal menu", lambda: pixel(1090, 85) != wall)
        click(client, 1090, 170)
        wait("Ptyxis shell", lambda: opened("Terminal"))
        time.sleep(.5)
        keys(client, 37, 40)  # Ctrl+D in the disposable shell
        wait("Ptyxis keyboard and shell exit", lambda: (root / "closed-Terminal").exists())
        time.sleep(.4)
    click(client, 1075, 59)
    wait("close settings button", lambda: pixel(210, 59) == wall)
    click(client, 890, 173, 3)
    wait("menu before stop", lambda: pixel(955, 199) != wall)
    keys(host, 64, 50, 39)
    wait("menu cleared on stop", lambda: pixel(955, 199, host) == wall)


if __name__ == '__main__':
    import gi
    import sys
    gi.require_version("Gtk","4.0")
    from gi.repository import Gtk, GLib
    name = sys.argv[1]
    assert os.environ["LS_SESSION_CHECK"] == "1"
    assert os.environ["WAYLAND_DISPLAY"].startswith("laterstep-")
    Gtk.Settings.get_default().set_property("gtk-decoration-layout", ":minimize,maximize,close")
    window = Gtk.Window(title="ZZ" + name)
    window.set_default_size(400, 240)
    window.set_child(Gtk.Label(label="LaterStep   •   "+name))
    loop = GLib.MainLoop()
    window.connect("close-request", lambda *args: loop.quit())
    window.present()
    (Path(os.environ["XDG_RUNTIME_DIR"]) / ("opened-" + name)).touch()
    loop.run()
