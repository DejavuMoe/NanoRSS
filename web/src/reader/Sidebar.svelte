<script lang="ts">
  // Navigation pane: theme, settings and add beside the brand, views, the folder tree with unread counts, and the
  // problems link at the foot when a feed has one.
  import type { Feed } from '../lib/api/types';
  import { badge } from '../lib/format';
  import { tr } from '../lib/i18n.svelte';
  import { health, type Health } from '../lib/model/feeds.ts';
  import { data } from '../lib/stores/data.svelte';
  import type { Scope } from '../lib/stores/entries.svelte';
  import { shell } from '../lib/stores/shell.svelte';
  import { applyTheme, NEXT_THEME, theme, THEME_ICON, THEME_NAME } from '../lib/theme.svelte';
  import { MOD } from '../lib/ui.svelte';
  import Icon from '../ui/Icon.svelte';
  import IconButton from '../ui/IconButton.svelte';
  import FeedIcon from '../ui/FeedIcon.svelte';

  let { scope }: { scope: Scope } = $props();
  let collapsed = $state<Record<number, boolean>>({});
  const plain = $derived(scope.feedId == null && scope.folderId == null);
  const cur = (on: boolean): 'page' | undefined => (on ? 'page' : undefined);
  const VIEWS = [
    ['unread', 'inbox', '未读'],
    ['all', 'list', '全部'],
    ['starred', 'star', '星标'],
  ] as const;
</script>

{#snippet flag(st: Health['is'])}
  {#if st === 'failed'}<Icon id="alert" cls="navitem__flag navitem__flag--error" /><span class="sr">{tr('（出错）')}</span
    >{:else if st === 'paused' || st === 'disabled'}<Icon id="pause" cls="navitem__flag navitem__flag--paused" /><span class="sr">{tr('（已暂停）')}</span>{/if}
{/snippet}
{#snippet feedItem(f: Feed)}
  {const st = $derived(health(f).is)}
  {const n = $derived(badge(data.feedUnread[f.id]))}
  <!-- with no count to show, the flag stands in the count column, so flags line up with the counts -->
  <li>
    <a class="navitem" href="/feed/{f.id}" aria-current={cur(scope.feedId === f.id)}
      ><FeedIcon feed={f} /><span class="navitem__name" dir="auto">{f.title}</span>{#if n}{@render flag(st)}{/if}<span class="navitem__count"
        >{#if n}{n}{:else}{@render flag(st)}{/if}</span
      ></a
    >
  </li>
{/snippet}

<nav class="sidebar" aria-label={tr('导航')}>
  <div class="sidebar__head">
    <a class="brand" href="/unread"><Icon id="logo" cls="brand__mark" /><span>NanoRSS</span></a>
    <div class="sidebar__tools">
      <IconButton
        icon={THEME_ICON[theme.current]}
        label={tr('主题：{theme}（点击切换）', { theme: tr(THEME_NAME[theme.current]) })}
        onclick={() => applyTheme(NEXT_THEME[theme.current])}
      />
      <!-- a link drawn as an icon button: its name is its tooltip, like the buttons beside it -->
      <a class="iconbtn" href="/settings" aria-label={tr('设置')} data-tip={tr('设置')}><Icon id="settings" /></a>
      <IconButton icon="plus" label={tr('添加订阅')} onclick={() => shell.open('add')} />
    </div>
  </div>
  <button type="button" class="searchbtn" onclick={() => shell.open('command')}
    ><Icon id="search" /><span class="searchbtn__text">{tr('搜索或跳转')}</span><span class="searchbtn__keys"><kbd>{MOD}</kbd><kbd>K</kbd></span></button
  >
  <div class="sidebar__scroll">
    <ul class="navlist">
      {#each VIEWS as [v, ic, label] (v)}
        <li>
          <a class="navitem" href="/{v}" aria-current={cur(plain && scope.view === v)}
            ><Icon id={ic} cls="navitem__icon" /><span class="navitem__name">{tr(label)}</span><span class="navitem__count"
              >{badge(v === 'unread' ? data.unread : v === 'starred' ? data.starred : 0)}</span
            ></a
          >
        </li>
      {/each}
    </ul>
    {#if data.feeds.length}
      <div class="navgroup">
        <h2 class="navgroup__label">{tr('订阅')}</h2>
        <ul class="navlist">
          {#each data.folders as fo (fo.id)}
            {const open = $derived(!collapsed[fo.id])}
            {const kids = $derived(data.feedsIn(fo.id))}
            <li>
              <div class="folder">
                <!-- an empty folder has nothing to open: no twisty, its slot stays so the names line up -->
                {#if kids.length}<button
                  type="button"
                  class="twisty"
                  aria-expanded={open}
                  aria-controls="fold-{fo.id}"
                  aria-label={tr(open ? '折叠 {name}' : '展开 {name}', { name: fo.name })}
                  onclick={() => (collapsed[fo.id] = open)}><Icon id="chevron-right" /></button
                  >{/if}
                <a class="navitem navitem--folder" href="/folder/{fo.id}" aria-current={cur(scope.folderId === fo.id)}
                  ><span class="navitem__name">{fo.name}</span><span class="navitem__count">{badge(data.folderUnread[fo.id])}</span></a
                >
              </div>
              {#if kids.length}
                <ul class="navlist navlist--children" id="fold-{fo.id}" data-collapsed={open ? undefined : ''}>
                  {#each kids as f (f.id)}{@render feedItem(f)}{/each}
                </ul>
              {/if}
            </li>
          {/each}
          {#each data.feedsIn(null) as f (f.id)}{@render feedItem(f)}{/each}
        </ul>
      </div>
    {/if}
  </div>
  {#if data.problems.length}
    <div class="sidebar__foot">
      <a class="sidebar__problems" href="/settings/feeds?status=problems"
        ><Icon id="alert" /><span>{tr('{n} 个订阅异常', { n: data.problems.length })}</span></a
      >
    </div>
  {/if}
</nav>
