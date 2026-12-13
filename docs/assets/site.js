// aVIary website: scroll effects, live mod list, product-photo tabs and the animated showcases.
// No cookies, no analytics; the only request goes to the public signed mod list on GitHub.
(function () {
  'use strict';
  var reduce = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  var $ = function (sel, root) { return (root || document).querySelector(sel); };
  var $$ = function (sel, root) { return Array.prototype.slice.call((root || document).querySelectorAll(sel)); };
  var wait = function (ms) { return new Promise(function (r) { setTimeout(r, ms); }); };

  // Nav border once scrolled.
  var nav = $('.nav');
  var onScroll = function () { nav.classList.toggle('scrolled', window.scrollY > 8); drawFlight(); };
  window.addEventListener('scroll', onScroll, { passive: true });

  // The flight path draws itself as you scroll.
  var path = $('#flightPath'), flight = $('.flight');
  var len = path ? path.getTotalLength() : 0;
  if (path) { path.style.strokeDasharray = '6 9'; }
  function drawFlight() {
    if (!path || reduce) return;
    var max = document.documentElement.scrollHeight - window.innerHeight;
    var p = Math.min(1, Math.max(0, window.scrollY / (max || 1)));
    flight.style.clipPath = 'inset(0 0 ' + (100 - p * 100) + '% 0)';
  }
  onScroll();

  // Reveal on scroll.
  var revealIO = new IntersectionObserver(function (entries) {
    entries.forEach(function (e) { if (e.isIntersecting) { e.target.classList.add('in'); revealIO.unobserve(e.target); } });
  }, { rootMargin: '0px 0px -10% 0px' });
  $$('.show-copy, .stage, .section-head, .features article, .step, .chain li, .safe-copy, .window.big, .faq details, .final > *').forEach(function (el, i) {
    el.classList.add('reveal');
    el.style.transitionDelay = (i % 3) * 70 + 'ms';
    revealIO.observe(el);
  });

  // Hero screenshot follows the pointer a little.
  var tilt = $('[data-tilt] .window');
  if (tilt && !reduce && window.matchMedia('(pointer: fine)').matches) {
    window.addEventListener('pointermove', function (e) {
      var x = e.clientX / window.innerWidth - 0.5, y = e.clientY / window.innerHeight - 0.5;
      tilt.style.transform = 'rotateY(' + (-9 + x * 8) + 'deg) rotateX(' + (4 - y * 6) + 'deg)';
    });
  }

  // Live: the mods in the signed list (names, first screenshot, count).
  fetch('https://raw.githubusercontent.com/CrumbleCode/aVIary-registry/published/index.json')
    .then(function (r) { return r.ok ? r.json() : Promise.reject(); })
    .then(function (idx) {
      var mods = (idx.mods || []).slice().sort(function (a, b) { return (b.downloads || 0) + 15 * (b.stars || 0) - (a.downloads || 0) - 15 * (a.stars || 0); });
      var count = $('[data-count="mods"]');
      if (count && mods.length) count.textContent = mods.length;
      var track = $('#marquee');
      if (!track || !mods.length) return;
      track.textContent = '';
      var add = function (m) {
        var a = document.createElement('a');
        a.href = 'open/?mod=' + encodeURIComponent(m.id);
        a.title = (m.summary && m.summary.en) || m.name;
        var img = (m.images || [])[0];
        if (img && img.indexOf('https://raw.githubusercontent.com/') === 0) {
          var i = document.createElement('img');
          i.src = img; i.alt = ''; i.loading = 'lazy';
          a.appendChild(i);
        } else {
          var ph = document.createElement('span');
          ph.className = 'ph';
          ph.textContent = (m.name || '?').charAt(0);
          a.appendChild(ph);
        }
        a.appendChild(document.createTextNode(m.name));
        track.appendChild(a);
      };
      mods.forEach(add);
      mods.forEach(add); // twice, for a seamless loop
    })
    .catch(function () { /* keep the built-in names */ });

  // Product photo tabs.
  var captions = {
    'discover-grid': 'Discover: every mod in the list, with screenshots, popularity and whether it fits your build.',
    modpage: 'A mod page: how to use it, what it needs, every version, and an honest answer to "can I trust this?".',
    mymods: 'My mods: switch mods on and off, switch whole mod lists, and update everything at once.',
    characters: 'Categories, from gameplay and vehicles to co-op, menus and character swaps.',
    share: 'Share a mod list as one line or a link. Whoever opens it gets the missing mods installed.'
  };
  var shot = $('#shot'), caption = $('#caption');
  $$('.tabs button').forEach(function (b) {
    b.addEventListener('click', function () {
      $$('.tabs button').forEach(function (x) { x.setAttribute('aria-selected', String(x === b)); });
      var name = b.getAttribute('data-shot');
      shot.classList.add('fade');
      setTimeout(function () {
        shot.src = 'img/' + name + '.webp';
        caption.textContent = captions[name] || '';
        shot.onload = function () { shot.classList.remove('fade'); };
      }, reduce ? 0 : 180);
    });
  });

  // Copy buttons.
  $$('[data-copy]').forEach(function (b) {
    b.addEventListener('click', function () {
      var t = $('#' + b.getAttribute('data-copy')).textContent;
      navigator.clipboard.writeText(t).then(function () {
        b.textContent = 'Copied';
        setTimeout(function () { b.textContent = 'Copy'; }, 1600);
      });
    });
  });

  // ----- animated showcases: each loops while it is on screen -----
  var demos = {
    install: function (st, alive) {
      var btn = $('[data-el=btn]', st), bar = $('[data-el=progress]', st), fill = $('i', bar),
        toast = $('[data-el=toast]', st), cur = $('[data-el=cursor]', st);
      var moveTo = function (el, dx, dy) {
        var s = st.getBoundingClientRect(), r = el.getBoundingClientRect();
        cur.style.transform = 'translate(' + (r.left - s.left + r.width * dx) + 'px,' + (r.top - s.top + r.height * dy) + 'px)';
      };
      return (async function loop() {
        while (alive()) {
          btn.textContent = 'Install'; btn.className = 'mock-btn';
          bar.classList.remove('on'); fill.style.transition = 'none'; fill.style.width = '0';
          toast.classList.remove('on');
          cur.style.transition = 'none';
          cur.style.transform = 'translate(' + (st.clientWidth * 0.15) + 'px,' + (st.clientHeight * 0.85) + 'px)';
          await wait(700); if (!alive()) return;
          cur.style.transition = '';
          moveTo(btn, 0.45, 0.55);
          await wait(1100); if (!alive()) return;
          btn.classList.add('pressed');
          await wait(180);
          btn.classList.remove('pressed'); btn.textContent = 'Installing…'; btn.classList.add('done');
          bar.classList.add('on');
          void fill.offsetWidth;
          fill.style.transition = 'width 1.6s cubic-bezier(.4,0,.2,1)'; fill.style.width = '100%';
          cur.style.transform = 'translate(' + (st.clientWidth * 0.9) + 'px,' + (st.clientHeight * 0.95) + 'px)';
          await wait(1700); if (!alive()) return;
          btn.textContent = 'On ✓';
          toast.classList.add('on');
          await wait(2800);
        }
      })();
    },
    lists: function (st, alive) {
      var name = $('[data-el=listname]', st), sel = name;
      var sets = [
        ['Story mode', ['kerosene', 'radio', 'sunburn']],
        ['Co-op night', ['vimp', 'radio']],
        ['Car meet', ['stance', 'radio', 'sunburn']]
      ];
      var apply = function (on) {
        $$('li', st).forEach(function (li, i) {
          var is = on.indexOf(li.getAttribute('data-mod')) >= 0;
          setTimeout(function () {
            $('.switch', li).classList.toggle('on', is);
            li.classList.toggle('off', !is);
          }, i * 110);
        });
      };
      return (async function loop() {
        var i = 0;
        while (alive()) {
          var s = sets[i % sets.length];
          sel.classList.add('flash');
          name.textContent = s[0];
          apply(s[1]);
          await wait(500); sel.classList.remove('flash');
          await wait(2400);
          i++;
        }
      })();
    },
    share: function (st, alive) {
      var code = $('[data-el=code]', st), dlg = $('[data-el=dialog]', st), post = $('.mock-post', st);
      var full = 'AVIARY-LIST:eyJhdmlhcnlfbW9kbGlzdCI6MSwibmFtZSI6IkNvLW9wIG5pZ2h0IiwibW9kcyI6W3siaWQiOiJ2aS1tcCJ9XX0';
      return (async function loop() {
        while (alive()) {
          code.textContent = ''; dlg.classList.remove('on'); post.classList.remove('back');
          await wait(600);
          for (var i = 0; i <= full.length && alive(); i += 3) { code.textContent = full.slice(0, i); await wait(28); }
          await wait(900); if (!alive()) return;
          post.classList.add('back'); dlg.classList.add('on');
          await wait(4200);
        }
      })();
    },
    updates: function (st, alive) {
      var all = $('[data-el=all]', st), pills = $$('[data-el=u]', st), ems = $$('em[data-to]', st);
      var from = ems.map(function (e) { return e.textContent; });
      return (async function loop() {
        while (alive()) {
          all.textContent = 'Update all (3)'; all.className = 'mock-btn';
          pills.forEach(function (p) { p.classList.remove('gone'); });
          ems.forEach(function (e, i) { e.textContent = from[i]; e.classList.remove('new'); });
          await wait(1600); if (!alive()) return;
          all.classList.add('pressed'); await wait(180); all.classList.remove('pressed');
          all.textContent = 'Updating…'; all.classList.add('done');
          for (var i = 0; i < ems.length && alive(); i++) {
            await wait(650);
            pills[i].classList.add('gone');
            ems[i].textContent = ems[i].getAttribute('data-to');
            ems[i].classList.add('new');
          }
          all.textContent = 'All up to date';
          await wait(2600);
        }
      })();
    }
  };

  // Final frames for "reduce motion": the result, without the movement.
  var still = {
    install: function (st) { $('[data-el=btn]', st).textContent = 'On ✓'; $('[data-el=toast]', st).classList.add('on'); $('[data-el=cursor]', st).style.display = 'none'; },
    lists: function (st) { $$('li', st).forEach(function (li) { var on = ['vimp', 'radio'].indexOf(li.getAttribute('data-mod')) >= 0; $('.switch', li).classList.toggle('on', on); li.classList.toggle('off', !on); }); $('[data-el=listname]', st).textContent = 'Co-op night'; },
    share: function (st) { $('[data-el=code]', st).textContent = 'AVIARY-LIST:eyJhdmlhcnlfbW9kbGlzdCI6MSwibmFtZSI6IkNvLW9wIG5pZ2h0In0'; $('[data-el=dialog]', st).classList.add('on'); $('.mock-post', st).classList.add('back'); },
    updates: function (st) { $$('[data-el=u]', st).forEach(function (p) { p.classList.add('gone'); }); $$('em[data-to]', st).forEach(function (e) { e.textContent = e.getAttribute('data-to'); e.classList.add('new'); }); $('[data-el=all]', st).textContent = 'All up to date'; }
  };

  $$('[data-demo]').forEach(function (st) {
    var kind = st.getAttribute('data-demo');
    if (reduce) { still[kind](st); return; }
    var running = false, visible = false, gen = 0;
    var io = new IntersectionObserver(function (entries) {
      visible = entries[0].isIntersecting;
      if (visible && !running) {
        running = true;
        var my = ++gen;
        demos[kind](st, function () { return visible && my === gen && !document.hidden; }).then(function () { running = false; });
      }
    }, { threshold: 0.35 });
    io.observe(st);
    document.addEventListener('visibilitychange', function () {
      if (!document.hidden && visible && !running) { io.unobserve(st); io.observe(st); }
    });
  });
})();
