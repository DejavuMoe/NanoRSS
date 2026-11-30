<script lang="ts">
  import { onMount } from 'svelte';
  import { api, errorMessage } from '../../lib/api/client';
  import type { Backup, Proxy, Settings, SystemStatus } from '../../lib/api/types';
  import { bytes, dateTime } from '../../lib/format';
  import { data } from '../../lib/stores/data.svelte';
  import { applyTheme, currentTheme, type Theme } from '../../lib/theme';

  let form = $state<Settings | null>(null);
  let proxies = $state<Proxy[]>([]);
  let status = $state<SystemStatus | null>(null);
  let theme = $state<Theme>(currentTheme());
  let message = $state<{ kind: 'ok' | 'error'; text: string } | null>(null);
  let backingUp = $state(false);

  // The interval is edited in minutes; the API speaks seconds.
  let intervalMin = $state(0);

  onMount(async () => {
    try {
      const [s, p, st] = await Promise.all([
        api<Settings>('GET', '/settings'),
        api<Proxy[]>('GET', '/proxies'),
        api<SystemStatus>('GET', '/system/status'),
      ]);
      form = s;
      intervalMin = Math.round(s.default_interval / 60);
      proxies = p;
      status = st;
    } catch (e) {
      message = { kind: 'error', text: errorMessage(e) };
    }
  });

  async function save(e: SubmitEvent): Promise<void> {
    e.preventDefault();
    if (!form) return;
    try {
      data.settings = await api<Settings>('PATCH', '/settings', { ...form, default_interval: intervalMin * 60 });
      form = { ...data.settings };
      message = { kind: 'ok', text: '已保存' };
    } catch (err) {
      message = { kind: 'error', text: errorMessage(err) };
    }
  }

  async function backup(): Promise<void> {
    backingUp = true;
    try {
      const b = await api<Backup>('POST', '/system/backup');
      message = { kind: 'ok', text: `备份已写入 ${b.file}（${bytes(b.size_bytes)}）` };
    } catch (e) {
      message = { kind: 'error', text: errorMessage(e) };
    } finally {
      backingUp = false;
    }
  }

  const warnings: Record<string, string> = {
    kek_in_data_dir: '加密主密钥与数据库存放在同一目录，建议通过 NANORSS_KEK 或单独挂载的文件提供。',
    no_https: '未检测到 HTTPS，登录 Cookie 无法使用 Secure 标志。',
  };
</script>

{#if message}
  <p class="banner" class:error={message.kind === 'error'} class:ok={message.kind === 'ok'} role="status">{message.text}</p>
{/if}

<section class="card stack">
  <h2>外观</h2>
  <label>
    主题
    <select bind:value={theme} onchange={() => applyTheme(theme)}>
      <option value="system">跟随系统</option>
      <option value="light">浅色</option>
      <option value="dark">深色</option>
    </select>
  </label>
</section>

{#if form}
  <form class="card stack" onsubmit={save}>
    <h2>阅读与抓取</h2>
    <label class="check"><input type="checkbox" bind:checked={form.mark_read_on_open} /> 打开文章时标为已读</label>
    <label class="check"><input type="checkbox" bind:checked={form.keyboard_shortcuts} /> 启用键盘快捷键（按 ? 查看）</label>
    <label>每页文章数 <input type="number" min="10" max="100" bind:value={form.page_size} required /></label>
    <label>
      默认抓取间隔（分钟，实际间隔会按订阅更新频率自适应）
      <input type="number" min="5" max="1440" bind:value={intervalMin} required />
    </label>
    <label>
      默认代理
      <select bind:value={form.default_proxy_id}>
        <option value={null}>直连</option>
        {#each proxies as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
      </select>
    </label>
    <h2>数据保留</h2>
    <label>已读文章保留天数 <input type="number" min="1" max="3650" bind:value={form.retain_read_days} required /></label>
    <label>未读文章保留天数 <input type="number" min="1" max="3650" bind:value={form.retain_unread_days} required /></label>
    <p class="hint">星标文章永不清理。</p>
    <button class="primary">保存</button>
  </form>
{/if}

{#if status}
  <section class="card stack">
    <h2>系统</h2>
    {#each status.warnings as w (w)}<p class="banner warn">{warnings[w] ?? w}</p>{/each}
    <dl>
      <dt>版本</dt>
      <dd>{status.version}</dd>
      <dt>启动于</dt>
      <dd>{dateTime(status.started_at)}</dd>
      <dt>数据库</dt>
      <dd>{bytes(status.db_size_bytes)}</dd>
      <dt>正在抓取</dt>
      <dd>{status.fetching}</dd>
    </dl>
    <button onclick={backup} disabled={backingUp}>{backingUp ? '备份中…' : '立即备份数据库'}</button>
    <p class="hint">备份写入数据目录下的 <code>backups/</code>。</p>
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
  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 0.25rem 1rem;
    margin: 0;
  }
  dt {
    color: var(--muted);
  }
  dd {
    margin: 0;
  }
  button {
    align-self: flex-start;
  }
</style>
