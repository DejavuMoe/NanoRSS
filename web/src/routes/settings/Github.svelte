<script lang="ts">
  import { onMount } from 'svelte';
  import { api, errorMessage } from '../../lib/api/client';
  import type { Feed, GithubKind, GithubToken, Proxy, ProxyMode } from '../../lib/api/types';
  import { dateTime } from '../../lib/format';
  import { data } from '../../lib/stores/data.svelte';

  let token = $state<GithubToken | null>(null);
  let proxies = $state<Proxy[]>([]);
  let message = $state<{ kind: 'ok' | 'error'; text: string } | null>(null);

  let newToken = $state('');
  let savingToken = $state(false);
  let removing = $state(false);

  let repo = $state('');
  let kinds = $state<Record<GithubKind, boolean>>({ releases: true, commits: true, tags: false });
  let branch = $state('');
  let folderId = $state<number | null>(null);
  let proxyMode = $state<ProxyMode>('inherit');
  let proxyId = $state<number | null>(null);
  let adding = $state(false);

  const githubFeeds = $derived(data.feeds.filter((f) => f.kind === 'github'));

  onMount(async () => {
    try {
      [token, proxies] = await Promise.all([api<GithubToken>('GET', '/github/token'), api<Proxy[]>('GET', '/proxies')]);
    } catch (e) {
      message = { kind: 'error', text: errorMessage(e) };
    }
  });

  async function saveToken(e: SubmitEvent): Promise<void> {
    e.preventDefault();
    savingToken = true;
    message = null;
    try {
      token = await api<GithubToken>('PUT', '/github/token', { token: newToken });
      newToken = '';
      message = { kind: 'ok', text: `Token 有效（${token.login}）` };
    } catch (err) {
      message = { kind: 'error', text: errorMessage(err) };
    } finally {
      savingToken = false;
    }
  }

  async function removeToken(): Promise<void> {
    if (!removing) {
      removing = true;
      return;
    }
    removing = false;
    try {
      await api<void>('DELETE', '/github/token');
      token = await api<GithubToken>('GET', '/github/token');
    } catch (e) {
      message = { kind: 'error', text: errorMessage(e) };
    }
  }

  async function addRepo(e: SubmitEvent): Promise<void> {
    e.preventDefault();
    const sources = (Object.keys(kinds) as GithubKind[])
      .filter((k) => kinds[k])
      .map((kind) => (kind === 'commits' && branch.trim() ? { kind, branch: branch.trim() } : { kind }));
    adding = true;
    message = null;
    try {
      const feeds = await api<Feed[]>('POST', '/github/repos', {
        repo,
        sources,
        folder_id: folderId,
        proxy_mode: proxyMode,
        proxy_id: proxyMode === 'proxy' ? proxyId : null,
      });
      message = { kind: 'ok', text: `已订阅 ${feeds.map((f) => f.title).join('、')}` };
      repo = '';
      branch = '';
      await Promise.all([data.loadFeeds(), data.loadCounters()]);
    } catch (err) {
      message = { kind: 'error', text: errorMessage(err) };
    } finally {
      adding = false;
    }
  }

  const kindLabels: Record<GithubKind, string> = { releases: 'Releases', commits: 'Commits', tags: 'Tags' };
</script>

{#if message}
  <p class="banner" class:error={message.kind === 'error'} class:ok={message.kind === 'ok'} role="status">{message.text}</p>
{/if}

<form class="card stack" onsubmit={addRepo}>
  <h2>订阅仓库</h2>
  <label>
    仓库
    <input bind:value={repo} placeholder="owner/repo 或 https://github.com/owner/repo" required />
  </label>
  <fieldset class="kinds">
    <legend>子源</legend>
    {#each Object.keys(kindLabels) as k (k)}
      <label class="check"><input type="checkbox" bind:checked={kinds[k as GithubKind]} /> {kindLabels[k as GithubKind]}</label>
    {/each}
  </fieldset>
  {#if kinds.commits}
    <label>
      Commits 分支（留空跟随默认分支）
      <input bind:value={branch} placeholder="main" maxlength="255" />
    </label>
  {/if}
  <div class="grid">
    <label>
      文件夹
      <select bind:value={folderId}>
        <option value={null}>未分类</option>
        {#each data.folders as f (f.id)}<option value={f.id}>{f.name}</option>{/each}
      </select>
    </label>
    <label>
      网络
      <select bind:value={proxyMode}>
        <option value="inherit">跟随默认设置</option>
        <option value="direct">直连</option>
        <option value="proxy">指定代理</option>
      </select>
    </label>
    {#if proxyMode === 'proxy'}
      <label>
        代理
        <select bind:value={proxyId}>
          <option value={null} disabled>选择代理</option>
          {#each proxies as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
        </select>
      </label>
    {/if}
  </div>
  <button class="primary" disabled={adding || !Object.values(kinds).some(Boolean)}>{adding ? '订阅中…' : '订阅'}</button>
  <p class="hint">
    子源通过 GitHub 公开的 Atom 地址抓取，不消耗 API 额度。配置 Token 后，添加时会额外回填更早的 Releases（30 条）和 Commits（50 条），并每天同步仓库改名与默认分支。
  </p>
</form>

<section class="card stack">
  <h2>Token</h2>
  {#if token?.configured}
    <p>
      已配置 <code>****{token.last4}</code>
      {#if token.login}· {token.login}{/if}
      {#if token.state === 'invalid'}<span class="error-text">· 已失效，请更换</span>{/if}
    </p>
    {#if token.rate}
      <p class="hint">API 额度 {token.rate.remaining}/{token.rate.limit}，{dateTime(token.rate.reset_at)} 重置</p>
    {/if}
    {#if token.cooldown_until}
      <p class="hint">触发限流，{dateTime(token.cooldown_until)} 前暂停 API 调用</p>
    {/if}
  {:else if token}
    <p class="muted">未配置。没有 Token 时仅使用 Atom（最近约 10 条）。</p>
  {/if}
  <form class="toolbar" onsubmit={saveToken}>
    <label class="grow">
      <span class="sr">GitHub Token</span>
      <input
        type="password"
        bind:value={newToken}
        autocomplete="off"
        placeholder={token?.configured ? '粘贴新 Token 以替换' : 'github_pat_…'}
        required
      />
    </label>
    <button class="primary" disabled={savingToken}>{savingToken ? '校验中…' : '校验并保存'}</button>
    {#if token?.configured}
      <button type="button" class:danger={removing} onclick={removeToken}>{removing ? '确认删除' : '删除'}</button>
    {/if}
  </form>
  <p class="hint">
    建议使用 fine-grained personal access token：Repository access 选 “Public repositories (read-only)”，不授予任何权限，有效期 90–180 天。Token 加密存储，只发送给 api.github.com。
  </p>
</section>

{#if githubFeeds.length}
  <section class="card stack">
    <h2>已订阅</h2>
    <ul class="rows">
      {#each githubFeeds as f (f.id)}
        <li class="row">
          <div class="main">
            <a href="/feed/{f.id}">{f.title}</a>
            {#if f.github?.private}<small class="error-text">仓库已不再公开，已从公开集合移除</small>{/if}
            {#if f.error_count > 0}<small class="error-text">{f.last_error}</small>{/if}
          </div>
        </li>
      {/each}
    </ul>
    <p class="hint">编辑或退订请到“订阅”分区。</p>
  </section>
{/if}

<style>
  h2 {
    margin: 0;
    font-size: 1.05rem;
  }
  .card + .card,
  .banner + .card {
    margin-top: 1rem;
  }
  .kinds {
    display: flex;
    flex-wrap: wrap;
    gap: 1rem;
    border: 1px solid var(--border);
    border-radius: 6px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(10rem, 1fr));
    gap: 0.75rem;
  }
  .rows {
    margin: 0;
  }
  button.primary {
    align-self: flex-start;
  }
</style>
