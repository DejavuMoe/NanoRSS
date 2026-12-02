/*
 * NanoRSS prototype behaviour. Each [data-state-view] is a review preset
 * (see SCENARIOS); interactions inside a preset are simulated in memory.
 * Prototype-only: production must not import this file.
 */
(function (doc, win) {
  'use strict';

  var F = win.FIXTURES;
  var NOW = F.now;
  var TZ = 'Asia/Shanghai';

  /* ---------------- helpers ---------------- */

  function esc(s) {
    return String(s == null ? '' : s).replace(/[&<>"']/g, function (c) {
      return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c];
    });
  }
  function icon(id, cls) {
    return '<svg class="icon ' + (cls || '') + '" aria-hidden="true"><use href="#i-' + id + '"/></svg>';
  }
  function clone(o) { return JSON.parse(JSON.stringify(o)); }
  function lbl(text) { return '<span class="btn__label">' + text + '</span>'; }

  /*
   * i18n (zh-CN, en). Source strings are the Chinese text (gettext style): tr(<zh-CN source>, { name: x }).
   * The English catalog lives in i18n.js, keyed by the Chinese msgid; a value may be { one, other } for
   * plurals chosen by vars.n. Numbers passed as vars are formatted for the locale. Missing entries fall
   * back to the msgid, so an untranslated string is visible instead of blank.
   */
  var CATALOG = (win.NANORSS_I18N || {});
  var LANGS = ['zh-CN', 'en'];
  var lang = 'zh-CN', langPref = 'auto';
  var plural = new Intl.PluralRules('en');
  var rtf, dtf, tf, df, nf;
  var dayKey = new Intl.DateTimeFormat('en-CA', { timeZone: TZ });
  // trc(context, msgid): same source text, different meaning (catalog key 'context|msgid').
  function trc(ctx, msgid, vars) { return tr(msgid, vars, ctx + '|' + msgid); }
  function tr(msgid, vars, key) {
    var m = lang === 'zh-CN' ? null : (CATALOG[lang] || {})[key || msgid];
    var s = m == null ? msgid : typeof m === 'string' ? m : m[plural.select(vars && typeof vars.n === 'number' ? vars.n : 0)] || m.other;
    if (!vars) return s;
    return s.replace(/\{(\w+)\}/g, function (all, k) {
      var v = vars[k];
      return v == null ? '' : typeof v === 'number' ? nf.format(v) : String(v);
    });
  }
  // 'auto' follows the browser's language list; anything that is neither Chinese nor English gets English.
  function resolveLang(pref) {
    if (pref === 'zh-CN' || pref === 'en') return pref;
    var list = win.navigator.languages && win.navigator.languages.length ? win.navigator.languages : [win.navigator.language || ''];
    for (var i = 0; i < list.length; i++) {
      if (/^zh\b/i.test(list[i])) return 'zh-CN';
      if (/^en\b/i.test(list[i])) return 'en';
    }
    return 'en';
  }
  function setLang(pref) {
    langPref = pref === 'zh-CN' || pref === 'en' ? pref : 'auto';
    lang = resolveLang(langPref);
    rtf = new Intl.RelativeTimeFormat(lang, { numeric: 'auto' });
    dtf = new Intl.DateTimeFormat(lang, { dateStyle: 'medium', timeStyle: 'short', timeZone: TZ });
    tf = new Intl.DateTimeFormat(lang, { hour: '2-digit', minute: '2-digit', hour12: false, timeZone: TZ });
    df = new Intl.DateTimeFormat(lang, { month: 'long', day: 'numeric', weekday: 'long', timeZone: TZ });
    nf = new Intl.NumberFormat(lang);
    doc.documentElement.lang = lang;
    var box = doc.getElementById('toasts');
    if (box) box.setAttribute('aria-label', tr('通知'));
  }
  // Review parameter ?lang=zh-CN|en (the shared params.js keeps unknown parameters in the URL).
  function langFromUrl() {
    var v = new URLSearchParams(win.location.search).get('lang');
    return LANGS.indexOf(v) >= 0 ? v : 'auto';
  }
  function writeLang() {
    var url = new URL(win.location.href);
    if (langPref === 'auto') url.searchParams.delete('lang'); else url.searchParams.set('lang', langPref);
    win.history.replaceState(win.history.state, '', url.toString());
  }
  setLang(langFromUrl());

  function relative(ts) {
    if (ts == null) return '—';
    var diff = ts - NOW, abs = Math.abs(diff);
    if (abs < 45) return tr('刚刚');
    var units = [['minute', 60], ['hour', 3600], ['day', 86400], ['month', 2592000], ['year', 31536000]];
    var unit = 'minute', size = 60;
    units.forEach(function (u) { if (abs >= u[1]) { unit = u[0]; size = u[1]; } });
    return rtf.format(Math.round(diff / size), unit);
  }
  function dateTime(ts) { return ts == null ? '—' : dtf.format(new Date(ts * 1000)); }
  function dayLabel(ts) {
    var k = dayKey.format(new Date(ts * 1000));
    if (k === dayKey.format(new Date(NOW * 1000))) return tr('今天');
    if (k === dayKey.format(new Date((NOW - 86400) * 1000))) return tr('昨天');
    return df.format(new Date(ts * 1000));
  }
  function listTime(ts) {
    return NOW - ts < 86400 * 2 ? tf.format(new Date(ts * 1000)) : relative(ts);
  }
  function hostname(url) { try { return new URL(url).hostname; } catch (e) { return ''; } }
  function bytes(n) {
    if (n < 1024) return n + ' B';
    if (n < 1048576) return (n / 1024).toFixed(1) + ' KiB';
    return (n / 1048576).toFixed(1) + ' MiB';
  }
  function duration(secs) {
    if (secs % 86400 === 0) return tr('{n} 天', { n: secs / 86400 });
    if (secs % 3600 === 0) return tr('{n} 小时', { n: secs / 3600 });
    return tr('{n} 分钟', { n: Math.round(secs / 60) });
  }
  function badge(n) { return n ? (n > 999 ? '999+' : String(n)) : ''; }
  function num(n) { return nf.format(n); }

  /* ---------------- scenarios ---------------- */

  var SCENARIOS = {
    'reader': { screen: 'reader', scope: { view: 'unread' }, entry: 1041 },
    'reader-list': { screen: 'reader', scope: { view: 'unread' } },
    'reader-feed-error': { screen: 'reader', scope: { view: 'all', feed: 5 } },
    'reader-feed-paused': { screen: 'reader', scope: { view: 'all', feed: 7 } },
    'reader-mark-all': { screen: 'reader', scope: { view: 'unread' }, confirm: true },
    'reader-caught-up': { screen: 'reader', scope: { view: 'unread' }, data: 'caught-up' },
    'reader-first-run': { screen: 'reader', scope: { view: 'unread' }, data: 'first-run' },
    'reader-loading': { screen: 'reader', scope: { view: 'unread' }, data: 'loading' },
    'reader-error': { screen: 'reader', scope: { view: 'unread' }, data: 'error' },
    'reader-nav-open': { screen: 'reader', scope: { view: 'unread' }, navOpen: true },
    'reader-help': { screen: 'reader', scope: { view: 'unread' }, entry: 1041, dialog: 'help' },
    'reader-focus': { screen: 'reader', scope: { view: 'unread' }, entry: 1041, zen: true },
    'reader-command': { screen: 'reader', scope: { view: 'unread' }, entry: 1041, dialog: 'command' },
    'reader-fulltext': { screen: 'reader', scope: { view: 'unread' }, entry: 1040, full: { 1040: 'on' } },
    'reader-fulltext-error': { screen: 'reader', scope: { view: 'unread' }, entry: 1039, full: { 1039: 'error' } },
    'reader-more': { screen: 'reader', scope: { view: 'unread' }, moreState: 'loading' },
    'reader-more-error': { screen: 'reader', scope: { view: 'unread' }, moreState: 'error' },
    'reader-entry-loading': { screen: 'reader', scope: { view: 'unread' }, entry: 1041, detailState: 'loading' },
    'reader-entry-error': { screen: 'reader', scope: { view: 'unread' }, entry: 1041, detailState: 'error' },
    'add': { screen: 'reader', scope: { view: 'unread' }, entry: 1041, dialog: 'add', add: { step: 'input', value: '' } },
    'add-found': { screen: 'reader', scope: { view: 'unread' }, entry: 1041, dialog: 'add', add: { step: 'found', value: 'https://slow-web.example/', chosen: 'https://slow-web.example/feed.xml' } },
    'add-github': { screen: 'reader', scope: { view: 'unread' }, entry: 1041, dialog: 'add', add: { step: 'input', value: 'example-org/blobstore' } },
    'add-failed': { screen: 'reader', scope: { view: 'unread' }, entry: 1041, dialog: 'add', add: { step: 'failed', value: 'https://gone.example/feed.xml' } },
    'settings': { screen: 'settings', section: null, filter: 'all' },
    'settings-feeds': { screen: 'settings', section: 'feeds', filter: 'all' },
    'settings-feeds-errors': { screen: 'settings', section: 'feeds', filter: 'problems' },
    'settings-feed-edit': { screen: 'settings', section: 'feeds', filter: 'all', editing: 5 },
    'settings-feed-unsub': { screen: 'settings', section: 'feeds', filter: 'all', editing: 5, armed: 'unsub5' },
    'settings-feed-unsub-failed': { screen: 'settings', section: 'feeds', filter: 'all', editing: 5, rowError: 5 },
    'settings-feed-edit-403': { screen: 'settings', section: 'feeds', filter: 'all', editing: 5, data: 'feed-403' },
    'settings-feed-edit-proxy-dns': { screen: 'settings', section: 'feeds', filter: 'all', editing: 5, data: 'feed-proxy-dns' },
    'settings-feed-test-403': { screen: 'settings', section: 'feeds', filter: 'all', editing: 5, data: 'feed-403',
      feedTest: { 5: { ok: false, status: 403, elapsed_ms: 287, error: null } } },
    'settings-feed-test-ok': { screen: 'settings', section: 'feeds', filter: 'all', editing: 5, data: 'feed-403',
      values: { 'ef-ua': 'Mozilla/5.0 (compatible; NanoRSS/0.1.3; +https://github.com/DejavuMoe/NanoRSS)' },
      feedTest: { 5: { ok: true, status: 200, elapsed_ms: 318, error: null } } },
    'settings-feeds-bulk': { screen: 'settings', section: 'feeds', filter: 'all', sel: { 1: true, 2: true, 6: true } },
    'settings-feeds-bulk-all': { screen: 'settings', section: 'feeds', filter: 'all', selAll: true },
    'settings-feeds-bulk-unsub': { screen: 'settings', section: 'feeds', filter: 'all', dialog: 'bulk-unsub',
      sel: { 1: true, 2: true, 3: true, 4: true, 5: true, 6: true, 7: true, 8: true, 9: true, 10: true, 11: true, 12: true } },
    'settings-feeds-folder': { screen: 'settings', section: 'feeds', filter: 'all', folderFilter: 'f1' },
    'settings-folders': { screen: 'settings', section: 'folders' },
    'settings-folders-empty': { screen: 'settings', section: 'folders', data: 'no-folders' },
    'settings-folder-delete': { screen: 'settings', section: 'folders', armed: 'fold2' },
    'settings-folder-rename': { screen: 'settings', section: 'folders', renaming: 2 },
    'settings-folder-rename-empty': { screen: 'settings', section: 'folders', renaming: 2, renameBad: true, values: { 'rn-2': '' } },
    'settings-github': { screen: 'settings', section: 'github' },
    'settings-github-error': { screen: 'settings', section: 'github', load: 'error' },
    'settings-public': { screen: 'settings', section: 'public' },
    'settings-public-loading': { screen: 'settings', section: 'public', load: 'loading' },
    'settings-public-error': { screen: 'settings', section: 'public', load: 'error' },
    'settings-public-dirty': { screen: 'settings', section: 'public', dirtyNow: true },
    'settings-public-off': { screen: 'settings', section: 'public', data: 'public-off' },
    'settings-proxies': { screen: 'settings', section: 'proxies' },
    'settings-proxy-edit': { screen: 'settings', section: 'proxies', proxyForm: 1 },
    'settings-proxy-edit-clear': { screen: 'settings', section: 'proxies', proxyForm: 1, pwClear: true },
    'settings-opml': { screen: 'settings', section: 'opml' },
    'settings-opml-drag': { screen: 'settings', section: 'opml', drag: true },
    'settings-opml-done': { screen: 'settings', section: 'opml', importResult: true },
    'settings-opml-invalid': { screen: 'settings', section: 'opml', importError: '只能导入 .opml 或 .xml 文件' },
    'settings-general': { screen: 'settings', section: 'general' },
    'settings-general-menu': { screen: 'settings', section: 'general', ddOpen: 'g-proxy' },
    'settings-general-status-error': { screen: 'settings', section: 'general', load: 'error' },
    'settings-general-unsaved': { screen: 'settings', section: 'general', unsaved: ['general'] },
    'settings-unsaved-elsewhere': { screen: 'settings', section: 'feeds', filter: 'all', unsaved: ['general'] },
    'settings-index-unsaved': { screen: 'settings', section: null, filter: 'all', unsaved: ['general', 'public'] },
    'settings-account': { screen: 'settings', section: 'account' },
    'settings-account-invalid': { screen: 'settings', section: 'account', invalid: true, values: { 'a-new': 'nanorss' } },
    'login': { screen: 'login' },
    'login-limited': { screen: 'login', limited: true },
    'setup': { screen: 'setup' }
  };

  var ui = null;   // current scenario state
  var db = null;   // mutable copy of fixtures
  var carry = null; // state handed to the next scenario by a navigation (e.g. the folder to filter by)

  // Arriving at a section that was left with unsaved changes: they are on screen again, and still unsaved.
  function takeDraft() {
    var s = currentSettings(), d = s && ui.drafts[s];
    if (!d) return;
    if (s === 'general') { db.settings = d.value; ui.settingsBase = d.base; } else { db.publicPage = d.value; ui.publicBase = d.base; }
    delete ui.drafts[s];
    ui.dirty = true;
  }
  // Leaving: the section on screen hands its unsaved changes to the next state, with those of the others.
  function keepDrafts() {
    var d = clone(ui.drafts || {}), s = currentSettings();
    if (s === 'general' && ui.dirty) d.general = { value: clone(db.settings), base: clone(ui.settingsBase) };
    if (s === 'public' && ui.dirty) d['public'] = { value: clone(db.publicPage), base: clone(ui.publicBase) };
    if (Object.keys(d).length) { carry = carry || {}; carry.drafts = d; }
  }
  function unsaved(section) {
    return currentSettings() === section ? !!ui.dirty && (section === 'general' || section === 'public') : !!(ui.drafts && ui.drafts[section]);
  }

  function reset(stateId) {
    db = clone(F);
    ui = clone(SCENARIOS[stateId] || SCENARIOS.reader);
    ui.id = stateId;
    if (ui.data === 'first-run') { db.feeds = []; db.folders = []; db.entries = []; db.unread = {}; }
    if (ui.data === 'no-folders') { db.folders = []; db.feeds.forEach(function (f) { f.folder_id = null; }); }
    if (ui.data === 'feed-403') feedById(5).last_error = 'HTTP 403 Forbidden';
    if (ui.data === 'feed-proxy-dns') feedById(5).last_error = 'error sending request: client error (Connect): error connecting to socks proxy: SOCKS error: address type not supported';
    ui.feedTest = ui.feedTest || {};  // feed id -> 'running' or the result of a test fetch
    if (ui.data === 'caught-up') { db.entries.forEach(function (e) { e.read = true; }); db.unread = {}; }
    ui.collapsed = {};
    ui.busy = {};
    if (ui.confirm) ui.armed = 'markall';
    ui.flash = {};                  // short results shown where the action was taken
    ui.dirty = !!ui.dirtyNow;
    ui.load = ui.load || 'ready';   // what a settings page reads on arrival: 'loading' | 'error' | 'ready'
    ui.detailState = ui.detailState || 'ready'; // the open article: 'loading' | 'error' | 'ready'
    ui.errors = ui.invalid ? { 'a-cur': tr('请填写{label}', { label: tr('当前密码') }), 'a-new': tr('至少需要 {n} 个字符', { n: 12 }) } : {};
    ui.values = ui.values || {};
    ui.touched = {};
    ui.reveal = {};
    ui.copied = null;
    if (ui.add && ui.add.step === 'failed') ui.errors['add-url'] = tr(ADD_FAILED);
    if (ui.data === 'public-off') { ui.data = null; db.publicPage.enabled = false; db.publicPage.feed_ids = []; db.publicPage.folder_ids = []; }
    ui.publicBase = clone(db.publicPage);
    ui.settingsBase = clone(db.settings);
    // Unsaved changes of General and of the Public page live for as long as the app is open. `ui.drafts[section]`
    // is what a section had on screen when it was left ({ value, base }); a scenario may start with some.
    ui.drafts = {};
    (ui.unsaved || []).forEach(function (s) {
      var base = s === 'general' ? db.settings : db.publicPage, value = clone(base);
      if (s === 'general') { value.page_size = 30; value.retain_read_days = 60; } else value.hide_source_urls = !value.hide_source_urls;
      ui.drafts[s] = { value: value, base: clone(base) };
    });
    ui.cmd = { q: '', active: 0 };
    ui.dd = { open: ui.ddOpen || null, active: -1, values: {} };
    ui.sel = ui.sel || {};          // feeds picked for a bulk action
    if (ui.selAll) db.feeds.forEach(function (f) { ui.sel[f.id] = true; });
    ui.fcollapsed = {};             // collapsed folder groups on the feeds page
    ui.folderFilter = ui.folderFilter || 'all';
    ui.receipts = [];               // in-place "unsubscribed" rows
    ui.bulkMsg = null;
    ui.full = ui.full || {};        // entry id -> 'loading' | 'on' | 'off' | 'error'
    ui.more = { state: ui.moreState || 'idle', page: 0, hold: !!ui.moreState };
    ui.armed = ui.armed || null;    // key of the delete button waiting for its second press
    ui.armedAt = 0;
    if (carry) { Object.assign(ui, carry); carry = null; }
    takeDraft();
    ui.list = listIds();
    if (ui.entry) markOpened(ui.entry);
  }

  /* ---------------- data access ---------------- */

  function feedById(id) { return db.feeds.find(function (f) { return f.id === id; }); }
  function folderById(id) { return db.folders.find(function (f) { return f.id === id; }); }
  function entryById(id) { return db.entries.find(function (e) { return e.id === id; }); }
  function feedsIn(folderId) { return db.feeds.filter(function (f) { return f.folder_id === folderId; }); }
  function unfiled() { return db.feeds.filter(function (f) { return f.folder_id == null; }); }
  function totalUnread() { return Object.keys(db.unread).reduce(function (s, k) { return s + db.unread[k]; }, 0); }
  function folderUnread(id) { return feedsIn(id).reduce(function (s, f) { return s + (db.unread[f.id] || 0); }, 0); }
  function problemFeeds() { return db.feeds.filter(function (f) { return !f.enabled || f.error_count > 0; }); }

  function inScope(e, s) {
    if (s.view === 'unread' && e.read && e.id !== ui.entry) return false;
    if (s.view === 'starred' && !e.starred) return false;
    if (s.feed != null && e.feed_id !== s.feed) return false;
    if (s.folder != null) { var f = feedById(e.feed_id); if (!f || f.folder_id !== s.folder) return false; }
    return true;
  }
  function listIds() {
    if (!ui.scope || ui.data === 'loading' || ui.data === 'error') return [];
    return db.entries.filter(function (e) { return inScope(e, ui.scope); })
      .sort(function (a, b) { return b.sort_at - a.sort_at; })
      .map(function (e) { return e.id; });
  }
  function scopeTitle(s) {
    if (s.feed != null) return (feedById(s.feed) || {}).title || tr('订阅');
    if (s.folder != null) return (folderById(s.folder) || {}).name || trc('field', '文件夹');
    return { unread: tr('未读'), all: tr('全部'), starred: tr('星标') }[s.view];
  }
  function scopeUnread(s) {
    if (s.feed != null) return db.unread[s.feed] || 0;
    if (s.folder != null) return folderUnread(s.folder);
    return totalUnread();
  }
  function markOpened(id) {
    var e = entryById(id);
    if (e && !e.read && db.settings.mark_read_on_open) {
      e.read = true;
      if (db.unread[e.feed_id]) db.unread[e.feed_id] -= 1;
    }
  }
  function setRead(e, read) {
    if (e.read === read) return;
    e.read = read;
    db.unread[e.feed_id] = Math.max(0, (db.unread[e.feed_id] || 0) + (read ? -1 : 1));
  }
  // Server reason is a fixed English string; map the known form, show anything else verbatim.
  function pausedText(reason) {
    if (!reason) return tr('已停用');
    var m = /^paused after (\d+) consecutive failures$/.exec(reason);
    return m ? tr('已暂停：连续失败 {n} 次后自动暂停', { n: +m[1] }) : tr('已暂停：{reason}', { reason: reason });
  }

  function feedStatus(f) {
    if (!f.enabled) return { kind: 'paused', text: pausedText(f.paused_reason) };
    if (f.error_count > 0) return { kind: 'error', text: tr('出错 {n} 次：{error}', { n: f.error_count, error: f.last_error || '' }) };
    if (f.last_success_at == null) return { kind: 'pending', text: tr('等待首次抓取') };
    return { kind: 'ok', text: tr('正常，{time}更新', { time: relative(f.last_success_at) }) };
  }
  function statusHtml(f) {
    var s = feedStatus(f);
    var cls = { paused: ' status--warn', error: ' status--danger', pending: '', ok: ' status--ok' }[s.kind];
    return '<span class="status' + cls + '"><span class="status__dot" aria-hidden="true"></span><span class="status__text">' + esc(s.text) + '</span></span>';
  }
  function proxyLabel(f) {
    if (f.proxy_mode === 'direct') return tr('直连');
    if (f.proxy_mode === 'proxy') { var p = db.proxies.find(function (x) { return x.id === f.proxy_id; }); return tr('代理 {name}', { name: p ? p.name : '' }); }
    return tr('跟随默认设置');
  }

  /* ---------------- shared pieces ---------------- */

  function currentTheme() { return (win.pfuiParams && win.pfuiParams.get().theme) || 'system'; }
  var THEMES = [['light', '浅色'], ['dark', '深色'], ['system', '跟随系统']];
  var THEME_ICON = { light: 'sun', dark: 'moon', system: 'monitor' };
  function themeName(k) { return tr(THEMES.filter(function (o) { return o[0] === k; })[0][1]); }
  function themeOptions() { return THEMES.map(function (o) { return [o[0], tr(o[1])]; }); }
  var MOD = /Mac|iPhone|iPad/.test(win.navigator.platform || '') ? '⌘' : 'Ctrl';

  /* product credit: one line closing the sidebar, the settings nav, the sign-in page and the public page.
     Fixed wording, not translated. */
  function credit(cls) {
    return '<p class="credit' + (cls ? ' ' + cls : '') + '">Powered by<a class="credit__brand" href="' + REPO + '" target="_blank" rel="noopener noreferrer">' + icon('logo', 'credit__mark') + 'NanoRSS</a></p>';
  }

  function brand(href) {
    return '<a class="brand" href="' + (href || '/unread') + '" data-act="go-view" data-view="unread">' + icon('logo', 'brand__mark') + '<span>NanoRSS</span></a>';
  }
  function act(a, label, extra, cls) {
    return '<button type="button" class="act' + (cls ? ' ' + cls : '') + '" data-act="' + a + '"' + (extra || '') + '>' + label + '</button>';
  }
  // Icon-only button. A trailing "(key)" puts the shortcut in the tooltip; the name alone is the accessible name.
  var KEY_RE = /^(.*) \(((?:Shift\+|Ctrl\+|⌘\+)?(?:[A-Za-z?]|Esc))\)$/;
  function ariaKeys(k) { return k.replace('Ctrl+', 'Control+').replace('⌘+', 'Meta+').replace('Esc', 'Escape'); }
  function tipAttrs(name, key) {
    return ' data-tip="' + name + '"' + (key ? ' data-tip-key="' + key + '" aria-keyshortcuts="' + ariaKeys(key) + '"' : '');
  }
  function iconBtn(a, ic, label, extra, cls) {
    var m = KEY_RE.exec(label);
    var name = m ? m[1] : label;
    // busy is one state, said with aria-busy (the stylesheet draws from the attribute): 'is-busy' is only the flag
    var busy = cls && cls.indexOf('is-busy') >= 0 ? ' aria-busy="true" aria-disabled="true"' : '';
    if (busy) cls = cls.replace('is-busy', '').trim();
    return '<button type="button" class="iconbtn' + (cls ? ' ' + cls : '') + '" data-act="' + a + '" aria-label="' + name + '"' + tipAttrs(name, m && m[2]) + busy + (extra || '') + '>' + icon(ic) + '</button>';
  }
  function keys(list) { return list.map(function (k) { return '<kbd>' + esc(k) + '</kbd>'; }).join(''); }
  function tag(text, kind) { return '<span class="tag' + (kind ? ' tag--' + kind : '') + '">' + esc(text) + '</span>'; }
  function notice(kind, title, body, role) {
    var ic = { danger: 'alert', warn: 'alert', ok: 'check-circle' }[kind] || 'alert';
    return '<div class="notice notice--' + kind + '"' + (role ? ' role="' + role + '"' : '') + '>' + icon(ic, 'notice__icon') + '<div class="notice__text">' +
      (title ? '<span class="notice__title">' + title + '</span>' : '') +
      [].concat(body || []).filter(Boolean).map(function (line) { return '<span>' + line + '</span>'; }).join('') + '</div></div>';
  }
  function closeBtn() { return iconBtn('close-dialog', 'x', tr('关闭 (Esc)')); }
  // Identifier fields: no autocorrect, no capitalisation, no spellcheck squiggles.
  var IDENT = ' autocorrect="off" autocapitalize="none" spellcheck="false"';
  var ADD_FAILED = '无法订阅这个地址（HTTP 404 Not Found）';
  // Inline switch with a label (used inside stacked forms).
  function check(label, checked, opts) {
    opts = opts || {};
    return '<label class="check"><input type="checkbox" role="switch" class="switch" name="' + (opts.name || 'enabled') + '"' + (checked ? ' checked' : '') + (opts.attrs || '') + '>' +
      '<span class="check__text"><span class="check__label">' + label + '</span>' + (opts.hint ? '<span class="check__hint">' + opts.hint + '</span>' : '') + '</span></label>';
  }

  /*
   * Everything that asks "are you sure" asks in one way, in place. The first press arms the control: Cancel and
   * Confirm appear in the same spot, with one line about the consequence. The second press runs it. Esc, Cancel
   * or a press anywhere else puts it back; nothing times out. Focus moves to Cancel, never to Confirm, and presses
   * within ARM_GUARD of arming are ignored, so neither a double click nor a held Enter can confirm. The armed
   * controls are anchored to the trigger's end edge and laid over its neighbours, so nothing in the row moves.
   * o.safe marks a confirmation that destroys nothing (mark all as read): ink instead of red.
   */
  var ARM = {}, ARM_GUARD = 400;
  function armGo(key, o, sm) {
    var busy = !!ui.busy['arm:' + key];
    return '<button type="button" class="btn ' + (sm ? 'btn--sm ' : '') + (o.safe ? 'btn--primary' : 'btn--danger-solid') + ' arm__go' + '" data-act="' + o.act + '"' + (o.data || '') +
      (busy ? ' aria-busy="true" aria-disabled="true"' : '') + '>' + o.confirm + '</button>';
  }
  function armCancel(label, sm) {
    return '<button type="button" class="btn ' + (sm ? 'btn--sm ' : '') + 'arm__cancel" data-act="arm" data-arm="">' + label + '</button>';
  }
  function armBtn(key, label, o) {
    ARM[key] = o;
    var armed = ui.armed === key;
    var named = o.name ? ' aria-label="' + o.name + '"' + tipAttrs(o.name, o.key) : '';
    var trigger = '<button type="button" class="' + (o.cls || 'btn btn--danger') + ' arm__trigger" data-act="' + (o.trigger || 'arm') + '" data-arm="' + key + '"' + named + (o.attrs || '') + ' aria-expanded="' + armed + '"' + (armed ? ' tabindex="-1" aria-hidden="true"' : '') + '>' + label + '</button>';
    if (!armed) return '<span class="arm">' + trigger + '</span>';
    return '<span class="arm is-armed">' + trigger + '<span class="arm__live" role="group" aria-label="' + o.confirm + '">' +
      (o.note ? '<span class="arm__note">' + o.note + '</span>' : '') + armCancel(tr('取消'), !o.big) + armGo(key, o, !o.big) + '</span></span>';
  }
  function disarm(refocus) {
    var prev = ui.armed;
    if (!prev) return;
    ui.armed = null;
    if (refocus) ui.focus = '[data-arm="' + prev + '"]';
    render();
  }
  // A short result, said where the action was taken (a row, a header line), then gone. Not a toast.
  function flash(key, text, ms) {
    var state = ui;
    ui.flash[key] = text;
    announce(text);
    win.setTimeout(function () { if (ui === state && ui.flash[key] === text) { delete ui.flash[key]; render(); } }, ms || 4000);
  }

  /* ---------------- form controls (no native widgets) ---------------- */

  // Select-only combobox drawn by us; the option list is a fixed popover (see ddMenu / placeDd).
  var DD = {};
  function dd(id, options, value, opts) {
    opts = opts || {};
    var v = ui.dd.values[id] != null ? ui.dd.values[id] : value;
    var idx = 0;
    options.forEach(function (o, i) { if (o[0] === v) idx = i; });
    // opts.menu: the list is a set of actions on the current selection; the button keeps its own label and holds no value
    DD[id] = { options: options, value: opts.menu ? null : options[idx][0], menu: !!opts.menu };
    var open = ui.dd.open === id;
    if (open && ui.dd.active < 0) ui.dd.active = idx;
    if (opts.menu) {
      return '<button type="button" class="dd dd--menu" id="' + id + '" role="combobox" aria-haspopup="listbox" aria-controls="' + id + '-menu" aria-labelledby="' + id + '-label" aria-expanded="' + open + '"' +
        (open ? ' aria-activedescendant="' + id + '-opt-' + ui.dd.active + '"' : '') + ' data-act="dd-toggle" data-dd="' + id + '"><span class="dd__value">' + opts.menu + '</span>' + icon('chevron-down', 'dd__chev') + '</button>' + (open ? ddMenu() : '');
    }
    return '<button type="button" class="dd' + (opts.cls ? ' ' + opts.cls : '') + '" id="' + id + '" role="combobox" aria-haspopup="listbox" aria-controls="' + id + '-menu" aria-expanded="' + open + '"' +
      (open ? ' aria-activedescendant="' + id + '-opt-' + ui.dd.active + '"' : '') + ' data-act="dd-toggle" data-dd="' + id + '">' +
      '<span class="dd__value"' + (options[idx][2] ? ' lang="' + options[idx][2] + '"' : '') + '>' + esc(options[idx][1]) + '</span>' + icon('chevron-down', 'dd__chev') + '</button>' +
      '<input type="hidden" name="' + (opts.name || id) + '" value="' + esc(options[idx][0]) + '">' + (open ? ddMenu() : '');
  }
  function ddMenu() {
    var id = ui.dd.open, d = id && DD[id];
    if (!d) return '';
    return '<div class="dd-menu" id="' + id + '-menu" role="listbox" popover="manual" aria-labelledby="' + id + '-label">' + d.options.map(function (o, i) {
      var sel = o[0] === d.value;
      return '<div class="dd-menu__opt' + (i === ui.dd.active ? ' is-active' : '') + '" role="option" id="' + id + '-opt-' + i + '" aria-selected="' + sel + '" data-act="dd-pick" data-i="' + i + '">' +
        '<span class="dd-menu__label"' + (o[2] ? ' lang="' + o[2] + '"' : '') + '>' + esc(o[1]) + '</span>' + (sel ? icon('check', 'dd-menu__check') : '') + '</div>';
    }).join('') + '</div>';
  }

  // Number with its unit drawn inside the same box. Native spin buttons are hidden in CSS.
  function numInput(id, value, unit, attrs) {
    var v = ui.values[id] != null ? ui.values[id] : value;
    return '<span class="num"><input class="num__input" id="' + id + '" name="' + id + '" type="number" inputmode="numeric" value="' + esc(v) + '"' + (unit ? ' aria-describedby="' + id + '-unit"' : '') + (attrs || '') + '>' +
      (unit ? '<span class="num__unit" id="' + id + '-unit">' + unit + '</span>' : '') + '</span>';
  }
  function textInput(id, attrs) {
    attrs = attrs || '';
    var cls = /class="/.test(attrs) ? '' : ' class="input"';
    var name = / name="/.test(attrs) ? '' : ' name="' + id + '"';
    var v = ui.values[id] != null && !/ value="/.test(attrs) ? ' value="' + esc(ui.values[id]) + '"' : '';
    return '<input' + cls + ' id="' + id + '"' + name + v + attrs + '>';
  }
  // Password with a show/hide toggle inside the same box. The toggle keeps one name and reports its state with aria-pressed.
  function passInput(id, attrs, off) {
    var shown = !!ui.reveal[id] && !off;
    return '<span class="pw">' + textInput(id, ' class="input pw__input" type="' + (shown ? 'text' : 'password') + '"' + attrs) +
      '<button type="button" class="pw__toggle" data-act="reveal" data-for="' + id + '" aria-label="' + tr('显示密码') + '" aria-pressed="' + shown + '"' + tipAttrs(tr('显示密码')) + (off ? ' disabled' : '') + '>' + icon(shown ? 'eye-off' : 'eye') + '</button></span>';
  }
  // A button whose label changes keeps the width of the longer label: both lie in one grid cell, one of them unseen.
  function swap(a, b, second) {
    return '<span' + (second ? ' aria-hidden="true"' : '') + '>' + a + '</span><span' + (second ? '' : ' aria-hidden="true"') + '>' + b + '</span>';
  }
  // Point the control at its hint and (only while it is shown) its error, and mark it invalid.
  function wire(control, id, hint) {
    var err = ui.errors[id];
    var re = new RegExp('<(input|button|textarea)\\b[^>]*\\sid="' + id + '"[^>]*>');
    return control.replace(re, function (tag) {
      var ids = [], m = /\saria-describedby="([^"]*)"/.exec(tag);
      if (m) { ids = m[1].split(' '); tag = tag.replace(m[0], ''); }
      if (hint) ids.unshift(id + '-hint');
      if (err) ids.push(id + '-error');
      return tag.replace(/>$/, (ids.length ? ' aria-describedby="' + ids.join(' ') + '"' : '') + (err ? ' aria-invalid="true"' : '') + '>');
    });
  }
  function fieldError(id) {
    var err = ui.errors[id];
    return err ? '<p class="field__error" id="' + id + '-error">' + icon('alert') + '<span>' + esc(err) + '</span></p>' : '';
  }
  function reqMark(o) { return o && o.req ? '<span class="field__req" aria-hidden="true">*</span>' : ''; }
  // Stacked field: one header line (label, then the format hint right after it: above the control, so autofill
  // popups never cover it, and every field in a grid keeps the same header height), then the control and its error.
  function field(id, label, control, hint, o) {
    return '<div class="field"><div class="field__head"><label class="field__label" id="' + id + '-label" for="' + id + '">' + label + reqMark(o) + '</label>' +
      (hint ? '<span class="field__hint" id="' + id + '-hint">' + hint + '</span>' : '') + '</div>' + wire(control, id, hint) + fieldError(id) + '</div>';
  }
  // A group of radios under one legend (fieldset), laid out exactly like a field.
  function fieldset(id, label, control, hint) {
    return '<fieldset class="field"' + (hint ? ' aria-describedby="' + id + '-hint"' : '') + '><legend class="field__label">' + label + '</legend>' +
      (hint ? '<span class="field__hint" id="' + id + '-hint">' + hint + '</span>' : '') + control + '</fieldset>';
  }
  // Settings row: label and hint on the left, control on the right.
  function srow(id, label, hint, control, cls) {
    return '<div class="srow' + (cls ? ' ' + cls : '') + '"><div class="srow__text">' + (id ? '<label class="srow__label" id="' + id + '-label" for="' + id + '">' + label + '</label>' : '<span class="srow__label">' + label + '</span>') +
      (hint ? '<span class="srow__hint"' + (id ? ' id="' + id + '-hint"' : '') + '>' + hint + '</span>' : '') + (id ? fieldError(id) : '') + '</div><div class="srow__control">' + (id ? wire(control, id, hint) : control) + '</div></div>';
  }
  function switchRow(label, hint, checked, attrs) {
    return '<label class="srow srow--switch"><span class="srow__text"><span class="srow__label">' + label + '</span>' + (hint ? '<span class="srow__hint">' + hint + '</span>' : '') + '</span>' +
      '<span class="srow__control"><input type="checkbox" role="switch" class="switch"' + (checked ? ' checked' : '') + (attrs || '') + '></span></label>';
  }
  function valueRow(label, value) {
    return '<div class="srow srow--value"><span class="srow__label">' + label + '</span><span class="srow__value">' + value + '</span></div>';
  }
  // A titled group: heading outside, rows inside one bordered card.
  function group(title, body, opts) {
    opts = opts || {};
    return '<section class="group' + (opts.danger ? ' group--danger' : '') + '">' +
      '<div class="group__head"><div class="group__title"><h2>' + title + '</h2>' + (opts.badge || '') + '</div>' + (opts.desc ? '<p class="group__desc">' + opts.desc + '</p>' : '') + '</div>' +
      '<div class="group__card' + (opts.pad ? ' group__card--pad' : '') + '">' + body + '</div>' +
      (opts.note ? '<p class="group__note">' + opts.note + '</p>' : '') + '</section>';
  }
  // A form that commits on submit: stacked fields in the card body, the commit row in its footer.
  // The footer note says what submitting does, right next to the button that does it.
  function formCard(act, title, body, foot, opts) {
    opts = opts || {};
    return '<form method="post" novalidate class="group" data-act-submit="' + act + '"' + (opts.attrs || '') + '><div class="group__head"><div class="group__title"><h2>' + title + '</h2></div>' + (opts.desc ? '<p class="group__desc">' + opts.desc + '</p>' : '') + '</div>' +
      '<div class="group__card"><div class="group__body">' + body + '</div><div class="group__foot">' + (opts.note ? '<p class="group__footnote">' + opts.note + '</p>' : '') + '<div class="group__actions">' + foot + '</div></div></div></form>';
  }
  // Pages that are a set of settings share one sticky save bar; it is always there, so nothing moves when it activates.
  function savebar(discard, save) {
    var d = ui.dirty ? '' : ' disabled';
    return '<div class="savebar' + (ui.dirty ? ' is-dirty' : '') + '"><span class="savebar__text" tabindex="-1" role="status">' + (ui.dirty ? tr('有未保存的修改') : tr('所有修改已保存')) + '</span>' +
      '<button type="button" class="btn" data-act="' + discard + '"' + d + '>' + tr('放弃修改') + '</button><button type="button" class="btn btn--primary" data-act="' + save + '"' + d + '>' + tr('保存') + '</button></div>';
  }
  function seg(items, current, name, label, attrs) {
    return '<div class="tabs"' + (label ? ' role="radiogroup" aria-label="' + label + '"' : '') + '>' + items.map(function (o) {
      return '<label class="tabs__item"><input type="radio" class="tabs__radio" name="' + name + '" value="' + o[0] + '"' + (current === o[0] ? ' checked' : '') + (attrs || '') + '>' + o[1] + '</label>';
    }).join('') + '</div>';
  }
  function searchInput(attrs) {
    return '<span class="search">' + icon('search', 'search__icon') + '<input class="input search__input" type="text" role="searchbox" autocomplete="off" spellcheck="false"' + attrs + '></span>';
  }
  // First letter of a feed title, used as a quiet monogram (no remote favicons: CSP and privacy).
  function monogram(title) {
    var m = /[\p{L}\p{N}]/u.exec(title || '');
    return '<span class="mono-mark" aria-hidden="true">' + esc(m ? m[0].toUpperCase() : '#') + '</span>';
  }
  // The site icon when the server has one (same origin, fetched through the feed's network setting), else the monogram.
  function feedIcon(f) {
    if (!f || !f.icon || !db.settings.fetch_favicons) return monogram(f ? f.title : '');
    return '<img class="favicon" src="' + f.icon + '" alt="" width="20" height="20" decoding="async">';
  }
  // Checkbox drawn by us; data-mixed becomes the indeterminate property after each render.
  function box(checked, mixed, attrs) {
    return '<input type="checkbox" class="box"' + (checked ? ' checked' : '') + (mixed ? ' data-mixed' : '') + (attrs || '') + '>';
  }

  /* ---------------- reader ---------------- */

  function sidebar() {
    var s = ui.scope;
    function cur(match) { return match ? ' aria-current="page"' : ''; }
    function view(v, ic, label, count) {
      var on = s.feed == null && s.folder == null && s.view === v;
      return '<li><a class="navitem" href="/' + v + '" data-act="go-view" data-view="' + v + '"' + cur(on) + '>' + icon(ic, 'navitem__icon') +
        '<span class="navitem__name">' + label + '</span><span class="navitem__count">' + badge(count) + '</span></a></li>';
    }
    function feedItem(f) {
      var st = feedStatus(f);
      var flag = st.kind === 'error' ? icon('alert', 'navitem__flag navitem__flag--error') + '<span class="sr">' + tr('（出错）') + '</span>'
        : st.kind === 'paused' ? icon('pause', 'navitem__flag navitem__flag--paused') + '<span class="sr">' + tr('（已暂停）') + '</span>' : '';
      return '<li><a class="navitem" href="/feed/' + f.id + '" data-act="go-feed" data-id="' + f.id + '"' + cur(s.feed === f.id) + '>' + feedIcon(f) +
        '<span class="navitem__name" dir="auto">' + esc(f.title) + '</span>' + flag + '<span class="navitem__count">' + badge(db.unread[f.id]) + '</span></a></li>';
    }
    var tree = db.folders.map(function (fo) {
      var open = !ui.collapsed[fo.id];
      return '<li><div class="folder"><button type="button" class="twisty" data-act="toggle-folder" data-id="' + fo.id + '" aria-expanded="' + open + '" aria-controls="fold-' + fo.id + '" aria-label="' + (open ? tr('折叠 {name}', { name: esc(fo.name) }) : tr('展开 {name}', { name: esc(fo.name) })) + '">' + icon('chevron-right') + '</button>' +
        '<a class="navitem navitem--folder" href="/folder/' + fo.id + '" data-act="go-folder" data-id="' + fo.id + '"' + cur(s.folder === fo.id) + '><span class="navitem__name">' + esc(fo.name) + '</span><span class="navitem__count">' + badge(folderUnread(fo.id)) + '</span></a></div>' +
        // always rendered: a collapsed folder animates to height 0 and is hidden from focus and the accessibility tree
        '<ul class="navlist navlist--children" id="fold-' + fo.id + '"' + (open ? '' : ' data-collapsed') + '>' + feedsIn(fo.id).map(feedItem).join('') + '</ul></li>';
    }).join('') + unfiled().map(feedItem).join('');
    var problems = problemFeeds().length;
    var t = currentTheme();
    var tLabel = tr('主题：{theme}（点击切换）', { theme: themeName(t) });
    return '<nav class="sidebar" aria-label="' + tr('导航') + '">' +
      '<div class="sidebar__head">' + brand() + iconBtn('open-add', 'plus', tr('添加订阅')) + '</div>' +
      '<button type="button" class="searchbtn" data-act="open-command">' + icon('search') + '<span class="searchbtn__text">' + tr('搜索或跳转') + '</span><span class="searchbtn__keys">' + keys([MOD, 'K']) + '</span></button>' +
      '<div class="sidebar__scroll"><ul class="navlist">' + view('unread', 'inbox', tr('未读'), totalUnread()) + view('all', 'list', tr('全部'), 0) + view('starred', 'star', tr('星标'), db.starred) + '</ul>' +
      (db.feeds.length ? '<div class="navgroup"><h2 class="navgroup__label">' + tr('订阅') + '</h2><ul class="navlist">' + tree + '</ul></div>' : '') + '</div>' +
      '<div class="sidebar__foot">' +
      (problems ? '<a class="sidebar__problems" href="/settings/feeds?status=problems" data-act="goto" data-state="settings-feeds-errors">' + icon('alert') + '<span>' + tr('{n} 个订阅异常', { n: problems }) + '</span></a>' : '') +
      '<div class="sidebar__row"><a class="navitem" href="/settings" data-act="goto" data-state="settings">' + icon('settings', 'navitem__icon') + '<span class="navitem__name">' + tr('设置') + '</span></a>' +
      iconBtn('cycle-theme', THEME_ICON[t], tLabel) + '</div>' + credit('sidebar__credit') + '</div></nav>';
  }

  function segmented(items, current, act, label) {
    return '<div class="seg" role="group" aria-label="' + label + '">' + items.map(function (o) {
      return '<button type="button" class="seg__item" data-act="' + act + '" data-view="' + o[0] + '" aria-pressed="' + (current === o[0]) + '">' + o[1] + '</button>';
    }).join('') + '</div>';
  }

  /*
   * A fixed view (Unread, All, Starred) has a short name: title and tools share one row. A feed or a folder has
   * a name of any length, so the name gets the first row to itself (one line, ellipsis, full name on hover) and the
   * tools take a second row, next to the feed's status. In a feed there is one refresh: it fetches the feed now
   * and reloads the list (a paused feed shows Resume in its place); Edit sits by the name.
   */
  function listHeader() {
    var s = ui.scope;
    var title = scopeTitle(s);
    var count = scopeUnread(s);
    var f = s.feed != null ? feedById(s.feed) : null;
    var stack = s.feed != null || s.folder != null;
    var refresh = !f ? iconBtn('reload', 'refresh', tr('刷新列表 (r)'), '', ui.busy.reload ? 'is-busy' : '')
      : f.enabled ? iconBtn('refresh-feed', 'refresh', tr('立即抓取并刷新 (r)'), ' data-id="' + f.id + '"', ui.busy.feed ? 'is-busy' : '')
        : iconBtn('resume-feed', 'play', tr('恢复抓取'), ' data-id="' + f.id + '"', ui.busy.feed ? 'is-busy' : '');
    var tools = '<div class="listbar__tools">' + (s.view !== 'starred' ? segmented([['unread', tr('未读')], ['all', tr('全部')]], s.view, 'set-view', tr('显示')) : '') + refresh +
      (s.view !== 'starred' ? armBtn('markall', icon('check-all'), { cls: 'iconbtn', trigger: 'mark-all', name: tr('全部标为已读'), key: 'Shift+A', attrs: count ? '' : ' disabled', confirm: tr('将 {n} 篇标为已读', { n: num(count) }), act: 'mark-all-confirm', safe: true }) : '') + '</div>';
    var html = '<header class="listbar' + (stack ? ' listbar--stack' : '') + '"><div class="listbar__row">' +
      iconBtn('open-nav', 'menu', tr('打开导航'), ' aria-controls="nav-pane" aria-expanded="' + !!ui.navOpen + '"', 'menu-btn') +
      '<div class="listbar__title"><h1 dir="auto">' + esc(title) + '</h1>' + (s.view !== 'starred' && count ? '<span class="listbar__count"><span class="sr">' + tr('，') + '</span>' + num(count) + '<span class="sr">' + tr(' 篇未读') + '</span></span>' : '') + '</div>' +
      (f ? iconBtn('goto', 'edit', tr('编辑订阅'), ' data-state="settings-feed-edit"') : '') + (stack ? '' : tools) + '</div>';
    if (stack) {
      html += '<div class="listbar__row listbar__row--tools"><div class="listbar__status">' +
        (f ? (ui.flash.feed ? '<span class="status status--ok"><span class="status__dot" aria-hidden="true"></span>' + esc(ui.flash.feed) + '</span>' : statusHtml(f)) : '') + '</div>' + tools + '</div>';
    }
    return html + '</header>';
  }

  // Feed text carries the feed's own language (RSS <language>, Atom xml:lang, JSON Feed language) when it differs from the UI.
  function langAttr(f) { return f && f.lang && f.lang !== lang ? ' lang="' + f.lang + '"' : ''; }
  function entryRow(e) {
    var f = feedById(e.feed_id) || {};
    var sel = ui.entry === e.id || ui.selected === e.id;
    var name = e.title ? esc(e.title) : tr('（无标题）');
    var subject = e.title ? esc(e.title) : tr('无标题');
    return '<li class="entry' + (e.read ? ' is-read' : '') + (sel ? ' is-selected' : '') + '" id="entry-' + e.id + '" data-key="e' + e.id + '">' +
      '<a class="entry__link" href="?entry=' + e.id + '" data-act="open-entry" data-id="' + e.id + '"' + (ui.entry === e.id ? ' aria-current="true"' : '') + '>' +
      '<span class="entry__dot" aria-hidden="true"></span>' +
      '<span class="entry__top"><span class="entry__feed" dir="auto">' + esc(f.title) + '</span>' +
      icon('star', 'entry__star' + (e.starred ? '' : ' is-off')) + (e.starred ? '<span class="sr">' + tr('已加星标') + '</span>' : '') +
      '<time class="entry__time" datetime="' + new Date(e.sort_at * 1000).toISOString() + '">' + esc(listTime(e.sort_at)) + '</time></span>' +
      '<span class="entry__title" dir="auto"' + langAttr(f) + '>' + (e.read ? '' : '<span class="sr">' + tr('未读：') + '</span>') + (e.title ? name : '<span class="entry__untitled">' + name + '</span>') + '</span>' +
      (e.summary_text ? '<span class="entry__summary" dir="auto"' + langAttr(f) + '>' + esc(e.summary_text) + '</span>' : '') +
      '</a><span class="entry__quick">' +
      iconBtn('quick-star', 'star', tr('星标：{title}', { title: subject }), ' data-id="' + e.id + '" aria-pressed="' + e.starred + '"', e.starred ? 'is-on' : '') +
      iconBtn('quick-read', e.read ? 'unread' : 'check', e.read ? tr('标为未读：{title}', { title: subject }) : tr('标为已读：{title}', { title: subject }), ' data-id="' + e.id + '"') +
      '</span></li>';
  }

  function listBody() {
    if (ui.data === 'loading') {
      var sk = '';
      for (var i = 0; i < 7; i++) {
        sk += '<div class="skeleton-row"><span class="skeleton" style="width:' + (34 + (i % 3) * 8) + '%"></span><span class="skeleton skeleton--title" style="width:' + (86 - i * 5) + '%"></span><span class="skeleton" style="width:' + (92 - (i % 2) * 20) + '%"></span></div>';
      }
      return '<p class="sr" role="status">' + tr('加载中…') + '</p><div class="skeletons" aria-hidden="true">' + sk + '</div>';
    }
    if (ui.data === 'error') {
      return '<div class="failure">' + notice('danger', tr('无法加载文章列表'), tr('网络连接失败，请检查网络后重试。'), 'alert') +
        '<button type="button" class="btn btn--sm" data-act="retry">' + icon('refresh') + lbl(tr('重试')) + '</button></div>';
    }
    if (ui.data === 'first-run') {
      return '<div class="empty">' + icon('rss', 'empty__icon') + '<h2 class="empty__title">' + tr('还没有订阅') + '</h2>' +
        '<p class="empty__body">' + tr('添加 Feed 地址、网站首页或 GitHub 仓库，也可以从其他阅读器导入 OPML。') + '</p>' +
        '<div class="empty__actions"><button type="button" class="btn btn--primary" data-act="open-add">' + icon('plus') + lbl(tr('添加订阅')) + '</button>' +
        '<button type="button" class="btn" data-act="goto" data-state="settings-opml">' + tr('导入 OPML') + '</button></div></div>';
    }
    var ids = ui.list;
    if (!ids.length) {
      var unreadView = ui.scope.view === 'unread';
      return '<div class="empty">' + icon(unreadView ? 'check-circle' : 'inbox', 'empty__icon') + '<h2 class="empty__title">' + (unreadView ? tr('没有未读文章') : tr('没有文章')) + '</h2>' +
        (unreadView ? '<p class="empty__body">' + tr('新文章抓取后会出现在这里。') + '</p><div class="empty__actions"><button type="button" class="btn" data-act="set-view" data-view="all">' + tr('查看全部文章') + '</button></div>' : '') + '</div>';
    }
    var html = '<ol class="entries" aria-label="' + tr('文章') + '">', last = '';
    ids.forEach(function (id) {
      var e = entryById(id);
      var d = dayLabel(e.sort_at);
      if (d !== last) { html += '<li class="daygroup" aria-hidden="true">' + esc(d) + '</li>'; last = d; }
      html += entryRow(e);
    });
    return html + '</ol>' + listEnd();
  }

  /*
   * The end of the list loads the next page by itself once it has stayed in view for MORE_DWELL (scrolling
   * past it does nothing). The button stays for keyboard and assistive use and as the retry after a failure.
   */
  var MORE_DWELL = 600;
  function hasMore() {
    var s = ui.scope;
    return s.feed == null && s.folder == null && s.view !== 'starred' && ui.more.page < F.older.length;
  }
  // The end of the list is one box of fixed height whatever it says, and it is never the scroll anchor:
  // the next page is added above it and the rows on screen stay exactly where they are.
  function listEnd() {
    var inner;
    if (!hasMore()) inner = '<p>' + tr('没有更早的文章') + '</p>';
    else if (ui.more.state === 'loading') inner = '<p role="status"><span class="spinner" aria-hidden="true"></span>' + tr('正在加载更早的文章…') + '</p>';
    else if (ui.more.state === 'error') inner = '<p class="listend__error" role="alert">' + icon('alert') + '<span>' + tr('无法加载更早的文章') + '</span></p>' + act('more', tr('重试'));
    else inner = act('more', tr('加载更多'));
    return '<div class="listend"' + (hasMore() && ui.more.state === 'idle' ? ' data-more' : '') + '>' + inner + '</div>';
  }
  function loadMore() {
    if (!ui.scope || ui.more.state === 'loading' || !hasMore()) return;
    var state = ui;
    ui.more.state = 'loading'; ui.more.hold = false;
    render();
    win.setTimeout(function () {
      if (ui !== state || ui.more.state !== 'loading' || ui.more.hold) return;
      var page = clone(F.older[ui.more.page]);
      ui.more.page += 1; ui.more.state = 'idle';
      db.entries = db.entries.concat(page);
      ui.list = listIds();
      render();
      announce(tr('已加载 {n} 篇更早的文章', { n: page.length }));
    }, 900);
  }
  var moreIO = null, moreTimer = 0;
  function watchListEnd(sec) {
    if (!('IntersectionObserver' in win)) return;
    if (!moreIO) {
      moreIO = new IntersectionObserver(function (items) {
        var on = items.some(function (i) { return i.isIntersecting && i.target.isConnected && i.target.hasAttribute('data-more'); });
        win.clearTimeout(moreTimer);
        if (on) moreTimer = win.setTimeout(function () { if (ui && ui.screen === 'reader' && !ui.dialog && !ui.data) loadMore(); }, MORE_DWELL);
      });
    }
    moreIO.disconnect();
    win.clearTimeout(moreTimer);
    var end = sec.querySelector('.listend[data-more]');
    if (end) moreIO.observe(end);
  }

  // Nothing open: a quiet placeholder that teaches the two shortcuts that matter.
  function blankPane() {
    if (ui.data) return '<div class="blank" aria-hidden="true">' + icon('logo', 'blank__mark') + '</div>';
    return '<div class="blank">' + icon('logo', 'blank__mark') + '<p class="blank__title">' + tr('选择一篇文章开始阅读') + '</p>' +
      (db.settings.keyboard_shortcuts ? '<ul class="blank__keys"><li><span class="blank__k">' + keys(['j']) + '</span><span>' + tr('打开下一篇') + '</span></li><li><span class="blank__k">' + keys([MOD, 'K']) + '</span><span>' + tr('搜索或跳转') + '</span></li><li><span class="blank__k">' + keys(['?']) + '</span><span>' + tr('全部快捷键') + '</span></li></ul>' : '') + '</div>';
  }

  function articlePane() {
    var e = ui.entry && entryById(ui.entry);
    if (!e || ui.data) return blankPane();
    var f = feedById(e.feed_id) || {};
    var d = db.detail[e.id] || {};
    var idx = ui.list.indexOf(e.id);
    var prevE = idx > 0 ? entryById(ui.list[idx - 1]) : null;
    var nextE = idx >= 0 && idx < ui.list.length - 1 ? entryById(ui.list[idx + 1]) : null;
    // Full text: fetched from the article's own page on request (through the feed's network setting), kept by the
    // server next to what the feed sent. The button toggles between the two; a failure says why and offers a retry.
    var fs = ui.full[e.id] || 'off';
    // The article itself is on its way, or could not be read. What the list already knows (source, title, time)
    // is shown at once; the text is a skeleton while loading, and the list's summary under the reason when it failed.
    var ds = ui.detailState;
    if (ds !== 'ready') d = {};
    var content = fs === 'on' && F.fulltext[e.id] ? F.fulltext[e.id] : d.content_html ? d.content_html : e.summary_text ? '<p>' + esc(e.summary_text) + '</p>' : '<p class="muted">' + tr('（没有正文）') + '</p>';
    var body = ds === 'loading'
      ? '<p class="sr" role="status">' + tr('正在加载文章…') + '</p><div class="prose-skeleton" aria-hidden="true">' + new Array(9).join('<span class="skeleton"></span>') + '</div>'
      : '<div class="prose" dir="auto"' + langAttr(f) + '>' + content + '</div>';
    var detailError = ds !== 'error' ? '' : '<div class="failure">' + notice('danger', tr('无法加载这篇文章'), tr('网络连接失败，请检查网络后重试。下面显示的是列表里的摘要。'), 'alert') +
      '<button type="button" class="btn btn--sm" data-act="retry-entry">' + icon('refresh') + lbl(tr('重试')) + '</button></div>';
    var fullTip = fs === 'on' ? tr('显示 Feed 原文') : tr('抓取全文');
    var fullBtn = !e.url ? '' : '<button type="button" class="act full-btn' + (fs === 'on' ? ' is-on' : '') + '" data-act="toggle-full" aria-pressed="' + (fs === 'on') + '"' + tipAttrs(fullTip, 'd') +
      (fs === 'loading' ? ' aria-busy="true" aria-disabled="true"' : '') + '>' + (fs === 'loading' ? '<span class="spinner" aria-hidden="true"></span>' : icon('file-text')) + '<span class="act__label">' + tr('全文') + '</span></button>';
    var fullError = fs !== 'error' ? '' : '<div class="failure">' + notice('danger', tr('无法抓取全文'), tr('原网页返回 HTTP 403 Forbidden。下面显示的仍是 Feed 提供的内容。'), 'alert') +
      '<button type="button" class="btn btn--sm" data-act="toggle-full">' + icon('refresh') + lbl(tr('重试')) + '</button></div>';
    var readLabel = e.read ? tr('标为未读') : tr('标为已读');
    var starLabel = tr('星标');
    var starTip = e.starred ? tr('取消星标') : tr('加星标');
    function foot(dir, label, n) {
      return '<button type="button" class="pager__link pager__link--' + dir + '" data-act="' + dir + '"' + (n ? '' : ' disabled') + '>' +
        '<span class="pager__label">' + (dir === 'next' ? label + icon('arrow-right') : icon('arrow-left') + label) + '</span><span class="pager__title" dir="auto">' + (n ? esc(n.title || tr('（无标题）')) : tr('没有了')) + '</span></button>';
    }
    return '<header class="artbar" role="toolbar" aria-label="' + tr('文章工具栏') + '">' +
      '<button type="button" class="act back-btn" data-act="close-entry">' + icon('chevron-left') + lbl(tr('返回列表')) + '</button>' +
      (ui.zen ? '<button type="button" class="act zen-exit" data-act="toggle-zen">' + icon('chevron-left') + lbl(tr('退出专注')) + '</button>' : '') +
      '<div class="artbar__nav">' + iconBtn('prev', 'chevron-up', tr('上一篇 (k)'), prevE ? '' : ' disabled') + iconBtn('next', 'chevron-down', tr('下一篇 (j)'), nextE ? '' : ' disabled') +
      '<span class="artbar__pos">' + (idx + 1) + ' / ' + ui.list.length + '</span></div>' +
      '<div class="artbar__acts">' +
      '<button type="button" class="act" data-act="toggle-read"' + tipAttrs(readLabel, 'm') + '>' + icon(e.read ? 'unread' : 'check') + '<span class="act__label">' + readLabel + '</span></button>' +
      '<button type="button" class="act' + (e.starred ? ' is-on' : '') + '" data-act="toggle-star" aria-pressed="' + e.starred + '"' + tipAttrs(starTip, 's') + '>' + icon('star') + '<span class="act__label">' + starLabel + '</span></button>' +
      fullBtn +
      (e.url ? '<a class="act" href="' + esc(e.url) + '" target="_blank" rel="noopener noreferrer"' + tipAttrs(tr('打开原文'), 'v') + '>' + icon('external') + '<span class="act__label">' + tr('原文') + '</span></a>' : '') +
      '<span class="artbar__sep" role="separator" aria-orientation="vertical"></span>' +
      iconBtn('toggle-zen', 'focus', tr('专注阅读 (f)'), ' aria-pressed="' + !!ui.zen + '"', 'zen-btn') +
      '</div></header>' +
      '<div class="pane__scroll"><div class="article">' +
      '<header class="article__head">' +
      '<a class="article__feed" href="/feed/' + f.id + '" data-act="go-feed" data-id="' + f.id + '">' + feedIcon(f) + '<span dir="auto">' + esc(f.title) + '</span></a>' +
      '<h1 class="article__title" dir="auto"' + langAttr(f) + '>' + (e.url ? '<a href="' + esc(e.url) + '" target="_blank" rel="noopener noreferrer">' : '') + (e.title ? esc(e.title) : tr('（无标题）')) + (e.url ? '</a>' : '') + '</h1>' +
      '<p class="article__meta">' + (e.author ? '<span dir="auto">' + esc(e.author) + '</span>' : '') + '<time datetime="' + new Date((e.published_at || e.sort_at) * 1000).toISOString() + '">' + esc(dateTime(e.published_at || e.sort_at)) + '</time>' + (e.url ? '<span>' + esc(hostname(e.url)) + '</span>' : '') + (fs === 'on' ? '<span>' + tr('已抓取全文') + '</span>' : '') + '</p>' +
      '</header>' + detailError + fullError + body +
      (e.enclosures && e.enclosures.length ? '<section class="enclosures"><h2>' + tr('附件') + '</h2>' + e.enclosures.map(function (x) {
        return '<a class="enclosure" href="' + esc(x.url) + '" target="_blank" rel="noopener noreferrer">' + icon('paperclip') + '<span class="enclosure__name">' + esc(x.type || tr('附件')) + '</span><span class="muted">' + esc(hostname(x.url)) + '</span>' + (x.length ? '<span class="muted">' + bytes(x.length) + '</span>' : '') + '</a>';
      }).join('') + '</section>' : '') +
      '<nav class="pager" aria-label="' + tr('文章导航') + '">' + foot('prev', tr('上一篇'), prevE) + foot('next', tr('下一篇'), nextE) + '</nav></div></div>' +
      '<nav class="mobile-actions" aria-label="' + tr('文章操作') + '">' +
      '<button type="button" class="mact" data-act="prev"' + (prevE ? '' : ' disabled') + '>' + icon('arrow-left') + '<span>' + tr('上一篇') + '</span></button>' +
      '<button type="button" class="mact" data-act="toggle-read">' + icon(e.read ? 'unread' : 'check') + '<span>' + readLabel + '</span></button>' +
      '<button type="button" class="mact' + (e.starred ? ' is-on' : '') + '" data-act="toggle-star" aria-pressed="' + e.starred + '">' + icon('star') + '<span>' + starLabel + '</span></button>' +
      (e.url ? '<a class="mact" href="' + esc(e.url) + '" target="_blank" rel="noopener noreferrer">' + icon('external') + '<span>' + tr('原文') + '</span></a>' : '<span></span>') +
      '<button type="button" class="mact" data-act="next"' + (nextE ? '' : ' disabled') + '>' + icon('arrow-right') + '<span>' + tr('下一篇') + '</span></button></nav>';
  }

  function isDrawer() { return win.matchMedia('(width < 64em)').matches; }
  function isPhone() { return win.matchMedia('(width < 48em)').matches; }
  // /settings opens the first section on a wide screen; on a phone it is the index of the stack.
  function currentSettings() { return ui.section || (isPhone() ? null : 'feeds'); }
  function reader() {
    var drawer = ui.navOpen && isDrawer();
    var inert = drawer ? ' inert' : '';
    return '<div class="reader' + (ui.entry && !ui.data ? ' has-entry' : '') + (ui.navOpen ? ' nav-open' : '') + (ui.zen && ui.entry ? ' is-zen' : '') + '">' +
      '<div class="pane pane--nav" id="nav-pane"' + (drawer ? ' role="dialog" aria-modal="true" aria-label="' + tr('导航') + '"' : '') + '>' + sidebar() + '</div>' +
      '<button type="button" class="scrim" data-act="close-nav" aria-label="' + tr('关闭导航') + '" tabindex="-1"></button>' +
      '<section class="pane pane--list" aria-label="' + tr('文章列表') + '"' + inert + '>' + listHeader() + '<div class="pane__scroll">' + listBody() + '</div></section>' +
      '<article class="pane pane--article" aria-label="' + tr('文章') + '"' + inert + '>' + articlePane() + '</article></div>' + dialog();
  }

  /* ---------------- dialogs ---------------- */

  var GITHUB_RE = /^(?:https?:\/\/github\.com\/)?([A-Za-z0-9-]+)\/([A-Za-z0-9._-]+?)(?:\.git)?\/?$/;

  // Modal dialogs are native <dialog>s opened with showModal(): focus containment, inert background,
  // Esc and the back gesture come from the platform. A dialog that collects input is a <form>.
  function sheet(id, title, body, foot, cls, form) {
    var inner = '<div class="dialog__head"><h1 id="' + id + '">' + title + '</h1>' + closeBtn() + '</div>' +
      '<div class="dialog__body">' + body + '</div><div class="dialog__foot">' + foot + '</div>';
    // closedby="any" adds click-outside dismissal; a dialog holding typed input keeps Esc only
    return '<dialog class="dialog' + (cls ? ' ' + cls : '') + '" id="dlg" closedby="' + (dismissable() ? 'any' : 'closerequest') + '" aria-labelledby="' + id + '">' +
      (form ? '<form method="post" novalidate class="dialog__form" method="post" novalidate data-act-submit="' + form + '">' + inner + '</form>' : inner) + '</dialog>';
  }
  // Busy buttons keep their label (a spinner is drawn over it), so the footer never changes width. Never disabled to block validation.
  function primary(label) {
    return '<button class="btn btn--primary' + '"' + (ui.busy.add ? ' aria-busy="true" aria-disabled="true"' : '') + '>' + label + '</button>';
  }

  function addDialog() {
    var a = ui.add;
    var gh = GITHUB_RE.exec(a.value.trim());
    var body = field('add-url', tr('网址或 GitHub 仓库'), textInput('add-url', ' name="url" type="text" inputmode="url" enterkeyhint="go" autocomplete="off"' + IDENT + ' required value="' + esc(a.value) + '" data-act-input="add-url"'), tr('Feed 地址、网站首页，或 {example}', { example: '<code>owner/repo</code>' }));
    var foot, form;
    if (gh && a.step !== 'found') {
      body += '<p class="detected">' + icon('branch') + '<span>' + tr('GitHub 仓库 {repo}', { repo: '<strong>' + esc(gh[1] + '/' + gh[2]) + '</strong>' }) + '</span></p>' +
        '<fieldset><legend class="legend">' + tr('子源') + '</legend><div class="checks-inline">' + pill('Releases', true) + pill('Commits', false) + pill('Tags', false) + '</div></fieldset>' +
        '<div class="grid2">' + field('add-folder', trc('field', '文件夹'), dd('add-folder', folderOptions(), '')) + field('add-net', tr('网络'), dd('add-net', networkOptions(), 'inherit')) + '</div>';
      foot = '<button type="button" class="btn" data-act="close-dialog">' + tr('取消') + '</button>' + primary(trc('verb', '订阅'));
      form = 'add-subscribe-github';
    } else if (a.step === 'found') {
      body += '<fieldset><legend class="legend">' + tr('找到 {n} 个订阅源', { n: db.candidates.length }) + '</legend><div class="choices">' + db.candidates.map(function (c) {
        return '<label class="choice"><input type="radio" name="candidate" value="' + esc(c.url) + '"' + (a.chosen === c.url ? ' checked' : '') + '><span class="choice__text"><span>' + esc(c.title || c.url) + '</span><small>' + esc(c.url) + '</small></span></label>';
      }).join('') + '</div></fieldset><div class="grid2">' + field('add-folder', trc('field', '文件夹'), dd('add-folder', folderOptions(), '')) + field('add-net', tr('网络'), dd('add-net', networkOptions(), 'inherit')) + '</div>';
      foot = '<button type="button" class="btn" data-act="add-back">' + tr('返回') + '</button>' + primary(trc('verb', '订阅'));
      form = 'add-subscribe';
    } else {
      body += '<div class="disclose"><button type="button" class="disclose__toggle" data-act="add-net" aria-expanded="' + !!a.net + '" aria-controls="add-net-panel">' + icon('chevron-right') + lbl(tr('网络设置')) + '</button>' +
        (a.net ? '<div class="disclose__panel" id="add-net-panel">' + field('add-net', tr('网络'), dd('add-net', networkOptions(), 'inherit')) + '</div>' : '') + '</div>';
      foot = '<button type="button" class="btn" data-act="close-dialog">' + tr('取消') + '</button>' + primary(tr('查找订阅源'));
      form = 'add-find';
    }
    return sheet('add-title', tr('添加订阅'), body, foot, null, form);
  }
  // Checkbox drawn as a toggle chip (GitHub sub-feeds).
  function pill(label, checked) {
    return '<label class="pill"><input type="checkbox" name="kinds" value="' + label.toLowerCase() + '"' + (checked ? ' checked' : '') + '><span>' + icon('check', 'pill__on') + icon('plus', 'pill__off') + label + '</span></label>';
  }

  var HELP = [
    ['阅读', [[['j', 'k'], '下一篇 / 上一篇并打开'], [['n', 'p'], '下一篇 / 上一篇（不打开）'], [['o', 'Enter'], '打开选中文章'], [['f'], '专注阅读'], [['d'], '抓取全文 / 显示 Feed 原文'], [['v'], '在新标签页打开原文'], [['Esc'], '关闭文章 / 对话框']]],
    ['标记', [[['m'], '切换已读'], [['s'], '切换星标'], [['Shift', 'A'], '当前范围全部标为已读'], [['r'], '刷新列表']]],
    ['转到', [[[MOD, 'K'], '搜索或跳转'], [['g', 'u'], '转到 未读'], [['g', 'a'], '转到 全部'], [['g', 's'], '转到 星标'], [['?'], '显示快捷键']]]
  ];
  function helpDialog() {
    var body = '<div class="shortcuts-grid">' + HELP.map(function (g) {
      return '<div><h3 class="shortcuts__group">' + tr(g[0]) + '</h3><dl class="shortcuts">' + g[1].map(function (h) {
        return '<div class="shortcuts__row"><dt>' + esc(tr(h[1])) + '</dt><dd>' + keys(h[0]) + '</dd></div>';
      }).join('') + '</dl></div>';
    }).join('') + '</div>';
    return sheet('help-title', tr('键盘快捷键'), body, '<span class="field__hint">' + tr('可在「设置」的「通用」中关闭快捷键。') + '</span><button type="button" class="btn" data-act="close-dialog">' + tr('关闭') + '</button>', 'dialog--wide');
  }

  /* ---------------- command palette ---------------- */

  // Commands are what the reader can already do; feeds and folders are jump targets.
  // No article full-text search: the backend has no search API.
  function commands() {
    var t = currentTheme();
    var nextTheme = { system: 'light', light: 'dark', dark: 'system' }[t];
    var list = [
      { group: tr('操作'), icon: 'plus', label: tr('添加订阅'), run: function () { ACT['open-add'](); } },
      { group: tr('操作'), icon: 'check-all', label: tr('全部标为已读'), keys: ['Shift', 'A'], when: ui.screen === 'reader' && ui.scope.view !== 'starred', run: function () { ui.dialog = null; ACT['mark-all'](); } },
      { group: tr('操作'), icon: 'refresh', label: tr('刷新列表'), keys: ['r'], when: ui.screen === 'reader', run: function () { ui.dialog = null; ACT.reload(); } },
      { group: tr('操作'), icon: 'focus', label: ui.zen ? tr('退出专注阅读') : tr('专注阅读'), keys: ['f'], when: ui.screen === 'reader' && !!ui.entry, run: function () { ui.dialog = null; ACT['toggle-zen'](); } },
      { group: tr('操作'), icon: THEME_ICON[nextTheme], label: tr('切换主题：{theme}', { theme: themeName(nextTheme) }), run: function () { ui.dialog = null; ACT['cycle-theme'](); } },
      { group: tr('操作'), icon: 'keyboard', label: tr('键盘快捷键'), keys: ['?'], run: function () { ui.dialog = 'help'; render(); } },
      { group: tr('转到'), icon: 'inbox', label: tr('未读'), keys: ['g', 'u'], run: function () { jump({ view: 'unread' }); } },
      { group: tr('转到'), icon: 'list', label: tr('全部'), keys: ['g', 'a'], run: function () { jump({ view: 'all' }); } },
      { group: tr('转到'), icon: 'star', label: tr('星标'), keys: ['g', 's'], run: function () { jump({ view: 'starred' }); } },
      { group: tr('转到'), icon: 'settings', label: tr('设置'), run: function () { goto(isPhone() ? 'settings' : 'settings-feeds'); } }
    ];
    if (problemFeeds().length) list.push({ group: tr('转到'), icon: 'alert', label: tr('异常订阅'), run: function () { goto('settings-feeds-errors'); } });
    db.folders.forEach(function (fo) { list.push({ group: tr('文件夹'), icon: 'folder', label: fo.name, meta: tr('{n} 个订阅', { n: feedsIn(fo.id).length }), run: function () { jump({ view: 'unread', folder: fo.id }); } }); });
    db.feeds.forEach(function (f) { list.push({ group: tr('订阅'), feed: f, label: f.title, meta: db.unread[f.id] ? tr('{n} 篇未读', { n: db.unread[f.id] }) : '', run: function () { jump({ view: 'all', feed: f.id }); } }); });
    var q = (ui.cmd.q || '').trim().toLowerCase();
    return list.filter(function (c) { return c.when !== false && (!q || c.label.toLowerCase().indexOf(q) >= 0); });
  }
  function jump(scope) {
    ui.dialog = null;
    if (ui.screen !== 'reader') { goto('reader-list'); }
    setScope(scope);
  }

  function commandDialog() {
    var items = commands();
    if (ui.cmd.active >= items.length) ui.cmd.active = Math.max(0, items.length - 1);
    var html = '', last = '';
    items.forEach(function (c, i) {
      if (c.group !== last) {
        if (last) html += '</div>';
        html += '<div class="palette__group" role="group" aria-labelledby="cmd-g' + i + '"><div class="palette__label" id="cmd-g' + i + '">' + c.group + '</div>';
        last = c.group;
      }
      html += '<div class="palette__item" role="option" id="cmd-opt-' + i + '" data-act="cmd-run" data-i="' + i + '" aria-selected="' + (i === ui.cmd.active) + '">' +
        (c.feed ? feedIcon(c.feed) : icon(c.icon)) + '<span class="palette__text" dir="auto">' + esc(c.label) + '</span>' +
        (c.meta ? '<span class="palette__meta">' + esc(c.meta) + '</span>' : '') + (c.keys ? '<span class="palette__keys">' + keys(c.keys) + '</span>' : '') + '</div>';
    });
    if (last) html += '</div>';
    return '<dialog class="palette" id="dlg" closedby="any" aria-label="' + tr('搜索或跳转') + '">' +
      '<div class="palette__search">' + icon('search') + '<input id="cmd-input" class="palette__input" type="text" role="combobox" aria-expanded="true" aria-controls="cmd-list" aria-autocomplete="list"' +
      (items.length ? ' aria-activedescendant="cmd-opt-' + ui.cmd.active + '"' : '') + ' placeholder="' + tr('搜索订阅、文件夹或命令') + '" autocomplete="off" spellcheck="false" value="' + esc(ui.cmd.q) + '" data-act-input="cmd"><kbd>Esc</kbd></div>' +
      '<div class="palette__list" id="cmd-list" role="listbox" aria-label="' + tr('结果') + '">' + (html || '<p class="palette__empty">' + tr('没有匹配的订阅或命令') + '</p>') + '</div>' +
      '<div class="palette__foot"><span>' + keys(['↑', '↓']) + tr('选择') + '</span><span>' + keys(['Enter']) + tr('执行') + '</span><span>' + keys(['Esc']) + tr('关闭') + '</span></div></dialog>';
  }

  function dialog() {
    if (ui.dialog === 'add') return addDialog();
    if (ui.dialog === 'help') return helpDialog();
    if (ui.dialog === 'command') return commandDialog();
    if (ui.dialog === 'bulk-unsub') return bulkUnsubDialog();
    return '';
  }

  /* ---------------- settings ---------------- */

  var SECTIONS = [
    { group: '内容', items: [['feeds', '订阅', 'rss'], ['folders', '文件夹', 'folder'], ['github', 'GitHub', 'branch'], ['opml', 'OPML', 'file-up']] },
    { group: '分享', items: [['public', '公开页面', 'share']] },
    { group: '系统', items: [['proxies', '代理', 'globe'], ['general', '通用', 'settings'], ['account', '账户', 'user']] }
  ];

  function settings() {
    /*
     * Wide screens: side nav + page. Phones: a two-level stack. /settings is the index (the nav, drawn as a
     * grouped list with chevrons); a section replaces it and carries a back button named after its
     * destination. The view that is not current is not rendered (hidden), so it can't take focus.
     */
    var phone = isPhone();
    var section = currentSettings();
    var showNav = !phone || !section, showPage = !!section;
    var nav = '<nav class="settings__nav" aria-label="' + tr('设置分区') + '"' + (showNav ? '' : ' hidden') + '>' +
      '<div class="settings__navhead"><a class="act settings__back" href="/unread" data-act="goto" data-state="reader">' + icon('arrow-left') + lbl(tr('返回阅读')) + '</a>' +
      iconBtn('open-command', 'search', tr('搜索或跳转') + ' (' + MOD + '+K)') + '</div>' +
      (phone ? '<h1 class="settings__title" tabindex="-1">' + tr('设置') + '</h1>' : '') +
      SECTIONS.map(function (g) {
        return '<div class="navgroup"><h2 class="navgroup__label">' + tr(g.group) + '</h2><ul class="navlist">' + g.items.map(function (it) {
          return '<li><a class="navitem" href="/settings/' + it[0] + '" data-act="goto" data-state="settings-' + it[0] + '"' + (section === it[0] && !phone ? ' aria-current="page"' : '') + '>' +
            '<span class="navitem__slot">' + icon(it[2], 'navitem__icon') + '</span><span class="navitem__name">' + tr(it[1]) + '</span>' +
            // unsaved changes wait in their section: its row says so, in words (a dot would need explaining, and has no tooltip on touch)
            (unsaved(it[0]) ? ' <span class="navitem__mark">' + tr('未保存') + '</span>' : '') + (phone ? icon('chevron-right', 'navitem__chev') : '') + '</a></li>';
        }).join('') + '</ul></div>';
      }).join('') + credit('settings__credit') + '</nav>';
    var bar = phone && section ? '<header class="settings__bar"><a class="act settings__up" href="/settings" data-act="goto" data-state="settings">' + icon('chevron-left') + lbl(tr('设置')) + '</a></header>' : '';
    var page = showPage ? { feeds: pageFeeds, folders: pageFolders, github: pageGithub, public: pagePublic, proxies: pageProxies, opml: pageOpml, general: pageGeneral, account: pageAccount }[section]() : '';
    return '<div class="settings' + (phone ? ' settings--stack' : '') + '">' + nav + bar + '<main class="settings__main" id="main"' + (showPage ? '' : ' hidden') + '><div class="settings__inner">' + page + '</div></main></div>' + dialog();
  }

  function pagehead(title, desc, actions) {
    return '<header class="pagehead"><div class="pagehead__text"><h1 tabindex="-1">' + title + '</h1>' + (desc ? '<p>' + desc + '</p>' : '') + '</div>' + (actions ? '<div class="pagehead__actions">' + actions + '</div>' : '') + '</header>';
  }
  function folderOptions() { return [['', tr('未分类')]].concat(db.folders.map(function (f) { return [String(f.id), f.name]; })); }
  function networkOptions() {
    return [['inherit', tr('跟随默认设置（{name}）', { name: db.proxies[0].name })], ['direct', tr('直连')]].concat(db.proxies.map(function (p) { return ['p' + p.id, tr('代理 {name}', { name: p.name })]; }));
  }
  function networkValue(mode, proxyId) { return mode === 'proxy' ? 'p' + proxyId : mode; }

  function folderFilterOptions() {
    return [['all', tr('全部文件夹')]].concat(db.folders.map(function (f) { return ['f' + f.id, f.name]; })).concat([['none', tr('未分类')]]);
  }
  function groupKey(f) { return f.folder_id == null ? 'none' : 'f' + f.folder_id; }
  function visibleFeeds() {
    var q = (ui.query || '').toLowerCase(), ff = ui.folderFilter || 'all';
    return (ui.filter === 'problems' ? problemFeeds() : db.feeds).filter(function (f) {
      if (ff !== 'all' && groupKey(f) !== ff) return false;
      return !q || f.title.toLowerCase().indexOf(q) >= 0 || f.url.toLowerCase().indexOf(q) >= 0;
    });
  }
  function selectedFeeds() { return db.feeds.filter(function (f) { return ui.sel[f.id]; }); }

  /*
   * Subscriptions, grouped by folder. A group folds; its checkbox picks everything in it. Picking any row
   * brings up the bulk bar (move, network, pause, resume, refresh, unsubscribe). The folder filter narrows the
   * page to one folder, which is also where "manage subscriptions" on the Folders page lands.
   */
  function pageFeeds() {
    var problems = problemFeeds();
    var q = (ui.query || '').toLowerCase();
    var list = visibleFeeds();
    var groups = db.folders.map(function (fo) { return { key: 'f' + fo.id, name: fo.name }; }).concat([{ key: 'none', name: tr('未分类') }]);
    groups.forEach(function (g) { g.feeds = list.filter(function (f) { return groupKey(f) === g.key; }); g.receipts = receiptRows(g.key); });
    var rows = receiptRows('top') + groups.filter(function (g) { return g.feeds.length || g.receipts; }).map(function (g) {
      var open = !ui.fcollapsed[g.key];
      var n = g.feeds.filter(function (f) { return ui.sel[f.id]; }).length;
      var all = n > 0 && n === g.feeds.length;
      return '<li class="table__group" data-key="g' + g.key + '">' +
        box(all, n > 0 && !all, ' data-act-change="sel-group" data-group="' + g.key + '" aria-label="' + tr('选择「{name}」中的全部订阅', { name: esc(g.name) }) + '"' + (g.feeds.length ? '' : ' disabled')) +
        '<button type="button" class="table__fold" data-act="fold-group" data-group="' + g.key + '" aria-expanded="' + open + '">' + icon('chevron-right') + '<span class="table__foldname">' + esc(g.name) + '</span><span class="count">' + g.feeds.length + '</span></button>' +
        (n && !all ? '<span class="table__picked">' + tr('已选 {n} 个', { n: n }) + '</span>' : '') + '</li>' + g.receipts + (open ? g.feeds.map(feedRow).join('') : '');
    }).join('');
    return pagehead(tr('订阅'), ui.flash.feeds ? esc(ui.flash.feeds) : tr('{n} 个订阅，{unread} 篇未读', { n: db.feeds.length, unread: totalUnread() }),
      '<button type="button" class="btn" data-act="refresh-all">' + icon('refresh') + lbl(tr('全部刷新')) + '</button><button type="button" class="btn btn--primary" data-act="open-add">' + icon('plus') + lbl(tr('添加订阅')) + '</button>') +
      '<div class="filterbar">' + searchInput(' aria-label="' + tr('筛选订阅') + '" placeholder="' + tr('按标题或网址筛选') + '" value="' + esc(ui.query || '') + '" data-act-input="feed-query"') +
      '<span class="sr" id="ff-folder-label">' + trc('field', '文件夹') + '</span>' + dd('ff-folder', folderFilterOptions(), ui.folderFilter, { cls: 'dd--filter' }) +
      // "All" needs no number (the page header has it); the problem count sits in a badge of fixed minimum width
      '<div class="tabs" role="group" aria-label="' + tr('状态') + '"><button type="button" class="tabs__item" data-act="feed-filter" data-filter="all" aria-pressed="' + (ui.filter !== 'problems') + '">' + tr('全部') + '</button>' +
      '<button type="button" class="tabs__item" data-act="feed-filter" data-filter="problems" aria-pressed="' + (ui.filter === 'problems') + '">' + tr('异常') + (problems.length ? '<span class="tabs__badge">' + num(problems.length) + '</span>' : '') + '</button></div></div>' +
      (rows ? '<ul class="table table--select">' + rows + '</ul>' : '<div class="empty empty--inline">' + icon('search', 'empty__icon') + '<p class="empty__title">' + (ui.filter === 'problems' && !q && ui.folderFilter === 'all' ? tr('没有出错或已停用的订阅') : tr('没有匹配的订阅')) + '</p></div>') +
      bulkBar();
  }

  // What is left where a subscription was: the result, said in place, with a way back. It leaves by itself.
  function receiptRows(where) {
    return ui.receipts.filter(function (r) { return r.where === where; }).map(function (r) {
      var one = r.feeds.length === 1;
      return '<li class="table__row table__row--center table__receipt" data-key="r' + r.id + '">' + icon('check', 'table__receipt-icon') +
        '<span class="table__receipt-text">' + (one ? tr('已退订「{name}」，文章已删除', { name: esc(r.feeds[0].title) }) : tr('已退订 {n} 个订阅，文章已删除', { n: r.feeds.length })) + '</span>' +
        '<button type="button" class="btn btn--sm" data-act="resub" data-id="' + r.id + '">' + tr('重新订阅') + '</button>' +
        iconBtn('receipt-close', 'x', tr('关闭'), ' data-id="' + r.id + '"') + '</li>';
    }).join('');
  }
  var receiptSeq = 0;
  function addReceipt(feeds, where) {
    var r = { id: ++receiptSeq, feeds: feeds, where: where }, state = ui;
    ui.receipts.push(r);
    (function wait(ms) {
      win.setTimeout(function () {
        if (ui !== state || ui.receipts.indexOf(r) < 0) return;
        var el = doc.querySelector('[data-key="r' + r.id + '"]');
        if (el && (el.matches(':hover') || el.contains(doc.activeElement))) { wait(2000); return; }
        ui.receipts = ui.receipts.filter(function (x) { return x !== r; });
        render();
      }, ms);
    })(8000);
    return r;
  }

  var BULK_GATE = 10;   // unsubscribing this many at once asks for the number to be typed
  function bulkBar() {
    var n = selectedFeeds().length;
    if (!n) return '';
    var busy = ui.busy.bulk ? '" aria-busy="true" aria-disabled="true' : '';
    var sel = selectedFeeds();
    var anyOn = sel.some(function (f) { return f.enabled; }), anyOff = sel.some(function (f) { return !f.enabled; });
    var off = function (on) { return on ? '' : ' aria-disabled="true"'; };
    // one toolbar: what is picked, then three groups (organise, fetching, remove); two rows only when narrow
    return '<div class="bulkdock"><div class="bulkbar" role="region" aria-label="' + tr('批量操作') + '">' +
      '<span class="bulkbar__text">' + (ui.bulkMsg ? esc(ui.bulkMsg) : tr('已选 {n} 个订阅', { n: n })) + '</span>' +
      '<div class="bulkbar__acts">' +
      '<span class="sr" id="bulk-move-label">' + tr('移到文件夹') + '</span>' + dd('bulk-move', folderOptions(), null, { menu: tr('移到文件夹') }) +
      '<span class="sr" id="bulk-net-label">' + tr('网络') + '</span>' + dd('bulk-net', networkOptions(), null, { menu: tr('网络') }) +
      '<span class="bulkbar__sep" aria-hidden="true"></span>' +
      '<button type="button" class="btn btn--sm btn--quiet" data-act="bulk" data-kind="pause"' + off(anyOn) + '>' + tr('暂停抓取') + '</button>' +
      '<button type="button" class="btn btn--sm btn--quiet" data-act="bulk" data-kind="resume"' + off(anyOff) + '>' + tr('恢复抓取') + '</button>' +
      '<button type="button" class="btn btn--sm btn--quiet' + busy + '" data-act="bulk" data-kind="refresh">' + tr('立即刷新') + '</button>' +
      '<span class="bulkbar__sep" aria-hidden="true"></span>' +
      '<button type="button" class="btn btn--sm btn--quiet btn--danger" data-act="bulk-unsub" aria-haspopup="dialog">' + tr('退订') + '</button>' +
      '</div>' + iconBtn('sel-none', 'x', tr('取消选择'), '', 'bulkbar__close') + '</div></div>';
  }
  var bulkTimer = 0;
  function bulkDone(msg) {
    var state = ui;
    ui.bulkMsg = msg;
    announce(msg);
    render();
    win.clearTimeout(bulkTimer);
    bulkTimer = win.setTimeout(function () { if (ui === state) { ui.bulkMsg = null; render(); } }, 3200);
  }
  function bulkApply(kind, value) {
    var sel = selectedFeeds(), n = sel.length;
    if (!n) return;
    if (kind === 'bulk-move') {
      var fid = value ? +value : null;
      sel.forEach(function (f) { f.folder_id = fid; });
      bulkDone(tr('已将 {n} 个订阅移动到「{name}」', { n: n, name: fid ? folderById(fid).name : tr('未分类') }));
    } else if (kind === 'bulk-net') {
      sel.forEach(function (f) { if (value.charAt(0) === 'p') { f.proxy_mode = 'proxy'; f.proxy_id = +value.slice(1); } else { f.proxy_mode = value; f.proxy_id = null; } });
      bulkDone(tr('已更新 {n} 个订阅的网络设置', { n: n }));
    } else if (kind === 'pause') {
      sel.forEach(function (f) { f.enabled = false; f.paused_reason = null; });
      bulkDone(tr('已暂停 {n} 个订阅', { n: n }));
    } else if (kind === 'resume') {
      sel.forEach(function (f) { f.enabled = true; f.paused_reason = null; f.error_count = 0; });
      bulkDone(tr('已恢复 {n} 个订阅，正在抓取', { n: n }));
    } else if (kind === 'refresh') {
      later('bulk', 900, function () { bulkDone(tr('已将 {n} 个订阅加入抓取队列', { n: n })); });
    }
  }
  // Many at once is heavier than one: a dialog that lists what will go, focus on Cancel, and from BULK_GATE up the number typed.
  function bulkUnsubDialog() {
    var sel = selectedFeeds(), n = sel.length, gate = n >= BULK_GATE;
    var body = '<p class="dialog__lead">' + tr('这些订阅的文章和阅读记录会一并删除，无法撤销。') + '</p>' +
      '<ul class="namelist" aria-label="' + tr('将要退订的订阅') + '">' + sel.map(function (f) { return '<li>' + feedIcon(f) + '<span dir="auto">' + esc(f.title) + '</span></li>'; }).join('') + '</ul>' +
      (gate ? field('bulk-n', tr('输入 {n} 确认', { n: n }), textInput('bulk-n', ' inputmode="numeric" autocomplete="off" maxlength="6" data-equals="' + n + '"'), tr('一次退订 {min} 个或更多时需要', { min: BULK_GATE })) : '');
    var busy = ui.busy.bulkUnsub;
    var foot = '<button type="button" class="btn" data-act="close-dialog">' + tr('取消') + '</button>' +
      '<button class="btn btn--danger-solid' + '"' + (busy ? ' aria-busy="true" aria-disabled="true"' : '') + '>' + tr('退订 {n} 个订阅', { n: n }) + '</button>';
    return sheet('bulk-title', tr('退订 {n} 个订阅？', { n: n }), body, foot, null, 'bulk-unsub');
  }

  // One row says what the subscription is and whether it is healthy. Health has two columns of its own, the state
  // in a word and the last success, so they line up from row to row; the line under the name holds the host, the
  // reason when something is wrong, and settings that differ from the defaults. Everything else is in the editor.
  function feedState(f) {
    if (!f.enabled) {
      var m = /^paused after (\d+) consecutive failures$/.exec(f.paused_reason || '');
      return { kind: 'paused', label: f.paused_reason ? tr('已暂停') : tr('已停用'),
        detail: !f.paused_reason ? '' : m ? tr('连续失败 {n} 次后自动暂停', { n: +m[1] }) : f.paused_reason };
    }
    if (f.error_count > 0) return { kind: 'error', label: tr('出错 {n} 次', { n: f.error_count }), detail: f.last_error || '' };
    if (f.last_success_at == null) return { kind: 'pending', label: tr('等待抓取'), detail: '' };
    return { kind: 'ok', label: tr('正常'), detail: '' };
  }
  function feedMeta(f, s) {
    var note = ui.flash['f' + f.id];
    // a result just shown here takes the line for a few seconds, in the same place on every width
    if (note) return '<span class="status status--ok"><span class="status__dot" aria-hidden="true"></span><span class="status__text">' + esc(note) + '</span></span>';
    var parts = ['<span class="table__host">' + esc(hostname(f.url)) + '</span>'];
    if (s.detail) parts.push('<span class="table__why table__why--' + s.kind + '">' + esc(s.detail) + '</span>');
    if (f.interval_override) parts.push('<span>' + tr('每 {duration}', { duration: duration(f.interval_override) }) + '</span>');
    if (f.proxy_mode !== 'inherit') parts.push('<span>' + esc(proxyLabel(f)) + '</span>');
    if (f.fulltext) parts.push('<span>' + tr('自动抓取全文') + '</span>');
    return parts.join('');
  }
  function feedHealth(f, s) {
    var cls = { paused: ' status--warn', error: ' status--danger', pending: '', ok: ' status--ok' }[s.kind];
    var when = f.last_success_at == null ? '' : relative(f.last_success_at);
    return '<span class="table__state status' + cls + '"><span class="status__dot" aria-hidden="true"></span><span class="status__text">' + esc(s.label) + '</span></span>' +
      '<span class="table__when">' + (when ? '<span class="sr">' + tr('上次成功 {success}', { success: esc(when) }) + '</span><span aria-hidden="true">' + esc(when) + '</span>' : '') + '</span>';
  }
  function feedRow(f) {
    var open = ui.editing === f.id;
    var tags = (f.github ? tag('GitHub') : '') + (f.github && f.github.private ? tag(tr('非公开'), 'warn') : '');
    var s = feedState(f), note = ui.flash['f' + f.id];
    var html = '<li class="table__row table__row--feed' + (f.enabled ? '' : ' is-off') + (open ? ' is-open' : '') + (ui.sel[f.id] ? ' is-picked' : '') + '" data-key="f' + f.id + '">' +
      box(ui.sel[f.id], false, ' data-act-change="sel-feed" data-id="' + f.id + '" aria-label="' + tr('选择 {name}', { name: esc(f.title) }) + '"') + feedIcon(f) +
      '<div class="table__main"><div class="table__title"><a class="table__name" href="/feed/' + f.id + '" dir="auto">' + esc(f.title) + '</a>' + tags + '</div>' +
      '<div class="table__sub' + (note ? ' table__sub--note' : '') + '">' + feedMeta(f, s) + '</div>' + feedHealth(f, s) + '</div>' +
      '<div class="table__actions">' + (f.enabled
        ? iconBtn('refresh-row', 'refresh', tr('刷新 {name}', { name: esc(f.title) }), ' data-id="' + f.id + '"', ui.busy['f' + f.id] ? 'is-busy' : '')
        : iconBtn('resume-feed', 'play', tr('恢复抓取 {name}', { name: esc(f.title) }), ' data-id="' + f.id + '"')) +
      iconBtn('edit-feed', 'edit', tr('编辑 {name}', { name: esc(f.title) }), ' data-id="' + f.id + '" aria-expanded="' + open + '"') + '</div>';
    if (open) {
      var st = feedStatus(f), key = 'unsub' + f.id;
      var uo = { confirm: tr('确认退订'), act: 'unsubscribe', data: ' data-id="' + f.id + '"' };
      ARM[key] = uo;
      // armed, the whole action row becomes the one question; Save and Cancel come back when it is answered
      var actions = ui.armed === key
        ? '<div class="formactions formactions--armed" role="group" aria-label="' + tr('确认退订') + '"><span class="arm__note">' + tr('退订后，它的文章和阅读记录会一并删除。') + '</span><span class="spacer"></span>' + armCancel(tr('保留订阅')) + armGo(key, uo) + '</div>'
        : '<div class="formactions"><button type="button" class="btn btn--danger" data-act="arm" data-arm="' + key + '">' + tr('退订') + '</button>' +
          '<span class="spacer"></span><button type="button" class="btn" data-act="edit-feed" data-id="' + f.id + '">' + tr('取消') + '</button><button class="btn btn--primary">' + tr('保存') + '</button></div>';
      html += '<form method="post" novalidate class="table__edit" data-act-submit="save-feed">' +
        (ui.rowError === f.id ? notice('danger', tr('退订失败'), tr('网络连接失败，订阅没有变化。可以再试一次。'), 'alert') : '') +
        (st.kind === 'error' || st.kind === 'paused' ? notice(st.kind === 'error' ? 'danger' : 'warn', esc(st.text), [st.kind === 'error' ? errorHint(f.last_error) : '', tr('上次成功 {success}，上次尝试 {attempt}', { success: esc(relative(f.last_success_at)), attempt: esc(relative(f.last_fetched_at)) })])
          : '<p class="table__editmeta">' + tr('上次成功 {success}', { success: esc(relative(f.last_success_at)) }) + (f.enabled ? '<span aria-hidden="true">·</span>' + tr('下次 {time}', { time: esc(relative(f.next_fetch_at)) }) : '') + '</p>') +
        '<div class="formgrid">' +
        '<div class="formgrid__wide">' + field('ef-url', tr('订阅地址'), textInput('ef-url', ' class="input input--mono" type="url" inputmode="url" value="' + esc(f.url) + '" maxlength="8192" required' + IDENT + (f.github ? ' readonly' : '')),
          f.github ? tr('由 GitHub 仓库决定，不能修改') : tr('修改后会立即重新抓取，已有文章保留')) + '</div>' +
        field('ef-title', tr('标题'), textInput('ef-title', ' value="' + esc(f.user_title || '') + '" placeholder="' + esc(f.source_title) + '" maxlength="300"'), tr('留空则使用 Feed 自带的标题')) +
        field('ef-folder', trc('field', '文件夹'), dd('ef-folder', folderOptions(), f.folder_id == null ? '' : String(f.folder_id))) +
        field('ef-net', tr('网络'), dd('ef-net', networkOptions(), networkValue(f.proxy_mode, f.proxy_id))) +
        field('ef-interval', tr('抓取间隔'), numInput('ef-interval', f.interval_override ? f.interval_override / 60 : 0, tr('分钟'), ' min="0" max="1440"'), tr('0 表示按更新频率自适应')) +
        '<div class="formgrid__wide">' + field('ef-ua', 'User-Agent', textInput('ef-ua', ' class="input input--mono" value="' + esc(ui.values['ef-ua'] != null ? ui.values['ef-ua'] : f.user_agent || '') + '" maxlength="512" pattern="[ -~]*" data-pattern-msg="' + tr('只能使用英文字母、数字和常见符号') + '" placeholder="' + esc(db.settings.user_agent || db.settings.default_user_agent) + '"' + IDENT), tr('留空则跟随全局设置')) + '</div>' +
        '</div>' +
        check(tr('启用抓取'), f.enabled, { hint: f.enabled ? '' : tr('恢复启用会清除自动暂停并立即抓取') }) +
        (f.github ? '' : check(tr('自动抓取全文'), f.fulltext, { name: 'fulltext', hint: tr('默认使用 Feed 提供的内容。开启后，每篇新文章都会打开原网页提取正文，适合只给摘要的 Feed。') })) +
        feedTestRow(f) +
        actions + '</form>';
    }
    return html + '</li>';
  }

  // The server's error stays in its own words. For causes we know, one sentence says what to try.
  function errorHint(err) {
    if (/^HTTP 403\b/.test(err || '')) return tr('可能被站点防火墙拦截，可以尝试更换网络或 User-Agent，并用「测试抓取」验证。');
    if (/address type not supported/.test(err || '')) return tr('代理没能解析这个域名：域名可能已经失效，或代理的 DNS 暂时不可用。');
    return '';
  }
  // Try the form as it stands (address, network, User-Agent) once, without saving. The result has two lines of room
  // from the start, so nothing below it moves when the answer arrives.
  function feedTestRow(f) {
    var t = ui.feedTest[f.id], running = t === 'running', cls = '', dot = '<span class="status__dot" aria-hidden="true"></span>', text;
    if (running) { dot = '<span class="spinner" aria-hidden="true"></span>'; text = tr('测试中…'); }
    else if (!t) { dot = ''; text = tr('用上面填写的地址、网络和 User-Agent 抓取一次，不会保存。'); }
    else if (t.ok) { cls = ' status--ok'; text = tr('可以正常抓取（HTTP {status}，{ms} ms）', { status: String(t.status), ms: t.elapsed_ms }); }
    else {
      cls = ' status--danger';
      text = t.error && t.status ? tr('有响应（HTTP {status}），但内容不是有效的订阅源', { status: String(t.status) })
        : t.error ? esc(t.error) : tr('站点返回 HTTP {status}（{ms} ms）', { status: String(t.status), ms: t.elapsed_ms });
      var hint = errorHint(t.error || 'HTTP ' + t.status);
      if (hint) text += ' ' + tr('换一种网络或 User-Agent 再试。');
    }
    return '<div class="formtest"><button type="button" class="btn' + '" data-act="test-feed" data-id="' + f.id + '"' + (running ? ' aria-busy="true" aria-disabled="true"' : '') + '>' +
      icon('activity') + lbl(tr('测试抓取')) + '</button><p class="formtest__result status' + cls + '" role="status">' + dot + '<span class="formtest__text">' + text + '</span></p></div>';
  }

  function pageFolders() {
    return pagehead(tr('文件夹'), tr('按文件夹整理和阅读订阅；整个文件夹也可以加入公开页面。'), null) +
      '<form method="post" novalidate class="inlineform" data-act-submit="create-folder">' + field('new-folder', tr('新建文件夹'), '<div class="inlinerow">' + textInput('new-folder', ' maxlength="100" required') + '<button class="btn btn--primary">' + icon('plus') + lbl(tr('创建')) + '</button></div>') + '</form>' +
      (!db.folders.length ? '<div class="empty empty--inline">' + icon('folder', 'empty__icon') + '<p class="empty__title">' + tr('还没有文件夹') + '</p><p class="empty__body">' + tr('新建文件夹后，可以在订阅页把订阅移进去。') + '</p></div>' :
      '<ul class="table">' + db.folders.map(function (f, i) {
        // Renaming: the name becomes an editor with its own Save and Cancel, at the row's control size, so the row
        // is as tall as before. The row's actions stay where they are (on a phone they are its second line).
        var main = ui.renaming === f.id
          ? '<form method="post" novalidate class="inlinerow" data-act-submit="save-rename" data-id="' + f.id + '">' +
            textInput('rn-' + f.id, ' class="input input--sm" maxlength="100" aria-label="' + tr('重命名 {name}', { name: esc(f.name) }) + '"' + (ui.renameBad ? ' aria-invalid="true"' : '') + (ui.values['rn-' + f.id] == null ? ' value="' + esc(f.name) + '"' : '')) +
            '<button class="btn btn--sm btn--primary">' + tr('保存') + '</button><button type="button" class="btn btn--sm" data-act="cancel-rename" data-id="' + f.id + '">' + tr('取消') + '</button></form>'
          : '<div class="table__title"><span class="table__lead">' + icon('folder') + '</span><a class="table__name" href="/folder/' + f.id + '">' + esc(f.name) + '</a><span class="table__meta">' + tr('{n} 个订阅', { n: feedsIn(f.id).length }) + '</span></div>';
        return '<li class="table__row table__row--center" data-key="d' + f.id + '"><div class="table__main">' + main + '</div>' +
          '<div class="table__actions">' + iconBtn('move-folder', 'arrow-up', tr('上移 {name}', { name: esc(f.name) }), ' data-i="' + i + '" data-d="-1"' + (i === 0 ? ' disabled' : '')) +
          iconBtn('move-folder', 'arrow-down', tr('下移 {name}', { name: esc(f.name) }), ' data-i="' + i + '" data-d="1"' + (i === db.folders.length - 1 ? ' disabled' : '')) +
          iconBtn('manage-folder', 'rss', tr('管理 {name} 中的订阅', { name: esc(f.name) }), ' data-id="' + f.id + '"') +
          iconBtn('rename-folder', 'edit', tr('重命名 {name}', { name: esc(f.name) }), ' data-id="' + f.id + '"') + armBtn('fold' + f.id, icon('trash'), { cls: 'iconbtn iconbtn--danger', name: tr('删除 {name}', { name: esc(f.name) }), confirm: tr('确认删除'), note: tr('其中的订阅会变为未分类'), act: 'delete-folder', data: ' data-id="' + f.id + '"' }) +
          '</div></li>';
      }).join('') + '</ul><p class="page__note">' + tr('删除文件夹不会删除其中的订阅，它们会变为未分类。') + '</p>');
  }

  // A settings page that reads something on arrival and could not: the reason and a way to try again, where the
  // content would be. Nothing that depends on the missing answer is offered meanwhile.
  function loadFailed(title) {
    return '<div class="failure">' + notice('danger', title, tr('网络连接失败，请检查网络后重试。'), 'alert') +
      '<button type="button" class="btn btn--sm" data-act="retry-load">' + icon('refresh') + lbl(tr('重试')) + '</button></div>';
  }
  function skeletonCard(rows) {
    return '<div class="group__card" aria-hidden="true">' + new Array(rows + 1).join('<div class="srow"><span class="skeleton skeleton--label"></span><span class="skeleton skeleton--control"></span></div>') + '</div>';
  }

  function pageGithub() {
    var t = db.githubToken;
    var repos = {};
    db.feeds.filter(function (f) { return f.github; }).forEach(function (f) {
      var k = f.github.owner + '/' + f.github.name;
      (repos[k] = repos[k] || { name: k, feeds: [], private: false }).feeds.push(f);
      if (f.github.private) repos[k].private = true;
    });
    var kinds = { releases: 'Releases', commits: 'Commits', tags: 'Tags' };
    var tokenRows = t.configured
      ? valueRow('Token', '<code>****' + esc(t.last4) + '</code>') + valueRow(tr('账号'), esc(t.login)) + valueRow(tr('API 额度'), tr('{remaining} / {limit}，{time}重置', { remaining: t.rate.remaining, limit: t.rate.limit, time: esc(relative(t.rate.reset_at)) }))
      : '<div class="srow"><span class="srow__hint">' + tr('未配置。没有 Token 时仅使用 Atom（最近约 10 条）。') + '</span></div>';
    var replace = '<form method="post" novalidate class="srow srow--stack" data-act-submit="save-token">' + field('gh-token', t.configured ? tr('替换 Token') : tr('添加 Token'), '<div class="inlinerow">' +
      passInput('gh-token', ' name="token" autocomplete="off"' + IDENT + ' placeholder="github_pat_…" required') +
      '<button class="btn btn--primary">' + tr('校验并保存') + '</button>' + (t.configured ? armBtn('token', tr('删除'), { confirm: tr('确认删除'), note: tr('之后每个仓库只能取到最近约 10 条'), act: 'delete-token', big: true }) : '') + '</div>') + '</form>';
    // whether a token is set is not known: say so, and do not offer "add" or "replace" on a guess
    if (ui.load === 'error') { tokenRows = '<div class="srow">' + loadFailed(tr('无法读取 Token 状态')) + '</div>'; replace = ''; t = { configured: false }; }
    return pagehead('GitHub', tr('订阅仓库的 Releases、Commits 或 Tags。'), '<button type="button" class="btn btn--primary" data-act="open-add-github">' + icon('plus') + lbl(tr('订阅仓库')) + '</button>') +
      group('Token', tokenRows + replace, { badge: t.configured ? tag(tr('有效'), 'ok') : '', note: tr('建议使用 fine-grained personal access token：Repository access 选「Public repositories (read-only)」，不授予任何权限，有效期 90–180 天。Token 加密存储，只发送给 api.github.com。') }) +
      group(tr('已订阅仓库'), Object.keys(repos).map(function (k) {
        var r = repos[k];
        return '<div class="srow srow--repo"><div class="srow__text"><span class="srow__label">' + icon('branch', 'srow__icon') + esc(r.name) + '</span>' +
          (r.private ? '<span class="status status--warn"><span class="status__dot" aria-hidden="true"></span>' + tr('仓库已不再公开，已从公开页面移除') + '</span>' : '') + '</div>' +
          '<div class="srow__control chips">' + r.feeds.map(function (f) { return '<a class="chip" href="/feed/' + f.id + '">' + kinds[f.github.kind] + (f.github.branch ? '<span class="chip__meta">' + esc(f.github.branch) + '</span>' : '') + '</a>'; }).join('') + '</div></div>';
      }).join(''), { note: tr('编辑或退订请到「订阅」分区。') });
  }

  // One public page per instance: the owner picks feeds and folders, their entries are merged into /p/{slug}.
  // Every row is always rendered; switching things off dims rows instead of removing them, so nothing jumps.
  function publicLinks(c) {
    var base = 'https://rss.example.org/p/' + c.slug;
    var rows = [[tr('网页'), base, true], ['RSS', base + '/feed.xml', c.publish_feeds], ['Atom', base + '/feed.atom', c.publish_feeds], ['JSON Feed', base + '/feed.json', c.publish_feeds], ['OPML', base + '/subscriptions.opml', c.publish_opml]];
    return rows.map(function (r) {
      var on = c.enabled && r[2];
      var dis = on ? '' : ' disabled';
      return '<div class="srow srow--link' + (on ? '' : ' is-off') + '"><span class="srow__label">' + r[0] + '</span><span class="srow__url' + (r[2] ? '' : ' srow__url--none') + '">' + (r[2] ? esc(r[1]) : tr('未公开')) + '</span>' +
        '<span class="srow__actions">' + iconBtn('copy', ui.copied === r[1] ? 'check' : 'copy', tr('复制 {name} 地址', { name: r[0] }), ' data-text="' + esc(r[1]) + '"' + dis, ui.copied === r[1] ? 'is-done' : '') +
        (on ? '<a class="iconbtn" href="' + esc(r[1]) + '" target="_blank" rel="noopener noreferrer" aria-label="' + tr('在新标签页打开 {name} 地址', { name: r[0] }) + '"' + tipAttrs(tr('在新标签页打开')) + '>' + icon('external') + '</a>'
          : '<button type="button" class="iconbtn" aria-label="' + tr('在新标签页打开 {name} 地址', { name: r[0] }) + '" disabled>' + icon('external') + '</button>') + '</span></div>';
    }).join('');
  }

  function pagePublic() {
    var c = db.publicPage;
    var member = function (f, viaFolder) {
      var priv = f.github && f.github.private;
      var checked = viaFolder || c.feed_ids.indexOf(f.id) >= 0;
      return '<label class="member member--child' + (priv || viaFolder ? ' is-disabled' : '') + '"><input type="checkbox" class="box"' + (checked && !priv ? ' checked' : '') + (priv || viaFolder ? ' disabled' : '') + ' data-act-change="feed-member" data-id="' + f.id + '">' +
        feedIcon(f) + '<span class="member__name" dir="auto">' + esc(f.title) + '</span>' +
        (priv ? '<span class="member__note member__note--warn">' + tr('仓库非公开') + '</span>' : viaFolder ? '<span class="member__note">' + tr('随文件夹') + '</span>' : '') + (!f.enabled ? '<span class="member__note">' + tr('已停用，不会输出') + '</span>' : '') + '</label>';
    };
    var members = db.folders.map(function (fo) {
      var on = c.folder_ids.indexOf(fo.id) >= 0;
      return '<label class="member member--folder"><input type="checkbox" class="box"' + (on ? ' checked' : '') + ' data-act-change="folder-member" data-id="' + fo.id + '">' + icon('folder', 'member__icon') + '<span class="member__name">' + esc(fo.name) + '</span><span class="member__note">' + tr('{n} 个订阅', { n: feedsIn(fo.id).length }) + '</span></label>' +
        feedsIn(fo.id).map(function (f) { return member(f, on); }).join('');
    }).join('');
    // "Uncategorised" is not a folder: its checkbox picks the feeds that are there now, one by one (mixed when only some are).
    var loose = unfiled().filter(function (f) { return !(f.github && f.github.private); });
    var looseOn = loose.filter(function (f) { return c.feed_ids.indexOf(f.id) >= 0; }).length;
    if (unfiled().length) {
      members += '<label class="member member--folder">' + box(looseOn > 0 && looseOn === loose.length, looseOn > 0 && looseOn < loose.length, ' data-act-change="loose-members"' + (loose.length ? '' : ' disabled')) +
        icon('folder', 'member__icon') + '<span class="member__name">' + tr('未分类') + '</span><span class="member__note">' + tr('不含以后新增的订阅') + '</span></label>' + unfiled().map(function (f) { return member(f, false); }).join('');
    }
    var nFeeds = db.feeds.filter(function (f) { return !(f.github && f.github.private) && (c.feed_ids.indexOf(f.id) >= 0 || c.folder_ids.indexOf(f.folder_id) >= 0); }).length;
    var slugCtl = '<div class="slug"><span class="affix"><span class="affix__text">/p/</span><input class="affix__input input--mono" id="slug" name="slug" value="' + esc(c.slug) + '" minlength="3" maxlength="64" pattern="[a-z0-9\\-]{3,64}" required' + IDENT + ' data-act-change="pub" data-field="slug"></span>' +
      armBtn('rotate', icon('refresh') + lbl(tr('随机地址')), { cls: 'btn', confirm: tr('更换地址'), note: tr('旧链接会立即失效'), act: 'rotate', big: true }) + '</div>';
    var base = 'https://rss.example.org/p/' + c.slug;
    var desc = tr('把选中的订阅和文件夹汇总到一个只读页面，同时提供 RSS、Atom 和 JSON Feed。访问不需要登录。');
    var openOff = '<button type="button" class="btn" disabled>' + icon('external') + lbl(tr('打开公开页')) + '</button>';
    // Until the page's settings have arrived there is no form: an editable form of defaults would look like
    // "nothing is published" and would be overwritten when the answer comes.
    if (ui.load === 'loading') {
      return pagehead(tr('公开页面'), desc, openOff) + '<p class="sr" role="status">' + tr('加载中…') + '</p>' +
        '<section class="group"><div class="group__head"><div class="group__title"><h2>' + tr('发布') + '</h2></div></div>' + skeletonCard(4) + '</section>' +
        '<section class="group"><div class="group__head"><div class="group__title"><h2>' + tr('公开的订阅') + '</h2></div></div>' + skeletonCard(5) + '</section>';
    }
    if (ui.load === 'error') return pagehead(tr('公开页面'), desc, openOff) + loadFailed(tr('无法加载公开页面的设置'));
    return pagehead(tr('公开页面'), desc,
      c.enabled ? '<a class="btn" href="' + esc(base) + '" target="_blank" rel="noopener noreferrer">' + icon('external') + lbl(tr('打开公开页')) + '</a>' : openOff) +
      group(tr('发布'), switchRow(tr('公开这个页面'), tr('关闭后，公开地址和订阅源都返回 404'), c.enabled, ' data-act-change="pub" data-field="enabled"') +
        '<div class="srow srow--stack">' + field('slug', tr('地址'), slugCtl, tr('3–64 个小写字母、数字或连字符')) + '</div>' + publicLinks(c)) +
      group(tr('公开的订阅'), '<div class="members">' + members + '</div>', { desc: tr('选中文件夹会包含其中现有及以后加入的订阅。非公开的 GitHub 仓库不会出现在公开页面。'), badge: '<span class="group__count">' + tr('已选 {n} 个订阅', { n: nFeeds }) + '</span>' }) +
      group(tr('页面信息'), '<div class="formstack">' + field('pub-title', tr('标题'), textInput('pub-title', ' value="' + esc(c.title) + '" maxlength="200" data-act-change="pub" data-field="title"')) +
        field('pub-desc', tr('简介'), '<textarea class="textarea" id="pub-desc" maxlength="1000" rows="2" data-act-change="pub" data-field="description">' + esc(c.description || '') + '</textarea>', tr('显示在公开页面标题下方，可留空')) + '</div>', { pad: true }) +
      group(tr('输出内容'), srow(null, tr('每篇文章显示'), null, seg([['title', tr('仅标题')], ['summary', tr('摘要')], ['full', tr('全文')]], c.show_content, 'show_content', tr('每篇文章显示'), ' data-act-change="pub" data-field="show_content"')) +
        srow('max-items', tr('最多输出'), tr('更早的文章不会出现在页面和订阅源中'), numInput('max-items', c.max_items, tr('篇'), ' min="1" max="500" data-act-change="pub" data-field="max_items"')) +
        switchRow(tr('提供订阅源'), tr('关闭后，RSS、Atom 和 JSON Feed 地址返回 404，页面上也不再列出它们'), c.publish_feeds, ' data-act-change="pub" data-field="publish_feeds"') +
        switchRow(tr('隐藏来源网站与订阅地址'), tr('只显示订阅名称'), c.hide_source_urls, ' data-act-change="pub" data-field="hide_source_urls"') +
        switchRow(tr('禁止搜索引擎索引'), null, c.noindex, ' data-act-change="pub" data-field="noindex"') +
        switchRow(tr('公开 OPML'), tr('会暴露所选订阅的地址'), c.publish_opml, ' data-act-change="pub" data-field="publish_opml"')) +
      '<p class="page__note">' + tr('不会公开阅读状态、星标、错误信息或代理配置。') + '</p>' +
      savebar('discard-public', 'save-public');
  }

  function pageProxies() {
    return pagehead(tr('代理'), tr('为订阅抓取指定 SOCKS5 或 HTTP 代理。'), '<button type="button" class="btn btn--primary" data-act="add-proxy">' + icon('plus') + lbl(tr('添加代理')) + '</button>') +
      (ui.proxyForm ? proxyForm() : '') +
      '<ul class="table">' + db.proxies.map(function (p) {
        var t = ui.tests && ui.tests[p.id];
        var result = t === 'running' ? '<span class="status"><span class="spinner" aria-hidden="true"></span>' + tr('测试中…') + '</span>'
          : t ? (t.ok ? '<span class="status status--ok"><span class="status__dot" aria-hidden="true"></span>' + tr('连接正常（HTTP {status}，{ms} ms）', { status: String(t.status), ms: t.elapsed_ms }) + '</span>' : '<span class="status status--danger"><span class="status__dot" aria-hidden="true"></span>' + esc(t.error) + '</span>') : '';
        return '<li class="table__row" data-key="p' + p.id + '"><div class="table__main"><div class="table__title"><span class="table__lead">' + icon('globe') + '</span><span class="table__name">' + esc(p.name) + '</span>' + (p.is_default ? tag(tr('默认')) : '') + '</div>' +
          '<div class="table__url table__indent">' + esc(p.scheme + '://' + (p.username ? p.username + '@' : '') + p.host + ':' + p.port) + '</div>' +
          '<div class="table__sub table__indent">' + (p.has_password ? '<span>' + tr('已设置密码') + '</span>' : '') + '<span>' + tr('{n} 个订阅使用', { n: p.feeds_using }) + '</span>' + result + '</div></div>' +
          '<div class="table__actions">' + iconBtn('test-proxy', 'activity', tr('测试连接 {name}', { name: esc(p.name) }), ' data-id="' + p.id + '"', t === 'running' ? 'is-busy' : '') + iconBtn('edit-proxy', 'edit', tr('编辑 {name}', { name: esc(p.name) }), ' data-id="' + p.id + '" aria-expanded="' + (ui.proxyForm === p.id) + '"') +
          armBtn('proxy' + p.id, icon('trash'), { cls: 'iconbtn iconbtn--danger', name: tr('删除 {name}', { name: esc(p.name) }), confirm: tr('确认删除'), act: 'delete-proxy', data: ' data-id="' + p.id + '"' }) + '</div>' +
          (ui.proxyError === p.id ? '<div class="table__full">' + notice('danger', tr('无法删除：代理正在使用'), p.is_default ? tr('{n} 个订阅使用它，且它是默认代理。请先在订阅或「通用」中改用其他网络设置。', { n: p.feeds_using }) : tr('{n} 个订阅使用它。请先在订阅或「通用」中改用其他网络设置。', { n: p.feeds_using }), 'alert') + '</div>' : '') +
          '</li>';
      }).join('') + '</ul><p class="page__note">' + tr('代理不可用时，使用它的订阅会抓取失败，不会改用直连。默认代理在「通用」中设置。') + '</p>';
  }

  // `ui.proxyForm` is true while adding, or the id of the proxy being edited.
  function proxyForm() {
    var p = ui.proxyForm === true ? null : db.proxies.filter(function (x) { return x.id === ui.proxyForm; })[0];
    function val(v) { return p && v != null ? ' value="' + esc(String(v)) + '"' : ''; }
    // A stored password is never shown, so the field starts empty and "empty" means "keep it". Removing it is said
    // with its own button: the field is then off, the hint says what saving will do, and the button takes it back.
    // Nothing is sent before Save.
    var clearing = !!(p && ui.pwClear);
    var pass = passInput('px-pass', ' autocomplete="new-password"' + (clearing ? ' disabled' : ''), clearing);
    if (p && p.has_password) pass = '<div class="inlinerow">' + pass + '<button type="button" class="btn swap" data-act="toggle-pw-clear">' + swap(tr('清除密码'), tr('撤销'), clearing) + '</button></div>';
    return formCard('save-proxy', p ? tr('编辑代理') : tr('添加代理'), '<p class="form__legend">' + tr('带 {mark} 的为必填项。', { mark: '<span aria-hidden="true">*</span>' }) + '</p><div class="formgrid">' +
      field('px-name', tr('名称'), textInput('px-name', ' maxlength="100" required' + val(p && p.name)), null, { req: true }) +
      fieldset('px-scheme', tr('协议'), seg([['socks5h', 'socks5h'], ['socks5', 'socks5'], ['http', 'http'], ['https', 'https']], p ? p.scheme : 'socks5h', 'scheme'), tr('socks5h 由代理解析 DNS，推荐')) +
      field('px-host', tr('主机'), textInput('px-host', ' required placeholder="warpsocks"' + IDENT + val(p && p.host)), null, { req: true }) +
      field('px-port', tr('端口'), numInput('px-port', p ? p.port : 1080, '', ' min="1" max="65535" required'), null, { req: true }) +
      field('px-user', tr('用户名'), textInput('px-user', ' autocomplete="off"' + IDENT + val(p && p.username))) +
      field('px-pass', tr('密码'), pass, !p ? tr('加密存储') : clearing ? tr('保存后清除原密码') : tr('留空则保留原密码')) +
      '</div>', '<button type="button" class="btn" data-act="close-proxy">' + tr('取消') + '</button><button class="btn btn--primary">' + (p ? tr('保存') : tr('添加代理')) + '</button>', { note: tr('保存后可以在列表中测试连接。') });
  }

  function pageOpml() {
    var r = ui.importResult;
    return pagehead('OPML', tr('从其他阅读器迁入或迁出订阅。'), null) +
      group(tr('导入'), '<label class="dropzone' + (ui.drag ? ' is-drag' : '') + '">' + icon('file-up', 'dropzone__icon') + '<strong>' + (ui.drag ? tr('松开以导入') : tr('选择 OPML 文件，或把文件拖到这里')) + '</strong><span>' + (ui.busy.import ? '<span class="spinner" aria-hidden="true"></span>' + tr('正在导入…') : tr('UTF-8，最大 2 MiB')) + '</span><input class="sr" type="file" accept=".opml,.xml" data-act-change="import"></label>' +
        (ui.importError ? notice('danger', null, esc(tr(ui.importError)), 'alert') : '') +
        (r ? notice('ok', tr('新增 12 个，已存在 3 个，失败 1 个。'), '<span class="mono">https://old-blog.example/rss — HTTP 410 Gone</span>', 'status') : ''),
        { pad: true, note: tr('已存在的订阅会被跳过；导入的订阅会在后台陆续抓取。文件夹按 OPML 中最近的分类创建。') }) +
      group(tr('导出'), srow(null, tr('导出全部订阅'), tr('包含文件夹结构'), '<a class="btn" href="/api/v1/opml/export" data-act="noop">' + icon('download') + lbl(tr('下载 OPML')) + '</a>'));
  }

  var REPO = 'https://github.com/DejavuMoe/NanoRSS';
  function backupRow() {
    return srow(null, tr('备份数据库'), ui.backupDone ? tr('已备份到 {path}（{size}）', { path: '<code>backups/nanorss-1796020800.db</code>', size: '48.3 MiB' }) : tr('写入数据目录下的 {path}', { path: '<code>backups/</code>' }), '<button type="button" class="btn' + '" data-act="backup"' + (ui.busy.backup ? ' aria-busy="true" aria-disabled="true"' : '') + '>' + icon('database') + lbl(tr('立即备份')) + '</button>');
  }
  function pageGeneral() {
    var s = db.settings, st = db.status;
    var t = currentTheme();
    var warnings = { kek_in_data_dir: tr('加密主密钥与数据库存放在同一目录，建议通过 NANORSS_KEK 或单独挂载的文件提供。'), no_https: tr('未检测到 HTTPS，登录 Cookie 无法使用 Secure 标志。') };
    var proxyOpts = [['', tr('直连')]].concat(db.proxies.map(function (p) { return [String(p.id), p.name]; }));
    return pagehead(tr('通用'), null, null) +
      group(tr('界面'), srow(null, tr('主题'), null, seg(themeOptions(), t, 'theme', tr('主题'), ' data-act-change="theme"')) +
        // option labels name each language in that language
        srow('g-lang', tr('语言'), tr('只影响这个浏览器'), dd('g-lang', [['auto', tr('跟随浏览器')], ['zh-CN', '简体中文', 'zh-CN'], ['en', 'English', 'en']], langPref))) +
      group(tr('阅读'), switchRow(tr('打开文章时标为已读'), null, s.mark_read_on_open, ' data-act-change="gen" data-field="mark_read_on_open"') +
        switchRow(tr('键盘快捷键'), tr('按 {key} 查看全部快捷键', { key: '<kbd>?</kbd>' }), s.keyboard_shortcuts, ' data-act-change="gen" data-field="keyboard_shortcuts"') +
        srow('g-page', tr('每页文章数'), null, numInput('g-page', s.page_size, tr('篇'), ' min="10" max="100" data-act-change="gen" data-field="page_size"'))) +
      group(tr('抓取'), srow('g-interval', tr('默认抓取间隔'), tr('实际间隔会按订阅更新频率自适应'), numInput('g-interval', s.default_interval / 60, tr('分钟'), ' min="5" max="1440" data-act-change="gen" data-field="default_interval" data-scale="60"')) +
        srow('g-proxy', tr('默认代理'), tr('订阅没有单独设置网络时使用'), dd('g-proxy', proxyOpts, String(s.default_proxy_id || ''))) +
        // a long value: the control takes a line of its own under the label
        srow('g-ua', 'User-Agent', tr('抓取时向站点表明身份。留空使用默认值，订阅可以单独设置'), textInput('g-ua', ' class="input input--mono" value="' + esc(s.user_agent || '') + '" maxlength="512" pattern="[ -~]*" data-pattern-msg="' + tr('只能使用英文字母、数字和常见符号') + '" placeholder="' + esc(s.default_user_agent) + '" data-act-change="gen" data-field="user_agent"' + IDENT), 'srow--wide') +
        switchRow(tr('获取网站图标'), tr('按每个订阅的网络设置（含代理）获取并保存在服务器上，浏览器不会访问来源网站'), s.fetch_favicons, ' data-act-change="gen" data-field="fetch_favicons"')) +
      group(tr('数据保留'), srow('g-read', tr('已读文章'), null, numInput('g-read', s.retain_read_days, tr('天'), ' min="1" max="3650" data-act-change="gen" data-field="retain_read_days"')) +
        srow('g-unread', tr('未读文章'), null, numInput('g-unread', s.retain_unread_days, tr('天'), ' min="1" max="3650" data-act-change="gen" data-field="retain_unread_days"')), { note: tr('星标文章永不清理。') }) +
      savebar('discard-settings', 'save-settings') +
      (ui.load === 'error' ? '' : st.warnings.map(function (w) { return notice('warn', null, esc(warnings[w])); }).join('')) +
      // the status could not be read: say so in its place. Backing up does not depend on it and stays.
      group(tr('系统'), ui.load === 'error' ? '<div class="srow">' + loadFailed(tr('无法读取系统状态')) + '</div>' + backupRow() : valueRow(tr('版本'), '<a class="link" href="' + REPO + '/releases/tag/v' + esc(st.version) + '" target="_blank" rel="noopener noreferrer">' + esc(st.version) + icon('external') + '</a>') + valueRow(tr('启动于'), esc(dateTime(st.started_at))) + valueRow(tr('数据库'), bytes(st.db_size_bytes)) + valueRow(tr('正在抓取'), tr('{n} 个订阅', { n: st.fetching })) +
        backupRow());
  }

  function pageAccount() {
    return pagehead(tr('账户'), null, null) +
      formCard('change-password', tr('修改密码'), (ui.pwDone ? notice('ok', null, tr('密码已修改，其他会话已退出'), 'status') : '') + '<div class="formstack formstack--narrow">' +
        '<input type="text" id="a-user" name="username" autocomplete="username" value="' + esc(db.username) + '" hidden readonly>' +
        field('a-cur', tr('当前密码'), passInput('a-cur', ' name="current_password" autocomplete="current-password" required')) +
        field('a-new', tr('新密码'), passInput('a-new', ' name="new_password" autocomplete="new-password" minlength="12" required data-differs="a-user"'), tr('至少 12 个字符，不能与用户名相同')) + '</div>',
        '<button class="btn btn--primary">' + tr('修改密码') + '</button>', { note: tr('修改后，其他设备上的登录会退出。') }) +
      group(tr('会话'), srow(null, tr('当前登录'), esc(db.username), '<button type="button" class="btn" data-act="goto" data-state="login">' + icon('logout') + lbl(tr('退出登录')) + '</button>'));
  }

  /* ---------------- auth ---------------- */

  function authHead(href, title, desc) {
    return '<div class="auth__head"><a class="auth__mark" href="' + href + '" aria-label="NanoRSS">' + icon('logo') + '</a><h1>' + title + '</h1>' + (desc ? '<p>' + desc + '</p>' : '') + '</div>';
  }

  function login() {
    var limited = ui.limited;
    return '<main class="auth"><form method="post" novalidate class="auth__card" data-act-submit="login">' + authHead('/login', tr('登录 NanoRSS')) +
      field('l-user', tr('用户名'), textInput('l-user', ' name="username" autocomplete="username"' + IDENT + ' value="' + (limited ? 'reader' : '') + '" required')) +
      field('l-pass', tr('密码'), passInput('l-pass', ' name="password" autocomplete="current-password" enterkeyhint="done" required' + (limited ? ' aria-describedby="login-err"' : ''))) +
      (limited ? '<div class="notice notice--danger" id="login-err">' + icon('alert', 'notice__icon') + '<div class="notice__text"><span>' + tr('尝试次数过多，请 {n} 秒后再试', { n: 60 }) + '</span></div></div>' : '') +
      '<button class="btn btn--primary btn--block btn--lg' + '"' + (ui.busy.login || limited ? ' aria-disabled="true"' : '') + (ui.busy.login ? ' aria-busy="true"' : '') + '>' + tr('登录') + '</button></form>' + credit('auth__credit') + '</main>';
  }

  function setup() {
    return '<main class="auth"><form method="post" novalidate class="auth__card" data-act-submit="setup">' + authHead('/setup', tr('初始化 NanoRSS'), tr('一次性设置令牌已打印在服务启动日志中（{name}）。', { name: '<code>setup_token</code>' })) +
      field('s-token', tr('设置令牌'), textInput('s-token', ' class="input input--mono" name="setup_token" autocomplete="one-time-code"' + IDENT + ' required')) +
      field('s-user', tr('用户名'), textInput('s-user', ' name="username" autocomplete="username" maxlength="64"' + IDENT + ' required')) +
      field('s-pass', tr('密码'), passInput('s-pass', ' name="password" autocomplete="new-password" minlength="12" required data-differs="s-user"'), tr('至少 12 个字符，不能与用户名相同')) +
      '<button class="btn btn--primary btn--block btn--lg">' + tr('创建账户') + '</button></form>' + credit('auth__credit') + '</main>';
  }

  /* ---------------- render loop ---------------- */

  function currentSection() {
    return doc.querySelector('[data-state-view]:not([hidden])');
  }

  // Dialogs: remember the opener (re-rendered, so by selector), move focus in, restore it on close.
  var openDialog = null, opener = null;

  function selectorFor(el) {
    if (!el || !el.dataset || !el.dataset.act) return null;
    return '[data-act="' + el.dataset.act + '"]' + (el.dataset.id ? '[data-id="' + el.dataset.id + '"]' : '');
  }

  /*
   * Rendering patches the live tree instead of replacing it: nodes that survive keep their
   * scroll position, focus, typed text and running transitions, and entry animations only play
   * for nodes that are really new (an opened dialog, a popover). This is what keeps clicks from
   * flickering or jumping.
   */
  function sameNode(a, b) {
    if (a.nodeType !== b.nodeType) return false;
    if (leaving(a)) return false;
    if (a.nodeType !== 1) return true;
    return a.tagName === b.tagName && a.id === b.id && a.getAttribute('data-key') === b.getAttribute('data-key');
  }
  function syncAttrs(a, b) {
    var i, at;
    for (i = a.attributes.length - 1; i >= 0; i--) {
      at = a.attributes[i];
      // `open` on a <dialog> belongs to showModal(); removing it would close the modal on every render.
      if (!b.hasAttribute(at.name) && !(at.name === 'open' && a.tagName === 'DIALOG')) a.removeAttribute(at.name);
    }
    for (i = 0; i < b.attributes.length; i++) { at = b.attributes[i]; if (a.getAttribute(at.name) !== at.value) a.setAttribute(at.name, at.value); }
  }
  function morph(a, b) {
    if (a.nodeType !== 1) { if (a.nodeValue !== b.nodeValue) a.nodeValue = b.nodeValue; return; }
    if (a.tagName === 'TEXTAREA') {
      syncAttrs(a, b);
      // Only push the rendered text when the rendered text changed; otherwise keep what was typed.
      if (a.defaultValue !== b.defaultValue) { a.defaultValue = b.defaultValue; a.value = b.defaultValue; }
      return;
    }
    if (a.tagName === 'INPUT') {
      var val = a.getAttribute('value'), chk = a.hasAttribute('checked');
      syncAttrs(a, b);
      if (b.getAttribute('value') !== val && a.value !== (b.getAttribute('value') || '')) a.value = b.getAttribute('value') || '';
      if (b.hasAttribute('checked') !== chk) a.checked = b.hasAttribute('checked');
      return;
    }
    syncAttrs(a, b);
    patchChildren(a, b);
  }
  function patchChildren(a, b) {
    var ac = a.firstChild, bc = b.firstChild, next;
    while (bc) {
      var bn = bc.nextSibling;
      while (ac && leaving(ac)) ac = ac.nextSibling;
      if (ac && sameNode(ac, bc)) { morph(ac, bc); ac = ac.nextSibling; }
      else if (ac && ac.nextSibling && sameNode(ac.nextSibling, bc)) { next = ac.nextSibling; drop(a, ac); morph(next, bc); ac = next.nextSibling; }
      else a.insertBefore(bc, ac);
      bc = bn;
    }
    while (ac) { next = ac.nextSibling; if (!leaving(ac)) drop(a, ac); ac = next; }
  }

  /*
   * Dialogs and popovers leave with a transition instead of vanishing. A surface that the state no longer
   * renders is closed in place (it transitions to its closed style while `overlay` keeps it in the top layer)
   * and removed when its transitions settle. It loses its id first, so a new surface never morphs into it.
   * Where display/overlay cannot transition, popovers get [data-closing] and close after the fade; a modal
   * dialog closes at once there, so focus can return to its opener immediately.
   */
  var LEAVES = 'dialog.dialog, dialog.palette, .dd-menu';
  function leaving(n) { return n.nodeType === 1 && n.hasAttribute('data-leaving'); }
  function isShown(n) { return n.tagName === 'DIALOG' ? n.open : POPOVER && n.matches(':popover-open'); }
  function drop(parent, n) {
    if (n.nodeType === 1 && n.matches(LEAVES) && isShown(n)) leave(n); else parent.removeChild(n);
  }
  var exitOK = null;
  function topLayerExit() {
    if (exitOK !== null) return exitOK;
    exitOK = false;
    if (!(win.CSS && CSS.supports('overlay', 'auto') && CSS.supports('transition-behavior', 'allow-discrete'))) return exitOK;
    var p = doc.createElement('div');
    p.style.cssText = 'transition: display 1s allow-discrete !important; display: block;';
    doc.body.appendChild(p);
    win.getComputedStyle(p).display;
    p.style.display = 'none';
    exitOK = win.getComputedStyle(p).display === 'block';
    p.remove();
    return exitOK;
  }
  function leave(n) {
    var dialog = n.tagName === 'DIALOG', exit = topLayerExit();
    n.removeAttribute('id');
    n.setAttribute('data-leaving', '');
    n.inert = true;
    if (dialog && !exit) { n.close(); n.remove(); return; }
    if (exit) { try { if (dialog) n.close(); else n.hidePopover(); } catch (e) { /* already closed */ } }
    else n.setAttribute('data-closing', '');
    settle(n, function () {
      if (!exit) { try { n.hidePopover(); } catch (e) { /* already closed */ } }
      n.remove();
    });
  }
  // Run done() once the element's own transitions (backdrop included) have finished, or after a cap.
  function settle(n, done) {
    var list = n.getAnimations ? n.getAnimations({ subtree: true }) : [];
    var over = false;
    function end() { if (!over) { over = true; done(); } }
    if (!list.length) { end(); return; }
    Promise.all(list.map(function (a) { return a.finished.catch(function () { /* cancelled */ }); })).then(end);
    win.setTimeout(end, 600);
  }
  var fresh = true;

  /* custom dropdown: popover placement and option highlight without a full render */
  // Show a popover="manual" element in the top layer (no-op where the API is missing: it is position: fixed anyway).
  function topLayer(el, on) {
    if (!POPOVER || !el.hasAttribute('popover')) return;
    try {
      if (on && !el.matches(':popover-open')) el.showPopover();
      if (!on && el.matches(':popover-open')) el.hidePopover();
    } catch (e) { /* detached */ }
  }
  function placeDd() {
    var id = ui.dd.open;
    var btn = id && doc.getElementById(id), menu = id && doc.getElementById(id + '-menu');
    if (!btn || !menu) return;
    topLayer(menu, true);
    var r = btn.getBoundingClientRect(), vw = doc.documentElement.clientWidth, vh = doc.documentElement.clientHeight, gap = 4, edge = 8;
    menu.style.minWidth = r.width + 'px';
    var below = vh - r.bottom - gap - edge, above = r.top - gap - edge;
    var up = menu.scrollHeight > below && above > below;
    menu.style.maxHeight = Math.max(120, up ? above : below) + 'px';
    menu.style.top = (up ? r.top - gap - menu.offsetHeight : r.bottom + gap) + 'px';
    menu.style.left = Math.max(edge, Math.min(r.left, vw - menu.offsetWidth - edge)) + 'px';
    if (up) menu.classList.add('is-up');
    ddReveal(menu);
  }
  function ddReveal(menu) {
    var opt = doc.getElementById(ui.dd.open + '-opt-' + ui.dd.active);
    if (!opt) return;
    if (opt.offsetTop < menu.scrollTop) menu.scrollTop = opt.offsetTop - 4;
    else if (opt.offsetTop + opt.offsetHeight > menu.scrollTop + menu.clientHeight) menu.scrollTop = opt.offsetTop + opt.offsetHeight - menu.clientHeight + 4;
  }
  function ddActive(i) {
    var id = ui.dd.open, d = DD[id];
    if (!d) return;
    ui.dd.active = (i + d.options.length) % d.options.length;
    var menu = doc.getElementById(id + '-menu');
    menu.querySelectorAll('.dd-menu__opt').forEach(function (o, n) { o.classList.toggle('is-active', n === ui.dd.active); });
    doc.getElementById(id).setAttribute('aria-activedescendant', id + '-opt-' + ui.dd.active);
    ddReveal(menu);
  }
  function ddClose(refocus) {
    var id = ui.dd.open;
    if (!id) return;
    ui.dd.open = null;
    ui.dd.active = -1;
    if (refocus) ui.focus = '#' + id;
    render();
  }
  function ddSet(id, i) {
    var d = DD[id];
    if (!d || i < 0) return;
    if (d.menu) { bulkApply(id, d.options[i][0]); return; }
    if (id === 'ff-folder') { ui.folderFilter = d.options[i][0]; ui.editing = null; }
    if (ui.dd.values[id] === d.options[i][0] || (ui.dd.values[id] == null && d.value === d.options[i][0])) return;
    ui.dd.values[id] = d.options[i][0];
    // language is a per-browser display preference: it applies at once, like the theme (no save step)
    if (id === 'g-lang') { setLang(d.options[i][0]); writeLang(); announce(tr('界面语言已切换')); }
    if (id === 'g-proxy') { db.settings.default_proxy_id = d.options[i][0] ? +d.options[i][0] : null; ui.dirty = true; }
  }
  function ddPick(i) {
    var id = ui.dd.open;
    if (!DD[id]) return;
    ddSet(id, i);
    ddClose(true);
  }
  function ddOpenAt(id, at) {
    var d = DD[id];
    if (!d) return;
    ui.dd.open = id; ui.focus = '#' + id;
    var cur = 0; d.options.forEach(function (o, i) { if (o[0] === d.value) cur = i; });
    ui.dd.active = at === 'first' ? 0 : at === 'last' ? d.options.length - 1 : cur;
    render();
  }

  /* tooltip: replaces native title; shows the name and the shortcut */
  var tipEl = null, tipTimer = 0, tipFor = null, tipOut = 0;
  function tipShow(el) {
    if (!el.isConnected) return;
    if (!tipEl) {
      tipEl = doc.createElement('div');
      tipEl.className = 'tip';
      tipEl.setAttribute('aria-hidden', 'true');
      if (POPOVER) tipEl.setAttribute('popover', 'manual');
      tipEl.addEventListener('pointerenter', function () { win.clearTimeout(tipOut); });
      tipEl.addEventListener('pointerleave', function (ev) { if (!(tipFor && tipFor.contains(ev.relatedTarget))) tipSoon(); });
    }
    if (tipEl.parentNode !== doc.body) doc.body.appendChild(tipEl);
    var k = el.dataset.tipKey;
    tipEl.innerHTML = '<span>' + esc(el.dataset.tip) + '</span>' + (k ? '<span class="tip__keys">' + keys(k === '?' ? ['?'] : k.split('+')) + '</span>' : '');
    tipEl.hidden = false;
    topLayer(tipEl, false);
    topLayer(tipEl, true);
    var r = el.getBoundingClientRect(), vw = doc.documentElement.clientWidth, w = tipEl.offsetWidth, h = tipEl.offsetHeight;
    var top = r.bottom + 6;
    if (top + h > doc.documentElement.clientHeight - 4) top = r.top - 6 - h;
    tipEl.style.top = top + 'px';
    tipEl.style.left = Math.max(6, Math.min(r.left + r.width / 2 - w / 2, vw - w - 6)) + 'px';
    tipFor = el;
  }
  function tipOpen() { return !!tipEl && (POPOVER ? tipEl.matches(':popover-open') : !tipEl.hidden); }
  function tipSoon() { win.clearTimeout(tipOut); tipOut = win.setTimeout(tipHide, 300); }
  function tipHide() {
    win.clearTimeout(tipTimer);
    win.clearTimeout(tipOut);
    tipFor = null;
    if (tipEl) { topLayer(tipEl, false); if (!POPOVER) tipEl.hidden = true; }
  }
  function tipLater(el) {
    tipHide();
    if (!el || el.disabled || ui.dd.open) return;
    tipTimer = win.setTimeout(function () { tipShow(el); }, 450);
    tipFor = el;
  }
  doc.addEventListener('pointerover', function (ev) {
    if (ev.pointerType === 'touch') return;
    if (tipEl && tipEl.contains(ev.target)) return;
    var el = ev.target.closest && ev.target.closest('[data-tip]');
    if (el && el === tipFor) { win.clearTimeout(tipOut); return; }
    if (!el && tipOpen()) { tipSoon(); return; }
    if (el !== tipFor) tipLater(el);
  });
  doc.addEventListener('pointerout', function (ev) {
    var el = ev.target.closest && ev.target.closest('[data-tip]');
    if (!el || el.contains(ev.relatedTarget)) return;
    if (tipOpen() && tipEl.contains(ev.relatedTarget)) return;
    if (tipOpen()) tipSoon(); else tipHide();
  });
  doc.addEventListener('focusin', function (ev) {
    var el = ev.target.closest && ev.target.closest('[data-tip]');
    if (el && el.matches(':focus-visible')) tipLater(el); else tipHide();
  });
  doc.addEventListener('pointerdown', function () { tipHide(); }, true);
  // A folder opening or closing changes the height of what scrolls on every frame; while it moves, the scroller keeps
  // its thumb hidden, so the thumb shows once at its final size instead of appearing and shrinking under the pointer.
  doc.addEventListener('transitionrun', function (ev) {
    if (!/^(block-size|height)$/.test(ev.propertyName) || !ev.target.matches('.navlist--children')) return;
    var sc = ev.target.closest('.pane--nav');
    if (sc) { sc.foldRuns = (sc.foldRuns || 0) + 1; sc.classList.add('is-folding'); }
  });
  ['transitionend', 'transitioncancel'].forEach(function (type) {
    doc.addEventListener(type, function (ev) {
      if (!/^(block-size|height)$/.test(ev.propertyName) || !ev.target.matches('.navlist--children')) return;
      var sc = ev.target.closest('.pane--nav');
      if (sc && --sc.foldRuns <= 0) { sc.foldRuns = 0; sc.classList.remove('is-folding'); }
    });
  });
  var renderedAt = 0;
  win.addEventListener('scroll', function (ev) {
    var sc = ev.target === doc ? doc.documentElement : ev.target;
    if (sc && sc.classList) {
      sc.classList.add('is-scrolling');
      win.clearTimeout(sc.sbTimer);
      sc.sbTimer = win.setTimeout(function () { sc.classList.remove('is-scrolling'); }, 900);
    }
    tipHide();
    if (Date.now() - renderedAt < 200) return;
    if (ui && ui.dd.open && !(ev.target.closest && ev.target.closest('.dd-menu'))) ddClose(true);
  }, true);
  win.addEventListener('resize', function () { tipHide(); if (ui && ui.dd.open) ddClose(true); });

  var rendering = false;
  function render() {
    var sec = currentSection();
    if (!sec) return;
    if (ui.dialog && !openDialog) opener = selectorFor(doc.activeElement);
    DD = {};
    ARM = {};
    renderedAt = Date.now();
    var html = ui.screen === 'settings' ? settings() : ui.screen === 'login' ? login() : ui.screen === 'setup' ? setup() : reader();
    var tpl = doc.createElement('template');
    tpl.innerHTML = html;
    if (fresh) { sec.textContent = ''; fresh = false; }
    rendering = true;
    try { patchChildren(sec, tpl.content); } finally { rendering = false; }
    placeDd();
    tipHide();
    var target = ui.focus ? sec.querySelector(ui.focus) : null;
    syncDialog(sec);
    syncDrawer(sec);
    rovingToolbars(sec);
    markTruncated(sec);
    syncListbar(sec);
    revealCurrentTab(sec);
    Array.prototype.forEach.call(sec.querySelectorAll('input.box'), function (b) { b.indeterminate = b.hasAttribute('data-mixed'); });
    if (ui.screen === 'reader') watchListEnd(sec);
    if (!target && ui.dialog && !openDialog) target = sec.querySelector('#dlg input:not([type="hidden"]), #dlg button');
    if (!target && !ui.dialog && openDialog) target = (opener && sec.querySelector(opener)) || sec.querySelector('.entry.is-selected .entry__link, .entry__link');
    if (!target && navWasOpen && !ui.navOpen && isDrawer()) target = sec.querySelector('.menu-btn');
    if (!target && !navWasOpen && ui.navOpen && isDrawer()) target = sec.querySelector('#nav-pane [aria-current="page"], #nav-pane a');
    navWasOpen = !!ui.navOpen;
    if (target) target.focus(ui.focusQuiet ? { preventScroll: true } : undefined);
    ui.focusQuiet = false;
    doc.title = viewTitle() + ' · NanoRSS';
    if (!ui.dialog) opener = null;
    openDialog = ui.dialog || null;
    ui.focus = null;
  }

  var navWasOpen = false;

  // The tab and history list name the active view (one entry per settings level on phones).
  function viewTitle() {
    if (ui.screen === 'login') return tr('登录');
    if (ui.screen === 'setup') return tr('初始化');
    if (ui.screen !== 'settings') return scopeTitle(ui.scope);
    var s = currentSettings(), name = null;
    SECTIONS.forEach(function (g) { g.items.forEach(function (it) { if (it[0] === s) name = tr(it[1]); }); });
    return name ? name + ' · ' + tr('设置') : tr('设置');
  }

  // One polite live region that exists from page load; messages written into it are announced reliably.
  function announce(text, delay) {
    var a = doc.getElementById('announcer');
    a.textContent = '';
    // ariaNotify() announces without a live region; the polite live region is the fallback.
    win.setTimeout(function () {
      if (typeof doc.ariaNotify === 'function') { a.dataset.last = text; doc.ariaNotify(text); } else a.textContent = text;
    }, delay || 30);
  }

  /*
   * Toasts live in a named region. Each has a close button; the timer pauses while the pointer or
   * focus is inside it. The text is announced through the page's live region, not by inserting a new one.
   * Where popover is supported the region is a manual popover, so it shows above an open modal dialog.
   */
  var POPOVER = typeof HTMLElement !== 'undefined' && HTMLElement.prototype.hasOwnProperty('popover');
  function toast(text, action) {
    var box = doc.getElementById('toasts');
    if (POPOVER && !box.hasAttribute('popover')) box.setAttribute('popover', 'manual');
    var t = doc.createElement('div');
    t.className = 'toast';
    t.innerHTML = '<span class="toast__text">' + esc(text) + '</span>' + (action ? '<button type="button" class="act" data-act="' + action.act + '" data-id="' + (action.id || '') + '">' + esc(action.label) + '</button>' : '') +
      '<button type="button" class="iconbtn toast__close" data-act="toast-close" aria-label="' + tr('关闭通知') + '">' + icon('x') + '</button>';
    box.appendChild(t);
    if (POPOVER) { try { if (box.matches(':popover-open')) box.hidePopover(); box.showPopover(); } catch (e) { /* not supported */ } }
    announce(text);
    var left = 5000, start = 0, timer = 0;
    function arm() { start = Date.now(); timer = win.setTimeout(function () { dropToast(t); }, Math.max(left, 1500)); }
    function hold() { win.clearTimeout(timer); left -= Date.now() - start; }
    t.addEventListener('pointerenter', hold);
    t.addEventListener('pointerleave', function () { if (!t.contains(doc.activeElement)) arm(); });
    t.addEventListener('focusin', function (ev) { if (!t.contains(ev.relatedTarget)) hold(); });
    t.addEventListener('focusout', function (ev) { if (!t.contains(ev.relatedTarget) && !t.matches(':hover')) arm(); });
    arm();
  }
  function dropToast(t, force) {
    var box = doc.getElementById('toasts');
    if (!force && t.contains(doc.activeElement)) return;
    if (t.classList.contains('is-leaving')) return;
    t.classList.add('is-leaving');
    settle(t, function () {
      t.remove();
      if (POPOVER && !box.children.length) { try { box.hidePopover(); } catch (e) { /* not open */ } }
    });
  }

  /* modal dialog: open the rendered <dialog> with showModal(); light dismiss where nothing would be lost */
  function syncDialog(sec) {
    var d = sec.querySelector('dialog#dlg');
    if (d && !d.open) { try { d.showModal(); } catch (e) { d.setAttribute('open', ''); } }
  }
  function dismissable() { return ui.dialog === 'bulk-unsub' ? !ui.busy.bulkUnsub : ui.dialog !== 'add' || (!ui.add.value.trim() && ui.add.step === 'input'); }
  // Fallback light dismiss where <dialog closedby> is unsupported (Safari).
  var CLOSEDBY = typeof HTMLDialogElement !== 'undefined' && 'closedBy' in HTMLDialogElement.prototype;
  var downOnBackdrop = false;
  doc.addEventListener('pointerdown', function (ev) { downOnBackdrop = !CLOSEDBY && isBackdrop(ev); }, true);
  function isBackdrop(ev) {
    var d = ev.target;
    if (!d || d.id !== 'dlg' || d.tagName !== 'DIALOG') return false;
    var r = d.getBoundingClientRect();
    return ev.clientX < r.left || ev.clientX > r.right || ev.clientY < r.top || ev.clientY > r.bottom;
  }
  // Esc, the Android back gesture and closedby light dismiss arrive as a cancel event; the state, not the
  // platform, closes the dialog. A repeated Esc without user activation is not cancelable: the dialog closes
  // natively, so drop every layer from the state too.
  doc.addEventListener('cancel', function (ev) {
    if (ev.target.id !== 'dlg') return;
    if (!ev.cancelable) { ui.dd.open = null; ui.dd.active = -1; ui.armed = null; ui.dialog = null; render(); return; }
    ev.preventDefault();
    if (ui.dd.open) { ddClose(true); return; }
    if (ui.armed) { disarm(true); return; }
    ui.dialog = null; render();
  }, true);

  // Any other native close (a still-connected dialog that the state thinks is open) syncs the state.
  doc.addEventListener('close', function (ev) {
    var d = ev.target;
    if (d.id === 'dlg' && d.tagName === 'DIALOG' && d.isConnected && ui.dialog) { ui.dialog = null; render(); }
  }, true);

  /* drawer (narrow screens): modal while open */
  function syncDrawer(sec) {
    var nav = sec.querySelector('#nav-pane');
    if (!nav) return;
    var modal = !!ui.navOpen && isDrawer();
    nav.toggleAttribute('inert', !ui.navOpen && isDrawer());
    if (!modal) { nav.removeAttribute('role'); nav.removeAttribute('aria-modal'); nav.removeAttribute('aria-label'); }
  }

  /* toolbars: one tab stop, arrow keys move between items (roving tabindex) */
  function toolbarItems(tb) {
    return Array.prototype.filter.call(tb.querySelectorAll('button, a[href]'), function (b) { return !b.disabled && b.offsetParent !== null; });
  }
  function rovingToolbars(sec) {
    Array.prototype.forEach.call(sec.querySelectorAll('[role="toolbar"]'), function (tb) {
      var items = toolbarItems(tb);
      var cur = items.filter(function (b) { return b === doc.activeElement; })[0] || items.filter(function (b) { return b.dataset.act && b.dataset.act === ui.toolbarAt; })[0] || items[0];
      items.forEach(function (b) { b.tabIndex = b === cur ? 0 : -1; });
    });
  }
  function toolbarKeys(ev, t) {
    var tb = t.closest && t.closest('[role="toolbar"]');
    if (!tb || ev.altKey || ev.ctrlKey || ev.metaKey) return false;
    var items = toolbarItems(tb), i = items.indexOf(t);
    if (i < 0) return false;
    var rtl = win.getComputedStyle(tb).direction === 'rtl';
    var n = { ArrowRight: rtl ? i - 1 : i + 1, ArrowLeft: rtl ? i + 1 : i - 1, Home: 0, End: items.length - 1 }[ev.key];
    if (n == null) return false;
    ev.preventDefault();
    var next = items[(n + items.length) % items.length];
    items.forEach(function (b) { b.tabIndex = b === next ? 0 : -1; });
    ui.toolbarAt = next.dataset.act || null;
    next.focus();
    return true;
  }

  /* truncated single-line text: the full text is offered as a tooltip on the control that owns it */
  var TRUNC = '.listbar__status .status, .listbar__title h1, .table__row--feed .table__name, .table__row--feed .table__sub > *, .arm__note, .navitem__name, .entry__feed, .pager__title, .srow__url, .dd__value, .palette__text, .dd-menu__label';
  function markTruncated(sec) {
    Array.prototype.forEach.call(sec.querySelectorAll('[data-tip-auto]'), function (el) { el.removeAttribute('data-tip'); el.removeAttribute('data-tip-auto'); });
    Array.prototype.forEach.call(sec.querySelectorAll(TRUNC), function (el) {
      if (el.scrollWidth <= el.clientWidth + 1) return;
      var host = el.closest('a, button, [role="option"]') || el;
      if (host.hasAttribute('data-tip')) return;
      host.setAttribute('data-tip', el.textContent.trim());
      host.setAttribute('data-tip-auto', '');
    });
  }
  var truncTimer = 0;
  win.addEventListener('resize', function () {
    win.clearTimeout(truncTimer);
    truncTimer = win.setTimeout(function () { var sec = currentSection(); if (sec && ui) { markTruncated(sec); syncListbar(sec); if (ui.navOpen) render(); } }, 150);
  });

  /* narrow settings: the nav is a horizontal strip; keep the current page in view (scroll the strip only, never the page) */
  function revealCurrentTab(sec) {
    var nav = sec.querySelector('.settings__nav'), cur = nav && nav.querySelector('[aria-current="page"]');
    if (!cur || nav.scrollWidth <= nav.clientWidth) return;
    var n = nav.getBoundingClientRect(), c = cur.getBoundingClientRect(), pad = 24;
    if (c.left < n.left + pad) nav.scrollLeft -= n.left + pad - c.left;
    else if (c.right > n.right - pad) nav.scrollLeft += c.right - (n.right - pad);
  }
  /* the day labels stick under the list header, whatever height the header has */
  function syncListbar(sec) {
  }

  /*
   * Validation: errors appear only after the user has changed a field and left it, or tried to submit
   * (the :user-invalid moment). Messages are ours, never the browser bubble (forms are novalidate).
   */
  function labelOf(el) {
    var l = el.id && doc.querySelector('label[for="' + el.id + '"]');
    return l ? l.textContent.replace('*', '').trim() : '';
  }
  function checkField(el) {
    if (el.dataset.differs) {
      var o = doc.getElementById(el.dataset.differs);
      el.setCustomValidity(o && el.value && el.value === o.value ? tr('不能与用户名相同') : '');
    }
    if (el.dataset.equals) el.setCustomValidity(el.value.trim() === el.dataset.equals ? '' : tr('请输入 {n}', { n: el.dataset.equals }));
    var v = el.validity;
    if (!el.willValidate || v.valid) return null;
    if (v.valueMissing) return tr('请填写{label}', { label: labelOf(el) });
    if (v.typeMismatch) return tr('请输入完整的网址，以 http:// 或 https:// 开头');
    if (v.tooShort) return tr('至少需要 {n} 个字符', { n: el.minLength });
    if (v.patternMismatch) return el.dataset.patternMsg || tr('只能使用小写字母、数字和连字符，3–64 个字符');
    if (v.rangeUnderflow || v.rangeOverflow || v.badInput || v.stepMismatch) return tr('请输入 {min}–{max} 之间的整数', { min: el.min, max: el.max });
    if (v.customError) return el.validationMessage;
    return tr('内容无效');
  }
  function validateOne(el, speak) {
    var was = ui.errors[el.id], err = checkField(el);
    if (err) ui.errors[el.id] = err; else delete ui.errors[el.id];
    if (err !== was) { render(); if (err && speak) announce(tr('{label}：{error}', { label: labelOf(el), error: err }), 400); }
  }
  function validateForm(form) {
    var first = null;
    Array.prototype.forEach.call(form.elements || form.querySelectorAll('input, textarea'), function (el) {
      if (!el.id || !el.willValidate) return;
      var err = checkField(el);
      if (err) { ui.errors[el.id] = err; first = first || el.id; } else delete ui.errors[el.id];
    });
    render();
    if (first) { var f = doc.getElementById(first); if (f) f.focus(); }
    return !first;
  }
  // A field left by a press (on Save, on Sign in) is checked after that press, not in the middle of it: an error
  // appearing between mouse-down and mouse-up moves the button from under the pointer, and the click misses it.
  var pressing = false, leftField = null;
  function pressEnded() {
    pressing = false;
    var el = leftField; leftField = null;
    if (el) win.setTimeout(function () { if (el.isConnected && ui && ui.touched[el.id]) validateOne(el, true); }, 0);
  }
  doc.addEventListener('pointerdown', function () { pressing = true; }, true);
  doc.addEventListener('pointerup', pressEnded, true);
  doc.addEventListener('pointercancel', pressEnded, true);
  win.addEventListener('blur', pressEnded);
  doc.addEventListener('focusout', function (ev) {
    var el = ev.target;
    if (rendering || !ui || !el.id || !el.willValidate || !ui.touched[el.id]) return;
    if (pressing) leftField = el; else validateOne(el, true);
  });

  // Depth in the phone settings stack: reader 0, settings index 1, a section 2.
  function depth(state) { return state === 'settings' ? 1 : /^settings-/.test(state || '') ? 2 : 0; }
  var VT_TYPES = typeof win.ViewTransition === 'function' && 'types' in win.ViewTransition.prototype;
  // opts.push adds a history entry (user navigation); opts.fromHistory applies a popped entry as is.
  function goto(state, opts) {
    opts = opts || {};
    var a = depth(lastState), b = depth(state);
    var dir = a === b ? null : b > a ? 'forward' : 'backward';
    function run() {
      if (opts.push) win.history.pushState(null, '', win.location.href);
      win.pfuiParams.apply({ state: state }, { updateUrl: !opts.fromHistory });
    }
    // Directional slide only where the levels stack (phones); the CSS reduces it to a cross-fade for reduced motion.
    if (!dir || !isPhone() || !VT_TYPES || doc.visibilityState !== 'visible') { run(); return; }
    try { doc.startViewTransition({ update: run, types: [dir] }); } catch (e) { run(); }
  }
  // Where focus lands after a move between levels: the new view's heading going in, the row we came from going back.
  function focusAfter(from, to) {
    if (!isPhone()) return null;
    if (depth(to) === 2 && depth(from) < 2) return '.settings__main h1';
    if (to === 'settings' && depth(from) === 2) return '.settings__nav [data-state="' + from + '"]';
    if (to === 'settings') return '.settings__title';
    return null;
  }
  win.addEventListener('popstate', function () {
    var id = new URLSearchParams(win.location.search).get('state') || 'reader';
    if (langFromUrl() !== langPref) setLang(langFromUrl());
    if (!SCENARIOS[id] || id === lastState) { if (ui) render(); return; }
    nextFocus = focusAfter(lastState, id);
    goto(id, { fromHistory: true });
  });
  // Crossing the phone breakpoint switches settings between the side nav and the stack.
  win.matchMedia('(width < 48em)').addEventListener('change', function () { if (ui && ui.screen === 'settings') render(); });

  function later(key, ms, fn) {
    if (ui.busy[key]) return;
    ui.busy[key] = true;
    render();
    win.setTimeout(function () { ui.busy[key] = false; fn(); render(); }, ms);
  }

  function setScope(scope) {
    ui.scope = scope;
    ui.entry = null;
    ui.selected = null;
    ui.armed = null;
    ui.navOpen = false;
    ui.noMore = false;
    ui.list = listIds();
    render();
    var l = currentSection().querySelector('.pane--list .pane__scroll');
    if (l) l.scrollTop = 0;
  }

  function openEntry(id) {
    ui.entry = id;
    ui.selected = id;
    markOpened(id);
    render();
    var row = doc.getElementById('entry-' + id);
    if (row) row.scrollIntoView({ block: 'nearest' });
    var art = doc.querySelector('[data-state-view]:not([hidden]) .pane--article .pane__scroll');
    if (art) art.scrollTop = 0;
  }

  function step(dir) {
    var cur = ui.entry || ui.selected;
    var i = ui.list.indexOf(cur);
    var n = ui.list[i + dir];
    if (n == null && i === -1 && dir > 0) n = ui.list[0];
    if (n != null) openEntry(n);
  }

  var ACT = {
    'go-view': function (el) { setScope({ view: el.dataset.view }); },
    'go-feed': function (el) { setScope({ view: 'all', feed: +el.dataset.id }); },
    'go-folder': function (el) { setScope({ view: 'unread', folder: +el.dataset.id }); },
    'set-view': function (el) { var s = Object.assign({}, ui.scope, { view: el.dataset.view }); setScope(s); },
    'toggle-folder': function (el) { ui.collapsed[el.dataset.id] = !ui.collapsed[el.dataset.id]; render(); },
    'open-nav': function () { ui.navOpen = true; render(); },
    'close-nav': function () { ui.navOpen = false; render(); },
    'open-entry': function (el) { openEntry(+el.dataset.id); },
    'quick-star': function (el) { var e = entryById(+el.dataset.id); e.starred = !e.starred; db.starred += e.starred ? 1 : -1; ui.focus = '[data-act="quick-star"][data-id="' + e.id + '"]'; render(); announce(e.starred ? tr('已加星标') : tr('已取消星标')); },
    'quick-read': function (el) { var e = entryById(+el.dataset.id); setRead(e, !e.read); ui.focus = '[data-act="quick-read"][data-id="' + e.id + '"]'; render(); announce(e.read ? tr('已标为已读') : tr('已标为未读')); },
    'toggle-zen': function () { if (!ui.entry) return; ui.zen = !ui.zen; ui.focus = '.zen-btn'; render(); announce(ui.zen ? tr('已进入专注阅读') : tr('已退出专注阅读')); },
    'open-command': function () { ui.dialog = 'command'; ui.cmd = { q: '', active: 0 }; ui.focus = '#cmd-input'; render(); },
    'cmd-run': function (el) { runCommand(+el.dataset.i); },
    'close-entry': function () { ui.focus = '#entry-' + ui.entry + ' .entry__link'; ui.entry = null; ui.zen = false; render(); },
    'prev': function () { step(-1); },
    'next': function () { step(1); },
    'toggle-read': function () { var e = entryById(ui.entry); setRead(e, !e.read); render(); announce(e.read ? tr('已标为已读') : tr('已标为未读')); },
    'toggle-star': function () { var e = entryById(ui.entry); e.starred = !e.starred; db.starred += e.starred ? 1 : -1; render(); announce(e.starred ? tr('已加星标') : tr('已取消星标')); },
    'mark-all': function () {
      if (!scopeUnread(ui.scope)) return;
      // the shortcut pressed again on the armed control is the second press
      if (ui.armed === 'markall') { if (Date.now() - ui.armedAt >= ARM_GUARD) ACT['mark-all-confirm'](); return; }
      ACT.arm({ dataset: { arm: 'markall' } });
    },
    'mark-all-confirm': function () {
      var n = scopeUnread(ui.scope);
      db.entries.forEach(function (e) { if (inScope(e, ui.scope)) e.read = true; });
      Object.keys(db.unread).forEach(function (k) { var f = feedById(+k); if (ui.scope.feed == null && ui.scope.folder == null || ui.scope.feed === +k || f && f.folder_id === ui.scope.folder) db.unread[k] = 0; });
      ui.armed = null; ui.entry = null; ui.list = listIds(); ui.focus = '.listbar .seg__item[aria-pressed="true"]'; render();
      announce(tr('已将 {n} 篇标为已读', { n: n }));
    },
    'retry-entry': function () { ui.detailState = 'loading'; render(); win.setTimeout(function () { ui.detailState = 'ready'; render(); }, 900); },
    'retry-load': function () { ui.load = 'loading'; render(); win.setTimeout(function () { ui.load = 'ready'; render(); }, 900); },
    'retry': function () { ui.data = null; ui.list = []; ui.data = 'loading'; render(); win.setTimeout(function () { ui.data = null; ui.list = listIds(); render(); }, 900); },
    'more': function () { ui.more.state = 'idle'; loadMore(); },
    'toggle-full': function () {
      var e = entryById(ui.entry), state = ui;
      if (!e || !e.url) return;
      var st = ui.full[e.id] || 'off';
      if (st === 'loading') return;
      if (st === 'on') { ui.full[e.id] = 'off'; render(); announce(tr('已显示 Feed 原文')); return; }
      ui.full[e.id] = 'loading';
      render();
      win.setTimeout(function () {
        if (ui !== state || ui.full[e.id] !== 'loading') return;
        ui.full[e.id] = F.fulltext[e.id] ? 'on' : 'error';
        render();
        announce(ui.full[e.id] === 'on' ? tr('已抓取全文') : tr('无法抓取全文'));
      }, 900);
    },
    'refresh-feed': function () { later('feed', 1200, function () { flash('feed', tr('没有新文章')); }); },
    'reload': function () { if (ui.scope && ui.scope.feed != null) { var f = feedById(ui.scope.feed); if (f && f.enabled) ACT['refresh-feed'](); return; } later('reload', 700, function () {}); },
    'resume-feed': function (el) { var f = feedById(+el.dataset.id); f.enabled = true; f.paused_reason = null; f.error_count = 0; render(); later('feed', 1200, function () { f.last_success_at = NOW; flash(ui.screen === 'settings' ? 'f' + f.id : 'feed', tr('已恢复抓取，新增 2 篇')); }); },
    'cycle-theme': function () { var t = win.pfuiParams.get().theme; var n = { system: 'light', light: 'dark', dark: 'system' }[t] || 'light'; win.pfuiParams.apply({ theme: n }, { updateUrl: true }); },
    'goto': function (el) {
      var to = el.dataset.state;
      keepDrafts();
      nextFocus = focusAfter(lastState, to) || (el.closest('.settings__nav') ? '.settings__nav [data-state="' + to + '"]' : null);
      goto(to, { push: true });
    },
    'open-add': function () { ui.dialog = 'add'; ui.add = { step: 'input', value: '' }; ui.focus = '#add-url'; render(); },
    'open-add-github': function () { ui.dialog = 'add'; ui.add = { step: 'input', value: '' }; ui.focus = '#add-url'; render(); },
    'close-dialog': function () { ui.dialog = null; render(); },
    'toast-close': function (el) { var t = el.closest('.toast'); if (t) dropToast(t, true); },
    'reveal': function (el) { var id = el.dataset.for; ui.reveal[id] = !ui.reveal[id]; ui.focus = '[data-act="reveal"][data-for="' + id + '"]'; render(); },
    'add-find': function () {
      var v = ui.add.value.trim();
      later('add', 900, function () {
        if (/gone/.test(v)) { ui.add = { step: 'failed', value: v }; ui.errors['add-url'] = tr(ADD_FAILED); ui.focus = '#add-url'; announce(tr('{label}：{error}', { label: tr('网址或 GitHub 仓库'), error: tr(ADD_FAILED) }), 400); }
        else ui.add = { step: 'found', value: v, chosen: db.candidates[0].url };
      });
    },
    'add-back': function () { ui.add.step = 'input'; render(); },
    'add-subscribe': function () { later('add', 1100, function () { ui.dialog = null; toast(tr('已订阅 {name}', { name: db.candidates[0].title }), { act: 'noop', label: tr('查看') }); }); },
    'add-subscribe-github': function () { later('add', 1100, function () { ui.dialog = null; toast(tr('已订阅 {repo} 的 Releases', { repo: ui.add.value.trim() }), { act: 'noop', label: tr('查看') }); }); },
    'feed-filter': function (el) { ui.filter = el.dataset.filter; ui.editing = null; render(); },
    'edit-feed': function (el) { var id = +el.dataset.id; ui.editing = ui.editing === id ? null : id; ui.armed = null; ui.feedTest = {}; delete ui.values['ef-ua']; render(); },
    'refresh-row': function (el) { var id = el.dataset.id; later('f' + id, 1000, function () { flash('f' + id, tr('已更新，新增 1 篇')); }); },
    'refresh-all': function () { flash('feeds', tr('已将全部订阅加入抓取队列')); render(); },
    'arm': function (el) {
      var key = el.dataset.arm || null;
      if (!key) { disarm(true); return; }
      ui.armed = key; ui.armedAt = Date.now(); ui.rowError = null;
      ui.focus = '.arm__cancel';
      render();
      announce(tr('再按一次「{label}」才会执行', { label: ARM[key] ? ARM[key].confirm : '' }));
    },
    'unsubscribe': function (el) {
      var id = +el.dataset.id, f = feedById(id), failing = ui.id === 'settings-feed-unsub-failed' && !ui.retried;
      later('arm:unsub' + id, 700, function () {
        ui.armed = null;
        if (failing) { ui.retried = true; ui.rowError = id; ui.focus = '[data-arm="unsub' + id + '"]'; announce(tr('退订失败')); return; }
        db.feeds = db.feeds.filter(function (x) { return x.id !== id; });
        delete ui.sel[id];
        ui.editing = null; ui.rowError = null;
        var r = addReceipt([f], groupKey(f));
        ui.focus = '[data-act="resub"][data-id="' + r.id + '"]';
        announce(tr('已退订「{name}」，文章已删除', { name: f.title }));
      });
    },
    'resub': function (el) {
      var r = ui.receipts.filter(function (x) { return x.id === +el.dataset.id; })[0];
      if (!r) return;
      r.feeds.forEach(function (f) { f.last_success_at = null; f.last_fetched_at = null; f.error_count = 0; f.last_error = null; f.enabled = true; f.paused_reason = null; db.unread[f.id] = 0; db.feeds.push(f); });
      db.feeds.sort(function (a, b) { return a.id - b.id; });
      ui.receipts = ui.receipts.filter(function (x) { return x !== r; });
      ui.focus = '[data-act="edit-feed"][data-id="' + r.feeds[0].id + '"]';
      render();
      announce(r.feeds.length === 1 ? tr('已重新订阅 {name}', { name: r.feeds[0].title }) : tr('已重新订阅 {n} 个订阅', { n: r.feeds.length }));
    },
    'receipt-close': function (el) { ui.receipts = ui.receipts.filter(function (x) { return x.id !== +el.dataset.id; }); ui.focus = '.search__input'; render(); },
    'fold-group': function (el) { var k = el.dataset.group; ui.fcollapsed[k] = !ui.fcollapsed[k]; render(); },
    'sel-none': function () { ui.sel = {}; ui.bulkMsg = null; ui.focus = '.search__input'; render(); announce(tr('已取消选择')); },
    'bulk': function (el) { bulkApply(el.dataset.kind); },
    'bulk-unsub': function () { ui.dialog = 'bulk-unsub'; ui.focus = '#dlg .dialog__foot [data-act="close-dialog"]'; render(); },
    'manage-folder': function (el) { carry = { folderFilter: 'f' + el.dataset.id }; nextFocus = '#ff-folder'; goto('settings-feeds', { push: true }); },
    'move-folder': function (el) { var i = +el.dataset.i, d = +el.dataset.d; var a = db.folders; var t = a[i]; a[i] = a[i + d]; a[i + d] = t; render(); },
    'delete-folder': function (el) {
      var id = +el.dataset.id;
      later('arm:fold' + id, 500, function () {
        var f = folderById(id), i = db.folders.indexOf(f);
        db.folders = db.folders.filter(function (x) { return x.id !== id; });
        var n = db.folders[Math.min(i, db.folders.length - 1)];
        ui.focus = n ? '[data-arm="fold' + n.id + '"]' : '#new-folder';
        db.feeds.forEach(function (x) { if (x.folder_id === id) x.folder_id = null; });
        ui.armed = null;
        announce(tr('已删除文件夹 {name}', { name: f.name }));
      });
    },
    'delete-token': function () { later('arm:token', 500, function () { db.githubToken = { configured: false }; ui.armed = null; ui.focus = '#gh-token'; announce(tr('已删除 Token')); }); },
    'rotate': function () { later('arm:rotate', 500, function () { db.publicPage.slug = 'q4n2w7k3x5m6t2b7r3cdyzpvha'; ui.armed = null; ui.focus = '[data-arm="rotate"]'; announce(tr('已更换地址，旧链接已失效')); }); },
    'save-settings': function () {
      if (!validateForm(currentSection().querySelector('.settings__inner'))) return; ui.settingsBase = clone(db.settings); ui.dirty = false; ui.focus = '.savebar__text'; render(); },
    'discard-settings': function () { db.settings = clone(ui.settingsBase); ui.errors = {}; ui.touched = {}; delete ui.dd.values['g-proxy']; ui.dirty = false; ui.focus = '.savebar__text'; render(); },
    'save-public': function () {
      if (!validateForm(currentSection().querySelector('.settings__inner'))) return; ui.publicBase = clone(db.publicPage); ui.dirty = false; ui.focus = '.savebar__text'; render(); },
    'discard-public': function () { db.publicPage = clone(ui.publicBase); ui.errors = {}; ui.touched = {}; ui.dirty = false; ui.focus = '.savebar__text'; render(); },
    'copy': function (el) {
      var text = el.dataset.text, cb = win.navigator.clipboard;
      function done(ok) {
        if (!ok) { toast(tr('无法复制，请手动选中地址复制')); return; }
        ui.copied = text; render(); announce(tr('已复制'));
        win.setTimeout(function () { if (ui.copied === text) { ui.copied = null; render(); } }, 1600);
      }
      if (!cb || !cb.writeText) { done(false); return; }
      cb.writeText(text).then(function () { done(true); }, function () { done(false); });
    },
    // the prototype's server: the site refuses the stored settings and answers once the network or the name changes
    'test-feed': function (el) {
      var id = +el.dataset.id, f = feedById(id), form = el.closest('form');
      if (ui.feedTest[id] === 'running') return;
      var ua = form.querySelector('#ef-ua').value.trim(), net = ui.dd.values['ef-net'];
      var changed = ua !== (f.user_agent || '') || (net != null && net !== networkValue(f.proxy_mode, f.proxy_id));
      ui.values['ef-ua'] = form.querySelector('#ef-ua').value;
      ui.feedTest[id] = 'running'; render();
      win.setTimeout(function () {
        ui.feedTest[id] = /^HTTP 403/.test(f.last_error || '') && !changed ? { ok: false, status: 403, elapsed_ms: 287, error: null } : { ok: true, status: 200, elapsed_ms: 318, error: null };
        render();
      }, 900);
    },
    'test-proxy': function (el) { var id = +el.dataset.id; ui.tests = ui.tests || {}; if (ui.tests[id] === 'running') return; ui.tests[id] = 'running'; render(); win.setTimeout(function () { ui.tests[id] = db.proxyTests[id]; render(); }, 900); },
    'delete-proxy': function (el) {
      var id = +el.dataset.id;
      later('arm:proxy' + id, 500, function () {
        var p = db.proxies.find(function (x) { return x.id === id; });
        ui.armed = null; ui.focus = '[data-arm="proxy' + id + '"]';
        if (p.feeds_using || p.is_default) { ui.proxyError = id; return; }
        db.proxies = db.proxies.filter(function (x) { return x.id !== id; });
        ui.focus = '[data-act="add-proxy"]';
        announce(tr('已删除代理 {name}', { name: p.name }));
      });
    },
    'add-proxy': function () { ui.proxyForm = ui.proxyForm === true ? false : true; ui.pwClear = false; ui.values = {}; ui.focus = ui.proxyForm ? '#px-name' : null; render(); },
    'edit-proxy': function (el) {
      var id = +el.dataset.id;
      ui.proxyForm = ui.proxyForm === id ? false : id; ui.pwClear = false; ui.values = {};
      ui.focus = ui.proxyForm ? '#px-name' : '[data-act="edit-proxy"][data-id="' + id + '"]';
      render();
    },
    'close-proxy': function () { var id = ui.proxyForm; ui.proxyForm = false; ui.pwClear = false; ui.focus = id === true ? '[data-act="add-proxy"]' : '[data-act="edit-proxy"][data-id="' + id + '"]'; render(); },
    'toggle-pw-clear': function () {
      ui.pwClear = !ui.pwClear;
      if (ui.pwClear) { ui.values['px-pass'] = ''; ui.reveal['px-pass'] = false; }
      ui.focus = '[data-act="toggle-pw-clear"]';
      render();
      announce(ui.pwClear ? tr('保存后清除原密码') : tr('留空则保留原密码'));
    },
    'rename-folder': function (el) { var id = +el.dataset.id; ui.renaming = id; ui.renameBad = false; delete ui.values['rn-' + id]; ui.focus = '#rn-' + id; render(); },
    'cancel-rename': function (el) { var id = ui.renaming; ui.renaming = null; ui.renameBad = false; ui.focus = '[data-act="rename-folder"][data-id="' + id + '"]'; render(); },
    'backup': function () { later('backup', 1300, function () { ui.backupDone = true; announce(tr('已备份')); }); },
    'noop': function (el, ev) { if (ev) ev.preventDefault(); },
    'dd-toggle': function (el) { var id = el.dataset.dd; if (ui.dd.open === id) { ddClose(true); return; } ui.dd.open = id; ui.dd.active = -1; ui.focus = '#' + id; render(); },
    'dd-pick': function (el) { ddPick(+el.dataset.i); },
    'add-net': function () { ui.add.net = !ui.add.net; ui.focus = '[data-act="add-net"]'; render(); }
  };

  function runCommand(i) {
    var c = commands()[i];
    if (!c) return;
    c.run();
    if (ui.dialog === 'command') { ui.dialog = null; render(); }
  }

  var SUBMIT = {
    'add-find': function () { ACT['add-find'](); },
    'add-subscribe': function () { ACT['add-subscribe'](); },
    'add-subscribe-github': function () { ACT['add-subscribe-github'](); },
    'save-feed': function (form) {
      var f = feedById(ui.editing), url = form.querySelector('#ef-url').value.trim(), full = form.querySelector('[name="fulltext"]');
      if (db.feeds.some(function (x) { return x.id !== f.id && x.url === url; })) {
        ui.errors['ef-url'] = tr('已经订阅了这个地址'); ui.focus = '#ef-url'; render();
        announce(tr('{label}：{error}', { label: tr('订阅地址'), error: tr('已经订阅了这个地址') }), 400);
        return;
      }
      var moved = url !== f.url;
      f.url = url;
      f.user_agent = form.querySelector('#ef-ua').value.trim() || null;
      ui.feedTest = {}; delete ui.values['ef-ua'];
      if (full) f.fulltext = full.checked;
      ui.editing = null; ui.armed = null;
      ui.focus = '[data-act="edit-feed"][data-id="' + f.id + '"]';
      flash('f' + f.id, moved ? tr('已保存，正在从新地址抓取') : tr('已保存'));
      render();
    },
    'bulk-unsub': function () {
      var sel = selectedFeeds();
      later('bulkUnsub', 800, function () {
        db.feeds = db.feeds.filter(function (f) { return !ui.sel[f.id]; });
        ui.sel = {}; ui.dialog = null; ui.editing = null;
        var r = addReceipt(sel, 'top');
        ui.focus = '[data-act="resub"][data-id="' + r.id + '"]';
        announce(tr('已退订 {n} 个订阅，文章已删除', { n: sel.length }));
      });
    },
    'create-folder': function (form) { var v = form.querySelector('input').value.trim(); if (!v) return; db.folders.push({ id: 99, name: v, position: 99 }); render(); },
    'save-token': function (form) { form.reset(); announce(tr('Token 有效，已保存')); },
    'save-proxy': function () {
      var p = db.proxies.filter(function (x) { return x.id === ui.proxyForm; })[0];
      if (p && ui.pwClear) p.has_password = false;
      ui.focus = p ? '[data-act="edit-proxy"][data-id="' + p.id + '"]' : '[data-act="add-proxy"]';
      ui.proxyForm = false; ui.pwClear = false; render(); announce(tr('已保存'));
    },
    // an empty name is not a way to cancel: the field says so and keeps the focus
    'save-rename': function (form) {
      var id = +form.dataset.id, name = form.querySelector('input').value.trim();
      if (!name) { ui.renameBad = true; ui.values['rn-' + id] = ''; ui.focus = '#rn-' + id; render(); announce(tr('请填写{label}', { label: tr('名称') })); return; }
      db.folders.forEach(function (f) { if (f.id === id) f.name = name; });
      ui.renaming = null; ui.renameBad = false; ui.focus = '[data-act="rename-folder"][data-id="' + id + '"]'; render();
    },
    'change-password': function (form) { form.reset(); ui.pwDone = true; render(); },
    'login': function () { if (!ui.limited) later('login', 700, function () { goto('reader'); }); },
    'setup': function () { goto('reader-first-run'); }
  };

  doc.addEventListener('click', function (ev) {
    if (ui && ui.dialog && downOnBackdrop && isBackdrop(ev)) { downOnBackdrop = false; if (dismissable()) { ui.dialog = null; render(); } return; }
    if (ui && ui.armed && !ui.busy['arm:' + ui.armed] && !ev.target.closest('.arm, .formactions--armed')) disarm(false);
    if (ui && ui.dd.open && !ev.target.closest('.dd-menu, [data-dd="' + ui.dd.open + '"]')) {
      ui.dd.open = null; ui.dd.active = -1; render();
      if (!ev.target.isConnected && !ev.target.closest('[data-act]')) return;
    }
    var el = ev.target.closest('[data-act]');
    if (!el || !ACT[el.dataset.act] || el.getAttribute('aria-disabled') === 'true') return;
    if (el.tagName === 'A' && !el.target) ev.preventDefault();
    if (el.tagName === 'A' && el.target === '_blank') return;
    // the press that armed a delete button cannot also confirm it
    if (el.classList.contains('arm__go') && (Date.now() - ui.armedAt < ARM_GUARD || el.getAttribute('aria-busy') === 'true')) return;
    ACT[el.dataset.act](el, ev);
  });
  doc.addEventListener('submit', function (ev) {
    var form = ev.target.closest('[data-act-submit]');
    if (!form) return;
    ev.preventDefault();
    if (ui.busy.add && form.closest('#dlg')) return;
    // Rate-limited sign-in: the button stays focusable and says why nothing happens.
    if (form.dataset.actSubmit === 'login' && ui.limited) { announce(tr('尝试次数过多，请 {n} 秒后再试', { n: 60 })); return; }
    if (!validateForm(form)) return;
    SUBMIT[form.dataset.actSubmit](form);
  });
  doc.addEventListener('input', function (ev) {
    var el = ev.target;
    if (el.id && el.id.indexOf('rn-') === 0 && ui.renameBad) { ui.renameBad = false; el.removeAttribute('aria-invalid'); }
    if (el.id && el.willValidate) { ui.touched[el.id] = true; if (ui.errors[el.id]) validateOne(el, false); }
    if (el.dataset.actInput === 'add-url') {
      ui.add.value = el.value;
      if (ui.add.step === 'failed') { ui.add.step = 'input'; delete ui.errors['add-url']; }
      render();
    }
    if (el.dataset.actInput === 'cmd') {
      ui.cmd.q = el.value; ui.cmd.active = 0; var at = el.selectionStart; render();
      var ci = doc.getElementById('cmd-input'); if (ci) { ci.focus(); ci.setSelectionRange(at, at); }
    }
    if (el.dataset.actChange === 'pub' && el.type !== 'checkbox' && el.type !== 'radio') pubField(el);
    if (el.dataset.actChange === 'gen' && el.type !== 'checkbox' && el.type !== 'radio') genField(el);
    if (el.dataset.actInput === 'feed-query') {
      ui.query = el.value; var pos = el.selectionStart; render();
      var q = doc.querySelector('[data-act-input="feed-query"]'); if (q) { q.focus(); q.setSelectionRange(pos, pos); }
    }
  });
  doc.addEventListener('change', function (ev) {
    var el = ev.target, a = el.dataset.actChange;
    if (!a) return;
    var c = db.publicPage, id = +el.dataset.id;
    if (a === 'pub') pubField(el);
    if (a === 'gen') genField(el);
    if (a === 'folder-member') { c.folder_ids = el.checked ? c.folder_ids.concat([id]) : c.folder_ids.filter(function (x) { return x !== id; }); ui.dirty = true; render(); }
    if (a === 'feed-member') { c.feed_ids = el.checked ? c.feed_ids.concat([id]) : c.feed_ids.filter(function (x) { return x !== id; }); ui.dirty = true; render(); }
    if (a === 'loose-members') {
      var loose = unfiled().filter(function (f) { return !(f.github && f.github.private); }).map(function (f) { return f.id; });
      c.feed_ids = c.feed_ids.filter(function (x) { return loose.indexOf(x) < 0; }).concat(el.checked ? loose : []);
      ui.dirty = true; render();
    }
    if (a === 'sel-feed') { if (el.checked) ui.sel[id] = true; else delete ui.sel[id]; ui.bulkMsg = null; render(); }
    if (a === 'sel-group') {
      visibleFeeds().forEach(function (f) { if (groupKey(f) === el.dataset.group) { if (el.checked) ui.sel[f.id] = true; else delete ui.sel[f.id]; } });
      ui.bulkMsg = null; render();
    }
    if (a === 'theme') { win.pfuiParams.apply({ theme: el.value }, { updateUrl: true }); return; }
    if (a === 'import') { importFile(el.files && el.files[0]); el.value = ''; }
  });

  // OPML: the same checks whether the file was picked or dropped.
  function importFile(file) {
    ui.importError = null; ui.importResult = false; ui.drag = false;
    if (file && !/\.(opml|xml)$/i.test(file.name)) { ui.importError = '只能导入 .opml 或 .xml 文件'; render(); return; }
    if (file && file.size > 2 * 1024 * 1024) { ui.importError = '文件超过 2 MiB'; render(); return; }
    later('import', 1200, function () { ui.importResult = true; });
  }
  function onOpml() { return !!ui && ui.screen === 'settings' && currentSettings() === 'opml'; }
  function hasFiles(ev) { return !!ev.dataTransfer && Array.prototype.indexOf.call(ev.dataTransfer.types || [], 'Files') >= 0; }
  function setDrag(on) { if (!!ui.drag !== on) { ui.drag = on; render(); } }
  // While this page is open a dropped file never navigates the browser away, wherever it lands.
  doc.addEventListener('dragover', function (ev) {
    if (!onOpml() || !hasFiles(ev)) return;
    ev.preventDefault();
    var zone = ev.target.closest && ev.target.closest('.dropzone');
    ev.dataTransfer.dropEffect = zone && !ui.busy.import ? 'copy' : 'none';
    setDrag(!!zone && !ui.busy.import);
  });
  doc.addEventListener('dragleave', function (ev) {
    if (!onOpml()) return;
    if (!ev.relatedTarget || !(ev.relatedTarget.closest && ev.relatedTarget.closest('.dropzone'))) setDrag(false);
  });
  doc.addEventListener('drop', function (ev) {
    if (!onOpml() || !hasFiles(ev)) return;
    ev.preventDefault();
    var zone = ev.target.closest && ev.target.closest('.dropzone');
    if (!zone || ui.busy.import) { setDrag(false); return; }
    importFile(ev.dataTransfer.files[0]);
  });

  function genField(el) {
    var f = el.dataset.field, k = +el.dataset.scale || 1;
    db.settings[f] = el.type === 'checkbox' ? el.checked : el.type === 'text' ? el.value : (+el.value) * k;
    ui.dirty = true;
    render();
  }
  function pubField(el) {
    var f = el.dataset.field;
    db.publicPage[f] = el.type === 'checkbox' ? el.checked : el.type === 'number' ? +el.value : el.value;
    ui.dirty = true;
    render();
  }

  // Select-only combobox keys (WAI-ARIA APG): focus stays on the button.
  function ddKeys(ev, t) {
    var k = ev.key;
    if (ui.dd.open) {
      var n = DD[ui.dd.open] ? DD[ui.dd.open].options.length : 0;
      if (k === 'ArrowDown' || k === 'ArrowUp') { ev.preventDefault(); ddActive(ui.dd.active + (k === 'ArrowDown' ? 1 : -1)); return true; }
      if (k === 'Home' || k === 'End' || k === 'PageUp' || k === 'PageDown') { ev.preventDefault(); ddActive(k === 'Home' || k === 'PageUp' ? 0 : n - 1); return true; }
      if (k === 'Enter' || k === ' ') { ev.preventDefault(); ddPick(ui.dd.active); return true; }
      if (k === 'Escape') { ev.preventDefault(); ev.stopPropagation(); ddClose(true); return true; }
      if (k === 'Tab') { ddSet(ui.dd.open, ui.dd.active); ui.dd.open = null; ui.dd.active = -1; render(); return true; }
      if (k.length === 1 && /\S/.test(k)) {
        var opts = DD[ui.dd.open].options, start = ui.dd.active + 1;
        for (var i = 0; i < n; i++) { var o = opts[(start + i) % n]; if (o[1].toLowerCase().indexOf(k.toLowerCase()) === 0) { ddActive((start + i) % n); break; } }
        ev.preventDefault(); return true;
      }
      return false;
    }
    if (!(t.classList && t.classList.contains('dd'))) return false;
    if (k === 'ArrowDown' || k === 'ArrowUp' || k === 'Enter' || k === ' ') { ev.preventDefault(); ddOpenAt(t.id, ev.altKey ? null : null); return true; }
    if (k === 'Home' || k === 'End') { ev.preventDefault(); ddOpenAt(t.id, k === 'Home' ? 'first' : 'last'); return true; }
    if (k.length === 1 && /\S/.test(k) && !ev.ctrlKey && !ev.metaKey && !ev.altKey) {
      ev.preventDefault(); ddOpenAt(t.id, null);
      var opts = DD[t.id].options;
      for (var j = 0; j < opts.length; j++) { if (opts[j][1].toLowerCase().indexOf(k.toLowerCase()) === 0) { ddActive(j); break; } }
      return true;
    }
    return false;
  }
  var pendingG = false;
  doc.addEventListener('keydown', function (ev) {
    // While an IME is composing (Chinese, Japanese ...), Enter and the arrows belong to the IME.
    if (ev.isComposing || ev.keyCode === 229) return;
    // A visible tooltip is dismissed by Esc without moving focus, and nothing else happens.
    if (ev.key === 'Escape' && tipOpen()) { ev.preventDefault(); ev.stopPropagation(); tipHide(); return; }
    if (!ui || (ui.screen !== 'reader' && ui.screen !== 'settings')) return;
    var t = ev.target;
    if (ddKeys(ev, t) || toolbarKeys(ev, t)) return;
    if (ui.armed && ev.key === 'Escape') { ev.preventDefault(); ev.stopPropagation(); if (!ui.busy['arm:' + ui.armed]) disarm(true); return; }
    if (ui.renaming && ev.key === 'Escape' && t.id === 'rn-' + ui.renaming) { ev.preventDefault(); ACT['cancel-rename'](); return; }
    // holding Enter or Space down never confirms an armed delete
    if (ev.repeat && t.classList && t.classList.contains('arm__go')) { ev.preventDefault(); return; }
    if (ui.dialog && ev.key === 'Escape') { ev.preventDefault(); ui.dialog = null; render(); return; }
    if ((ev.ctrlKey || ev.metaKey) && !ev.altKey && (ev.key === 'k' || ev.key === 'K')) {
      ev.preventDefault();
      if (ui.dialog === 'command') { ui.dialog = null; render(); } else if (!ui.dialog) { ACT['open-command'](); }
      return;
    }
    if (ui.dialog === 'command' && (ev.key === 'ArrowDown' || ev.key === 'ArrowUp' || ev.key === 'Enter')) {
      ev.preventDefault();
      if (ev.key === 'Enter') { runCommand(ui.cmd.active); return; }
      var n = commands().length;
      if (n) ui.cmd.active = (ui.cmd.active + (ev.key === 'ArrowDown' ? 1 : -1) + n) % n;
      var ci = doc.getElementById('cmd-input'), at = ci ? ci.selectionStart : 0;
      render();
      ci = doc.getElementById('cmd-input'); if (ci) { ci.focus(); ci.setSelectionRange(at, at); }
      var opt = doc.getElementById('cmd-opt-' + ui.cmd.active); if (opt) opt.scrollIntoView({ block: 'nearest' });
      return;
    }
    if (ui.screen !== 'reader') return;
    if (t.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName) || ev.metaKey || ev.ctrlKey || ev.altKey) return;
    var k = ev.key;
    // Enter on a focused link or button keeps its native meaning (as in production keyboard.ts).
    if (k === 'Enter' && t.closest && t.closest('a, button')) return;
    if (ui.dialog) return;
    if (pendingG) {
      pendingG = false;
      var v = { u: 'unread', a: 'all', s: 'starred' }[k];
      if (v) { setScope({ view: v }); ev.preventDefault(); }
      return;
    }
    var map = {
      j: function () { step(1); }, k: function () { step(-1); },
      n: function () { var i = ui.list.indexOf(ui.selected || ui.entry); var n = ui.list[i + 1]; if (n) { ui.selected = n; render(); } },
      p: function () { var i = ui.list.indexOf(ui.selected || ui.entry); var n = ui.list[i - 1]; if (n) { ui.selected = n; render(); } },
      o: function () { if (ui.selected) openEntry(ui.selected); }, Enter: function () { if (ui.selected && t === doc.body) openEntry(ui.selected); },
      m: function () { if (ui.entry) ACT['toggle-read'](); }, s: function () { if (ui.entry) ACT['toggle-star'](); },
      f: function () { ACT['toggle-zen'](); },
      d: function () { if (ui.entry) ACT['toggle-full'](); },
      v: function () { var e = ui.entry && entryById(ui.entry); if (e && e.url) win.open(e.url, '_blank', 'noopener,noreferrer'); },
      A: function () { ACT['mark-all'](); }, r: function () { ACT.reload(); },
      g: function () { pendingG = true; },
      '?': function () { ui.dialog = 'help'; render(); },
      Escape: function () { if (ui.navOpen) ui.navOpen = false; else if (ui.zen) ui.zen = false; else { ui.focus = ui.entry ? '#entry-' + ui.entry + ' .entry__link' : null; ui.entry = null; } render(); }
    };
    if (map[k]) { ev.preventDefault(); map[k](); }
  });

  var lastState = null, nextFocus = null;
  doc.addEventListener('pfui:params', function (ev) {
    var id = ev.detail.state || 'reader';
    if (!SCENARIOS[id]) id = 'reader';
    if (id !== lastState) {
      lastState = id; reset(id); fresh = true; win.scrollTo(0, 0); ui.focus = nextFocus; ui.focusQuiet = !!nextFocus;
      // A state view that is not shown holds nothing. Its markup carries the same ids as the view that replaces
      // it (#ef-folder, #entry-1041, ...), and a lookup by id would land on the hidden copy: a menu placed from a
      // button that is not laid out opens in the corner of the window. Emptying it also closes whatever it had
      // in the top layer (a modal dialog, a menu).
      Array.prototype.forEach.call(doc.querySelectorAll('[data-state-view]'), function (view) {
        if (view.getAttribute('data-state-view') !== id) view.textContent = '';
      });
      openDialog = null; opener = null;
    }
    nextFocus = null;
    render();
  });
  doc.addEventListener('DOMContentLoaded', function () {
    var id = (win.pfuiParams && win.pfuiParams.get().state) || 'reader';
    lastState = SCENARIOS[id] ? id : 'reader';
    reset(lastState);
    render();
  });
})(document, window);
