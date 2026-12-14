<script lang="ts">
  // What can be done to the picked subscriptions at once: one toolbar docked at the bottom of the page. Results are
  // said in the bar's own text. Unsubscribing many is confirmed in place, like one subscription or a folder: the
  // button turns into Cancel / Confirm over its neighbours, and the bar's text keeps saying how many are picked.
  import { api, sessionEpoch } from '../../lib/api/client';
  import type { Feed } from '../../lib/api/types';
  import { errorText } from '../../lib/errors';
  import { tr } from '../../lib/i18n.svelte';
  import { folderId, network } from '../../lib/model/feeds.ts';
  import { begin, bulkRunning, busy, IDLE, type BulkAction, type BulkOp } from '../../lib/model/ops.ts';
  import { folderOptions, networkOptions } from '../../lib/options';
  import { data } from '../../lib/stores/data.svelte';
  import { announce, flash, flashes } from '../../lib/ui.svelte';
  import Confirm from '../../ui/Confirm.svelte';
  import Dropdown from '../../ui/Dropdown.svelte';
  import IconButton from '../../ui/IconButton.svelte';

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

  // stopping needs a feed that runs, resuming one that is stopped
  const canPause = $derived(picked.some((f) => f.enabled));
  const canResume = $derived(picked.some((f) => !f.enabled));

  // One request at a time, whichever button started it: while it runs every control of the bar is off, so two
  // answers can never overwrite each other's result line or the feeds list.
  let op = $state<BulkOp>(IDLE);
  async function turn(action: BulkAction, run: () => Promise<void>): Promise<void> {
    const next = begin(op, { is: 'running', action });
    if (!next) return;
    op = next;
    try {
      await run();
    } finally {
      op = IDLE;
    }
  }

  const ids = (): number[] => picked.map((f) => f.id);
  // the bar's text is where a result is said, a failure too: the bar is where the action was taken
  const failed = (e: unknown): void => flash('bulk', tr('操作失败：{error}', { error: errorText(e) }), 5000);
  const bulk = (action: BulkAction, body: Record<string, unknown>, done: (n: number) => string): Promise<void> =>
    turn(action, async () => {
      const epoch = sessionEpoch;
      const sent = ids();
      try {
        const feeds = await api<Feed[]>('PATCH', '/feeds/bulk', { ids: sent, ...body });
        if (epoch !== sessionEpoch) return;
        data.putFeeds(feeds);
        if (body.enabled === true || 'proxy_mode' in body) data.watchFetches();
        flash('bulk', done(feeds.length), 3200);
      } catch (e) {
        if (epoch === sessionEpoch) failed(e);
      }
    });
  const moveTo = (value: string): Promise<void> =>
    bulk('move', { folder_id: folderId(value) }, (n) =>
      tr('已将 {n} 个订阅移到「{name}」', { n, name: value ? (data.folderById.get(Number(value))?.name ?? '') : tr('未分类') }),
    );
  const setNetwork = (value: string): Promise<void> => bulk('network', network(value), (n) => tr('已更新 {n} 个订阅的网络', { n }));
  const setEnabled = (on: boolean): Promise<void> =>
    bulk(on ? 'resume' : 'pause', { enabled: on }, (n) => (on ? tr('已恢复 {n} 个订阅，正在抓取', { n }) : tr('已停用 {n} 个订阅', { n })));
  const bulkRefresh = (): Promise<void> =>
    turn('refresh', async () => {
      const epoch = sessionEpoch;
      try {
        // the server says how many it queued (a paused feed is not); the selection may have changed meanwhile
        const { scheduled } = await api<{ scheduled: number }>('POST', '/feeds/bulk/refresh', { ids: ids() });
        if (epoch !== sessionEpoch) return;
        if (scheduled) data.watchFetches();
        flash('bulk', tr('已将 {n} 个订阅加入抓取队列', { n: scheduled }), 3200);
      } catch (e) {
        if (epoch === sessionEpoch) failed(e);
      }
    });

  const unsubscribe = (): Promise<void> =>
    turn('delete', async () => {
      const gone = picked;
      if (!gone.length) return;
      const epoch = sessionEpoch;
      try {
        await api('POST', '/feeds/bulk/delete', { ids: gone.map((f) => f.id) });
        if (epoch !== sessionEpoch) return;
        data.removeFeeds(gone);
        void data.loadCounters();
        ongone(gone);
        announce(tr('已退订 {n} 个订阅，文章已删除', { n: gone.length }));
      } catch (e) {
        if (epoch === sessionEpoch) failed(e);
      }
    });
</script>

{#if picked.length}
  <!-- one toolbar: what is picked, then three groups (organise, fetching, remove); two rows only when narrow -->
  <div class="bulkdock">
    <div class="bulkbar" role="region" aria-label={tr('批量操作')}>
      <span class="bulkbar__text">{flashes.bulk ?? tr('已选 {n} 个订阅', { n: picked.length })}</span>
      <div class="bulkbar__acts">
        <span class="sr" id="bulk-move-label">{tr('移到文件夹')}</span>
        <Dropdown id="bulk-move" cls="dd--menu" menuLabel={tr('移到文件夹')} options={folderOptions()} disabled={busy(op)} onchange={moveTo} />
        <span class="sr" id="bulk-net-label">{tr('网络')}</span>
        <Dropdown id="bulk-net" cls="dd--menu" menuLabel={tr('网络')} options={networkOptions()} disabled={busy(op)} onchange={setNetwork} />
        <span class="bulkbar__sep" aria-hidden="true"></span>
        <button type="button" class="btn btn--sm btn--quiet" aria-disabled={!canPause || busy(op) || undefined} onclick={() => canPause && setEnabled(false)}
          >{tr('停用抓取')}</button
        >
        <button type="button" class="btn btn--sm btn--quiet" aria-disabled={!canResume || busy(op) || undefined} onclick={() => canResume && setEnabled(true)}
          >{tr('恢复抓取')}</button
        >
        <button type="button" class="btn btn--sm btn--quiet" aria-busy={bulkRunning(op, 'refresh') || undefined} aria-disabled={(busy(op) && !bulkRunning(op, 'refresh')) || undefined} onclick={bulkRefresh}
          >{tr('立即刷新')}</button
        >
        <span class="bulkbar__sep" aria-hidden="true"></span>
        <Confirm
          key="bulk-unsub"
          cls="btn btn--sm btn--quiet btn--danger"
          confirm={tr('确认退订')}
          disabled={busy(op) && !bulkRunning(op, 'delete')}
          note={tr('{n} 个订阅的文章和阅读记录会一并删除', { n: picked.length })}
          run={unsubscribe}>{tr('退订')}</Confirm
        >
      </div>
      <IconButton icon="x" label={tr('取消选择')} cls="bulkbar__close" onclick={onclear} />
    </div>
  </div>
{/if}
