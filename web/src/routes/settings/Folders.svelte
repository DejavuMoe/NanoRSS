<script lang="ts">
  import { tick } from 'svelte';
  import { api, sessionEpoch } from '../../lib/api/client';
  import type { Folder } from '../../lib/api/types';
  import { errorText } from '../../lib/errors';
  import { tr } from '../../lib/i18n.svelte';
  import { latest, optimistic } from '../../lib/model/async.ts';
  import { withKey, withoutKey } from '../../lib/model/ops.ts';
  import { data } from '../../lib/stores/data.svelte';
  import { pruneFolder } from '../../lib/stores/drafts.svelte';
  import { Task } from '../../lib/task.svelte';
  import { announce, toast } from '../../lib/ui.svelte';
  import { Validator } from '../../lib/validate.svelte';
  import Field from '../../ui/Field.svelte';
  import Icon from '../../ui/Icon.svelte';
  import IconButton from '../../ui/IconButton.svelte';
  import Confirm from '../../ui/Confirm.svelte';
  import PageHead from '../../ui/PageHead.svelte';

  const v = new Validator();
  let form = $state<HTMLFormElement>();
  let name = $state('');
  const creating = new Task();
  let renaming = $state<number | null>(null);
  let newName = $state('');
  let nameMissing = $state(false);

  const epoch = sessionEpoch;
  /** Per-folder in-flight rename guard so cancelling Folder A and renaming Folder B never drops Folder B. */
  let savingRename = $state<ReadonlySet<number>>(new Set());
  /** Only the rename that is still wanted closes the field with its answer (Esc meanwhile wins). */
  const renames = latest();

  async function run(fn: () => Promise<unknown>): Promise<boolean> {
    // the list is about to change on the server: an order still being saved must not be put back over it
    rebase();
    try {
      await fn();
      return epoch === sessionEpoch;
    } catch (e) {
      if (epoch === sessionEpoch) toast(errorText(e));
      return false;
    } finally {
      if (epoch === sessionEpoch) await data.loadFolders().catch(() => {});
    }
  }
  function create(ev: SubmitEvent): void {
    ev.preventDefault();
    if (!v.check(form)) return;
    void creating.run(async () => {
      rebase();
      try {
        await api<Folder>('POST', '/folders', { name: name.trim() });
        if (epoch !== sessionEpoch) return;
        name = '';
        v.reset();
        await data.loadFolders().catch(() => {});
      } catch (e) {
        if (epoch === sessionEpoch) v.fail('new-folder', errorText(e));
      }
    });
  }
  function startRename(f: Folder): void {
    renames.cancel();
    renaming = f.id;
    newName = f.name;
    nameMissing = false;
    void tick().then(() => document.getElementById(`rn-${f.id}`)?.focus());
  }
  async function stopRename(f: Folder, save: boolean): Promise<void> {
    if (!save) {
      // Esc or Cancel: a save still on its way may land, but it no longer closes anything
      renames.cancel();
      return closeRename(f);
    }
    const to = newName.trim();
    // saving an empty name is not a way to cancel: the field says so and keeps the focus
    if (!to) {
      nameMissing = true;
      document.getElementById(`rn-${f.id}`)?.focus();
      announce(tr('请填写{label}', { label: tr('名称') }), 400);
      return;
    }
    if (to === f.name) return closeRename(f);
    if (savingRename.has(f.id)) return;
    savingRename = withKey(savingRename, f.id);
    const current = renames.begin();
    try {
      const ok = await run(() => api<Folder>('PATCH', `/folders/${f.id}`, { name: to }));
      if (ok && current()) await closeRename(f);
    } finally {
      savingRename = withoutKey(savingRename, f.id);
    }
  }
  async function closeRename(f: Folder): Promise<void> {
    if (renaming !== f.id) return;
    renaming = null;
    nameMissing = false;
    await tick();
    document.querySelector<HTMLElement>(`[data-rename="${f.id}"]`)?.focus();
  }
  // The list moves at once. The whole order is saved in one request (all of it or none), the newest order only;
  // if it cannot be saved the list goes back to the order the server last confirmed. Creating, renaming or
  // deleting a folder starts over from what the server says (`rebase`): an order saved before that is not put
  // back over the new list, whatever its answer.
  let orders = 0;
  function reorderer() {
    const mine = ++orders;
    const live = (): boolean => epoch === sessionEpoch && mine === orders;
    return optimistic<Folder[]>({
      read: () => data.folders,
      write: (list) => {
        if (live()) data.folders = list;
      },
      save: async (list) => {
        if (epoch !== sessionEpoch) return list;
        const got = await api<Folder[]>('PUT', '/folders/order', { ids: list.map((f) => f.id) });
        // an order that was overtaken by a change of the list: read the list as it is now
        if (!live() && epoch === sessionEpoch) void data.loadFolders().catch(() => {});
        return got;
      },
      failed: (e) => {
        if (epoch === sessionEpoch) toast(errorText(e));
      },
    });
  }
  let reorder = reorderer();
  function rebase(): void {
    reorder = reorderer();
  }
  function move(i: number, d: -1 | 1, el: HTMLButtonElement): void {
    const list = [...data.folders];
    list.splice(i + d, 0, ...list.splice(i, 1));
    void reorder(list);
    // the row moved with its button; at either end that button is now disabled, its neighbour is not
    void tick().then(() => ((el.disabled ? (d < 0 ? el.nextElementSibling : el.previousElementSibling) : el) as HTMLElement | null)?.focus());
  }
  // The row going away is the result; nothing else is said on screen.
  async function remove(f: Folder, i: number): Promise<void> {
    if (!(await run(() => api('DELETE', `/folders/${f.id}`))) || epoch !== sessionEpoch) return;
    // an unsaved public page form no longer ticks it: its id may be handed out again
    pruneFolder(f.id);
    if (renaming === f.id) renaming = null;
    await data.loadFeeds().catch(() => {});
    announce(tr('已删除文件夹 {name}', { name: f.name }));
    const n = data.folders[Math.min(i, data.folders.length - 1)];
    await tick();
    document.querySelector<HTMLElement>(n ? `[data-del="${n.id}"]` : '#new-folder')?.focus();
  }
</script>

<PageHead title={tr('文件夹')} desc={tr('按文件夹整理和阅读订阅；整个文件夹也可以加入公开页面')} />
<form method="post" novalidate class="inlineform" bind:this={form} {@attach v.attach} onsubmit={create}>
  <Field id="new-folder" label={tr('新建文件夹')} error={v.errors['new-folder']}>
    <div class="inlinerow">
      <input class="input" id="new-folder" name="name" maxlength="100" required bind:value={name} />
      <button class="btn btn--primary" aria-busy={creating.busy || undefined}
        ><Icon id="plus" /><span class="btn__label">{tr('创建')}</span></button
      >
    </div>
  </Field>
</form>
{#if data.folders.length}
<ul class="table">
  {#each data.folders as f, i (f.id)}
    <li class="table__row table__row--center">
      <div class="table__main">
        {#if renaming === f.id}
          <form
            class="inlinerow"
            onsubmit={(ev) => {
              ev.preventDefault();
              void stopRename(f, true);
            }}
          >
            <input
              class="input input--sm"
              id="rn-{f.id}"
              maxlength="100"
              aria-label={tr('重命名 {name}', { name: f.name })}
              aria-invalid={nameMissing || undefined}
              aria-describedby={nameMissing ? `rn-${f.id}-error` : undefined}
              bind:value={newName}
              oninput={() => (nameMissing = false)}
              onkeydown={(ev) => {
                if (ev.key === 'Escape') {
                  ev.preventDefault();
                  void stopRename(f, false);
                }
              }}
            />
            <button class="btn btn--sm btn--primary" aria-busy={savingRename.has(f.id) || undefined}>{tr('保存')}</button>
            <button type="button" class="btn btn--sm" onclick={() => stopRename(f, false)}>{tr('取消')}</button>
          </form>
          {#if nameMissing}
            <p class="field__error" id="rn-{f.id}-error"><Icon id="alert" /><span>{tr('请填写{label}', { label: tr('名称') })}</span></p>
          {/if}
        {:else}
          <!-- one line: a long name is cut short (its tooltip has all of it), the count keeps its place -->
          <div class="table__title table__title--one">
            <span class="table__lead"><Icon id="folder" /></span><a class="table__name" href="/folder/{f.id}" dir="auto">{f.name}</a><span class="table__meta"
              >{tr('{n} 个订阅', { n: data.feedsIn(f.id).length })}</span
            >
          </div>
        {/if}
      </div>
      <div class="table__actions">
        <IconButton icon="arrow-up" label={tr('上移 {name}', { name: f.name })} disabled={i === 0} onclick={(ev) => move(i, -1, ev.currentTarget)} />
        <IconButton
          icon="arrow-down"
          label={tr('下移 {name}', { name: f.name })}
          disabled={i === data.folders.length - 1}
          onclick={(ev) => move(i, 1, ev.currentTarget)}
        />
        <a
          class="iconbtn"
          href="/settings/feeds?folder={f.id}"
          aria-label={tr('管理 {name} 中的订阅', { name: f.name })}
          data-tip={tr('管理 {name} 中的订阅', { name: f.name })}><Icon id="list" /></a
        >
        <IconButton icon="edit" label={tr('重命名 {name}', { name: f.name })} data-rename={f.id} onclick={() => startRename(f)} />
        <Confirm
          key="fold{f.id}"
          cls="iconbtn iconbtn--danger"
          name={tr('删除 {name}', { name: f.name })}
          confirm={tr('确认删除')}
          note={tr('其中的订阅会变为未分类')}
          data-del={f.id}
          run={() => remove(f, i)}><Icon id="trash" /></Confirm
        >
      </div>
    </li>
  {/each}
</ul>
<p class="page__note">{tr('删除文件夹不会删除其中的订阅，它们会变为未分类')}</p>
{:else}
  <div class="empty empty--inline">
    <Icon id="folder" cls="empty__icon" />
    <p class="empty__title">{tr('还没有文件夹')}</p>
    <p class="empty__body">{tr('新建文件夹后，可以在订阅页把订阅移进去')}</p>
  </div>
{/if}
