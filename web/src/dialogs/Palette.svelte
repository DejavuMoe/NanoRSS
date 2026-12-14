<script lang="ts">
  // Command palette (Ctrl/⌘+K): what the reader can already do, plus feeds and folders as jump targets.
  // No article full-text search: the backend has no search API.
  import { tick } from 'svelte';
  import type { Feed } from '../lib/api/types';
  import { tr } from '../lib/i18n.svelte';
  import { phone, router } from '../lib/router.svelte';
  import { data } from '../lib/stores/data.svelte';
  import { shell } from '../lib/stores/shell.svelte';
  import { applyTheme, NEXT_THEME, theme, THEME_ICON, type Theme } from '../lib/theme.svelte';
  import Icon from '../ui/Icon.svelte';
  import Keys from '../ui/Keys.svelte';
  import Modal from '../ui/Modal.svelte';
  import FeedIcon from '../ui/FeedIcon.svelte';

  type Cmd = ({ icon: string; feed?: never } | { feed: Feed; icon?: never }) & {
    group: string;
    label: string;
    meta?: string;
    keys?: string[];
    run: () => void;
  };

  /** The command names the theme it switches to, not the one in use. */
  const SWITCH_TO: Record<Theme, string> = { light: '切换到浅色主题', dark: '切换到深色主题', system: '改为跟随系统主题' };

  let opened = $state(false);
  let q = $state('');
  let active = $state(0);
  let input = $state<HTMLInputElement>();
  let list = $state<HTMLElement>();
  const open = $derived(shell.dialog === 'command');

  $effect(() => {
    if (open) {
      opened = true;
      q = '';
      active = 0;
    }
  });

  const go = (to: string): void => {
    shell.close();
    router.navigate(to);
  };
  // the palette closes (and gives the focus back) first; what the command does next may move the focus itself
  const then = (fn: () => void): (() => void) => () => {
    shell.close();
    void tick().then(fn);
  };

  const commands = $derived.by((): Cmd[] => {
    const r = shell.reader;
    const next = NEXT_THEME[theme.current];
    const act = tr('操作');
    const to = tr('转到');
    const all: (Cmd | false)[] = [
      { group: act, icon: 'plus', label: tr('添加订阅'), run: () => shell.open('add') },
      !!r?.canMarkAll() && { group: act, icon: 'check-all', label: tr('全部标为已读'), keys: ['Shift+A'], run: then(r.markAll) },
      !!r && { group: act, icon: 'refresh', label: tr('刷新列表'), keys: ['r'], run: then(r.reload) },
      !!r?.hasEntry() && {
        group: act,
        icon: 'focus',
        label: r.zen() ? tr('退出专注阅读') : tr('专注阅读'),
        keys: ['f'],
        run: then(r.toggleZen),
      },
      {
        group: act,
        icon: THEME_ICON[next],
        label: tr(SWITCH_TO[next]),
        run: then(() => applyTheme(next)),
      },
      { group: act, icon: 'keyboard', label: tr('键盘快捷键'), keys: ['?'], run: () => shell.open('help') },
      { group: to, icon: 'inbox', label: tr('未读'), keys: ['g u'], run: () => go('/unread') },
      { group: to, icon: 'list', label: tr('全部'), keys: ['g a'], run: () => go('/all') },
      { group: to, icon: 'star', label: tr('星标'), keys: ['g s'], run: () => go('/starred') },
      { group: to, icon: 'settings', label: tr('设置'), run: () => go(phone() ? '/settings' : '/settings/feeds') },
      !!data.problems.length && { group: to, icon: 'alert', label: tr('异常订阅'), run: () => go('/settings/feeds?status=problems') },
      ...data.folders.map(
        (fo): Cmd => ({
          group: tr('文件夹'),
          icon: 'folder',
          label: fo.name,
          meta: tr('{n} 个订阅', { n: data.feedsIn(fo.id).length }),
          run: () => go(`/folder/${fo.id}`),
        }),
      ),
      ...data.feeds.map(
        (f): Cmd => ({
          group: tr('订阅'),
          feed: f,
          label: f.title,
          meta: data.feedUnread[f.id] ? tr('{n} 篇未读', { n: data.feedUnread[f.id] }) : '',
          run: () => go(`/feed/${f.id}`),
        }),
      ),
    ];
    const needle = q.trim().toLowerCase();
    return all.filter((c): c is Cmd => !!c && (!needle || c.label.toLowerCase().includes(needle)));
  });
  const groups = $derived.by(() => {
    const out: { name: string; items: [Cmd, number][] }[] = [];
    commands.forEach((c, i) => {
      if (out.at(-1)?.name !== c.group) out.push({ name: c.group, items: [] });
      out.at(-1)!.items.push([c, i]);
    });
    return out;
  });
  $effect(() => {
    if (opened && active >= commands.length) active = Math.max(0, commands.length - 1);
  });

  function run(i: number): void {
    commands[i]?.run();
  }
  function keys(ev: KeyboardEvent): void {
    if (ev.isComposing) return;
    const n = commands.length;
    if (ev.key === 'Enter') run(active);
    else if ((ev.key === 'ArrowDown' || ev.key === 'ArrowUp') && n) {
      active = (active + (ev.key === 'ArrowDown' ? 1 : -1) + n) % n;
      queueMicrotask(() => list?.querySelector(`#cmd-opt-${active}`)?.scrollIntoView({ block: 'nearest' }));
    } else return;
    ev.preventDefault();
  }
</script>

<Modal {open} cls="palette" label={tr('搜索或跳转')} onclose={() => shell.close()} onopen={() => input?.focus()}>
  {#if open || opened}
    <div class="palette__search">
      <Icon id="search" />
      <input
        id="cmd-input"
        class="palette__input"
        type="text"
        role="combobox"
        aria-label={tr('搜索或跳转')}
        aria-expanded="true"
        aria-controls="cmd-list"
        aria-autocomplete="list"
        aria-activedescendant={commands.length ? `cmd-opt-${active}` : undefined}
        placeholder={tr('搜索订阅、文件夹或命令')}
        autocomplete="off"
        spellcheck="false"
        bind:this={input}
        bind:value={q}
        oninput={() => (active = 0)}
        onkeydown={keys}
      /><kbd>Esc</kbd>
    </div>
    <div class="palette__list" id="cmd-list" role="listbox" aria-label={tr('结果')} bind:this={list}>
      {#each groups as g (g.name)}
        <div class="palette__group" role="group" aria-labelledby="cmd-g{g.items[0]![1]}">
          <div class="palette__label" id="cmd-g{g.items[0]![1]}">{g.name}</div>
          {#each g.items as [c, i] (i)}
            <!-- options are chosen by pointer here; keys stay on the combobox input -->
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <div
              class="palette__item"
              role="option"
              id="cmd-opt-{i}"
              tabindex="-1"
              aria-selected={i === active}
              onclick={() => run(i)}
              onpointermove={() => (active = i)}
            >
              {#if c.feed}<FeedIcon feed={c.feed} />{:else}<Icon id={c.icon} />{/if}
              <span class="palette__text" dir="auto">{c.label}</span>
              {#if c.meta}<span class="palette__meta">{c.meta}</span>{/if}
              {#if c.keys}<span class="palette__keys"><Keys keys={c.keys} /></span>{/if}
            </div>
          {/each}
        </div>
      {:else}
        <p class="palette__empty">{tr('没有匹配的订阅或命令')}</p>
      {/each}
    </div>
    <div class="palette__foot">
      <span><kbd>↑</kbd><kbd>↓</kbd>{tr('选择')}</span><span><kbd>Enter</kbd>{tr('执行')}</span><span><kbd>Esc</kbd>{tr('关闭')}</span>
    </div>
  {/if}
</Modal>

<svelte:window
  onkeydown={(ev) => {
    if ((ev.ctrlKey || ev.metaKey) && !ev.altKey && ev.key.toLowerCase() === 'k' && !ev.isComposing) {
      ev.preventDefault();
      if (open) shell.close();
      else if (!shell.dialog) shell.open('command');
    }
  }}
/>
