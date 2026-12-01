<script lang="ts">
  // Subscriptions grouped by folder. A row says what the subscription is and whether it is healthy, then only the
  // settings that differ from the defaults; the address and the schedule are in the editor. A group folds and its
  // checkbox picks everything in it. Picking any row brings up the bulk bar. Unsubscribing confirms in place and
  // leaves a receipt where the row was.
  import { tick, untrack } from 'svelte';
  import { api, ApiError } from '../../lib/api/client';
  import type { Feed, FeedTest } from '../../lib/api/types';
  import { errorText } from '../../lib/errors';
  import { duration, hostname, relative } from '../../lib/format';
  import { tr, trc } from '../../lib/i18n.svelte';
  import { folderId, folderOptions, network, networkOptions, networkValue, type Opt } from '../../lib/options';
  import { groupKey, problemIds, shown } from '../../lib/model/feeds.ts';
  import { router } from '../../lib/router.svelte';
  import { data } from '../../lib/stores/data.svelte';
  import { shell } from '../../lib/stores/shell.svelte';
  import { Task } from '../../lib/task.svelte';
  import { announce, arm, armed, flash, flashes, toast } from '../../lib/ui.svelte';
  import { Validator } from '../../lib/validate.svelte';
  import { errorHint, feedStatus, proxyLabel, refreshFeed } from '../../reader/status';
  import Dropdown from '../../ui/Dropdown.svelte';
  import Field from '../../ui/Field.svelte';
  import Icon from '../../ui/Icon.svelte';
  import IconButton from '../../ui/IconButton.svelte';
  import Modal from '../../ui/Modal.svelte';
  import FeedIcon from '../../ui/FeedIcon.svelte';
  import Notice from '../../ui/Notice.svelte';
  import NumInput from '../../ui/NumInput.svelte';
  import PageHead from '../../ui/PageHead.svelte';
  import Status from '../../ui/Status.svelte';

  /** Unsubscribing this many at once asks for the number to be typed. */
  const BULK_GATE = 10;

  let query = $state('');
  // null: every feed. A set: the problems tab, holding what had a problem when it was chosen (model/feeds.ts).
  let kept = $state<Set<number> | null>(null);
  const problemsOnly = $derived(kept != null);
  // 'all', 'none' (uncategorised) or a folder id
  let folder = $state('all');
  let editing = $state<number | null>(null);
  let unsubFailed = $state<number | null>(null);
  let busy = $state<Record<number, boolean>>({});
  let search = $state<HTMLInputElement>();
  let folded = $state<Record<string, boolean>>({});
  let sel = $state<Record<number, boolean>>({});

  const folderFilter = $derived<Opt[]>([
    ['all', tr('全部文件夹')],
    ...data.folders.map((f): Opt => [String(f.id), f.name]),
    ['none', tr('未分类')],
  ]);
  const list = $derived(shown(data.feeds, { query, folder, kept }));
  // a recovered feed keeps its row until the filters change; then the tab starts over from what is broken now
  $effect(() => {
    void [query, folder];
    untrack(() => {
      if (kept) kept = problemIds(data.feeds);
    });
  });
  const groups = $derived(
    [...data.folders.map((fo) => ({ key: String(fo.id), name: fo.name })), { key: 'none', name: tr('未分类') }]
      .map((g) => ({ ...g, feeds: list.filter((f) => groupKey(f) === g.key), receipts: receipts.filter((r) => r.where === g.key) }))
      .filter((g) => g.feeds.length || g.receipts.length),
  );
  // Only what the filters show can be picked: a bulk action never reaches a row the user cannot see.
  const picked = $derived(list.filter((f) => sel[f.id]));
  $effect(() => {
    const shown = new Set(list.map((f) => f.id));
    untrack(() => {
      for (const id of Object.keys(sel)) if (!shown.has(Number(id))) delete sel[Number(id)];
    });
  });
  // pausing needs a feed that runs, resuming one that is paused
  const canPause = $derived(picked.some((f) => f.enabled));
  const canResume = $derived(picked.some((f) => !f.enabled));

  /* ---------- the editor ---------- */

  const v = new Validator();
  let form = $state<HTMLFormElement>();
  let ed = $state({ url: '', title: '', folder: '', net: 'inherit', interval: 0 as number | null, enabled: true, fulltext: false, ua: '' });
  const saving = new Task();
  // the result of trying the form once without saving (see `testFetch`)
  let tested = $state<FeedTest | 'running' | null>(null);
  /** Counts changes to what a test tries: a result is only about the form it was started with. */
  let tried = 0;
  function edit(f: Feed | null): void {
    arm.clear();
    v.reset();
    unsubFailed = null;
    tested = null;
    editing = f && editing !== f.id ? f.id : null;
    if (f && editing)
      ed = {
        url: f.url,
        title: f.user_title ?? '',
        folder: f.folder_id == null ? '' : String(f.folder_id),
        net: networkValue(f.proxy_mode, f.proxy_id),
        interval: f.interval_override ? f.interval_override / 60 : 0,
        enabled: f.enabled,
        fulltext: f.fulltext,
        ua: f.user_agent ?? '',
      };
  }
  /** Fetch once with the address, network and User-Agent as the form has them now; nothing is saved. */
  // A result describes what was tried: once the address, network or User-Agent changes it is no longer about the form.
  function untested(): void {
    tried++;
    if (tested !== 'running') tested = null;
  }
  async function testFetch(f: Feed): Promise<void> {
    if (tested === 'running') return;
    if (!v.check(form)) return untested();
    tested = 'running';
    const mine = tried;
    try {
      const body = { ...(f.github ? {} : { url: ed.url.trim() }), ...network(ed.net), user_agent: ed.ua.trim() || null };
      const result = await api<FeedTest>('POST', `/feeds/${f.id}/test`, body);
      tested = editing === f.id && mine === tried ? result : null;
    } catch (e) {
      tested = null;
      toast(errorText(e));
    }
  }
  function testText(t: FeedTest): string {
    if (t.ok) return tr('可以正常抓取（HTTP {status}，{ms} ms）', { status: String(t.status), ms: t.elapsed_ms });
    const said =
      t.error && t.status
        ? tr('有响应（HTTP {status}），但内容不是有效的订阅源', { status: String(t.status) })
        : (t.error ?? tr('站点返回 HTTP {status}（{ms} ms）', { status: String(t.status), ms: t.elapsed_ms }));
    return errorHint(t.error ?? `HTTP ${t.status}`) ? `${said} ${tr('换一种网络或 User-Agent 再试。')}` : said;
  }
  // ?status=problems, ?folder=<id> and ?edit=<id> are requests from elsewhere (the sidebar, the Folders page, a feed's
  // header, the palette). They apply when they arrive, also while this page is already open.
  $effect(() => {
    const q = new URLSearchParams(router.search);
    untrack(() => {
      kept = q.get('status') === 'problems' ? problemIds(data.feeds) : null;
      folder = q.get('folder') ?? 'all';
      const f = data.feedById.get(Number(q.get('edit')));
      if (!f || editing === f.id) return;
      edit(f);
      void tick().then(() => document.querySelector('.table__row.is-open')?.scrollIntoView({ block: 'center' }));
    });
  });
  const focusEdit = (id: number): Promise<void> => tick().then(() => document.querySelector<HTMLElement>(`[data-edit="${id}"]`)?.focus());

  function save(ev: SubmitEvent, f: Feed): void {
    ev.preventDefault();
    if (!v.check(form)) return;
    // the form as submitted: another feed's editor may be open by the time the server answers
    const sent = { ...ed, url: ed.url.trim(), ua: ed.ua.trim() };
    const moved = !f.github && sent.url !== f.url;
    void saving.run(async () => {
      try {
        const min = Number(sent.interval) || 0;
        data.putFeed(
          await api<Feed>('PATCH', `/feeds/${f.id}`, {
            title: sent.title.trim() || null,
            folder_id: folderId(sent.folder),
            ...network(sent.net),
            enabled: sent.enabled,
            interval: min ? min * 60 : null,
            fulltext: sent.fulltext,
            user_agent: sent.ua || null,
            ...(moved ? { url: sent.url } : {}),
          }),
        );
        if (editing === f.id) {
          editing = null;
          tested = null;
          void focusEdit(f.id);
        }
        // a new address, route or User-Agent, or a resumed feed, is fetched right away: follow it to its result
        if (moved || (sent.enabled && !f.enabled) || sent.net !== networkValue(f.proxy_mode, f.proxy_id) || sent.ua !== (f.user_agent ?? ''))
          data.watchFetches();
        flash(`f${f.id}`, moved ? tr('已保存，正在从新地址抓取') : tr('已保存'));
      } catch (e) {
        if (e instanceof ApiError && (e.code === 'duplicate' || e.code === 'invalid_url'))
          v.fail('ef-url', e.code === 'duplicate' ? tr('已经订阅了这个地址') : errorText(e));
        else toast(errorText(e));
      }
    });
  }
  async function refresh(f: Feed, resume = false): Promise<void> {
    if (busy[f.id]) return;
    busy[f.id] = true;
    await refreshFeed(f, resume);
    busy[f.id] = false;
  }
  async function refreshAll(): Promise<void> {
    try {
      await api('POST', '/feeds/refresh');
      data.watchFetches();
      flash('feeds', tr('已将全部订阅加入抓取队列'));
    } catch (e) {
      toast(errorText(e));
    }
  }

  /* ---------- unsubscribe: confirm in place, then a receipt where the row was ---------- */

  interface Receipt {
    id: number;
    feeds: Feed[];
    /** Group key, or 'top' for a bulk action. */
    where: string;
  }
  let receipts = $state<Receipt[]>([]);
  let seq = 0;
  const unsubbing = new Task();

  function receipt(feeds: Feed[], where: string): void {
    const r = { id: ++seq, feeds, where };
    receipts.push(r);
    // it leaves by itself, but not from under the pointer or the focus
    const wait = (ms: number): void => {
      setTimeout(() => {
        const el = document.querySelector(`[data-receipt="${r.id}"]`);
        if (el && (el.matches(':hover') || el.contains(document.activeElement))) return wait(2000);
        receipts = receipts.filter((x) => x.id !== r.id);
      }, ms);
    };
    wait(8000);
    void tick().then(() => document.querySelector<HTMLElement>(`[data-receipt="${r.id}"] button`)?.focus());
  }
  function unsubscribe(f: Feed): void {
    if (!arm.ready()) return;
    void unsubbing.run(async () => {
      try {
        await api('DELETE', `/feeds/${f.id}`);
        data.removeFeeds([f.id]);
        editing = null;
        void data.loadCounters();
        receipt([f], groupKey(f));
        announce(tr('已退订「{name}」，文章已删除', { name: f.title }));
      } catch (e) {
        unsubFailed = f.id;
        void tick().then(() => document.querySelector<HTMLElement>('.table__edit [data-unsub]')?.focus());
        announce(tr('退订失败：{error}', { error: errorText(e) }));
      } finally {
        arm.clear();
      }
    });
  }
  // Subscribes again with the same address and every setting the feed had. The deleted articles do not come back,
  // hence not "undo".
  async function resubscribe(r: Receipt): Promise<void> {
    receipts = receipts.filter((x) => x.id !== r.id);
    let first: number | null = null;
    for (const f of r.feeds.filter((x) => !x.github)) {
      try {
        let n = await api<Feed>('POST', '/feeds', {
          url: f.url,
          folder_id: data.folderById.has(f.folder_id ?? -1) ? f.folder_id : null,
          proxy_mode: f.proxy_mode,
          proxy_id: f.proxy_id,
          title: f.user_title,
        });
        if (f.interval_override || f.fulltext || f.user_agent || !f.enabled)
          n = await api<Feed>('PATCH', `/feeds/${n.id}`, { interval: f.interval_override, fulltext: f.fulltext, user_agent: f.user_agent, enabled: f.enabled });
        data.putFeed(n);
        first ??= n.id;
      } catch (e) {
        toast(tr('无法重新订阅 {name}：{error}', { name: f.title, error: errorText(e) }));
      }
    }
    void data.loadCounters();
    if (first != null) {
      announce(tr('已重新订阅'));
      void focusEdit(first);
    }
  }

  /* ---------- selection and bulk actions ---------- */

  function pickGroup(feeds: Feed[], on: boolean): void {
    for (const f of feeds) {
      if (on) sel[f.id] = true;
      else delete sel[f.id];
    }
  }
  const ids = (): number[] => picked.map((f) => f.id);
  async function bulk(body: Record<string, unknown>, done: (n: number) => string): Promise<void> {
    try {
      const feeds = await api<Feed[]>('PATCH', '/feeds/bulk', { ids: ids(), ...body });
      for (const f of feeds) data.putFeed(f);
      if (body.enabled === true || 'proxy_mode' in body) data.watchFetches();
      flash('bulk', done(feeds.length), 3200);
    } catch (e) {
      toast(errorText(e));
    }
  }
  const moveTo = (value: string): Promise<void> =>
    bulk({ folder_id: folderId(value) }, (n) =>
      tr('已将 {n} 个订阅移动到「{name}」', { n, name: value ? (data.folderById.get(Number(value))?.name ?? '') : tr('未分类') }),
    );
  const setNetwork = (value: string): Promise<void> => bulk(network(value), (n) => tr('已更新 {n} 个订阅的网络设置', { n }));
  const setEnabled = (on: boolean): Promise<void> =>
    bulk({ enabled: on }, (n) => (on ? tr('已恢复 {n} 个订阅，正在抓取', { n }) : tr('已暂停 {n} 个订阅', { n })));
  const refreshing = new Task();
  const bulkRefresh = (): Promise<unknown> =>
    refreshing.run(async () => {
      try {
        await api('POST', '/feeds/bulk/refresh', { ids: ids() });
        data.watchFetches();
        flash('bulk', tr('已将 {n} 个订阅加入抓取队列', { n: picked.length }), 3200);
      } catch (e) {
        toast(errorText(e));
      }
    });

  // Many at once is heavier than one: a dialog that lists what will go, focus on Cancel, and from BULK_GATE up the number typed.
  const bv = new Validator();
  let bulkForm = $state<HTMLFormElement>();
  let bulkOpen = $state(false);
  const bulkGoing = new Task();
  let typed = $state('');
  function bulkUnsubscribe(ev: SubmitEvent): void {
    ev.preventDefault();
    const gone = picked;
    if (!gone.length) return;
    if (gone.length >= BULK_GATE && typed.trim() !== String(gone.length)) return bv.fail('bulk-n', tr('请输入 {n}', { n: gone.length }));
    void bulkGoing.run(async () => {
      try {
        await api('POST', '/feeds/bulk/delete', { ids: gone.map((f) => f.id) });
        data.removeFeeds(gone.map((f) => f.id));
        editing = null;
        bulkOpen = false;
        void data.loadCounters();
        receipt(gone, 'top');
        announce(tr('已退订 {n} 个订阅，文章已删除', { n: gone.length }));
      } catch (e) {
        toast(errorText(e));
      }
    });
  }
</script>

{#snippet receiptRows(where: string)}
  {#each receipts.filter((r) => r.where === where) as r (r.id)}
    <li class="table__row table__row--center table__receipt" data-receipt={r.id}>
      <Icon id="check" cls="table__receipt-icon" />
      <span class="table__receipt-text"
        >{r.feeds.length === 1
          ? tr('已退订「{name}」，文章已删除', { name: r.feeds[0]!.title })
          : tr('已退订 {n} 个订阅，文章已删除', { n: r.feeds.length })}</span
      >
      {#if r.feeds.some((f) => !f.github)}
        <button type="button" class="btn btn--sm" onclick={() => resubscribe(r)}>{tr('重新订阅')}</button>
      {/if}
      <IconButton
        icon="x"
        label={tr('关闭')}
        onclick={() => {
          receipts = receipts.filter((x) => x.id !== r.id);
          search?.focus();
        }}
      />
    </li>
  {/each}
{/snippet}

<PageHead title={tr('订阅')} desc={flashes.feeds ?? tr('{n} 个订阅，{unread} 篇未读', { n: data.feeds.length, unread: data.unread })}>
  {#snippet actions()}
    <button type="button" class="btn" onclick={refreshAll}><Icon id="refresh" /><span class="btn__label">{tr('全部刷新')}</span></button>
    <button type="button" class="btn btn--primary" onclick={() => shell.open('add')}
      ><Icon id="plus" /><span class="btn__label">{tr('添加订阅')}</span></button
    >
  {/snippet}
</PageHead>
<div class="filterbar">
  <span class="search"
    ><Icon id="search" cls="search__icon" /><input
      class="input search__input"
      type="text"
      role="searchbox"
      autocomplete="off"
      spellcheck="false"
      aria-label={tr('筛选订阅')}
      placeholder={tr('按标题或网址筛选')}
      bind:value={query}
      bind:this={search}
    /></span
  >
  <span class="sr" id="ff-folder-label">{trc('field', '文件夹')}</span>
  <Dropdown id="ff-folder" cls="dd--filter" options={folderFilter} bind:value={folder} onchange={() => edit(null)} />
  <!-- "All" needs no number (the page header has it); the problem count sits in a badge of fixed minimum width -->
  <div class="tabs" role="group" aria-label={tr('状态')}>
    <button type="button" class="tabs__item" aria-pressed={!problemsOnly} onclick={() => (kept = null)}>{tr('全部')}</button>
    <button type="button" class="tabs__item" aria-pressed={problemsOnly} onclick={() => (kept = problemIds(data.feeds))}
      >{tr('异常')}{#if data.problems.length}<span class="tabs__badge">{data.problems.length}</span>{/if}</button
    >
  </div>
</div>
{#if groups.length || receipts.length}
  <ul class="table">
    {@render receiptRows('top')}
    {#each groups as g (g.key)}
      {@const open = !folded[g.key]}
      {@const n = g.feeds.filter((f) => sel[f.id]).length}
      <li class="table__group">
        <input
          type="checkbox"
          class="box"
          checked={n > 0 && n === g.feeds.length}
          indeterminate={n > 0 && n < g.feeds.length}
          disabled={!g.feeds.length}
          aria-label={tr('选择「{name}」中的全部订阅', { name: g.name })}
          onchange={(ev) => pickGroup(g.feeds, ev.currentTarget.checked)}
        />
        <button type="button" class="table__fold" aria-expanded={open} onclick={() => (folded[g.key] = open)}
          ><Icon id="chevron-right" /><span class="table__foldname">{g.name}</span><span class="count">{g.feeds.length}</span></button
        >
        {#if n && n < g.feeds.length}<span class="table__picked">{tr('已选 {n} 个', { n })}</span>{/if}
      </li>
      {@render receiptRows(g.key)}
      {#if open}
        {#each g.feeds as f (f.id)}
          {@const editingThis = editing === f.id}
          {@const key = `unsub${f.id}`}
          <li class="table__row table__row--feed" class:is-off={!f.enabled} class:is-open={editingThis} class:is-picked={sel[f.id]}>
            <input
              type="checkbox"
              class="box"
              checked={!!sel[f.id]}
              aria-label={tr('选择 {name}', { name: f.title })}
              onchange={(ev) => pickGroup([f], ev.currentTarget.checked)}
            />
            <FeedIcon feed={f} />
            <div class="table__main">
              <div class="table__title">
                <a class="table__name" href="/feed/{f.id}" dir="auto">{f.title}</a>
                {#if f.github}<span class="tag">GitHub</span>{/if}
                {#if f.github?.private}<span class="tag tag--warn">{tr('非公开')}</span>{/if}
              </div>
              <div class="table__sub">
                <span class="table__host">{hostname(f.url)}</span>
                {#if flashes[`f${f.id}`]}
                  <span class="status status--ok"
                    ><span class="status__dot" aria-hidden="true"></span><span class="status__text">{flashes[`f${f.id}`]}</span></span
                  >
                {:else}<Status feed={f} />{/if}
                {#if f.interval_override}<span>{tr('每 {duration}', { duration: duration(f.interval_override) })}</span>{/if}
                {#if f.proxy_mode !== 'inherit'}<span>{proxyLabel(f)}</span>{/if}
                {#if f.fulltext}<span>{tr('自动抓取全文')}</span>{/if}
              </div>
            </div>
            <div class="table__actions">
              {#if f.enabled}
                <IconButton icon="refresh" label={tr('刷新 {name}', { name: f.title })} busy={busy[f.id]} onclick={() => refresh(f)} />
              {:else}
                <IconButton icon="play" label={tr('恢复抓取 {name}', { name: f.title })} busy={busy[f.id]} onclick={() => refresh(f, true)} />
              {/if}
              <IconButton icon="edit" label={tr('编辑 {name}', { name: f.title })} aria-expanded={editingThis} data-edit={f.id} onclick={() => edit(f)} />
            </div>
            {#if editingThis}
              <form method="post" novalidate class="table__edit" bind:this={form} use:v.attach onsubmit={(ev) => save(ev, f)}>
                {#if unsubFailed === f.id}
                  <Notice kind="danger" role="alert" title={tr('退订失败')} body={tr('订阅没有变化，可以再试一次。')} />
                {/if}
                {#if !f.enabled || f.error_count > 0}
                  <Notice
                    kind={f.enabled ? 'danger' : 'warn'}
                    title={feedStatus(f).text}
                    body={(f.enabled && errorHint(f.last_error)) || null}
                    ><span>{tr('上次成功 {success}，上次尝试 {attempt}', { success: relative(f.last_success_at), attempt: relative(f.last_fetched_at) })}</span
                    ></Notice
                  >
                {:else}
                  <p class="table__editmeta">
                    {tr('上次成功 {success}', { success: relative(f.last_success_at) })}<span aria-hidden="true">·</span>{tr('下次 {time}', {
                      time: relative(f.next_fetch_at),
                    })}
                  </p>
                {/if}
                <div class="formgrid">
                  <div class="formgrid__wide">
                    <Field
                      id="ef-url"
                      label={tr('订阅地址')}
                      hint={f.github ? tr('由 GitHub 仓库决定，不能修改') : tr('修改后会立即重新抓取，已有文章保留')}
                      error={v.errors['ef-url']}
                    >
                      <input
                        class="input input--mono"
                        id="ef-url"
                        name="url"
                        type="url"
                        inputmode="url"
                        maxlength="8192"
                        required
                        readonly={!!f.github}
                        autocorrect="off"
                        autocapitalize="none"
                        spellcheck="false"
                        bind:value={ed.url}
                        oninput={untested}
                      />
                    </Field>
                  </div>
                  <Field id="ef-title" label={tr('标题')} hint={tr('留空则使用 Feed 自带的标题')}>
                    <input class="input" id="ef-title" name="title" maxlength="300" placeholder={f.source_title} bind:value={ed.title} />
                  </Field>
                  <Field id="ef-folder" label={trc('field', '文件夹')}><Dropdown id="ef-folder" options={folderOptions()} bind:value={ed.folder} /></Field>
                  <Field id="ef-net" label={tr('网络')}><Dropdown id="ef-net" options={networkOptions()} bind:value={ed.net} onchange={untested} /></Field>
                  <Field id="ef-interval" label={tr('抓取间隔')} hint={tr('0 表示按更新频率自适应')} error={v.errors['ef-interval']}>
                    <NumInput id="ef-interval" unit={tr('分钟')} min="0" max="1440" bind:value={ed.interval} />
                  </Field>
                  <div class="formgrid__wide">
                    <Field id="ef-ua" label="User-Agent" hint={tr('留空则跟随全局设置')} error={v.errors['ef-ua']}>
                      <input
                        class="input input--mono"
                        id="ef-ua"
                        name="user_agent"
                        maxlength="512"
                        pattern="[ -~]*"
                        data-pattern-msg={tr('只能使用英文字母、数字和常见符号')}
                        placeholder={data.settings?.user_agent ?? data.settings?.default_user_agent}
                        autocorrect="off"
                        autocapitalize="none"
                        spellcheck="false"
                        bind:value={ed.ua}
                        oninput={untested}
                      />
                    </Field>
                  </div>
                </div>
                <label class="check"
                  ><input type="checkbox" role="switch" class="switch" name="enabled" bind:checked={ed.enabled} /><span class="check__text"
                    ><span class="check__label">{tr('启用抓取')}</span>{#if !f.enabled}<span class="check__hint">{tr('恢复启用会清除自动暂停并立即抓取')}</span>{/if}</span
                  ></label
                >
                {#if !f.github}
                  <label class="check"
                    ><input type="checkbox" role="switch" class="switch" name="fulltext" bind:checked={ed.fulltext} /><span class="check__text"
                      ><span class="check__label">{tr('自动抓取全文')}</span><span class="check__hint"
                        >{tr('默认使用 Feed 提供的内容。开启后，每篇新文章都会打开原网页提取正文，适合只给摘要的 Feed。')}</span
                      ></span
                    ></label
                  >
                {/if}
                <!-- try the form once before saving; the result has two lines of room from the start, so nothing below moves -->
                <div class="formtest">
                  <button
                    type="button"
                    class="btn"
                    aria-busy={tested === 'running' || undefined}
                    aria-disabled={tested === 'running' || undefined}
                    onclick={() => testFetch(f)}><Icon id="activity" /><span class="btn__label">{tr('测试抓取')}</span></button
                  >
                  <p class="formtest__result status" class:status--ok={tested !== 'running' && tested?.ok} class:status--danger={tested !== 'running' && tested?.ok === false} role="status">
                    {#if tested === 'running'}
                      <span class="spinner" aria-hidden="true"></span><span class="formtest__text">{tr('测试中…')}</span>
                    {:else if tested}
                      <span class="status__dot" aria-hidden="true"></span><span class="formtest__text">{testText(tested)}</span>
                    {:else}
                      <span class="formtest__text">{tr('用上面填写的地址、网络和 User-Agent 抓取一次，不会保存。')}</span>
                    {/if}
                  </p>
                </div>
                {#if arm.is(key)}
                  <!-- armed, the whole action row becomes the one question; Save and Cancel come back when it is answered -->
                  <div
                    class="formactions formactions--armed"
                    role="group"
                    aria-label={tr('确认退订')}
                    use:armed={{ refocus: () => void tick().then(() => document.querySelector<HTMLElement>('.table__edit [data-unsub]')?.focus()) }}
                  >
                    <span class="arm__note">{tr('退订后，它的文章和阅读记录会一并删除。')}</span>
                    <span class="spacer"></span>
                    <button type="button" class="btn arm__cancel" onclick={() => arm.clear()}>{tr('保留订阅')}</button>
                    <button
                      type="button"
                      class="btn btn--danger-solid arm__go"
                      aria-busy={unsubbing.busy || undefined}
                      onclick={() => unsubscribe(f)}>{tr('确认退订')}</button
                    >
                  </div>
                {:else}
                  <div class="formactions">
                    <button type="button" class="btn btn--danger" data-unsub onclick={() => ((unsubFailed = null), arm.set(key))}>{tr('退订')}</button>
                    <span class="spacer"></span>
                    <button type="button" class="btn" onclick={() => edit(null)}>{tr('取消')}</button>
                    <button class="btn btn--primary" aria-busy={saving.busy || undefined}>{tr('保存')}</button>
                  </div>
                {/if}
              </form>
            {/if}
          </li>
        {/each}
      {/if}
    {/each}
  </ul>
{:else}
  <div class="empty empty--inline">
    <Icon id="search" cls="empty__icon" />
    <p class="empty__title">{problemsOnly && !query.trim() && folder === 'all' ? tr('没有出错或已停用的订阅') : tr('没有匹配的订阅')}</p>
  </div>
{/if}

{#if picked.length}
  <!-- one toolbar: what is picked, then three groups (organise, fetching, remove); two rows only when narrow -->
  <div class="bulkdock">
    <div class="bulkbar" role="region" aria-label={tr('批量操作')}>
      <span class="bulkbar__text">{flashes.bulk ?? tr('已选 {n} 个订阅', { n: picked.length })}</span>
      <div class="bulkbar__acts">
        <span class="sr" id="bulk-move-label">{tr('移到文件夹')}</span>
        <Dropdown id="bulk-move" cls="dd--menu" menuLabel={tr('移到文件夹')} options={folderOptions()} onchange={moveTo} />
        <span class="sr" id="bulk-net-label">{tr('网络')}</span>
        <Dropdown id="bulk-net" cls="dd--menu" menuLabel={tr('网络')} options={networkOptions()} onchange={setNetwork} />
        <span class="bulkbar__sep" aria-hidden="true"></span>
        <button type="button" class="btn btn--sm btn--quiet" aria-disabled={!canPause || undefined} onclick={() => canPause && setEnabled(false)}
          >{tr('暂停抓取')}</button
        >
        <button type="button" class="btn btn--sm btn--quiet" aria-disabled={!canResume || undefined} onclick={() => canResume && setEnabled(true)}
          >{tr('恢复抓取')}</button
        >
        <button type="button" class="btn btn--sm btn--quiet" aria-busy={refreshing.busy || undefined} onclick={bulkRefresh}
          >{tr('立即刷新')}</button
        >
        <span class="bulkbar__sep" aria-hidden="true"></span>
        <button
          type="button"
          class="btn btn--sm btn--quiet btn--danger"
          aria-haspopup="dialog"
          onclick={() => {
            typed = '';
            bv.reset();
            bulkOpen = true;
          }}>{tr('退订')}</button
        >
      </div>
      <IconButton
        icon="x"
        label={tr('取消选择')}
        cls="bulkbar__close"
        onclick={() => {
          sel = {};
          search?.focus();
        }}
      />
    </div>
  </div>
{/if}

<Modal
  open={bulkOpen}
  labelledby="bulk-title"
  dismissable={!bulkGoing.busy}
  onclose={() => (bulkOpen = false)}
  onopen={(d) => d.querySelector<HTMLElement>('[data-cancel]')?.focus()}
>
  <form method="post" novalidate class="dialog__form" bind:this={bulkForm} use:bv.attach onsubmit={bulkUnsubscribe}>
    <div class="dialog__head">
      <h1 id="bulk-title">{tr('退订 {n} 个订阅？', { n: picked.length })}</h1>
      <IconButton icon="x" label={tr('关闭')} key="Esc" onclick={() => (bulkOpen = false)} />
    </div>
    <div class="dialog__body">
      <p class="dialog__lead">{tr('这些订阅的文章和阅读记录会一并删除，无法撤销。')}</p>
      <ul class="namelist" aria-label={tr('将要退订的订阅')}>
        {#each picked as f (f.id)}<li><FeedIcon feed={f} /><span dir="auto">{f.title}</span></li>{/each}
      </ul>
      {#if picked.length >= BULK_GATE}
        <Field
          id="bulk-n"
          label={tr('输入 {n} 确认', { n: picked.length })}
          hint={tr('一次退订 {min} 个或更多时需要', { min: BULK_GATE })}
          error={bv.errors['bulk-n']}
        >
          <input class="input" id="bulk-n" inputmode="numeric" autocomplete="off" maxlength="6" bind:value={typed} />
        </Field>
      {/if}
    </div>
    <div class="dialog__foot">
      <button type="button" class="btn" data-cancel onclick={() => (bulkOpen = false)}>{tr('取消')}</button>
      <button class="btn btn--danger-solid" aria-busy={bulkGoing.busy || undefined}
        >{tr('退订 {n} 个订阅', { n: picked.length })}</button
      >
    </div>
  </form>
</Modal>
