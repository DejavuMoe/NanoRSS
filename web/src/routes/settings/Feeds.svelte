<script lang="ts">
  import { onMount } from 'svelte';
  import { api, errorMessage } from '../../lib/api/client';
  import type { Candidate, Feed, Proxy, ProxyMode, RefreshResult } from '../../lib/api/types';
  import { duration, relative } from '../../lib/format';
  import { router } from '../../lib/router.svelte';
  import { data } from '../../lib/stores/data.svelte';

  let proxies = $state<Proxy[]>([]);
  let message = $state<{ kind: 'ok' | 'error'; text: string } | null>(null);

  // ---- add ----
  let adding = $state(false);
  // The sidebar's "add" link lands here with ?add=1.
  $effect(() => {
    if (router.query.get('add') === '1') adding = true;
  });
  let url = $state('');
  let candidates = $state<Candidate[]>([]);
  let chosen = $state('');
  let folderId = $state<number | null>(null);
  let proxyMode = $state<ProxyMode>('inherit');
  let proxyId = $state<number | null>(null);
  let busy = $state(false);
  let addError = $state<string | null>(null);

  // ---- edit ----
  let editing = $state<number | null>(null);
  let form = $state({
    title: '',
    folder: null as number | null,
    mode: 'inherit' as ProxyMode,
    proxy: null as number | null,
    interval: 0,
    enabled: true,
  });
  let deleting = $state<number | null>(null);

  onMount(async () => {
    try {
      proxies = await api<Proxy[]>('GET', '/proxies');
      await data.loadFeeds();
    } catch (e) {
      message = { kind: 'error', text: errorMessage(e) };
    }
  });

  function status(f: Feed): string {
    if (!f.enabled) return f.paused_reason ? `已暂停：${f.paused_reason}` : '已停用';
    if (f.error_count > 0) return `出错 ${f.error_count} 次：${f.last_error ?? ''}`;
    if (f.last_success_at == null) return '等待首次抓取';
    return `正常 · ${relative(f.last_success_at)}更新`;
  }

  function proxyBody(mode: ProxyMode, id: number | null): { proxy_mode: ProxyMode; proxy_id: number | null } {
    return { proxy_mode: mode, proxy_id: mode === 'proxy' ? id : null };
  }

  async function discover(e: SubmitEvent): Promise<void> {
    e.preventDefault();
    busy = true;
    addError = null;
    candidates = [];
    try {
      const r = await api<{ candidates: Candidate[] }>('POST', '/feeds/discover', { url, ...proxyBody(proxyMode, proxyId) });
      candidates = r.candidates;
      chosen = r.candidates[0]?.url ?? '';
    } catch (err) {
      addError = errorMessage(err);
    } finally {
      busy = false;
    }
  }

  async function subscribe(): Promise<void> {
    busy = true;
    addError = null;
    try {
      const feed = await api<Feed>('POST', '/feeds', { url: chosen, folder_id: folderId, ...proxyBody(proxyMode, proxyId) });
      message = { kind: 'ok', text: `已订阅「${feed.title}」` };
      url = '';
      candidates = [];
      adding = false;
      await Promise.all([data.loadFeeds(), data.loadCounters()]);
    } catch (err) {
      addError = errorMessage(err);
    } finally {
      busy = false;
    }
  }

  function startEdit(f: Feed): void {
    editing = f.id;
    form = {
      title: f.user_title ?? '',
      folder: f.folder_id,
      mode: f.proxy_mode,
      proxy: f.proxy_id,
      interval: f.interval_override ? Math.round(f.interval_override / 60) : 0,
      enabled: f.enabled,
    };
  }

  async function save(f: Feed): Promise<void> {
    try {
      await api<Feed>('PATCH', `/feeds/${f.id}`, {
        title: form.title.trim() || null,
        folder_id: form.folder,
        ...proxyBody(form.mode, form.proxy),
        interval: form.interval > 0 ? form.interval * 60 : null,
        enabled: form.enabled,
      });
      editing = null;
      message = { kind: 'ok', text: '已保存' };
      await data.loadFeeds();
    } catch (e) {
      message = { kind: 'error', text: errorMessage(e) };
    }
  }

  async function refresh(f: Feed): Promise<void> {
    try {
      const r = await api<RefreshResult>('POST', `/feeds/${f.id}/refresh`);
      message =
        r.outcome === 'failed'
          ? { kind: 'error', text: `抓取失败：${r.error ?? ''}` }
          : { kind: 'ok', text: r.outcome === 'updated' ? `新增 ${r.inserted} 篇，更新 ${r.updated} 篇` : '没有变化' };
      await Promise.all([data.loadFeeds(), data.loadCounters()]);
    } catch (e) {
      message = { kind: 'error', text: errorMessage(e) };
    }
  }

  async function remove(f: Feed): Promise<void> {
    if (deleting !== f.id) {
      deleting = f.id;
      return;
    }
    deleting = null;
    try {
      await api<void>('DELETE', `/feeds/${f.id}`);
      message = { kind: 'ok', text: `已退订「${f.title}」` };
      await Promise.all([data.loadFeeds(), data.loadCounters()]);
    } catch (e) {
      message = { kind: 'error', text: errorMessage(e) };
    }
  }

  async function refreshAll(): Promise<void> {
    try {
      const r = await api<{ scheduled: number }>('POST', '/feeds/refresh');
      message = { kind: 'ok', text: `已安排 ${r.scheduled} 个订阅立即抓取` };
    } catch (e) {
      message = { kind: 'error', text: errorMessage(e) };
    }
  }
</script>

{#snippet proxyFields(mode: ProxyMode, setMode: (m: ProxyMode) => void, id: number | null, setId: (v: number | null) => void)}
  <label>
    网络
    <select value={mode} onchange={(e) => setMode(e.currentTarget.value as ProxyMode)}>
      <option value="inherit">跟随默认设置</option>
      <option value="direct">直连</option>
      <option value="proxy">指定代理</option>
    </select>
  </label>
  {#if mode === 'proxy'}
    <label>
      代理
      <select value={id ?? ''} onchange={(e) => setId(e.currentTarget.value ? Number(e.currentTarget.value) : null)}>
        <option value="" disabled>选择代理</option>
        {#each proxies as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
      </select>
    </label>
  {/if}
{/snippet}

{#snippet folderSelect(value: number | null, set: (v: number | null) => void)}
  <label>
    文件夹
    <select value={value ?? ''} onchange={(e) => set(e.currentTarget.value ? Number(e.currentTarget.value) : null)}>
      <option value="">未分类</option>
      {#each data.folders as d (d.id)}<option value={d.id}>{d.name}</option>{/each}
    </select>
  </label>
{/snippet}

<div class="toolbar">
  <button class="primary" onclick={() => (adding = !adding)}>{adding ? '收起' : '＋ 添加订阅'}</button>
  <button onclick={refreshAll}>全部刷新</button>
</div>

{#if message}
  <p class="banner" class:error={message.kind === 'error'} class:ok={message.kind === 'ok'} role="status">{message.text}</p>
{/if}

{#if adding}
  <form class="card stack" onsubmit={discover}>
    <label>
      网址
      <input type="text" inputmode="url" bind:value={url} placeholder="https://example.com/feed.xml 或网站首页" required />
    </label>
    {@render proxyFields(proxyMode, (m) => (proxyMode = m), proxyId, (v) => (proxyId = v))}
    <button disabled={busy}>{busy && candidates.length === 0 ? '查找中…' : '查找订阅源'}</button>
    {#if candidates.length}
      <fieldset>
        <legend>找到的订阅源</legend>
        {#each candidates as c (c.url)}
          <label class="radio">
            <input type="radio" name="candidate" value={c.url} bind:group={chosen} />
            <span>{c.title ?? c.url}<br /><small class="muted">{c.url}</small></span>
          </label>
        {/each}
      </fieldset>
      {@render folderSelect(folderId, (v) => (folderId = v))}
      <button type="button" class="primary" disabled={busy || !chosen} onclick={subscribe}>订阅</button>
    {/if}
    {#if addError}<p class="banner error" role="alert">{addError}</p>{/if}
    <p class="hint">GitHub 仓库的 Releases / Commits / Tags 请在 <a href="/settings/github">GitHub</a> 分区订阅。</p>
  </form>
{/if}

<ul class="rows">
  {#each data.feeds as f (f.id)}
    <li class="row" class:dim={!f.enabled}>
      <div class="main">
        <a href="/feed/{f.id}" class="title">{f.title}{#if f.github}<span class="tag">GitHub</span>{/if}</a>
        <small class="muted url">{f.url}</small>
        <small class:error-text={f.error_count > 0 || !f.enabled}>{status(f)}</small>
        <small class="muted">
          {f.folder_id != null ? (data.folderById.get(f.folder_id)?.name ?? '') : '未分类'}
          · {f.interval_override ? `每 ${duration(f.interval_override)}` : '自适应间隔'}
          · 下次 {relative(f.next_fetch_at)}
          {#if f.proxy_mode !== 'inherit'}· {f.proxy_mode === 'direct' ? '直连' : `代理 ${proxies.find((p) => p.id === f.proxy_id)?.name ?? ''}`}{/if}
        </small>
      </div>
      <div class="actions">
        <button class="small" onclick={() => refresh(f)}>刷新</button>
        <button class="small" onclick={() => (editing === f.id ? (editing = null) : startEdit(f))}>编辑</button>
        <button class="small" class:danger={deleting === f.id} onclick={() => remove(f)}
          >{deleting === f.id ? '确认退订' : '退订'}</button
        >
      </div>
      {#if editing === f.id}
        <form
          class="edit stack"
          onsubmit={(e) => {
            e.preventDefault();
            void save(f);
          }}
        >
          <label>标题 <input bind:value={form.title} placeholder={f.source_title} maxlength="300" /></label>
          {@render folderSelect(form.folder, (v) => (form.folder = v))}
          {@render proxyFields(form.mode, (m) => (form.mode = m), form.proxy, (v) => (form.proxy = v))}
          <label>
            抓取间隔（分钟，0 = 自适应）
            <input type="number" min="0" max="1440" bind:value={form.interval} />
          </label>
          <label class="check"><input type="checkbox" bind:checked={form.enabled} /> 启用抓取</label>
          <div class="toolbar">
            <button class="primary">保存</button>
            <button type="button" onclick={() => (editing = null)}>取消</button>
          </div>
        </form>
      {/if}
    </li>
  {:else}
    <li class="muted">还没有订阅。</li>
  {/each}
</ul>

<style>
  .url {
    overflow-wrap: anywhere;
  }
  .title {
    font-weight: 600;
    text-decoration: none;
    color: var(--text);
  }
  .edit {
    flex-basis: 100%;
    margin-top: 0.5rem;
  }
  .radio {
    display: flex;
    gap: 0.5rem;
    align-items: flex-start;
    overflow-wrap: anywhere;
  }
  fieldset {
    border: 1px solid var(--border);
    border-radius: 6px;
  }
</style>
