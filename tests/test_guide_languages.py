"""Check navigation and command parity in the installation guides."""
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
GUIDES = (
    "docs/notes-0.4.7", "docs/install-0.4.7",
    "docs/notes-0.4.6", "docs/install-0.4.6",
    "docs/notes-0.4.5", "docs/install-0.4.5",
    "docs/notes-0.4.4", "docs/install-0.4.4",
    "docs/notes-0.4.3", "docs/install-0.4.3",
    "docs/notes-0.4.2", "docs/install-0.4.2",
    "docs/notes-0.4.1", "docs/install-0.4.1",
    "docs/install-0.3.4", "docs/notes-0.3.4",
    "docs/notes-0.4.0", "docs/install-0.4.0", "docs/remote-access",
    "README", "CHANGELOG", "docs/images/README", "docs/gdm", "docs/quickstart",
    "docs/install-0.3.1", "docs/notes-0.3.1",
    "docs/install-0.3.2", "docs/notes-0.3.2",
    "docs/install-0.3.3", "docs/notes-0.3.3",
    "docs/install-0.3.0", "docs/notes-0.3.0",
    "docs/install-0.2.10", "docs/notes-0.2.10",
    "docs/install-0.2.9", "docs/notes-0.2.9",
    "docs/install-0.2.8", "docs/notes-0.2.8",
    "docs/install-0.2.7", "docs/notes-0.2.7",
    "docs/install-0.2.6", "docs/notes-0.2.6",
    "docs/install-0.2.5", "docs/notes-0.2.5",
    "docs/install-0.2.4", "docs/notes-0.2.4",
    "docs/install-0.2.3", "docs/notes-0.2.3",
    "docs/install-0.2.2", "docs/notes-0.2.2",
    "docs/install-0.2.1", "docs/notes-0.2.1",
    "docs/install-0.2.0", "docs/update", "docs/rebuild", "docs/rebuild-debian", "docs/install-debian", "docs/signing",
    "docs/known-issues", "docs/notes-0.2.0", "docs/dockapp-api",
)
PAIRS = {
    ROOT / (stem + (".ja.md" if stem == "docs/quickstart" else ".md")):
    ROOT / (stem + ".en.md") for stem in GUIDES
}


class GuideLanguages(unittest.TestCase):
    def test_navigation(self):
        for ja, en in PAIRS.items():
            for page, other, switch in [(ja, en, "English"), (en, ja, "日本語")]:
                with self.subTest(page=page.name):
                    body = page.read_text()
                    self.assertIn(f"[{switch}]({other.name})", body)
                    if page == en:
                        self.assertNotRegex(body.replace("[日本語]", ""), r"[ぁ-んァ-ン一-龥]")
                    links = re.findall(r"\[([^\]]*)\]\(([^)]+)\)", body)
                    for label, url in links:
                        if "://" in url:
                            continue
                        name, _, fragment = url.partition("#")
                        target = (page.parent / name).resolve() if name else page
                        self.assertTrue(target.is_file(), url)
                        if label == switch:
                            self.assertEqual(target, other)
                        elif page == en and target.suffix == ".md":
                            self.assertIn(target, PAIRS.values(), url)
                        elif page == ja:
                            self.assertNotIn(target, PAIRS.values(), url)
                        if fragment:
                            titles = re.findall(r"^#+ (.+)$", target.read_text(), re.M)
                            anchors = [re.sub(r"[^\w -]", "", t.lower()).replace(" ", "-")
                                       for t in titles]
                            self.assertIn(fragment, anchors, url)

    def test_rebuild_and_update_cover_each_release(self):
        for guide in (ROOT / "docs").glob("install-0.*.*.md"):
            ext = ".en.md" if guide.name.endswith(".en.md") else ".md"
            for stem in ("rebuild", "update", "gdm"):
                self.assertIn(f"]({guide.name})", (guide.parent / (stem + ext)).read_text())

    def test_same_commands(self):
        for ja, en in PAIRS.items():
            with self.subTest(page=ja.name):
                def blocks(page):
                    text = page.read_text().split("## 配布者の手順")[0]
                    return re.findall(r"^```(.+?)^```", text, re.M | re.S)

                self.assertEqual(blocks(ja), blocks(en))

    def test_ubuntu_migration_guide_checks_target_before_install(self):
        for guide in (ROOT / "docs").glob("install-0.[34].*.md"):
            with self.subTest(page=guide.name):
                version = re.match(r"install-(0\.[34]\.\d+)\.", guide.name)[1]
                deb = f"laterstep-session_{version}_amd64.deb"
                commands = re.findall(r"^```bash\n(.+?)^```", guide.read_text(), re.M | re.S)
                check = next(block for block in commands if "ssh-keygen -Y verify" in block)
                self.assertIn(f"deb={deb}\n", check)
                self.assertIn(f'test "$(dpkg-deb -f "$deb" Version)" = {version}', check)
                self.assertIn('test "$(dpkg-deb -f "$deb" X-LaterStep-Platform)" = ubuntu-26.04', check)
                self.assertIn('test "$ID:$VERSION_ID:$(dpkg --print-architecture)" = ubuntu:26.04:amd64', check)
                self.assertIn(f"sudo apt install ./{deb}", "\n".join(commands[commands.index(check) + 1:]))

    def test_update_accepts_release_package(self):
        for path in (ROOT / "docs/update.md", ROOT / "docs/update.en.md"):
            pattern = re.search(r"deb=\$\(awk '\$2 ~ /([^/]+)/", path.read_text())[1]
            for guide in (ROOT / "docs").glob("install-0.*.*.md"):
                name = re.search(r"`(laterstep-session_[0-9.]+_amd64\.deb)`", guide.read_text())[1]
                self.assertRegex(name, pattern)
            self.assertRegex("laterstep-session_0.3.0_amd64.deb", pattern)
            self.assertRegex("laterstep-session_0.5.0_amd64.deb", pattern)
            for invalid in ("0.6.0", "0.5.0-rc.1", "0.5.01", "0.5.1234567890"):
                self.assertNotRegex(f"laterstep-session_{invalid}_amd64.deb", pattern)
            self.assertNotRegex("laterstep-session_0.2.2~local_amd64.deb", pattern)
