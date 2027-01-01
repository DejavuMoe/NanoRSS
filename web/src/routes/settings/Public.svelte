<script lang="ts">
  // One public page per instance: the owner picks feeds and folders; their entries are merged into
  // /p/{slug} with RSS, Atom and JSON Feed. Every row is always rendered; switching things off dims
  // rows instead of removing them, so nothing jumps. Changes are committed with the save bar.
  import { onDestroy, onMount } from 'svelte';
  import { api, ApiError, sessionEpoch } from '../../lib/api/client';
  import type { Collection, Feed } from '../../lib/api/types';
  import { errorDetail, errorText } from '../../lib/errors';
  import { tr } from '../../lib/i18n.svelte';
  import { publicZhOptions, serviceName, targetName } from '../../lib/options';
  import { latest } from '../../lib/model/async.ts';
  import { begin, busy, IDLE, type PublicOp } from '../../lib/model/ops.ts';
  import { mergePublic, NEW_PAGE, publicForm, revivedPage, samePage, type PublicForm } from '../../lib/model/public.ts';
  import { data } from '../../lib/stores/data.svelte';
  import { drafts } from '../../lib/stores/drafts.svelte';
  import { announce, toast } from '../../lib/ui.svelte';
  import { Validator } from '../../lib/validate.svelte';
  import Confirm from '../../ui/Confirm.svelte';
  import Dropdown from '../../ui/Dropdown.svelte';
  import Field from '../../ui/Field.svelte';
  import Failure from '../../ui/Failure.svelte';
  import Group from '../../ui/Group.svelte';
  import Icon from '../../ui/Icon.svelte';
  import IconButton from '../../ui/IconButton.svelte';
  import FeedIcon from '../../ui/FeedIcon.svelte';
  import NumInput from '../../ui/NumInput.svelte';
  import PageHead from '../../ui/PageHead.svelte';
  import Savebar from '../../ui/Savebar.svelte';
  import Seg from '../../ui/Seg.svelte';
  import Srow from '../../ui/Srow.svelte';
  import SwitchRow from '../../ui/SwitchRow.svelte';

  const v = new Validator();
  let root = $state<HTMLElement>();
  let saveText = $state<HTMLElement>();
  let col = $state<Collection | null>(null);
  let base = $state<PublicForm>(publicForm(NEW_PAGE));
  let c = $state<PublicForm>(publicForm(NEW_PAGE));
  // Until the page's settings have arrived there is no form: an editable form of defaults would look like
  // "nothing is published" and would be overwritten when the answer comes.
  const loads = latest();
  let op = $state<PublicOp>(IDLE);
  let copied = $state<string | null>(null);
  let copyTimer = 0;
  onDestroy(() => {
    loads.cancel();
    clearTimeout(copyTimer);
  });
  const dirty = $derived(!samePage(c, base));
  /**
   * What the section shows: its settings on their way, a failure to read them (until a retry is answered), or the
   * form. Only once the form is on screen does the section say whether it has unsaved changes: until its settings
   * arrive it has nothing to compare, and changes that wait from an earlier visit must not be dropped.
   */
  type View = { is: 'loading' } | { is: 'failed'; error: unknown } | { is: 'ready' };
  let view = $state<View>({ is: 'loading' });
  $effect(() => {
    if (view.is === 'ready') drafts.keep('public', dirty ? c : null, base, samePage);
  });

  function use(x: Collection | null): void {
    col = x;
    base = publicForm(x ?? NEW_PAGE);
    c = publicForm(base);
  }
  async function load(): Promise<void> {
    const current = loads.begin();
    const epoch = sessionEpoch;
    try {
      const list = await api<Collection[]>('GET', '/collections');
      if (epoch !== sessionEpoch || !current()) return;
      use(list[0] ?? null);
      // changes that were left unsaved are on screen again (a copy: typing does not change what waits)
      const kept = drafts.get('public');
      if (kept) c = revivedPage(kept, data.feeds, data.folders);
      view = { is: 'ready' };
    } catch (error) {
      if (epoch !== sessionEpoch || !current()) return;
      if (view.is !== 'ready') view = { is: 'failed', error };
    }
  }
  onMount(load);

  const home = $derived(col ? `${location.origin}/p/${col.slug}` : '');
  const links = $derived([
    [tr('网页'), home, true],
    ['RSS', `${home}/feed.xml`, !!col?.publish_feeds],
    ['Atom', `${home}/feed.atom`, !!col?.publish_feeds],
    ['JSON Feed', `${home}/feed.json`, !!col?.publish_feeds],
    ['OPML', `${home}/subscriptions.opml`, !!col?.publish_opml],
  ] as const);
  const live = $derived(!!col?.enabled);
  const priv = (f: Feed): boolean => !!f.github?.private;
  const feedIds = $derived(new Set(c.feed_ids));
  const folderIds = $derived(new Set(c.folder_ids));
  const nFeeds = $derived(
    data.feeds.filter((f) => !priv(f) && (feedIds.has(f.id) || (f.folder_id != null && folderIds.has(f.folder_id)))).length,
  );

  function toggle(list: 'feed_ids' | 'folder_ids', id: number, on: boolean): void {
    c[list] = on ? [...c[list], id] : c[list].filter((x) => x !== id);
  }
  function save(): void {
    if (busy(op) || !v.check(root)) return;
    const turn = begin(op, { is: 'saving' });
    if (!turn) return;
    op = turn;
    const sent = publicForm(c);
    const body = { ...sent, description: sent.description?.trim() || null, slug: sent.slug || undefined };
    if (col && body.slug === col.slug) delete body.slug;
    const target = col;
    const epoch = sessionEpoch;
    void (async () => {
      try {
        const saved = target
          ? await api<Collection>('PATCH', `/collections/${target.id}`, body)
          : await api<Collection>('POST', '/collections', body);
        if (epoch !== sessionEpoch) return;
        col = saved;
        const nextBase = publicForm(saved);
        base = nextBase;
        c = mergePublic(c, sent, nextBase);
        saveText?.focus();
      } catch (e) {
        if (epoch !== sessionEpoch) return;
        const t = errorText(e);
        // what is wrong with the address is said under the address
        if (e instanceof ApiError && (e.code === 'slug_taken' || e.code === 'invalid_slug')) v.fail('slug', t);
        else toast(t);
      } finally {
        op = IDLE;
      }
    })();
  }
  function discard(): void {
    if (busy(op)) return;
    c = publicForm(base);
    v.reset();
    saveText?.focus();
  }
  // The address rows change in place: that is the result.
  async function rotate(): Promise<void> {
    if (!col) return;
    const turn = begin(op, { is: 'rotating' });
    if (!turn) return;
    op = turn;
    const target = col;
    const prevSlug = target.slug;
    const epoch = sessionEpoch;
    try {
      const x = await api<Collection>('PATCH', `/collections/${target.id}`, { rotate_slug: true });
      if (epoch !== sessionEpoch) return;
      col = x;
      base.slug = x.slug;
      if (c.slug === prevSlug) c.slug = x.slug;
      announce(tr('已更换地址，旧链接已失效'));
    } catch (e) {
      if (epoch === sessionEpoch) toast(errorText(e));
    } finally {
      op = IDLE;
    }
  }
  // "Uncategorised" is not a folder: its checkbox picks the feeds that are there now, one by one.
  const loose = $derived(data.feedsIn(null).filter((f) => !priv(f)));
  const looseOn = $derived(loose.filter((f) => feedIds.has(f.id)).length);
  function toggleLoose(on: boolean): void {
    const ids = new Set(loose.map((f) => f.id));
    c.feed_ids = [...c.feed_ids.filter((x) => !ids.has(x)), ...(on ? ids : [])];
  }
  // Public output uses the translation the reader shows; none while translation is off. Rows that do not apply
  // now are dimmed, never removed or locked: their choices can still be set for later.
  const service = $derived(data.settings?.translate_provider ?? 'off');
  const trOn = $derived(service !== 'off');
  const trDesc = $derived(
    trOn
      ? tr('只使用你在阅读器里翻译过、之后原文没有更新的译文（当前：{lang} · {service}）。访问公开页面不会发起翻译请求。', {
          lang: targetName(data.settings?.translate_target ?? ''),
          service: serviceName(service),
        })
      : tr('翻译服务未开启，公开页面只显示原文。可以在“翻译”设置中选择服务。'),
  );
  const fieldsHint = $derived(
    c.show_content === 'title' && c.translate_fields === 'body'
      ? tr('“每篇文章显示”是“仅标题”，只用于正文的译文不会出现')
      : tr('“摘要”模式下，摘要从译文正文重新提取'),
  );
  const MODES = $derived<[string, string][]>([
    ['off', tr('关闭')],
    ['replace', tr('替换原文')],
    ['bilingual', tr('双语对照')],
  ]);
  async function copy(text: string): Promise<void> {
    try {
      await navigator.clipboard.writeText(text);
      copied = text;
      announce(tr('已复制'));
      clearTimeout(copyTimer);
      copyTimer = window.setTimeout(() => {
        if (copied === text) copied = null;
      }, 1600);
    } catch {
      toast(tr('无法复制，请手动选中地址复制'));
    }
  }
</script>

{#snippet member(f: Feed, viaFolder: boolean)}
  <label class={['member member--child', { 'is-disabled': priv(f) || viaFolder }]}
    ><input
      type="checkbox"
      class="box"
      checked={(viaFolder || feedIds.has(f.id)) && !priv(f)}
      disabled={priv(f) || viaFolder}
      onchange={(ev) => toggle('feed_ids', f.id, ev.currentTarget.checked)}
    /><FeedIcon feed={f} /><span class="member__name" dir="auto">{f.title}</span
    >{#if priv(f)}<span class="member__note member__note--warn">{tr('仓库非公开')}</span>{:else if viaFolder}<span class="member__note"
        >{tr('随文件夹')}</span
      >{/if}{#if !f.enabled}<span class="member__note">{tr('已停用，不会输出')}</span>{/if}</label
  >
{/snippet}

<PageHead title={tr('公开页面')} desc={tr('把选中的订阅和文件夹汇总到一个只读页面，同时输出 RSS、Atom 和 JSON Feed。访问不需要登录。')}>
  {#snippet actions()}
    {#if live}
      <a class="btn" href={home} target="_blank" rel="noopener noreferrer"><Icon id="external" /><span class="btn__label">{tr('打开公开页面')}</span></a>
    {:else}
      <button type="button" class="btn" disabled><Icon id="external" /><span class="btn__label">{tr('打开公开页面')}</span></button>
    {/if}
  {/snippet}
</PageHead>
{#snippet skeletons(title: string, rows: number[])}
  <Group {title}>
    {#each rows as i (i)}
      <div class="srow" aria-hidden="true"><span class="skeleton skeleton--label"></span><span class="skeleton skeleton--control"></span></div>
    {/each}
  </Group>
{/snippet}
{#if view.is === 'loading'}
  <p class="sr" role="status">{tr('加载中…')}</p>
  {@render skeletons(tr('发布'), [0, 1, 2, 3])}
  {@render skeletons(tr('公开的订阅'), [0, 1, 2, 3, 4])}
{:else if view.is === 'failed'}
  <Failure title={tr('无法加载公开页面的设置')} body={errorText(view.error)} detail={errorDetail(view.error)} retry={load} />
{:else}
<div class="settings__set" bind:this={root} {@attach v.attach}>
  <Group title={tr('发布')}>
    <SwitchRow label={tr('公开这个页面')} hint={tr('关闭后，页面和 RSS 输出都返回 404')} bind:checked={c.enabled} />
    <div class="srow srow--stack">
      <Field id="slug" label={tr('地址')} hint={tr('3–64 个小写字母、数字或连字符')} error={v.errors.slug}>
        <div class="slug">
          <span class="affix"
            ><span class="affix__text">/p/</span><input
              class="affix__input input--mono"
              id="slug"
              name="slug"
              minlength="3"
              maxlength="64"
              pattern="[a-z0-9\-]{'{'}3,64}"
              required={!!col}
              autocorrect="off"
              autocapitalize="none"
              spellcheck="false"
              bind:value={c.slug}
            /></span
          >
          <!-- always there, so the address box has one width; before the page is created there is nothing to replace -->
          <Confirm key="rotate" cls="btn" confirm={tr('确认更换')} note={tr('旧链接会立即失效')} big disabled={!col || op.is === 'saving'} run={rotate}
            ><Icon id="refresh" /><span class="btn__label">{tr('随机地址')}</span></Confirm
          >
        </div>
      </Field>
    </div>
    {#each links as [name, url, shown] (name)}
      {const on = $derived(live && shown)}
      <div class={['srow srow--link', { 'is-off': !on }]}>
        <span class="srow__label">{name}</span><span class={['srow__url', { 'srow__url--none': !shown || !col }]}
          >{shown && col ? url : tr('未公开')}</span
        >
        <span class="srow__actions">
          <IconButton
            icon={copied === url ? 'check' : 'copy'}
            label={tr('复制 {name} 地址', { name })}
            cls={copied === url ? 'is-done' : ''}
            disabled={!on}
            onclick={() => copy(url)}
          />
          {#if on}
            <a
              class="iconbtn"
              href={url}
              target="_blank"
              rel="noopener noreferrer"
              aria-label={tr('在新标签页打开 {name} 地址', { name })}
              data-tip={tr('在新标签页打开')}><Icon id="external" /></a
            >
          {:else}
            <button type="button" class="iconbtn" aria-label={tr('在新标签页打开 {name} 地址', { name })} disabled><Icon id="external" /></button>
          {/if}
        </span>
      </div>
    {/each}
  </Group>
  <Group title={tr('公开的订阅')} desc={tr('选中文件夹会包含其中现有及以后加入的订阅。非公开的 GitHub 仓库不会出现在公开页面。')}>
    {#snippet badge()}<span class="group__count">{tr('已选 {n} 个订阅', { n: nFeeds })}</span>{/snippet}
    {#if !data.feeds.length && !data.folders.length}
      <div class="srow"><span class="srow__hint">{tr('还没有订阅。添加订阅后，可以在这里选择要公开的订阅和文件夹。')}</span></div>
    {:else}
    <div class="members">
      {#each data.folders as fo (fo.id)}
        {const on = $derived(folderIds.has(fo.id))}
        <label class="member member--folder"
          ><input type="checkbox" class="box" checked={on} onchange={(ev) => toggle('folder_ids', fo.id, ev.currentTarget.checked)} /><Icon
            id="folder"
            cls="member__icon"
          /><span class="member__name" dir="auto">{fo.name}</span><span class="member__note">{tr('{n} 个订阅', { n: data.feedsIn(fo.id).length })}</span></label
        >
        {#each data.feedsIn(fo.id) as f (f.id)}{@render member(f, on)}{/each}
      {/each}
      {#if data.feedsIn(null).length}
        <label class="member member--folder"
          ><input
            type="checkbox"
            class="box"
            checked={looseOn > 0 && looseOn === loose.length}
            indeterminate={looseOn > 0 && looseOn < loose.length}
            disabled={!loose.length}
            onchange={(ev) => toggleLoose(ev.currentTarget.checked)}
          /><Icon id="folder" cls="member__icon" /><span class="member__name">{tr('未分类')}</span><span class="member__note"
            >{tr('不含以后新增的订阅')}</span
          ></label
        >
        {#each data.feedsIn(null) as f (f.id)}{@render member(f, false)}{/each}
      {/if}
    </div>
    {/if}
  </Group>
  <Group title={tr('页面信息')} pad>
    <div class="formstack">
      <Field id="pub-title" label={tr('标题')} error={v.errors['pub-title']}>
        <input class="input" id="pub-title" maxlength="200" required bind:value={c.title} />
      </Field>
      <Field id="pub-desc" label={tr('简介')} hint={tr('显示在公开页面标题下方，可留空')}>
        <textarea class="textarea" id="pub-desc" maxlength="1000" rows="2" bind:value={c.description}></textarea>
      </Field>
    </div>
  </Group>
  <Group title={tr('输出内容')}>
    <Srow label={tr('每篇文章显示')}>
      <Seg
        name="show_content"
        label={tr('每篇文章显示')}
        items={[
          ['title', tr('仅标题')],
          ['summary', tr('摘要')],
          ['full', tr('全文')],
        ]}
        bind:value={c.show_content}
      />
    </Srow>
    <Srow id="max-items" label={tr('最多输出')} hint={tr('更早的文章不会出现在页面和 RSS 输出中')} error={v.errors['max-items']}>
      <NumInput id="max-items" unit={tr('篇')} min="1" max="500" required bind:value={c.max_items} />
    </Srow>
    <SwitchRow label={tr('提供 RSS 输出')} hint={tr('关闭后，RSS、Atom 和 JSON Feed 地址返回 404，页面上也不再列出它们')} bind:checked={c.publish_feeds} />
    <SwitchRow label={tr('隐藏来源网站与订阅地址')} hint={tr('只显示订阅名称')} bind:checked={c.hide_source_urls} />
    <SwitchRow label={tr('禁止搜索引擎索引')} bind:checked={c.noindex} />
    <SwitchRow label={tr('公开 OPML')} hint={tr('会暴露所选订阅的地址')} bind:checked={c.publish_opml} />
  </Group>
  <Group title={tr('语言')} desc={trDesc}>
    <Srow id="pub-zh" label={tr('简繁转换')} hint={tr('转换原文的标题、摘要和正文，不改动保存的内容，译文不转换。跟随阅读器时，各订阅可以单独设置')}>
      <Dropdown id="pub-zh" options={publicZhOptions()} bind:value={c.zh_convert} />
    </Srow>
    <Srow cls={trOn ? '' : 'is-off'} label={tr('网页使用译文')} hint={tr('替换：有译文的文章只显示译文；双语：原文在前，译文在后')}>
      <Seg name="translate_page" label={tr('网页使用译文')} items={MODES} bind:value={c.translate_page} />
    </Srow>
    <Srow
      cls={trOn && c.publish_feeds ? '' : 'is-off'}
      label={tr('RSS 输出使用译文')}
      hint={c.publish_feeds ? tr('已订阅的阅读器可能把之后才翻译的文章显示为“已更新”') : tr('RSS 输出已关闭，这一项暂不生效')}
    >
      <Seg name="translate_feeds" label={tr('RSS 输出使用译文')} items={MODES} bind:value={c.translate_feeds} />
    </Srow>
    <Srow cls={trOn && (c.translate_page !== 'off' || c.translate_feeds !== 'off') ? '' : 'is-off'} label={tr('译文用于')} hint={fieldsHint}>
      <Seg
        name="translate_fields"
        label={tr('译文用于')}
        items={[
          ['title', tr('标题')],
          ['body', tr('正文')],
          ['both', tr('标题和正文')],
        ]}
        bind:value={c.translate_fields}
      />
    </Srow>
  </Group>
</div>
<p class="page__note">{tr('不会公开阅读状态、星标、错误信息或代理配置')}</p>
<Savebar {dirty} busy={op.is === 'saving'} disabled={op.is === 'rotating'} ondiscard={discard} onsave={save} bind:text={saveText} />
{/if}
