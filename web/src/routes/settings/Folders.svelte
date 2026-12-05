<script lang="ts">
  import { tick } from 'svelte';
  import { api, sessionEpoch } from '../../lib/api/client';
  import type { Folder } from '../../lib/api/types';
  import { errorText } from '../../lib/errors';
  import { tr } from '../../lib/i18n.svelte';
  import { optimistic } from '../../lib/model/async.ts';
  import { data } from '../../lib/stores/data.svelte';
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

  async function run(fn: () => Promise<unknown>): Promise<boolean> {
    try {
      await fn();
      return epoch === sessionEpoch;
    } catch (e) {
      if (epoch === sessionEpoch) toast(errorText(e));
      return false;
    } finally {
      if (epoch === sessionEpoch) await data.loadFolders();
    }
  }
  function create(ev: SubmitEvent): void {
    ev.preventDefault();
    if (!v.check(form)) return;
    void creating.run(async () => {
      try {
        await api<Folder>('POST', '/folders', { name: name.trim() });
        name = '';
        v.reset();
        if (epoch === sessionEpoch) await data.loadFolders();
      } catch (e) {
        v.fail('new-folder', errorText(e));
      }
    });
  }
  function startRename(f: Folder): void {
    renaming = f.id;
    newName = f.name;
    nameMissing = false;
    void tick().then(() => document.getElementById(`rn-${f.id}`)?.focus());
  }
  async function stopRename(f: Folder, save: boolean): Promise<void> {
    const to = newName.trim();
    // saving an empty name is not a way to cancel: the field says so and keeps the focus
    if (save && !to) {
      nameMissing = true;
      document.getElementById(`rn-${f.id}`)?.focus();
      announce(tr('请填写{label}', { label: tr('名称') }), 400);
      return;
    }
    if (save && to !== f.name) {
      if (!(await run(() => api<Folder>('PATCH', `/folders/${f.id}`, { name: to })))) return;
    }
    renaming = null;
    await tick();
    document.querySelector<HTMLElement>(`[data-rename="${f.id}"]`)?.focus();
  }
  // The list moves at once. The whole order is saved in one request (all of it or none), the newest order only;
  // if it cannot be saved the list goes back to the order the server last confirmed.
  const reorder = optimistic<Folder[]>({
    read: () => data.folders,
    write: (list) => { if (epoch === sessionEpoch) data.folders = list; },
    save: (list) => epoch === sessionEpoch ? api('PUT', '/folders/order', { ids: list.map((f) => f.id) }) : Promise.resolve(list),
    failed: (e) => { if (epoch === sessionEpoch) toast(errorText(e)); },
  });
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
    await data.loadFeeds();
    announce(tr('已删除文件夹 {name}', { name: f.name }));
    const n = data.folders[Math.min(i, data.folders.length - 1)];
    await tick();
    document.querySelector<HTMLElement>(n ? `[data-del="${n.id}"]` : '#new-folder')?.focus();
  }
</script>

<PageHead title={tr('文件夹')} desc={tr('按文件夹整理和阅读订阅；整个文件夹也可以加入公开页面')} />
<form method="post" novalidate class="inlineform" bind:this={form} use:v.attach onsubmit={create}>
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
              bind:value={newName}
              oninput={() => (nameMissing = false)}
              onkeydown={(ev) => {
                if (ev.key === 'Escape') {
                  ev.preventDefault();
                  void stopRename(f, false);
                }
              }}
            />
            <button class="btn btn--sm btn--primary">{tr('保存')}</button>
            <button type="button" class="btn btn--sm" onclick={() => stopRename(f, false)}>{tr('取消')}</button>
          </form>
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
