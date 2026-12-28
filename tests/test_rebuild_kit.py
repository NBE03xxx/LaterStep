"""Checks for the source filtering used by the offline KMS rebuild."""
import csv
import io
from pathlib import Path
import runpy
import tarfile
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]
inspect_source = runpy.run_path(str(ROOT / "packaging/rebuild-kit.py"))["inspect_source"]


class RebuildKitTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.archive = self.root / "example-1.crate"

    def write(self, entries):
        with tarfile.open(self.archive, "w:gz") as archive:
            for name, data in entries:
                entry = tarfile.TarInfo(name)
                entry.size = len(data)
                archive.addfile(entry, io.BytesIO(data))

    def test_only_explicit_omissions(self):
        self.write([("example-1/LICENSE", b"keep\r\n"), ("example-1/test.dll", b"\0")])
        omitted = {"example-1/test.dll", "other-1/test.dll"}
        self.assertEqual(inspect_source(self.archive, self.root, omitted), (2, 1))
        self.assertEqual(omitted, {"other-1/test.dll"})
        reduced = self.root / "reduced/example-1"
        self.assertEqual((reduced / "LICENSE").read_bytes(), b"keep\r\n")
        self.assertFalse((reduced / "test.dll").exists())

    def test_unexpected_members(self):
        for name, data in [("example-1/binary", b"\0"), ("example-1/../escape", b"x"),
                           ("other-1/source", b"x"), ("/absolute", b"x")]:
            with self.subTest(name=name):
                self.write([(name, data)])
                with self.assertRaises(SystemExit):
                    inspect_source(self.archive, self.root, set())

    def test_inventory_matches_review(self):
        with (ROOT / "docs/cargo-audit.tsv").open() as src:
            kms = {(r["name"], r["version"]): (r["license"], r["sha256"])
                   for r in csv.DictReader(src, delimiter="\t") if r["scope"] == "kms"}
        excluded = (ROOT / "packaging/rebuild-exclude.txt").read_text().splitlines()
        self.assertEqual(len(excluded), len(set(excluded)))
        with (ROOT / "docs/rebuild-audit.tsv").open() as src:
            for row in csv.DictReader(src, delimiter="\t"):
                key = row["name"], row["version"]
                self.assertEqual(kms.pop(key), (row["license"], row["upstream_sha256"]))
                prefix = "-".join(key) + "/"
                count = sum(path.startswith(prefix) for path in excluded)
                self.assertEqual(count, int(row["omitted"]))
                self.assertLess(count, int(row["files"]))
                excluded = [path for path in excluded if not path.startswith(prefix)]
        self.assertFalse(kms)
        self.assertFalse(excluded)
