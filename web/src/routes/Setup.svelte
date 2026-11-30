<script lang="ts">
  import { errorMessage } from '../lib/api/client';
  import { session } from '../lib/stores/session.svelte';

  let token = $state('');
  let username = $state('');
  let password = $state('');
  let confirm = $state('');
  let busy = $state(false);
  let error = $state<string | null>(null);

  async function submit(e: SubmitEvent): Promise<void> {
    e.preventDefault();
    if (password !== confirm) {
      error = '两次输入的密码不一致';
      return;
    }
    busy = true;
    error = null;
    try {
      await session.setup(token.trim(), username.trim(), password);
    } catch (err) {
      error = errorMessage(err);
    } finally {
      busy = false;
    }
  }
</script>

<main class="auth">
  <form class="card" onsubmit={submit}>
    <h1>初始化 NanoRSS</h1>
    <p class="muted">一次性设置令牌已打印在服务启动日志中（<code>setup_token</code>）。</p>
    <label>设置令牌 <input bind:value={token} autocomplete="off" spellcheck="false" required /></label>
    <label>用户名 <input bind:value={username} autocomplete="username" required maxlength="64" /></label>
    <label>
      密码
      <input type="password" bind:value={password} autocomplete="new-password" required minlength="12" />
      <span class="hint">至少 12 个字符，避免常见密码</span>
    </label>
    <label>确认密码 <input type="password" bind:value={confirm} autocomplete="new-password" required /></label>
    {#if error}<p class="banner error" role="alert">{error}</p>{/if}
    <button class="primary" disabled={busy}>{busy ? '创建中…' : '创建账户'}</button>
  </form>
</main>
