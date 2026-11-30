<script lang="ts">
  import { onMount } from 'svelte';
  import { api, errorMessage } from '../../lib/api/client';
  import type { Proxy, ProxyScheme, ProxyTest } from '../../lib/api/types';

  type Form = {
    name: string;
    scheme: ProxyScheme;
    host: string;
    port: number;
    username: string;
    password: string;
    clearPassword: boolean;
  };

  const blank = (): Form => ({
    name: '',
    scheme: 'socks5h',
    host: '',
    port: 1080,
    username: '',
    password: '',
    clearPassword: false,
  });

  let proxies = $state<Proxy[]>([]);
  let message = $state<{ kind: 'ok' | 'error'; text: string } | null>(null);
  /** `null`: closed; `0`: creating; otherwise the proxy being edited. */
  let editing = $state<number | null>(null);
  let form = $state<Form>(blank());
  let deleting = $state<number | null>(null);
  let tests = $state<Record<number, ProxyTest | 'running'>>({});

  async function load(): Promise<void> {
    try {
      proxies = await api<Proxy[]>('GET', '/proxies');
    } catch (e) {
      message = { kind: 'error', text: errorMessage(e) };
    }
  }

  onMount(load);

  function edit(p: Proxy | null): void {
    editing = p?.id ?? 0;
    form = p
      ? { ...blank(), name: p.name, scheme: p.scheme, host: p.host, port: p.port, username: p.username ?? '' }
      : blank();
  }

  async function save(e: SubmitEvent): Promise<void> {
    e.preventDefault();
    const body: Record<string, unknown> = {
      name: form.name,
      scheme: form.scheme,
      host: form.host,
      port: form.port,
      username: form.username || null,
    };
    // Blank keeps the stored password on edit; the checkbox clears it.
    if (form.clearPassword) body.password = null;
    else if (form.password) body.password = form.password;
    try {
      if (editing) await api<Proxy>('PATCH', `/proxies/${editing}`, body);
      else await api<Proxy>('POST', '/proxies', body);
      message = { kind: 'ok', text: '已保存' };
      editing = null;
      form = blank();
      await load();
    } catch (err) {
      message = { kind: 'error', text: errorMessage(err) };
    }
  }

  async function test(p: Proxy): Promise<void> {
    tests[p.id] = 'running';
    try {
      tests[p.id] = await api<ProxyTest>('POST', `/proxies/${p.id}/test`);
    } catch (e) {
      delete tests[p.id];
      message = { kind: 'error', text: errorMessage(e) };
    }
  }

  async function remove(p: Proxy): Promise<void> {
    if (deleting !== p.id) {
      deleting = p.id;
      return;
    }
    deleting = null;
    try {
      await api<void>('DELETE', `/proxies/${p.id}`);
      await load();
    } catch (e) {
      message = { kind: 'error', text: errorMessage(e) };
    }
  }
</script>

<div class="toolbar">
  <button class="primary" onclick={() => (editing === 0 ? (editing = null) : edit(null))}>
    {editing === 0 ? '收起' : '＋ 添加代理'}
  </button>
</div>

{#if message}
  <p class="banner" class:error={message.kind === 'error'} class:ok={message.kind === 'ok'} role="status">{message.text}</p>
{/if}

{#snippet editor()}
  <form class="card stack" onsubmit={save}>
    <label>名称 <input bind:value={form.name} maxlength="100" required /></label>
    <div class="grid">
      <label>
        协议
        <select bind:value={form.scheme}>
          <option value="socks5h">socks5h（代理端解析 DNS，推荐）</option>
          <option value="socks5">socks5</option>
          <option value="http">http</option>
          <option value="https">https</option>
        </select>
      </label>
      <label>主机 <input bind:value={form.host} required placeholder="warpsocks" /></label>
      <label>端口 <input type="number" min="1" max="65535" bind:value={form.port} required /></label>
    </div>
    <div class="grid">
      <label>用户名 <input bind:value={form.username} autocomplete="off" /></label>
      <label>
        密码
        <input
          type="password"
          bind:value={form.password}
          autocomplete="new-password"
          disabled={form.clearPassword}
          placeholder={editing ? '留空则保持不变' : ''}
        />
      </label>
    </div>
    {#if editing && proxies.find((p) => p.id === editing)?.has_password}
      <label class="check"><input type="checkbox" bind:checked={form.clearPassword} /> 清除已保存的密码</label>
    {/if}
    <div class="toolbar">
      <button class="primary">保存</button>
      <button type="button" onclick={() => (editing = null)}>取消</button>
    </div>
  </form>
{/snippet}

{#if editing === 0}{@render editor()}{/if}

<ul class="rows">
  {#each proxies as p (p.id)}
    {@const t = tests[p.id]}
    <li class="row">
      <div class="main">
        <strong>{p.name}{#if p.is_default}<span class="tag">默认</span>{/if}</strong>
        <small class="muted">
          {p.scheme}://{p.username ? `${p.username}@` : ''}{p.host}:{p.port}
          {#if p.has_password}· 已设置密码{/if} · {p.feeds_using} 个订阅使用
        </small>
        {#if t === 'running'}
          <small class="muted">测试中…</small>
        {:else if t}
          <small class:error-text={!t.ok}>
            {t.ok ? `✓ 连接正常（HTTP ${t.status}，${t.elapsed_ms} ms）` : `✗ ${t.error ?? `HTTP ${t.status}`}`}
          </small>
        {/if}
      </div>
      <div class="actions">
        <button class="small" disabled={t === 'running'} onclick={() => test(p)}>测试</button>
        <button class="small" onclick={() => (editing === p.id ? (editing = null) : edit(p))}>编辑</button>
        <button class="small" class:danger={deleting === p.id} onclick={() => remove(p)}
          >{deleting === p.id ? '确认删除' : '删除'}</button
        >
      </div>
      {#if editing === p.id}<div class="full">{@render editor()}</div>{/if}
    </li>
  {:else}
    <li class="muted">还没有代理。</li>
  {/each}
</ul>
<p class="hint">
  订阅可选择“跟随默认设置”“直连”或“指定代理”。代理不可用时抓取直接失败，绝不会回退为直连。默认代理在“通用”中设置。
</p>

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(10rem, 1fr));
    gap: 0.75rem;
  }
  .tag {
    margin-left: 0.4rem;
    font-size: 0.75rem;
    font-weight: 400;
    padding: 0 0.35rem;
    border-radius: 4px;
    background: var(--hover);
  }
  .full {
    flex-basis: 100%;
  }
</style>
