<script lang="ts">
  import { onMount } from 'svelte';
  import { api, sessionEpoch } from '../../lib/api/client';
  import type { Feed, GithubToken } from '../../lib/api/types';
  import { errorText } from '../../lib/errors';
  import { relative } from '../../lib/format';
  import { tr } from '../../lib/i18n.svelte';
  import { createLoad } from '../../lib/model/load.ts';
  import { begin, busy, IDLE, type EditorOp } from '../../lib/model/ops.ts';
  import { data } from '../../lib/stores/data.svelte';
  import { shell } from '../../lib/stores/shell.svelte';
  import { announce, toast } from '../../lib/ui.svelte';
  import { Validator } from '../../lib/validate.svelte';
  import Confirm from '../../ui/Confirm.svelte';
  import Failure from '../../ui/Failure.svelte';
  import Field from '../../ui/Field.svelte';
  import Group from '../../ui/Group.svelte';
  import Icon from '../../ui/Icon.svelte';
  import PageHead from '../../ui/PageHead.svelte';
  import PassInput from '../../ui/PassInput.svelte';
  import ValueRow from '../../ui/ValueRow.svelte';

  const KIND = { releases: 'Releases', commits: 'Commits', tags: 'Tags' };
  const v = new Validator();
  let form = $state<HTMLFormElement>();
  const read = $state(createLoad(() => api<GithubToken>('GET', '/github/token')));
  const token = $derived(read.state.is === 'ready' ? read.state.value : null);
  let value = $state('');

  onMount(() => read.load());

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

  // Saving and deleting exclude each other explicitly, so each control reflects only its own busy state.
  let op = $state<EditorOp>(IDLE);
  const NO_TOKEN: GithubToken = { configured: false, last4: null, login: null, state: null, validated_at: null, rate: null, cooldown_until: null };

  function save(ev: SubmitEvent): void {
    ev.preventDefault();
    if (busy(op) || !v.check(form)) return;
    const turn = begin(op, { is: 'saving' });
    if (!turn) return;
    op = turn;
    const epoch = sessionEpoch;
    void (async () => {
      try {
        const saved = await api<GithubToken>('PUT', '/github/token', { token: value.trim() });
        if (epoch !== sessionEpoch) return;
        // the answer is what the server has now: a read still on its way must not replace it
        read.set(saved);
        value = '';
        v.reset();
        announce(tr('Token 有效，已保存'));
      } catch (e) {
        if (epoch === sessionEpoch) v.fail('gh-token', errorText(e));
      } finally {
        op = IDLE;
      }
    })();
  }
  async function remove(): Promise<void> {
    const turn = begin(op, { is: 'deleting' });
    if (!turn) return;
    op = turn;
    const epoch = sessionEpoch;
    try {
      await api('DELETE', '/github/token');
      if (epoch !== sessionEpoch) return;
      // what "no token" looks like is known: no second request that could fail after the deletion succeeded
      read.set(NO_TOKEN);
      document.getElementById('gh-token')?.focus();
      announce(tr('已删除 Token'));
    } catch (e) {
      if (epoch === sessionEpoch) toast(errorText(e));
    } finally {
      op = IDLE;
    }
  }
</script>

<PageHead title="GitHub" desc={tr('订阅仓库的 Releases、Commits 或 Tags')}>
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
  {#if read.state.is === 'loading'}
    <!-- whether a token is set is not known yet: no form that would have to guess "add" or "replace" -->
    <p class="sr" role="status">{tr('加载中…')}</p>
    <div class="srow" aria-hidden="true"><span class="skeleton skeleton--label"></span><span class="skeleton skeleton--control"></span></div>
  {:else if read.state.is === 'failed'}
    <!-- whether a token is set is not known: say so, and do not offer "add" or "replace" on a guess -->
    <div class="srow"><Failure title={tr('无法读取 Token 状态')} body={errorText(read.state.error)} retry={() => read.load()} /></div>
  {:else}
  {#if token?.configured}
    <ValueRow label="Token"><code>****{token.last4}</code></ValueRow>
    {#if token.login}<ValueRow label={tr('账号')} value={token.login} />{/if}
    {#if token.rate}
      <ValueRow
        label={tr('API 额度')}
        value={tr('{remaining} / {limit} · {time}重置', { remaining: token.rate.remaining, limit: token.rate.limit, time: relative(token.rate.reset_at) })}
      />
    {/if}
  {:else if token}
    <div class="srow"><span class="srow__hint">{tr('未配置。没有 Token 时仅使用 Atom（最近约 10 条）。')}</span></div>
  {/if}
  <form method="post" novalidate class="srow srow--stack" bind:this={form} {@attach v.attach} onsubmit={save}>
    <Field id="gh-token" label={token?.configured ? tr('替换 Token') : tr('添加 Token')} error={v.errors['gh-token']}>
      <div class="inlinerow">
        <PassInput
          id="gh-token"
          name="token"
          autocomplete="off"
          placeholder="github_pat_…"
          required
          bind:value
        />
        <button class="btn btn--primary" aria-busy={op.is === 'saving' || undefined} aria-disabled={op.is === 'deleting' || undefined}
          >{tr('校验并保存')}</button
        >
        {#if token?.configured}
          <Confirm key="token" confirm={tr('确认删除')} note={tr('之后每个仓库只能取到最近约 10 条')} big disabled={op.is === 'saving'} run={remove}
            >{tr('删除')}</Confirm
          >
        {/if}
      </div>
    </Field>
  </form>
  {/if}
</Group>
<Group title={tr('已订阅仓库')} note={tr('编辑或退订请到「订阅」分区')}>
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
    <div class="srow"><span class="srow__hint">{tr('还没有订阅 GitHub 仓库')}</span></div>
  {/each}
</Group>
