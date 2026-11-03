// Handoff's page on likeclockwork.org (page.html). Without this script the page still reads in
// full: every stage of "How it works" shows, and the download buttons go to the latest release.
// With it: the download for this computer, the recording window's crossfade, the stage slider,
// entrances, and the video playing while it is on screen.
// A file of its own because WordPress turns "&&" in a page's inline script into "&#038;&#038;".
(function () {
  var root = document.querySelector('.ho');
  if (!root) return;
  root.classList.add('js');
  var reduce = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  var REPO = 'LikeClockworkOrg/handoff-releases';

  function all(sel, el) { return Array.prototype.slice.call((el || root).querySelectorAll(sel)); }
  function el(tag, attrs, text) {
    var e = document.createElement(tag);
    for (var k in attrs || {}) e.setAttribute(k, attrs[k]);
    if (text != null) e.textContent = text;
    return e;
  }

  // Entrances: each section's parts rise in turn as it arrives, once.
  var reveals = all('.ho-reveal');
  reveals.forEach(function (r) {
    var sib = all('.ho-reveal', r.parentNode).filter(function (x) { return x.parentNode === r.parentNode; });
    r.style.setProperty('--i', Math.min(sib.indexOf(r), 5));
  });
  if ('IntersectionObserver' in window) {
    var io = new IntersectionObserver(function (entries) {
      entries.forEach(function (e) {
        if (e.isIntersecting) { e.target.classList.add('is-in'); io.unobserve(e.target); }
      });
    }, { rootMargin: '0px 0px -8% 0px' });
    reveals.forEach(function (r) { io.observe(r); });
  } else {
    reveals.forEach(function (r) { r.classList.add('is-in'); });
  }

  // The recording window: its clock moves on, one screenshot every few seconds.
  var stage = root.querySelector('[data-stage]');
  if (stage && !reduce) {
    var shots = all('img', stage), at = 0, timer = null;
    function step() {
      shots[at].classList.remove('is-on');
      at = (at + 1) % shots.length;
      shots[at].classList.add('is-on');
    }
    function run() { if (!timer) timer = setInterval(step, 5500); }
    function stop() { clearInterval(timer); timer = null; }
    shots.forEach(function (s) { s.loading = 'eager'; });
    document.addEventListener('visibilitychange', function () { document.hidden ? stop() : run(); });
    run();
  }

  // How it works: the slider swaps the stage.
  var how = root.querySelector('[data-how]'), track = root.querySelector('[data-how-track]');
  if (how && track) {
    var stages = all('.ho-how__stage', how), names = all('.ho-how__names li', track);
    var input = track.querySelector('input');
    var fill = el('span', { class: 'ho-how__fill', 'aria-hidden': 'true' });
    track.insertBefore(fill, input);
    var labels = ['Record', 'Check', 'Write', 'Export'];
    function show(n) {
      stages.forEach(function (s, i) { s.classList.toggle('is-on', i === n); });
      names.forEach(function (s, i) { s.classList.toggle('is-on', i === n); });
      input.setAttribute('aria-valuetext', labels[n]);
      track.style.setProperty('--p', (n / 3 * 100) + '%');
      fill.style.width = 'calc(' + (n / 3) + ' * (100% - 32px))';
    }
    input.addEventListener('input', function () { show(+input.value); });
    names.forEach(function (li, i) {
      li.style.cursor = 'pointer';
      li.addEventListener('click', function () { input.value = i; show(i); });
    });
    track.hidden = false;
    show(0);
  }

  // The video overview plays while it is on screen.
  var video = root.querySelector('.ho-gets video');
  if (video) {
    if (reduce || !('IntersectionObserver' in window)) {
      video.controls = true;
    } else {
      new IntersectionObserver(function (entries) {
        entries.forEach(function (e) {
          if (e.isIntersecting) { video.preload = 'auto'; var p = video.play(); if (p && p.catch) p.catch(function () { video.controls = true; }); }
          else video.pause();
        });
      }, { threshold: 0.4 }).observe(video);
    }
  }

  // Downloads: the latest release of the public mirror, and the file for this computer.
  var KINDS = [
    { key: 'mac-arm', re: /_aarch64\.dmg$/, os: 'Mac', label: 'Apple silicon (M1 and later)', kind: 'Disk image' },
    { key: 'mac-intel', re: /_x64\.dmg$/, os: 'Mac', label: 'Intel', kind: 'Disk image' },
    { key: 'win-exe', re: /-setup\.exe$/, os: 'Windows', label: 'Installer', kind: 'For most people' },
    { key: 'win-msi', re: /\.msi$/, os: 'Windows', label: 'MSI package', kind: 'For IT to deploy' },
    { key: 'linux-appimage', re: /\.AppImage$/, os: 'Linux', label: 'AppImage', kind: 'Runs on most distributions' },
    { key: 'linux-deb', re: /\.deb$/, os: 'Linux', label: '.deb', kind: 'Debian, Ubuntu' },
    { key: 'linux-rpm', re: /\.rpm$/, os: 'Linux', label: '.rpm', kind: 'Fedora, openSUSE' },
    { key: 'video', re: /whats-new\.mp4$/, os: 'Video', label: "What's new", kind: 'About a minute' }
  ];
  function size(b) { return (b / 1048576).toFixed(b < 10485760 ? 1 : 0) + ' MB'; }
  // The platform the browser reports, then its user agent; phones and tablets get the list.
  function platform() {
    var ua = navigator.userAgent || '';
    var p = (navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || '';
    if (/iPhone|iPad|iPod|Android|CrOS|Chrome OS/i.test(p + ' ' + ua) || (/Mac/i.test(p) && navigator.maxTouchPoints > 1)) return 'other';
    if (/Mac/i.test(p)) return 'mac';
    if (/Win/i.test(p)) return 'win';
    if (/Linux|X11/i.test(p)) return 'linux';
    if (/Macintosh/.test(ua)) return 'mac';
    if (/Windows/.test(ua)) return 'win';
    if (/Linux/.test(ua)) return 'linux';
    return 'other';
  }
  // Only Chromium browsers tell an Apple silicon Mac from an Intel one.
  function macChip() {
    var d = navigator.userAgentData;
    if (!d || !d.getHighEntropyValues) return Promise.resolve(null);
    return d.getHighEntropyValues(['architecture']).then(function (v) {
      return v.architecture === 'arm' ? 'arm' : v.architecture === 'x86' ? 'intel' : null;
    }, function () { return null; });
  }

  function render(release, chip) {
    var files = {};
    release.assets.forEach(function (a) {
      KINDS.forEach(function (k) { if (k.re.test(a.name) && !files[k.key]) files[k.key] = a; });
    });
    var version = release.tag_name.replace(/^v/, '');
    var date = new Date(release.published_at).toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric' });
    var os = platform(), main = null, label = 'Download Handoff', alt = null, note = '', hint = '';

    if (os === 'mac') {
      var intel = chip === 'intel';
      main = intel ? files['mac-intel'] : files['mac-arm'];
      var other = intel ? files['mac-arm'] : files['mac-intel'];
      label = 'Download for Mac';
      note = intel ? 'Intel' : 'Apple silicon';
      if (other) alt = { href: other.browser_download_url, text: intel ? 'Apple silicon Mac?' : 'Intel Mac?' };
      hint = chip ? '' : 'Not sure which Mac? Apple menu, About This Mac: “Chip” means Apple silicon, “Processor” means Intel.';
    } else if (os === 'win') {
      main = files['win-exe']; label = 'Download for Windows'; note = 'preview';
      hint = 'A preview, not yet signed: if Windows says it protected your PC, choose More info, then Run anyway.';
    } else if (os === 'linux') {
      main = files['linux-appimage']; label = 'Download for Linux'; note = 'AppImage, preview';
      alt = { href: '#all-downloads', text: '.deb or .rpm?', open: true };
    }

    all('[data-dl="button"]').forEach(function (b) {
      if (main) { b.href = main.browser_download_url; b.textContent = label; }
      else { b.href = '#all-downloads'; b.textContent = 'Download for Mac, Windows or Linux'; b.addEventListener('click', openList); }
    });
    all('[data-dl="alt"]').forEach(function (a) {
      if (!alt) return;
      a.href = alt.href; a.textContent = alt.text; a.hidden = false;
      if (alt.open) a.addEventListener('click', openList);
    });
    all('[data-dl="meta"]').forEach(function (m) {
      m.textContent = '';
      m.appendChild(document.createTextNode('Free. Version ' + version + ', ' + date + (main ? ', ' + note + ', ' + size(main.size) : '') + '. '));
      m.appendChild(el('a', { href: release.html_url }, "What's new"));
    });
    all('[data-dl="hint"]').forEach(function (h) { if (hint) { h.textContent = hint; h.hidden = false; } });

    var rows = root.querySelector('[data-dl="rows"]'), sums = [];
    if (rows) {
      KINDS.forEach(function (k) {
        var f = files[k.key];
        if (!f) return;
        var tr = el('tr'), td = el('td');
        tr.appendChild(el('th', { scope: 'row' }, k.os));
        td.appendChild(el('a', { href: f.browser_download_url }, k.label));
        td.appendChild(el('span', { class: 'ho-kind' }, ', ' + k.kind.charAt(0).toLowerCase() + k.kind.slice(1)));
        tr.appendChild(td);
        tr.appendChild(el('td', null, size(f.size)));
        rows.appendChild(tr);
        if (f.digest && /^sha256:/.test(f.digest)) sums.push(f.digest.slice(7) + '  ' + f.name);
      });
      root.querySelector('[data-dl="table"]').hidden = false;
      root.querySelector('[data-dl="fallback"]').hidden = true;
      if (sums.length) {
        root.querySelector('[data-dl="sums"]').textContent = sums.join('\n');
        root.querySelector('[data-dl="sums-box"]').hidden = false;
      }
    }
  }
  function openList(e) {
    var d = document.getElementById('all-downloads');
    if (d) { d.open = true; if (e) { e.preventDefault(); d.scrollIntoView({ behavior: reduce ? 'auto' : 'smooth', block: 'start' }); } }
  }

  if (window.fetch) {
    Promise.all([
      fetch('https://api.github.com/repos/' + REPO + '/releases/latest', { headers: { Accept: 'application/vnd.github+json' } })
        .then(function (r) { if (!r.ok) throw new Error('GitHub answered ' + r.status); return r.json(); }),
      macChip()
    ]).then(function (v) { render(v[0], v[1]); }, function () { /* the links to the releases page stay */ });
  }
})();
