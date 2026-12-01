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
  /** limited: the server refuses further attempts for a while; the form waits, then is ready again. */
  let at = $state<{ is: 'ready' } | { is: 'busy' } | { is: 'failed'; error: string } | { is: 'limited'; error: string }>({ is: 'ready' });

  async function submit(e: SubmitEvent): Promise<void> {
    e.preventDefault();
    if (at.is === 'busy') return;
    if (at.is === 'limited') return announce(at.error);
    if (!v.check(form)) return;
    at = { is: 'busy' };
    try {
      await session.login(username.trim(), password);
      password = '';
    } catch (err) {
      const error = errorText(err);
      if (err instanceof ApiError && err.code === 'too_many_attempts') {
        at = { is: 'limited', error };
        setTimeout(() => (at = { is: 'ready' }), (err.retryAfter ?? 60) * 1000);
      } else at = { is: 'failed', error };
      announce(error);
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
        aria-describedby={at.is === 'failed' || at.is === 'limited' ? 'login-err' : undefined}
      />
    </Field>
    {#if at.is === 'failed' || at.is === 'limited'}
      <div class="notice notice--danger" id="login-err">
        <Icon id="alert" cls="notice__icon" />
        <div class="notice__text"><span>{at.error}</span></div>
      </div>
    {/if}
    <button class="btn btn--primary btn--block btn--lg" aria-busy={at.is === 'busy' || undefined} aria-disabled={at.is === 'busy' || at.is === 'limited' || undefined}
      >{tr('登录')}</button
    >
  </form>
  <Credit />
</main>
