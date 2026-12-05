<script lang="ts">
  // Add a subscription: a feed URL or site (discovery, then pick a candidate), or a GitHub repository
  // (detected as you type, with its sub-feeds). One <form> per step; Enter submits.
  import { api, sessionEpoch } from '../lib/api/client';
  import type { Candidate, Feed } from '../lib/api/types';
  import { errorText } from '../lib/errors';
  import { tr, trc } from '../lib/i18n.svelte';
  import { folderId, folderOptions, network, networkOptions } from '../lib/options';
  import { router } from '../lib/router.svelte';
  import { data } from '../lib/stores/data.svelte';
  import { shell } from '../lib/stores/shell.svelte';
  import { toast } from '../lib/ui.svelte';
  import { Validator } from '../lib/validate.svelte';
  import Dropdown from '../ui/Dropdown.svelte';
  import Field from '../ui/Field.svelte';
  import Icon from '../ui/Icon.svelte';
  import IconButton from '../ui/IconButton.svelte';
  import Modal from '../ui/Modal.svelte';
  import Rich from '../ui/Rich.svelte';

  const GITHUB_RE = /^(?:https?:\/\/github\.com\/)?([A-Za-z0-9-]+)\/([A-Za-z0-9._-]+?)(?:\.git)?\/?$/;
  const KINDS = [
    ['releases', 'Releases'],
    ['commits', 'Commits'],
    ['tags', 'Tags'],
  ] as const;

  const v = new Validator();
  let form = $state<HTMLFormElement>();
  let step = $state<'input' | 'found'>('input');
  let value = $state('');
  let netOpen = $state(false);
  let candidates = $state<Candidate[]>([]);
  let chosen = $state('');
  let kinds = $state<string[]>(['releases']);
  let folder = $state('');
  let net = $state('inherit');
  let busy = $state(false);

  // every open starts fresh
  $effect(() => {
    void shell.addSeq;
    step = 'input';
    value = '';
    netOpen = false;
    kinds = ['releases'];
    folder = '';
    net = 'inherit';
    busy = false;
    v.reset();
  });

  const gh = $derived(step === 'input' ? GITHUB_RE.exec(value.trim()) : null);
  const open = $derived(shell.dialog === 'add');

  function done(feed: Feed, name: string, mine: boolean): void {
    if (mine) shell.close();
    void Promise.all([data.loadFeeds(), data.loadCounters()]);
    toast(name, { label: tr('查看'), run: () => router.navigate(`/feed/${feed.id}`) });
  }

  async function submit(ev: SubmitEvent): Promise<void> {
    ev.preventDefault();
    if (busy || !v.check(form)) return;
    busy = true;
    const where = { folder_id: folderId(folder), ...network(net) };
    // An answer belongs to the dialog that asked. Once that one was closed (and maybe opened again, empty), a
    // subscription still counts, but nothing of the answer is put into the form.
    const epoch = sessionEpoch;
    const opened = shell.addSeq;
    const mine = (): boolean => epoch === sessionEpoch && opened === shell.addSeq && shell.dialog === 'add';
    try {
      if (gh) {
        const repo = `${gh[1]}/${gh[2]}`;
        const feeds = await api<Feed[]>('POST', '/github/repos', { repo, sources: kinds.map((kind) => ({ kind })), ...where });
        if (epoch !== sessionEpoch) return;
        // repositories are only queued by the server: follow their first fetch
        data.watchFetches();
        done(feeds[0]!, tr('已订阅 {repo} 的 {kinds}', { repo, kinds: KINDS.filter((k) => kinds.includes(k[0])).map((k) => k[1]).join(', ') }), mine());
      } else if (step === 'input') {
        const r = await api<{ candidates: Candidate[] }>('POST', '/feeds/discover', { url: value.trim(), ...network(net) });
        if (!mine()) return;
        candidates = r.candidates;
        chosen = r.candidates[0]?.url ?? '';
        step = 'found';
      } else {
        const feed = await api<Feed>('POST', '/feeds', { url: chosen, ...where });
        if (epoch !== sessionEpoch) return;
        done(feed, tr('已订阅 {name}', { name: feed.title }), mine());
      }
    } catch (e) {
      if (!mine()) return;
      step = 'input';
      v.fail('add-url', errorText(e));
    } finally {
      if (opened === shell.addSeq) busy = false;
    }
  }
</script>

{#snippet place()}
  <div class="grid2">
    <Field id="add-folder" label={trc('field', '文件夹')}><Dropdown id="add-folder" options={folderOptions()} bind:value={folder} /></Field>
    <Field id="add-net" label={tr('网络')}><Dropdown id="add-net" options={networkOptions()} bind:value={net} /></Field>
  </div>
{/snippet}
{#snippet primary(label: string)}
  <button class="btn btn--primary" aria-busy={busy || undefined} aria-disabled={busy || undefined}>{label}</button>
{/snippet}

<Modal
  {open}
  labelledby="add-title"
  dismissable={!value.trim() && step === 'input'}
  onclose={() => shell.close()}
  onopen={(d) => d.querySelector<HTMLElement>('#add-url')?.focus()}
>
  <form method="post" novalidate class="dialog__form" bind:this={form} use:v.attach onsubmit={submit}>
    <div class="dialog__head">
      <h1 id="add-title">{tr('添加订阅')}</h1>
      <IconButton icon="x" label={tr('关闭')} key="Esc" onclick={() => shell.close()} />
    </div>
    <div class="dialog__body">
      <Field id="add-url" label={tr('网址或 GitHub 仓库')} error={v.errors['add-url']}>
        {#snippet hint()}<Rich text={tr('订阅地址、网站首页或 GitHub 仓库（{example}）')}><code>owner/repo</code></Rich>{/snippet}
        <input
          class="input"
          id="add-url"
          name="url"
          type="text"
          inputmode="url"
          enterkeyhint="go"
          autocomplete="off"
          autocorrect="off"
          autocapitalize="none"
          spellcheck="false"
          required
          bind:value
          oninput={() => (step = 'input')}
        />
      </Field>
      {#if gh}
        <p class="detected">
          <Icon id="branch" /><span><Rich text={tr('GitHub 仓库 {repo}')}><strong>{gh[1]}/{gh[2]}</strong></Rich></span>
        </p>
        <fieldset>
          <legend class="legend">{tr('子源')}</legend>
          <div class="checks-inline">
            {#each KINDS as [k, label] (k)}
              <label class="pill"
                ><input
                  type="checkbox"
                  name="kinds"
                  value={k}
                  checked={kinds.includes(k)}
                  onchange={(ev) => (kinds = ev.currentTarget.checked ? [...kinds, k] : kinds.filter((x) => x !== k))}
                /><span
                  ><Icon id="check" cls="pill__on" /><Icon id="plus" cls="pill__off" />{label}</span
                ></label
              >
            {/each}
          </div>
        </fieldset>
        {@render place()}
      {:else if step === 'found' && candidates.length === 1}
        <!-- one address found: nothing to choose, the card says what will be subscribed -->
        <div>
          <p class="legend">{tr('找到这个订阅')}</p>
          <div class="choices">
            <div class="choice choice--only">
              <Icon id="rss" /><span class="choice__text"><span>{candidates[0]!.title || candidates[0]!.url}</span><small>{candidates[0]!.url}</small></span>
            </div>
          </div>
        </div>
        {@render place()}
      {:else if step === 'found'}
        <fieldset>
          <legend class="legend">{tr('找到 {n} 个订阅地址，选择一个', { n: candidates.length })}</legend>
          <div class="choices">
            {#each candidates as c (c.url)}
              <label class="choice"
                ><input type="radio" name="candidate" value={c.url} checked={chosen === c.url} onchange={() => (chosen = c.url)} /><span class="choice__text"
                  ><span>{c.title || c.url}</span><small>{c.url}</small></span
                ></label
              >
            {/each}
          </div>
        </fieldset>
        {@render place()}
      {:else}
        <div class="disclose">
          <button type="button" class="disclose__toggle" aria-expanded={netOpen} aria-controls={netOpen ? 'add-net-panel' : undefined} onclick={() => (netOpen = !netOpen)}
            ><Icon id="chevron-right" /><span class="btn__label">{tr('网络设置')}</span></button
          >
          {#if netOpen}
            <div id="add-net-panel">
              <Field id="add-net" label={tr('网络')}><Dropdown id="add-net" options={networkOptions()} bind:value={net} /></Field>
            </div>
          {/if}
        </div>
      {/if}
    </div>
    <div class="dialog__foot">
      {#if step === 'found'}
        <button type="button" class="btn" onclick={() => (step = 'input')}>{tr('返回')}</button>{@render primary(trc('verb', '订阅'))}
      {:else}
        <button type="button" class="btn" onclick={() => shell.close()}>{tr('取消')}</button>{@render primary(
          gh ? trc('verb', '订阅') : tr('查找订阅'),
        )}
      {/if}
    </div>
  </form>
</Modal>
