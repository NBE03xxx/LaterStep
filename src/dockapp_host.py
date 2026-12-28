"""Supervise one API 1 client. Only fixed-size frames reach the compositor."""
import select
import signal
import subprocess
import sys
import time


def supervise(client, picker):
    # RGB24 Cairo surfaces on little-endian Linux store four bytes per pixel.
    frame = bytearray()
    size = 60 * 60 * 4
    pending = bytearray()
    last = 0
    deadline = time.monotonic() + 8
    os.set_blocking(client.stdin.fileno(), False)
    while True:
        now = time.monotonic()
        if deadline and now >= deadline:
            raise TimeoutError
        readers = [0, client.stdout] if now >= last + .05 else [0]
        wait = (last + .05 - now) if len(readers) == 1 else (deadline - now if deadline else None)
        ready = select.select(readers, [], [], wait)[0]
        if 0 in ready:
            packet = os.read(0, 256)
            if not packet:
                return
            pending.extend(packet)
            while len(pending) >= 2:
                x, y = pending[:2]
                if x == 255:
                    if not picker:
                        raise ValueError
                    if len(pending) < 5:
                        break
                    line = "COLOR #" + pending[2:5].hex().upper()
                    del pending[:5]
                else:
                    line = f"CLICK {x} {y}"
                    del pending[:2]
                os.write(client.stdin.fileno(), (line + "\n").encode())
        if client.stdout in ready:
            chunk = os.read(client.stdout.fileno(), size - len(frame))
            if not chunk:
                raise EOFError
            frame.extend(chunk)
            if len(frame) == size:
                sys.stdout.buffer.write(b"\x3c\0\x3c\0" + frame)
                sys.stdout.buffer.flush()
                frame.clear()
                deadline = None
                last = time.monotonic()


def run_external(token):
    folder = dockapp_root() / token.split(":")[1]
    current, _, argv, _, pick = manifest(folder)
    if current != token:
        raise ValueError
    config = Path(os.getenv("XDG_CONFIG_HOME") or Path.home() / ".config") / "laterstep/dockapps" / folder.name
    config.mkdir(mode=0o700, parents=True, exist_ok=True)
    env = dict(os.environ, LATERSTEP_DOCKAPP_CONFIG=str(config), LATERSTEP_DOCKAPP_API="1")
    for key in ["DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET", "XAUTHORITY"]:
        env.pop(key, None)
    client = subprocess.Popen(argv, cwd=folder, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.DEVNULL, start_new_session=True)
    try:
        supervise(client, pick)
    finally:
        try:
            os.killpg(client.pid, signal.SIGTERM)
            try:
                client.wait(timeout=.3)
            except subprocess.TimeoutExpired:
                os.killpg(client.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        client.wait()


if __name__ == "__main__":
    run_external(sys.argv[1])
