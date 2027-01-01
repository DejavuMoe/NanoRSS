<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { api, ApiError, sessionEpoch } from '../../lib/api/client';
  import type { Proxy, ProxyScheme, ProxyTest } from '../../lib/api/types';
  import { errorText } from '../../lib/errors';
  import { tr } from '../../lib/i18n.svelte';
  import { latest } from '../../lib/model/async.ts';
  import { CLOSED, closedFor, editingId, proxyEditorKey, toggleProxyEditor, withKey, withoutKey, type ProxyEditor } from '../../lib/model/ops.ts';
  import { proxyBody, proxyForm } from '../../lib/model/proxies.ts';
  import { data } from '../../lib/stores/data.svelte';
  import { pruneProxy } from '../../lib/stores/drafts.svelte';
  import { announce, toast } from '../../lib/ui.svelte';
  import { Validator } from '../../lib/validate.svelte';
  import Confirm from '../../ui/Confirm.svelte';
  import Field from '../../ui/Field.svelte';
  import Icon from '../../ui/Icon.svelte';
  import IconButton from '../../ui/IconButton.svelte';
  import Notice from '../../ui/Notice.svelte';
  import NumInput from '../../ui/NumInput.svelte';
  import PageHead from '../../ui/PageHead.svelte';
  import PassInput from '../../ui/PassInput.svelte';
  import Rich from '../../ui/Rich.svelte';
  import Seg from '../../ui/Seg.svelte';

  const SCHEMES: [ProxyScheme, string][] = [
    ['socks5h', 'socks5h'],
    ['socks5', 'socks5'],
    ['http', 'http'],
    ['https', 'https'],
  ];
  const v = new Validator();
  let form = $state<HTMLFormElement>();
  let editor = $state<ProxyEditor>(CLOSED);
  let f = $state(proxyForm(null));
  // A stored password is never shown, so its box starts empty and an empty box means "keep it". Removing it is
  // asked for with a button of its own: the box is then off, and nothing is sent before Save.
  let clearing = $state(false);
  const hasPassword = $derived(data.proxies.some((p) => p.id === editingId(editor) && p.has_password));
  /** Per-target saving guard (`'create'` or `'edit:<id>'`) so switching editors never drops a second proxy's save. */
  let saving = $state<ReadonlySet<string>>(new Set());
  let tests = $state<Record<number, ProxyTest | 'running'>>({});
  /** Per proxy, the test whose answer may still be shown: an edit or a deletion makes a pending one stale. */
  const testRuns = new Map<number, ReturnType<typeof latest>>();
  const testsOf = (id: number): ReturnType<typeof latest> => {
    let t = testRuns.get(id);
    if (!t) testRuns.set(id, (t = latest()));
    return t;
  };
  /** The proxy a deletion was refused for (it is in use), with the server's current numbers. */
  let blocked = $state<number | null>(null);

  // "N feeds use it" and "default" change on other pages: read them again on arrival. A refusal said earlier is
  // about the numbers then; once they are read again it is gone.
  const reload = (): Promise<void> =>
    data.loadProxies().then(
      () => void (blocked = null),
      () => {},
    );
  onMount(reload);

  async function openForm(p: Proxy | null): Promise<void> {
    const next = toggleProxyEditor(editor, p ? { is: 'edit', id: p.id } : { is: 'create' });
    editor = next;
    if (next.is === 'closed') return;
    v.reset();
    f = proxyForm(p);
    clearing = false;
    blocked = null;
    await tick();
    document.getElementById('px-name')?.focus();
  }
  function save(ev: SubmitEvent): void {
    ev.preventDefault();
    if (!v.check(form)) return;
    // the form as it was submitted: the editor may be switched to another proxy while the server answers
    const at = editor;
    const key = proxyEditorKey(at);
    if (saving.has(key)) return;
    const body = proxyBody(f, clearing);
    const epoch = sessionEpoch;
    saving = withKey(saving, key);
    void (async () => {
      try {
        if (at.is === 'edit') {
          await api<Proxy>('PATCH', `/proxies/${at.id}`, body);
          if (epoch !== sessionEpoch) return;
          // an edited proxy makes the server retry the feeds that were failing; an earlier test was of the old one
          data.watchFetches();
          testsOf(at.id).cancel();
          delete tests[at.id];
        } else await api<Proxy>('POST', '/proxies', body);
        if (epoch !== sessionEpoch) return;
        // the form that was saved closes; one opened meanwhile (another proxy, or a new one) is not its to close
        const next = closedFor(editor, at);
        const closed = next !== editor;
        editor = next;
        await reload();
        if (epoch !== sessionEpoch) return;
        // Do not falsely announce "saved" while the user is actively editing a different proxy.
        if (closed || editor.is === 'closed') announce(tr('已保存'));
      } catch (e) {
        if (epoch === sessionEpoch) toast(errorText(e));
      } finally {
        saving = withoutKey(saving, key);
      }
    })();
  }
  async function test(p: Proxy): Promise<void> {
    if (tests[p.id] === 'running') return;
    const epoch = sessionEpoch;
    const current = testsOf(p.id).begin();
    tests[p.id] = 'running';
    try {
      const result = await api<ProxyTest>('POST', `/proxies/${p.id}/test`);
      if (epoch === sessionEpoch && current()) tests[p.id] = result;
    } catch (e) {
      if (epoch === sessionEpoch && current()) tests[p.id] = { ok: false, status: null, elapsed_ms: 0, error: errorText(e) };
    } finally {
      if (epoch === sessionEpoch && !current() && tests[p.id] === 'running') delete tests[p.id];
    }
  }
  async function remove(p: Proxy): Promise<void> {
    const epoch = sessionEpoch;
    try {
      await api('DELETE', `/proxies/${p.id}`);
      if (epoch !== sessionEpoch) return;
      // the form of the proxy that is gone closes (any other stays as the user left it); a test of it has nothing
      // left to say
      if (editingId(editor) === p.id) editor = CLOSED;
      testsOf(p.id).cancel();
      delete tests[p.id];
      // an unsaved default network on the General page that named it goes back to the saved one
      pruneProxy(p.id, data.settings?.default_proxy_id ? String(data.settings.default_proxy_id) : '');
      await reload();
      document.querySelector<HTMLElement>('.pagehead__actions .btn')?.focus();
      announce(tr('已删除代理 {name}', { name: p.name }));
    } catch (e) {
      if (epoch !== sessionEpoch) return;
      // the server knows who uses it; show its current numbers with the refusal
      if (e instanceof ApiError && e.code === 'in_use') {
        await reload();
        blocked = p.id;
      } else toast(errorText(e));
      void tick().then(() => document.querySelector<HTMLElement>(`[data-del="${p.id}"]`)?.focus());
    }
  }
  /** A failed test says why: the network error, else the HTTP status, else that it failed. */
  const failedText = (t: ProxyTest): string => t.error ?? (t.status ? `HTTP ${t.status}` : tr('测试失败'));
</script>

{#snippet pass()}<PassInput id="px-pass" autocomplete="new-password" disabled={clearing} bind:value={f.password} />{/snippet}
<PageHead title={tr('代理')} desc={tr('为订阅抓取指定 SOCKS5 或 HTTP 代理')}>
  {#snippet actions()}
    <!-- while a form is open its own button commits it: one primary action on the screen -->
    <button type="button" class="btn btn--primary" disabled={editor.is !== 'closed'} onclick={() => openForm(null)}
      ><Icon id="plus" /><span class="btn__label">{tr('添加代理')}</span></button
    >
  {/snippet}
</PageHead>
{#if editor.is !== 'closed'}
  <form method="post" novalidate class="group" bind:this={form} {@attach v.attach} onsubmit={save}>
    <div class="group__head"><div class="group__title"><h2>{editor.is === 'edit' ? tr('编辑代理') : tr('添加代理')}</h2></div></div>
    <div class="group__card">
      <div class="group__body">
        <p class="form__legend">
          <Rich text={tr('带 {mark} 的为必填项')}><span aria-hidden="true">*</span></Rich>
        </p>
        <div class="formgrid">
          <Field id="px-name" label={tr('名称')} req error={v.errors['px-name']}>
            <input class="input" id="px-name" maxlength="100" required bind:value={f.name} />
          </Field>
          <fieldset class="field" aria-describedby="px-scheme-hint">
            <legend class="field__label">{tr('协议')}</legend>
            <span class="field__hint" id="px-scheme-hint">{tr('socks5h 由代理解析 DNS，推荐')}</span>
            <Seg name="scheme" items={SCHEMES} bind:value={f.scheme} />
          </fieldset>
          <Field id="px-host" label={tr('主机')} hint={tr('例如 127.0.0.1 或容器名')} req error={v.errors['px-host']}>
            <input class="input" id="px-host" required bind:value={f.host} autocorrect="off" autocapitalize="none" spellcheck="false" />
          </Field>
          <Field id="px-port" label={tr('端口')} req error={v.errors['px-port']}>
            <NumInput id="px-port" min="1" max="65535" required bind:value={f.port} />
          </Field>
          <Field id="px-user" label={tr('用户名')}>
            <input class="input" id="px-user" autocomplete="off" bind:value={f.username} autocorrect="off" autocapitalize="none" spellcheck="false" />
          </Field>
          <Field id="px-pass" label={tr('密码')} hint={editor.is !== 'edit' ? tr('加密存储') : clearing ? tr('保存后清除原密码') : tr('留空则保留原密码')}>
            {#if hasPassword}
              <div class="inlinerow">
                {@render pass()}
                <!-- both labels lie in one cell, so the button is as wide as the longer one whichever it says -->
                <button
                  type="button"
                  class="btn swap"
                  onclick={() => {
                    clearing = !clearing;
                    f.password = '';
                  }}
                  ><span aria-hidden={clearing || undefined}>{tr('清除密码')}</span><span aria-hidden={!clearing || undefined}>{tr('撤销')}</span></button
                >
              </div>
            {:else}
              {@render pass()}
            {/if}
          </Field>
        </div>
      </div>
      <div class="group__foot">
        <p class="group__footnote">{tr('保存后可以在列表中测试连接')}</p>
        <div class="group__actions">
          <button type="button" class="btn" onclick={() => (editor = CLOSED)}>{tr('取消')}</button>
          <button class="btn btn--primary" aria-busy={saving.has(proxyEditorKey(editor)) || undefined}
            >{editor.is === 'edit' ? tr('保存') : tr('添加代理')}</button
          >
        </div>
      </div>
    </div>
  </form>
{/if}
{#if data.proxies.length}
<ul class="table">
  {#each data.proxies as p (p.id)}
    {const t = $derived(tests[p.id])}
    <li class="table__row">
      <!-- two lines: the name, then the address and what is known about it -->
      <div class="table__main">
        <div class="table__title">
          <span class="table__lead"><Icon id="globe" /></span><span class="table__name">{p.name}</span>{#if p.is_default}<span class="tag">{tr('默认')}</span>{/if}
        </div>
        <div class="table__sub table__sub--line table__indent">
          <span class="table__url">{p.scheme}://{p.username ? `${p.username}@` : ''}{p.host}:{p.port}</span>
          <span>{tr('{n} 个订阅使用', { n: p.feeds_using })}</span>
          {#if p.has_password}<span>{tr('已设置密码')}</span>{/if}
          {#if t === 'running'}
            <span class="status"><span class="spinner" aria-hidden="true"></span>{tr('测试中…')}</span>
          {:else if t}
            <span class="status {t.ok ? 'status--ok' : 'status--danger'}"
              ><span class="status__dot" aria-hidden="true"></span><span class="status__text"
                >{t.ok ? tr('连接正常（HTTP {status} · {ms} ms）', { status: String(t.status), ms: t.elapsed_ms }) : failedText(t)}</span
              ></span
            >
          {/if}
        </div>
      </div>
      <div class="table__actions">
        <IconButton icon="activity" label={tr('测试连接 {name}', { name: p.name })} busy={t === 'running'} onclick={() => test(p)} />
        <IconButton icon="edit" label={tr('编辑 {name}', { name: p.name })} aria-expanded={editingId(editor) === p.id} onclick={() => openForm(p)} />
        <Confirm
          key="proxy{p.id}"
          cls="iconbtn iconbtn--danger"
          name={tr('删除 {name}', { name: p.name })}
          confirm={tr('确认删除')}
          data-del={p.id}
          run={() => remove(p)}><Icon id="trash" /></Confirm
        >
      </div>
      {#if blocked === p.id}
        <div class="table__full">
          <Notice
            kind="danger"
            role="alert"
            title={tr('无法删除：代理正在使用')}
            body={p.is_default
              ? tr('{n} 个订阅使用它，且它是默认网络。请先在订阅或「通用」中改用其他网络设置。', { n: p.feeds_using })
              : tr('{n} 个订阅使用它。请先在订阅或「通用」中改用其他网络设置。', { n: p.feeds_using })}
          />
        </div>
      {/if}
    </li>
  {/each}
</ul>
{:else if editor.is === 'closed'}
  <div class="empty empty--inline">
    <Icon id="globe" cls="empty__icon" />
    <p class="empty__title">{tr('还没有代理')}</p>
    <p class="empty__body">{tr('添加代理后，可以在订阅的网络设置里选用它，或在「通用」中设为默认网络')}</p>
  </div>
{/if}
<p class="page__note">{tr('代理不可用时，使用它的订阅会抓取失败，不会改用直连。默认网络在「通用」中设置。')}</p>
