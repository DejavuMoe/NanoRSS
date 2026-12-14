<script lang="ts">
  import { ApiError, sessionEpoch } from '../../lib/api/client';
  import { errorText } from '../../lib/errors';
  import { tr } from '../../lib/i18n.svelte';
  import { session } from '../../lib/stores/session.svelte';
  import { Task } from '../../lib/task.svelte';
  import { announce, toast } from '../../lib/ui.svelte';
  import { Validator } from '../../lib/validate.svelte';
  import Field from '../../ui/Field.svelte';
  import Group from '../../ui/Group.svelte';
  import Icon from '../../ui/Icon.svelte';
  import Notice from '../../ui/Notice.svelte';
  import PageHead from '../../ui/PageHead.svelte';
  import PassInput from '../../ui/PassInput.svelte';
  import Srow from '../../ui/Srow.svelte';

  const v = new Validator();
  let form = $state<HTMLFormElement>();
  let current = $state('');
  let next = $state('');
  const saving = new Task();
  let changed = $state(false);
  /** limited: the server refuses further attempts until `until` (ms); the form waits, then is ready again (as Login does). */
  let at = $state<{ is: 'ready' } | { is: 'limited'; until: number }>({ is: 'ready' });
  let now = $state(Date.now());
  $effect(() => {
    if (at.is !== 'limited') return;
    const until = at.until;
    const tick = setInterval(() => {
      now = Date.now();
      if (now >= until) at = { is: 'ready' };
    }, 250);
    return () => clearInterval(tick);
  });
  const limitText = $derived(at.is === 'limited' ? tr('尝试次数过多，请 {n} 秒后再试', { n: Math.max(1, Math.ceil((at.until - now) / 1000)) }) : null);

  function submit(ev: SubmitEvent): void {
    ev.preventDefault();
    if (at.is === 'limited') return announce(limitText ?? '');
    if (!v.check(form)) return;
    const epoch = sessionEpoch;
    void saving.run(async () => {
      changed = false;
      try {
        await session.changePassword(current, next);
        if (epoch !== sessionEpoch) return;
        current = next = '';
        v.reset();
        changed = true;
      } catch (e) {
        if (epoch !== sessionEpoch) return;
        const t = errorText(e);
        if (e instanceof ApiError && e.code === 'too_many_attempts') {
          now = Date.now();
          at = { is: 'limited', until: now + (e.retryAfter ?? 60) * 1000 };
          announce(limitText ?? t);
        } else if (e instanceof ApiError && e.code === 'wrong_password') v.fail('a-cur', t);
        else if (e instanceof ApiError && e.code === 'weak_password') v.fail('a-new', t);
        else toast(t);
      }
    });
  }
</script>

<PageHead title={tr('账户')} />
<form method="post" novalidate class="group" bind:this={form} use:v.attach onsubmit={submit}>
  <div class="group__head"><div class="group__title"><h2>{tr('修改密码')}</h2></div></div>
  <div class="group__card">
    <div class="group__body">
      {#if changed}<Notice kind="ok" role="status" body={tr('密码已修改，其他会话已退出')} />{/if}
      <div class="formstack">
        <input type="text" id="a-user" name="username" autocomplete="username" value={session.username ?? ''} hidden readonly />
        <Field id="a-cur" label={tr('当前密码')} error={v.errors['a-cur']}>
          <PassInput id="a-cur" name="current_password" autocomplete="current-password" required bind:value={current} />
        </Field>
        <Field id="a-new" label={tr('新密码')} hint={tr('至少 12 个字符，不能与用户名相同')} error={v.errors['a-new']}>
          <PassInput id="a-new" name="new_password" autocomplete="new-password" minlength={12} required data-differs="a-user" bind:value={next} />
        </Field>
      </div>
      <!-- the seconds count down in place; announced once when it appears -->
      {#if limitText}<div id="account-limit"><Notice kind="danger" body={limitText} /></div>{/if}
    </div>
    <div class="group__foot">
      <p class="group__footnote">{tr('修改后，其他设备上的登录会退出')}</p>
      <div class="group__actions">
        <button
          class="btn btn--primary"
          aria-busy={saving.busy || undefined}
          aria-disabled={at.is === 'limited' || undefined}
          aria-describedby={at.is === 'limited' ? 'account-limit' : undefined}>{tr('修改密码')}</button
        >
      </div>
    </div>
  </div>
</form>
<Group title={tr('会话')}>
  <Srow label={tr('当前登录')} hint={session.username ?? ''}>
    <button type="button" class="btn" onclick={() => session.logout().catch((e: unknown) => toast(errorText(e)))}><Icon id="logout" /><span class="btn__label">{tr('退出登录')}</span></button>
  </Srow>
</Group>
