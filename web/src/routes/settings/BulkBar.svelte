<script lang="ts">
  // What can be done to the picked subscriptions at once: one toolbar docked at the bottom of the page, and the
  // dialog that confirms unsubscribing many. Results are said in the bar's own text.
  import { api } from '../../lib/api/client';
  import type { Feed } from '../../lib/api/types';
  import { errorText } from '../../lib/errors';
  import { tr } from '../../lib/i18n.svelte';
  import { folderId, network } from '../../lib/model/feeds.ts';
  import { folderOptions, networkOptions } from '../../lib/options';
  import { data } from '../../lib/stores/data.svelte';
  import { Task } from '../../lib/task.svelte';
  import { announce, flash, flashes, toast } from '../../lib/ui.svelte';
  import { Validator } from '../../lib/validate.svelte';
  import Dropdown from '../../ui/Dropdown.svelte';
  import FeedIcon from '../../ui/FeedIcon.svelte';
  import Field from '../../ui/Field.svelte';
  import IconButton from '../../ui/IconButton.svelte';
  import Modal from '../../ui/Modal.svelte';

  let {
    picked,
    onclear,
    ongone,
  }: {
    /** The picked subscriptions that the page shows. */
    picked: Feed[];
    onclear: () => void;
    /** These were unsubscribed: they are gone from the lists already. */
    ongone: (feeds: Feed[]) => void;
  } = $props();

  /** Unsubscribing this many at once asks for the number to be typed. */
  const BULK_GATE = 10;
  // pausing needs a feed that runs, resuming one that is paused
  const canPause = $derived(picked.some((f) => f.enabled));
  const canResume = $derived(picked.some((f) => !f.enabled));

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
        bulkOpen = false;
        void data.loadCounters();
        ongone(gone);
        announce(tr('已退订 {n} 个订阅，文章已删除', { n: gone.length }));
      } catch (e) {
        toast(errorText(e));
      }
    });
  }
</script>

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
        onclick={onclear}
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
