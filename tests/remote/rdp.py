"""Test only a disposable desktop in a private Xvfb display."""
import os
import re
import signal
import socket
import subprocess
import tempfile
import time
from Xlib import X, display
from Xlib.ext import xtest


def check_log(path, password, fingerprint, output):
    with open(path) as source:
        lines = source.read().splitlines()
    assert lines and lines[-1] == "rdp=stopped"
    assert all(re.fullmatch(r"phase=[a-z-]+ ms=[0-9]+|rdp=[a-z]+", line) for line in lines)
    assert all(line in output for line in lines[lines.index("rdp=waiting")+1:])
    assert password not in output and fingerprint not in output


def exercise(screen, case, paired=False):
    result = os.path.join(os.environ["HOME"], case + ".log")
    env = dict(os.environ, LATERSTEP_FIXTURE_X11="1", LATERSTEP_RESULT_FILE=result)
    if paired:
        env["WAYLAND_DISPLAY"] = env.pop("LATERSTEP_TEST_HOST_SOCKET")
        env.pop("LATERSTEP_FIXTURE_X11", None)
        print("試験窓で" + ("無人接続を選択して待ち受けてください。" if case == "once" else
              "チェックを入れずに待ち受け、許可画面で Alt＋Shift＋R を押して離してください。"), flush=True)
    if case in ("once", "password") and not paired:
        env["LATERSTEP_TEST_ONCE"] = "1"
    measure = case == "disconnect"
    if measure:
        import metrics
        assert not metrics.listening()
        env["LATERSTEP_TEST_CHANGES"] = result + ".start"
    reconnect = case in ("retry", "retry-twice", "retry-reject")
    if reconnect:
        env["LATERSTEP_TEST_RDP_DROP"] = "both" if case == "retry-twice" else "1"
    server = subprocess.Popen(["bash", "scripts/remote-preview.sh", "rdp-pair" if paired else "rdp-test"],
                              stdout=subprocess.PIPE, stderr=subprocess.DEVNULL if paired else None,
                              env=env, text=True, start_new_session=True)
    client = None
    try:
        for line in server.stdout:
            if line.startswith("CONNECT "):
                _, password, fingerprint = line.split()
                break
        else:
            raise RuntimeError("No listener")
        if not re.fullmatch(r"[0-9a-f]{20}", password) or not re.fullmatch(
                r"(?:[0-9A-F]{2}:){31}[0-9A-F]{2}", fingerprint):
            raise RuntimeError("Invalid credentials format")
        if measure:
            assert metrics.listening() == ["127.0.0.1"]
            metrics.sample(server, None, "waiting", screen)
        if case == "domain":
            with socket.create_connection(("127.0.0.1", 43389), timeout=3):
                pass
        pin = fingerprint.replace(":", "").lower()
        args = ["/v:127.0.0.1:43389", "/u:laterstep",
                "/cert:deny" if case == "certificate" else "/cert:fingerprint:sha256:" + pin,
                "/size:1280x800", "/f", "-clipboard", "/audio-mode:none"]
        if case == "domain":
            args.append("/d:TESTHOST")
        else:
            args.extend(["/sec:tls" if case == "tls-only" else "/sec:nla", "-gfx"])
        if case in ("16", "24", "15"):
            args.append("/bpp:" + case)
        if case == "size":
            args.remove("/f")
            args[args.index("/size:1280x800")] = "/size:1920x1080"

        def launch(reject=False):
            proc = subprocess.Popen(["xfreerdp", "/args-from:stdin"], stdin=subprocess.PIPE,
                                    stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, text=True)
            proc.stdin.write("\n".join([*args, "/p:" + ("wrong" if reject else password)])+"\n")
            proc.stdin.close()
            return proc

        def wait_for(marker, count=1):
            limit = time.monotonic() + 8
            while time.monotonic() < limit:
                with open(result) as source:
                    if source.read().count("phase=" + marker + " ") >= count:
                        return
                time.sleep(.02)
            raise AssertionError(marker)

        client = launch(reject=case == "password")
        if reconnect:
            wait_for("fixture-pause")
            client.send_signal(signal.SIGSTOP)
            wait_for("retry-window")
            client.kill()
            client.wait(timeout=5)
            if case == "retry":
                # A fresh connection arriving after the original five-second window.
                time.sleep(6)
            client = launch(reject=case == "retry-reject")
            if case == "retry-twice":
                wait_for("fixture-pause", 2)
                client.send_signal(signal.SIGSTOP)
                wait_for("failed")
                client.kill()
            if case != "retry":
                client.wait(timeout=10)
                log = server.communicate(timeout=8)[0]
                check_log(result, password, fingerprint, log)
                phases = re.findall(r"^phase=([a-z-]+) ", log, re.M)
                assert phases.count("retry-window") == phases.count("retry-connected") == 1
                assert phases.count("tls-ok") == phases.count("handshake-ended") == 2
                assert "nla-ok" not in phases and "activated" not in phases
                assert "rdp=permission" not in log and "failed" in phases
                if case == "retry-twice":
                    assert phases.count("nla-read-ended") == 2
                else:
                    assert "nla-integrity" in phases[phases.index("retry-connected"):]
                print("PASS", case, "stopped without another retry or approval")
                return
        if case in ("password", "tls-only", "certificate"):
            assert client.wait(timeout=15) != 0
            log = server.communicate(timeout=8)[0]
            assert "rdp=authenticating" in log and "rdp=permission" not in log
            phases = re.findall(r"^phase=([a-z-]+) ", log, re.M)
            print(case, phases, flush=True)
            assert "retry-window" not in phases
            assert "nla-ok" not in phases and "activated" not in phases
            assert "negotiation" in phases
            assert ("tls-start" in phases) == (case != "tls-only")
            if case == "password":
                assert "nla-next" in phases
                assert "nla-integrity" in phases and "nla-rejected" in phases
            else:
                assert "nla-first" not in phases
            check_log(result, password, fingerprint, log)
            print("PASS", case, "rejected before permission")
            return
        for color in ("725531", "996633", "3366cc", "558833"):
            end = time.monotonic() + (38 if paired else 12)
            while True:
                pixel = screen.screen().root.get_image(320,250,1,1,X.ZPixmap,0xffffffff).data[:3]
                tolerance = 7 if case in ("15", "16") else 0
                if all(abs(a-b) <= tolerance for a,b in zip(pixel, bytes.fromhex(color))):
                    break
                assert time.monotonic()<end and client.poll() is None, (case, color, pixel.hex())
                time.sleep(.01 if measure else .05)
            if measure and color in ("3366cc", "558833"):
                print("click" if color == "3366cc" else "key",
                      f"to observed color={(time.monotonic()-event_time)*1000:.0f}ms", flush=True)
            if color == "996633":
                if case == "restore":
                    # Only the disposable client's Xvfb display, never the host.
                    root = screen.screen().root
                    windows = [v for v in root.query_tree().children
                               if v.get_attributes().map_state == X.IsViewable
                               and "xfreerdp" in (v.get_wm_class() or ())]
                    assert len(windows) == 1
                    windows[0].unmap()
                    screen.sync()
                    wait_for("output-paused")
                    windows[0].map()
                    screen.sync()
                    wait_for("output-resumed")
                    wait_for("output-redrawn")
                xtest.fake_input(screen, X.MotionNotify, x=270, y=230)
                screen.sync()
                time.sleep(.25)
                event_time = time.monotonic()
                xtest.fake_input(screen, X.ButtonPress, 1)
                xtest.fake_input(screen, X.ButtonRelease, 1)
            if color == "3366cc":
                event_time = time.monotonic()
                xtest.fake_input(screen, X.KeyPress, 38)
                xtest.fake_input(screen, X.KeyRelease, 38)
            screen.sync()
        time.sleep(.25)
        if measure:
            assert not metrics.listening()
            metrics.sample(server, client, "idle", screen, path=env["LATERSTEP_TEST_CHANGES"])
            with open(env["LATERSTEP_TEST_CHANGES"], "x"):
                pass
            for _ in range(3):
                processes = metrics.sample(server, client, "changing", screen, seconds=30, path=env["LATERSTEP_TEST_CHANGES"])
            start = time.monotonic()
            client.kill()
            client.wait(timeout=5)
        elif paired:
            print("緑の PASS が出ました。試験窓内をクリックして停止してください。", flush=True)
            client.wait(timeout=60)
        else:
            client.terminate()
            client.wait(timeout=5)
        log = server.communicate(timeout=8)[0]
        phases = re.findall(r"^phase=([a-z-]+) ", log, re.M)
        if measure:
            print(f"disconnect cleanup={time.monotonic()-start:.2f}s", flush=True)
            assert "retry-window" not in phases and "share stopped:" in log
            metrics.stopped(processes)
        if paired:
            assert "share stopped: local pointer" in log
        else:
            print(case, phases, flush=True)
        assert ("portal=unattended" in log) == (case == "once")
        assert ("portal=permission" in log) == (case != "once")
        assert ("tcp-empty" in phases) == (case == "domain")
        assert "credssp-key" in phases and "credssp-login" in phases
        assert "nla-second-sent" in phases
        assert phases.index("activated") < phases.index("waiting-screen") < phases.index("approval-requested")
        if case == "size":
            assert "size-adjusted" in phases
        expected = {"16": "bitmap-rgb-sixteen", "15": "bitmap-rgb-fifteen", "24": "bitmap-rgb"}
        assert expected.get(case, "bitmap-planar") in phases
        phases = [name for name in phases if not name.startswith(("credssp-", "bitmap-"))
                  and name not in ("nla-second-sent", "size-adjusted")]
        if case == "retry":
            assert phases.count("retry-connected") == 1
            assert phases.count("retry-window") == 1 and phases.count("nla-ok") == 1
            assert phases.count("negotiation") == 2 and phases.count("activated") == 1
            phases = phases[phases.index("retry-window")+1:]
        start = phases.index("negotiation")
        assert phases[start:start+9] == ["negotiation", "tls-start", "tls-ok", "nla-start",
                                        "nla-first", "nla-next", "nla-ok", "mcs", "activated"]
        check_log(result, password, fingerprint, log)
        assert all(marker in log for marker in ("rdp=control","fixture=click","fixture=key","rdp=stopped"))
        print("PASS authenticated stream, pointer, keyboard and disconnect")
    finally:
        if client and client.poll() is None:
            client.kill()
            client.wait()
        if server.poll() is None:
            os.killpg(server.pid, signal.SIGTERM)
            server.wait(timeout=6)


paired = os.environ.get("LATERSTEP_XVFB_TEST") == "pair"
if not __debug__ or (not paired and os.environ.get("LATERSTEP_XVFB_TEST") != "rdp"):
    raise SystemExit("Use scripts/check-rdp.sh")
with tempfile.TemporaryDirectory(dir="/dev/shm") as work:
    os.environ.update(HOME=work, XDG_CONFIG_HOME=work, XDG_RUNTIME_DIR=work, XDG_CACHE_HOME=work)
    screen = display.Display()
    cases = ("once", "normal") if paired else (
        "tls-only", "certificate", "password", "once", "normal", "domain",
        "retry", "retry-twice", "retry-reject", "size", "16", "24", "15", "restore")
    if not paired and os.getenv("LATERSTEP_TEST_METRICS") == "1":
        cases = ("disconnect", "normal")
    for case in cases:
        exercise(screen, case, paired)
    if paired:
        print("PASS one-time access, local stop and approval reset")
