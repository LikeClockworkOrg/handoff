// LikeClockwork's home and Products pages (page.html, products.html): the entrances of each
// section's parts. The network behind the pages is net.js.
// A file of its own because WordPress turns "&&" in a page's inline script into "&#038;&#038;".
(function () {
  var root = document.querySelector('.lc');
  if (root) entrances(root);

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
