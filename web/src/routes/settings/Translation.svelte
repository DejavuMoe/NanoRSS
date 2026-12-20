<script lang="ts">
  // Translation: which service, into which language, its key, and what it has cost this month. Nothing here
  // translates on its own: the service is called only when a reader presses Translate.
  import { onMount } from 'svelte';
  import { api, sessionEpoch } from '../../lib/api/client';
  import type { Settings, TranslationStatus } from '../../lib/api/types';
  import { errorText } from '../../lib/errors';
  import { tr } from '../../lib/i18n.svelte';
  import { createLoad } from '../../lib/model/load.ts';
  import { begin, busy, IDLE, type EditorOp } from '../../lib/model/ops.ts';
  import { mergeSettings, translateForm, translatePatch, type TranslateForm } from '../../lib/model/settings.ts';
  import { TARGETS, type Opt } from '../../lib/options';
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
  const key = $derived(st?.keys.find((k) => k.provider === 'azure'));
  let value = $state('');
  // saving and deleting the key exclude each other, so each control shows only its own busy state
  let op = $state<EditorOp>(IDLE);
  const testing = new Task();
  let tested = $state<{ ok: true; text: string; ms: number } | { ok: false; error: string } | null>(null);
  const clearing = new Task();
  const PROVIDERS = $derived<Opt[]>([
    ['off', tr('不启用')],
    ['azure', 'Azure Translator'],
  ]);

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
    if (busy(op) || !v.check(keyForm)) return;
    const turn = begin(op, { is: 'saving' });
    if (!turn) return;
    op = turn;
    const epoch = sessionEpoch;
    void (async () => {
      try {
        const got = await api<TranslationStatus>('PUT', '/translation/keys/azure', { key: value.trim() });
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
      const got = await api<TranslationStatus>('DELETE', '/translation/keys/azure');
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
        const got = await api<{ text: string; elapsed_ms: number }>('POST', '/translation/test');
        if (epoch === sessionEpoch) tested = { ok: true, text: got.text, ms: got.elapsed_ms };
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
{#if s.translate_provider === 'azure'}
  <Group title={tr('Azure 密钥')} note={tr('密钥加密存储，保存后只显示末四位，只发送给 Azure Translator。')}>
    {#if read.state.is === 'loading'}
      <p class="sr" role="status">{tr('加载中…')}</p>
      <div class="srow" aria-hidden="true"><span class="skeleton skeleton--label"></span><span class="skeleton skeleton--control"></span></div>
    {:else if read.state.is === 'failed'}
      <div class="srow"><Failure title={tr('无法读取翻译状态')} body={errorText(read.state.error)} retry={() => read.load()} /></div>
    {:else}
      {#if key}<ValueRow label={tr('密钥')}><code>****{key.last4}</code></ValueRow>{/if}
      <form method="post" novalidate class="srow srow--stack" bind:this={keyForm} use:v.attach onsubmit={saveKey}>
        <Field id="tr-key" label={key ? tr('更换密钥') : tr('添加密钥')} error={v.errors['tr-key']}>
          <div class="inlinerow">
            <PassInput id="tr-key" name="key" autocomplete="off" required bind:value />
            <button class="btn btn--primary" aria-busy={op.is === 'saving' || undefined} aria-disabled={op.is === 'deleting' || undefined}
              >{tr('保存')}</button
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
        <button type="button" class="btn" aria-busy={testing.busy || undefined} disabled={dirty || !key} onclick={test}
          ><Icon id="languages" /><span class="btn__label">{tr('测试')}</span></button
        >
      </Srow>
      {#if tested}
        <div class="srow">
          {#if tested.ok}
            <Notice kind="ok" role="status" title={tr('连接正常（{ms} 毫秒）', { ms: tested.ms })} body={tested.text} />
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
    <div class="srow">
      <div class="srow__text">
        <span class="srow__label">{tr('本月已送出 {n} 字符', { n: st.month_chars })}</span>
        <span class="srow__hint">{tr('NanoRSS 自己记的数，按服务商计费口径估算；Azure 免费层每月 2,000,000 字符')}</span>
        <span class="meter" aria-hidden="true"><i style:width="{Math.min(100, (st.month_chars / FREE) * 100)}%"></i></span>
      </div>
    </div>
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
