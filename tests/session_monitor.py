"""Check sleep sequencing using fake event logs. Never invoke systemctl."""
from pathlib import Path
import runpy
import unittest
from unittest.mock import Mock, patch


monitor = runpy.run_path(str(Path(__file__).resolve().parents[1] / "scripts/session-monitor.py"))
verify = monitor["verify_auto"]
events = ["sleep=prepare locked=false", "lock=shielded",
          "sleep=shield-visible slept_ms=5000", "sleep=returned locked=true"]


class Sleep(unittest.TestCase):
    def test_sequence(self):
        verify(events, 5.001)
        for bad in (events[::-1], events[1:], events[:-1]):
            with self.assertRaises(SystemExit):
                verify(bad, 5.)
        with self.assertRaisesRegex(SystemExit, "late-shield"):
            verify(events, 1.)

    def test_launch(self):
        check = monitor["check_sleep"]
        for mode, manual in [("auto", True), ("lid", False), ("auto", False)]:
            cmd = Mock()
            before = ["DRM connected eDP-1"] + (["lock=shielded"] if manual else [])
            after = before + events + ["lock=surface"]
            logs = Mock(side_effect=[before, before, after, after, after, after + ["lock=unlocked"],
                                     after + ["lock=unlocked"]])
            with patch.dict(check.__globals__, state=logs, command=cmd, inhibited=lambda: True,
                            suspended_seconds=Mock(side_effect=[5., 10.])), \
                    patch("time.sleep"), patch("sys.argv", ["", "", "", "", "tty3"]), \
                    patch.object(Path, "read_text", return_value="tty3"):
                if manual:
                    with self.assertRaisesRegex(SystemExit, "cancelled"):
                        check(mode)
                else:
                    check(mode)
                self.assertEqual(cmd.call_count, int(mode == "auto" and not manual))


if __name__ == "__main__":
    unittest.main()
