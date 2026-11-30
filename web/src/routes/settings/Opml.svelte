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

  async function pick(ev: Event & { currentTarget: HTMLInputElement }): Promise<void> {
    const input = ev.currentTarget;
    const file = input.files?.[0];
    if (!file || busy) return;
    error = null;
    stats = null;
    if (file.size > 2 * 1024 * 1024) {
      error = tr('文件超过 2 MiB');
      return;
    }
    busy = true;
    try {
      stats = await apiText<ImportStats>('/opml/import', await file.text(), 'text/x-opml');
      await data.loadAll();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
      input.value = '';
    }
  }
</script>

<PageHead title="OPML" desc={tr('从其他阅读器迁入或迁出订阅。')} />
<Group title={tr('导入')} pad note={tr('已存在的订阅会被跳过；导入的订阅会在后台陆续抓取。文件夹按 OPML 中最近的分类创建。')}>
  <label class="dropzone"
    ><Icon id="file-up" cls="dropzone__icon" /><strong>{tr('选择 OPML 文件')}</strong><span
      >{#if busy}<span class="spinner" aria-hidden="true"></span>{tr('正在导入…')}{:else}{tr('UTF-8，最大 2 MiB')}{/if}</span
    ><input class="sr" type="file" accept=".opml,.xml,text/x-opml,application/xml,text/xml" onchange={pick} /></label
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
