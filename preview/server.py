"""Single-use RDP endpoint for an existing session, never a login service."""
import cairo
import ctypes as ct
import errno
import os
import secrets
import signal
import socket
import subprocess as sp
import tempfile
import time
import sys
from pathlib import Path
import resource
import struct

local = len(sys.argv) in (4, 6) and sys.argv[1] == "--session"
if local:
    # Only the compositor owns the other endpoint. No bus, test token or
    # desktop configuration is consulted on this path.
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
    if ct.CDLL(None).prctl(1, signal.SIGKILL, 0, 0, 0) or os.getppid() != int(sys.argv[3]):
        raise SystemExit("Session closed")
    control = socket.socket(fileno=0)
    control.set_inheritable(False)
    if control.family != socket.AF_UNIX or control.type != socket.SOCK_DGRAM:
        raise SystemExit("Invalid session channel")
    pid, uid, _ = struct.unpack("3i", control.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12))
    if pid != os.getppid() or uid != os.getuid():
        raise SystemExit("Invalid session owner")
    home = Path(sys.argv[2])
    peer = ct.CDLL(str(Path(__file__).resolve().with_name("rdp.so")))
# begin preview only
elif os.environ.get("LATERSTEP_RDP_PREVIEW") == "1":
    from session import GLib, closed, connect, context, pause, request, v
    home = Path.home()
    if (home != Path(os.environ["XDG_RUNTIME_DIR"]) or
            not os.environ["WAYLAND_DISPLAY"].startswith("laterstep-")):
        raise SystemExit("Use the nested preview")
    peer = ct.CDLL("./target/phase62/rdp.so")
    state = home / "rdp-state"

# end preview only
else:
    raise SystemExit("Session channel required")
started = time.monotonic()


def record(message):
    if local:
        return
# begin preview only
    if not (message.startswith("phase=") and sys.stdout.isatty() and os.getenv("LATERSTEP_RESULT_FILE")):
        print(message, flush=True)
    if os.getenv("LATERSTEP_RESULT_FILE"):
        with open(os.environ["LATERSTEP_RESULT_FILE"], "a") as log:
            print(message, file=log)
# end preview only


def phase(name):
    record(f"phase={name} ms={int((time.monotonic()-started)*1000)}")


@ct.CFUNCTYPE(None, ct.c_char_p)
def trace(name):
# begin preview only
    if name == b"tls-ok" and not getattr(trace, "hidden", False) and sys.stdout.isatty() and os.getenv("LATERSTEP_RESULT_FILE"):
        trace.hidden = True
        # Hide the preceding OTP line and the authenticating status on a normal terminal.
        print("\033[2A\r\033[2K\n\033[2K", end="", flush=True)
# end preview only
    phase(name.decode("ascii"))


def status(value):
    if local:
        return
# begin preview only
    temp = state.with_suffix(".new")
    temp.write_text(value)
    temp.replace(state)
    record("rdp=" + value)
# end preview only


def first_request(listener, seconds=300):
    # An empty TCP availability check must not spend the single RDP attempt.
    deadline = time.monotonic() + seconds
    for _ in range(4):
        listener.settimeout(max(.001, deadline-time.monotonic()))
        conn, _ = listener.accept()
        phase("tcp")
        conn.settimeout(min(10, max(.001, deadline-time.monotonic())))
        try:
            if conn.recv(1, socket.MSG_PEEK):
                conn.setblocking(True)
                return conn
        except (ConnectionResetError, TimeoutError):
            pass
        conn.close()
        phase("tcp-empty")
    raise RuntimeError("no RDP request")


# begin preview only
def ports(direction, prefix):
    return [line for line in sp.check_output(["pw-link", direction], text=True).splitlines()
            if line.startswith(prefix)]


def stream(session, server, node, w, h):
    # This private graph has no session manager. Verify the node before linking.
    name = "LaterStep-" + str(server)
    info = sp.check_output(["pw-cli", "info", str(node)], text=True)
    if f'node.name = "{name}"' not in info:
        raise RuntimeError("unexpected video source")
    with sp.Popen(["gst-launch-1.0", "-q", "pipewiresrc", "autoconnect=false", "!",
                   "video/x-raw,format=RGBx", "!", "videoconvert", "!", "videoscale", "add-borders=false", "!",
                   f"video/x-raw,format=BGRx,width={w},height={h}", "!", "fdsink", "fd=1",
                   "sync=false"], stdout=sp.PIPE) as gst:
        try:
            for _ in range(80):
                src, dst = ports("-o", name+":"), ports("-i", "gst-launch-1.0:")
                if len(src) == len(dst) == 1:
                    sp.run(["pw-link", src[0], dst[0]], check=True)
                    break
                pause(.04)
            else:
                raise RuntimeError("video link failed")
            os.set_blocking(gst.stdout.fileno(), False)
            metrics = os.getenv("LATERSTEP_TEST_CHANGES") if os.getenv("LATERSTEP_PORTAL_TEST") == "1" else None
            frame = bytearray()
            limit = w*h*4
            deadline = time.monotonic()+5
            while session not in closed and peer.service() == 1:
                context.iteration(False)
                if session in closed or gst.poll() is not None:
                    break
                chunk = gst.stdout.read(limit-len(frame))
                if chunk:
                    frame.extend(chunk)
                else:
                    time.sleep(.005)
                if len(frame) == limit:
                    if not peer.paint(bytes(frame), limit):
                        raise RuntimeError("video transport failed")
                    if metrics:
                        counts = (ct.c_uint64 * 3)()
                        peer.paint_counts(counts)
                        temp = Path(metrics + ".tmp")
                        temp.write_text(" ".join(map(str, counts)))
                        temp.replace(metrics + ".counts")
                    frame.clear()
                    deadline = time.monotonic()+5
                if time.monotonic() > deadline:
                    raise RuntimeError("video timeout")
        finally:
            gst.terminate()


# end preview only
def waiting_screen(w, h, unattended):
    # Entirely local artwork. No portal, desktop pixels or input devices yet.
    surface = cairo.ImageSurface(cairo.FORMAT_RGB24, w, h)
    cr = cairo.Context(surface)

    def fill(x, y, width, height, color):
        cr.set_source_rgb(*(value/255 for value in color))
        cr.rectangle(x, y, width, height)
        cr.fill()

    def title(y, text, size, bold=False):
        cr.select_font_face("Noto Sans CJK JP", cairo.FONT_SLANT_NORMAL,
                            cairo.FONT_WEIGHT_BOLD if bold else cairo.FONT_WEIGHT_NORMAL)
        cr.set_font_size(size)
        cr.set_source_rgb(.95, .97, 1)
        x, _, width, *_ = cr.text_extents(text)
        cr.move_to((1280-width)/2-x, y)
        cr.show_text(text)

    fill(0, 0, w, h, (18, 32, 48))
    factor = min(w / 1280, h / 800)
    cr.translate((w - 1280 * factor) / 2, (h - 800 * factor) / 2)
    cr.scale(factor, factor)
    fill(160, 215, 960, 370, (33, 52, 73))
    fill(160, 215, 960, 64, (49, 85, 114))
    title(258, "LaterStep   /   Remote Desktop", 26, True)
# begin preview only
    if unattended:
        title(341, "今回限りの遠隔操作を開始します", 32, True)
        title(462, "Starting one-time remote control", 26)
        surface.flush()
        return bytes(surface.get_data())
# end preview only
    title(341, "接続先での許可を待っています", 32, True)
    title(397, "接続先の確認画面で、30秒以内に許可してください。", 22)
    title(462, "View  Alt + Shift + Y     /     Control  Alt + Shift + R", 26, True)
    title(529, "Waiting for local approval. Use the local console within 30 seconds.", 21)
    surface.flush()
    return bytes(surface.get_data())


# begin preview only
def permission(w, h):
    # The launcher supplies a single-use session token only for explicit opt-in.
    nonce = sys.stdin.readline(34).strip()
    token = "ls" + nonce if nonce else "rdp"
    pixels = waiting_screen(w, h, bool(nonce))
    if not peer.paint(pixels, len(pixels)):
        raise RuntimeError("waiting screen unavailable")
    phase("waiting-screen")
    status("permission")
    # Process transport events during approval while no input sender exists.
    def service_pending():
        if peer.service() == 1:
            return True
        phase("approval-disconnected")
        return False

    timer = GLib.timeout_add(15, service_pending)
    try:
        pause(1.2)
        session = request("CreateSession",v("(a{sv})",({"session_handle_token":v("s",token)},)))["session_handle"]
        request("SelectDevices",v("(oa{sv})",(session,{"types":v("u",3)})))
        request("SelectSources",v("(oa{sv})",(session,{"types":v("u",1),"cursor_mode":v("u",1)})))
        if not context.find_source_by_id(timer):
            raise RuntimeError("client disconnected before approval")
        phase("approval-requested")
        grant = request("Start",v("(osa{sv})",(session,"",{})))
        if not context.find_source_by_id(timer) or peer.service() != 1:
            raise RuntimeError("client disconnected during approval")
        return session, grant
    finally:
        if context.find_source_by_id(timer):
            GLib.source_remove(timer)


# end preview only
def session_stream(w, h, transport):
    import select

    image = waiting_screen(w, h, False)
    if not peer.paint(image, len(image)):
        raise RuntimeError("waiting screen unavailable")
    control.send(b"ASK")
    started_waiting = time.monotonic()
    deadline = started_waiting + 31
    # A client window can miss the first bitmap while it is being created.
    # Repeat only the generated notice, without restarting the approval timer.
    repeats = iter((1, 4))
    redraw_at = started_waiting + next(repeats)
    while not select.select([control], [], [], .015)[0]:
        if time.monotonic() >= deadline or peer.service() != 1:
            return
        scheduled = time.monotonic() >= redraw_at
        if scheduled or peer.needs_redraw():
            if not peer.paint_full(image, len(image)):
                raise RuntimeError("waiting screen redraw failed")
            if scheduled:
                redraw_at = started_waiting + next(repeats, float("inf"))
    data, fds, flags, _ = socket.recv_fds(control, 8, 2)
    if flags & (socket.MSG_CTRUNC | socket.MSG_TRUNC) or len(fds) not in (1, 2):
        raise RuntimeError("invalid grant")
    width, height = struct.unpack("=II", data)
    if not (0 < width <= 4096 and 0 < height <= 2160):
        raise RuntimeError("invalid output size")
    if not peer.arm_stop():
        raise RuntimeError("cannot prepare session stop")
    if len(fds) == 2 and not peer.bind_input(fds[1], width, height):
        raise RuntimeError("input unavailable")
    # The compositor owns the converter. The pipe closes on any revocation.
    video = fds[0]
    try:
        forward_video(video, w*h*4, transport)
    finally:
        os.close(video)
        # Only an explicit stop sends the solid frame. Allow a brief display
        # interval without servicing any input or reading another video frame.
        # The compositor independently enforces the helper's exit deadline.
        if peer.finish_stream():
            time.sleep(.2)


def forward_video(video, limit, transport):
    import select

    # Read directly into a reusable buffer. paint() is synchronous and
    # keeps its own copy of the last frame for damage tracking.
    frame = bytearray(limit)
    view = memoryview(frame)
    pixels = (ct.c_ubyte * limit).from_buffer(frame)
    used = 0
    deadline = time.monotonic()+5
    while peer.service() == 1:
        if time.monotonic() >= deadline:
            raise TimeoutError()
        # Wake immediately for network input. Keep a bounded timeout for
        # buffered TLS input, EIS and the compositor's stop signal.
        ready, _, _ = select.select([video, transport], [], [], .025)
        if video not in ready:
            continue
        count = os.readv(video, [view[used:]])
        if not count:
            return
        used += count
        if used == limit:
            if not peer.paint(pixels, limit):
                raise RuntimeError("video transport failed")
            used = 0
            deadline = time.monotonic()+5


def serve(tmp):
    password = secrets.token_hex(10)
    win = ct.CDLL("libwinpr3.so.3")
    digest = ct.create_string_buffer(16)
    if not win.winpr_InitializeSSL(0) or not win.NTOWFv1A(password.encode(),len(password),digest):
        raise RuntimeError("credential setup")
    sam, crt, pem = [tmp / f for f in ("sam", "cert.pem", "key.pem")]
    sam.write_text("laterstep:::"+digest.raw.hex()+":::\n")
    sp.run(["openssl","req","-x509","-newkey","rsa:3072","-nodes","-days","1",
            "-subj","/CN=localhost","-addext","subjectAltName=IP:127.0.0.1,DNS:localhost",
            "-sha256","-addext","basicConstraints=critical,CA:FALSE",
            "-addext","keyUsage=critical,digitalSignature,keyEncipherment",
            "-addext","extendedKeyUsage=serverAuth",
            "-keyout",pem,"-out",crt],check=True,stderr=sp.DEVNULL)
    sp.run(["openssl", "verify", "-trusted", crt, "-purpose", "sslserver",
            "-verify_hostname", "localhost", "-verify_ip", "127.0.0.1", crt],
           check=True, stdout=sp.DEVNULL)
    phase("certificate-ready")
    fingerprint = sp.check_output(["openssl","x509","-in",crt,"-noout","-fingerprint","-sha256"],
                                  text=True).strip().split("=")[1]
    with socket.socket() as listener:
        listener.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
        try:
            listener.bind(("127.0.0.1",43389))
        except OSError as error:
            if local and error.errno == errno.EADDRINUSE:
                raise SystemExit(21) from None
            raise
        listener.listen(1)
        status("waiting")
        # Dedicated local terminal or anonymous pipe to the regression client.
        if local:
            control.send((password + fingerprint.replace(":", "")).encode("ascii"))
# begin preview only
        elif os.environ.get("LATERSTEP_PORTAL_TEST") == "1" or os.getenv("LATERSTEP_RDP_PAIR") == "1":
            import base64
            print("CERT", base64.b64encode(crt.read_bytes()).decode(), flush=True)
            print("CONNECT",password,fingerprint,flush=True)
        elif sys.stdout.isatty():
            if not os.getenv("LATERSTEP_RESULT_FILE"):
                print("User: laterstep    One-time password:",password,flush=True)
            print("Certificate SHA256:",fingerprint.replace(":", ""),flush=True)
            print(sp.check_output(["openssl","x509","-in",crt,"-noout","-serial"],text=True).strip(),flush=True)
            if os.getenv("LATERSTEP_RESULT_FILE"):
                print("User: laterstep    One-time password:",password,flush=True)
        else:
            raise RuntimeError("Start from an interactive terminal")
# end preview only
        del password
        try:
            conn = first_request(listener)
        except TimeoutError:
            if local:
                raise SystemExit(20) from None
            raise
        # Only send additional progress messages to compositors that understand them.
        progress = local and os.environ.get("RDP_PROGRESS") == "1"
        if local:
            control.send(b"AUTH")
        status("authenticating")
        signal.alarm(180)
        w, h = map(int, sys.argv[4:6]) if local and len(sys.argv) == 6 else (1280, 800)
        if not (200 <= w <= 4096 and 200 <= h <= 2160 and w % 4 == 0):
            raise ValueError("unsupported video size")
        deadline = time.monotonic()+180
        for attempt in range(2):
            report = trace
# begin preview only
            drop = os.getenv("LATERSTEP_TEST_RDP_DROP")
            if (not local and os.getenv("LATERSTEP_PORTAL_TEST") == "1"
                    and (drop == "both" or (not attempt and drop == "1"))):
                # Isolated regression fixture only. Interrupt before login.
                probe = conn.dup()

                @ct.CFUNCTYPE(None, ct.c_char_p)
                def report(name):
                    trace(name)
                    if name == b"credssp-key" and probe.fileno() >= 0:
                        probe.shutdown(socket.SHUT_RD)
                        probe.close()
                        # Give the harness time to pause its own client.
                        phase("fixture-pause")
                        time.sleep(1)

# end preview only
            transport = conn.detach()  # FreeRDP owns the descriptor until disconnect.
            if not peer.start_peer(transport,bytes(crt),bytes(pem),bytes(sam),w,h,report):
                raise RuntimeError("peer setup")
            while time.monotonic() < deadline:
                result = peer.service()
                if result:
                    break
                time.sleep(.005)
            else:
                raise TimeoutError()
            if result > 0:
                break
            phase("handshake-ended")
            if attempt or not peer.discard_interrupted_peer():
                raise RuntimeError("RDP authentication or negotiation failed")
            phase("retry-window")
            # Do not renew the overall handshake budget when a client reconnects.
            remaining = min(90, deadline-time.monotonic())
            if remaining <= 0:
                raise TimeoutError()
            if progress:
                control.send(b"RETRY")
            print(f"Waiting up to {int(remaining)}s for one reconnect. Keep this window open.", flush=True)
            try:
                conn = first_request(listener, remaining)
            except TimeoutError:
                phase("retry-expired")
                raise
            phase("retry-connected")
            if progress:
                control.send(b"RESUME")
            print("Reconnecting with the same certificate. Verify the fingerprint again.", flush=True)
        signal.alarm(0)
    sam.unlink()
    if local:
        return session_stream(w, h, transport)
# begin preview only
    session, grant = permission(w, h)
    node, props = grant["streams"][0]
    logical_w,logical_h = props["size"]
    if not (0 < logical_w <= 4096 and 0 < logical_h <= 2160):
        raise RuntimeError("unsupported output size")
    if grant["devices"] == 3:
        if not peer.bind_input(connect(session),logical_w,logical_h):
            raise RuntimeError("input unavailable")
        status("control")
    elif not grant["devices"]:
        status("view")
    else:
        raise RuntimeError("unexpected devices")
    stream(session, int(os.environ["LATERSTEP_RDP_PID"]), node, w,h)
# end preview only


try:
    os.umask(0o077)
    with tempfile.TemporaryDirectory(dir=home) as directory:
        serve(Path(directory))
except TimeoutError:
    phase("timeout")
    if local:
        raise SystemExit(22) from None
    raise SystemExit("RDP wait expired. Start a new preview.") from None
except Exception:
    phase("failed")
    raise
finally:
    status("stopped")
