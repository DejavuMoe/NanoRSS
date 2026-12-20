<script lang="ts">
  // Translation: which service, into which language, its key, and what it has cost this month. Nothing here
  // translates on its own: the service is called only when a reader presses Translate.
  import { onMount } from 'svelte';
  import { api, sessionEpoch } from '../../lib/api/client';
  import type { Settings, TranslationStatus, TranslationTest } from '../../lib/api/types';
  import { errorText } from '../../lib/errors';
  import { tr } from '../../lib/i18n.svelte';
  import { createLoad } from '../../lib/model/load.ts';
  import { begin, busy, IDLE, type EditorOp } from '../../lib/model/ops.ts';
  import { mergeSettings, translateForm, translatePatch, type TranslateForm } from '../../lib/model/settings.ts';
  import { SERVICE, TARGETS, type Opt } from '../../lib/options';
  import { data } from '../../lib/stores/data.svelte';
  import { drafts } from '../../lib/stores/drafts.svelte';
  import { Task } from '../../lib/task.svelte';
  import { announce, toast } from '../../lib/ui.svelte';
  import { Validator } from '../../lib/validate.svelte';
  import Confirm from '../../ui/Confirm.svelte';
  import Dropdown from '../../ui/Dropdown.svelte';
  import Failure from '../../ui/Failure.svelte';
  import Field from '../../ui/Field.svelte';
  import Group from '../../ui/Group.svelte';
  import Icon from '../../ui/Icon.svelte';
  import Notice from '../../ui/Notice.svelte';
  import NumInput from '../../ui/NumInput.svelte';
  import PageHead from '../../ui/PageHead.svelte';
  import PassInput from '../../ui/PassInput.svelte';
  import Savebar from '../../ui/Savebar.svelte';
  import Srow from '../../ui/Srow.svelte';
  import SwitchRow from '../../ui/SwitchRow.svelte';
  import ValueRow from '../../ui/ValueRow.svelte';

  // Azure's free tier, a month: the meter's whole
  const FREE = 2_000_000;
  const v = new Validator();
  let root = $state<HTMLElement>();
  let keyForm = $state<HTMLFormElement>();
  let saveText = $state<HTMLElement>();
  const base = $derived(translateForm(data.settings!));
  let s = $state<TranslateForm>(drafts.get('translation') ?? translateForm(data.settings!));
  const dirty = $derived(JSON.stringify(s) !== JSON.stringify(base));
  $effect(() => drafts.keep('translation', dirty ? s : null, base));
  const saving = new Task();

  const read = $state(createLoad(() => api<TranslationStatus>('GET', '/translation')));
  const st = $derived(read.state.is === 'ready' ? read.state.value : null);
  // the service the form names; its key is saved for what is saved above, so key actions wait for unsaved changes
  const provider = $derived(s.translate_provider as 'off' | 'azure' | 'openai' | 'anthropic');
  const ai = $derived(provider === 'openai' || provider === 'anthropic');
  const baseField = $derived(provider === 'anthropic' ? 'translate_anthropic_base' : 'translate_openai_base');
  const modelField = $derived(provider === 'anthropic' ? 'translate_anthropic_model' : 'translate_openai_model');
  const key = $derived(st?.keys.find((k) => k.provider === provider));
  // the origin the saved endpoint sends to: a key saved for another one is not sent
  const origin = $derived.by(() => {
    try {
      return ai ? new URL(base[baseField]).origin : null;
    } catch {
      return null;
    }
  });
  const keyElsewhere = $derived(!!key?.origin && !!origin && key.origin !== origin);
  const KEY_TITLE: Record<string, string> = $derived({
    azure: tr('Azure 密钥'),
    openai: tr('OpenAI 兼容接口密钥'),
    anthropic: tr('Anthropic 密钥'),
  });
  const MODEL_HINT: Record<string, string> = { openai: 'gpt-5-mini', anthropic: 'claude-haiku-5-5' };
  let value = $state('');
  // saving and deleting the key exclude each other, so each control shows only its own busy state
  let op = $state<EditorOp>(IDLE);
  const testing = new Task();
  let tested = $state<({ ok: true } & TranslationTest) | { ok: false; error: string } | null>(null);
  const clearing = new Task();
  const PROVIDERS = $derived<Opt[]>([
    ['off', tr('不启用')],
    ['azure', 'Azure Translator'],
    ['openai', tr('OpenAI 兼容接口')],
    ['anthropic', tr('Anthropic 接口')],
  ]);
  /** This month's use by service: the selected one, and any that sent something. */
  const usage = $derived(
    (['azure', 'openai', 'anthropic'] as const)
      .map((p) => st?.usage.find((u) => u.provider === p) ?? { provider: p, chars: 0, tokens_in: 0, tokens_out: 0 })
      .filter((u) => u.provider === provider || u.chars > 0 || u.tokens_in + u.tokens_out > 0),
  );

  onMount(() => read.load());

  function save(): void {
    if (!v.check(root)) return;
    const epoch = sessionEpoch;
    const sent = { ...s };
    void saving.run(async () => {
      try {
        const saved = await api<Settings>('PATCH', '/settings', translatePatch(sent));
        if (epoch !== sessionEpoch) return;
        data.settings = saved;
        s = mergeSettings(s, sent, translateForm(saved));
        tested = null;
        saveText?.focus();
      } catch (e) {
        if (epoch === sessionEpoch) toast(errorText(e));
      }
    });
  }
  function saveKey(ev: SubmitEvent): void {
    ev.preventDefault();
    if (busy(op) || dirty || !v.check(keyForm)) return;
    const turn = begin(op, { is: 'saving' });
    if (!turn) return;
    op = turn;
    const epoch = sessionEpoch;
    void (async () => {
      try {
        const got = await api<TranslationStatus>('PUT', `/translation/keys/${provider}`, { key: value.trim() });
        if (epoch !== sessionEpoch) return;
        read.set(got);
        value = '';
        tested = null;
        v.reset();
        announce(tr('已保存密钥'));
      } catch (e) {
        if (epoch === sessionEpoch) v.fail('tr-key', errorText(e));
      } finally {
        op = IDLE;
      }
    })();
  }
  async function removeKey(): Promise<void> {
    const turn = begin(op, { is: 'deleting' });
    if (!turn) return;
    op = turn;
    const epoch = sessionEpoch;
    try {
      const got = await api<TranslationStatus>('DELETE', `/translation/keys/${provider}`);
      if (epoch !== sessionEpoch) return;
      read.set(got);
      tested = null;
      document.getElementById('tr-key')?.focus();
      announce(tr('已删除密钥'));
    } catch (e) {
      if (epoch === sessionEpoch) toast(errorText(e));
    } finally {
      op = IDLE;
    }
  }
  function test(): void {
    const epoch = sessionEpoch;
    void testing.run(async () => {
      try {
        const got = await api<TranslationTest>('POST', '/translation/test');
        if (epoch === sessionEpoch) tested = { ok: true, ...got };
      } catch (e) {
        if (epoch === sessionEpoch) tested = { ok: false, error: errorText(e) };
      }
    });
  }
  async function clear(): Promise<void> {
    const epoch = sessionEpoch;
    await clearing.run(async () => {
      try {
        await api('DELETE', '/translation/cache');
        if (epoch !== sessionEpoch) return;
        await read.load();
        announce(tr('已清除全部译文'));
      } catch (e) {
        if (epoch === sessionEpoch) toast(errorText(e));
      }
    });
  }
</script>

<PageHead title={tr('翻译')} desc={tr('只有读者点「翻译」时才会调用翻译服务')} />
<div class="settings__set" bind:this={root} use:v.attach>
  <Group title={tr('翻译服务')}>
    <Srow id="tr-provider" label={tr('服务商')} hint={tr('选「不启用」时，阅读器不显示翻译按钮')}>
      <Dropdown id="tr-provider" options={PROVIDERS} bind:value={s.translate_provider} />
    </Srow>
    <Srow id="tr-target" label={tr('目标语言')} hint={tr('所有文章都译成这一种语言')}>
      <Dropdown id="tr-target" options={TARGETS} bind:value={s.translate_target} />
    </Srow>
    {#if s.translate_provider === 'azure'}
      <Srow id="tr-region" label={tr('区域')} hint={tr('全球资源留空；区域资源填写创建时的区域，例如 eastasia')} error={v.errors['tr-region']}>
        <input
          class="input input--mono"
          id="tr-region"
          maxlength="32"
          pattern="[A-Za-z0-9]*"
          data-pattern-msg={tr('只能使用英文字母和数字')}
          autocorrect="off"
          autocapitalize="none"
          spellcheck="false"
          bind:value={s.translate_region}
        />
      </Srow>
    {:else if ai}
      <Srow
        id="tr-base"
        label={tr('接口地址')}
        hint={tr('公网地址须为 https；内网服务要在 NANORSS_TRANSLATE_ALLOW_CIDRS 中放行，非 80/443 端口用 NANORSS_TRANSLATE_ALLOW_PORTS')}
        error={v.errors['tr-base']}
      >
        <input
          class="input input--mono"
          id="tr-base"
          type="url"
          maxlength="512"
          required
          autocorrect="off"
          autocapitalize="none"
          spellcheck="false"
          bind:value={s[baseField]}
        />
      </Srow>
      <Srow id="tr-model" label={tr('模型')} hint={tr('服务商的模型 ID，原样发送')} error={v.errors['tr-model']}>
        <input
          class="input input--mono"
          id="tr-model"
          maxlength="128"
          required
          placeholder={MODEL_HINT[provider]}
          autocorrect="off"
          autocapitalize="none"
          spellcheck="false"
          bind:value={s[modelField]}
        />
      </Srow>
    {/if}
  </Group>
  <Group title={tr('显示')}>
    <SwitchRow label={tr('列表显示译文标题')} hint={tr('翻译过的文章，在列表里用译文标题')} bind:checked={s.translate_titles} />
    <Srow id="tr-max" label={tr('每篇最多送出')} hint={tr('超出部分保留原文，并在文末注明')} error={v.errors['tr-max']}>
      <NumInput id="tr-max" unit={tr('字符')} min="1000" max="50000" required bind:value={s.translate_max_chars} />
    </Srow>
  </Group>
</div>
<Savebar
  {dirty}
  busy={saving.busy}
  ondiscard={() => {
    s = translateForm(data.settings!);
    v.reset();
    saveText?.focus();
  }}
  onsave={save}
  bind:text={saveText}
/>
{#if provider !== 'off'}
  <Group
    title={KEY_TITLE[provider] ?? ''}
    note={ai
      ? tr('密钥加密存储，保存后只显示末四位；只发往保存时的接口地址，并且只经 https 发送。') +
        (provider === 'openai' ? tr('本机服务不需要密钥时可以不填。') : '')
      : tr('密钥加密存储，保存后只显示末四位，只发送给 Azure Translator。')}
  >
    {#if read.state.is === 'loading'}
      <p class="sr" role="status">{tr('加载中…')}</p>
      <div class="srow" aria-hidden="true"><span class="skeleton skeleton--label"></span><span class="skeleton skeleton--control"></span></div>
    {:else if read.state.is === 'failed'}
      <div class="srow"><Failure title={tr('无法读取翻译状态')} body={errorText(read.state.error)} retry={() => read.load()} /></div>
    {:else}
      {#if key}
        <ValueRow label={tr('密钥')}
          ><code>****{key.last4}</code>{#if key.origin}<span class="srow__hint">{tr('用于 {origin}', { origin: key.origin })}</span>{/if}</ValueRow
        >
        {#if keyElsewhere}
          <div class="srow"><Notice kind="warn" title={tr('密钥是为另一个接口地址保存的，请重新填写')} /></div>
        {/if}
      {/if}
      <form method="post" novalidate class="srow srow--stack" bind:this={keyForm} use:v.attach onsubmit={saveKey}>
        <Field id="tr-key" label={key ? tr('更换密钥') : tr('添加密钥')} error={v.errors['tr-key']} hint={dirty ? tr('先保存上面的更改') : undefined}>
          <div class="inlinerow">
            <PassInput id="tr-key" name="key" autocomplete="off" required bind:value />
            <button
              class="btn btn--primary"
              aria-busy={op.is === 'saving' || undefined}
              aria-disabled={op.is === 'deleting' || undefined}
              disabled={dirty}>{tr('保存')}</button
            >
            {#if key}
              <Confirm key="tr-key" confirm={tr('确认删除')} note={tr('删除后无法翻译')} big disabled={op.is === 'saving'} run={removeKey}
                >{tr('删除')}</Confirm
              >
            {/if}
          </div>
        </Field>
      </form>
      <Srow label={tr('测试连接')} hint={dirty ? tr('先保存上面的更改') : tr('用一句短文本试译，不计入缓存')}>
        <button type="button" class="btn" aria-busy={testing.busy || undefined} disabled={dirty || (!key && provider !== 'openai')} onclick={test}
          ><Icon id="languages" /><span class="btn__label">{tr('测试')}</span></button
        >
      </Srow>
      {#if tested}
        <div class="srow">
          {#if tested.ok}
            <Notice
              kind="ok"
              role="status"
              title={tr('连接正常（{ms} 毫秒）', { ms: tested.elapsed_ms })}
              body={tested.model
                ? `${tested.text} · ${tr('{model}，输入 {in} / 输出 {out} token', { model: tested.model, in: tested.tokens_in, out: tested.tokens_out })}`
                : tested.text}
            />
          {:else}
            <Notice kind="danger" role="alert" title={tr('测试失败')} body={tested.error} />
          {/if}
        </div>
      {/if}
    {/if}
  </Group>
{/if}
{#if st}
  <Group title={tr('用量与缓存')}>
    {#each usage as u (u.provider)}
      <div class="srow">
        <div class="srow__text">
          {#if u.provider === 'azure'}
            <span class="srow__label">{tr('{service}：本月已送出 {n} 字符', { service: SERVICE.azure, n: u.chars })}</span>
            <span class="srow__hint">{tr('NanoRSS 自己记的数，按服务商计费口径估算；Azure 免费层每月 2,000,000 字符')}</span>
            <span class="meter" aria-hidden="true"><i style:width="{Math.min(100, (u.chars / FREE) * 100)}%"></i></span>
          {:else}
            <span class="srow__label"
              >{tr('{service}：本月输入 {in} / 输出 {out} token', { service: PROVIDERS.find(([id]) => id === u.provider)?.[1] ?? u.provider, in: u.tokens_in, out: u.tokens_out })}</span
            >
            <span class="srow__hint">{tr('服务商在回答里报告的数，失败的请求也计入；费用以服务商账单为准')}</span>
          {/if}
        </div>
      </div>
    {/each}
    <div class="srow">
      <div class="srow__text">
        <span class="srow__label">{tr('已缓存 {n} 篇译文', { n: st.cached })}</span>
        <span class="srow__hint">{tr('删除文章时译文一起删除；换目标语言后旧译文保留')}</span>
      </div>
      {#if st.cached}
        <div class="srow__control">
          <Confirm key="tr-cache" confirm={tr('确认清除')} big running={clearing.busy} run={clear}>{tr('清除全部译文')}</Confirm>
        </div>
      {/if}
    </div>
  </Group>
{/if}
