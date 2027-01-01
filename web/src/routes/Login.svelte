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
  import Notice from '../ui/Notice.svelte';
  import PassInput from '../ui/PassInput.svelte';

  const v = new Validator();
  let form: HTMLFormElement;
  let username = $state('');
  let password = $state('');
  /** limited: the server refuses further attempts until `until` (ms); the form waits, then is ready again. */
  let at = $state<{ is: 'ready' } | { is: 'busy' } | { is: 'failed'; error: string } | { is: 'limited'; until: number }>({ is: 'ready' });
  let now = $state(Date.now());

  // While limited, the sentence that says why the button is off counts the seconds down in place.
  $effect(() => {
    if (at.is !== 'limited') return;
    const until = at.until;
    const tick = setInterval(() => {
      now = Date.now();
      if (now >= until) at = { is: 'ready' };
    }, 250);
    return () => clearInterval(tick);
  });
  const message = $derived(
    at.is === 'failed'
      ? at.error
      : at.is === 'limited'
        ? tr('尝试次数过多，请 {n} 秒后再试', { n: Math.max(1, Math.ceil((at.until - now) / 1000)) })
        : null,
  );

  async function submit(e: SubmitEvent): Promise<void> {
    e.preventDefault();
    if (at.is === 'busy') return;
    if (at.is === 'limited') return announce(message ?? '');
    // the last attempt's answer goes first, so it never stands next to an error about this attempt
    at = { is: 'ready' };
    if (!v.check(form)) return;
    at = { is: 'busy' };
    try {
      await session.login(username.trim(), password);
      password = '';
    } catch (err) {
      if (err instanceof ApiError && err.code === 'too_many_attempts') {
        now = Date.now();
        at = { is: 'limited', until: now + (err.retryAfter ?? 60) * 1000 };
      } else at = { is: 'failed', error: errorText(err) };
      announce(message ?? errorText(err));
    }
  }
</script>

<main class="auth">
  <form method="post" novalidate class="auth__card" bind:this={form} {@attach v.attach} onsubmit={submit}>
    <div class="auth__head">
      <span class="auth__mark" aria-hidden="true"><Icon id="logo" /></span>
      <h1>{tr('登录 NanoRSS')}</h1>
    </div>
    <Field id="l-user" label={tr('用户名')} error={v.errors['l-user']}>
      <input class="input" id="l-user" name="username" autocomplete="username" required bind:value={username} autocorrect="off" autocapitalize="none" spellcheck="false" />
    </Field>
    <Field id="l-pass" label={tr('密码')} error={v.errors['l-pass']}>
      <PassInput
        id="l-pass"
        name="password"
        autocomplete="current-password"
        enterkeyhint="done"
        required
        bind:value={password}
        aria-describedby={message ? 'login-err' : undefined}
      />
    </Field>
    <!-- announced once when it appears (not every second of the countdown) -->
    {#if message}<div id="login-err"><Notice kind="danger" body={message} /></div>{/if}
    <button
      class="btn btn--primary btn--block btn--lg"
      aria-busy={at.is === 'busy' || undefined}
      aria-disabled={at.is === 'busy' || at.is === 'limited' || undefined}
      aria-describedby={at.is === 'limited' ? 'login-err' : undefined}>{tr('登录')}</button
    >
  </form>
  <Credit />
</main>
