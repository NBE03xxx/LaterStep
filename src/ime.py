"""IBus panel for a private LaterStep bus. Never connect to a host panel."""
import os
import base64
import subprocess
import time

import gi

gi.require_version("IBus", "1.0")
from gi.repository import GLib, IBus

MODES = ("Direct", "Hiragana", "Katakana", "HalfWidthKatakana", "WideLatin", "Latin")


class Panel(IBus.PanelService):
    mode = None
    focus = None

    def do_focus_in(self, path):
        if path != self.focus:
            print("focus", flush=True)
        self.focus = path

    def do_set_cursor_location(self, x, y, w, h):
        if self.focus:
            print("absolute", x, y, w, h, flush=True)

    def do_set_cursor_location_relative(self, x, y, w, h):
        if self.focus:
            print("relative", x, y, w, h, flush=True)

    def do_register_properties(self, props):
        index = 0
        while (prop := props.get(index)) is not None:
            if prop.get_key() == "InputMode":
                self.do_register_properties(prop.get_sub_props())
            self.do_update_property(prop)
            index += 1

    def do_update_property(self, prop):
        key = prop.get_key()
        if key.startswith("InputMode.") and prop.get_state() == IBus.PropState.CHECKED:
            mode = key.split(".", 1)[1]
            if mode in MODES:
                self.mode = mode
                print("mode", mode, flush=True)

    def do_update_lookup_table(self, table, visible):
        if not visible or not table.get_number_of_candidates():
            self.do_hide_lookup_table()
            return
        size = max(1, table.get_page_size())
        cursor = table.get_cursor_pos()
        start = cursor // size * size
        rows = []
        for i in range(start, min(start + size, table.get_number_of_candidates(), start + 10)):
            value = table.get_candidate(i).get_text()
            rows.append(" ".join(value[:80].split()))
        print("page", cursor - start, *rows, sep="\t", flush=True)

    def do_hide_lookup_table(self):
        print("hide", flush=True)

    def do_focus_out(self, path):
        if self.focus == path:
            self.focus = None
            print("blur", flush=True)
            self.do_hide_lookup_table()

    def select(self, bus, mode):
        if mode == self.mode or not self.focus:
            return
        # Mozc 2.29 ignores activation of InputMode.Direct. Use the
        # explicit off engine and leave it before the next conversion.
        current = bus.get_global_engine()
        if current and current.get_name() == "mozc-off":
            if not bus.set_global_engine("mozc-on"):
                return
        if mode == "Direct":
            bus.set_global_engine("mozc-off")
        else:
            self.property_activate("InputMode." + mode, IBus.PropState.CHECKED)


def serve(daemon):
    for _ in range(200):
        if daemon.poll() is not None:
            raise RuntimeError("IBus startup failed")
        if os.path.exists(os.environ["IBUS_ADDRESS"].removeprefix("unix:path=")) and os.path.exists(IBus.get_socket_path()):
            break
        time.sleep(0.025)
    IBus.init()
    bus = IBus.Bus.new()
    if not bus.is_connected():
        raise RuntimeError("IBus unavailable")
    panel = Panel(connection=bus.get_connection(), object_path=IBus.PATH_PANEL)
    if bus.request_name(IBus.SERVICE_PANEL, 4) != 1:
        raise RuntimeError("IBus panel unavailable")
    loop = GLib.MainLoop()
    bus.connect("disconnected", lambda *_: loop.quit())
    if not bus.set_global_engine("mozc-jp"):
        raise RuntimeError("Mozc unavailable")

    context = None
    pending = bytearray()
    epoch = None
    revision = None

    def message(number, action, value="", pos=0):
        encoded = base64.b64encode(value.encode()).decode("ascii")
        print("text", number, action, pos, encoded, flush=True)

    def deliver(number, action, text, pos=0, visible=True):
        # libibus checks the signal argument after Python callbacks return.
        # Keep the GI wrapper alive until that emission is complete.
        GLib.idle_add(lambda obj: False, text)
        message(number, action, text.get_text() if visible else "", pos)

    def begin(number):
        ctx = bus.create_input_context("laterstep")
        ctx.set_capabilities(IBus.Capabilite.FOCUS | IBus.Capabilite.PREEDIT_TEXT |
                             IBus.Capabilite.SURROUNDING_TEXT)
        ctx.connect("commit-text", lambda _, text: deliver(number, "commit", text))
        def delete(ctx, offset, count):
            if revision is not None and number == epoch:
                print("text", number, "delete", revision, offset, count, flush=True)
        ctx.connect("delete-surrounding-text", delete)
        ctx.set_client_commit_preedit(True)
        ctx.connect("update-preedit-text-with-mode", lambda _, text, pos, visible, mode:
                    deliver(number, "preedit", text, pos, visible))
        ctx.connect("hide-preedit-text", lambda _: message(number, "preedit"))
        ctx.focus_in()
        return ctx

    def receive(fd, condition):
        nonlocal context, epoch, revision
        commands = os.read(fd, 4096)
        if not commands:
            loop.quit()
            return False
        pending.extend(commands)
        while b"\n" in pending:
            line, _, rest = pending.partition(b"\n")
            pending[:] = rest
            op, *args = line.decode("ascii").split()
            if op == "mode":
                panel.select(bus, MODES[int(args[0])])
            elif op == "begin":
                epoch = args[0]
                revision = None
                context = begin(epoch)
            elif op == "end" and context:
                revision = None
                context.reset()
                context.focus_out()
                context = None
            elif op == "around" and context:
                revision = args[-1]
                value = base64.b64decode(args[2]).decode() if len(args) > 3 else ""
                context.set_surrounding_text(IBus.Text.new_from_string(value),
                                             int(args[0]), int(args[1]))
            elif op == "reconvert" and context:
                # PRIMARY has no surrounding offsets. The client replaces its
                # own selection on composition. Never delete adjacent text.
                revision = None
                value = base64.b64decode(args[0]).decode()
                context.set_surrounding_text(IBus.Text.new_from_string(value), len(value), 0)
                context.process_key_event(IBus.KEY_Henkan, 92, 0)
                context.process_key_event(IBus.KEY_Henkan, 92, int(IBus.ModifierType.RELEASE_MASK))
            elif op == "rect" and context:
                context.set_cursor_location_relative(*map(int, args))
            elif op == "key" and context:
                used = context.process_key_event(*map(int, args))
                print("text", epoch, "ack", int(used), flush=True)
        return True

    GLib.io_add_watch(0, GLib.PRIORITY_DEFAULT, GLib.IO_IN | GLib.IO_HUP, receive)
    # Qt reads the address file relative to its own XDG_CONFIG_HOME.
    print("address", IBus.get_socket_path(), flush=True)
    print("ready", flush=True)
    loop.run()


if __name__ == "__main__":
    address = os.environ["IBUS_ADDRESS"]
    with subprocess.Popen(
        ["/usr/bin/ibus-daemon", "--single", "--emoji-extension=disable", "--address=" + address],
        stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL
    ) as daemon:
        try:
            serve(daemon)
        finally:
            daemon.terminate()
            try:
                daemon.wait(timeout=2)
            except subprocess.TimeoutExpired:
                daemon.kill()
