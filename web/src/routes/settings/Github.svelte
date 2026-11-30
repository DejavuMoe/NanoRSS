<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../../lib/api/client';
  import type { Feed, GithubToken } from '../../lib/api/types';
  import { errorText } from '../../lib/errors';
  import { relative } from '../../lib/format';
  import { tr } from '../../lib/i18n.svelte';
  import { data } from '../../lib/stores/data.svelte';
  import { shell } from '../../lib/stores/shell.svelte';
  import { confirmer, toast } from '../../lib/ui.svelte';
  import { Validator } from '../../lib/validate.svelte';
  import Field from '../../ui/Field.svelte';
  import Group from '../../ui/Group.svelte';
  import Icon from '../../ui/Icon.svelte';
  import PageHead from '../../ui/PageHead.svelte';
  import PassInput from '../../ui/PassInput.svelte';
  import ValueRow from '../../ui/ValueRow.svelte';

  const KIND = { releases: 'Releases', commits: 'Commits', tags: 'Tags' };
  const v = new Validator();
  let form = $state<HTMLFormElement>();
  let token = $state<GithubToken | null>(null);
  let value = $state('');
  let busy = $state(false);

  onMount(() => {
    api<GithubToken>('GET', '/github/token').then(
      (t) => (token = t),
      (e: unknown) => toast(errorText(e)),
    );
  });

  const repos = $derived.by(() => {
    const m = new Map<string, { name: string; feeds: Feed[]; private: boolean }>();
    for (const f of data.feeds) {
      if (!f.github) continue;
      const k = `${f.github.owner}/${f.github.name}`;
      const r = m.get(k) ?? { name: k, feeds: [], private: false };
      r.feeds.push(f);
      r.private ||= f.github.private;
      m.set(k, r);
    }
    return [...m.values()];
  });

  async function save(ev: SubmitEvent): Promise<void> {
    ev.preventDefault();
    if (busy || !v.check(form)) return;
    busy = true;
    try {
      token = await api<GithubToken>('PUT', '/github/token', { token: value.trim() });
      value = '';
      v.reset();
      toast(tr('Token 有效，已保存'));
    } catch (e) {
      v.fail('gh-token', errorText(e));
    } finally {
      busy = false;
    }
  }
  function remove(el: HTMLElement): void {
    confirmer.ask(el, {
      key: 'token',
      title: tr('删除 GitHub Token？'),
      body: tr('之后只能通过 Atom 获取每个仓库最近约 10 条。'),
      confirm: tr('删除'),
      run: async () => {
        try {
          await api('DELETE', '/github/token');
          token = await api<GithubToken>('GET', '/github/token');
          document.getElementById('gh-token')?.focus();
          toast(tr('已删除 Token'));
        } catch (e) {
          toast(errorText(e));
        }
      },
    });
  }
</script>

<PageHead title="GitHub" desc={tr('订阅仓库的 Releases、Commits 或 Tags。')}>
  {#snippet actions()}
    <button type="button" class="btn btn--primary" onclick={() => shell.open('add')}
      ><Icon id="plus" /><span class="btn__label">{tr('订阅仓库')}</span></button
    >
  {/snippet}
</PageHead>
<Group
  title="Token"
  note={tr(
    '建议使用 fine-grained personal access token：Repository access 选「Public repositories (read-only)」，不授予任何权限，有效期 90–180 天。Token 加密存储，只发送给 api.github.com。',
  )}
>
  {#snippet badge()}
    {#if token?.state === 'valid'}<span class="tag tag--ok">{tr('有效')}</span>{:else if token?.state === 'invalid'}<span class="tag tag--warn"
        >{tr('无效')}</span
      >{/if}
  {/snippet}
  {#if token?.configured}
    <ValueRow label="Token"><code>****{token.last4}</code></ValueRow>
    {#if token.login}<ValueRow label={tr('账号')} value={token.login} />{/if}
    {#if token.rate}
      <ValueRow
        label={tr('API 额度')}
        value={tr('{remaining} / {limit}，{time}重置', { remaining: token.rate.remaining, limit: token.rate.limit, time: relative(token.rate.reset_at) })}
      />
    {/if}
  {:else if token}
    <div class="srow"><span class="srow__hint">{tr('未配置。没有 Token 时仅使用 Atom（最近约 10 条）。')}</span></div>
  {/if}
  <form method="post" novalidate class="srow srow--stack" bind:this={form} use:v.attach onsubmit={save}>
    <Field id="gh-token" label={token?.configured ? tr('替换 Token') : tr('添加 Token')} error={v.errors['gh-token']}>
      <div class="inlinerow">
        <PassInput
          id="gh-token"
          name="token"
          autocomplete="off"
          autocorrect="off"
          autocapitalize="none"
          spellcheck="false"
          placeholder="github_pat_…"
          required
          bind:value
        />
        <button class="btn btn--primary" class:is-busy={busy} aria-busy={busy || undefined}>{tr('校验并保存')}</button>
        {#if token?.configured}
          <button
            type="button"
            class="btn btn--danger"
            aria-haspopup="dialog"
            aria-expanded={confirmer.open('token')}
            onclick={(ev) => remove(ev.currentTarget)}>{tr('删除')}</button
          >
        {/if}
      </div>
    </Field>
  </form>
</Group>
<Group title={tr('已订阅仓库')} note={tr('编辑或退订请到「订阅」分区。')}>
  {#each repos as r (r.name)}
    <div class="srow srow--repo">
      <div class="srow__text">
        <span class="srow__label"><Icon id="branch" cls="srow__icon" />{r.name}</span>
        {#if r.private}<span class="status status--warn"><span class="status__dot" aria-hidden="true"></span>{tr('仓库已不再公开，已从公开页面移除')}</span>{/if}
      </div>
      <div class="srow__control chips">
        {#each r.feeds as f (f.id)}
          <a class="chip" href="/feed/{f.id}"
            >{KIND[f.github!.kind]}{#if f.github!.branch}<span class="chip__meta">{f.github!.branch}</span>{/if}</a
          >
        {/each}
      </div>
    </div>
  {:else}
    <div class="srow"><span class="srow__hint">{tr('还没有订阅 GitHub 仓库。')}</span></div>
  {/each}
</Group>
