"""Exercise the guest wake handshake without running QEMU or suspending a host."""
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import unittest


class WakeTest(unittest.TestCase):
    def run_events(self, *events):
        with tempfile.TemporaryDirectory() as tmp, socket.socket(socket.AF_UNIX) as server:
            path = tmp + "/qmp"
            server.bind(path)
            server.listen()
            server.settimeout(5)
            log = Path(tmp, "kernel")
            log.write_text("reboot: Power down\n")
            with subprocess.Popen(
                [sys.executable, Path(__file__).with_name("vm_wake.py"), path, log],
                env=dict(os.environ, LATERSTEP_VM_WAKE_MS="500", LATERSTEP_VM_SLEEP_CYCLES="1"),
                stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
            ) as process:
                try:
                    client, _ = server.accept()
                    with client, client.makefile("rb") as stream:
                        client.settimeout(5)
                        client.sendall(b'{"QMP":{}}\n')
                        self.assertEqual(json.loads(stream.readline())["execute"], "qmp_capabilities")
                        client.sendall(b"".join(json.dumps({"event": e}).encode() + b"\n" for e in events))
                        if events[0] == "SUSPEND":
                            self.assertEqual(json.loads(stream.readline())["execute"], "system_wakeup")
                        if events == ("SUSPEND", "WAKEUP"):
                            self.assertEqual(json.loads(stream.readline())["execute"], "quit")
                            # The helper closes immediately after quit and expects no reply.
                        stdout, stderr = process.communicate(timeout=5)
                        return process.returncode, stdout, stderr
                finally:
                    if process.poll() is None:
                        process.kill()

    def test_resume(self):
        code, out, err = self.run_events("SUSPEND", "WAKEUP")
        self.assertEqual(code, 0, err)
        self.assertIn("guest-suspended\nguest-wakeup\n", out)
        self.assertGreaterEqual(int(out.split("interval-ms=")[1]), 500)

    def test_missing_suspend(self):
        code, _, err = self.run_events("WAKEUP")
        self.assertNotEqual(code, 0)
        self.assertIn("WAKEUP without SUSPEND", err)

    def test_duplicate_suspend(self):
        code, _, err = self.run_events("SUSPEND", "SUSPEND")
        self.assertNotEqual(code, 0)
        self.assertIn("Duplicate SUSPEND", err)


if __name__ == "__main__":
    unittest.main()
