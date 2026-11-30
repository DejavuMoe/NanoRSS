<script lang="ts">
  import { onMount } from 'svelte';
  import { api, errorMessage } from '../../lib/api/client';
  import type { Collection, ShowContent } from '../../lib/api/types';
  import { data } from '../../lib/stores/data.svelte';

  type Form = {
    title: string;
    description: string;
    enabled: boolean;
    show_content: ShowContent;
    hide_source_urls: boolean;
    noindex: boolean;
    publish_opml: boolean;
    max_items: number;
    slug: string;
    feed_ids: number[];
    folder_ids: number[];
  };

  let collections = $state<Collection[]>([]);
  let message = $state<{ kind: 'ok' | 'error'; text: string } | null>(null);
  let newTitle = $state('');
  /** The collection being edited, and its draft. */
  let editing = $state<number | null>(null);
  let form = $state<Form | null>(null);
  let confirm = $state<{ id: number; action: 'delete' | 'rotate' } | null>(null);

  const unfiled = $derived(data.feeds.filter((f) => f.folder_id == null));

  async function load(): Promise<void> {
    try {
      collections = await api<Collection[]>('GET', '/collections');
    } catch (e) {
      message = { kind: 'error', text: errorMessage(e) };
    }
  }

  onMount(load);

  function publicUrl(c: Collection): string {
    return `${location.origin}/p/${c.slug}`;
  }

  function edit(c: Collection): void {
    if (editing === c.id) {
      editing = null;
      return;
    }
    editing = c.id;
    form = {
      title: c.title,
      description: c.description ?? '',
      enabled: c.enabled,
      show_content: c.show_content,
      hide_source_urls: c.hide_source_urls,
      noindex: c.noindex,
      publish_opml: c.publish_opml,
      max_items: c.max_items,
      slug: c.slug,
      feed_ids: [...c.feed_ids],
      folder_ids: [...c.folder_ids],
    };
  }

  async function create(e: SubmitEvent): Promise<void> {
    e.preventDefault();
    try {
      const c = await api<Collection>('POST', '/collections', { title: newTitle });
      newTitle = '';
      await load();
      edit(c);
      message = { kind: 'ok', text: '已创建（默认未发布），请选择要公开的订阅' };
    } catch (err) {
      message = { kind: 'error', text: errorMessage(err) };
    }
  }

  async function patch(id: number, body: Record<string, unknown>, ok: string): Promise<void> {
    try {
      const c = await api<Collection>('PATCH', `/collections/${id}`, body);
      collections = collections.map((x) => (x.id === id ? c : x));
      if (form && editing === id) form.slug = c.slug;
      message = { kind: 'ok', text: ok };
    } catch (err) {
      message = { kind: 'error', text: errorMessage(err) };
    }
  }

  async function save(e: SubmitEvent, c: Collection): Promise<void> {
    e.preventDefault();
    if (!form) return;
    const { slug, ...rest } = form;
    const body: Record<string, unknown> = { ...rest, description: form.description.trim() || null };
    if (slug.trim().toLowerCase() !== c.slug) body.slug = slug;
    await patch(c.id, body, '已保存');
  }

  async function rotate(c: Collection): Promise<void> {
    if (confirm?.id !== c.id || confirm.action !== 'rotate') {
      confirm = { id: c.id, action: 'rotate' };
      return;
    }
    confirm = null;
    await patch(c.id, { rotate_slug: true }, '已更换地址，旧链接立即失效');
  }

  async function remove(c: Collection): Promise<void> {
    if (confirm?.id !== c.id || confirm.action !== 'delete') {
      confirm = { id: c.id, action: 'delete' };
      return;
    }
    confirm = null;
    try {
      await api<void>('DELETE', `/collections/${c.id}`);
      if (editing === c.id) editing = null;
      await load();
    } catch (err) {
      message = { kind: 'error', text: errorMessage(err) };
    }
  }

  function toggle(list: number[], id: number, on: boolean): number[] {
    return on ? [...list.filter((x) => x !== id), id] : list.filter((x) => x !== id);
  }
</script>

{#if message}
  <p class="banner" class:error={message.kind === 'error'} class:ok={message.kind === 'ok'} role="status">{message.text}</p>
{/if}

<form class="toolbar" onsubmit={create}>
  <label class="grow"><span class="sr">集合标题</span><input bind:value={newTitle} placeholder="新集合标题" maxlength="200" required /></label>
  <button class="primary">＋ 新建集合</button>
</form>

<ul class="rows">
  {#each collections as c (c.id)}
    <li class="row">
      <div class="main">
        <strong>{c.title}{#if c.enabled}<span class="tag">已发布</span>{:else}<span class="tag off">未发布</span>{/if}</strong>
        <small class="muted">
          {#if c.enabled}<a href={publicUrl(c)} target="_blank" rel="noopener noreferrer">{publicUrl(c)}</a>{:else}/p/{c.slug}{/if}
          · {c.feed_ids.length} 个订阅 · {c.folder_ids.length} 个文件夹
        </small>
      </div>
      <div class="actions">
        <button class="small" onclick={() => edit(c)}>{editing === c.id ? '收起' : '编辑'}</button>
        <button class="small" class:danger={confirm?.id === c.id && confirm.action === 'rotate'} onclick={() => rotate(c)}
          >{confirm?.id === c.id && confirm.action === 'rotate' ? '确认更换' : '更换地址'}</button
        >
        <button class="small" class:danger={confirm?.id === c.id && confirm.action === 'delete'} onclick={() => remove(c)}
          >{confirm?.id === c.id && confirm.action === 'delete' ? '确认删除' : '删除'}</button
        >
      </div>
      {#if editing === c.id && form}
        <form class="card stack full" onsubmit={(e) => save(e, c)}>
          <label>标题 <input bind:value={form.title} maxlength="200" required /></label>
          <label>简介 <textarea bind:value={form.description} maxlength="1000" rows="2"></textarea></label>
          <div class="grid">
            <label>
              显示内容
              <select bind:value={form.show_content}>
                <option value="title">仅标题</option>
                <option value="summary">摘要</option>
                <option value="full">全文</option>
              </select>
            </label>
            <label>输出条数 <input type="number" min="1" max="500" bind:value={form.max_items} required /></label>
            <label>
              地址
              <input bind:value={form.slug} maxlength="64" required />
            </label>
          </div>
          <label class="check"><input type="checkbox" bind:checked={form.enabled} /> 发布（关闭时公开地址返回 404）</label>
          <label class="check"><input type="checkbox" bind:checked={form.hide_source_urls} /> 隐藏来源网站与订阅地址</label>
          <label class="check"><input type="checkbox" bind:checked={form.noindex} /> 禁止搜索引擎索引</label>
          <label class="check"><input type="checkbox" bind:checked={form.publish_opml} /> 公开 OPML（会暴露成员订阅地址）</label>

          <fieldset class="members">
            <legend>成员</legend>
            {#if data.folders.length}
              <p class="hint">选中文件夹会包含其中现有及以后加入的订阅。</p>
              {#each data.folders as f (f.id)}
                <label class="check">
                  <input
                    type="checkbox"
                    checked={form.folder_ids.includes(f.id)}
                    onchange={(e) => form && (form.folder_ids = toggle(form.folder_ids, f.id, e.currentTarget.checked))}
                  />
                  📁 {f.name}
                </label>
              {/each}
            {/if}
            {#each [...data.folders.map((f) => ({ name: f.name, feeds: data.feeds.filter((x) => x.folder_id === f.id) })), { name: '未分类', feeds: unfiled }] as group (group.name)}
              {#if group.feeds.length}
                <p class="group">{group.name}</p>
                {#each group.feeds as f (f.id)}
                  <label class="check">
                    <input
                      type="checkbox"
                      disabled={f.github?.private}
                      checked={form.feed_ids.includes(f.id)}
                      onchange={(e) => form && (form.feed_ids = toggle(form.feed_ids, f.id, e.currentTarget.checked))}
                    />
                    {f.title}
                    {#if f.github?.private}<small class="muted">（仓库非公开）</small>{/if}
                    {#if !f.enabled}<small class="muted">（已停用，不会输出）</small>{/if}
                  </label>
                {/each}
              {/if}
            {/each}
          </fieldset>

          <div class="toolbar">
            <button class="primary">保存</button>
            <button type="button" onclick={() => (editing = null)}>取消</button>
          </div>
        </form>
      {/if}
    </li>
  {:else}
    <li class="muted">还没有公开集合。</li>
  {/each}
</ul>
<p class="hint">
  公开集合把选定订阅的文章以只读网页和 RSS / Atom / JSON Feed 的形式发布在 <code>/p/地址</code>
  下，不需要登录。不会公开阅读状态、星标、错误信息或代理配置；默认地址是随机生成的，可随时更换使旧链接失效。
</p>

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(10rem, 1fr));
    gap: 0.75rem;
  }
  .full {
    flex-basis: 100%;
  }
  .members {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    max-height: 22rem;
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: 6px;
  }
  .group {
    margin: 0.5rem 0 0;
    font-weight: 600;
    font-size: 0.85rem;
  }
  .tag.off {
    opacity: 0.6;
  }
  textarea {
    resize: vertical;
  }
</style>
