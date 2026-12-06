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
  // Typing an address, or the addresses found for it with the one picked: the candidates exist only in `found`.
  type Stage = { is: 'input' } | { is: 'found'; candidates: Candidate[]; chosen: string };
  let stage = $state<Stage>({ is: 'input' });
  let value = $state('');
  let netOpen = $state(false);
  let kinds = $state<string[]>(['releases']);
  let folder = $state('');
  let net = $state('inherit');
  let busy = $state(false);

  // every open starts fresh
  $effect(() => {
    void shell.addSeq;
    stage = { is: 'input' };
    value = '';
    netOpen = false;
    kinds = ['releases'];
    folder = '';
    net = 'inherit';
    busy = false;
    v.reset();
  });

  const gh = $derived(stage.is === 'input' ? GITHUB_RE.exec(value.trim()) : null);
  const open = $derived(shell.dialog === 'add');

  function done(feeds: Feed[], name: string, mine: boolean): void {
    if (mine) shell.close();
    // the server reuses the id of the newest feed once it is gone: this one is not the unsubscribed feed that had it
    data.addFeeds(feeds);
    void Promise.all([data.loadFeeds(), data.loadCounters()]);
    toast(name, { label: tr('查看'), run: () => router.navigate(`/feed/${feeds[0]!.id}`) });
  }

  async function submit(ev: SubmitEvent): Promise<void> {
    ev.preventDefault();
    if (busy || !v.check(form)) return;
    busy = true;
    const at = stage;
    const where = { folder_id: folderId(folder), ...network(net) };
    // An answer belongs to the dialog that asked. Once that one was closed (and maybe opened again, empty), a
    // subscription still counts, but nothing of the answer is put into the form.
    const epoch = sessionEpoch;
    const opened = shell.addSeq;
    const mine = (): boolean => epoch === sessionEpoch && opened === shell.addSeq && shell.dialog === 'add';
    // A discovery answers for the address and route it was asked with: when either was edited meanwhile it is dropped.
    const sent = { url: value.trim(), net };
    const asked = (): boolean => mine() && value.trim() === sent.url && net === sent.net;
    try {
      if (gh) {
        const repo = `${gh[1]}/${gh[2]}`;
        const feeds = await api<Feed[]>('POST', '/github/repos', { repo, sources: kinds.map((kind) => ({ kind })), ...where });
        if (epoch !== sessionEpoch) return;
        // repositories are only queued by the server: follow their first fetch
        data.watchFetches();
        done(feeds, tr('已订阅 {repo} 的 {kinds}', { repo, kinds: KINDS.filter((k) => kinds.includes(k[0])).map((k) => k[1]).join(', ') }), mine());
      } else if (at.is === 'input') {
        const r = await api<{ candidates: Candidate[] }>('POST', '/feeds/discover', { url: sent.url, ...network(sent.net) });
        if (!asked()) return;
        stage = { is: 'found', candidates: r.candidates, chosen: r.candidates[0]?.url ?? '' };
      } else {
        const feed = await api<Feed>('POST', '/feeds', { url: at.chosen, ...where });
        if (epoch !== sessionEpoch) return;
        done([feed], tr('已订阅 {name}', { name: feed.title }), mine());
      }
    } catch (e) {
      // a discovery that failed for an address that is no longer in the box says nothing about the one that is
      if (at.is === 'input' && !gh ? !asked() : !mine()) return;
      stage = { is: 'input' };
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
  dismissable={!value.trim() && stage.is === 'input'}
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
          oninput={() => {
            if (stage.is !== 'input') stage = { is: 'input' };
          }}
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
      {:else if stage.is === 'found' && stage.candidates.length === 1}
        {@const only = stage.candidates[0]!}
        <!-- one address found: nothing to choose, the card says what will be subscribed -->
        <div>
          <p class="legend">{tr('找到这个订阅')}</p>
          <div class="choices">
            <div class="choice choice--only">
              <Icon id="rss" /><span class="choice__text"><span>{only.title || only.url}</span><small>{only.url}</small></span>
            </div>
          </div>
        </div>
        {@render place()}
      {:else if stage.is === 'found'}
        {@const found = stage}
        <fieldset>
          <legend class="legend">{tr('找到 {n} 个订阅地址，选择一个', { n: found.candidates.length })}</legend>
          <div class="choices">
            {#each found.candidates as c (c.url)}
              <label class="choice"
                ><input type="radio" name="candidate" value={c.url} checked={found.chosen === c.url} onchange={() => (found.chosen = c.url)} /><span class="choice__text"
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
      {#if stage.is === 'found'}
        <button type="button" class="btn" onclick={() => (stage = { is: 'input' })}>{tr('返回')}</button>{@render primary(trc('verb', '订阅'))}
      {:else}
        <button type="button" class="btn" onclick={() => shell.close()}>{tr('取消')}</button>{@render primary(
          gh ? trc('verb', '订阅') : tr('查找订阅'),
        )}
      {/if}
    </div>
  </form>
</Modal>
