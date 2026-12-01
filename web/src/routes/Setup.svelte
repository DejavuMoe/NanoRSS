<script lang="ts">
  import { errorText } from '../lib/errors';
  import { tr } from '../lib/i18n.svelte';
  import { session } from '../lib/stores/session.svelte';
  import { Validator } from '../lib/validate.svelte';
  import Credit from '../ui/Credit.svelte';
  import Field from '../ui/Field.svelte';
  import Icon from '../ui/Icon.svelte';
  import Notice from '../ui/Notice.svelte';
  import PassInput from '../ui/PassInput.svelte';

  const IDENT = { autocorrect: 'off', autocapitalize: 'none', spellcheck: false } as const;
  const v = new Validator();
  let form: HTMLFormElement;
  let token = $state('');
  let username = $state('');
  let password = $state('');
  let busy = $state(false);
  let error = $state<string | null>(null);

  async function submit(e: SubmitEvent): Promise<void> {
    e.preventDefault();
    if (busy || !v.check(form)) return;
    busy = true;
    error = null;
    try {
      await session.setup(token.trim(), username.trim(), password);
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }
</script>

<main class="auth">
  <form method="post" novalidate class="auth__card" bind:this={form} use:v.attach onsubmit={submit}>
    <div class="auth__head">
      <a class="auth__mark" href="/" aria-label="NanoRSS"><Icon id="logo" /></a>
      <h1>{tr('初始化 NanoRSS')}</h1>
      <p>
        {#each tr('一次性设置令牌已打印在服务启动日志中（{name}）。').split('{name}') as part, i (i)}{#if i}<code>setup_token</code>{/if}{part}{/each}
      </p>
    </div>
    <Field id="s-token" label={tr('设置令牌')} error={v.errors['s-token']}>
      <input class="input input--mono" id="s-token" name="setup_token" autocomplete="one-time-code" required bind:value={token} {...IDENT} />
    </Field>
    <Field id="s-user" label={tr('用户名')} error={v.errors['s-user']}>
      <input class="input" id="s-user" name="username" autocomplete="username" maxlength="64" required bind:value={username} {...IDENT} />
    </Field>
    <Field id="s-pass" label={tr('密码')} hint={tr('至少 12 个字符，不能与用户名相同')} error={v.errors['s-pass']}>
      <PassInput id="s-pass" name="password" autocomplete="new-password" minlength={12} required data-differs="s-user" bind:value={password} />
    </Field>
    {#if error}<Notice kind="danger" role="alert" body={error} />{/if}
    <button class="btn btn--primary btn--block btn--lg" class:is-busy={busy} aria-busy={busy || undefined}>{tr('创建账户')}</button>
  </form>
  <Credit cls="auth__credit" />
</main>
