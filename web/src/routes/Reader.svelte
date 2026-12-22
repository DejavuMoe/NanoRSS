<script lang="ts">
  // Three panes (nav, list, article). Below 64em the nav is a modal drawer; below 48em the list and
  // the article take turns. The scope comes from the path, the open entry from ?entry=.
  import { tick, untrack } from 'svelte';
  import { sessionEpoch } from '../lib/api/client';
  import type { View } from '../lib/api/types';
  import { errorLead, errorText } from '../lib/errors';
  import { tr, trc } from '../lib/i18n.svelte';
  import { shortcuts, type Action } from '../lib/keyboard';
  import { activeEntryId, refreshKey } from '../lib/model/entries.ts';
  import { withKey, withoutKey } from '../lib/model/ops.ts';
  import { positiveId } from '../lib/model/route.ts';
  import { match, router } from '../lib/router.svelte';
  import { data } from '../lib/stores/data.svelte';
  import { entries, type Scope } from '../lib/stores/entries.svelte';
  import { shell } from '../lib/stores/shell.svelte';
  import { Task } from '../lib/task.svelte';
  import { announce, arm, media, toast } from '../lib/ui.svelte';
  import Article from '../reader/Article.svelte';
  import ListPane from '../reader/ListPane.svelte';
  import Sidebar from '../reader/Sidebar.svelte';
  import { refreshFeed } from '../reader/status';

  const drawer = media('(width < 64em)');
  const phone = media('(width < 48em)');
  let navOpen = $state(false);
  let zen = $state(false);
  /** Keys of the scopes whose refresh is running: each scope has its own, and coming back to one finds it still running. */
  let refreshing = $state<ReadonlySet<string>>(new Set());
  const marking = new Task();
  let root = $state<HTMLElement>();
  let menuBtn = $state<HTMLButtonElement>();
  let zenBtn = $state<HTMLButtonElement>();

  // Feeds open on everything, folders and views on unread; ?view= overrides.
  const scope = $derived.by((): Scope | null => {
    const p = router.path;
    if (p === '/unread' || p === '/all' || p === '/starred') return { view: p.slice(1) as View };
    const q = router.query.get('view');
    // an id that is not one (/feed/abc) is no scope: the reader goes to Unread instead of asking for feed NaN
    const feedId = positiveId(match('/feed/:id', p)?.id);
    if (feedId) return { view: q === 'unread' ? 'unread' : 'all', feedId };
    const folderId = positiveId(match('/folder/:id', p)?.id);
    if (folderId) return { view: q === 'all' ? 'all' : 'unread', folderId };
    return null;
  });
  const scopeKey = $derived(scope ? JSON.stringify(scope) : '');
  const activeRefreshKey = $derived(scope ? refreshKey(scope) : '');
  const entryId = $derived(positiveId(router.query.get('entry')));
  const title = $derived.by(() => {
    const s = scope;
    if (!s) return '';
    if (s.feedId != null) return data.feedById.get(s.feedId)?.title ?? tr('订阅');
    if (s.folderId != null) return data.folderById.get(s.folderId)?.name ?? trc('field', '文件夹');
    return tr({ unread: '未读', all: '全部', starred: '星标' }[s.view]);
  });
  const count = $derived(
    !scope
      ? 0
      : scope.feedId != null
        ? (data.feedUnread[scope.feedId] ?? 0)
        : scope.folderId != null
          ? (data.folderUnread[scope.folderId] ?? 0)
          : data.unread,
  );
  const entry = $derived(entryId == null ? null : (entries.find(entryId) ?? entries.detailOf(entryId)));
  const idx = $derived(entry ? entries.indexOf(entry.id) : -1);
  const zenOn = $derived(zen && !!entry);
  const listHidden = $derived(zenOn || (phone.current && entryId != null));
  const activeId = $derived(listHidden ? entryId : activeEntryId(entries.selectedId, entryId));
  const activeEntry = $derived(activeId == null ? null : (entries.find(activeId) ?? (entryId === activeId ? entries.detailOf(entryId) : null)));
  // the open entry shows its full text
  const full = $derived(!!entries.detailOf(entryId)?.full_html && entries.showFull);
  // translation on request: the kept one of the body that is shown, while it is switched on
  const canTranslate = $derived((data.settings?.translate_provider ?? 'off') !== 'off');
  const translation = $derived(entries.showTr ? entries.translationOf(entries.detailOf(entryId)) : null);

  // Never keep `'markall'` armed invisibly while `.pane--list` is hidden (Focus Mode or phone article view).
  $effect(() => {
    if (listHidden && arm.is('markall') && !arm.running('markall')) untrack(() => arm.clear());
  });

  $effect(() => {
    document.title = `${title} · NanoRSS`;
  });

  $effect(() => {
    if (!scopeKey) {
      untrack(() => router.navigate('/unread', { replace: true }));
      return;
    }
    const s = JSON.parse(scopeKey) as Scope;
    untrack(() => {
      arm.clear();
      navOpen = false;
      void entries.load(s);
      root?.querySelector('.pane--list .pane__scroll')?.scrollTo(0, 0);
    });
  });

  $effect(() => {
    const id = entryId;
    untrack(() => {
      if (!id) {
        entries.close();
        zen = false;
        return;
      }
      void entries.open(id);
      void tick().then(() => {
        document.getElementById(`entry-${id}`)?.scrollIntoView({ block: 'nearest' });
        root?.querySelector('.pane--article .pane__scroll')?.scrollTo(0, 0);
      });
    });
  });

  // A drawer left open when the window grows past it is closed: on a wide screen the nav is a pane, and a drawer
  // that came back open (and modal) when the window shrinks again would be a surprise.
  $effect(() => {
    if (!drawer.current) untrack(() => (navOpen = false));
  });

  // The drawer is modal while open: the other panes are inert; focus moves in and back out.
  let wasOpen = false;
  $effect(() => {
    const modal = navOpen && drawer.current;
    for (const p of root?.querySelectorAll<HTMLElement>('.pane--list, .pane--article') ?? []) p.inert = modal;
    untrack(() => {
      if (modal && !wasOpen) root?.querySelector<HTMLElement>('#nav-pane [aria-current="page"], #nav-pane a')?.focus();
      if (!navOpen && wasOpen && drawer.current) menuBtn?.focus();
      wasOpen = modal;
    });
  });

  function href(params: Record<string, string | null>): string {
    const q = router.query;
    for (const [k, v] of Object.entries(params)) {
      if (v == null) q.delete(k);
      else q.set(k, v);
    }
    const s = q.toString();
    return s ? `${router.path}?${s}` : router.path;
  }
  const entryTemplate = $derived(href({ entry: '' }));
  const entryHref = $derived.by(() => {
    const i = entryTemplate.search(/[?&]entry=/) + 7;
    const prefix = entryTemplate.slice(0, i);
    const suffix = entryTemplate.slice(i);
    return (id: number): string => `${prefix}${id}${suffix}`;
  });

  function setView(v: View): void {
    const s = scope;
    if (!s) return;
    if (s.feedId == null && s.folderId == null) router.navigate(`/${v}`);
    else router.navigate(href({ view: v, entry: null }));
  }
  /** How far down the article's text the top of the window is, 0 to 1: a translation starts there. */
  function readingAt(): number {
    const pane = root?.querySelector('.pane--article .pane__scroll')?.getBoundingClientRect();
    const text = root?.querySelector('.pane--article .prose')?.getBoundingClientRect();
    return pane && text?.height ? Math.min(Math.max((pane.top - text.top) / text.height, 0), 1) : 0;
  }
  function open(id: number): void {
    router.navigate(entryHref(id), { replace: entryId != null });
  }
  function step(d: 1 | -1): void {
    const items = entries.items;
    const i = entries.indexOf(activeId);
    const n = i < 0 ? (d > 0 ? items[0] : undefined) : items[i + d];
    if (n) open(n.id);
    else if (d > 0 && entries.next) void entries.more();
  }
  function select(d: 1 | -1): void {
    if (listHidden) return;
    const items = entries.items;
    const i = entries.indexOf(entries.selectedId ?? entryId);
    const n = i < 0 ? items[0] : items[i + d];
    if (!n) return;
    entries.selectedId = n.id;
    document.getElementById(`entry-${n.id}`)?.scrollIntoView({ block: 'nearest' });
  }
  function closeEntry(): void {
    const id = entryId;
    if (!id) return;
    // in place of the article's address, so Back does not open the article that was just closed
    router.navigate(href({ entry: null }), { replace: true });
    void tick().then(() => document.querySelector<HTMLElement>(`#entry-${id} .entry__link`)?.focus());
  }
  async function attempt(fn: () => Promise<unknown>): Promise<void> {
    const epoch = sessionEpoch;
    try {
      await fn();
    } catch (e) {
      if (epoch === sessionEpoch) toast(errorText(e));
    }
  }
  function toggleRead(target = entry): void {
    if (target) void attempt(() => entries.setRead(target.id, !target.read).then(() => announce(target.read ? tr('已标为已读') : tr('已标为未读'))));
  }
  function toggleStar(target = entry): void {
    if (target) void attempt(() => entries.setStarred(target.id, !target.starred).then(() => announce(target.starred ? tr('已加星标') : tr('已取消星标'))));
  }
  function toggleZen(): void {
    if (!entry) return;
    zen = !zen;
    announce(zen ? tr('已进入专注阅读') : tr('已退出专注阅读'));
    void tick().then(() => zenBtn?.focus());
  }
  // In a feed, refreshing fetches the feed now (resuming a paused one when asked), then reloads the active scope.
  async function reload(resume = false): Promise<void> {
    const s = scope;
    if (!s) return;
    const key = refreshKey(s);
    if (refreshing.has(key)) return;
    const epoch = sessionEpoch;
    refreshing = withKey(refreshing, key);
    try {
      const feed = s.feedId != null ? data.feedById.get(s.feedId) : undefined;
      if (feed && (feed.enabled || resume)) await refreshFeed(feed, resume);
      // The fetch can take a while. If the reader moved on meanwhile, that scope has loaded its own list;
      // if the user toggled Unread/All inside the same feed, reload the currently active view of that feed.
      const now = scope;
      if (epoch === sessionEpoch && now && refreshKey(now) === key)
        await attempt(() => Promise.all([entries.load(now, true), data.loadCounters(), data.loadFeeds()]));
    } finally {
      refreshing = withoutKey(refreshing, key);
    }
  }
  // The list itself shows the result (it empties, or every row turns read): no toast. One run at a time, whether
  // it comes from the button, the shortcut or the palette.
  function doMarkAll(): Promise<unknown> {
    const s = scope;
    if (!s || !entries.canMarkAll()) return Promise.resolve();
    return marking.run(() =>
      attempt(async () => {
        const epoch = sessionEpoch;
        const revision = router.revision;
        const n = await entries.markAllRead();
        if (epoch !== sessionEpoch || revision !== router.revision) return;
        if (entryId) router.navigate(href({ entry: null }), { replace: true });
        const afterClose = router.revision;
        if (s.view === 'unread') await entries.load(s, true);
        if (epoch !== sessionEpoch || afterClose !== router.revision) return;
        announce(tr('已将 {n} 篇标为已读', { n }));
      }),
    );
  }
  /** There is something to mark, the list pane is visible, and the list it is counted from is on screen. */
  const canMarkAll = (): boolean => !listHidden && !!scope && scope.view !== 'starred' && count > 0 && entries.canMarkAll();
  // From the shortcut or the palette: the first call arms the button, a second one confirms.
  function markAll(): void {
    if (!canMarkAll()) return;
    if (!arm.is('markall')) arm.set('markall');
    else if (!marking.busy && arm.start('markall')) void doMarkAll().finally(() => arm.finish('markall'));
  }

  function act(a: Action): void {
    switch (a) {
      case 'next':
      case 'prev':
        return step(a === 'next' ? 1 : -1);
      case 'select-next':
      case 'select-prev':
        return select(a === 'select-next' ? 1 : -1);
      case 'open':
        if (!listHidden && entries.selectedId != null) open(entries.selectedId);
        return;
      case 'open-original':
        if (activeEntry?.url) window.open(activeEntry.url, '_blank', 'noopener,noreferrer');
        return;
      case 'toggle-read':
        return toggleRead(activeEntry);
      case 'toggle-star':
        return toggleStar(activeEntry);
      case 'zen':
        return toggleZen();
      case 'fulltext':
        if (entry?.url)
          void entries.toggleFull().then((done) => {
            if (done) announce(entries.full.is === 'failed' ? tr('无法抓取全文') : full ? tr('已抓取全文') : tr('已显示订阅原文'));
          });
        return;
      case 'translate':
        if (entry && canTranslate)
          void entries.toggleTranslation(false, readingAt()).then((done) => {
            if (done) announce(entries.tr.is === 'failed' ? tr('无法翻译') : translation ? tr('已显示译文') : tr('已显示原文'));
          });
        return;
      case 'mark-all-read':
        return markAll();
      case 'reload':
        return void reload();
      case 'go-unread':
      case 'go-all':
      case 'go-starred':
        return router.navigate(`/${a.slice(3)}`);
      case 'help':
        return shell.open('help');
      case 'close':
        if (navOpen) navOpen = false;
        else if (zen && entry) toggleZen();
        else closeEntry();
    }
  }

  $effect(() => shortcuts(() => data.settings?.keyboard_shortcuts ?? true, act));
  $effect(() => {
    shell.reader = {
      canMarkAll,
      markAll,
      reload: () => void reload(),
      hasEntry: () => !!entry,
      zen: () => zenOn,
      toggleZen,
    };
    return () => (shell.reader = null);
  });
</script>

<!-- an article asked for by its address is on screen while it loads or fails too (phones show one pane at a time) -->
<main class="reader" class:has-entry={entryId != null} class:nav-open={navOpen} class:is-zen={zenOn} bind:this={root}>
  <!-- a click on any link in the drawer navigates, so the drawer closes -->
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div
    class="pane pane--nav"
    id="nav-pane"
    role={navOpen && drawer.current ? 'dialog' : undefined}
    aria-modal={navOpen && drawer.current ? 'true' : undefined}
    aria-label={navOpen && drawer.current ? tr('导航') : undefined}
    inert={!navOpen && drawer.current}
    onclick={(ev) => {
      if ((ev.target as Element).closest('a')) navOpen = false;
    }}
  >
    {#if scope}<Sidebar {scope} />{/if}
  </div>
  <button type="button" class="scrim" aria-label={tr('关闭导航')} tabindex="-1" onclick={() => (navOpen = false)}></button>
  {#if scope}
    <ListPane
      {scope}
      {title}
      {count}
      {entryId}
      {navOpen}
      reloading={refreshing.has(activeRefreshKey)}
      marking={marking.busy}
      canMark={entries.canMarkAll()}
      bind:menuBtn
      onmenu={() => (navOpen = true)}
      onreload={(resume) => void reload(resume)}
      onmarkall={doMarkAll}
      {setView}
      {entryHref}
    />
  {/if}
  <Article
    {entry}
    detail={entries.detailOf(entryId)}
    loading={entries.detail.is === 'loading' && entries.detail.id === entryId}
    loadError={entries.detail.is === 'failed' && entries.detail.id === entryId ? errorLead(entries.detail.error) : null}
    onretry={() => entryId && void entries.open(entryId)}
    prev={idx > 0 ? entries.items[idx - 1] : undefined}
    next={idx >= 0 ? entries.items[idx + 1] : undefined}
    pos={idx + 1}
    total={entries.items.length}
    more={!!entries.next}
    zen={zenOn}
    bind:zenBtn
    onstep={step}
    onclose={closeEntry}
    onread={() => toggleRead(entry)}
    onstar={() => toggleStar(entry)}
    onzen={toggleZen}
    {full}
    fullBusy={entries.full.is === 'fetching'}
    fullError={entries.full.is === 'failed' ? errorLead(entries.full.error) : null}
    onfull={() => act('fulltext')}
    {canTranslate}
    {translation}
    trBusy={entries.tr.is === 'translating'}
    trError={entries.tr.is === 'failed' ? errorLead(entries.tr.error) : null}
    ontranslate={() => act('translate')}
    onretranslate={() => void entries.toggleTranslation(true, readingAt())}
  />
</main>
