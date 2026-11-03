// The network behind the first screen of LikeClockwork's pages (page.html, products.html): blue
// points drifting, joined by a line when two come close, the way the old home page's particles.js
// background was set up (80 points to 800 by 1000 pixels, joined within 150 pixels). Drawn on a
// canvas in [data-net]. The pointer, where there is one, joins the points near it.
// Also the entrances of each section's parts. The network stops while it is off screen or the tab is hidden; with reduced motion it is drawn once and
// stays still. Without the script the field is plain.
// A file of its own because WordPress turns "&&" in a page's inline script into "&#038;&#038;".
(function () {
  var root = document.querySelector('.lc');
  if (root) entrances(root);

  var BLUE = '30, 162, 236';                    // --accent, #1ea2ec
  var PER_AREA = 80 / (800 * 1000);             // points per square pixel, as particles.js counted
  var MAX = 150, LINK = 150, POINTER = 180;     // most points; join distance; pointer's reach
  var SPEED = 60;                               // fastest drift, pixels a second on each axis

  var reduce = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)');
  var fine = window.matchMedia && window.matchMedia('(hover: hover) and (pointer: fine)');

  Array.prototype.forEach.call(document.querySelectorAll('[data-net]'), function (field) {
    var canvas = document.createElement('canvas');
    canvas.className = 'lc-net';
    canvas.setAttribute('aria-hidden', 'true');
    field.insertBefore(canvas, field.firstChild);
    var ctx = canvas.getContext('2d');
    if (!ctx) return;
    var density = parseFloat(field.getAttribute('data-net')) || 1;

    var w = 0, h = 0, dots = [], seen = false, running = false, last = 0, frame = 0;
    var pointer = null;

    function makeDot(x, y) {
      return {
        x: x, y: y,
        vx: (Math.random() - 0.5) * 2 * SPEED,
        vy: (Math.random() - 0.5) * 2 * SPEED,
        r: Math.max(0.6, Math.random() * 3)
      };
    }

    function size() {
      var box = field.getBoundingClientRect();
      var nw = Math.round(box.width), nh = Math.round(box.height);
      if (!nw || !nh || (nw === w && nh === h)) return;
      var ratio = Math.min(window.devicePixelRatio || 1, 2);
      canvas.width = nw * ratio;
      canvas.height = nh * ratio;
      ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
      // Keep the points already there, scaled to the new size, and add or drop to the new count.
      dots.forEach(function (d) { if (w) { d.x *= nw / w; d.y *= nh / h; } });
      w = nw; h = nh;
      var n = Math.min(MAX, Math.round(w * h * PER_AREA * density));
      while (dots.length < n) dots.push(makeDot(Math.random() * w, Math.random() * h));
      dots.length = n;
      draw();
    }

    function move(dt) {
      for (var i = 0; i < dots.length; i++) {
        var d = dots[i];
        d.x += d.vx * dt;
        d.y += d.vy * dt;
        // A point that drifts out comes back in at the far side, at a new place along it.
        if (d.x < -LINK / 2) { d.x = w + LINK / 2; d.y = Math.random() * h; }
        else if (d.x > w + LINK / 2) { d.x = -LINK / 2; d.y = Math.random() * h; }
        if (d.y < -LINK / 2) { d.y = h + LINK / 2; d.x = Math.random() * w; }
        else if (d.y > h + LINK / 2) { d.y = -LINK / 2; d.x = Math.random() * w; }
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
    function start() {
      if (running || !seen || document.hidden || (reduce && reduce.matches)) return;
      running = true; last = 0;
      frame = requestAnimationFrame(tick);
    }
    function stop() { running = false; cancelAnimationFrame(frame); }

    size();
    canvas.classList.add('is-on');

    if ('ResizeObserver' in window) new ResizeObserver(size).observe(field);
    else window.addEventListener('resize', size);

    if ('IntersectionObserver' in window) {
      new IntersectionObserver(function (entries) {
        seen = entries[entries.length - 1].isIntersecting;
        seen ? start() : stop();
      }).observe(field);
    } else { seen = true; start(); }

    document.addEventListener('visibilitychange', function () { document.hidden ? stop() : start(); });
    if (reduce) {
      var onReduce = function () { if (reduce.matches) { stop(); draw(); } else start(); };
      if (reduce.addEventListener) reduce.addEventListener('change', onReduce);
    }

    // The pointer joins the points near it; nothing follows a finger.
    field.addEventListener('pointermove', function (e) {
      if (!fine || !fine.matches) return;
      var box = canvas.getBoundingClientRect();
      pointer = { x: e.clientX - box.left, y: e.clientY - box.top };
      if (!running) draw();
    });
    field.addEventListener('pointerleave', function () { pointer = null; if (!running) draw(); });
  });

  // Entrances: the parts of each section rise in turn as it arrives, once (home.css).
  function entrances(root) {
    root.classList.add('js');
    Array.prototype.forEach.call(root.querySelectorAll('.lc-reveal-all > *'), function (e) { e.classList.add('lc-reveal'); });
    var parts = Array.prototype.slice.call(root.querySelectorAll('.lc-reveal'));
    parts.forEach(function (p) {
      var sib = Array.prototype.filter.call(p.parentNode.children, function (x) { return x.classList.contains('lc-reveal'); });
      p.style.setProperty('--i', Math.min(sib.indexOf(p), 5));
    });
    if (!('IntersectionObserver' in window)) { parts.forEach(function (p) { p.classList.add('is-in'); }); return; }
    var io = new IntersectionObserver(function (entries) {
      entries.forEach(function (e) { if (e.isIntersecting) { e.target.classList.add('is-in'); io.unobserve(e.target); } });
    });
    parts.forEach(function (p) { io.observe(p); });
  }
})();
