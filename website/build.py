"""Makes the website from docs, README.md and index.md: python -I website/build.py <new folder>

It needs mdBook. The pages keep the links that work on GitHub: this points them to the page on the website, or to
GitHub for a file that is not on it. It stops at a link to a file or heading that does not exist.
"""

import html.parser
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile

GITHUB = "https://github.com/Chri5thian/labor-scope-firmware"
HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent
PAGES = {page: page.name for page in (ROOT / "docs").glob("*.md")}
PAGES |= {HERE / "index.md": "index.md", ROOT / "README.md": "project.md"}


def link(page, src, match):
    target, _, heading = match[1].partition("#")
    if not target or re.match(r"\w+:", target):
        return match[0]
    file = (page.parent / target).resolve()
    if not file.exists():
        sys.exit(f"{page.name}: there is no {target}")
    if file in PAGES:
        new = PAGES[file]
    elif file.suffix in (".png", ".jpg"):
        shutil.copy(file, src)
        new = file.name
    else:
        kind = "tree" if file.is_dir() else "blob"
        new = f"{GITHUB}/{kind}/main/{file.relative_to(ROOT).as_posix()}"
    return f"]({new}{'#' + heading if heading else ''})"


class Page(html.parser.HTMLParser):
    def __init__(self, file):
        super().__init__()
        self.ids, self.links = set(), set()
        self.feed(file.read_text(encoding="utf-8"))

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        self.ids.add(attrs.get("id"))
        to = attrs.get("src" if tag == "img" else "href") or "x:"
        if tag in ("a", "img") and not re.match(r"\w+:", to):
            self.links.add(to)


def check(site):
    pages = {PAGES[page][:-2] + "html" for page in PAGES}
    pages = {name: Page(site / name) for name in pages}
    for name, page in pages.items():
        for href in page.links:
            file, _, heading = href.partition("#")
            other = pages.get(file or name)
            if heading not in other.ids if other and heading else not (site / file).exists():
                sys.exit(f"{name}: there is no {href}")


site = pathlib.Path(sys.argv[1]).resolve()
if site.exists():
    sys.exit(f"{site} exists already, and mdBook would empty it.")
with tempfile.TemporaryDirectory() as folder:
    book = pathlib.Path(folder)
    shutil.copytree(HERE / "theme", book / "theme")
    shutil.copy(HERE / "book.toml", book)
    src = book / "src"
    src.mkdir()
    shutil.copy(HERE / "SUMMARY.md", src)
    for page, name in PAGES.items():
        text = re.sub(r"\]\(([^)\s]+)\)", lambda m, page=page: link(page, src, m), page.read_text(encoding="utf-8"))
        (src / name).write_text(text, encoding="utf-8")
    subprocess.run(["mdbook", "build", book, "--dest-dir", site], check=True)
check(site)
