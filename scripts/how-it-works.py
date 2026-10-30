#!/usr/bin/env python3
"""Builds docs/how-it-works.svg, the animation at the top of the README.

One CSS-animated SVG (GitHub shows it in the README without scripts) in five scenes on a 26 s
loop: record, exclude, steps, guide, export. Times below are in seconds and become keyframe
percentages. Colours are tokens with a dark set, and with reduced motion every animation keeps
its fades but drops movement. Run `python3 scripts/how-it-works.py` after changing it.
"""

from pathlib import Path
from xml.sax.saxutils import escape

T = 26.0
W, H = 960, 540
EASE_OUT = "cubic-bezier(0.23, 1, 0.32, 1)"
EASE_IN_OUT = "cubic-bezier(0.77, 0, 0.175, 1)"
LINEAR = "linear"

# Scene boundaries: record, exclude, steps, guide, export (the last second fades everything out).
SCENES = [(0.0, 6.0), (6.0, 10.0), (10.0, 15.0), (15.0, 20.5), (20.5, 25.0)]

css_rules: list[str] = []
keyframes: list[str] = []
reduced: list[str] = []
_count = 0


def pct(t: float) -> str:
    return f"{max(0.0, min(100.0, t / T * 100)):.3f}".rstrip("0").rstrip(".") + "%"


def anim(frames, ease=EASE_OUT, rm: str | list = "auto", origin=None):
    """Registers keyframes and returns the class to put on the element.

    frames: [(t, {prop: value}, easing to the next frame or None)]. The first frame is held from
    0 s and the last to the end of the loop. rm: "auto" keeps the frames without transforms under
    reduced motion, "hide" hides the element, "none" stops it, or a list of frames to use instead.
    """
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

    frames = pad(frames)

    def block(n, fr):
        out = [f"@keyframes {n}{{"]
        for t, props, e in fr:
            body = ";".join(f"{k}:{v}" for k, v in props.items())
            if e:
                body += f";animation-timing-function:{e}"
            out.append(f"{pct(t)}{{{body}}}")
        out.append("}")
        return "".join(out)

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
    elif rm == "hide":
        reduced.append(f".{name}{{animation:none;opacity:0}}")
    elif rm == "none":
        reduced.append(f".{name}{{animation:none}}")
    else:
        keyframes.append(block(name + "r", pad(rm)))
        reduced.append(f".{name}{{animation-name:{name}r;transform:none}}")
    return name


def show(t_in, t_out, fade=0.35, dy=0, dx=0, out_fade=0.3, origin=None):
    """Fades in at t_in (rising dy or sliding dx px into place) and out at t_out."""
    moved = f"translate({dx}px,{dy}px)"
    rest = "translate(0px,0px)"
    frames = [
        (t_in, {"opacity": 0, "transform": moved}, EASE_OUT),
        (t_in + fade, {"opacity": 1, "transform": rest}, None),
        (t_out, {"opacity": 1, "transform": rest}, EASE_OUT),
        (t_out + out_fade, {"opacity": 0, "transform": rest}, None),
    ]
    if t_in <= 0:
        frames = frames[1:]
        frames[0] = (0.0, {"opacity": 0, "transform": rest}, EASE_OUT)
        frames.insert(1, (fade, {"opacity": 1, "transform": rest}, None))
    return anim(frames, origin=origin)


def reveal(t0, t1):
    """A cover in the card's colour that shrinks to the right, so a line writes itself in."""
    return anim(
        [
            (t0, {"transform": "scaleX(1)"}, LINEAR),
            (t1, {"transform": "scaleX(0)"}, None),
            (T - 0.01, {"transform": "scaleX(0)"}, None),
            (T, {"transform": "scaleX(1)"}, None),
        ],
        origin="100% 50%",
        rm=[(t0, {"opacity": 1}, EASE_OUT), (t1, {"opacity": 0}, None)],
    )


def text(x, y, s, size=13, cls="t-text", weight=400, anchor="start", extra=""):
    return (
        f'<text x="{x}" y="{y}" font-size="{size}" font-weight="{weight}" '
        f'text-anchor="{anchor}" class="{cls}"{extra}>{escape(s)}</text>'
    )


def g(content, cls="", attrs=""):
    c = f' class="{cls}"' if cls else ""
    return f"<g{c}{attrs}>{content}</g>"


def at(x, y, content):
    return f'<g transform="translate({x} {y})">{content}</g>'


def width(s, size, bold=False):
    return len(s) * size * (0.56 if bold else 0.52)


# Pieces ---------------------------------------------------------------------------------------


def traffic(x, y, r=6):
    return "".join(
        f'<circle cx="{x + i * (r * 3.3)}" cy="{y}" r="{r}" fill="{c}"/>'
        for i, c in enumerate(["#ff5f57", "#febc2e", "#28c840"])
    )


def window(x, y, w, h, bar=36):
    return (
        f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="10" class="f-group s-line"/>'
        f'<path d="M{x} {y + bar}h{w}" class="s-line"/>' + traffic(x + 18, y + bar / 2)
    )


def thumb(x, y, w, h, kind):
    """A miniature screenshot. kind: portal, click, save, news."""
    s = [f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="4" class="f-group s-line"/>']
    s.append(f'<rect x="{x + 0.5}" y="{y + 0.5}" width="{w - 1}" height="{h * 0.16}" rx="3.5" class="f-thumb"/>')
    lx, lw = x + w * 0.1, w * 0.8
    if kind == "news":
        s.append(f'<rect x="{lx}" y="{y + h * 0.3}" width="{lw * 0.7}" height="{h * 0.1}" rx="1" class="f-muted"/>')
        for i in range(3):
            s.append(
                f'<rect x="{lx}" y="{y + h * (0.5 + i * 0.13)}" width="{lw * (0.95 - i * 0.2)}" '
                f'height="{h * 0.06}" rx="1" class="f-line"/>'
            )
        return "".join(s)
    for i in range(3):
        cls = "f-soft" if (kind == "click" and i == 0) else "f-line"
        s.append(
            f'<rect x="{lx}" y="{y + h * (0.28 + i * 0.15)}" width="{lw}" height="{h * 0.08}" rx="1" class="{cls}"/>'
        )
    s.append(f'<rect x="{lx}" y="{y + h * 0.75}" width="{lw * 0.4}" height="{h * 0.12}" rx="2" class="f-accent"/>')
    if kind == "click":
        s.append(f'<circle cx="{lx + lw * 0.2}" cy="{y + h * 0.32}" r="{h * 0.12}" class="s-record" fill="none"/>')
    if kind == "button":
        s.append(f'<circle cx="{lx + lw * 0.2}" cy="{y + h * 0.81}" r="{h * 0.12}" class="s-record" fill="none"/>')
    if kind == "save":
        s.append(
            f'<rect x="{x + w * 0.22}" y="{y + h * 0.16}" width="{w * 0.56}" height="{h * 0.44}" '
            f'rx="2" class="f-group s-line"/>'
        )
        s.append(
            f'<rect x="{x + w * 0.56}" y="{y + h * 0.46}" width="{w * 0.16}" height="{h * 0.08}" rx="1" class="f-accent"/>'
        )
    return "".join(s)


CURSOR = (
    '<path d="M0 0v17.5l4.4-4.2 3.1 7 2.9-1.3-3-6.8h6.1z" fill="#000" stroke="#fff" '
    'stroke-width="1.2" stroke-linejoin="round"/>'
)


def ripple(cx, cy, t):
    c = anim(
        [
            (t, {"opacity": 0, "transform": "scale(0.5)"}, EASE_OUT),
            (t + 0.05, {"opacity": 0.95, "transform": "scale(0.5)"}, EASE_OUT),
            (t + 0.6, {"opacity": 0, "transform": "scale(1.5)"}, None),
        ],
        origin="50% 50%",
    )
    return f'<circle cx="{cx}" cy="{cy}" r="16" fill="none" stroke-width="2.5" class="s-record {c}"/>'


parts: list[str] = []

# Ground and the phase rail -------------------------------------------------------------------

parts.append(f'<rect width="{W}" height="{H}" rx="16" class="f-bg"/>')
labels = ["Record", "Exclude", "Steps", "Guide", "Export"]
for i, (label, (t0, t1)) in enumerate(zip(labels, SCENES)):
    cx = 192 + i * 144
    pill = show(t0, t1 - 0.15, fade=0.3, out_fade=0.3)
    parts.append(g(f'<rect x="{cx - 54}" y="18" width="108" height="30" rx="15" class="f-soft"/>', pill))
    parts.append(text(cx, 38, f"{i + 1}  {label}", 14, "t-muted", 500, "middle"))
    parts.append(g(text(cx, 38, f"{i + 1}  {label}", 14, "t-accent", 600, "middle"), pill))
bar = anim(
    [
        (0.0, {"transform": "scaleX(0)", "opacity": 1}, LINEAR),
        (25.0, {"transform": "scaleX(1)", "opacity": 1}, EASE_OUT),
        (25.6, {"transform": "scaleX(1)", "opacity": 0}, None),
    ],
    origin="0% 50%",
    rm="hide",
)
parts.append('<rect x="136" y="58" width="688" height="2" rx="1" class="f-line"/>')
parts.append(f'<rect x="136" y="58" width="688" height="2" rx="1" class="f-accent {bar}"/>')

CAPTIONS = [
    "Do the task as usual. A screenshot is kept at each click, shortcut and window switch.",
    "Apps and windows you exclude are never recorded, and the clock pauses.",
    "The recording is split into steps. Detours are spotted and left out.",
    "A local model writes the guide on your computer. Nothing is uploaded.",
    "Export one folder: a guide for a person and a playbook for an AI agent.",
]
for cap, (t0, t1) in zip(CAPTIONS, SCENES):
    parts.append(g(text(W / 2, 84, cap, 15, "t-muted", 400, "middle"), show(t0 + 0.1, t1 - 0.2, dy=6)))

# Scenes 1 and 2: the desktop ------------------------------------------------------------------

WX, WY, WW, WH = 40, 104, 600, 324
desk = [window(WX, WY, WW, WH)]
titles = [
    ("Supplier Portal", 0.0, 3.9),
    ("Morning Headlines", 3.9, 6.0),
    ("payslip-october.pdf", 6.0, 10.0),
]
for s, t0, t1 in titles:
    desk.append(g(text(WX + WW / 2, WY + 23, s, 13, "t-muted", 500, "middle"), show(t0, t1, fade=0.2, out_fade=0.2)))

# The portal page.
px, py = WX + 28, WY + 36
portal = [text(px, py + 40, "Invoices · October", 18, "t-text", 600)]
rows = [("Acme Ltd", "£1,240.00", "Due"), ("Northwind", "£860.50", "Paid"), ("Globex", "£2,315.00", "Paid")]
row_hi = show(1.3, 3.75, fade=0.15, out_fade=0.2)
portal.append(
    f'<rect x="{px - 10}" y="{py + 62}" width="{WW - 36}" height="38" rx="6" class="f-soft {row_hi}"/>'
)
for i, (name, amount, status) in enumerate(rows):
    ry = py + 86 + i * 44
    portal.append(text(px, ry, name, 14))
    portal.append(text(px + 330, ry, amount, 14, "t-text", 400, "end", ' style="font-variant-numeric:tabular-nums"'))
    portal.append(text(px + 380, ry, status, 13, "t-record" if status == "Due" else "t-muted", 500))
    if i < 2:
        portal.append(f'<path d="M{px - 10} {ry + 16}h{WW - 36}" class="s-line"/>')
bx, by = px, py + 220
portal.append(f'<rect x="{bx}" y="{by}" width="196" height="34" rx="7" class="f-accent"/>')
portal.append(text(bx + 98, by + 22, "Download remittance", 14, "t-on-accent", 500, "middle"))
# The save sheet after Cmd+S.
sheet = (
    f'<rect x="{WX + 150}" y="{WY + 36}" width="300" height="132" rx="10" class="f-group s-line sheet"/>'
    + text(WX + 172, WY + 66, "Save as: remittance-acme-oct.pdf", 13, "t-text", 500)
    + text(WX + 172, WY + 90, "Where: Finance › Remittances", 13, "t-muted")
    + f'<rect x="{WX + 360}" y="{WY + 124}" width="70" height="28" rx="7" class="f-accent"/>'
    + text(WX + 395, WY + 143, "Save", 13, "t-on-accent", 500, "middle")
)
portal.append(g(sheet, show(2.95, 3.6, fade=0.2, out_fade=0.2, dy=-8)))
desk.append(g("".join(portal), show(0.0, 3.75, fade=0.3, out_fade=0.25)))

# The news page, a detour.
news = [text(px, py + 44, "Rail strike called off", 22, "t-text", 700)]
for i, wv in enumerate([520, 480, 500, 300]):
    news.append(f'<rect x="{px}" y="{py + 68 + i * 22}" width="{wv}" height="9" rx="3" class="f-line"/>')
news.append(text(px, py + 186, "Weather · London", 15, "t-text", 600))
for i, wv in enumerate([420, 360]):
    news.append(f'<rect x="{px}" y="{py + 202 + i * 22}" width="{wv}" height="9" rx="3" class="f-line"/>')
desk.append(g("".join(news), show(3.9, 5.85, fade=0.25, out_fade=0.2)))

# The payslip, excluded: blurred under a veil.
pay = [text(px, py + 44, "PAYSLIP", 20, "t-text", 700), text(px, py + 80, "Net pay  £3,412.50", 16)]
for i, wv in enumerate([500, 460, 520, 380, 440]):
    pay.append(f'<rect x="{px}" y="{py + 104 + i * 24}" width="{wv}" height="10" rx="3" class="f-line"/>')
desk.append(g(g("".join(pay), attrs=' filter="url(#blur)"'), show(6.0, 9.75, fade=0.25, out_fade=0.25)))
veil = (
    f'<rect x="{WX + 1}" y="{WY + 37}" width="{WW - 2}" height="{WH - 38}" rx="0" class="f-veil"/>'
    + f'<circle cx="{WX + WW / 2}" cy="{WY + 132}" r="22" fill="none" stroke-width="2.5" class="s-muted"/>'
    + f'<path d="M{WX + WW / 2 - 15} {WY + 147}l30 -30" stroke-width="2.5" class="s-muted"/>'
    + text(WX + WW / 2, WY + 190, "Not recorded", 18, "t-text", 600, "middle")
    + text(WX + WW / 2, WY + 214, "“payslip” is on your never-record list", 14, "t-muted", 400, "middle")
)
desk.append(g(veil, show(6.5, 9.75, fade=0.3, out_fade=0.25)))

# The cursor: row, button, Cmd+S, then a wander over the news.
row_pt, btn_pt = (px + 60, py + 82), (bx + 110, by + 18)
cursor = anim(
    [
        (0.3, {"transform": "translate(430px,330px)"}, EASE_IN_OUT),
        (1.15, {"transform": f"translate({row_pt[0]}px,{row_pt[1]}px)"}, None),
        (1.6, {"transform": f"translate({row_pt[0]}px,{row_pt[1]}px)"}, EASE_IN_OUT),
        (2.35, {"transform": f"translate({btn_pt[0]}px,{btn_pt[1]}px)"}, None),
        (4.2, {"transform": f"translate({btn_pt[0]}px,{btn_pt[1]}px)"}, EASE_IN_OUT),
        (5.2, {"transform": "translate(380px,250px)"}, None),
        (9.4, {"transform": "translate(380px,250px)"}, EASE_IN_OUT),
        (10.0, {"transform": "translate(430px,330px)"}, None),
    ],
    rm="hide",
)
cursor_vis = show(0.0, 9.8, fade=0.3)
desk.append(ripple(*row_pt, 1.2))
desk.append(ripple(*btn_pt, 2.4))
keycap = (
    f'<rect x="{WX + WW - 112}" y="{WY + WH - 56}" width="88" height="36" rx="8" class="f-group s-line"/>'
    + text(WX + WW - 68, WY + WH - 32, "⌘ S", 16, "t-text", 600, "middle")
)
desk.append(g(keycap, show(2.9, 3.6, fade=0.2, out_fade=0.3, dy=8)))

# Handoff's own window.
HX, HY, HW = 668, 104, 252
hand = [
    f'<rect x="{HX}" y="{HY}" width="{HW}" height="214" rx="10" class="f-group s-line"/>',
    f'<path d="M{HX} {HY + 28}h{HW}" class="s-line"/>',
    traffic(HX + 14, HY + 14, 5),
    text(HX + HW / 2, HY + 19, "Handoff", 12, "t-muted", 500, "middle"),
    text(HX + 16, HY + 56, "Monthly supplier invoices", 14, "t-text", 600),
]
rec = (
    f'<circle cx="{HX + 22}" cy="{HY + 78}" r="5" class="f-record pulse"/>'
    + text(HX + 34, HY + 83, "Recording", 13, "t-record", 500)
)
hand.append(g(rec, show(0.0, 6.0, fade=0.3, out_fade=0.2)))
paused = (
    f'<circle cx="{HX + 22}" cy="{HY + 78}" r="5" class="f-muted"/>'
    + text(HX + 34, HY + 83, "Paused: excluded window", 13, "t-muted", 500)
)
hand.append(g(paused, show(6.2, 9.75, fade=0.2, out_fade=0.25)))
hand.append(f'<path d="M{HX + 16} {HY + 100}h{HW - 32}" class="s-line"/>')
hand.append(text(HX + 16, HY + 124, "Screenshots", 13, "t-muted"))
counts = [("0", 0.0, 1.25), ("1", 1.25, 2.45), ("2", 2.45, 3.0), ("3", 3.0, 4.15), ("4", 4.15, 10.0)]
for s, t0, t1 in counts:
    hand.append(g(text(HX + HW - 16, HY + 124, s, 13, "t-text", 600, "end"), show(t0, t1, fade=0.12, out_fade=0.12)))
hand.append(f'<path d="M{HX + 16} {HY + 138}h{HW - 32}" class="s-line"/>')
hand.append(text(HX + 16, HY + 160, "Typed text", 13, "t-muted"))
hand.append(text(HX + HW - 16, HY + 160, "Not kept", 13, "t-text", 500, "end"))
hand.append(f'<rect x="{HX + 16}" y="{HY + 176}" width="{HW - 32}" height="26" rx="7" class="f-control s-control"/>')
hand.append(text(HX + HW / 2, HY + 193, "Stop", 13, "t-text", 500, "middle"))
desk.append("".join(hand))

parts.append(g("".join(desk), show(0.0, 10.0, fade=0.4, out_fade=0.4)))
parts.append(g(g(CURSOR, cursor), cursor_vis))

# The film strip of kept screenshots.
SX, SY = 40, 446
strip = [
    f'<rect x="{SX}" y="{SY}" width="880" height="72" rx="10" class="f-group s-line"/>',
    text(SX + 22, SY + 41, "KEPT", 11, "t-muted", 600, "start", ' letter-spacing="0.08em"'),
]
frames = [("click", 1.25), ("button", 2.45), ("save", 3.0), ("news", 4.15)]
for i, (kind, t) in enumerate(frames):
    strip.append(g(g(thumb(SX + 90 + i * 104, SY + 9, 92, 54, kind)), show(t, 10.6, fade=0.4, dy=-14)))
gap_x = SX + 90 + 4 * 104
gap = (
    f'<rect x="{gap_x}" y="{SY + 9}" width="150" height="54" rx="4" fill="none" stroke-dasharray="4 4" class="s-muted"/>'
    + text(gap_x + 75, SY + 41, "paused 0:38", 13, "t-muted", 500, "middle")
)
strip.append(g(gap, show(6.6, 10.6, fade=0.4)))
parts.append(g("".join(strip), show(0.0, 10.7, fade=0.4, out_fade=0.4)))

# Scene 3: steps ------------------------------------------------------------------------------

CX, CW, CH = 160, 640, 62
cards = [
    ("click", "1", "Open Acme Ltd in October’s invoices", "Supplier Portal"),
    ("button", "2", "Click Download remittance", "Supplier Portal"),
    ("save", "3", "Press ⌘S and save it in Finance › Remittances", "Supplier Portal · Save sheet"),
]
for i, (kind, n, title, sub) in enumerate(cards):
    y = 148 + i * 74
    body = (
        f'<rect x="{CX}" y="{y}" width="{CW}" height="{CH}" rx="10" class="f-group s-line"/>'
        + thumb(CX + 12, y + 9, 74, 44, kind)
        + f'<circle cx="{CX + 116}" cy="{y + CH / 2}" r="12" class="f-accent"/>'
        + text(CX + 116, y + CH / 2 + 5, n, 13, "t-on-accent", 600, "middle")
        + text(CX + 140, y + 27, title, 15, "t-text", 600)
        + text(CX + 140, y + 46, sub, 12, "t-muted")
    )
    parts.append(g(body, show(10.5 + i * 0.16, 15.0, fade=0.55, dy=28)))

dy_ = 148 + 3 * 74 + 10
detour_body = (
    f'<rect x="{CX}" y="{dy_}" width="{CW}" height="{CH}" rx="10" class="f-group s-muted" stroke-dasharray="5 4"/>'
    + thumb(CX + 12, dy_ + 9, 74, 44, "news")
    + f'<circle cx="{CX + 116}" cy="{dy_ + CH / 2}" r="12" fill="none" class="s-muted"/>'
    + text(CX + 140, dy_ + 27, "Read Morning Headlines", 15, "t-text", 600)
    + text(CX + 140, dy_ + 46, "Safari", 12, "t-muted")
)
detour = anim(
    [
        (10.98, {"opacity": 0, "transform": "translate(0px,28px)"}, EASE_OUT),
        (11.53, {"opacity": 1, "transform": "translate(0px,0px)"}, None),
        (12.6, {"opacity": 1, "transform": "translate(0px,0px)"}, EASE_IN_OUT),
        (13.2, {"opacity": 0.45, "transform": "translate(24px,0px)"}, None),
        (15.0, {"opacity": 0.45, "transform": "translate(24px,0px)"}, EASE_OUT),
        (15.3, {"opacity": 0, "transform": "translate(24px,0px)"}, None),
    ]
)
parts.append(g(detour_body, detour))
tag = (
    f'<rect x="{CX + CW - 152}" y="{dy_ + 19}" width="136" height="24" rx="12" class="f-warn"/>'
    + text(CX + CW - 84, dy_ + 35, "Detour · left out", 12, "t-warn", 600, "middle")
)
parts.append(g(at(24, 0, tag), show(13.1, 15.0, fade=0.3, dx=-8)))

# Scene 4: the guide --------------------------------------------------------------------------

GX, GY, GW, GH = 150, 104, 660, 412
guide = [
    f'<rect x="{GX}" y="{GY}" width="{GW}" height="{GH}" rx="12" class="f-group s-line"/>',
    text(GX + 32, GY + 46, "Monthly supplier invoices", 22, "t-text", 700),
]
fig = text(GX + GW - 32, GY + 46, "14 min", 26, "t-accent", 700, "end") + text(
    GX + GW - 32, GY + 68, "usually (9 to 22) · 5 runs", 12, "t-muted", 400, "end"
)
guide.append(g(fig, show(15.4, 20.5, dy=6, out_fade=0.01)))
guide.append(f'<path d="M{GX + 32} {GY + 88}h{GW - 64}" class="s-line"/>')

TX = GX + 184
lines = []  # (y, string, size, cls, weight, t0)
entries = [
    ("click", 108, "1. Open Acme Ltd in October’s invoices.", "Supplier Portal › Invoices › October, then the Acme Ltd row.", 15.7),
    ("button", 200, "2. Click Download remittance.", None, 16.8),
    ("save", 292, "3. Press ⌘S and save it in Finance › Remittances.", "Name it after the supplier and the month.", 18.0),
]
for kind, top, head, detail, t in entries:
    y = GY + top
    guide.append(g(g(thumb(GX + 32, y, 124, 70, kind)), show(t, 20.5, fade=0.4, dy=6, out_fade=0.01)))
    lines.append((y + 20, head, 15, "t-text", 600, t + 0.1))
    if detail:
        lines.append((y + 44, detail, 13, "t-muted", 400, t + 0.55))
for y, s, size, cls, weight, t0 in lines:
    guide.append(text(TX, y, s, size, cls, weight))
    cw = min(width(s, size, weight > 500) + 12, GX + GW - 24 - TX)
    dur = max(0.35, cw / 700)
    guide.append(
        f'<rect x="{TX - 2}" y="{y - size - 2}" width="{cw}" height="{size + 9}" class="f-group {reveal(t0, t0 + dur)}"/>'
    )
why = (
    f'<rect x="{TX}" y="{GY + 230}" width="{GW - 32 - 184}" height="36" rx="7" class="f-note"/>'
    + f'<text x="{TX + 12}" y="{GY + 253}" font-size="13" class="t-text">'
    '<tspan font-weight="600" class="t-accent">Why:</tspan> file it by the 5th, or Accounts chase the supplier.</text>'
)
guide.append(g(why, show(17.4, 20.5, fade=0.4, dy=8, out_fade=0.01)))
foot = (
    f'<path d="M{GX + 32} {GY + 372}h{GW - 64}" class="s-line"/>'
    + text(GX + 32, GY + 396, "Written on this computer by a local model through Ollama. Every step can be edited.", 12, "t-muted")
)
guide.append(g(foot, show(19.2, 20.5, out_fade=0.01)))
parts.append(g("".join(guide), show(15.0, 20.5, fade=0.5, dy=14)))

# Scene 5: export -----------------------------------------------------------------------------

FX, FY, FW = 100, 132, 400
folder = [
    f'<rect x="{FX}" y="{FY}" width="{FW}" height="300" rx="12" class="f-group s-line"/>',
    f'<path d="M{FX + 24} {FY + 26}h12l4 4h16v18h-32z" class="f-accent"/>',
    text(FX + 66, FY + 44, "Monthly supplier invoices", 15, "t-text", 600),
]
files = [
    ("guide.html", "One file, screenshots inside"),
    ("guide.md", "Plain text for a wiki or repo"),
    ("screenshots/", "Every click marked in red"),
    ("playbook.json", "Steps, targets and timings"),
]
for i, (name, sub) in enumerate(files):
    y = FY + 70 + i * 56
    row = (
        f'<path d="M{FX} {y - 6}h{FW}" class="s-line"/>'
        + f'<path d="M{FX + 26} {y + 6}h16l6 6v22h-22z" class="f-thumb s-line"/>'
        + text(FX + 66, y + 20, name, 14, "t-text mono", 600)
        + text(FX + 66, y + 38, sub, 12, "t-muted")
    )
    folder.append(g(row, show(21.0 + i * 0.18, 25.0, fade=0.4, dx=-10, out_fade=0.01)))
parts.append(g("".join(folder), show(20.6, 25.0, fade=0.45, dy=12, out_fade=0.5)))

RX, RW = 600, 270
who = [
    (150, "The person taking over", "Reads guide.html", 0, 22.6),
    (300, "An AI agent", "Follows playbook.json", 3, 23.4),
]
for top, title, sub, file_i, t in who:
    y = FY + top - 112 + 40
    from_y = FY + 70 + file_i * 56 + 20
    to_y = y + 44
    arrow = anim(
        [
            (t - 0.4, {"stroke-dashoffset": 1}, EASE_IN_OUT),
            (t + 0.2, {"stroke-dashoffset": 0}, None),
            (25.0, {"stroke-dashoffset": 0, "opacity": 1}, EASE_OUT),
            (25.5, {"stroke-dashoffset": 0, "opacity": 0}, None),
            (T - 0.01, {"stroke-dashoffset": 1, "opacity": 0}, None),
            (T, {"stroke-dashoffset": 1, "opacity": 1}, None),
        ],
        rm=[(t - 0.4, {"opacity": 0}, EASE_OUT), (t + 0.2, {"opacity": 1}, None), (25.0, {"opacity": 1}, EASE_OUT), (25.5, {"opacity": 0}, None)],
    )
    x0 = FX + FW + 8
    parts.append(
        f'<path d="M{x0} {from_y}C{x0 + 70} {from_y} {RX - 70} {to_y} {RX - 10} {to_y}" pathLength="1" '
        f'stroke-dasharray="1 1" stroke-width="2" fill="none" class="s-accent {arrow}"/>'
    )
    head = f'<path d="M{RX - 14} {to_y - 5}l7 5-7 5" stroke-width="2" fill="none" class="s-accent" stroke-linecap="round" stroke-linejoin="round"/>'
    parts.append(g(head, show(t + 0.15, 25.0, fade=0.2, out_fade=0.5)))
    if file_i == 0:
        glyph = (
            f'<circle cx="{RX + 34}" cy="{y + 36}" r="8" class="f-accent"/>'
            f'<path d="M{RX + 20} {y + 60}a14 12 0 0 1 28 0z" class="f-accent"/>'
        )
    else:
        glyph = (
            f'<rect x="{RX + 18}" y="{y + 26}" width="32" height="32" rx="8" class="f-accent"/>'
            + text(RX + 34, y + 47, "{ }", 13, "t-on-accent mono", 700, "middle")
        )
    card = (
        f'<rect x="{RX}" y="{y}" width="{RW}" height="88" rx="12" class="f-group s-line"/>'
        + glyph
        + text(RX + 66, y + 40, title, 15, "t-text", 600)
        + text(RX + 66, y + 60, sub, 12, "t-muted mono")
    )
    parts.append(g(card, show(t, 25.0, fade=0.45, dx=14, out_fade=0.5)))

# Assemble ------------------------------------------------------------------------------------

STYLE = f"""
:root{{--bg:#ececee;--group:#ffffff;--text:#1d1d1f;--muted:#6e6e73;--line:#dcdce0;--control:#ffffff;
--control-line:#c8c8cd;--accent:#0a63d6;--soft:rgba(10,99,214,.14);--note:rgba(10,99,214,.09);
--record:#d92d20;--thumb:#e4e4e8;--warn-bg:#fdf1d6;--warn-text:#7a4800;--veil:rgba(255,255,255,.9)}}
@media (prefers-color-scheme:dark){{:root{{--bg:#1e1e20;--group:#2a2a2d;--text:#f2f2f5;--muted:#a0a0a7;
--line:#3a3a3e;--control:#3a3a3e;--control-line:#4b4b50;--accent:#3b8cff;--soft:rgba(59,140,255,.2);
--note:rgba(59,140,255,.14);--record:#ff4f44;--thumb:#38383c;--warn-bg:#3b2b0e;--warn-text:#f5c35b;
--veil:rgba(42,42,45,.92)}}}}
svg{{font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",system-ui,Helvetica,Arial,sans-serif}}
.mono{{font-family:ui-monospace,"SF Mono",Menlo,Consolas,monospace}}
.f-bg{{fill:var(--bg)}}.f-group{{fill:var(--group)}}.f-thumb{{fill:var(--thumb)}}.f-line{{fill:var(--line)}}
.f-muted{{fill:var(--muted)}}.f-accent{{fill:var(--accent)}}.f-soft{{fill:var(--soft)}}.f-note{{fill:var(--note)}}
.f-record{{fill:var(--record)}}.f-control{{fill:var(--control)}}.f-warn{{fill:var(--warn-bg)}}.f-veil{{fill:var(--veil)}}
.s-line{{stroke:var(--line);stroke-width:1}}.s-control{{stroke:var(--control-line);stroke-width:1}}
.s-muted{{stroke:var(--muted);stroke-width:1.5}}.s-accent{{stroke:var(--accent)}}.s-record{{stroke:var(--record)}}
.t-text{{fill:var(--text)}}.t-muted{{fill:var(--muted)}}.t-accent{{fill:var(--accent)}}.t-record{{fill:var(--record)}}
.t-on-accent{{fill:#fff}}.t-warn{{fill:var(--warn-text)}}
.sheet{{filter:drop-shadow(0 6px 14px rgba(0,0,0,.18))}}
.pulse{{animation:pulse 1.6s ease-in-out infinite}}
@keyframes pulse{{50%{{opacity:.35}}}}
{"".join(css_rules)}
{"".join(keyframes)}
@media (prefers-reduced-motion:reduce){{.pulse{{animation:none}}{"".join(reduced)}}}
"""

svg = f"""<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}" role="img" aria-labelledby="t d">
<title id="t">How Handoff works</title>
<desc id="d">Five scenes. Record: you do the task as usual and Handoff keeps a screenshot at each click, shortcut and window switch. Exclude: a payslip window on the never-record list is not recorded and the clock pauses. Steps: the recording becomes three steps, and a look at the news is flagged as a detour and left out. Guide: a local model writes the guide, with how long the task usually takes, each step with its screenshot, and a note saying why. Export: one folder with guide.html, guide.md, screenshots and playbook.json, for the person taking over and for an AI agent.</desc>
<defs><filter id="blur" x="-5%" y="-5%" width="110%" height="110%"><feGaussianBlur stdDeviation="4"/></filter></defs>
<style>{STYLE}</style>
{"".join(parts)}
</svg>
"""

out = Path(__file__).resolve().parent.parent / "docs" / "how-it-works.svg"
out.write_text(svg, encoding="utf-8")
print(f"wrote {out} ({len(svg) // 1024} KB)")
