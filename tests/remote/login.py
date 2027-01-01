"""Disposable nested desktop. Never control the user's display or login."""
import os
from pathlib import Path
import socket
import subprocess as sp
import tempfile
import time
from Xlib import X, display
from Xlib.ext import xtest

assert __debug__ and os.environ["LS_SESSION_CHECK"] == "1"
client_screen = display.Display()
manual = "LS_LOCAL_HOST" in os.environ
if not manual:
    client_auth = os.environ["XAUTHORITY"]
    os.environ["XAUTHORITY"] = os.environ["LS_TEST_AUTH"]
host = None if manual else display.Display(os.environ["LS_TEST_DISPLAY"])
if not manual:
    os.environ["XAUTHORITY"] = client_auth
build = Path(os.environ.get("LS_SESSION_BUILD", "target/phase642")).resolve()


def keys(screen, *codes):
    for key in codes:
        xtest.fake_input(screen, X.KeyPress, key)
    for key in reversed(codes):
        xtest.fake_input(screen, X.KeyRelease, key)
    screen.sync()


def click(screen, x=270, y=230, button=1):
    xtest.fake_input(screen, X.MotionNotify, x=x, y=y)
    screen.sync()
    time.sleep(.25)
    xtest.fake_input(screen, X.ButtonPress, button)
    xtest.fake_input(screen, X.ButtonRelease, button)
    screen.sync()


def color(screen, expected, timeout=10):
    end = time.monotonic()+timeout
    while time.monotonic()<end:
        pixel = screen.screen().root.get_image(320, 250, 1, 1, X.ZPixmap, 0xffffffff).data[:3]
        if pixel.hex() == expected:
            return
        time.sleep(.05)
    raise AssertionError((expected, pixel.hex()))


def local(action, *codes):
    if manual:
        print(action, flush=True)
    elif codes:
        keys(host, *codes)
    else:
        click(host)


settings = os.environ.get("LS_SETTINGS_CHECK") == "1"


def step(message, x, y):
    if manual:
        print(message, flush=True)
    else:
        click(host, x, y)


def check_settings(client, mode):
    # The desktop is already running. Exercise only the local consent UI.
    if mode == "deny":
        step("画面中央の「拒否」をクリックしてください。", 640, 460)
    else:
        view = mode == "view"
        step("「閲覧のみ」を選んでください。" if view else "「閲覧とマウス・キーボード操作」を選んでください。",
             640, 400 if view else 430)
        end = time.monotonic()+32
        while True:
            pixel = client_screen.screen().root.get_image(320,250,1,1,X.ZPixmap,0xffffffff).data[:3]
            if pixel.hex() != "725531":
                break
            assert client.poll() is None and time.monotonic()<end
            time.sleep(.05)
        time.sleep(1)
        assert client.poll() is None
        if view:
            step("設定画面の「待受・共有を停止」を押してください。", 475, 240)
        else:
            step("Dock の「操作 ×」をクリックして終了してください。", 1245, 88)


def run(server, relay, root):
    modes = ["deny", "view", "control"]
    if not manual:
        if settings:
            modes.append("view")
        else:
            modes = ["cancel", "deny", "view", "timeout", "control", "keyboard", "disconnect", "view"]
    for mode in modes:
        if mode == "view" and not settings and not manual:
            # Reset the fixture after control, so a leaked grant changes the test colour.
            keys(host, 72)
            color(host, "996633")
        print("試験", mode, flush=True)
        if settings:
            time.sleep(1)
            step("「接続を待ち受ける」を押してください。", 475, 240)
        else:
            local("試験窓にフォーカスを合わせ、 Alt＋Shift＋F8 を押してください。", 64, 50, 74)
        data = relay.recv(100)
        assert len(data) == 84
        if mode == "cancel":
            keys(host, 64, 50, 39)
            time.sleep(.5)
            assert not list(root.glob("laterstep-rdp-*"))
            print("PASS cancel")
            continue
        if settings:
            time.sleep(5 if manual else 1)
            if mode == "deny" and not manual:
                click(host, 640, 460)
                time.sleep(.6)
                click(host, 475, 240)
                time.sleep(.5)
        if settings and not manual and mode == "control":
            # Exercise the exported endpoint and username. Supply the one-use
            # credentials and pinned fingerprint only via the private pipe.
            import runpy
            profile = root / "LaterStep.rdp"
            runpy.run_path("src/remote_page.py")["save_rdp_profile"](profile)
            args = [str(profile)]
        else:
            args = ["/v:127.0.0.1:43389", "/u:laterstep", "/size:1280x800", "-clipboard"]
        args += ["/p:"+data[:20].decode(), "/cert:fingerprint:sha256:"+data[20:].decode().lower(),
                 "/f", "/audio-mode:none", "/sec:nla", "-gfx"]
        client = sp.Popen(["xfreerdp", "/args-from:stdin"], stdin=sp.PIPE,
                          stdout=sp.DEVNULL, stderr=sp.DEVNULL)
        try:
            client.stdin.write(("\n".join(args)+"\n").encode())
            client.stdin.close()
            color(client_screen, "725531")
            time.sleep(.5)
            color(client_screen, "725531", .3)
            if mode == "timeout":
                start = time.monotonic()
            if settings:
                check_settings(client, mode)
            elif mode == "deny":
                local("許可画面で Esc を押してください。", 9)
            elif mode != "timeout":
                view = mode == "view"
                local("許可画面で Alt＋Shift＋" + ("Y" if view else "R") + " を押して離してください。",
                      64, 50, 29 if view else 27)
                color(client_screen, "996633" if mode not in ("keyboard", "disconnect") else "558833", 32)
                if mode == "keyboard":
                    keys(host, 38)
                elif mode == "disconnect":
                    client.kill()
                else:
                    time.sleep(.4)
                    if view:
                        click(client_screen, button=3)
                        time.sleep(.4)
                        color(client_screen, "996633", .3)
                    click(client_screen)
                    if not view:
                        color(client_screen, "3366cc")
                    keys(client_screen, 38)
                    time.sleep(.6)
                    color(client_screen, "996633" if view else "558833")
                    if view:
                        local("青いままなら Alt＋Shift＋S で停止してください。", 64, 50, 39)
                    else:
                        local("緑の PASS を確認したら試験窓をクリックしてください。")
            client.wait(timeout=40 if mode=="timeout" or manual else 6)
            if mode == "timeout":
                print("approval wait seconds", round(time.monotonic()-start, 2), flush=True)
                assert 27 <= time.monotonic()-start <= 33
            time.sleep(.5)
            assert server.poll() is None and not list(root.glob("laterstep-rdp-*"))
            print("PASS", mode, flush=True)
        finally:
            if client.poll() is None:
                client.kill()
                client.wait()


def package_check(root, installed):
    # Run the actual, unmodified helper, then repeat without the add-on.
    with tempfile.TemporaryDirectory(dir=build) as folder:
        tree = Path(folder)
        os.link(build/"laterstep", tree/"laterstep")
        if installed:
            (tree/"rdp").symlink_to(build/"rdp", target_is_directory=True)
        env = dict(os.environ, DISPLAY=os.environ["LS_TEST_DISPLAY"],
                   XAUTHORITY=os.environ["LS_TEST_AUTH"], LATERSTEP_RDP_SESSION="1")
        proc = sp.Popen([tree/"laterstep"], env=env)
        try:
            time.sleep(2)
            assert proc.poll() is None
            host.set_input_focus(host.screen().root.query_tree().children[-1], X.RevertToParent, X.CurrentTime)
            host.sync()
            assert not list(root.glob("laterstep-rdp-*"))
            keys(host, 64, 50, 74)
            time.sleep(2)
            assert bool(list(root.glob("laterstep-rdp-*"))) == installed
            if installed:
                keys(host, 64, 50, 39)
                time.sleep(.5)
                assert not list(root.glob("laterstep-rdp-*"))
            assert proc.poll() is None
            print("PASS package", "start/stop" if installed else "absent", flush=True)
        finally:
            proc.terminate()
            proc.wait(timeout=5)


if not manual and not settings and "LS_SESSION_BUILD" in os.environ:
    for installed in (True, False):
        package_check(Path(os.environ["XDG_RUNTIME_DIR"]), installed)


with tempfile.TemporaryDirectory(dir=build) as folder, socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM) as relay:
    root = Path(os.environ["XDG_RUNTIME_DIR"])
    tree = Path(folder)
    # Only a throwaway copy feeds the paired Xvfb client. Keep the real
    # session helper free of test hooks and never persist the credentials.
    os.link(build/"laterstep", tree/"laterstep")
    (tree/"rdp").mkdir()
    os.link(build/"rdp/rdp.so", tree/"rdp/rdp.so")
    source = (build/"rdp/server.py").read_text()
    relay.bind(str(tree/"pair"))
    relay.settimeout(70 if manual else 10)
    line = '        control.send((password + fingerprint.replace(":", "")).encode("ascii"))'
    assert source.count(line)==1
    (tree/"rdp/server.py").write_text(source.replace(line,line+'''
            with socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM) as pair:
                pair.sendto((password + fingerprint.replace(":", "")).encode("ascii"),
                            str(Path(__file__).parents[1]/"pair"))'''))
    os.environ.update(GTK_A11Y="none", LATERSTEP_OUTPUTS="1", LATERSTEP_SCALE="1",
                      LATERSTEP_RDP_SESSION="1", LS_SESSION_FIXTURE="1")
    env = os.environ.copy()
    if manual:
        env.pop("DISPLAY")
        env["WAYLAND_DISPLAY"] = env["LS_LOCAL_HOST"]
    else:
        env["DISPLAY"] = env["LS_TEST_DISPLAY"]
        env["XAUTHORITY"] = env["LS_TEST_AUTH"]
    if settings:
        env.update(LATERSTEP_LOCALE_TEST="1", LATERSTEP_LOCALE_PAGE="remote")
    server = sp.Popen([tree/"laterstep"], env=env)
    fixture = None
    try:
        for _ in range(150):
            if (root/"laterstep-0").is_socket():
                break
            assert server.poll() is None
            time.sleep(.05)
        if not settings:
            fixture = sp.Popen(["/usr/bin/python3", "tests/remote/fixture.py"],
                           env=dict(env, WAYLAND_DISPLAY="laterstep-0", GDK_BACKEND="wayland"))
        time.sleep(1.5)
        if host:
            host.set_input_focus(host.screen().root.query_tree().children[-1], X.RevertToParent, X.CurrentTime)
            host.sync()
            if not settings:
                color(host, "996633")
        run(server, relay, root)
    finally:
        for proc in (fixture, server):
            if proc:
                proc.terminate()
                proc.wait(timeout=5)
