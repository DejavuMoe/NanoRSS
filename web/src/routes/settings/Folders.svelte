<script lang="ts">
  import { api, errorMessage } from '../../lib/api/client';
  import type { Folder } from '../../lib/api/types';
  import { data } from '../../lib/stores/data.svelte';

  let name = $state('');
  let message = $state<string | null>(null);
  let renaming = $state<number | null>(null);
  let newName = $state('');
  let deleting = $state<number | null>(null);

  async function run(fn: () => Promise<unknown>): Promise<void> {
    message = null;
    try {
      await fn();
    } catch (e) {
      message = errorMessage(e);
    }
    await data.loadFolders();
  }

  function create(e: SubmitEvent): void {
    e.preventDefault();
    void run(async () => {
      await api<Folder>('POST', '/folders', { name });
      name = '';
    });
  }

  function rename(f: Folder): void {
    void run(async () => {
      await api<Folder>('PATCH', `/folders/${f.id}`, { name: newName });
      renaming = null;
    });
  }

  // Swap positions with the neighbour in the given direction.
  function move(i: number, dir: -1 | 1): void {
    const a = data.folders[i];
    const b = data.folders[i + dir];
    if (!a || !b) return;
    void run(async () => {
      const [pa, pb] = a.position === b.position ? [b.position + dir, a.position] : [b.position, a.position];
      await api<Folder>('PATCH', `/folders/${a.id}`, { position: pa });
      await api<Folder>('PATCH', `/folders/${b.id}`, { position: pb });
    });
  }

  function remove(f: Folder): void {
    if (deleting !== f.id) {
      deleting = f.id;
      return;
    }
    deleting = null;
    void run(async () => {
      await api<void>('DELETE', `/folders/${f.id}`);
      await data.loadFeeds();
    });
  }
</script>

<form class="toolbar" onsubmit={create}>
  <label class="grow">
    <span class="sr">新文件夹名称</span>
    <input bind:value={name} placeholder="新文件夹名称" maxlength="100" required />
  </label>
  <button class="primary">创建</button>
</form>

{#if message}<p class="banner error" role="alert">{message}</p>{/if}

<ul class="rows">
  {#each data.folders as f, i (f.id)}
    <li class="row">
      {#if renaming === f.id}
        <form
          class="main toolbar"
          onsubmit={(e) => {
            e.preventDefault();
            rename(f);
          }}
        >
          <label class="grow"><span class="sr">名称</span><input bind:value={newName} maxlength="100" required /></label>
          <button class="small primary">保存</button>
          <button type="button" class="small" onclick={() => (renaming = null)}>取消</button>
        </form>
      {:else}
        <div class="main">
          <a href="/folder/{f.id}">{f.name}</a>
          <small class="muted">{data.feedsIn(f.id).length} 个订阅</small>
        </div>
        <div class="actions">
          <button class="small icon" disabled={i === 0} onclick={() => move(i, -1)} aria-label="上移">↑</button>
          <button class="small icon" disabled={i === data.folders.length - 1} onclick={() => move(i, 1)} aria-label="下移"
            >↓</button
          >
          <button
            class="small"
            onclick={() => {
              renaming = f.id;
              newName = f.name;
            }}>重命名</button
          >
          <button class="small" class:danger={deleting === f.id} onclick={() => remove(f)}
            >{deleting === f.id ? '确认删除' : '删除'}</button
          >
        </div>
      {/if}
    </li>
  {:else}
    <li class="muted">还没有文件夹。</li>
  {/each}
</ul>
<p class="hint">删除文件夹不会删除其中的订阅，它们会变为未分类。</p>
