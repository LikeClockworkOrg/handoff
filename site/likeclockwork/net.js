// The network behind every page on likeclockwork.org: blue points drifting, joined by a line when
// two come close, as the old home page's particles.js background was set up (80 points to 800 by
// 1000 pixels, joined within 150 pixels). One canvas fixed behind the page's root (.lc or .ho),
// so it shows on the white ground and, faintly, through the pale panels (their --paper is a
// little see-through). The pointer joins the points near it, and scrolling nudges them along.
// It stops while the tab is hidden; with reduced motion it is drawn once and stays still. Without
// the script the page is plain. Loaded by the home, Products and Handoff pages and the docs.
// A file of its own because WordPress turns "&&" in a page's inline script into "&#038;&#038;".
(function () {
  var root = document.querySelector('.lc, .ho');
  if (!root || !window.requestAnimationFrame) return;

  var BLUE = '30, 162, 236';                    // --accent, #1ea2ec
  var PER_AREA = 80 / (800 * 1000);             // points per square pixel, as particles.js counted
  var MAX = 150, LINK = 150, POINTER = 180;     // most points; join distance; pointer's reach
  var SPEED = 60;                               // fastest drift, pixels a second on each axis
  var SCROLL = 0.25;                            // how far the points move with the page

  var reduce = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)');
  var fine = window.matchMedia && window.matchMedia('(hover: hover) and (pointer: fine)');

  var canvas = document.createElement('canvas');
  canvas.setAttribute('aria-hidden', 'true');
  canvas.style.cssText = 'position:fixed;left:0;top:0;width:100%;height:100%;z-index:-1;' +
    'pointer-events:none;opacity:0;transition:opacity 1200ms ease';
  var ctx = canvas.getContext('2d');
  if (!ctx) return;
  root.style.isolation = 'isolate';             // the canvas sits on the root's own ground
  root.insertBefore(canvas, root.firstChild);

  var w = 0, h = 0, dots = [], running = false, last = 0, frame = 0, pointer = null;
  var scrollY = window.pageYOffset;

  function makeDot(x, y) {
    return {
      x: x, y: y,
      vx: (Math.random() - 0.5) * 2 * SPEED,
      vy: (Math.random() - 0.5) * 2 * SPEED,
      r: Math.max(0.6, Math.random() * 3)
    };
  }

  function size() {
    var nw = window.innerWidth, nh = window.innerHeight;
    if (!nw || !nh || (nw === w && nh === h)) return;
    var ratio = Math.min(window.devicePixelRatio || 1, 2);
    canvas.width = nw * ratio;
    canvas.height = nh * ratio;
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    // Keep the points already there, spread to the new size, and add or drop to the new count.
    dots.forEach(function (d) { if (w) { d.x *= nw / w; d.y *= nh / h; } });
    w = nw; h = nh;
    var n = Math.min(MAX, Math.round(w * h * PER_AREA));
    while (dots.length < n) dots.push(makeDot(Math.random() * w, Math.random() * h));
    dots.length = n;
    draw();
  }

  // A point that leaves comes back in at the far side, at a new place along it.
  function wrap(d) {
    if (d.x < -LINK / 2) { d.x = w + LINK / 2; d.y = Math.random() * h; }
    else if (d.x > w + LINK / 2) { d.x = -LINK / 2; d.y = Math.random() * h; }
    if (d.y < -LINK / 2) { d.y = h + LINK / 2; d.x = Math.random() * w; }
    else if (d.y > h + LINK / 2) { d.y = -LINK / 2; d.x = Math.random() * w; }
  }

  function move(dt) {
    for (var i = 0; i < dots.length; i++) {
      var d = dots[i];
      d.x += d.vx * dt;
      d.y += d.vy * dt;
      wrap(d);
    }
  }

  function draw() {
    ctx.clearRect(0, 0, w, h);
    ctx.lineWidth = 1;
    for (var i = 0; i < dots.length; i++) {
      var a = dots[i];
      for (var j = i + 1; j < dots.length; j++) {
        var b = dots[j], dx = a.x - b.x, dy = a.y - b.y;
        if (dx > LINK || dx < -LINK || dy > LINK || dy < -LINK) continue;
        var dist = Math.sqrt(dx * dx + dy * dy);
        if (dist < LINK) {
          ctx.strokeStyle = 'rgba(' + BLUE + ',' + (0.4 * (1 - dist / LINK)).toFixed(3) + ')';
          ctx.beginPath(); ctx.moveTo(a.x, a.y); ctx.lineTo(b.x, b.y); ctx.stroke();
        }
      }
      if (pointer) {
        var px = a.x - pointer.x, py = a.y - pointer.y, pd = Math.sqrt(px * px + py * py);
        if (pd < POINTER) {
          ctx.strokeStyle = 'rgba(' + BLUE + ',' + (0.6 * (1 - pd / POINTER)).toFixed(3) + ')';
          ctx.beginPath(); ctx.moveTo(a.x, a.y); ctx.lineTo(pointer.x, pointer.y); ctx.stroke();
        }
      }
    }
    ctx.fillStyle = 'rgba(' + BLUE + ',0.5)';
    for (var k = 0; k < dots.length; k++) {
      ctx.beginPath(); ctx.arc(dots[k].x, dots[k].y, dots[k].r, 0, Math.PI * 2); ctx.fill();
    }
  }

  function tick(t) {
    if (!running) return;
    var dt = last ? Math.min((t - last) / 1000, 0.05) : 0;
    last = t;
    move(dt);
    draw();
    frame = requestAnimationFrame(tick);
  }
  function still() { return document.hidden || (reduce && reduce.matches); }
  function start() {
    if (running || still()) return;
    running = true; last = 0;
    frame = requestAnimationFrame(tick);
  }
  function stop() { running = false; cancelAnimationFrame(frame); }

  size();
  canvas.style.opacity = '1';
  window.addEventListener('resize', size);
  document.addEventListener('visibilitychange', function () { document.hidden ? stop() : start(); });
  if (reduce && reduce.addEventListener) {
    reduce.addEventListener('change', function () { if (reduce.matches) { stop(); draw(); } else start(); });
  }

  // Scrolling carries the points a little way with the page, so the network has depth.
  window.addEventListener('scroll', function () {
    var y = window.pageYOffset, dy = (y - scrollY) * SCROLL;
    scrollY = y;
    if (still() || !dy) return;
    for (var i = 0; i < dots.length; i++) { dots[i].y -= dy; wrap(dots[i]); }
  }, { passive: true });

  // The pointer joins the points near it; nothing follows a finger.
  window.addEventListener('pointermove', function (e) {
    if (!fine || !fine.matches || e.pointerType !== 'mouse') return;
    pointer = { x: e.clientX, y: e.clientY };
    if (!running) draw();
  }, { passive: true });
  document.documentElement.addEventListener('pointerleave', function () { pointer = null; if (!running) draw(); });

  start();
})();
