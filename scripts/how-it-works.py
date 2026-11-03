#!/usr/bin/env python3
"""Builds docs/how-it-works.svg, the animation at the top of the README.

    python3 scripts/how-it-works.py [shots-dir]      (default /tmp/handoff-readme/shots)

The pictures are the real app: scripts/readme-shots.sh drives Handoff through a demo task and
screenshots each screen, and this script lays them out in six scenes on a one-minute loop
(record, note, exclude, check, guide, export), with the cursor, clicks and callouts animated on
top. The callouts quote what that run actually recorded. It is one CSS-animated SVG with the
screenshots embedded as WebP, so GitHub shows it in the README without scripts. With reduced
motion the scenes still change but nothing moves. Needs cwebp (brew install webp).
"""

import base64
import json
import subprocess
import sys
import tempfile
from pathlib import Path
from xml.sax.saxutils import escape

SHOTS = Path(sys.argv[1] if len(sys.argv) > 1 else "/tmp/handoff-readme/shots")
# Pixels per point in the shots: 2 on a Retina display, 1 on a standard one (displays.json, written
# by scripts/readme-shots.sh beside the shots folder).
try:
    SCALE = json.loads((SHOTS.parent / "displays.json").read_text())[0]["scale"]
except (OSError, ValueError, KeyError, IndexError):
    SCALE = 2
T = 61.0
W, H = 1000, 640
EASE_OUT = "cubic-bezier(0.23, 1, 0.32, 1)"
EASE_IN_OUT = "cubic-bezier(0.77, 0, 0.175, 1)"
LINEAR = "linear"

SCENES = [(0.0, 17.0), (17.0, 23.5), (23.5, 31.5), (31.5, 38.5), (38.5, 50.5), (50.5, 59.5)]
LABELS = ["Record", "Note", "Exclude", "Check", "Guide", "Export"]
CAPTIONS = [
    "Do the task as usual. Handoff keeps a screenshot at each step and what you clicked.",
    "Add a note as you go, typed or spoken: the reason, the rule, the check.",
    "A detour is recorded and spotted later. An excluded window is not recorded at all.",
    "Check what was captured before anything is written.",
    "A local model writes the steps from the screenshots and your notes.",
    "Export one folder: a guide for the person taking over, a playbook for an AI agent.",
]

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
    reduced motion, "hide" hides the element, or a list of frames to use instead.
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
    elif rm == "hide":
        reduced.append(f".{name}{{animation:none;opacity:0}}")
    else:
        keyframes.append(block(name + "r", pad(rm)))
        reduced.append(f".{name}{{animation-name:{name}r;transform:none}}")
    return name


def show(t_in, t_out, fade=0.35, dy=0, dx=0, out_fade=0.3):
    """Fades in at t_in (rising dy or sliding dx px into place) and out at t_out."""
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


# Screenshots ----------------------------------------------------------------------------------

_tmp = Path(tempfile.mkdtemp())
_clip_ids = 0
defs: list[str] = []


def shot(name, crop, x, y, w, scale_px=None, radius=10, src=None):
    """A screenshot cropped to `crop` (points: x y w h), drawn at x y with width w.

    The PNGs are at SCALE px per point; each is re-encoded at SCALE times its drawn size (twice
    on a Retina display), never larger than the shot itself.
    """
    scale_px = scale_px or SCALE
    global _clip_ids
    cx, cy, cw, ch = crop
    h = w * ch / cw
    out = _tmp / f"{name}-{cx}-{cy}-{cw}-{ch}.webp"
    if not out.exists():
        path = src or SHOTS / f"{name}.png"
        px = [round(v * scale_px) for v in crop]
        subprocess.run(
            ["cwebp", "-quiet", "-q", "80", "-crop", *map(str, px), "-resize", str(round(w * min(2, scale_px))), "0",
             str(path), "-o", str(out)],
            check=True,
        )
    data = base64.b64encode(out.read_bytes()).decode()
    _clip_ids += 1
    cid = f"c{_clip_ids}"
    defs.append(f'<clipPath id="{cid}"><rect x="{x}" y="{y}" width="{w}" height="{h:.1f}" rx="{radius}"/></clipPath>')
    return (
        f'<image href="data:image/webp;base64,{data}" x="{x}" y="{y}" width="{w}" height="{h:.1f}" '
        f'clip-path="url(#{cid})" preserveAspectRatio="none"/>'
    )


def sequence(layers, frame, fade=0.3, final_fade=0.4):
    """Images shown one after another in the same place; each new one fades in over the last.

    layers: [(name, t_in)], the last one held until `end`. frame: (crop, x, y, w, end).
    """
    crop, x, y, w, end = frame
    out = []
    for i, (name, t_in) in enumerate(layers):
        t_next = layers[i + 1][1] + fade if i + 1 < len(layers) else end
        out_fade = 0.01 if i + 1 < len(layers) else final_fade
        out.append(g(shot(name, crop, x, y, w), show(t_in, t_next, fade=fade if i else 0.45, out_fade=out_fade)))
    return "".join(out)


# Overlays -------------------------------------------------------------------------------------

CURSOR = (
    '<path d="M0 0v19l4.8-4.6 3.4 7.6 3.1-1.4-3.3-7.4h6.7z" fill="#000" stroke="#fff" '
    'stroke-width="1.3" stroke-linejoin="round"/>'
)


def cursor(points, visible):
    """points: [(t, x, y)]; the cursor glides between them. visible: [(t_in, t_out)]."""
    frames = []
    for t, x, y in points:
        frames.append((t, {"transform": f"translate({x}px,{y}px)"}, EASE_IN_OUT))
    move = anim(frames, rm="hide")
    parts = "".join(g(g(CURSOR, move), show(a, b, fade=0.3)) for a, b in visible[:1])
    if len(visible) > 1:
        raise ValueError("one visible span per cursor")
    return parts


def ripple(x, y, t):
    c = anim(
        [
            (t, {"opacity": 0, "transform": "scale(0.4)"}, EASE_OUT),
            (t + 0.05, {"opacity": 1, "transform": "scale(0.4)"}, EASE_OUT),
            (t + 0.7, {"opacity": 0, "transform": "scale(1.6)"}, None),
        ],
        origin="50% 50%",
    )
    return f'<circle cx="{x}" cy="{y}" r="18" fill="none" stroke-width="3" class="s-record {c}"/>'


def ring(x, y, w, h, t0, t1):
    """An accent outline drawing attention to part of a screenshot."""
    return g(
        f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="8" fill="none" stroke-width="2.5" class="s-accent"/>',
        show(t0, t1, fade=0.3, out_fade=0.4),
    )


def keycap(x, y, label, t0, t1):
    body = (
        f'<rect x="{x}" y="{y}" width="86" height="40" rx="9" class="f-panel s-line"/>'
        + text(x + 43, y + 27, label, 18, "t-text", 600, "middle")
    )
    return g(body, show(t0, t1, fade=0.2, dy=10))


def callout(lines, target, cy, t0, t1, crop_y=0, w=500):
    """A card at the right, joined to a ring around `target` (points: x y w h) on the screenshot."""
    tx, ty, tw, th = target
    rx, ry, rw, rh = FX + tx * FS, FY + (ty - crop_y) * FS, tw * FS, th * FS
    cx = CX
    h = 22 + 21 * len(lines)
    mid = cy + h / 2
    elbow = FX + 500 * FS + 14
    body = (
        f'<rect x="{rx:.1f}" y="{ry:.1f}" width="{rw:.1f}" height="{rh:.1f}" rx="8" fill="none" stroke-width="2.5" class="s-accent"/>'
        + f'<path d="M{rx + rw:.1f} {ry + rh / 2:.1f}H{elbow}V{mid}H{cx}" fill="none" stroke-width="1.5" class="s-accent"/>'
        + f'<rect x="{cx}" y="{cy}" width="{w}" height="{h}" rx="10" class="f-panel s-line"/>'
        + "".join(text(cx + 16, cy + 27 + i * 21, s, 15, "t-text" if i == 0 else "t-muted", 600 if i == 0 else 400)
                  for i, s in enumerate(lines))
    )
    return g(body, show(t0, t1, fade=0.4, dx=-12))


def log_rows(rows, t_out, x=30, y=492):
    """What Handoff recorded, row by row: [(t, kind, detail)]."""
    out = [g(text(x, y - 26, "RECORDED", 11, "t-muted", 600, "start", ' letter-spacing="0.1em"'),
             show(rows[0][0] - 0.3, t_out))]
    for i, (t, kind, detail) in enumerate(rows):
        ry = y + i * 26
        row = (
            (f'<circle cx="{x + 5}" cy="{ry - 5}" r="4" class="f-accent"/>' if kind else "")
            + text(x + 18, ry, kind, 14, "t-text", 600)
            + text(x + 100, ry, detail, 14, "t-muted")
        )
        out.append(g(row, show(t, t_out, fade=0.35, dx=-10)))
    return "".join(out)


# Layout ---------------------------------------------------------------------------------------

# Recording scenes: the work window on the left, Handoff's Record screen on the right.
WX, WY, WS = 30, 110, 0.5          # work window: points -> picture units
WORK_CROP = (0, 0, 1120, 640)
HX, HY, HS = 610, 100, 0.76        # Handoff window, top 640 points
HAND_CROP = (0, 0, 500, 690)
# Review scenes: the whole Handoff window on the left, callouts on the right.
FX, FY, FS = 40, 104, 0.8
CROP_Y = 100                       # below the title bar and tabs, from the task name
FULL_CROP = (0, CROP_Y, 500, 660)
CX = 470                           # callout cards


def wp(x, y):  # a point in the work shot (points) -> picture
    return WX + x * WS, WY + y * WS


def hp(x, y):  # a point in the Handoff shot (points) -> picture, recording layout
    return HX + x * HS, HY + y * HS


targets = {}
for line in (SHOTS / "targets.jsonl").read_text().splitlines():
    t = json.loads(line)
    targets[t["name"]] = (t["x"] + t["w"] / 2, t["y"] + t["h"] / 2)
playbook = json.loads((SHOTS / "playbook.json").read_text())

parts: list[str] = [f'<rect width="{W}" height="{H}" rx="18" class="f-bg"/>']

# The rail.
for i, (label, (t0, t1)) in enumerate(zip(LABELS, SCENES)):
    cx = 500 + (i - 2.5) * 132
    pill = show(t0, t1 - 0.15, fade=0.3, out_fade=0.3)
    parts.append(g(f'<rect x="{cx - 56}" y="16" width="112" height="30" rx="15" class="f-soft"/>', pill))
    parts.append(text(cx, 36, f"{i + 1}  {label}", 14, "t-muted", 500, "middle"))
    parts.append(g(text(cx, 36, f"{i + 1}  {label}", 14, "t-accent", 600, "middle"), pill))
bar = anim(
    [(0.0, {"transform": "scaleX(0)", "opacity": 1}, LINEAR),
     (SCENES[-1][1], {"transform": "scaleX(1)", "opacity": 1}, EASE_OUT),
     (SCENES[-1][1] + 0.6, {"transform": "scaleX(1)", "opacity": 0}, None)],
    origin="0% 50%", rm="hide",
)
parts.append('<rect x="104" y="58" width="792" height="2" rx="1" class="f-line"/>')
parts.append(f'<rect x="104" y="58" width="792" height="2" rx="1" class="f-accent {bar}"/>')
for cap, (t0, t1) in zip(CAPTIONS, SCENES):
    parts.append(g(text(W / 2, 84, cap, 16, "t-muted", 400, "middle"), show(t0 + 0.1, t1 - 0.2, dy=6)))

# 1-3. Recording -------------------------------------------------------------------------------

REC_END = 31.5
work = [
    ("work-portal", 0.0), ("work-approved", 2.8), ("work-downloaded", 6.8), ("work-typed", 10.6),
    ("work-saved", 12.9), ("work-news", 23.7), ("work-payslip", 27.0),
]
parts.append(g(sequence(work, (WORK_CROP, WX, WY, 1120 * WS, REC_END)), "shadow"))
hand = [
    ("rec-0", 0.0), ("rec-1", 3.0), ("rec-2", 7.0), ("rec-3", 13.1), ("rec-note", 18.8),
    ("rec-4", 21.7), ("rec-5", 23.9), ("rec-paused", 27.2),
]
parts.append(g(sequence(hand, (HAND_CROP, HX, HY, 500 * HS, REC_END)), "shadow"))

# Handoff's counters change as things are kept.
for t in (3.0, 7.0, 13.1):
    x, y = hp(40, 298)
    parts.append(ring(x, y, 418 * HS, 74 * HS, t, t + 1.6))
x, y = hp(40, 371)
parts.append(ring(x, y, 418 * HS, 37 * HS, 21.7, 23.2))
x, y = hp(44, 142)
parts.append(ring(x, y, 236 * HS, 28 * HS, 27.3, 31.0))

# Clicks, typing and the shortcut in the portal; then the note; then the news headline.
ax, ay = wp(*targets["approve"])
dx, dy = wp(*targets["download"])
rx, ry = wp(*targets["reference"])
nx, ny = wp(*targets["headline"])
add_x, add_y = hp(241, 423)
save_x, save_y = hp(396, 570)
parts.append(ripple(ax, ay, 2.65))
parts.append(ripple(dx, dy, 6.65))
parts.append(ripple(rx, ry, 9.45))
parts.append(keycap(rx + 150, ry - 20, "⌘ S", 12.3, 14.2))
parts.append(ripple(add_x, add_y, 18.55))
parts.append(ripple(save_x, save_y, 21.45))
parts.append(ripple(nx, ny, 25.15))
parts.append(cursor(
    [
        (0.4, 330, 300), (2.5, ax, ay), (4.8, ax, ay), (6.5, dx, dy), (8.0, dx, dy), (9.3, rx, ry),
        (16.8, rx, ry), (18.4, add_x, add_y), (19.6, add_x, add_y), (21.3, save_x, save_y),
        (23.4, save_x, save_y), (25.0, nx, ny), (27.5, nx, ny), (28.5, 330, 320), (31.0, 330, 320),
    ],
    [(0.2, 31.0)],
))
badge = (
    f'<rect x="{WX + 170}" y="{WY + 236}" width="220" height="40" rx="20" class="f-warn"/>'
    + text(WX + 280, WY + 262, "Excluded: not recorded", 15, "t-warn", 600, "middle")
)
parts.append(g(badge, show(27.7, 31.0, dy=8)))

parts.append(log_rows([
    (2.9, "Click", "button “Approve invoice 1042”"),
    (6.9, "Click", "button “Download remittance”"),
    (10.7, "Typing", "12 keys in “Reference”, the text itself not kept"),
    (13.0, "Shortcut", "Cmd+S"),
], 17.0))
parts.append(log_rows([
    (21.8, "Note", "“Only approve when the purchase order number"),
    (21.8, "", "matches the invoice.” Attached to this moment."),
], 23.5))
parts.append(log_rows([
    (23.9, "Window", "Safari · Morning Headlines"),
    (25.2, "Click", "link “Rail strike called off after late-night talks”"),
    (27.3, "Paused", "title ~ payslip is excluded"),
    (27.9, "", "No screenshots, clicks or keys; the 11 s are not counted."),
], REC_END))

# 4. Check -------------------------------------------------------------------------------------

parts.append(g(sequence([("finished", 31.6), ("review-check", 33.8)], (FULL_CROP, FX, FY, 500 * FS, 38.5)), "shadow"))
parts.append(callout(["Stopped: 2 min active, 9 screenshots,", "12 clicks and keys, 11 s paused."],
                     (32, 148, 436, 80), 140, 31.9, 33.5, CROP_Y))
parts.append(callout(["Apps with anything captured.", "Remove everything from one in one go."],
                     (33, 288, 434, 72), 210, 34.2, 38.4, CROP_Y))
parts.append(callout(["Every window title the guide will show.", "Leave out any that name a person or a file."],
                     (33, 392, 434, 180), 330, 35.2, 38.4, CROP_Y))
parts.append(callout(["Breaks: the 11 s while the payslip", "was in front, not counted."],
                     (33, 590, 434, 92), 470, 36.2, 38.4, CROP_Y))

# 5. Guide -------------------------------------------------------------------------------------

parts.append(g(sequence([("review-guide", 38.6), ("review-guide-2", 43.6)], (FULL_CROP, FX, FY, 500 * FS, 50.5)), "shadow"))
parts.append(callout(["Written on this Mac: text recognition and a local", "model (qwen3:8b through Ollama). Nothing is uploaded."],
                     (33, 226, 434, 160), 230, 39.3, 43.4, CROP_Y))
parts.append(callout(["Each step: its screenshot, what to do and", "how long it took."],
                     (33, 512, 434, 170), 470, 40.6, 43.4, CROP_Y))
parts.append(callout(["Check each step: change a title or what to do,", "or leave a step out. Your edits are kept."],
                     (200, 224, 240, 44), 120, 44.2, 50.4, CROP_Y))
parts.append(callout(["Your note, on the step it was made in,", "as the Why."],
                     (202, 328, 246, 90), 290, 45.4, 50.4, CROP_Y))
parts.append(callout(["The news visit looked like a detour:", "folded, and left out of the guide."],
                     (33, 646, 434, 30), 470, 46.6, 50.4, CROP_Y))

# 6. Export ------------------------------------------------------------------------------------

parts.append(g(sequence([("review-export", 50.6)], (FULL_CROP, FX, FY, 500 * FS, 59.5)), "shadow"))
parts.append(callout(["Counted: this task usually takes 1 min", "(1 min to 2 min), 3 runs."],
                     (28, 150, 440, 28), 104, 51.2, 59.4, CROP_Y))
# An exported screenshot: the Safari window from step 2, with the clicks marked in red.
step2 = SHOTS / "export-images" / "step-02.webp"
step2_png = _tmp / "step-02.png"
subprocess.run(["dwebp", "-quiet", str(step2), "-o", str(step2_png)], check=True)
# The exported screenshot is the work window at the display's scale; show the invoice panel,
# where the click on Approve invoice 1042 is marked.
marked = shot("step-02", (540, 100, 562.5, 391.5), CX, 186, 300, radius=8, src=step2_png)
label = (
    text(CX + 316, 210, "screenshots/", 15, "t-text mono", 600)
    + text(CX + 316, 234, "Each click marked", 14, "t-muted")
    + text(CX + 316, 254, "in red, on the control", 14, "t-muted")
    + text(CX + 316, 274, "that was clicked.", 14, "t-muted")
)
parts.append(g(g(marked, "shadow") + label, show(52.6, 59.4, dx=-12)))
# playbook.json for an agent: step 4 as exported.
s4 = next(s for s in playbook["steps"] if s.get("notes"))
click = s4["clicks"][0]["target"]
note_words = s4["notes"][0].split()
json_lines = [
    "{",
    f'  "index": {s4["index"]},',
    f'  "title": "{s4["title"]}",',
    f'  "clicks": [{{ "target": {{ "role": "{click["role"]}",',
    f'                        "label": "{click["label"]}" }} }}],',
    f'  "notes": ["{" ".join(note_words[:6])}',
    f'             {" ".join(note_words[6:])}"],',
    f'  "duration_ms": {s4["duration_ms"]}',
    "}",
]
card = (
    f'<rect x="{CX}" y="414" width="500" height="208" rx="10" class="f-panel s-line"/>'
    + text(CX + 16, 440, "playbook.json", 15, "t-text mono", 600)
    + text(CX + 146, 440, "the same steps, for an AI agent", 14, "t-muted")
    + "".join(text(CX + 16, 466 + i * 17, ln, 12, "t-code mono", 400, "start", ' style="white-space:pre"')
              for i, ln in enumerate(json_lines))
)
parts.append(g(card, show(54.4, 59.4, dx=-12)))

# Assemble -------------------------------------------------------------------------------------

STYLE = f"""
:root{{color-scheme:dark;--bg:#141416;--panel:#232326;--text:#f2f2f5;--muted:#a0a0a7;--line:#38383d;
--accent:#f0893c;--soft:rgba(240,137,60,.18);--record:#ff4f44;--warn-bg:#3b2b0e;--warn-text:#f5c35b;--code:#c9d1d9}}
svg{{font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",system-ui,Helvetica,Arial,sans-serif}}
.mono{{font-family:ui-monospace,"SF Mono",Menlo,Consolas,monospace}}
.f-bg{{fill:var(--bg)}}.f-panel{{fill:var(--panel)}}.f-line{{fill:var(--line)}}.f-accent{{fill:var(--accent)}}
.f-soft{{fill:var(--soft)}}.f-warn{{fill:var(--warn-bg)}}
.s-line{{stroke:var(--line);stroke-width:1}}.s-accent{{stroke:var(--accent)}}.s-record{{stroke:var(--record)}}
.t-text{{fill:var(--text)}}.t-muted{{fill:var(--muted)}}.t-accent{{fill:var(--accent)}}.t-warn{{fill:var(--warn-text)}}.t-code{{fill:var(--code)}}
.shadow{{filter:drop-shadow(0 10px 24px rgba(0,0,0,.45))}}
{"".join(css_rules)}
{"".join(keyframes)}
@media (prefers-reduced-motion:reduce){{{"".join(reduced)}}}
"""

svg = f"""<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}" role="img" aria-labelledby="t d">
<title id="t">How Handoff works</title>
<desc id="d">Screenshots of the real app in six scenes. Record: in a supplier portal the user approves an invoice, downloads the remittance, types a reference and saves with Command S, while Handoff's Record screen counts screenshots, clicks and keys and lists the clicked buttons. Note: a typed note, "Only approve when the purchase order number matches the invoice". Exclude: a look at the news is recorded, and a payslip window on the never-record list pauses the recording. Check: the Review screen lists the apps and window titles captured and the 11 second break. Guide: a local model writes six steps, with the note as the Why on its step and the news folded away as a detour; one step title is wrong and can be edited. Export: guide, screenshots with clicks marked in red, and playbook.json for an AI agent; the task usually takes 1 minute over 3 runs.</desc>
<defs>{"".join(defs)}</defs>
<style>{STYLE}</style>
{"".join(parts)}
</svg>
"""

out = Path(__file__).resolve().parent.parent / "docs" / "how-it-works.svg"
out.write_text(svg, encoding="utf-8")
print(f"wrote {out} ({len(svg) // 1024} KB)")
