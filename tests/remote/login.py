"""Disposable nested desktop. Never control the user's display or login."""
import os
from pathlib import Path
import signal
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
desktop = os.environ.get("LS_DESKTOP_CHECK") == "1"


quality = os.getenv("LS_QUALITY_CHECK") == "1"


def desktop_trial(client, root):
    print("共有元で Alt＋Shift＋R を押して離し、別の RDP 窓で操作してください。", flush=True)
    deadline = time.monotonic() + 240
    reported = set()
    while client.poll() is None:
        # Only test modes and the three disposable fixtures, never user input.
        for marker, label in (("control", "遠隔操作を許可"), ("view", "閲覧のみ。操作試験には再接続が必要です。"),
                              ("opened-Dock", "ZZDock 起動"), ("opened-Clip", "ZZClip 起動"),
                              ("opened-Launcher", "ZZLauncher 起動"), ("opened-Terminal", "Ptyxis / Bash 起動")):
            if marker not in reported and (root / marker).is_file():
                print("RDP 試験", label, flush=True)
                reported.add(marker)
        if time.monotonic() >= deadline:
            print("RDP 試験の4分が経過しました。接続を終了します。", flush=True)
            client.terminate()
            try:
                client.wait(timeout=3)
            except sp.TimeoutExpired:
                client.kill()
                client.wait()
            return
        time.sleep(.2)
    print("RDP 終了", client.returncode, flush=True)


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
            modes = ["cancel", "deny", "view", "timeout", "control", "keyboard", "disconnect", "view", "lock"]
    if desktop or quality:
        modes = ["control"]
    for mode in modes:
        if mode == "view" and not settings and not manual:
            # Reset the fixture after control, so a leaked grant changes the test colour.
            keys(host, 72)
            color(host, "996633")
        print("試験", mode, flush=True)
        if settings:
            time.sleep(1)
            if desktop:
                print("画質を選択してください。待受開始後は共有元で Alt＋Shift＋R を押し、RDP 窓で操作します。", flush=True)
            step("「接続を待ち受ける」を押してください。", 475, 240)
        else:
            local("試験窓にフォーカスを合わせ、 Alt＋Shift＋F8 を押してください。", 64, 50, 74)
        data = relay.recv(100)
        assert 84 < len(data) <= 93
        size = data[84:].decode()
        data = data[:84]
        if quality:
            assert size == os.environ["LS_VIDEO_SIZE"], size
        if manual and desktop:
            print("転送サイズ", size, flush=True)
        if mode == "cancel":
            keys(host, 64, 50, 39)
            time.sleep(.5)
            assert not list(root.glob("laterstep-rdp-*"))
            print("PASS cancel")
            continue
        if settings and not desktop:
            time.sleep(5 if manual else 1)
            if mode == "deny" and not manual:
                click(host, 640, 490)  # Hide the nine-row connection card.
                time.sleep(.6)
                click(host, 475, 240)
                time.sleep(.5)
        if settings and not manual and mode == "control":
            # Exercise the exported endpoint and username. Supply the one-use
            # credentials and pinned fingerprint only via the private pipe.
            import runpy
            profile = root / "LaterStep.rdp"
            runpy.run_path("src/remote_page.py")["save_rdp_profile"](profile, (1280, 800))
            args = [str(profile)]
        else:
            args = ["/v:127.0.0.1:43389", "/u:laterstep", "/size:" + size, "-clipboard"]
        args += ["/p:"+data[:20].decode(), "/cert:fingerprint:sha256:"+data[20:].decode().lower(),
                 "/f", "/audio-mode:none", "/sec:nla", "-gfx"]
        client_env = os.environ.copy()
        if desktop and manual:
            args.remove("/f")
            args += ["/t:LaterStep RDP 0.4.6", "-grab-keyboard"]
            client_env.update(DISPLAY=os.environ["LS_CLIENT_DISPLAY"], XAUTHORITY=os.environ["LS_CLIENT_AUTH"])
        client = sp.Popen(["xfreerdp", "/args-from:stdin"], stdin=sp.PIPE, env=client_env,
                          stdout=sp.DEVNULL, stderr=sp.DEVNULL)
        try:
            client.stdin.write(("\n".join(args)+"\n").encode())
            client.stdin.close()
            if quality:
                from quality import measure
                measure(server, client, host, client_screen, keys, color)
                continue
            if desktop:
                if manual:
                    desktop_trial(client, root)
                else:
                    color(client_screen, "725531")
                    time.sleep(.8)
                    from shell_check import approve_and_switch, exercise
                    approve_and_switch(host)
                    exercise(client_screen, host, click, keys, root)
                    client.wait(timeout=8)
                    print("PASS desktop", flush=True)
                continue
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
                elif mode == "lock":
                    # Only this disposable compositor. Never unlock or send credentials.
                    assert not manual
                    server.send_signal(signal.SIGUSR2)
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
            if not manual and not settings and mode in ("view", "control", "keyboard", "lock"):
                # Distinguish the final RDP bitmap from the black Xvfb root
                # that appears when the client window has already closed.
                color(client_screen, "202020", 3)
                print("PASS solid stop frame", mode, flush=True)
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
    if manual and desktop:
        grant = "    video = fds[0]"
        assert source.count(grant) == 1
        source = source.replace(grant, grant + '''
    (Path.home().parent / ("control" if len(fds) == 2 else "view")).touch()''')
    line = '        control.send((password + fingerprint.replace(":", "")).encode("ascii"))'
    assert source.count(line)==1
    (tree/"rdp/server.py").write_text(source.replace(line,line+'''
            with socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM) as pair:
                pair.sendto((password + fingerprint.replace(":", "") + "x".join(sys.argv[4:6])).encode("ascii"),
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
    if desktop:
        from shell_check import prepare
        prepare()
    if quality:
        assert not manual and root == Path.home()
        config = root / "config/laterstep"
        config.mkdir(parents=True, exist_ok=True)
        (config / "appearance.ini").write_text("[RemoteAccess]\nQuality=" + env["LS_QUALITY_PRESET"] + "\n")
        env["LATERSTEP_SCALE"] = env["LS_SOURCE_SCALE"]
    server = sp.Popen([tree/"laterstep"], env=env)
    fixture = None
    try:
        for _ in range(150):
            if (root/"laterstep-0").is_socket():
                break
            assert server.poll() is None
            time.sleep(.05)
        if not settings and not desktop:
            if quality:
                output = host.screen().root
                output.query_tree().children[-1].configure(width=host.screen().width_in_pixels,
                                                            height=host.screen().height_in_pixels)
                host.sync()
                time.sleep(.5)
            fixture = sp.Popen(["/usr/bin/python3", "tests/remote/fixture.py"],
                           env=dict(env, WAYLAND_DISPLAY="laterstep-0", GDK_BACKEND="wayland"))
        time.sleep(1.5)
        if host:
            host.set_input_focus(host.screen().root.query_tree().children[-1], X.RevertToParent, X.CurrentTime)
            host.sync()
            if not settings and not desktop:
                color(host, "996633")
        run(server, relay, root)
    finally:
        for proc in (fixture, server):
            if proc:
                proc.terminate()
                proc.wait(timeout=5)
