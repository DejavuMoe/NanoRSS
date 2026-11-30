<script lang="ts">
  import { apiText, errorMessage } from '../../lib/api/client';
  import type { ImportStats } from '../../lib/api/types';
  import { data } from '../../lib/stores/data.svelte';

  const MAX_BYTES = 2 * 1024 * 1024;

  let files = $state<FileList | null>(null);
  let busy = $state(false);
  let stats = $state<ImportStats | null>(null);
  let error = $state<string | null>(null);

  async function upload(e: SubmitEvent): Promise<void> {
    e.preventDefault();
    const file = files?.[0];
    if (!file) return;
    error = null;
    stats = null;
    if (file.size > MAX_BYTES) {
      error = '文件超过 2 MiB';
      return;
    }
    busy = true;
    try {
      stats = await apiText<ImportStats>('/opml/import', await file.text(), 'text/x-opml');
      await data.loadAll();
    } catch (err) {
      error = errorMessage(err);
    } finally {
      busy = false;
    }
  }
</script>

<section class="card stack">
  <h2>导入</h2>
  <form class="stack" onsubmit={upload}>
    <label>
      OPML 文件（UTF-8，最大 2 MiB）
      <input type="file" accept=".opml,.xml,text/x-opml,application/xml,text/xml" bind:files required />
    </label>
    <button class="primary" disabled={busy || !files?.length}>{busy ? '导入中…' : '导入'}</button>
  </form>
  <p class="hint">已存在的订阅会被跳过；导入的订阅会在后台陆续抓取。文件夹按 OPML 中最近的分类创建。</p>
  {#if error}<p class="banner error" role="alert">{error}</p>{/if}
  {#if stats}
    <p class="banner ok" role="status">
      新增 {stats.imported} 个，已存在 {stats.existing} 个{stats.failed.length ? `，失败 ${stats.failed.length} 个` : ''}。
    </p>
    {#if stats.failed.length}
      <ul class="failed">
        {#each stats.failed as f (f.url)}<li><code>{f.url}</code> — {f.error}</li>{/each}
      </ul>
    {/if}
  {/if}
</section>

<section class="card stack">
  <h2>导出</h2>
  <p>导出所有订阅及文件夹结构，可导入任何支持 OPML 的阅读器。</p>
  <a class="button" href="/api/v1/opml/export" download>下载 OPML</a>
</section>

<style>
  h2 {
    margin: 0;
    font-size: 1.05rem;
  }
  .failed {
    font-size: 0.85rem;
    overflow-wrap: anywhere;
  }
  section + section {
    margin-top: 1rem;
  }
  .button {
    align-self: flex-start;
  }
</style>
