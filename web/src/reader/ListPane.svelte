<script lang="ts">
  // The article list of the current scope: header (title, view switch, reload, mark all, feed health),
  // then skeleton / error / empty states or the day-grouped entries.
  import type { EntrySummary, Feed, View } from '../lib/api/types';
  import { errorText } from '../lib/errors';
  import { dayLabel, iso, listTime, num, relative } from '../lib/format';
  import { tr } from '../lib/i18n.svelte';
  import { data } from '../lib/stores/data.svelte';
  import { entries, type Scope } from '../lib/stores/entries.svelte';
  import { shell } from '../lib/stores/shell.svelte';
  import { announce, confirmer, toast } from '../lib/ui.svelte';
  import Icon from '../ui/Icon.svelte';
  import IconButton from '../ui/IconButton.svelte';
  import Notice from '../ui/Notice.svelte';
  import Status from '../ui/Status.svelte';
  import { feedStatus, refreshFeed } from './status';

  let {
    scope,
    title,
    count,
    entryId,
    navOpen,
    reloading,
    markBtn = $bindable(),
    menuBtn = $bindable(),
    onmenu,
    onreload,
    onmarkall,
    setView,
    entryHref,
  }: {
    scope: Scope;
    title: string;
    count: number;
    entryId: number | null;
    navOpen: boolean;
    reloading: boolean;
    markBtn?: HTMLButtonElement;
    menuBtn?: HTMLButtonElement;
    onmenu: () => void;
    onreload: () => void;
    onmarkall: () => void;
    setView: (v: View) => void;
    entryHref: (id: number) => string;
  } = $props();

  let header = $state<HTMLElement>();
  let pane = $state<HTMLElement>();
  let busyFeed = $state(false);
  const feed = $derived(scope.feedId != null ? data.feedById.get(scope.feedId) : undefined);

  // the day labels stick under the list header, whatever height the header has
  $effect(() => {
    if (!header || !pane) return;
    const p = pane;
    const ro = new ResizeObserver(([e]) => p.style.setProperty('--listbar-h', `${e!.borderBoxSize[0]!.blockSize}px`));
    ro.observe(header);
    return () => ro.disconnect();
  });

  async function feedAction(f: Feed, resume: boolean): Promise<void> {
    if (busyFeed) return;
    busyFeed = true;
    if (await refreshFeed(f, resume)) onreload();
    busyFeed = false;
  }

  async function quick(e: EntrySummary, star: boolean): Promise<void> {
    try {
      if (star) {
        await entries.setStarred(e.id, !e.starred);
        announce(e.starred ? tr('已加星标') : tr('已取消星标'));
      } else {
        await entries.setRead(e.id, !e.read);
        announce(e.read ? tr('已标为已读') : tr('已标为未读'));
      }
    } catch (err) {
      toast(errorText(err));
    }
  }
  const subject = (e: EntrySummary): string => e.title || tr('无标题');
  const SK = [0, 1, 2, 3, 4, 5, 6];
</script>

<section class="pane pane--list" aria-label={tr('文章列表')} bind:this={pane}>
  <header class="listbar" bind:this={header}>
    <div class="listbar__row">
      <IconButton
        icon="menu"
        label={tr('打开导航')}
        cls="menu-btn"
        aria-controls="nav-pane"
        aria-expanded={navOpen}
        bind:el={menuBtn}
        onclick={onmenu}
      />
      <div class="listbar__title">
        <h1 dir="auto">{title}</h1>
        {#if scope.view !== 'starred' && count}
          <span class="listbar__count"><span class="sr">{tr('，')}</span>{num(count)}<span class="sr">{tr(' 篇未读')}</span></span>
        {/if}
      </div>
      <div class="listbar__tools">
        {#if scope.view !== 'starred'}
          <div class="seg" role="group" aria-label={tr('显示')}>
            {#each [['unread', '未读'], ['all', '全部']] as const as [v, label] (v)}
              <button type="button" class="seg__item" aria-pressed={scope.view === v} onclick={() => setView(v)}>{tr(label)}</button>
            {/each}
          </div>
        {/if}
        <IconButton icon="refresh" label={tr('刷新列表')} key="r" busy={reloading} onclick={onreload} />
        {#if scope.view !== 'starred'}
          <IconButton
            icon="check-all"
            label={tr('全部标为已读')}
            key="Shift+A"
            bind:el={markBtn}
            aria-haspopup="dialog"
            aria-expanded={confirmer.open('markall')}
            aria-controls={confirmer.open('markall') ? 'pop' : undefined}
            disabled={!count}
            onclick={onmarkall}
          />
        {/if}
      </div>
    </div>
    {#if feed}
      <div class="feedstatus feedstatus--{feedStatus(feed).kind}">
        <div class="feedstatus__line">
          <Status {feed} />
          {#if feed.enabled}<span class="feedstatus__next">{tr('下次 {time}', { time: relative(feed.next_fetch_at) })}</span>{/if}
        </div>
        <div class="feedstatus__actions">
          {#if feed.enabled}
            <button
              type="button"
              class="btn btn--sm"
              class:is-busy={busyFeed}
              aria-busy={busyFeed || undefined}
              aria-disabled={busyFeed || undefined}
              onclick={() => feedAction(feed, false)}><Icon id="refresh" /><span class="btn__label">{tr('立即刷新')}</span></button
            >
          {:else}
            <button
              type="button"
              class="btn btn--sm btn--primary"
              class:is-busy={busyFeed}
              aria-busy={busyFeed || undefined}
              onclick={() => feedAction(feed, true)}>{tr('恢复抓取')}</button
            >
          {/if}
          <a class="btn btn--sm" href="/settings/feeds?edit={feed.id}">{tr('编辑订阅')}</a>
        </div>
      </div>
    {/if}
  </header>

  {#if entries.error}
    <div class="listerror">
      <Notice kind="danger" role="alert" title={tr('无法加载文章列表')} body={entries.error} />
      <button type="button" class="btn btn--sm" onclick={onreload}><Icon id="refresh" /><span class="btn__label">{tr('重试')}</span></button>
    </div>
  {:else if entries.loading && !entries.items.length}
    <p class="sr" role="status">{tr('加载中…')}</p>
    <div class="skeletons" aria-hidden="true">
      {#each SK as i (i)}
        <div class="skeleton-row"><span class="skeleton"></span><span class="skeleton skeleton--title"></span><span class="skeleton"></span></div>
      {/each}
    </div>
  {:else if !data.feeds.length}
    <div class="empty">
      <Icon id="rss" cls="empty__icon" />
      <h2 class="empty__title">{tr('还没有订阅')}</h2>
      <p class="empty__body">{tr('添加 Feed 地址、网站首页或 GitHub 仓库，也可以从其他阅读器导入 OPML。')}</p>
      <div class="empty__actions">
        <button type="button" class="btn btn--primary" onclick={() => shell.open('add')}
          ><Icon id="plus" /><span class="btn__label">{tr('添加订阅')}</span></button
        >
        <a class="btn" href="/settings/opml">{tr('导入 OPML')}</a>
      </div>
    </div>
  {:else if !entries.items.length}
    {@const unread = scope.view === 'unread'}
    <div class="empty">
      <Icon id={unread ? 'check-circle' : 'inbox'} cls="empty__icon" />
      <h2 class="empty__title">{unread ? tr('没有未读文章') : tr('没有文章')}</h2>
      {#if unread}
        <p class="empty__body">{tr('新文章抓取后会出现在这里。')}</p>
        <div class="empty__actions"><button type="button" class="btn" onclick={() => setView('all')}>{tr('查看全部文章')}</button></div>
      {/if}
    </div>
  {:else}
    <ol class="entries" aria-label={tr('文章')}>
      {#each entries.items as e, i (e.id)}
        {@const day = dayLabel(e.sort_at)}
        {#if i === 0 || day !== dayLabel(entries.items[i - 1]!.sort_at)}<li class="daygroup" aria-hidden="true">{day}</li>{/if}
        {@const f = data.feedById.get(e.feed_id)}
        <li class="entry" class:is-read={e.read} class:is-selected={entryId === e.id || entries.selectedId === e.id} id="entry-{e.id}">
          <a class="entry__link" href={entryHref(e.id)} aria-current={entryId === e.id || undefined}>
            <span class="entry__dot" aria-hidden="true"></span>
            <span class="entry__top"
              ><span class="entry__feed" dir="auto">{f?.title ?? ''}</span><Icon id="star" cls="entry__star{e.starred ? '' : ' is-off'}" />{#if e.starred}<span
                  class="sr">{tr('已加星标')}</span
                >{/if}<time class="entry__time" datetime={iso(e.sort_at)}>{listTime(e.sort_at)}</time></span
            >
            <span class="entry__title" dir="auto"
              >{#if !e.read}<span class="sr">{tr('未读：')}</span>{/if}{#if e.title}{e.title}{:else}<span class="entry__untitled">{tr('（无标题）')}</span
                >{/if}</span
            >
            {#if e.summary_text}<span class="entry__summary" dir="auto">{e.summary_text}</span>{/if}
          </a>
          <span class="entry__quick">
            <IconButton
              icon="star"
              label={tr('星标：{title}', { title: subject(e) })}
              cls={e.starred ? 'is-on' : ''}
              aria-pressed={e.starred}
              onclick={() => quick(e, true)}
            />
            <IconButton
              icon={e.read ? 'unread' : 'check'}
              label={tr(e.read ? '标为未读：{title}' : '标为已读：{title}', { title: subject(e) })}
              onclick={() => quick(e, false)}
            />
          </span>
        </li>
      {/each}
    </ol>
    <div class="listend">
      {#if entries.next}
        <button type="button" class="act" class:is-busy={entries.loading} onclick={() => entries.more()}>{tr('加载更多')}</button>
      {:else}
        <p>{tr('没有更早的文章')}</p>
      {/if}
    </div>
  {/if}
</section>

