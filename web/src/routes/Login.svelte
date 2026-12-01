<script lang="ts">
  import { ApiError } from '../lib/api/client';
  import { errorText } from '../lib/errors';
  import { tr } from '../lib/i18n.svelte';
  import { session } from '../lib/stores/session.svelte';
  import { announce } from '../lib/ui.svelte';
  import { Validator } from '../lib/validate.svelte';
  import Credit from '../ui/Credit.svelte';
  import Field from '../ui/Field.svelte';
  import Icon from '../ui/Icon.svelte';
  import PassInput from '../ui/PassInput.svelte';

  const IDENT = { autocorrect: 'off', autocapitalize: 'none', spellcheck: false } as const;
  const v = new Validator();
  let form: HTMLFormElement;
  let username = $state('');
  let password = $state('');
  let busy = $state(false);
  let error = $state<string | null>(null);
  /** Rate limited until (ms epoch). */
  let until = $state(0);

  async function submit(e: SubmitEvent): Promise<void> {
    e.preventDefault();
    if (busy) return;
    if (until > Date.now()) return announce(error ?? '');
    error = null;
    if (!v.check(form)) return;
    busy = true;
    try {
      await session.login(username.trim(), password);
      password = '';
    } catch (err) {
      error = errorText(err);
      if (err instanceof ApiError && err.code === 'too_many_attempts') {
        until = Date.now() + (err.retryAfter ?? 60) * 1000;
        setTimeout(() => (until = 0), until - Date.now());
      }
      announce(error);
    } finally {
      busy = false;
    }
  }
</script>

<main class="auth">
  <form method="post" novalidate class="auth__card" bind:this={form} use:v.attach onsubmit={submit}>
    <div class="auth__head">
      <a class="auth__mark" href="/" aria-label="NanoRSS"><Icon id="logo" /></a>
      <h1>{tr('登录 NanoRSS')}</h1>
    </div>
    <Field id="l-user" label={tr('用户名')} error={v.errors['l-user']}>
      <input class="input" id="l-user" name="username" autocomplete="username" required bind:value={username} {...IDENT} />
    </Field>
    <Field id="l-pass" label={tr('密码')} error={v.errors['l-pass']}>
      <PassInput
        id="l-pass"
        name="password"
        autocomplete="current-password"
        enterkeyhint="done"
        required
        bind:value={password}
        aria-describedby={error ? 'login-err' : undefined}
      />
    </Field>
    {#if error}
      <div class="notice notice--danger" id="login-err">
        <Icon id="alert" cls="notice__icon" />
        <div class="notice__text"><span>{error}</span></div>
      </div>
    {/if}
    <button
      class="btn btn--primary btn--block btn--lg"
      class:is-busy={busy}
      aria-busy={busy || undefined}
      aria-disabled={busy || until > 0 || undefined}>{tr('登录')}</button
    >
  </form>
  <Credit cls="auth__credit" />
</main>
