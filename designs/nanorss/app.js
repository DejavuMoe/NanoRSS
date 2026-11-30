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

  var rtf = new Intl.RelativeTimeFormat('zh-CN', { numeric: 'auto' });
  var dtf = new Intl.DateTimeFormat('zh-CN', { dateStyle: 'medium', timeStyle: 'short', timeZone: TZ });
  var tf = new Intl.DateTimeFormat('zh-CN', { hour: '2-digit', minute: '2-digit', hour12: false, timeZone: TZ });
  var df = new Intl.DateTimeFormat('zh-CN', { month: 'long', day: 'numeric', weekday: 'long', timeZone: TZ });
  var dayKey = new Intl.DateTimeFormat('en-CA', { timeZone: TZ });

  function relative(ts) {
    if (ts == null) return '—';
    var diff = ts - NOW, abs = Math.abs(diff);
    if (abs < 45) return '刚刚';
    var units = [['minute', 60], ['hour', 3600], ['day', 86400], ['month', 2592000], ['year', 31536000]];
    var unit = 'minute', size = 60;
    units.forEach(function (u) { if (abs >= u[1]) { unit = u[0]; size = u[1]; } });
    return rtf.format(Math.round(diff / size), unit);
  }
  function dateTime(ts) { return ts == null ? '—' : dtf.format(new Date(ts * 1000)); }
  function dayLabel(ts) {
    var k = dayKey.format(new Date(ts * 1000));
    if (k === dayKey.format(new Date(NOW * 1000))) return '今天';
    if (k === dayKey.format(new Date((NOW - 86400) * 1000))) return '昨天';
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
    if (secs % 86400 === 0) return secs / 86400 + ' 天';
    if (secs % 3600 === 0) return secs / 3600 + ' 小时';
    return Math.round(secs / 60) + ' 分钟';
  }
  function badge(n) { return n ? (n > 999 ? '999+' : String(n)) : ''; }
  function num(n) { return n.toLocaleString('zh-CN'); }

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
    'help': { screen: 'reader', scope: { view: 'unread' }, entry: 1041, dialog: 'help' },
    'reader-focus': { screen: 'reader', scope: { view: 'unread' }, entry: 1041, zen: true },
    'command': { screen: 'reader', scope: { view: 'unread' }, entry: 1041, dialog: 'command' },
    'add': { screen: 'reader', scope: { view: 'unread' }, entry: 1041, dialog: 'add', add: { step: 'input', value: '' } },
    'add-found': { screen: 'reader', scope: { view: 'unread' }, entry: 1041, dialog: 'add', add: { step: 'found', value: 'https://slow-web.example/', chosen: 'https://slow-web.example/feed.xml' } },
    'add-github': { screen: 'reader', scope: { view: 'unread' }, entry: 1041, dialog: 'add', add: { step: 'input', value: 'example-org/blobstore' } },
    'add-failed': { screen: 'reader', scope: { view: 'unread' }, entry: 1041, dialog: 'add', add: { step: 'failed', value: 'https://gone.example/feed.xml' } },
    'settings-feeds': { screen: 'settings', section: 'feeds', filter: 'all' },
    'settings-feeds-errors': { screen: 'settings', section: 'feeds', filter: 'problems' },
    'settings-feed-edit': { screen: 'settings', section: 'feeds', filter: 'all', editing: 5 },
    'settings-folders': { screen: 'settings', section: 'folders' },
    'settings-github': { screen: 'settings', section: 'github' },
    'settings-collections': { screen: 'settings', section: 'collections' },
    'settings-collection-edit': { screen: 'settings', section: 'collections', editing: 1 },
    'settings-proxies': { screen: 'settings', section: 'proxies' },
    'settings-opml': { screen: 'settings', section: 'opml' },
    'settings-general': { screen: 'settings', section: 'general' },
    'settings-account': { screen: 'settings', section: 'account' },
    'login': { screen: 'login' },
    'login-limited': { screen: 'login', limited: true },
    'setup': { screen: 'setup' }
  };

  var ui = null;   // current scenario state
  var db = null;   // mutable copy of fixtures

  function reset(stateId) {
    db = clone(F);
    ui = clone(SCENARIOS[stateId] || SCENARIOS.reader);
    ui.id = stateId;
    if (ui.data === 'first-run') { db.feeds = []; db.folders = []; db.entries = []; db.unread = {}; }
    if (ui.data === 'caught-up') { db.entries.forEach(function (e) { e.read = true; }); db.unread = {}; }
    ui.collapsed = {};
    ui.busy = {};
    ui.confirmKey = null;
    ui.dirty = false;
    ui.cmd = { q: '', active: 0 };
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
    if (s.feed != null) return (feedById(s.feed) || {}).title || '订阅';
    if (s.folder != null) return (folderById(s.folder) || {}).name || '文件夹';
    return { unread: '未读', all: '全部', starred: '星标' }[s.view];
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
    if (!reason) return '已停用';
    var m = /^paused after (\d+) consecutive failures$/.exec(reason);
    return m ? '已暂停：连续失败 ' + m[1] + ' 次后自动暂停' : '已暂停：' + reason;
  }

  function feedStatus(f) {
    if (!f.enabled) return { kind: 'paused', text: pausedText(f.paused_reason) };
    if (f.error_count > 0) return { kind: 'error', text: '出错 ' + f.error_count + ' 次：' + (f.last_error || '') };
    if (f.last_success_at == null) return { kind: 'pending', text: '等待首次抓取' };
    return { kind: 'ok', text: '正常，' + relative(f.last_success_at) + '更新' };
  }
  function statusHtml(f) {
    var s = feedStatus(f);
    var cls = { paused: ' status--warn', error: ' status--danger', pending: '', ok: ' status--ok' }[s.kind];
    return '<span class="status' + cls + '"><span class="status__dot" aria-hidden="true"></span>' + esc(s.text) + '</span>';
  }
  function proxyLabel(f) {
    if (f.proxy_mode === 'direct') return '直连';
    if (f.proxy_mode === 'proxy') { var p = db.proxies.find(function (x) { return x.id === f.proxy_id; }); return '代理 ' + (p ? p.name : ''); }
    return '跟随默认设置';
  }

  /* ---------------- shared pieces ---------------- */

  function currentTheme() { return (win.pfuiParams && win.pfuiParams.get().theme) || 'system'; }
  var THEMES = [['light', '浅色'], ['dark', '深色'], ['system', '跟随系统']];
  var THEME_ICON = { light: 'sun', dark: 'moon', system: 'monitor' };
  var MOD = /Mac|iPhone|iPad/.test(win.navigator.platform || '') ? '⌘' : 'Ctrl';

  function brand(href) {
    return '<a class="brand" href="' + (href || '/unread') + '" data-act="go-view" data-view="unread">' + icon('logo', 'brand__mark') + '<span>NanoRSS</span></a>';
  }
  function act(a, label, extra, cls) {
    return '<button type="button" class="act' + (cls ? ' ' + cls : '') + '" data-act="' + a + '"' + (extra || '') + '>' + label + '</button>';
  }
  // Icon-only button: the label is the accessible name and the tooltip.
  function iconBtn(a, ic, label, extra, cls) {
    return '<button type="button" class="iconbtn' + (cls ? ' ' + cls : '') + '" data-act="' + a + '" aria-label="' + label + '" title="' + label + '"' + (extra || '') + '>' + icon(ic) + '</button>';
  }
  function keys(list) { return list.map(function (k) { return '<kbd>' + esc(k) + '</kbd>'; }).join(''); }
  function tag(text, kind) { return '<span class="tag' + (kind ? ' tag--' + kind : '') + '">' + esc(text) + '</span>'; }
  function notice(kind, title, body, role) {
    var ic = { danger: 'alert', warn: 'alert', ok: 'check-circle' }[kind] || 'alert';
    return '<div class="notice notice--' + kind + '"' + (role ? ' role="' + role + '"' : '') + '>' + icon(ic, 'notice__icon') + '<div class="notice__text">' +
      (title ? '<span class="notice__title">' + title + '</span>' : '') + (body ? '<span>' + body + '</span>' : '') + '</div></div>';
  }
  function closeBtn() { return iconBtn('close-dialog', 'x', '关闭'); }
  function check(label, checked, opts) {
    opts = opts || {};
    return '<label class="check"><input type="checkbox" class="switch"' + (checked ? ' checked' : '') + (opts.attrs || '') + '>' +
      '<span class="check__text"><span>' + label + '</span>' + (opts.hint ? '<small>' + opts.hint + '</small>' : '') + '</span></label>';
  }
  // First letter of a feed title, used as a quiet monogram (no remote favicons: CSP and privacy).
  function monogram(title) {
    var m = /[\p{L}\p{N}]/u.exec(title || '');
    return '<span class="mono-mark" aria-hidden="true">' + esc(m ? m[0].toUpperCase() : '#') + '</span>';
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
      var flag = st.kind === 'error' ? icon('alert', 'navitem__flag navitem__flag--error') + '<span class="sr">（出错）</span>'
        : st.kind === 'paused' ? icon('pause', 'navitem__flag navitem__flag--paused') + '<span class="sr">（已暂停）</span>' : '';
      return '<li><a class="navitem" href="/feed/' + f.id + '" data-act="go-feed" data-id="' + f.id + '"' + cur(s.feed === f.id) + '>' + monogram(f.title) +
        '<span class="navitem__name" dir="auto">' + esc(f.title) + '</span>' + flag + '<span class="navitem__count">' + badge(db.unread[f.id]) + '</span></a></li>';
    }
    var tree = db.folders.map(function (fo) {
      var open = !ui.collapsed[fo.id];
      return '<li><div class="folder"><button type="button" class="twisty" data-act="toggle-folder" data-id="' + fo.id + '" aria-expanded="' + open + '" aria-label="' + (open ? '折叠 ' : '展开 ') + esc(fo.name) + '">' + icon('chevron-right') + '</button>' +
        '<a class="navitem navitem--folder" href="/folder/' + fo.id + '" data-act="go-folder" data-id="' + fo.id + '"' + cur(s.folder === fo.id) + '><span class="navitem__name">' + esc(fo.name) + '</span><span class="navitem__count">' + badge(folderUnread(fo.id)) + '</span></a></div>' +
        (open ? '<ul class="navlist navlist--children">' + feedsIn(fo.id).map(feedItem).join('') + '</ul>' : '') + '</li>';
    }).join('') + unfiled().map(feedItem).join('');
    var problems = problemFeeds().length;
    var t = currentTheme();
    var tLabel = '主题：' + THEMES.filter(function (o) { return o[0] === t; })[0][1] + '（点击切换）';
    return '<nav class="sidebar" aria-label="导航">' +
      '<div class="sidebar__head">' + brand() + iconBtn('open-add', 'plus', '添加订阅') + '</div>' +
      '<button type="button" class="searchbtn" data-act="open-command">' + icon('search') + '<span class="searchbtn__text">搜索或跳转</span><span class="searchbtn__keys">' + keys([MOD, 'K']) + '</span></button>' +
      '<div class="sidebar__scroll"><ul class="navlist">' + view('unread', 'inbox', '未读', totalUnread()) + view('all', 'list', '全部', 0) + view('starred', 'star', '星标', db.starred) + '</ul>' +
      (db.feeds.length ? '<div class="navgroup"><h2 class="navgroup__label">订阅</h2><ul class="navlist">' + tree + '</ul></div>' : '') + '</div>' +
      '<div class="sidebar__foot">' +
      (problems ? '<a class="sidebar__problems" href="/settings/feeds?status=problems" data-act="goto" data-state="settings-feeds-errors">' + icon('alert') + '<span>' + problems + ' 个订阅异常</span></a>' : '') +
      '<div class="sidebar__row"><a class="navitem" href="/settings" data-act="goto" data-state="settings-feeds">' + icon('settings', 'navitem__icon') + '<span class="navitem__name">设置</span></a>' +
      iconBtn('cycle-theme', THEME_ICON[t], tLabel) + '</div></div></nav>';
  }

  function segmented(items, current, act, label) {
    return '<div class="seg" role="group" aria-label="' + label + '">' + items.map(function (o) {
      return '<button type="button" class="seg__item" data-act="' + act + '" data-view="' + o[0] + '" aria-pressed="' + (current === o[0]) + '">' + o[1] + '</button>';
    }).join('') + '</div>';
  }

  function listHeader() {
    var s = ui.scope;
    var title = scopeTitle(s);
    var count = scopeUnread(s);
    var html = '<header class="listbar"><div class="listbar__row">' +
      iconBtn('open-nav', 'menu', '打开导航', '', 'menu-btn') +
      '<div class="listbar__title"><h1 dir="auto">' + esc(title) + '</h1>' + (s.view !== 'starred' && count ? '<span class="listbar__count" title="' + num(count) + ' 篇未读"><span class="sr">，</span>' + num(count) + '<span class="sr"> 篇未读</span></span>' : '') + '</div>' +
      '<div class="listbar__tools">' + (s.view !== 'starred' ? segmented([['unread', '未读'], ['all', '全部']], s.view, 'set-view', '显示') : '') +
      iconBtn('reload', 'refresh', '刷新列表 (r)', '', ui.busy.reload ? 'is-busy' : '') +
      (s.view !== 'starred' ? iconBtn('mark-all', 'check-all', '全部标为已读 (Shift+A)', count ? '' : ' disabled') : '') + '</div></div>';
    if (s.feed != null) {
      var f = feedById(s.feed);
      var st = feedStatus(f);
      html += '<div class="feedstatus feedstatus--' + st.kind + '"><div class="feedstatus__line">' + statusHtml(f) + (f.enabled ? '<span class="feedstatus__next">下次 ' + esc(relative(f.next_fetch_at)) + '</span>' : '') + '</div>' +
        '<div class="feedstatus__actions">' +
        (f.enabled ? '<button type="button" class="btn btn--sm' + (ui.busy.feed ? ' is-busy' : '') + '" data-act="refresh-feed" data-id="' + f.id + '">' + icon('refresh') + (ui.busy.feed ? '刷新中' : '立即刷新') + '</button>'
          : '<button type="button" class="btn btn--sm btn--primary" data-act="resume-feed" data-id="' + f.id + '">恢复抓取</button>') +
        '<button type="button" class="btn btn--sm" data-act="goto" data-state="settings-feed-edit">编辑订阅</button></div></div>';
    }
    if (ui.confirm) {
      html += '<div class="confirmbar" role="alertdialog" aria-labelledby="confirm-text"><span id="confirm-text">将「' + esc(title) + '」中的 ' + num(count) + ' 篇未读文章标为已读？</span>' +
        '<div class="confirmbar__actions"><button type="button" class="btn btn--sm" data-act="mark-all-cancel">取消</button><button type="button" class="btn btn--sm btn--primary" data-act="mark-all-confirm">全部标为已读</button></div></div>';
    }
    return html + '</header>';
  }

  function entryRow(e) {
    var f = feedById(e.feed_id) || {};
    var sel = ui.entry === e.id || ui.selected === e.id;
    var name = e.title ? esc(e.title) : '（无标题）';
    return '<li class="entry' + (e.read ? ' is-read' : '') + (sel ? ' is-selected' : '') + '" id="entry-' + e.id + '">' +
      '<a class="entry__link" href="?entry=' + e.id + '" data-act="open-entry" data-id="' + e.id + '"' + (ui.entry === e.id ? ' aria-current="true"' : '') + '>' +
      '<span class="entry__dot" aria-hidden="true"></span>' +
      '<span class="entry__top"><span class="entry__feed" dir="auto">' + esc(f.title) + '</span>' +
      (e.starred ? icon('star', 'entry__star') + '<span class="sr">已加星标</span>' : '') +
      '<time class="entry__time" datetime="' + new Date(e.sort_at * 1000).toISOString() + '">' + esc(listTime(e.sort_at)) + '</time></span>' +
      '<span class="entry__title" dir="auto">' + (e.read ? '' : '<span class="sr">未读：</span>') + (e.title ? name : '<span class="entry__untitled">' + name + '</span>') + '</span>' +
      (e.summary_text ? '<span class="entry__summary" dir="auto">' + esc(e.summary_text) + '</span>' : '') +
      '</a><span class="entry__quick">' +
      iconBtn('quick-star', 'star', (e.starred ? '取消星标：' : '加星标：') + (e.title ? esc(e.title) : '无标题'), ' data-id="' + e.id + '" aria-pressed="' + e.starred + '"', e.starred ? 'is-on' : '') +
      iconBtn('quick-read', e.read ? 'unread' : 'check', (e.read ? '标为未读：' : '标为已读：') + (e.title ? esc(e.title) : '无标题'), ' data-id="' + e.id + '"') +
      '</span></li>';
  }

  function listBody() {
    if (ui.data === 'loading') {
      var sk = '';
      for (var i = 0; i < 7; i++) {
        sk += '<div class="skeleton-row"><span class="skeleton" style="width:' + (34 + (i % 3) * 8) + '%"></span><span class="skeleton skeleton--title" style="width:' + (86 - i * 5) + '%"></span><span class="skeleton" style="width:' + (92 - (i % 2) * 20) + '%"></span></div>';
      }
      return '<p class="sr" role="status">加载中…</p><div class="skeletons" aria-hidden="true">' + sk + '</div>';
    }
    if (ui.data === 'error') {
      return '<div class="listerror">' + notice('danger', '无法加载文章列表', '网络连接失败，请检查网络后重试。', 'alert') +
        '<button type="button" class="btn btn--sm" data-act="retry">' + icon('refresh') + '重试</button></div>';
    }
    if (ui.data === 'first-run') {
      return '<div class="empty">' + icon('rss', 'empty__icon') + '<h2 class="empty__title">还没有订阅</h2>' +
        '<p class="empty__body">添加 Feed 地址、网站首页或 GitHub 仓库，也可以从其他阅读器导入 OPML。</p>' +
        '<div class="empty__actions"><button type="button" class="btn btn--primary" data-act="open-add">' + icon('plus') + '添加订阅</button>' +
        '<button type="button" class="btn" data-act="goto" data-state="settings-opml">导入 OPML</button></div></div>';
    }
    var ids = ui.list;
    if (!ids.length) {
      var unreadView = ui.scope.view === 'unread';
      return '<div class="empty">' + icon(unreadView ? 'check-circle' : 'inbox', 'empty__icon') + '<h2 class="empty__title">' + (unreadView ? '没有未读文章' : '没有文章') + '</h2>' +
        (unreadView ? '<p class="empty__body">新文章抓取后会出现在这里。</p><div class="empty__actions"><button type="button" class="btn" data-act="set-view" data-view="all">查看全部文章</button></div>' : '') + '</div>';
    }
    var html = '<ol class="entries" aria-label="文章">', last = '';
    ids.forEach(function (id) {
      var e = entryById(id);
      var d = dayLabel(e.sort_at);
      if (d !== last) { html += '<li class="daygroup" aria-hidden="true">' + esc(d) + '</li>'; last = d; }
      html += entryRow(e);
    });
    html += '</ol><div class="listend">' + (ui.scope.feed == null ? act('more', '加载更多') : '<p>没有更早的文章</p>') + '</div>';
    return html;
  }

  // Nothing open: a quiet placeholder that teaches the two shortcuts that matter.
  function blankPane() {
    if (ui.data) return '<div class="blank" aria-hidden="true">' + icon('logo', 'blank__mark') + '</div>';
    return '<div class="blank">' + icon('logo', 'blank__mark') + '<p class="blank__title">选择一篇文章开始阅读</p>' +
      (db.settings.keyboard_shortcuts ? '<ul class="blank__keys"><li><span class="blank__k">' + keys(['j']) + '</span><span>打开下一篇</span></li><li><span class="blank__k">' + keys([MOD, 'K']) + '</span><span>搜索或跳转</span></li><li><span class="blank__k">' + keys(['?']) + '</span><span>全部快捷键</span></li></ul>' : '') + '</div>';
  }

  function articlePane() {
    var e = ui.entry && entryById(ui.entry);
    if (!e || ui.data) return blankPane();
    var f = feedById(e.feed_id) || {};
    var d = db.detail[e.id] || {};
    var idx = ui.list.indexOf(e.id);
    var prevE = idx > 0 ? entryById(ui.list[idx - 1]) : null;
    var nextE = idx >= 0 && idx < ui.list.length - 1 ? entryById(ui.list[idx + 1]) : null;
    var content = d.content_html ? d.content_html : e.summary_text ? '<p>' + esc(e.summary_text) + '</p>' : '<p class="muted">（没有正文）</p>';
    var readLabel = e.read ? '标为未读' : '标为已读';
    var starLabel = e.starred ? '已加星标' : '加星标';
    function foot(dir, label, n) {
      return '<button type="button" class="pager__link pager__link--' + dir + '" data-act="' + dir + '"' + (n ? '' : ' disabled') + '>' +
        '<span class="pager__label">' + icon(dir === 'next' ? 'arrow-down' : 'arrow-up') + label + '</span><span class="pager__title" dir="auto">' + (n ? esc(n.title || '（无标题）') : '没有了') + '</span></button>';
    }
    return '<header class="artbar">' +
      '<button type="button" class="act back-btn" data-act="close-entry">' + icon('chevron-left') + '返回列表</button>' +
      (ui.zen ? '<button type="button" class="act zen-exit" data-act="toggle-zen">' + icon('chevron-left') + '退出专注</button>' : '') +
      '<div class="artbar__nav">' + iconBtn('prev', 'chevron-up', '上一篇 (k)', prevE ? '' : ' disabled') + iconBtn('next', 'chevron-down', '下一篇 (j)', nextE ? '' : ' disabled') +
      '<span class="artbar__pos">' + (idx + 1) + ' / ' + ui.list.length + '</span></div>' +
      '<div class="artbar__acts">' +
      '<button type="button" class="act" data-act="toggle-read" title="切换已读 (m)">' + icon(e.read ? 'unread' : 'check') + '<span class="act__label">' + readLabel + '</span></button>' +
      '<button type="button" class="act' + (e.starred ? ' is-on' : '') + '" data-act="toggle-star" aria-pressed="' + e.starred + '" title="切换星标 (s)">' + icon('star') + '<span class="act__label">' + starLabel + '</span></button>' +
      (e.url ? '<a class="act" href="' + esc(e.url) + '" target="_blank" rel="noopener noreferrer" title="打开原文 (v)">' + icon('external') + '<span class="act__label">原文</span></a>' : '') +
      '<span class="artbar__sep" aria-hidden="true"></span>' +
      iconBtn('toggle-zen', 'focus', ui.zen ? '退出专注阅读 (f)' : '专注阅读 (f)', ' aria-pressed="' + !!ui.zen + '"', 'zen-btn') +
      '</div></header>' +
      '<div class="article">' +
      '<header class="article__head">' +
      '<a class="article__feed" href="/feed/' + f.id + '" data-act="go-feed" data-id="' + f.id + '">' + monogram(f.title) + '<span dir="auto">' + esc(f.title) + '</span></a>' +
      '<h1 class="article__title" dir="auto">' + (e.url ? '<a href="' + esc(e.url) + '" target="_blank" rel="noopener noreferrer">' : '') + (e.title ? esc(e.title) : '（无标题）') + (e.url ? '</a>' : '') + '</h1>' +
      '<p class="article__meta">' + (e.author ? '<span dir="auto">' + esc(e.author) + '</span>' : '') + '<time datetime="' + new Date((e.published_at || e.sort_at) * 1000).toISOString() + '">' + esc(dateTime(e.published_at || e.sort_at)) + '</time>' + (e.url ? '<span>' + esc(hostname(e.url)) + '</span>' : '') + '</p>' +
      '</header>' +
      '<div class="prose" dir="auto">' + content + '</div>' +
      (e.enclosures && e.enclosures.length ? '<section class="enclosures"><h2>附件</h2>' + e.enclosures.map(function (x) {
        return '<a class="enclosure" href="' + esc(x.url) + '" target="_blank" rel="noopener noreferrer">' + icon('paperclip') + '<span class="enclosure__name">' + esc(x.type || '附件') + '</span><span class="muted">' + esc(hostname(x.url)) + '</span>' + (x.length ? '<span class="muted">' + bytes(x.length) + '</span>' : '') + '</a>';
      }).join('') + '</section>' : '') +
      '<nav class="pager" aria-label="文章导航">' + foot('prev', '上一篇', prevE) + foot('next', '下一篇', nextE) + '</nav></div>' +
      '<nav class="mobile-actions" aria-label="文章操作">' +
      '<button type="button" class="mact" data-act="prev"' + (prevE ? '' : ' disabled') + '>' + icon('chevron-up') + '<span>上一篇</span></button>' +
      '<button type="button" class="mact" data-act="toggle-read">' + icon(e.read ? 'unread' : 'check') + '<span>' + readLabel + '</span></button>' +
      '<button type="button" class="mact' + (e.starred ? ' is-on' : '') + '" data-act="toggle-star" aria-pressed="' + e.starred + '">' + icon('star') + '<span>' + starLabel + '</span></button>' +
      (e.url ? '<a class="mact" href="' + esc(e.url) + '" target="_blank" rel="noopener noreferrer">' + icon('external') + '<span>原文</span></a>' : '<span></span>') +
      '<button type="button" class="mact" data-act="next"' + (nextE ? '' : ' disabled') + '>' + icon('chevron-down') + '<span>下一篇</span></button></nav>';
  }

  function reader() {
    return '<div class="reader' + (ui.entry && !ui.data ? ' has-entry' : '') + (ui.navOpen ? ' nav-open' : '') + (ui.zen && ui.entry ? ' is-zen' : '') + '">' +
      '<div class="pane pane--nav">' + sidebar() + '</div>' +
      '<button type="button" class="scrim" data-act="close-nav" aria-label="关闭导航" tabindex="-1"></button>' +
      '<section class="pane pane--list" aria-label="文章列表">' + listHeader() + listBody() + '</section>' +
      '<article class="pane pane--article" aria-label="文章">' + articlePane() + '</article></div>' + dialog();
  }

  /* ---------------- dialogs ---------------- */

  var GITHUB_RE = /^(?:https?:\/\/github\.com\/)?([A-Za-z0-9-]+)\/([A-Za-z0-9._-]+?)(?:\.git)?\/?$/;

  function folderSelect(id, selected) {
    return '<label class="field"><span class="field__label">文件夹</span><select class="select" id="' + id + '"><option value="">未分类</option>' +
      db.folders.map(function (f) { return '<option value="' + f.id + '"' + (f.id === selected ? ' selected' : '') + '>' + esc(f.name) + '</option>'; }).join('') + '</select></label>';
  }
  function networkSelect(id, mode, proxyId) {
    return '<label class="field"><span class="field__label">网络</span><select class="select" id="' + id + '" data-act-change="network">' +
      '<option value="inherit"' + (mode === 'inherit' ? ' selected' : '') + '>跟随默认设置（' + esc(db.proxies[0].name) + '）</option>' +
      '<option value="direct"' + (mode === 'direct' ? ' selected' : '') + '>直连</option>' +
      db.proxies.map(function (p) { return '<option value="p' + p.id + '"' + (mode === 'proxy' && proxyId === p.id ? ' selected' : '') + '>代理 ' + esc(p.name) + '</option>'; }).join('') + '</select></label>';
  }
  function sheet(id, title, body, foot, cls) {
    return '<div class="overlay" data-act="overlay"><div class="dialog' + (cls ? ' ' + cls : '') + '" role="dialog" aria-modal="true" aria-labelledby="' + id + '">' +
      '<div class="dialog__head"><h2 id="' + id + '">' + title + '</h2>' + closeBtn() + '</div>' +
      '<div class="dialog__body">' + body + '</div><div class="dialog__foot">' + foot + '</div></div></div>';
  }
  function primary(a, label, busyLabel, disabled) {
    return '<button type="button" class="btn btn--primary' + (ui.busy.add ? ' is-busy' : '') + '" data-act="' + a + '"' + (ui.busy.add || disabled ? ' disabled' : '') + '>' + (ui.busy.add ? busyLabel : label) + '</button>';
  }

  function addDialog() {
    var a = ui.add;
    var gh = GITHUB_RE.exec(a.value.trim());
    var body = '<label class="field"><span class="field__label">网址或 GitHub 仓库</span>' +
      '<input class="input" id="add-url" type="text" inputmode="url" autocomplete="off" spellcheck="false" value="' + esc(a.value) + '" data-act-input="add-url"' + (a.step === 'failed' ? ' aria-invalid="true" aria-describedby="add-err"' : '') + '>' +
      '<span class="field__hint">Feed 地址、网站首页，或 <code>owner/repo</code></span></label>';
    var foot;
    if (gh && a.step !== 'found') {
      body += '<p class="detected">' + icon('branch') + '<span>GitHub 仓库 <strong>' + esc(gh[1] + '/' + gh[2]) + '</strong></span></p>' +
        '<fieldset><legend class="legend">子源</legend><div class="checks-inline">' + pill('Releases', true) + pill('Commits', false) + pill('Tags', false) + '</div></fieldset>' +
        '<div class="grid2">' + folderSelect('add-folder') + networkSelect('add-net', 'inherit') + '</div>';
      foot = '<button type="button" class="btn" data-act="close-dialog">取消</button>' + primary('add-subscribe-github', '订阅', '订阅中…');
    } else if (a.step === 'found') {
      body += '<fieldset><legend class="legend">找到 ' + db.candidates.length + ' 个订阅源</legend><div class="choices">' + db.candidates.map(function (c) {
        return '<label class="choice"><input type="radio" name="candidate" value="' + esc(c.url) + '"' + (a.chosen === c.url ? ' checked' : '') + '><span class="choice__text"><span>' + esc(c.title || c.url) + '</span><small>' + esc(c.url) + '</small></span></label>';
      }).join('') + '</div></fieldset><div class="grid2">' + folderSelect('add-folder') + networkSelect('add-net', 'inherit') + '</div>';
      foot = '<button type="button" class="btn" data-act="add-back">返回</button>' + primary('add-subscribe', '订阅', '订阅中…');
    } else {
      if (a.step === 'failed') {
        body += '<div class="notice notice--danger" role="alert" id="add-err">' + icon('alert', 'notice__icon') + '<div class="notice__text"><span class="notice__title">无法订阅这个地址</span><span class="mono">HTTP 404 Not Found</span></div></div>';
      }
      body += '<details class="disclose"><summary>' + icon('chevron-right') + '网络</summary><div>' + networkSelect('add-net', 'inherit') + '</div></details>';
      foot = '<button type="button" class="btn" data-act="close-dialog">取消</button>' + primary('add-find', '查找订阅源', '查找中…', !a.value.trim());
    }
    return sheet('add-title', '添加订阅', body, foot);
  }
  // Checkbox drawn as a toggle chip (GitHub sub-feeds).
  function pill(label, checked) {
    return '<label class="pill"><input type="checkbox"' + (checked ? ' checked' : '') + '><span>' + icon('check') + label + '</span></label>';
  }

  var HELP = [
    ['阅读', [[['j', 'k'], '下一篇 / 上一篇并打开'], [['n', 'p'], '下一篇 / 上一篇（不打开）'], [['o', 'Enter'], '打开选中文章'], [['f'], '专注阅读'], [['v'], '在新标签页打开原文'], [['Esc'], '关闭文章 / 对话框']]],
    ['标记', [[['m'], '切换已读'], [['s'], '切换星标'], [['Shift', 'A'], '当前范围全部标为已读'], [['r'], '刷新列表']]],
    ['转到', [[[MOD, 'K'], '搜索或跳转'], [['g', 'u'], '转到 未读'], [['g', 'a'], '转到 全部'], [['g', 's'], '转到 星标'], [['?'], '显示快捷键']]]
  ];
  function helpDialog() {
    var body = '<div class="shortcuts-grid">' + HELP.map(function (g) {
      return '<div><h3 class="shortcuts__group">' + g[0] + '</h3><dl class="shortcuts">' + g[1].map(function (h) {
        return '<div class="shortcuts__row"><dt>' + esc(h[1]) + '</dt><dd>' + keys(h[0]) + '</dd></div>';
      }).join('') + '</dl></div>';
    }).join('') + '</div>';
    return sheet('help-title', '键盘快捷键', body, '<span class="field__hint">可在「设置」的「通用」中关闭快捷键。</span><button type="button" class="btn" data-act="close-dialog">关闭</button>', 'dialog--wide');
  }

  /* ---------------- command palette ---------------- */

  // Commands are what the reader can already do; feeds and folders are jump targets.
  // No article full-text search: the backend has no search API.
  function commands() {
    var t = currentTheme();
    var nextTheme = { system: 'light', light: 'dark', dark: 'system' }[t];
    var list = [
      { group: '操作', icon: 'plus', label: '添加订阅', run: function () { ACT['open-add'](); } },
      { group: '操作', icon: 'check-all', label: '全部标为已读', keys: ['Shift', 'A'], when: ui.screen === 'reader' && ui.scope.view !== 'starred', run: function () { ui.dialog = null; ACT['mark-all'](); } },
      { group: '操作', icon: 'refresh', label: '刷新列表', keys: ['r'], when: ui.screen === 'reader', run: function () { ui.dialog = null; ACT.reload(); } },
      { group: '操作', icon: 'focus', label: ui.zen ? '退出专注阅读' : '专注阅读', keys: ['f'], when: ui.screen === 'reader' && !!ui.entry, run: function () { ui.dialog = null; ACT['toggle-zen'](); } },
      { group: '操作', icon: THEME_ICON[nextTheme], label: '切换主题：' + THEMES.filter(function (o) { return o[0] === nextTheme; })[0][1], run: function () { ui.dialog = null; ACT['cycle-theme'](); } },
      { group: '操作', icon: 'keyboard', label: '键盘快捷键', keys: ['?'], run: function () { ui.dialog = 'help'; render(); } },
      { group: '转到', icon: 'inbox', label: '未读', keys: ['g', 'u'], run: function () { jump({ view: 'unread' }); } },
      { group: '转到', icon: 'list', label: '全部', keys: ['g', 'a'], run: function () { jump({ view: 'all' }); } },
      { group: '转到', icon: 'star', label: '星标', keys: ['g', 's'], run: function () { jump({ view: 'starred' }); } },
      { group: '转到', icon: 'settings', label: '设置', run: function () { goto('settings-feeds'); } }
    ];
    if (problemFeeds().length) list.push({ group: '转到', icon: 'alert', label: '异常订阅', run: function () { goto('settings-feeds-errors'); } });
    db.folders.forEach(function (fo) { list.push({ group: '文件夹', icon: 'folder', label: fo.name, meta: feedsIn(fo.id).length + ' 个订阅', run: function () { jump({ view: 'unread', folder: fo.id }); } }); });
    db.feeds.forEach(function (f) { list.push({ group: '订阅', mono: f.title, label: f.title, meta: db.unread[f.id] ? db.unread[f.id] + ' 篇未读' : '', run: function () { jump({ view: 'all', feed: f.id }); } }); });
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
        (c.mono ? monogram(c.mono) : icon(c.icon)) + '<span class="palette__text" dir="auto">' + esc(c.label) + '</span>' +
        (c.meta ? '<span class="palette__meta">' + esc(c.meta) + '</span>' : '') + (c.keys ? '<span class="palette__keys">' + keys(c.keys) + '</span>' : '') + '</div>';
    });
    if (last) html += '</div>';
    return '<div class="overlay overlay--palette" data-act="overlay"><div class="palette" role="dialog" aria-modal="true" aria-label="搜索或跳转">' +
      '<div class="palette__search">' + icon('search') + '<input id="cmd-input" class="palette__input" type="text" role="combobox" aria-expanded="true" aria-controls="cmd-list" aria-autocomplete="list"' +
      (items.length ? ' aria-activedescendant="cmd-opt-' + ui.cmd.active + '"' : '') + ' placeholder="搜索订阅、文件夹或命令" autocomplete="off" spellcheck="false" value="' + esc(ui.cmd.q) + '" data-act-input="cmd"><kbd>Esc</kbd></div>' +
      '<div class="palette__list" id="cmd-list" role="listbox" aria-label="结果">' + (html || '<p class="palette__empty">没有匹配的订阅或命令</p>') + '</div>' +
      '<div class="palette__foot"><span>' + keys(['↑', '↓']) + '选择</span><span>' + keys(['Enter']) + '执行</span><span>' + keys(['Esc']) + '关闭</span></div></div></div>';
  }

  function dialog() {
    if (ui.dialog === 'add') return addDialog();
    if (ui.dialog === 'help') return helpDialog();
    if (ui.dialog === 'command') return commandDialog();
    return '';
  }

  /* ---------------- settings ---------------- */

  var SECTIONS = [
    { group: '内容', items: [['feeds', '订阅', 'rss'], ['folders', '文件夹', 'folder'], ['github', 'GitHub', 'branch'], ['opml', 'OPML', 'upload']] },
    { group: '分享', items: [['collections', '公开集合', 'share']] },
    { group: '系统', items: [['proxies', '代理', 'globe'], ['general', '通用', 'settings'], ['account', '账户', 'user']] }
  ];

  function settings() {
    var nav = '<nav class="settings__nav" aria-label="设置分区">' +
      '<div class="settings__navhead"><a class="act settings__back" href="/unread" data-act="goto" data-state="reader">' + icon('chevron-left') + '返回阅读</a>' +
      iconBtn('open-command', 'search', '搜索或跳转 (' + MOD + '+K)') + '</div>' +
      SECTIONS.map(function (g) {
        return '<div class="navgroup"><h2 class="navgroup__label">' + g.group + '</h2><ul class="navlist">' + g.items.map(function (it) {
          return '<li><a class="navitem" href="/settings/' + it[0] + '" data-act="goto" data-state="settings-' + it[0] + '"' + (ui.section === it[0] ? ' aria-current="page"' : '') + '>' + icon(it[2], 'navitem__icon') + '<span class="navitem__name">' + it[1] + '</span></a></li>';
        }).join('') + '</ul></div>';
      }).join('') + '</nav>';
    var page = { feeds: pageFeeds, folders: pageFolders, github: pageGithub, collections: pageCollections, proxies: pageProxies, opml: pageOpml, general: pageGeneral, account: pageAccount }[ui.section]();
    return '<div class="settings">' + nav + '<main class="settings__main" id="main"><div class="settings__inner">' + page + '</div></main></div>' + dialog();
  }

  function pagehead(title, desc, actions) {
    return '<header class="pagehead"><div class="pagehead__text"><h1>' + title + '</h1>' + (desc ? '<p>' + desc + '</p>' : '') + '</div>' + (actions ? '<div class="pagehead__actions">' + actions + '</div>' : '') + '</header>';
  }
  function section(title, inner, extra) {
    return '<section class="section' + (extra || '') + '"><div class="section__head"><h2>' + title + '</h2></div>' + inner + '</section>';
  }
  function confirmable(key, askLabel, confirmLabel, confirmAct, attrs) {
    return ui.confirmKey === key
      ? '<button type="button" class="btn btn--sm btn--danger-solid" data-act="' + confirmAct + '"' + (attrs || '') + '>' + confirmLabel + '</button>' + act('ask', '取消', ' data-key=""')
      : act('ask', askLabel, ' data-key="' + key + '"', 'act--danger');
  }

  function pageFeeds() {
    var problems = problemFeeds();
    var q = (ui.query || '').toLowerCase();
    var list = (ui.filter === 'problems' ? problems : db.feeds).filter(function (f) { return !q || f.title.toLowerCase().indexOf(q) >= 0 || f.url.toLowerCase().indexOf(q) >= 0; });
    var groups = db.folders.map(function (fo) { return { name: fo.name, feeds: list.filter(function (f) { return f.folder_id === fo.id; }) }; })
      .concat([{ name: '未分类', feeds: list.filter(function (f) { return f.folder_id == null; }) }]).filter(function (g) { return g.feeds.length; });
    var rows = groups.map(function (g) {
      return '<li class="table__group"><span>' + esc(g.name) + '</span><span class="count">' + g.feeds.length + '</span></li>' + g.feeds.map(feedRow).join('');
    }).join('');
    return pagehead('订阅', db.feeds.length + ' 个订阅，' + num(totalUnread()) + ' 篇未读',
      '<button type="button" class="btn" data-act="refresh-all">全部刷新</button><button type="button" class="btn btn--primary" data-act="open-add">添加订阅</button>') +
      '<div class="filterbar"><label class="field"><span class="sr">筛选订阅</span><input class="input" type="search" placeholder="按标题或网址筛选" value="' + esc(ui.query || '') + '" data-act-input="feed-query"></label>' +
      '<div class="tabs" role="group" aria-label="状态"><button type="button" class="tabs__item" data-act="feed-filter" data-filter="all" aria-pressed="' + (ui.filter !== 'problems') + '">全部<span class="tabs__count">' + db.feeds.length + '</span></button>' +
      '<button type="button" class="tabs__item" data-act="feed-filter" data-filter="problems" aria-pressed="' + (ui.filter === 'problems') + '">异常<span class="tabs__count">' + problems.length + '</span></button></div></div>' +
      (rows ? '<ul class="table">' + rows + '</ul>' : '<div class="empty"><p class="empty__title">' + (ui.filter === 'problems' && !q ? '没有出错或已停用的订阅' : '没有匹配的订阅') + '</p></div>');
  }

  function feedRow(f) {
    var open = ui.editing === f.id;
    var interval = f.interval_override ? '每 ' + duration(f.interval_override) : '自适应间隔';
    var tags = (f.github ? tag('GitHub') : '') + (f.github && f.github.private ? tag('非公开', 'warn') : '');
    var html = '<li class="table__row' + (f.enabled ? '' : ' is-off') + (open ? ' is-open' : '') + '"><div class="table__main">' +
      '<div class="table__title"><a class="table__name" href="/feed/' + f.id + '" dir="auto">' + esc(f.title) + '</a>' + tags + '</div>' +
      '<div class="table__url">' + esc(f.url) + '</div>' +
      '<div class="table__sub">' + statusHtml(f) + '<span>' + interval + '</span>' + (f.enabled ? '<span>下次 ' + esc(relative(f.next_fetch_at)) + '</span>' : '') + '<span>' + esc(proxyLabel(f)) + '</span></div></div>' +
      '<div class="table__actions">' + (f.enabled
        ? act('refresh-row', ui.busy['f' + f.id] ? '刷新中' : '刷新', ' data-id="' + f.id + '" aria-label="刷新 ' + esc(f.title) + '"', ui.busy['f' + f.id] ? 'is-busy' : '')
        : act('resume-feed', '恢复抓取', ' data-id="' + f.id + '"', 'act--strong')) +
      act('edit-feed', open ? '收起' : '编辑', ' data-id="' + f.id + '" aria-expanded="' + open + '"') + '</div>';
    if (open) {
      var st = feedStatus(f);
      html += '<form class="table__edit" data-act-submit="save-feed">' +
        (st.kind === 'error' || st.kind === 'paused' ? notice(st.kind === 'error' ? 'danger' : 'warn', esc(st.text), '上次成功 ' + esc(relative(f.last_success_at)) + '，上次尝试 ' + esc(relative(f.last_fetched_at))) : '') +
        '<div class="formrow"><label class="field"><span class="field__label">标题</span><input class="input" value="' + esc(f.user_title || '') + '" placeholder="' + esc(f.source_title) + '" maxlength="300"></label>' + folderSelect('ef-folder', f.folder_id) + '</div>' +
        '<div class="formrow">' + networkSelect('ef-net', f.proxy_mode, f.proxy_id) +
        '<label class="field"><span class="field__label">抓取间隔（分钟，0 = 自适应）</span><input class="input" type="number" min="0" max="1440" value="' + (f.interval_override ? f.interval_override / 60 : 0) + '"></label></div>' +
        check('启用抓取', f.enabled, { hint: f.enabled ? '' : '恢复启用会清除自动暂停并立即抓取' }) +
        '<div class="formactions"><button class="btn btn--primary">保存</button><button type="button" class="btn" data-act="edit-feed" data-id="' + f.id + '">取消</button><span class="spacer"></span>' +
        (ui.confirmKey === 'unsub' + f.id ? '<button type="button" class="btn btn--danger-solid" data-act="unsubscribe" data-id="' + f.id + '">确认退订「' + esc(f.title) + '」</button>' : '<button type="button" class="btn btn--danger" data-act="ask" data-key="unsub' + f.id + '">退订</button>') +
        '</div></form>';
    }
    return html + '</li>';
  }

  function pageFolders() {
    return pagehead('文件夹', null, null) +
      '<form class="filterbar" data-act-submit="create-folder"><label class="field"><span class="sr">新文件夹名称</span><input class="input" placeholder="新文件夹名称" maxlength="100" required></label><button class="btn btn--primary">创建</button></form>' +
      '<ul class="table">' + db.folders.map(function (f, i) {
        return '<li class="table__row"><div class="table__main"><div class="table__title"><a class="table__name" href="/folder/' + f.id + '">' + esc(f.name) + '</a></div><div class="table__sub"><span>' + feedsIn(f.id).length + ' 个订阅</span></div></div>' +
          '<div class="table__actions">' + act('move-folder', '上移', ' aria-label="上移 ' + esc(f.name) + '" data-i="' + i + '" data-d="-1"' + (i === 0 ? ' disabled' : '')) +
          act('move-folder', '下移', ' aria-label="下移 ' + esc(f.name) + '" data-i="' + i + '" data-d="1"' + (i === db.folders.length - 1 ? ' disabled' : '')) +
          act('noop', '重命名') + confirmable('fold' + f.id, '删除', '确认删除', 'delete-folder', ' data-id="' + f.id + '"') +
          '</div></li>';
      }).join('') + '</ul><p class="field__hint">删除文件夹不会删除其中的订阅，它们会变为未分类。</p>';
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
    return pagehead('GitHub', null, '<button type="button" class="btn btn--primary" data-act="open-add-github">订阅仓库</button>') +
      '<section class="section"><div class="section__head"><h2>Token</h2>' + (t.configured ? tag('有效', 'ok') : '') + '</div>' +
      (t.configured ? '<dl class="dl"><dt>Token</dt><dd><code>****' + esc(t.last4) + '</code></dd><dt>账号</dt><dd>' + esc(t.login) + '</dd><dt>API 额度</dt><dd>' + t.rate.remaining + ' / ' + t.rate.limit + '，' + esc(relative(t.rate.reset_at)) + '重置</dd></dl>' : '<p class="section__desc">未配置。没有 Token 时仅使用 Atom（最近约 10 条）。</p>') +
      '<form class="filterbar" data-act-submit="save-token"><label class="field"><span class="sr">GitHub Token</span><input class="input input--mono" type="password" autocomplete="off" placeholder="' + (t.configured ? '粘贴新 Token 以替换' : 'github_pat_…') + '" required></label>' +
      '<button class="btn btn--primary">校验并保存</button>' + (t.configured ? (ui.confirmKey === 'token' ? '<button type="button" class="btn btn--danger-solid" data-act="delete-token">确认删除</button>' : '<button type="button" class="btn btn--danger" data-act="ask" data-key="token">删除</button>') : '') + '</form>' +
      '<p class="field__hint">建议使用 fine-grained personal access token：Repository access 选「Public repositories (read-only)」，不授予任何权限，有效期 90–180 天。Token 加密存储，只发送给 api.github.com。</p></section>' +
      section('已订阅仓库', '<ul class="table">' + Object.keys(repos).map(function (k) {
        var r = repos[k];
        return '<li class="table__row"><div class="table__main"><div class="table__title"><span class="table__name">' + esc(r.name) + '</span></div>' +
          '<div class="repo__kinds">' + r.feeds.map(function (f) { return '<a class="act" href="/feed/' + f.id + '">' + kinds[f.github.kind] + (f.github.branch ? '（' + esc(f.github.branch) + '）' : '') + '</a>'; }).join('') + '</div>' +
          (r.private ? '<span class="status status--warn">仓库已不再公开，已从公开集合移除</span>' : '') + '</div></li>';
      }).join('') + '</ul><p class="field__hint">编辑或退订请到「订阅」分区。</p>');
  }

  function collectionLinks(c) {
    var base = 'https://rss.example.org/p/' + c.slug;
    var rows = [['网页', base], ['RSS', base + '/feed.xml'], ['Atom', base + '/feed.atom'], ['JSON Feed', base + '/feed.json'], ['OPML', c.publish_opml ? base + '/subscriptions.opml' : null]];
    return '<div class="links">' + rows.map(function (r) {
      var on = c.enabled && r[1];
      return '<div class="links__row' + (on ? '' : ' is-off') + '"><span class="links__label">' + r[0] + '</span><span class="links__url">' + (r[1] ? esc(r[1]) : '未公开') + '</span>' +
        '<span class="links__acts">' + (on ? act('copy', '复制', ' data-text="' + esc(r[1]) + '" aria-label="复制 ' + r[0] + ' 地址"') +
          '<a class="act" href="' + esc(r[1]) + '" target="_blank" rel="noopener noreferrer" aria-label="打开 ' + r[0] + '">打开</a>' : '') + '</span></div>';
    }).join('') + '</div>';
  }

  function pubTag(c) { return c.enabled ? tag('已发布', 'ok') : tag('未发布'); }

  function pageCollections() {
    if (ui.editing) return collectionEditor(db.collections.find(function (c) { return c.id === ui.editing; }));
    var show = { title: '仅标题', summary: '摘要', full: '全文' };
    return pagehead('公开集合', '把选定订阅的文章以只读网页和 RSS / Atom / JSON Feed 发布在 <code>/p/地址</code> 下，不需要登录。', '<button type="button" class="btn btn--primary" data-act="new-collection">新建集合</button>') +
      '<ul class="table">' + db.collections.map(function (c) {
        return '<li class="table__row"><div class="table__main"><div class="table__title"><span class="table__name">' + esc(c.title) + '</span>' + pubTag(c) + '</div>' +
          '<div class="table__url">/p/' + esc(c.slug) + '</div>' +
          '<div class="table__sub"><span>' + c.feed_ids.length + ' 个订阅</span><span>' + c.folder_ids.length + ' 个文件夹</span><span>显示' + show[c.show_content] + '</span><span>' + c.max_items + ' 条</span></div></div>' +
          '<div class="table__actions">' + (c.enabled ? act('copy', '复制地址', ' data-text="https://rss.example.org/p/' + esc(c.slug) + '" aria-label="复制 ' + esc(c.title) + ' 的地址"') : '') +
          act('edit-collection', '编辑', ' data-id="' + c.id + '"') + '</div></li>';
      }).join('') + '</ul>' +
      '<p class="field__hint">不会公开阅读状态、星标、错误信息或代理配置；默认地址是随机生成的，可随时更换使旧链接失效。</p>';
  }

  function collectionEditor(c) {
    var member = function (f, viaFolder) {
      var priv = f.github && f.github.private;
      var checked = viaFolder || c.feed_ids.indexOf(f.id) >= 0;
      return '<label class="member member--child' + (priv || viaFolder ? ' is-disabled' : '') + '"><input type="checkbox"' + (checked && !priv ? ' checked' : '') + (priv || viaFolder ? ' disabled' : '') + ' data-act-change="dirty">' +
        '<span class="member__name" dir="auto">' + esc(f.title) + '</span>' +
        (viaFolder && !priv ? '<small>随文件夹</small>' : '') + (priv ? '<small>（仓库非公开）</small>' : '') + (!f.enabled ? '<small>（已停用，不会输出）</small>' : '') + '</label>';
    };
    var members = db.folders.map(function (fo) {
      var on = c.folder_ids.indexOf(fo.id) >= 0;
      return '<label class="member member--folder"><input type="checkbox"' + (on ? ' checked' : '') + ' data-act-change="folder-member" data-id="' + fo.id + '"><span class="member__name">' + esc(fo.name) + '</span><small>' + feedsIn(fo.id).length + '</small></label>' +
        feedsIn(fo.id).map(function (f) { return member(f, on); }).join('');
    }).join('') + '<div class="member member--folder member--heading"><span class="member__name">未分类</span></div>' + unfiled().map(function (f) { return member(f, false); }).join('');
    var rotating = ui.confirmKey === 'rotate';
    return '<a class="act crumb" href="/settings/collections" data-act="close-collection">' + icon('chevron-left', 'icon--sm') + '公开集合</a>' +
      pagehead(esc(c.title) + ' ' + pubTag(c), null, null) +
      section('发布', check('发布', c.enabled, { hint: '关闭时公开地址返回 404', attrs: ' data-act-change="toggle-enabled"' }) +
        '<div class="field"><label class="field__label" for="slug">地址</label><div class="filterbar"><div class="input-group" style="flex:1;min-width:14rem"><span class="input-group__prefix">/p/</span><input class="input input--mono" id="slug" value="' + esc(c.slug) + '" maxlength="64" data-act-change="dirty"></div>' +
        (rotating ? '<button type="button" class="btn btn--danger-solid" data-act="rotate">确认更换</button><button type="button" class="btn" data-act="ask" data-key="">取消</button>' : '<button type="button" class="btn" data-act="ask" data-key="rotate">更换随机地址</button>') + '</div>' +
        '<span class="field__hint">' + (rotating ? '更换后旧链接立即失效。' : '3–64 个小写字母、数字或连字符。') + '</span></div>' +
        collectionLinks(c)) +
      section('基本信息', '<label class="field"><span class="field__label">标题</span><input class="input" value="' + esc(c.title) + '" maxlength="200" data-act-change="dirty"></label>' +
        '<label class="field"><span class="field__label">简介</span><textarea class="textarea" maxlength="1000" rows="2" data-act-change="dirty">' + esc(c.description || '') + '</textarea></label>') +
      section('输出内容', '<div class="formrow"><div class="field"><span class="field__label" id="show-l">显示内容</span><div class="tabs" role="radiogroup" aria-labelledby="show-l">' +
        [['title', '仅标题'], ['summary', '摘要'], ['full', '全文']].map(function (o) { return '<button type="button" class="tabs__item" role="radio" aria-checked="' + (c.show_content === o[0]) + '" data-act="show-content" data-v="' + o[0] + '">' + o[1] + '</button>'; }).join('') +
        '</div></div><label class="field"><span class="field__label">输出条数</span><input class="input" type="number" min="1" max="500" value="' + c.max_items + '" data-act-change="dirty"></label></div>' +
        check('隐藏来源网站与订阅地址', c.hide_source_urls, { attrs: ' data-act-change="dirty"' }) +
        check('禁止搜索引擎索引', c.noindex, { attrs: ' data-act-change="dirty"' }) +
        check('公开 OPML', c.publish_opml, { hint: '会暴露成员订阅地址', attrs: ' data-act-change="dirty"' })) +
      '<section class="section"><div class="section__head"><h2>成员</h2><span class="tag">' + c.feed_ids.length + ' 个订阅，' + c.folder_ids.length + ' 个文件夹</span></div>' +
      '<p class="section__desc">选中文件夹会包含其中现有及以后加入的订阅。</p><div class="members">' + members + '</div></section>' +
      section('删除集合', '<p class="section__desc">公开地址立即返回 404，订阅和文章不受影响。</p><div class="formactions">' +
        (ui.confirmKey === 'delcol' ? '<button type="button" class="btn btn--danger-solid" data-act="delete-collection">确认删除「' + esc(c.title) + '」</button><button type="button" class="btn" data-act="ask" data-key="">取消</button>' : '<button type="button" class="btn btn--danger" data-act="ask" data-key="delcol">删除集合</button>') + '</div>', ' section--danger') +
      '<div class="savebar"><span class="savebar__text">' + (ui.dirty ? '有未保存的修改' : '') + '</span><button type="button" class="btn" data-act="close-collection">取消</button><button type="button" class="btn btn--primary" data-act="save-collection"' + (ui.dirty ? '' : ' disabled') + '>保存</button></div>';
  }

  function pageProxies() {
    return pagehead('代理', null, '<button type="button" class="btn btn--primary" data-act="add-proxy">添加代理</button>') +
      (ui.proxyForm ? proxyForm() : '') +
      '<ul class="table">' + db.proxies.map(function (p) {
        var t = ui.tests && ui.tests[p.id];
        var result = t === 'running' ? '<span class="status"><span class="spinner"></span>测试中…</span>'
          : t ? (t.ok ? '<span class="status status--ok">连接正常（HTTP ' + t.status + '，' + t.elapsed_ms + ' ms）</span>' : '<span class="status status--danger">' + esc(t.error) + '</span>') : '';
        return '<li class="table__row"><div class="table__main"><div class="table__title"><span class="table__name">' + esc(p.name) + '</span>' + (p.is_default ? tag('默认') : '') + '</div>' +
          '<div class="table__url">' + esc(p.scheme + '://' + (p.username ? p.username + '@' : '') + p.host + ':' + p.port) + '</div>' +
          '<div class="table__sub">' + (p.has_password ? '<span>已设置密码</span>' : '') + '<span>' + p.feeds_using + ' 个订阅使用</span>' + result + '</div></div>' +
          '<div class="table__actions">' + act('test-proxy', '测试', ' data-id="' + p.id + '"' + (t === 'running' ? ' disabled' : '')) + act('noop', '编辑') +
          confirmable('proxy' + p.id, '删除', '确认删除', 'delete-proxy', ' data-id="' + p.id + '"') + '</div>' +
          (ui.proxyError === p.id ? notice('danger', '无法删除：代理正在使用', p.feeds_using + ' 个订阅使用它' + (p.is_default ? '，且它是默认代理' : '') + '。请先在订阅或「通用」中改用其他网络设置。', 'alert') : '') +
          '</li>';
      }).join('') + '</ul><p class="field__hint">代理不可用时，使用它的订阅会抓取失败，不会改用直连。默认代理在「通用」中设置。</p>';
  }

  function proxyForm() {
    return '<form class="section" data-act-submit="save-proxy"><div class="section__head"><h2>添加代理</h2></div>' +
      '<label class="field"><span class="field__label">名称</span><input class="input" maxlength="100" required></label>' +
      '<div class="formrow"><label class="field"><span class="field__label">协议</span><select class="select"><option>socks5h（代理端解析 DNS，推荐）</option><option>socks5</option><option>http</option><option>https</option></select></label>' +
      '<label class="field"><span class="field__label">主机</span><input class="input" required placeholder="warpsocks"></label><label class="field"><span class="field__label">端口</span><input class="input" type="number" min="1" max="65535" value="1080" required></label></div>' +
      '<div class="formrow"><label class="field"><span class="field__label">用户名</span><input class="input" autocomplete="off"></label><label class="field"><span class="field__label">密码</span><input class="input" type="password" autocomplete="new-password"></label></div>' +
      '<div class="formactions"><button class="btn btn--primary">保存</button><button type="button" class="btn" data-act="add-proxy">取消</button></div></form>';
  }

  function pageOpml() {
    var r = ui.importResult;
    return pagehead('OPML', null, null) +
      section('导入', '<label class="dropzone"><strong>选择 OPML 文件</strong><small>UTF-8，最大 2 MiB</small><input class="sr" type="file" accept=".opml,.xml" data-act-change="import"></label>' +
        '<p class="field__hint">已存在的订阅会被跳过；导入的订阅会在后台陆续抓取。文件夹按 OPML 中最近的分类创建。</p>' +
        (ui.busy.import ? '<p class="status"><span class="spinner"></span>导入中…</p>' : '') +
        (r ? notice('ok', '新增 12 个，已存在 3 个，失败 1 个。', '<span class="mono">https://old-blog.example/rss — HTTP 410 Gone</span>', 'status') : '')) +
      section('导出', '<p class="section__desc">导出所有订阅及文件夹结构。</p><div class="formactions"><a class="btn" href="/api/v1/opml/export" data-act="noop">下载 OPML</a></div>');
  }

  function pageGeneral() {
    var s = db.settings, st = db.status;
    var t = currentTheme();
    var warnings = { kek_in_data_dir: '加密主密钥与数据库存放在同一目录，建议通过 NANORSS_KEK 或单独挂载的文件提供。', no_https: '未检测到 HTTPS，登录 Cookie 无法使用 Secure 标志。' };
    return pagehead('通用', null, null) +
      section('外观', '<div class="field"><span class="field__label" id="theme-l">主题</span><div class="tabs" role="radiogroup" aria-labelledby="theme-l">' +
        THEMES.map(function (o) {
          return '<button type="button" class="tabs__item" role="radio" aria-checked="' + (t === o[0]) + '" data-act="set-theme" data-v="' + o[0] + '">' + o[1] + '</button>';
        }).join('') + '</div></div>') +
      '<form class="section" data-act-submit="save-settings"><div class="section__head"><h2>阅读</h2></div>' +
      check('打开文章时标为已读', s.mark_read_on_open) + check('启用键盘快捷键', s.keyboard_shortcuts, { hint: '按 <kbd>?</kbd> 查看' }) +
      '<div class="formrow"><label class="field"><span class="field__label">每页文章数</span><input class="input" type="number" min="10" max="100" value="' + s.page_size + '"></label></div>' +
      '<div class="section__head" style="margin-top:var(--s4)"><h2>抓取</h2></div><div class="formrow">' +
      '<label class="field"><span class="field__label">默认抓取间隔（分钟）</span><input class="input" type="number" min="5" max="1440" value="' + s.default_interval / 60 + '"><span class="field__hint">实际间隔会按订阅更新频率自适应</span></label>' +
      '<label class="field"><span class="field__label">默认代理</span><select class="select"><option>直连</option>' + db.proxies.map(function (p) { return '<option' + (p.id === s.default_proxy_id ? ' selected' : '') + '>' + esc(p.name) + '</option>'; }).join('') + '</select></label></div>' +
      '<div class="section__head" style="margin-top:var(--s4)"><h2>数据保留</h2></div><div class="formrow">' +
      '<label class="field"><span class="field__label">已读文章保留天数</span><input class="input" type="number" min="1" max="3650" value="' + s.retain_read_days + '"></label>' +
      '<label class="field"><span class="field__label">未读文章保留天数</span><input class="input" type="number" min="1" max="3650" value="' + s.retain_unread_days + '"></label></div>' +
      '<p class="field__hint">星标文章永不清理。</p><div class="formactions"><button class="btn btn--primary">保存</button></div></form>' +
      section('系统', st.warnings.map(function (w) { return notice('warn', null, esc(warnings[w])); }).join('') +
        '<dl class="dl"><dt>版本</dt><dd>' + esc(st.version) + '</dd><dt>启动于</dt><dd>' + esc(dateTime(st.started_at)) + '</dd><dt>数据库</dt><dd>' + bytes(st.db_size_bytes) + '</dd><dt>正在抓取</dt><dd>' + st.fetching + '</dd></dl>' +
        '<div class="formactions"><button type="button" class="btn' + (ui.busy.backup ? ' is-busy' : '') + '" data-act="backup"' + (ui.busy.backup ? ' disabled' : '') + '>' + (ui.busy.backup ? '备份中…' : '立即备份数据库') + '</button></div>' +
        '<p class="field__hint">备份写入数据目录下的 <code>backups/</code>。</p>');
  }

  function pageAccount() {
    return pagehead('账户', null, null) +
      '<form class="section" data-act-submit="change-password"><div class="section__head"><h2>修改密码</h2></div>' +
      '<input type="text" autocomplete="username" value="' + esc(db.username) + '" hidden readonly>' +
      '<label class="field"><span class="field__label">当前密码</span><input class="input" type="password" autocomplete="current-password" required></label>' +
      '<div class="formrow"><label class="field"><span class="field__label">新密码</span><input class="input" type="password" autocomplete="new-password" minlength="12" required><span class="field__hint">至少 12 个字符，不能与用户名相同。</span></label>' +
      '<label class="field"><span class="field__label">确认新密码</span><input class="input" type="password" autocomplete="new-password" required></label></div>' +
      '<div class="formactions"><button class="btn btn--primary">修改密码</button></div></form>' +
      section('会话', '<p>当前登录：<strong>' + esc(db.username) + '</strong></p><div class="formactions"><button type="button" class="btn" data-act="goto" data-state="login">退出登录</button></div>');
  }

  /* ---------------- auth ---------------- */

  function authHead(href, title, desc) {
    return '<div class="auth__head"><a class="auth__mark" href="' + href + '" aria-label="NanoRSS">' + icon('logo') + '</a><h1>' + title + '</h1>' + (desc ? '<p>' + desc + '</p>' : '') + '</div>';
  }

  function login() {
    var limited = ui.limited;
    return '<main class="auth"><form class="auth__card" data-act-submit="login">' + authHead('/login', '登录') +
      '<label class="field"><span class="field__label">用户名</span><input class="input" autocomplete="username" value="' + (limited ? 'reader' : '') + '" required></label>' +
      '<label class="field"><span class="field__label">密码</span><input class="input" type="password" autocomplete="current-password" required' + (limited ? ' aria-describedby="login-err"' : '') + '></label>' +
      (limited ? '<div class="notice notice--danger" role="alert" id="login-err"><span>尝试次数过多，请 60 秒后再试</span></div>' : '') +
      '<button class="btn btn--primary btn--block' + (ui.busy.login ? ' is-busy' : '') + '"' + (limited ? ' disabled' : '') + '>' + (ui.busy.login ? '登录中…' : '登录') + '</button></form></main>';
  }

  function setup() {
    return '<main class="auth"><form class="auth__card" data-act-submit="setup">' + authHead('/setup', '初始化 NanoRSS', '一次性设置令牌已打印在服务启动日志中（<code>setup_token</code>）。') +
      '<label class="field"><span class="field__label">设置令牌</span><input class="input input--mono" autocomplete="off" spellcheck="false" required></label>' +
      '<label class="field"><span class="field__label">用户名</span><input class="input" autocomplete="username" maxlength="64" required></label>' +
      '<label class="field"><span class="field__label">密码</span><input class="input" type="password" autocomplete="new-password" minlength="12" required><span class="field__hint">至少 12 个字符，避免常见密码</span></label>' +
      '<label class="field"><span class="field__label">确认密码</span><input class="input" type="password" autocomplete="new-password" required></label>' +
      '<button class="btn btn--primary btn--block">创建账户</button></form></main>';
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

  function render() {
    var sec = currentSection();
    if (!sec) return;
    if (ui.dialog && !openDialog) opener = selectorFor(doc.activeElement);
    var html = ui.screen === 'settings' ? settings() : ui.screen === 'login' ? login() : ui.screen === 'setup' ? setup() : reader();
    sec.innerHTML = html;
    var target = ui.focus ? sec.querySelector(ui.focus) : null;
    if (!target && ui.dialog && !openDialog) target = sec.querySelector('[role="dialog"] input, [role="dialog"] button');
    if (!target && !ui.dialog && openDialog) target = (opener && sec.querySelector(opener)) || sec.querySelector('.entry.is-selected .entry__link, .entry__link');
    if (target) target.focus();
    if (!ui.dialog) opener = null;
    openDialog = ui.dialog || null;
    ui.focus = null;
  }

  function announce(text) {
    var a = doc.getElementById('announcer');
    a.textContent = '';
    win.setTimeout(function () { a.textContent = text; }, 30);
  }

  function toast(text, action) {
    var box = doc.getElementById('toasts');
    var t = doc.createElement('div');
    t.className = 'toast';
    t.setAttribute('role', 'status');
    t.innerHTML = '<span class="toast__text">' + esc(text) + '</span>' + (action ? '<button type="button" class="act" data-act="' + action.act + '" data-id="' + (action.id || '') + '">' + esc(action.label) + '</button>' : '');
    box.appendChild(t);
    win.setTimeout(function () { t.remove(); }, 5000);
  }

  function goto(state) {
    win.pfuiParams.apply({ state: state }, { updateUrl: true });
  }

  function later(key, ms, fn) {
    ui.busy[key] = true;
    render();
    win.setTimeout(function () { ui.busy[key] = false; fn(); render(); }, ms);
  }

  function setScope(scope) {
    ui.scope = scope;
    ui.entry = null;
    ui.selected = null;
    ui.confirm = false;
    ui.navOpen = false;
    ui.list = listIds();
    render();
  }

  function openEntry(id) {
    ui.entry = id;
    ui.selected = id;
    markOpened(id);
    render();
    var row = doc.getElementById('entry-' + id);
    if (row) row.scrollIntoView({ block: 'nearest' });
    var art = doc.querySelector('[data-state-view]:not([hidden]) .pane--article');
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
    'quick-star': function (el) { var e = entryById(+el.dataset.id); e.starred = !e.starred; db.starred += e.starred ? 1 : -1; ui.focus = '[data-act="quick-star"][data-id="' + e.id + '"]'; render(); announce(e.starred ? '已加星标' : '已取消星标'); },
    'quick-read': function (el) { var e = entryById(+el.dataset.id); setRead(e, !e.read); ui.focus = '[data-act="quick-read"][data-id="' + e.id + '"]'; render(); announce(e.read ? '已标为已读' : '已标为未读'); },
    'toggle-zen': function () { if (!ui.entry) return; ui.zen = !ui.zen; ui.focus = '.zen-btn'; render(); announce(ui.zen ? '已进入专注阅读' : '已退出专注阅读'); },
    'open-command': function () { ui.dialog = 'command'; ui.cmd = { q: '', active: 0 }; ui.focus = '#cmd-input'; render(); },
    'cmd-run': function (el) { runCommand(+el.dataset.i); },
    'close-entry': function () { ui.entry = null; ui.zen = false; render(); },
    'prev': function () { step(-1); },
    'next': function () { step(1); },
    'toggle-read': function () { var e = entryById(ui.entry); setRead(e, !e.read); render(); announce(e.read ? '已标为已读' : '已标为未读'); },
    'toggle-star': function () { var e = entryById(ui.entry); e.starred = !e.starred; db.starred += e.starred ? 1 : -1; render(); announce(e.starred ? '已加星标' : '已取消星标'); },
    'mark-all': function () { ui.confirm = true; ui.focus = '.confirmbar .btn--primary'; render(); },
    'mark-all-cancel': function () { ui.confirm = false; render(); },
    'mark-all-confirm': function () {
      var n = scopeUnread(ui.scope);
      db.entries.forEach(function (e) { if (inScope(e, ui.scope)) e.read = true; });
      Object.keys(db.unread).forEach(function (k) { var f = feedById(+k); if (ui.scope.feed == null && ui.scope.folder == null || ui.scope.feed === +k || f && f.folder_id === ui.scope.folder) db.unread[k] = 0; });
      ui.confirm = false; ui.entry = null; ui.list = listIds(); render();
      toast('已将 ' + num(n) + ' 篇标为已读');
    },
    'reload': function () { later('reload', 700, function () {}); },
    'retry': function () { ui.data = null; ui.list = []; ui.data = 'loading'; render(); win.setTimeout(function () { ui.data = null; ui.list = listIds(); render(); }, 900); },
    'more': function (el) { el.outerHTML = '<p>没有更早的文章</p>'; },
    'refresh-feed': function () { later('feed', 1200, function () { toast('没有新文章'); }); },
    'resume-feed': function (el) { var f = feedById(+el.dataset.id); f.enabled = true; f.paused_reason = null; f.error_count = 0; render(); later('feed', 1200, function () { f.last_success_at = NOW; toast('已恢复抓取，新增 2 篇'); }); },
    'cycle-theme': function () { var t = win.pfuiParams.get().theme; var n = { system: 'light', light: 'dark', dark: 'system' }[t] || 'light'; win.pfuiParams.apply({ theme: n }, { updateUrl: true }); },
    'set-theme': function (el) { win.pfuiParams.apply({ theme: el.dataset.v }, { updateUrl: true }); },
    'goto': function (el) { goto(el.dataset.state); },
    'open-add': function () { ui.dialog = 'add'; ui.add = { step: 'input', value: '' }; ui.focus = '#add-url'; render(); },
    'open-add-github': function () { ui.dialog = 'add'; ui.add = { step: 'input', value: '' }; ui.focus = '#add-url'; render(); },
    'close-dialog': function () { ui.dialog = null; render(); },
    'overlay': function (el, ev) { if (ev.target === el) { ui.dialog = null; render(); } },
    'add-find': function () {
      var v = ui.add.value.trim();
      later('add', 900, function () { ui.add = /gone/.test(v) ? { step: 'failed', value: v } : { step: 'found', value: v, chosen: db.candidates[0].url }; });
    },
    'add-back': function () { ui.add.step = 'input'; render(); },
    'add-subscribe': function () { later('add', 1100, function () { ui.dialog = null; toast('已订阅 ' + db.candidates[0].title, { act: 'noop', label: '查看' }); }); },
    'add-subscribe-github': function () { later('add', 1100, function () { ui.dialog = null; toast('已订阅 ' + ui.add.value.trim() + ' 的 Releases', { act: 'noop', label: '查看' }); }); },
    'feed-filter': function (el) { ui.filter = el.dataset.filter; ui.editing = null; render(); },
    'edit-feed': function (el) { var id = +el.dataset.id; ui.editing = ui.editing === id ? null : id; ui.confirmKey = null; render(); },
    'refresh-row': function (el) { var id = el.dataset.id; later('f' + id, 1000, function () { toast('已更新，新增 1 篇'); }); },
    'refresh-all': function () { toast('已将全部订阅加入抓取队列'); },
    'ask': function (el) { ui.confirmKey = el.dataset.key || null; render(); },
    'unsubscribe': function (el) { var id = +el.dataset.id; var f = feedById(id); db.feeds = db.feeds.filter(function (x) { return x.id !== id; }); ui.editing = null; ui.confirmKey = null; render(); toast('已退订 ' + f.title); },
    'move-folder': function (el) { var i = +el.dataset.i, d = +el.dataset.d; var a = db.folders; var t = a[i]; a[i] = a[i + d]; a[i + d] = t; render(); },
    'delete-folder': function (el) { var id = +el.dataset.id; db.folders = db.folders.filter(function (f) { return f.id !== id; }); db.feeds.forEach(function (f) { if (f.folder_id === id) f.folder_id = null; }); ui.confirmKey = null; render(); },
    'delete-token': function () { db.githubToken = { configured: false }; ui.confirmKey = null; render(); },
    'edit-collection': function (el) { ui.editing = +el.dataset.id; ui.dirty = false; render(); },
    'close-collection': function (el, ev) { if (ev) ev.preventDefault(); ui.editing = null; ui.confirmKey = null; render(); },
    'new-collection': function () { var c = { id: 3, slug: 'm3x7q2k5t4b6w2r5n7cdvzpyhb', title: '新集合', description: null, enabled: false, show_content: 'summary', hide_source_urls: true, noindex: true, publish_opml: false, max_items: 50, feed_ids: [], folder_ids: [] }; db.collections.push(c); ui.editing = 3; ui.dirty = false; render(); toast('已创建（默认未发布），请选择要公开的订阅'); },
    'show-content': function (el) { db.collections.find(function (c) { return c.id === ui.editing; }).show_content = el.dataset.v; ui.dirty = true; render(); },
    'rotate': function () { var c = db.collections.find(function (x) { return x.id === ui.editing; }); c.slug = 'q4n2w7k3x5m6t2b7r3cdyzpvha'; ui.confirmKey = null; render(); toast('已更换地址，旧链接立即失效'); },
    'save-collection': function () { ui.dirty = false; render(); toast('已保存'); },
    'delete-collection': function () { var id = ui.editing; db.collections = db.collections.filter(function (c) { return c.id !== id; }); ui.editing = null; ui.confirmKey = null; render(); },
    'copy': function (el) { try { win.navigator.clipboard.writeText(el.dataset.text); } catch (e) { /* prototype */ } toast('已复制'); },
    'test-proxy': function (el) { var id = +el.dataset.id; ui.tests = ui.tests || {}; ui.tests[id] = 'running'; render(); win.setTimeout(function () { ui.tests[id] = db.proxyTests[id]; render(); }, 900); },
    'delete-proxy': function (el) { var id = +el.dataset.id; var p = db.proxies.find(function (x) { return x.id === id; }); ui.confirmKey = null; if (p.feeds_using || p.is_default) { ui.proxyError = id; render(); return; } db.proxies = db.proxies.filter(function (x) { return x.id !== id; }); render(); },
    'add-proxy': function () { ui.proxyForm = !ui.proxyForm; render(); },
    'backup': function () { later('backup', 1300, function () { toast('已备份：backups/nanorss-1796020800.db（48.3 MiB）'); }); },
    'noop': function (el, ev) { if (ev) ev.preventDefault(); }
  };

  function runCommand(i) {
    var c = commands()[i];
    if (!c) return;
    c.run();
    if (ui.dialog === 'command') { ui.dialog = null; render(); }
  }

  var SUBMIT = {
    'save-feed': function () { ui.editing = null; render(); toast('已保存'); },
    'create-folder': function (form) { var v = form.querySelector('input').value.trim(); if (!v) return; db.folders.push({ id: 99, name: v, position: 99 }); render(); },
    'save-token': function () { toast('Token 有效，已保存'); },
    'save-proxy': function () { ui.proxyForm = false; render(); toast('已保存'); },
    'save-settings': function () { toast('已保存'); },
    'change-password': function () { toast('密码已修改，其他会话已退出'); },
    'login': function () { if (!ui.limited) later('login', 700, function () { goto('reader'); }); },
    'setup': function () { goto('reader-first-run'); }
  };

  doc.addEventListener('click', function (ev) {
    var el = ev.target.closest('[data-act]');
    if (!el || !ACT[el.dataset.act]) return;
    if (el.dataset.act === 'overlay' && ev.target !== el) return;
    if (el.tagName === 'A' && !el.target) ev.preventDefault();
    if (el.tagName === 'A' && el.target === '_blank') return;
    ACT[el.dataset.act](el, ev);
  });
  doc.addEventListener('submit', function (ev) {
    var form = ev.target.closest('[data-act-submit]');
    if (!form) return;
    ev.preventDefault();
    SUBMIT[form.dataset.actSubmit](form);
  });
  doc.addEventListener('input', function (ev) {
    var el = ev.target;
    if (el.dataset.actInput === 'add-url') {
      var before = !!GITHUB_RE.exec(ui.add.value.trim());
      ui.add.value = el.value;
      if (ui.add.step === 'failed') ui.add.step = 'input';
      var after = !!GITHUB_RE.exec(el.value.trim());
      if (before !== after) { ui.focus = '#add-url'; render(); var inp = doc.querySelector('#add-url'); if (inp) inp.setSelectionRange(inp.value.length, inp.value.length); }
      else { var btn = doc.querySelector('[data-act="add-find"]'); if (btn) btn.disabled = !el.value.trim(); }
    }
    if (el.dataset.actInput === 'cmd') {
      ui.cmd.q = el.value; ui.cmd.active = 0; var at = el.selectionStart; render();
      var ci = doc.getElementById('cmd-input'); if (ci) { ci.focus(); ci.setSelectionRange(at, at); }
    }
    if (el.dataset.actInput === 'feed-query') {
      ui.query = el.value; var pos = el.selectionStart; render();
      var q = doc.querySelector('[data-act-input="feed-query"]'); if (q) { q.focus(); q.setSelectionRange(pos, pos); }
    }
  });
  doc.addEventListener('change', function (ev) {
    var el = ev.target, a = el.dataset.actChange;
    if (!a) return;
    if (a === 'dirty' || a === 'folder-member' || a === 'toggle-enabled') {
      var c = ui.editing && db.collections.find(function (x) { return x.id === ui.editing; });
      if (c && a === 'folder-member') { var id = +el.dataset.id; c.folder_ids = el.checked ? c.folder_ids.concat([id]) : c.folder_ids.filter(function (x) { return x !== id; }); }
      if (c && a === 'toggle-enabled') c.enabled = el.checked;
      ui.dirty = true; render();
    }
    if (a === 'import') { later('import', 1200, function () { ui.importResult = true; }); }
  });

  var pendingG = false;
  doc.addEventListener('keydown', function (ev) {
    if (!ui || (ui.screen !== 'reader' && ui.screen !== 'settings')) return;
    var t = ev.target;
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
      v: function () { var e = ui.entry && entryById(ui.entry); if (e && e.url) win.open(e.url, '_blank', 'noopener,noreferrer'); },
      A: function () { ACT['mark-all'](); }, r: function () { ACT.reload(); },
      g: function () { pendingG = true; },
      '?': function () { ui.dialog = 'help'; render(); },
      Escape: function () { if (ui.confirm) ui.confirm = false; else if (ui.navOpen) ui.navOpen = false; else if (ui.zen) ui.zen = false; else ui.entry = null; render(); }
    };
    if (map[k]) { ev.preventDefault(); map[k](); }
  });

  var lastState = null;
  doc.addEventListener('pfui:params', function (ev) {
    var id = ev.detail.state || 'reader';
    if (!SCENARIOS[id]) id = 'reader';
    if (id !== lastState) { lastState = id; reset(id); }
    render();
  });
  doc.addEventListener('DOMContentLoaded', function () {
    var id = (win.pfuiParams && win.pfuiParams.get().state) || 'reader';
    lastState = SCENARIOS[id] ? id : 'reader';
    reset(lastState);
    render();
  });
})(document, window);
