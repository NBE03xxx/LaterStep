"""API 1 discovery, permission checks, frame and shutdown tests."""
import os
from pathlib import Path
import runpy
import select
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
API = ROOT / "src/external_dockapp.py"
HOST = API.read_text() + "\n" + (ROOT / "src/dockapp_host.py").read_text()
discover = runpy.run_path(str(API))["discover_dockapps"]
INFO = '[DockApp]\nName="Toy"\nAPI=1\nExec="/usr/bin/python3 -I toy.py"\n'


class ExternalDockApp(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        env = patch.dict(os.environ, XDG_DATA_HOME=tmp.name, XDG_CONFIG_HOME=tmp.name)
        env.start()
        self.addCleanup(env.stop)
        self.folder = self.root / "laterstep/dockapps/toy"
        self.folder.mkdir(parents=True)
        self.manifest = self.folder / "dockapp.toml"
        self.manifest.write_text(INFO)
        self.script = self.folder / "toy.py"
        self.script.write_text("""
import os,sys
from pathlib import Path
assert 'DISPLAY' not in os.environ and 'WAYLAND_DISPLAY' not in os.environ
config=Path(os.environ['LATERSTEP_DOCKAPP_CONFIG'])
def draw(n):
    sys.stdout.buffer.write(bytes([n])*14400)
    sys.stdout.flush()
draw(1)
for s in sys.stdin:
    (config/'event').write_text(s)
    draw(2)
""")

    def launch(self, token):
        return subprocess.Popen([sys.executable, "-I", "-c", HOST, token], stdin=subprocess.PIPE,
                                stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)

    def test_discover_only(self):
        self.script.write_text("open('unexpected','w').close()")
        self.assertEqual(len(discover()), 1)
        self.assertFalse((self.folder / "unexpected").exists())
        for invalid in ["API=2", "API=true", "API=1.0", "API=1\nIcon='../bad'"]:
            self.manifest.write_text(INFO.replace("API=1", invalid))
            self.assertFalse(discover())
        for perm in ['PickColor="true"', 'Screen=true']:
            self.manifest.write_text(INFO+"[Permissions]\n"+perm)
            self.assertFalse(discover())

    def test_changed_or_crashed(self):
        token = next(iter(discover()))
        self.manifest.write_text(INFO+"[Permissions]\nPickColor=true")
        self.script.write_text("open('unexpected','w').close()")
        with self.launch(token) as p:
            self.assertNotEqual(p.wait(timeout=3), 0)
        self.assertFalse((self.folder / "unexpected").exists())
        self.script.write_text("raise SystemExit(3)")
        with self.launch(next(iter(discover()))) as p:
            self.assertNotEqual(p.wait(timeout=3), 0)

    def frame(self, p, value):
        self.assertTrue(select.select([p.stdout], [], [], 3)[0])
        self.assertEqual(p.stdout.read(14404), bytes([60,0,60,0]) + bytes([value])*14400)

    def test_events_and_stop(self):
        for picker in [False, True]:
            self.manifest.write_text(INFO + ("[Permissions]\nPickColor=true" if picker else ""))
            with self.launch(next(iter(discover()))) as p:
                self.frame(p, 1)
                p.stdin.write(bytes([255,0,10,31,255]) if picker else bytes([4,7]))
                p.stdin.flush()
                self.frame(p, 2)
                self.assertEqual((self.folder / "event").read_text(),
                                 "COLOR #0A1FFF\n" if picker else "CLICK 4 7\n")
                if not picker:
                    p.stdin.write(bytes([255,0,0,0,0]))
                p.stdin.close()
                self.assertEqual(p.wait(timeout=3)==0, picker)
