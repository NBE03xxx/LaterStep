"""No power operations. Feed only synthetic lock and suspend markers."""
from pathlib import Path
from contextlib import redirect_stdout
from io import StringIO
import runpy
from tempfile import TemporaryDirectory
from unittest.mock import Mock, patch
import unittest

module = runpy.run_path(str(Path(__file__).resolve().parents[1] / "scripts/sleep-repeat.py"))
check = module["check"]


class RepeatTest(unittest.TestCase):
    def setUp(self):
        self.log = []
        for offset in (10000, 17000, 24000):
            self.log.extend(["lock=shielded", "lock=surface", "lock=presented",
                             "sleep=prepare locked=true", f"sleep=shield-visible slept_ms={offset}",
                             "sleep=returned locked=true", "lock=unlocked"])

    def test_observation(self):
        with TemporaryDirectory() as temp:
            proc = Path(temp) / "proc"
            proc.mkdir()
            (proc / "fd").mkdir()
            (proc / "smaps_rollup").write_text("Pss: 512 kB\nRss: 1024 kB\n")
            log = Path(temp) / "log"
            log.touch()
            actions = iter([None, 0, None, 7, None, 14, None, "exit"])

            def advance(_):
                action = next(actions)
                if action == "exit":
                    proc.rename(proc.with_name("gone"))
                elif action is not None:
                    with log.open("a") as stream:
                        print(*self.log[action:action+7], sep="\n", file=stream)

            output = StringIO()
            with (patch("time.sleep", advance),
                  patch("time.monotonic", side_effect=range(0, 100, 3)),
                  patch.dict(check.__globals__, sleep_clock=Mock(side_effect=[10, 31])),
                  redirect_stdout(output)):
                module["observe"](proc, log)
            self.assertEqual(output.getvalue().count("pss_kib=512"), 4)
            self.assertEqual(output.getvalue().count("suspended_s=7.00"), 3)

    def test_three(self):
        self.assertEqual(check(self.log, 10, 31), [7, 7, 7])

    def test_surface_after_presentation(self):
        self.log[1], self.log[2] = self.log[2], self.log[1]
        self.assertEqual(check(self.log, 10, 31), [7, 7, 7])

    def test_missing_or_duplicate(self):
        for log in (self.log[:-1], self.log[7:], self.log * 2):
            with self.assertRaises(ValueError):
                check(log, 10, 31)

    def test_unlocked_return(self):
        self.log[5] = "sleep=returned locked=false"
        with self.assertRaises(ValueError):
            check(self.log, 10, 31)

    def test_unlock_before_return(self):
        self.log[5], self.log[6] = self.log[6], self.log[5]
        with self.assertRaises(ValueError):
            check(self.log, 10, 31)

    def test_missing_sleep(self):
        for before, after in ((10, 24), (5, 31)):
            with self.assertRaises(ValueError):
                check(self.log, before, after)
        self.log[11] = self.log[4]
        with self.assertRaises(ValueError):
            check(self.log, 10, 31)


if __name__ == "__main__":
    unittest.main()
