#!/usr/bin/env python3
"""Builds docs/whats-new.svg, the README's "What's new" animation.

    python3 scripts/whats-new.py [shots-dir]      (default /tmp/handoff-whats-new/shots)

The pictures are the real app and its real output: scripts/whats-new-shots.sh drives Handoff
through three recordings of a task, a procedure, a brand, the video overview, Follow along and a
shared library, and screenshots each. This lays them out in six scenes on a loop, in the style of
docs/how-it-works.svg: one CSS-animated SVG with the pictures embedded as WebP, so GitHub shows
it without scripts. With reduced motion the scenes still change but nothing moves. Needs cwebp
(brew install webp).
"""

import base64
import struct
import subprocess
import sys
import tempfile
from pathlib import Path
from xml.sax.saxutils import escape

SHOTS = Path(sys.argv[1] if len(sys.argv) > 1 else "/tmp/handoff-whats-new/shots")
W, H = 1000, 640
EASE_OUT = "cubic-bezier(0.23, 1, 0.32, 1)"
LINEAR = "linear"

SCENE = 9.0
LABELS = ["Procedures", "Video", "Branding", "Every format", "Follow along", "Shared library"]
CAPTIONS = [
    "One guide from several recordings: the steps always done, the ones done only sometimes, and when.",
    "A short video overview of the guide, captioned on this computer, in three lengths.",
    "Your organisation's colours, fonts and logo on everything Handoff exports.",
    "The same guide as a web page, PDF, Word file and Markdown, in your brand.",
    "Follow a guide one step at a time, in a window beside the work.",
    "Share guides through a folder your team already syncs, and search them all.",
]
SCENES = [(i * SCENE, (i + 1) * SCENE) for i in range(len(LABELS))]
T = SCENES[-1][1] + 1.0

css_rules: list[str] = []
keyframes: list[str] = []
reduced: list[str] = []
_count = 0


def pct(t: float) -> str:
    return f"{max(0.0, min(100.0, t / T * 100)):.3f}".rstrip("0").rstrip(".") + "%"


def anim(frames, ease=EASE_OUT, rm="auto", origin=None):
    """Keyframes for an element: [(t, {prop: value}, easing to the next or None)], held at the ends."""
    global _count
    _count += 1
    name = f"a{_count}"

    def pad(fr):
        fr = sorted(fr, key=lambda f: f[0])
        if fr[0][0] > 0:
            fr = [(0.0, fr[0][1], None)] + fr
        if fr[-1][0] < T:
            fr = fr + [(T, fr[-1][1], None)]
        return fr

    def block(n, fr):
        out = [f"@keyframes {n}{{"]
        for t, props, e in fr:
            body = ";".join(f"{k}:{v}" for k, v in props.items())
            if e:
                body += f";animation-timing-function:{e}"
            out.append(f"{pct(t)}{{{body}}}")
        out.append("}")
        return "".join(out)

    frames = pad(frames)
    keyframes.append(block(name, frames))
    rule = f".{name}{{animation:{name} {T}s infinite;animation-timing-function:{ease}"
    if origin:
        rule += f";transform-box:fill-box;transform-origin:{origin}"
    css_rules.append(rule + "}")
    if rm == "auto":
        stripped = [(t, {k: v for k, v in p.items() if k != "transform"}, e) for t, p, e in frames]
        if any(p for _, p, _ in stripped):
            keyframes.append(block(name + "r", stripped))
            reduced.append(f".{name}{{animation-name:{name}r;transform:none}}")
        else:
            reduced.append(f".{name}{{animation:none;transform:none}}")
    else:
        reduced.append(f".{name}{{animation:none;opacity:0}}")
    return name


def show(t_in, t_out, fade=0.35, dy=0, dx=0, out_fade=0.3):
    moved, rest = f"translate({dx}px,{dy}px)", "translate(0px,0px)"
    return anim(
        [
            (t_in, {"opacity": 0, "transform": moved}, EASE_OUT),
            (t_in + fade, {"opacity": 1, "transform": rest}, None),
            (t_out, {"opacity": 1, "transform": rest}, EASE_OUT),
            (t_out + out_fade, {"opacity": 0, "transform": rest}, None),
        ]
    )


def text(x, y, s, size: float = 14, cls="t-text", weight=400, anchor="start", extra=""):
    return (
        f'<text x="{x}" y="{y}" font-size="{size}" font-weight="{weight}" '
        f'text-anchor="{anchor}" class="{cls}"{extra}>{escape(s)}</text>'
    )


def g(content, cls="", attrs=""):
    c = f' class="{cls}"' if cls else ""
    return f"<g{c}{attrs}>{content}</g>"


def png_size(path: Path) -> tuple[int, int]:
    with open(path, "rb") as f:
        head = f.read(24)
    return struct.unpack(">II", head[16:24])


_tmp = Path(tempfile.mkdtemp())
_clip_ids = 0
defs: list[str] = []


def shot(name, x, y, w=None, h=None, crop=None, radius=10):
    """A picture fitted to width `w` or height `h` at x y. `crop` (fractions l t r b) trims it."""
    global _clip_ids
    path = SHOTS / f"{name}.png"
    pw, ph = png_size(path)
    l, t, r, b = crop or (0, 0, 1, 1)
    cx, cy, cw, ch = round(pw * l), round(ph * t), round(pw * (r - l)), round(ph * (b - t))
    if w is None:
        assert h is not None, "a width or a height"
        w = h * cw / ch
    h = w * ch / cw
    out = _tmp / f"{name}-{cx}-{cy}-{cw}-{ch}.webp"
    if not out.exists():
        subprocess.run(
            # Twice the drawn size for Retina, but never larger than the shot (1x on a standard display).
            ["cwebp", "-quiet", "-q", "82", "-crop", str(cx), str(cy), str(cw), str(ch), "-resize", str(min(round(w * 2), cw)), "0",
             str(path), "-o", str(out)],
            check=True,
        )
    data = base64.b64encode(out.read_bytes()).decode()
    _clip_ids += 1
    cid = f"c{_clip_ids}"
    defs.append(f'<clipPath id="{cid}"><rect x="{x}" y="{y}" width="{w:.1f}" height="{h:.1f}" rx="{radius}"/></clipPath>')
    return (
        f'<image href="data:image/webp;base64,{data}" x="{x}" y="{y}" width="{w:.1f}" height="{h:.1f}" '
        f'clip-path="url(#{cid})" preserveAspectRatio="none"/>'
    ), w, h


def sequence(names, place, t0, t1, fade=0.35, crop=None):
    """Pictures one after another in the same place, each fading in over the last."""
    out = []
    step = (t1 - t0) / len(names)
    for i, n in enumerate(names):
        img, _, _ = shot(n, **place, crop=crop)
        t_in = t0 + i * step
        t_out = t0 + (i + 1) * step if i + 1 < len(names) else t1
        out.append(g(img, show(t_in, t_out, fade=fade if i else 0.45, out_fade=0.01 if i + 1 < len(names) else 0.4)))
    return g("".join(out), "shadow")


def card(x, y, lines, t0, t1, w=300):
    h = 22 + 22 * len(lines)
    body = f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="10" class="f-panel s-line"/>' + "".join(
        text(x + 16, y + 28 + i * 22, s, 15, "t-text" if i == 0 else "t-muted", 600 if i == 0 else 400) for i, s in enumerate(lines)
    )
    return g(body, show(t0, t1, fade=0.4, dx=-12))


def have(*names):
    return all((SHOTS / f"{n}.png").exists() for n in names)


parts: list[str] = [f'<rect width="{W}" height="{H}" rx="18" class="f-bg"/>']

# The rail and captions.
for i, (label, (t0, t1)) in enumerate(zip(LABELS, SCENES)):
    cx = 500 + (i - 2.5) * 150
    pill = show(t0, t1 - 0.15, fade=0.3, out_fade=0.3)
    parts.append(g(f'<rect x="{cx - 66}" y="16" width="132" height="30" rx="15" class="f-soft"/>', pill))
    parts.append(text(cx, 36, f"{i + 1}  {label}", 14, "t-muted", 500, "middle"))
    parts.append(g(text(cx, 36, f"{i + 1}  {label}", 14, "t-accent", 600, "middle"), pill))
bar = anim(
    [(0.0, {"transform": "scaleX(0)", "opacity": 1}, LINEAR),
     (SCENES[-1][1], {"transform": "scaleX(1)", "opacity": 1}, EASE_OUT),
     (SCENES[-1][1] + 0.6, {"transform": "scaleX(1)", "opacity": 0}, None)],
    origin="0% 50%", rm="hide",
)
parts.append('<rect x="80" y="58" width="840" height="2" rx="1" class="f-line"/>')
parts.append(f'<rect x="80" y="58" width="840" height="2" rx="1" class="f-accent {bar}"/>')
for cap, (t0, t1) in zip(CAPTIONS, SCENES):
    parts.append(g(text(W / 2, 86, cap, 15, "t-muted", 400, "middle"), show(t0 + 0.1, t1 - 0.2, dy=6)))

HAND = {"x": 44, "y": 108, "h": 510}          # Handoff's window: 500 x 780 points
top = 108

# 1. Procedures: the procedure screen, scrolled; what it found.
t0, t1 = SCENES[0]
parts.append(sequence(["procedure-1", "procedure-2", "procedure-3"], HAND, t0, t1))
parts.append(card(430, 150, ["Three recordings, one procedure", "Steps done every time are the core;", "the rest say how often they happen."], t0 + 0.8, t1 - 0.3, 360))
parts.append(card(430, 290, ["Only sometimes, and when", "The second approval was in one run:", "Handoff asks when it is needed."], t0 + 2.6, t1 - 0.3, 360))
parts.append(card(430, 430, ["One of two ways", "Portal or email for the remittance:", "both are kept, as alternatives."], t0 + 4.4, t1 - 0.3, 360))

# 2. Video: the export with its video, the lengths, and frames of the video itself.
t0, t1 = SCENES[1]
# Below the title bar: a notification banner from another app sat over it when this was taken.
parts.append(sequence(["export-done", "video-lengths"], {"x": 44, "y": 108, "h": 510}, t0, t1, crop=(0, 0.1, 1, 1)))
frames = [n for n in ["video-1.2", "video-4.5", "video-9", "video-14", "video-19"] if have(n)]
if frames:
    parts.append(sequence(frames, {"x": 400, "y": 150, "w": 560}, t0 + 0.6, t1))
parts.append(card(400, 486, ["overview.mp4, made on this computer", "Short, Standard or Full; the camera moves to each click."], t0 + 1.4, t1 - 0.3, 560))

# 3. Branding: the brand in Settings, and the PDF it made.
t0, t1 = SCENES[2]
parts.append(sequence(["brand-editor", "brand-preview"], HAND, t0, t1))
if have("pdf-1"):
    parts.append(sequence(["pdf-1"], {"x": 420, "y": top, "h": 510}, t0 + 0.8, t1))
parts.append(card(790, 160, ["Your colours, fonts", "and logo, saved as", "brands to share."], t0 + 1.6, t1 - 0.3, 180))

# 4. Every format: the web page, from its logo and video to the steps, beside the PDF.
t0, t1 = SCENES[3]
if have("guide-html", "guide-html-2"):
    parts.append(sequence(["guide-html", "guide-html-2"], {"x": 44, "y": top + 10, "w": 600}, t0, t1))
if have("pdf-1"):
    parts.append(sequence(["pdf-1"], {"x": 670, "y": top, "h": 400}, t0 + 0.6, t1))
parts.append(card(660, 524, ["Web page, PDF, Word, Markdown", "for Notion and Confluence too."], t0 + 1.4, t1 - 0.3, 296))

# 5. Follow along: the guide beside the work.
t0, t1 = SCENES[4]
parts.append(sequence(["follow-1", "follow-2"], {"x": 60, "y": top + 6, "w": 880}, t0, t1))
parts.append(card(60, 562, ["Next and Back hand the keyboard back to the work; it can move on by itself."], t0 + 1.4, t1 - 0.3, 600))

# 6. Shared library: the team's guides and search across them.
t0, t1 = SCENES[5]
parts.append(sequence(["library-shared"], HAND, t0, t1))
if have("search"):
    parts.append(sequence(["search"], {"x": 400, "y": 108, "h": 510}, t0 + 1.2, t1))
parts.append(card(748, 160, ["A folder, not a cloud", "Guides exported there", "show for everyone", "who syncs it."], t0 + 2.0, t1 - 0.3, 210))

STYLE = f"""
:root{{color-scheme:dark;--bg:#141416;--panel:#232326;--text:#f2f2f5;--muted:#a0a0a7;--line:#38383d;
--accent:#f0893c;--soft:rgba(240,137,60,.18)}}
svg{{font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",system-ui,Helvetica,Arial,sans-serif}}
.f-bg{{fill:var(--bg)}}.f-panel{{fill:var(--panel)}}.f-line{{fill:var(--line)}}.f-accent{{fill:var(--accent)}}.f-soft{{fill:var(--soft)}}
.s-line{{stroke:var(--line);stroke-width:1}}
.t-text{{fill:var(--text)}}.t-muted{{fill:var(--muted)}}.t-accent{{fill:var(--accent)}}
.shadow{{filter:drop-shadow(0 10px 24px rgba(0,0,0,.45))}}
{"".join(css_rules)}
{"".join(keyframes)}
@media (prefers-reduced-motion:reduce){{{"".join(reduced)}}}
"""

svg = f"""<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}" role="img" aria-labelledby="t d">
<title id="t">What's new in Handoff</title>
<desc id="d">Screenshots of the real app in six scenes. Procedures: three recordings of paying a supplier invoice become one procedure, with a second approval done only sometimes and the remittance saved from the portal or from email as alternatives. Video: the procedure exported with a short video overview, its lengths Short, Standard and Full, and frames of the video. Branding: a brand with colours, fonts and a logo in Settings, and the guide exported in it. Every format: the branded PDF's first page beside the web page. Follow along: the guide in a window beside the supplier portal, one step at a time. Shared library: guides in a shared folder listed in the Library, and a search across them.</desc>
<defs>{"".join(defs)}</defs>
<style>{STYLE}</style>
{"".join(parts)}
</svg>
"""

out = Path(__file__).resolve().parent.parent / "docs" / "whats-new.svg"
out.write_text(svg, encoding="utf-8")
print(f"wrote {out} ({len(svg) // 1024} KB)")
