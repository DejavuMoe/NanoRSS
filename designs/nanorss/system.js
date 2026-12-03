// Spec page runtime: token values are read from the rendered page, contrast is measured in the current theme, and
// component specimens are taken from the captured production states in the prototype pages. Prototype only.
(function spec(doc, win) {
  'use strict';
  var root = doc.documentElement;
  var css = function (name) { return win.getComputedStyle(root).getPropertyValue(name).trim(); };
  var names = function (el, attr) { return el.getAttribute(attr).split(/\s+/).filter(Boolean); };
  var el = function (tag, cls, text) {
    var e = doc.createElement(tag);
    if (cls) e.className = cls;
    if (text != null) e.textContent = text;
    return e;
  };

  // ---- colour and contrast ----
  var probe = el('span');
  probe.style.position = 'absolute';
  probe.style.visibility = 'hidden';
  doc.body.append(probe);
  function rgb(value) {
    probe.style.color = '';
    probe.style.color = value;
    var m = win.getComputedStyle(probe).color.match(/[\d.]+/g) || ['0', '0', '0'];
    // color(srgb r g b / a) comes back as 0-1 floats; rgb() as 0-255
    var srgb = /color\(/.test(win.getComputedStyle(probe).color);
    return m.slice(0, 3).map(function (v) { return srgb ? Number(v) * 255 : Number(v); });
  }
  function lum(c) {
    var l = c.map(function (v) { v /= 255; return v <= 0.04045 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4); });
    return 0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2];
  }
  function ratio(a, b) {
    var x = lum(rgb(a)), y = lum(rgb(b));
    return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
  }

  function drawSwatches() {
    doc.querySelectorAll('[data-swatches]').forEach(function (box) {
      box.replaceChildren();
      names(box, 'data-swatches').forEach(function (n) {
        var card = el('div', 'spec__swatch');
        var chip = el('span', 'spec__chip');
        chip.style.background = 'var(' + n + ')';
        card.append(chip, el('code', null, n), el('span', 'spec__val', css(n)));
        var s = ratio('var(' + n + ')', 'var(--surface)');
        var c = ratio('var(' + n + ')', 'var(--canvas)');
        card.append(el('span', 'spec__val', 'surface ' + s.toFixed(2) + ' · canvas ' + c.toFixed(2)));
        box.append(card);
      });
    });
  }

  function drawTables() {
    doc.querySelectorAll('[data-tokens]').forEach(function (t) {
      t.replaceChildren();
      names(t, 'data-tokens').forEach(function (n) {
        var tr = el('tr');
        tr.append(el('th', null, n), el('td', null, css(n)));
        t.append(tr);
      });
    });
    doc.querySelectorAll('[data-type]').forEach(function (box) {
      box.replaceChildren();
      names(box, 'data-type').forEach(function (n) {
        var row = el('div', 'spec__typerow');
        var sample = el('span', null, '订阅与文章 Feeds and articles 2026');
        sample.style.fontSize = 'var(' + n + ')';
        row.append(el('code', null, n + ' ' + css(n)), sample);
        box.append(row);
      });
    });
    doc.querySelectorAll('[data-space]').forEach(function (box) {
      box.replaceChildren();
      names(box, 'data-space').forEach(function (n) {
        var row = el('div', 'spec__barrow');
        var bar = el('span', 'spec__bar');
        bar.style.width = 'var(' + n + ')';
        row.append(el('code', null, n + ' ' + css(n)), bar);
        box.append(row);
      });
    });
    doc.querySelectorAll('[data-radius]').forEach(function (box) {
      box.replaceChildren();
      names(box, 'data-radius').forEach(function (n) {
        var r = el('div', 'spec__radius');
        r.style.borderRadius = 'var(' + n + ')';
        r.append(el('code', null, n + ' ' + css(n)));
        box.append(r);
      });
    });
    doc.querySelectorAll('[data-shadow]').forEach(function (box) {
      box.replaceChildren();
      names(box, 'data-shadow').forEach(function (n) {
        var r = el('div', 'spec__shadow');
        r.style.boxShadow = 'var(' + n + ')';
        r.append(el('code', null, n));
        box.append(r);
      });
    });
    doc.querySelectorAll('[data-motion]').forEach(function (box) {
      box.replaceChildren();
      names(box, 'data-motion').forEach(function (n) {
        var b = el('button', 'spec__move');
        b.type = 'button';
        var dot = el('span', 'spec__dot');
        b.append(dot, el('code', null, n + ' ' + css(n) + ' · --ease'));
        b.addEventListener('click', function () {
          if (root.getAttribute('data-motion') === 'reduce' || win.matchMedia('(prefers-reduced-motion: reduce)').matches) return;
          dot.animate([{ transform: 'translateX(0)' }, { transform: 'translateX(12rem)' }], { duration: parseFloat(css(n)), easing: css('--ease'), fill: 'none' });
        });
        box.append(b);
      });
    });
  }

  // ---- specimens from the captured states ----
  var pages = {};
  function load(file) {
    if (!pages[file]) pages[file] = fetch(file).then(function (r) { return r.text(); }).then(function (t) { return new DOMParser().parseFromString(t, 'text/html'); });
    return pages[file];
  }
  function drawSpecimens() {
    doc.querySelectorAll('[data-specimen]').forEach(function (fig) {
      var parts = fig.getAttribute('data-specimen').split(' ');
      var file = parts[0], state = parts[1], sel = parts.slice(2).join(' ');
      var label = fig.textContent;
      load(file).then(function (page) {
        var tpl = page.querySelector('template[data-for="' + state + '"]');
        var found = tpl && tpl.content.querySelector(sel);
        fig.replaceChildren(el('figcaption', null, label + '  ·  ' + file + '?state=' + state));
        if (!found) {
          fig.append(el('p', 'spec__miss', '未找到 ' + sel));
          return;
        }
        var box = el('div', 'spec__frame');
        var copy = doc.importNode(found, true);
        copy.removeAttribute('popover');
        copy.querySelectorAll('[id]').forEach(function (n) { n.removeAttribute('id'); });
        copy.removeAttribute('id');
        box.append(copy);
        fig.append(box);
      });
    });
  }

  function draw() {
    drawSwatches();
    drawTables();
  }
  doc.addEventListener('pfui:params', function () { win.requestAnimationFrame(draw); });
  win.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', draw);
  draw();
  // the icons the specimens use live in the pages' sprite
  load('index.html').then(function (page) {
    var sprite = page.querySelector('svg.sprite');
    if (sprite) doc.body.prepend(doc.importNode(sprite, true));
  });
  drawSpecimens();
})(document, window);
