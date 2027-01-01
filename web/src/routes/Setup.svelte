<script lang="ts">
  import { ApiError } from '../lib/api/client';
  import { errorText } from '../lib/errors';
  import { tr } from '../lib/i18n.svelte';
  import { session } from '../lib/stores/session.svelte';
  import { Task } from '../lib/task.svelte';
  import { Validator } from '../lib/validate.svelte';
  import Credit from '../ui/Credit.svelte';
  import Field from '../ui/Field.svelte';
  import Icon from '../ui/Icon.svelte';
  import Notice from '../ui/Notice.svelte';
  import PassInput from '../ui/PassInput.svelte';
  import Rich from '../ui/Rich.svelte';

  const v = new Validator();
  let form: HTMLFormElement;
  let token = $state('');
  let username = $state('');
  let password = $state('');
  const creating = new Task();
  let error = $state<string | null>(null);

  /** A server error about one field is shown under that field, not at the foot of the form. */
  const FIELD_OF: Record<string, string> = { invalid_setup_token: 's-token', invalid_username: 's-user', weak_password: 's-pass' };

  function submit(e: SubmitEvent): void {
    e.preventDefault();
    // the last attempt's answer goes first, so it never stands next to an error about this attempt
    error = null;
    if (!v.check(form)) return;
    void creating.run(async () => {
      try {
        await session.setup(token.trim(), username.trim(), password);
      } catch (err) {
        const field = err instanceof ApiError ? FIELD_OF[err.code] : undefined;
        if (field) v.fail(field, errorText(err));
        else error = errorText(err);
      }
    });
  }
</script>

<main class="auth">
  <form method="post" novalidate class="auth__card" bind:this={form} {@attach v.attach} onsubmit={submit}>
    <div class="auth__head">
      <span class="auth__mark" aria-hidden="true"><Icon id="logo" /></span>
      <h1>{tr('初始化 NanoRSS')}</h1>
      <p>
        <Rich text={tr('一次性设置令牌在服务的启动日志里，是 {name} 后面的那串字符')}><code>setup_token=</code></Rich>
      </p>
    </div>
    <Field id="s-token" label={tr('设置令牌')} error={v.errors['s-token']}>
      <input class="input input--mono" id="s-token" name="setup_token" autocomplete="one-time-code" required bind:value={token} autocorrect="off" autocapitalize="none" spellcheck="false" />
    </Field>
    <Field id="s-user" label={tr('用户名')} error={v.errors['s-user']}>
      <input class="input" id="s-user" name="username" autocomplete="username" maxlength="64" required bind:value={username} autocorrect="off" autocapitalize="none" spellcheck="false" />
    </Field>
    <Field id="s-pass" label={tr('密码')} hint={tr('至少 12 个字符，不能与用户名相同')} error={v.errors['s-pass']}>
      <PassInput id="s-pass" name="password" autocomplete="new-password" minlength={12} required data-differs="s-user" bind:value={password} />
    </Field>
    {#if error}<Notice kind="danger" role="alert" body={error} />{/if}
    <button class="btn btn--primary btn--block btn--lg" aria-busy={creating.busy || undefined}>{tr('创建账户')}</button>
  </form>
  <Credit />
</main>
