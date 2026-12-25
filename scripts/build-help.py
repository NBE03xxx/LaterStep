"""Build a self-contained handbook from a small Markdown subset, without a network."""
import base64
import html
from pathlib import Path
import re
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[1]
HELP = ROOT / "help"
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]["version"]
IMAGES = {"map": "quickstart.{lang}.svg", "launcher": "images/desktop{suffix}.png",
          "login": "images/gdm-login.{lang}.svg"}
TOKEN = re.compile(r"\*\*(.+?)\*\*|`([^`]+)`|\[([^]]+)\]\(#([a-z-]+)\)")


def render(lang):
    sections = []
    refs = set()

    def inline(match):
        bold, key, label, dest = match.groups()
        if bold:
            return f"<strong>{bold}</strong>"
        if key:
            return f"<kbd>{key}</kbd>"
        refs.add(dest)
        return f'<a href="#{lang}/{dest}">{label}</a>'

    source = (HELP / f"{lang}.md").read_text().replace("{{version}}", VERSION)
    for text in re.split(r"(?m)^# ", source)[1:]:
        title, body = text.strip().split("\n", 1)
        title, topic = re.fullmatch(r"(.+) \{#([a-z-]+)\}", title).groups()
        lines = [f'<article data-route="{lang}/{topic}" lang="{lang}"><h1>{html.escape(title)}</h1>']
        for block in body.strip().split("\n\n"):
            image = re.fullmatch(r"!\[([^]]+)\]\(([^)]+)\)", block)
            if image:
                alt, name = image.groups()
                path = ROOT / "docs" / IMAGES[name].format(lang=lang, suffix=".en" if lang == "en" else "")
                data = base64.b64encode(path.read_bytes()).decode()
                mime = "svg+xml" if path.suffix == ".svg" else "png"
                alt = html.escape(alt)
                lines.append(f'<figure><img alt="{alt}" src="data:image/{mime};base64,{data}"><figcaption>{alt}</figcaption></figure>')
                continue
            value = TOKEN.sub(inline, html.escape(block))
            if value.startswith("## "):
                lines.append(f"<h2>{value[3:]}</h2>")
            elif value.startswith("- "):
                items = value.splitlines()
                assert all(line.startswith("- ") for line in items)
                lines.append("<ul>" + "".join(f"<li>{line[2:]}</li>" for line in items) + "</ul>")
            else:
                lines.append(f"<p>{value}</p>")
        sections.append((topic, "".join(lines) + "</article>"))
    keys = [key for key, _ in sections]
    if not keys or keys[0] != "home" or len(keys) != len(set(keys)) or refs.difference(keys):
        raise ValueError(f"Invalid topics in {lang}: {refs.difference(keys)}")
    return keys, "\n".join(body for _, body in sections)


def build(output):
    keys, ja = render("ja")
    other, en = render("en")
    if keys != other:
        raise ValueError("The Japanese and English topics must match in order")
    page = (HELP / "index.html").read_text()
    for name, data in [("style", (HELP / "style.css").read_text()),
                       ("script", (HELP / "search.js").read_text()),
                       ("content", ja + "\n" + en), ("version", VERSION)]:
        page = page.replace("{{" + name + "}}", data)
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(page)
    print(f"{len(keys)} topics in each language: {output}")


if __name__ == "__main__":
    build(Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/help.html")
