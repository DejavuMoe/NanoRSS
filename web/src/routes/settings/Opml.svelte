<script lang="ts">
  import { apiText } from '../../lib/api/client';
  import type { ImportStats } from '../../lib/api/types';
  import { errorText } from '../../lib/errors';
  import { tr } from '../../lib/i18n.svelte';
  import { data } from '../../lib/stores/data.svelte';
  import Group from '../../ui/Group.svelte';
  import Icon from '../../ui/Icon.svelte';
  import Notice from '../../ui/Notice.svelte';
  import PageHead from '../../ui/PageHead.svelte';
  import Srow from '../../ui/Srow.svelte';

  let busy = $state(false);
  let stats = $state<ImportStats | null>(null);
  let error = $state<string | null>(null);

  let over = $state(false);

  // The same checks whether the file was picked or dropped.
  async function importFile(file: File | undefined): Promise<void> {
    over = false;
    if (!file || busy) return;
    error = null;
    stats = null;
    if (!/\.(opml|xml)$/i.test(file.name)) {
      error = tr('只能导入 .opml 或 .xml 文件');
      return;
    }
    if (file.size > 2 * 1024 * 1024) {
      error = tr('文件超过 2 MiB');
      return;
    }
    busy = true;
    try {
      stats = await apiText<ImportStats>('/opml/import', await file.text(), 'text/x-opml');
      await data.loadAll();
      // the import only queues the new feeds: follow their first fetch
      if (stats.imported) data.watchFetches();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }
  const hasFiles = (ev: DragEvent): boolean => !!ev.dataTransfer?.types.includes('Files');
  const zone = (ev: DragEvent): boolean => !!(ev.target as Element | null)?.closest?.('.dropzone');
  // While this page is open a dropped file never navigates the browser away, wherever it lands.
  function dragover(ev: DragEvent): void {
    if (!hasFiles(ev)) return;
    ev.preventDefault();
    over = zone(ev) && !busy;
    ev.dataTransfer!.dropEffect = over ? 'copy' : 'none';
  }
  function dragleave(ev: DragEvent): void {
    if (!(ev.relatedTarget as Element | null)?.closest?.('.dropzone')) over = false;
  }
  function drop(ev: DragEvent): void {
    if (!hasFiles(ev)) return;
    ev.preventDefault();
    if (zone(ev)) void importFile(ev.dataTransfer?.files[0]);
    else over = false;
  }
</script>

<svelte:document ondragover={dragover} ondragleave={dragleave} ondrop={drop} />

<PageHead title="OPML" desc={tr('从其他阅读器迁入或迁出订阅。')} />
<Group title={tr('导入')} pad note={tr('已存在的订阅会被跳过；导入的订阅会在后台陆续抓取。文件夹按 OPML 中最近的分类创建。')}>
  <label class="dropzone" class:is-drag={over}
    ><Icon id="file-up" cls="dropzone__icon" /><strong>{over ? tr('松开以导入') : tr('选择 OPML 文件，或把文件拖到这里')}</strong><span
      >{#if busy}<span class="spinner" aria-hidden="true"></span>{tr('正在导入…')}{:else}{tr('UTF-8，最大 2 MiB')}{/if}</span
    ><input class="sr" type="file" accept=".opml,.xml,text/x-opml,application/xml,text/xml"
      onchange={(ev) => {
        const input = ev.currentTarget;
        void importFile(input.files?.[0]).then(() => (input.value = ''));
      }}
    /></label
  >
  {#if error}<Notice kind="danger" role="alert" body={error} />{/if}
  {#if stats}
    <Notice
      kind="ok"
      role="status"
      title={tr('新增 {imported} 个，已存在 {existing} 个，失败 {failed} 个。', { imported: stats.imported, existing: stats.existing, failed: stats.failed.length })}
    >
      {#each stats.failed as f (f.url)}<span class="mono">{f.url} — {f.error}</span>{/each}
    </Notice>
  {/if}
</Group>
<Group title={tr('导出')}>
  <Srow label={tr('导出全部订阅')} hint={tr('包含文件夹结构')}>
    <a class="btn" href="/api/v1/opml/export" download><Icon id="download" /><span class="btn__label">{tr('下载 OPML')}</span></a>
  </Srow>
</Group>
