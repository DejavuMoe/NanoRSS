<script lang="ts">
  // Subscriptions grouped by folder: filter by text or status, refresh or resume a row, edit one inline.
  import { api } from '../../lib/api/client';
  import type { Feed } from '../../lib/api/types';
  import { errorText } from '../../lib/errors';
  import { duration, num, relative } from '../../lib/format';
  import { tr, trc } from '../../lib/i18n.svelte';
  import { folderId, folderOptions, network, networkOptions, networkValue } from '../../lib/options';
  import { router } from '../../lib/router.svelte';
  import { data } from '../../lib/stores/data.svelte';
  import { shell } from '../../lib/stores/shell.svelte';
  import { confirmer, toast } from '../../lib/ui.svelte';
  import { Validator } from '../../lib/validate.svelte';
  import { feedStatus, proxyLabel, refreshFeed } from '../../reader/status';
  import Dropdown from '../../ui/Dropdown.svelte';
  import Field from '../../ui/Field.svelte';
  import Icon from '../../ui/Icon.svelte';
  import IconButton from '../../ui/IconButton.svelte';
  import Mono from '../../ui/Mono.svelte';
  import Notice from '../../ui/Notice.svelte';
  import NumInput from '../../ui/NumInput.svelte';
  import PageHead from '../../ui/PageHead.svelte';
  import Status from '../../ui/Status.svelte';

  let query = $state('');
  let problemsOnly = $state(router.query.get('status') === 'problems');
  let editing = $state<number | null>(null);
  let busy = $state<Record<number, boolean>>({});
  let search = $state<HTMLInputElement>();

  const list = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return (problemsOnly ? data.problems : data.feeds).filter(
      (f) => !q || f.title.toLowerCase().includes(q) || f.url.toLowerCase().includes(q),
    );
  });
  const groups = $derived(
    [
      ...data.folders.map((fo) => ({ key: fo.id, name: fo.name, feeds: list.filter((f) => f.folder_id === fo.id) })),
      { key: 0, name: tr('未分类'), feeds: list.filter((f) => f.folder_id == null) },
    ].filter((g) => g.feeds.length),
  );

  // the editor's working copy
  const v = new Validator();
  let form = $state<HTMLFormElement>();
  let ed = $state({ title: '', folder: '', net: 'inherit', interval: 0 as number | null, enabled: true });
  let saving = $state(false);
  function edit(f: Feed | null): void {
    confirmer.close();
    v.reset();
    editing = f && editing !== f.id ? f.id : null;
    if (f && editing)
      ed = {
        title: f.user_title ?? '',
        folder: f.folder_id == null ? '' : String(f.folder_id),
        net: networkValue(f.proxy_mode, f.proxy_id),
        interval: f.interval_override ? f.interval_override / 60 : 0,
        enabled: f.enabled,
      };
  }
  // ?edit=<id> (from the reader's feed header) opens that feed's editor
  const initial = data.feedById.get(Number(router.query.get('edit')));
  if (initial) edit(initial);
  $effect(() => {
    if (initial) document.querySelector('.table__row.is-open')?.scrollIntoView({ block: 'center' });
  });

  async function save(ev: SubmitEvent, f: Feed): Promise<void> {
    ev.preventDefault();
    if (saving || !v.check(form)) return;
    saving = true;
    try {
      const min = Number(ed.interval) || 0;
      data.putFeed(
        await api<Feed>('PATCH', `/feeds/${f.id}`, {
          title: ed.title.trim() || null,
          folder_id: folderId(ed.folder),
          ...network(ed.net),
          enabled: ed.enabled,
          interval: min ? min * 60 : null,
        }),
      );
      editing = null;
      toast(tr('已保存'));
    } catch (e) {
      toast(errorText(e));
    } finally {
      saving = false;
    }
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
      toast(tr('已将全部订阅加入抓取队列'));
    } catch (e) {
      toast(errorText(e));
    }
  }
  function unsubscribe(el: HTMLElement, f: Feed): void {
    confirmer.ask(el, {
      key: `unsub${f.id}`,
      title: tr('退订「{name}」？', { name: f.title }),
      confirm: tr('退订'),
      run: async () => {
        try {
          await api('DELETE', `/feeds/${f.id}`);
          data.feeds = data.feeds.filter((x) => x.id !== f.id);
          editing = null;
          void data.loadCounters();
          search?.focus();
          toast(tr('已退订 {name}', { name: f.title }));
        } catch (e) {
          toast(errorText(e));
        }
      },
    });
  }
</script>

<PageHead title={tr('订阅')} desc={tr('{n} 个订阅，{unread} 篇未读', { n: data.feeds.length, unread: data.unread })}>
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
  <div class="tabs" role="group" aria-label={tr('状态')}>
    <button type="button" class="tabs__item" aria-pressed={!problemsOnly} onclick={() => (problemsOnly = false)}
      >{tr('全部')}<span class="tabs__count">{num(data.feeds.length)}</span></button
    >
    <button type="button" class="tabs__item" aria-pressed={problemsOnly} onclick={() => (problemsOnly = true)}
      >{tr('异常')}<span class="tabs__count">{num(data.problems.length)}</span></button
    >
  </div>
</div>
{#if groups.length}
  <ul class="table">
    {#each groups as g (g.key)}
      <li class="table__group"><span>{g.name}</span><span class="count">{g.feeds.length}</span></li>
      {#each g.feeds as f (f.id)}
        {@const open = editing === f.id}
        {@const st = feedStatus(f)}
        <li class="table__row" class:is-off={!f.enabled} class:is-open={open}>
          <div class="table__main">
            <div class="table__title">
              <Mono title={f.title} /><a class="table__name" href="/feed/{f.id}" dir="auto">{f.title}</a>
              {#if f.github}<span class="tag">GitHub</span>{/if}
              {#if f.github?.private}<span class="tag tag--warn">{tr('非公开')}</span>{/if}
            </div>
            <div class="table__url table__indent">{f.url}</div>
            <div class="table__sub table__indent">
              <Status feed={f} /><span>{f.interval_override ? tr('每 {duration}', { duration: duration(f.interval_override) }) : tr('自适应间隔')}</span>
              {#if f.enabled}<span>{tr('下次 {time}', { time: relative(f.next_fetch_at) })}</span>{/if}
              <span>{proxyLabel(f)}</span>
            </div>
          </div>
          <div class="table__actions">
            {#if f.enabled}
              <IconButton icon="refresh" label={tr('刷新 {name}', { name: f.title })} busy={busy[f.id]} onclick={() => refresh(f)} />
            {:else}
              <IconButton icon="play" label={tr('恢复抓取 {name}', { name: f.title })} busy={busy[f.id]} onclick={() => refresh(f, true)} />
            {/if}
            <IconButton icon="edit" label={tr('编辑 {name}', { name: f.title })} aria-expanded={open} onclick={() => edit(f)} />
          </div>
          {#if open}
            <form method="post" novalidate class="table__edit" bind:this={form} use:v.attach onsubmit={(ev) => save(ev, f)}>
              {#if st.kind === 'error' || st.kind === 'paused'}
                <Notice
                  kind={st.kind === 'error' ? 'danger' : 'warn'}
                  title={st.text}
                  body={tr('上次成功 {success}，上次尝试 {attempt}', { success: relative(f.last_success_at), attempt: relative(f.last_fetched_at) })}
                />
              {/if}
              <div class="formgrid">
                <Field id="ef-title" label={tr('标题')} hint={tr('留空则使用 Feed 自带的标题')}>
                  <input class="input" id="ef-title" name="title" maxlength="300" placeholder={f.source_title} bind:value={ed.title} />
                </Field>
                <Field id="ef-folder" label={trc('field', '文件夹')}><Dropdown id="ef-folder" options={folderOptions()} bind:value={ed.folder} /></Field>
                <Field id="ef-net" label={tr('网络')}><Dropdown id="ef-net" options={networkOptions()} bind:value={ed.net} /></Field>
                <Field id="ef-interval" label={tr('抓取间隔')} hint={tr('0 表示按更新频率自适应')} error={v.errors['ef-interval']}>
                  <NumInput id="ef-interval" unit={tr('分钟')} min="0" max="1440" bind:value={ed.interval} />
                </Field>
              </div>
              <label class="check"
                ><input type="checkbox" role="switch" class="switch" name="enabled" bind:checked={ed.enabled} /><span class="check__text"
                  ><span class="check__label">{tr('启用抓取')}</span>{#if !f.enabled}<span class="check__hint">{tr('恢复启用会清除自动暂停并立即抓取')}</span>{/if}</span
                ></label
              >
              <div class="formactions">
                <button
                  type="button"
                  class="btn btn--danger"
                  aria-haspopup="dialog"
                  aria-expanded={confirmer.open(`unsub${f.id}`)}
                  onclick={(ev) => unsubscribe(ev.currentTarget, f)}>{tr('退订')}</button
                >
                <span class="spacer"></span>
                <button type="button" class="btn" onclick={() => edit(null)}>{tr('取消')}</button>
                <button class="btn btn--primary" class:is-busy={saving} aria-busy={saving || undefined}>{tr('保存')}</button>
              </div>
            </form>
          {/if}
        </li>
      {/each}
    {/each}
  </ul>
{:else}
  <div class="empty empty--inline">
    <Icon id="search" cls="empty__icon" />
    <p class="empty__title">{problemsOnly && !query.trim() ? tr('没有出错或已停用的订阅') : tr('没有匹配的订阅')}</p>
  </div>
{/if}
