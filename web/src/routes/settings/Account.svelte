<script lang="ts">
  import { api, errorMessage } from '../../lib/api/client';
  import { router } from '../../lib/router.svelte';
  import { session } from '../../lib/stores/session.svelte';

  let current = $state('');
  let next = $state('');
  let confirm = $state('');
  let message = $state<{ kind: 'ok' | 'error'; text: string } | null>(null);
  let busy = $state(false);

  async function change(e: SubmitEvent): Promise<void> {
    e.preventDefault();
    if (next !== confirm) {
      message = { kind: 'error', text: '两次输入的新密码不一致' };
      return;
    }
    busy = true;
    message = null;
    try {
      await api<void>('POST', '/auth/password', { current, new: next });
      current = next = confirm = '';
      message = { kind: 'ok', text: '密码已修改，其他设备上的会话已退出。' };
    } catch (err) {
      message = { kind: 'error', text: errorMessage(err) };
    } finally {
      busy = false;
    }
  }

  async function logout(): Promise<void> {
    await session.logout();
    router.navigate('/', { replace: true });
  }
</script>

<form class="card stack" onsubmit={change}>
  <h2>修改密码</h2>
  <input type="text" autocomplete="username" value={session.username ?? ''} hidden readonly />
  <label>当前密码 <input type="password" autocomplete="current-password" bind:value={current} required /></label>
  <label>新密码 <input type="password" autocomplete="new-password" minlength="12" bind:value={next} required /></label>
  <label>确认新密码 <input type="password" autocomplete="new-password" bind:value={confirm} required /></label>
  <p class="hint">至少 12 个字符，不能与用户名相同。</p>
  {#if message}
    <p class="banner" class:error={message.kind === 'error'} class:ok={message.kind === 'ok'} role="status">
      {message.text}
    </p>
  {/if}
  <button class="primary" disabled={busy}>修改密码</button>
</form>

<section class="card stack">
  <h2>会话</h2>
  <p>当前登录：<strong>{session.username}</strong></p>
  <button onclick={logout}>退出登录</button>
</section>

<style>
  h2 {
    margin: 0;
    font-size: 1.05rem;
  }
  .card + .card {
    margin-top: 1rem;
  }
  button {
    align-self: flex-start;
  }
</style>
