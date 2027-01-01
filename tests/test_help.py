"""Offline manual structure and links. No browser or GTK required."""
import ast
from html.parser import HTMLParser
from pathlib import Path
import runpy
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]


class Pages(HTMLParser):
    def __init__(self):
        super().__init__()
        self.routes = []
        self.links = []
        self.assets = []

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if tag == "article":
            self.routes.append(attrs["data-route"])
        if tag == "a" and "href" in attrs:
            self.links.append(attrs["href"])
        if "src" in attrs:
            self.assets.append(attrs["src"])


class HandbookTest(unittest.TestCase):
    def test_build(self):
        with tempfile.TemporaryDirectory() as work:
            target = Path(work) / "help.html"
            runpy.run_path(str(ROOT / "scripts/build-help.py"))["build"](target)
            html = target.read_text()
        pages = Pages()
        pages.feed(html)
        self.assertEqual(len(set(pages.routes)), 66)
        self.assertEqual(len(pages.routes), 66)
        for link in pages.links:
            self.assertIn(link, {"#" + key for key in pages.routes})
        self.assertEqual(len(pages.assets), 6)
        self.assertTrue(all(url.startswith("data:image/") for url in pages.assets))
        self.assertIn("default-src 'none'", html)
        self.assertNotIn("{{", html)
        tree = ast.parse((ROOT / "src/preferences.py").read_text())
        mapping = next(ast.literal_eval(node.value) for node in tree.body
                       if isinstance(node, ast.Assign) and node.targets[0].id == "HELP_TOPICS")
        self.assertEqual(len(set(mapping.values())), 20)
        for lang in ("en", "ja"):
            self.assertEqual({key for key in pages.routes if key.startswith(lang + "/settings-")},
                             {lang + "/settings-" + key for key in mapping.values()})
            for key in ("home", "pins", "settings-remote"):
                self.assertIn(lang + "/" + key, pages.routes)

    def test_portal_without_uri_fragment(self):
        # A sandboxed browser may receive the file without its URL fragment.
        from unittest.mock import patch, Mock
        import sys
        with tempfile.TemporaryDirectory() as work:
            path = Path(work) / "help.html"
            runpy.run_path(str(ROOT / "scripts/build-help.py"))["build"](path)
            repo = Mock()
            repo.GLib.get_user_cache_dir.return_value = work
            with patch.dict(sys.modules, {"gi": Mock(), "gi.repository": repo}):
                helper = runpy.run_path(str(ROOT / "packaging/laterstep-help"))
            for route in ("ja/settings-appearance/light", "en/pins/dark",
                          "ja/settings-remote/dark", "en/settings-remote/light"):
                copy = helper["portal_page"](path, route)
                self.assertIn(f'data-start="{route}"', copy.read_text())
                self.assertEqual(copy.stat().st_mode & 0o077, 0)
                self.assertEqual(copy.stat().st_ino, helper["portal_page"](path, route).stat().st_ino)
            self.assertEqual(helper["portal_page"](path, "ja/unknown/light"), path)
            self.assertNotIn("data-start=", path.read_text())
