"""Test the read-only Dropbox fallback with a disposable local socket."""
import os
import runpy
import socket
import tempfile
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

from gi.repository import GLib

with tempfile.TemporaryDirectory() as home, patch.dict(os.environ, HOME=home):
    root = Path(home) / ".dropbox"
    root.mkdir()
    (root / "dropbox.pid").write_text("1")
    bridge = runpy.run_path("src/tray.py")
    fallback = bridge["Dropbox"]()
    messages = []
    env = fallback.refresh.__globals__
    env["send"] = lambda *args: messages.append(args)
    real_open = open

    def fake_open(path):
        if path == "/proc/1/comm":
            import io
            return io.StringIO("dropbox\n")
        return real_open(path)

    env["open"] = fake_open
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as server:
        server.bind(fallback.path)
        server.listen(1)
        server.settimeout(2)
        fallback.refresh()
        assert messages == [("item", 0, "Dropbox", "dropbox", "", 0)]
        fallback.request("42")
        client, _ = server.accept()
        with client, client.makefile("rb") as stream:
            assert stream.readline() == b"get_dropbox_status\n"
            assert stream.readline() == b"done\n"
            client.sendall(b"ok\nstatus\tIdle\ndone\n")
        loop = GLib.MainLoop()
        GLib.timeout_add(25, lambda: True if fallback.pending else loop.quit())
        GLib.timeout_add_seconds(2, loop.quit)
        loop.run()
        assert messages[-1] == ("menu", "42", 0, "off", "Idle")
        env["items"]["native"] = SimpleNamespace(dropbox=True)
        fallback.refresh()
        assert messages[-1] == ("remove", 0)
        env["items"].clear()
        env["hidden"].add("dropbox-client-*")
        fallback.refresh()
        assert not fallback.visible
        env["hidden"].clear()
        fallback.refresh()
        assert fallback.visible
        (root / "dropbox.pid").unlink()
        fallback.refresh()
        assert not fallback.visible
print("PASS Dropbox status, native priority, visibility and exit")
