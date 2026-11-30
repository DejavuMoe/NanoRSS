<script lang="ts">
  import { ApiError, errorMessage } from '../lib/api/client';
  import { session } from '../lib/stores/session.svelte';

  let username = $state('');
  let password = $state('');
  let busy = $state(false);
  let error = $state<string | null>(null);

  async function submit(e: SubmitEvent): Promise<void> {
    e.preventDefault();
    busy = true;
    error = null;
    try {
      await session.login(username.trim(), password);
      password = '';
    } catch (err) {
      error =
        err instanceof ApiError && err.code === 'too_many_attempts' && err.retryAfter
          ? `尝试次数过多，请 ${err.retryAfter} 秒后再试`
          : errorMessage(err);
    } finally {
      busy = false;
    }
  }
</script>

<main class="auth">
  <form class="card" onsubmit={submit}>
    <h1>NanoRSS</h1>
    {#if !session.https}
      <p class="banner warn">当前未使用 HTTPS，密码与会话可能被窃听。</p>
    {/if}
    <label>用户名 <input bind:value={username} autocomplete="username" required /></label>
    <label>密码 <input type="password" bind:value={password} autocomplete="current-password" required /></label>
    {#if error}<p class="banner error" role="alert">{error}</p>{/if}
    <button class="primary" disabled={busy}>{busy ? '登录中…' : '登录'}</button>
  </form>
</main>
