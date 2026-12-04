// Baseline prototype runtime. Each state of a page is a <template> captured from the running product
// (capture/build.mjs); the review parameters (styles/params.js) choose a state, and this stamps it into its view.
// A link inside a state goes to the state captured at that address, when there is one. Prototype only.
(function stampStates(doc, win) {
  'use strict';

  function stamp() {
    var views = doc.querySelectorAll('[data-state-view]');
    for (var i = 0; i < views.length; i++) {
      var view = views[i];
      if (view.hidden) {
        view.replaceChildren();
        continue;
      }
      if (view.childElementCount) continue;
      var name = view.getAttribute('data-state-view');
      var tpl = doc.querySelector('template[data-for="' + name + '"]');
      if (!tpl) continue;
      view.append(tpl.content.cloneNode(true));
      doc.title = tpl.getAttribute('data-title') || doc.title;
      // a dialog that was open in the product is shown the same way: modal, in the top layer
      var open = view.querySelectorAll('dialog[open]');
      for (var j = 0; j < open.length; j++) {
        open[j].close();
        open[j].showModal();
      }
      // and scrolled where it was
      var scroll = tpl.getAttribute('data-scroll');
      if (scroll) restore(view, JSON.parse(scroll));
    }
  }

  function restore(view, at) {
    win.requestAnimationFrame(function later() {
      var panes = view.querySelectorAll('.pane__scroll');
      for (var k = 0; k < panes.length && k < at.panes.length; k++) panes[k].scrollTop = at.panes[k];
      win.scrollTo(0, at.page || 0);
    });
  }

  doc.addEventListener('pfui:params', stamp);

  doc.addEventListener('click', function follow(ev) {
    var a = ev.target instanceof Element ? ev.target.closest('a[href]') : null;
    if (!a || a.target === '_blank') return;
    var href = a.getAttribute('href');
    if (!href || href.charAt(0) !== '/') return;
    ev.preventDefault();
    // below 48em the product lays out the reader and settings differently, so the phone captures answer there
    var phone = win.matchMedia('(width < 48em)').matches;
    var to = ((phone ? win.ROUTES_PHONE : win.ROUTES) || {})[href];
    if (to) win.location.href = to + win.location.search.replace(/^\?/, '&').replace(/&state=[^&]*/, '');
  });
})(document, window);
