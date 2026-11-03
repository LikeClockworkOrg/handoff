"""Builds the pages on likeclockwork.org: LikeClockwork's home page from site/likeclockwork/, and
Handoff's page and docs from site/handoff/ and docs/.

    python site/build.py preview <dir>   whole pages to open or inspect locally (<dir>/index.html,
                                         <dir>/docs/<slug>/index.html, <dir>/home/index.html,
                                         <dir>/home/products/index.html), with the files beside them
    python site/build.py wp <dir>        the content of each WordPress page (<dir>/page.html,
                                         <dir>/docs/<slug>.html, <dir>/home.html,
                                         <dir>/products.html), for scripts/deploy-site.sh

Needs markdown-it-py and mdit-py-plugins (scripts/deploy-site.sh makes a virtual environment with
them): CommonMark, so the docs read as they do on GitHub.
LikeClockwork's home page is site/likeclockwork/page.html and its Products page products.html,
sharing home.css and home.js; net.js there draws the network behind every page, these and Handoff's; {{a}} in them is where their files are served.
The product page is site/handoff/page.html; {{a}} in it is where its files are served and {{d}}
where the docs are. Each doc is a Markdown file from docs/, so the repository and the site say
the same thing; links between them are pointed at the site's pages, and links to anything else
in this (private) repository are left as plain text.
"""
import hashlib
import html
import pathlib
import re
import shutil
import sys

from markdown_it import MarkdownIt
from mdit_py_plugins.anchors import anchors_plugin

ROOT = pathlib.Path(__file__).resolve().parent.parent
SRC = ROOT / "site" / "handoff"
HOME = ROOT / "site" / "likeclockwork"
FONTS = "https://fonts.googleapis.com/css2?family=Raleway:wght@600&family=Roboto:wght@400;500&display=swap"
LIVE_ASSETS = "/wp-content/uploads/handoff"
LIVE_DOCS = "/handoff"
LIVE_HOME_ASSETS = "/wp-content/uploads/likeclockwork"

# slug, source, title in the docs list, what to leave out (headings of developer-only sections)
DOCS = [
    ("getting-started", "getting-started.md", "Getting started", []),
    ("guide", "user-guide.md", "User guide", []),
    ("privacy", "network.md", "Privacy and the network", []),
    ("handover-folder", "export-format.md", "The handover folder", []),
    ("mac-permissions", "permissions-macos.md", "Mac permissions", ["Development builds", "Info.plist"]),
]
SLUG_OF = {src: slug for slug, src, _, _ in DOCS}


def github_slug(text):
    s = re.sub(r"[^\w\- ]", "", text.strip().lower())
    return s.replace(" ", "-")


MD = MarkdownIt("commonmark", {"html": True, "typographer": False}).enable("table").use(
    anchors_plugin, min_level=1, max_level=4, slug_func=github_slug
)


def version(*paths):
    h = hashlib.sha256()
    for p in paths:
        h.update(p.read_bytes())
    return h.hexdigest()[:12]


def drop_sections(md, headings):
    for h in headings:
        md = re.sub(r"(?ms)^## " + re.escape(h) + r"\n.*?(?=^## |\Z)", "", md)
    return md


def doc_html(src, docs_base):
    md = (ROOT / "docs" / src).read_text()
    slug = SLUG_OF[src]
    drop = next(d for s, _, _, d in DOCS if s == slug)
    md = drop_sections(md, drop)

    def link(m):
        text, target = m.group(1), m.group(2)
        if re.match(r"^(https?:|mailto:|#)", target):
            return m.group(0)
        path, _, anchor = target.partition("#")
        name = pathlib.PurePosixPath(path).name
        if name in SLUG_OF:
            return f"[{text}]({docs_base}/{SLUG_OF[name]}/" + (f"#{anchor}" if anchor else "") + ")"
        return text  # a file in the private repository: keep the words, drop the link

    md = re.sub(r"(?<!!)\[([^\]]+)\]\(([^)\s]+)\)", link, md)
    body = MD.render(md)
    m = re.search(r"<h1[^>]*>(.*?)</h1>", body)
    assert m, f"{src} has no title"
    return re.sub(r"<[^>]+>", "", html.unescape(m.group(1))), body


def docs_page(slug, body, docs_base, home):
    nav = "\n".join(
        f'<li><a href="{docs_base}/{s}/"' + (' aria-current="page"' if s == slug else "") + f">{t}</a></li>"
        for s, _, t, _ in DOCS
    )
    return f"""<div class="ho ho--docs">
<header class="ho-bar">
  <a class="ho-bar__name" href="{home}">Handoff</a>
  <nav class="ho-bar__nav" aria-label="Handoff">
    <a href="{home}#how">How it works</a>
    <a href="{home}#private">Privacy</a>
    <a href="{home}#questions">Questions</a>
    <a href="{docs_base}/getting-started/">Docs</a>
  </nav>
  <a class="ho-btn ho-btn--bar" href="{home}#download">Download</a>
</header>
<div class="ho-docs">
  <nav class="ho-docs__nav" aria-label="Handoff documentation">
    <p>Docs</p>
    <ul>
{nav}
    </ul>
    <p class="ho-docs__get"><a class="ho-btn" href="{home}#download">Download Handoff</a></p>
  </nav>
  <article class="ho-doc">
{body}
  </article>
</div>
</div>
"""


def page(assets, docs_base):
    return (SRC / "page.html").read_text().replace("{{a}}", assets).replace("{{d}}", docs_base)


def home_page(assets, name="page.html"):
    return (HOME / name).read_text().replace("{{a}}", assets)


def home_links(assets):
    v = version(HOME / "home.css", HOME / "home.js")
    return f'<link rel="stylesheet" href="{FONTS}">\n<link rel="stylesheet" href="{assets}/home.css?v={v}">\n'


def home_script(assets):
    v = version(HOME / "home.css", HOME / "home.js")
    return f'<script src="{assets}/home.js?v={v}"></script>\n' + net_script(assets)


def net_script(assets):
    """The network behind every page (site/likeclockwork/net.js), from the home page's files."""
    return f'<script src="{assets}/net.js?v={version(HOME / "net.js")}"></script>\n'


def head_links(assets, v):
    return (
        f'<link rel="stylesheet" href="{FONTS}">\n'
        f'<link rel="stylesheet" href="{assets}/handoff.css?v={v}">\n'
    )


def preview(out):
    out.mkdir(parents=True, exist_ok=True)
    for f in ["handoff.css", "handoff.js"]:
        shutil.copy(SRC / f, out / f)
    shutil.copy(HOME / "net.js", out / "net.js")
    shutil.copytree(SRC / "img", out / "img", dirs_exist_ok=True)
    v = version(SRC / "handoff.css", SRC / "handoff.js")

    def doc(title, body, assets, script):
        return (
            '<!doctype html><html lang="en-GB"><head><meta charset="utf-8">'
            '<meta name="viewport" content="width=device-width, initial-scale=1">'
            f"<title>{title}</title>{head_links(assets, v)}"
            "<style>body{margin:0}</style></head><body>"
            + body
            + (f'<script src="{assets}/handoff.js?v={v}"></script>' if script else "")
            + net_script(assets)
            + "</body></html>"
        )

    (out / "index.html").write_text(doc("Handoff – LikeClockwork", page(".", "docs"), ".", True))
    for slug, src, _, _ in DOCS:
        title, body = doc_html(src, "..")
        d = out / "docs" / slug
        d.mkdir(parents=True, exist_ok=True)
        (d / "index.html").write_text(doc(f"{title} – Handoff", docs_page(slug, body, "..", "../../index.html"), "../..", False))
    home = out / "home"
    (home / "products").mkdir(parents=True, exist_ok=True)
    for f in ["home.css", "home.js", "net.js"]:
        shutil.copy(HOME / f, home / f)
    shutil.copytree(HOME / "img", home / "img", dirs_exist_ok=True)

    def home_doc(title, name, assets):
        return (
            '<!doctype html><html lang="en-GB"><head><meta charset="utf-8">'
            '<meta name="viewport" content="width=device-width, initial-scale=1">'
            f"<title>{title}</title>{home_links(assets)}"
            "<style>body{margin:0}</style></head><body>"
            + home_page(assets, name) + home_script(assets) + "</body></html>"
        )

    (home / "index.html").write_text(home_doc("LikeClockwork", "page.html", "."))
    (home / "products" / "index.html").write_text(home_doc("Products – LikeClockwork", "products.html", ".."))
    print(out / "index.html")
    print(home / "index.html")
    print(home / "products" / "index.html")


def wp(out):
    out.mkdir(parents=True, exist_ok=True)
    v = version(SRC / "handoff.css", SRC / "handoff.js")
    links = head_links(LIVE_ASSETS, v)
    net = net_script(LIVE_HOME_ASSETS)
    script = f'<script src="{LIVE_ASSETS}/handoff.js?v={v}"></script>\n' + net
    wrap = lambda s: "<!-- wp:html -->\n" + s + "<!-- /wp:html -->\n"
    (out / "page.html").write_text(wrap(links + page(LIVE_ASSETS, LIVE_DOCS) + script))
    (out / "docs").mkdir(exist_ok=True)
    titles = []
    for slug, src, _, _ in DOCS:
        title, body = doc_html(src, LIVE_DOCS)
        (out / "docs" / f"{slug}.html").write_text(wrap(links + docs_page(slug, body, LIVE_DOCS, LIVE_DOCS + "/") + net))
        titles.append(f"{slug}\t{title}")
    (out / "docs" / "titles.tsv").write_text("\n".join(titles) + "\n")
    for name, page_file in [("home.html", "page.html"), ("products.html", "products.html")]:
        (out / name).write_text(wrap(
            home_links(LIVE_HOME_ASSETS) + home_page(LIVE_HOME_ASSETS, page_file) + home_script(LIVE_HOME_ASSETS)
        ))
    print(out)


if __name__ == "__main__":
    mode, out = sys.argv[1], pathlib.Path(sys.argv[2])
    {"preview": preview, "wp": wp}[mode](out)
