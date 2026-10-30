// JXA helper for the macOS end-to-end test. Finds UI elements of an app by role and name and
// prints or clicks them. Usage:
//   osascript -l JavaScript ax.js list  <process> [maxDepth]
//   osascript -l JavaScript ax.js find  <process> <role> <name> [n]  -> "x y w h" of the n-th match
//   osascript -l JavaScript ax.js press <process> <role> <name> [n]  -> AXPress the n-th match
//   osascript -l JavaScript ax.js show  <process> <role> <name> [n]  -> scroll it into view
// n counts from 0 (default); -1 is the last match.
//   osascript -l JavaScript ax.js text  <process>                    -> all static text, one per line
// <name> matches the element's title, description or value (exact, then prefix).
// With AX_WIN set, the window of that title is searched instead of the largest one.
function run(argv) {
  const [cmd, proc, a, b, nth] = argv;
  const se = Application("System Events");
  const p = se.processes.byName(proc);
  // The main window is the largest one: popups such as a text field's suggestion list are
  // separate, small windows that can sit in front of it.
  let win = p.windows[0];
  try {
    const area = (w) => { const [a, b] = w.size(); return a * b; };
    for (const w of p.windows()) if (area(w) > area(win)) win = w;
  } catch (_) {}
  // The environment, read through Foundation (getenv of an unset name crashes JXA).
  ObjC.import("Foundation");
  const env = ObjC.deepUnwrap($.NSProcessInfo.processInfo.environment);
  const wanted = env.AX_WIN;
  if (wanted) {
    for (const w of p.windows()) {
      try { if (w.name() === wanted) win = w; } catch (_) {}
    }
  }
  const out = [];
  const label = (e) => {
    const parts = [];
    for (const k of ["title", "description", "value", "name"]) {
      try { const v = e[k](); if (v !== null && v !== undefined && v !== "") parts.push(String(v)); } catch (_) {}
    }
    return parts;
  };
  const walk = (e, depth, max, visit) => {
    if (depth > max) return false;
    let kids = [];
    try { kids = e.uiElements(); } catch (_) {}
    for (const k of kids) {
      if (visit(k, depth)) return true;
      if (walk(k, depth + 1, max, visit)) return true;
    }
    return false;
  };
  if (cmd === "list") {
    walk(win, 0, Number(a || 30), (e, d) => {
      let role = ""; try { role = e.role(); } catch (_) {}
      out.push("  ".repeat(d) + role + " " + JSON.stringify(label(e)));
      return false;
    });
    return out.join("\n");
  }
  if (cmd === "text") {
    walk(win, 0, 40, (e) => {
      let role = ""; try { role = e.role(); } catch (_) {}
      if (role === "AXStaticText") { const l = label(e); if (l.length) out.push(l[l.length - 1]); }
      return false;
    });
    return out.join("\n");
  }
  if (cmd === "find" || cmd === "press" || cmd === "show") {
    let hit = null;
    for (const exact of [true, false]) {
      const hits = [];
      walk(win, 0, 40, (e) => {
        let role = ""; try { role = e.role(); } catch (_) {}
        if (role === a && label(e).some((l) => exact ? l === b : l.startsWith(b))) hits.push(e);
        return false;
      });
      const n = Number(nth || 0);
      hit = hits[n < 0 ? hits.length + n : n] || null;
      if (hit) break;
    }
    if (!hit) throw new Error("not found: " + a + " " + b);
    if (cmd === "press") { hit.actions.byName("AXPress").perform(); return "pressed"; }
    if (cmd === "show") { try { hit.actions.byName("AXScrollToVisible").perform(); } catch (_) {} return "shown"; }
    const [x, y] = hit.position(); const [w, h] = hit.size();
    return [x, y, w, h].map(Math.round).join(" ");
  }
  throw new Error("unknown command " + cmd);
}
