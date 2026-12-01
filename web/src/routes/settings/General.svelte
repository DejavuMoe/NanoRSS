<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../../lib/api/client';
  import type { Backup, Settings, SystemStatus } from '../../lib/api/types';
  import { errorText } from '../../lib/errors';
  import { bytes, dateTime } from '../../lib/format';
  import { i18n, tr, type LangPref } from '../../lib/i18n.svelte';
  import type { Opt } from '../../lib/options';
  import { data } from '../../lib/stores/data.svelte';
  import { applyTheme, theme, type Theme } from '../../lib/theme.svelte';
  import { announce, toast } from '../../lib/ui.svelte';
  import { Validator } from '../../lib/validate.svelte';
  import Dropdown from '../../ui/Dropdown.svelte';
  import Group from '../../ui/Group.svelte';
  import Icon from '../../ui/Icon.svelte';
  import Notice from '../../ui/Notice.svelte';
  import NumInput from '../../ui/NumInput.svelte';
  import PageHead from '../../ui/PageHead.svelte';
  import Savebar from '../../ui/Savebar.svelte';
  import Seg from '../../ui/Seg.svelte';
  import Srow from '../../ui/Srow.svelte';
  import SwitchRow from '../../ui/SwitchRow.svelte';
  import ValueRow from '../../ui/ValueRow.svelte';

  // the form keeps the interval in minutes and the proxy as a dropdown value
  const pick = (s: Settings) => ({
    ...s,
    default_interval: s.default_interval / 60,
    proxy: s.default_proxy_id ? String(s.default_proxy_id) : '',
    user_agent: s.user_agent ?? '',
  });
  const v = new Validator();
  let root = $state<HTMLElement>();
  let saveText = $state<HTMLElement>();
  let base = $state(pick(data.settings!));
  let s = $state(pick(data.settings!));
  let status = $state<SystemStatus | null>(null);
  let busy = $state(false);
  let backingUp = $state(false);
  let backedUp = $state<Backup | null>(null);
  const REPO = 'https://github.com/DejavuMoe/NanoRSS';
  let lang = $state<string>(i18n.pref);
  let th = $state<Theme>(theme.current);
  const dirty = $derived(JSON.stringify(s) !== JSON.stringify(base));
  const proxyOpts = $derived<Opt[]>([['', tr('直连')], ...data.proxies.map((p): Opt => [String(p.id), p.name])]);
  const WARN = {
    kek_in_data_dir: '加密主密钥与数据库存放在同一目录，建议通过 NANORSS_KEK 或单独挂载的文件提供。',
    no_https: '未检测到 HTTPS，登录 Cookie 无法使用 Secure 标志。',
  };

  onMount(() => {
    api<SystemStatus>('GET', '/system/status').then(
      (x) => (status = x),
      (e: unknown) => toast(errorText(e)),
    );
  });

  async function save(): Promise<void> {
    if (busy || !v.check(root)) return;
    busy = true;
    // `default_user_agent` is the server's to say
    const { proxy, user_agent, default_user_agent: _, ...rest } = s;
    try {
      const rerouted = proxy !== base.proxy || user_agent.trim() !== base.user_agent;
      data.settings = await api<Settings>('PATCH', '/settings', {
        ...rest,
        default_interval: Number(s.default_interval) * 60,
        default_proxy_id: proxy ? Number(proxy) : null,
        user_agent: user_agent.trim() || null,
      });
      // a new default network or User-Agent makes the server retry the feeds that were failing
      if (rerouted) data.watchFetches();
      base = pick(data.settings);
      s = pick(data.settings);
      saveText?.focus();
    } catch (e) {
      toast(errorText(e));
    } finally {
      busy = false;
    }
  }
  async function backup(): Promise<void> {
    if (backingUp) return;
    backingUp = true;
    try {
      backedUp = await api<Backup>('POST', '/system/backup');
      announce(tr('已备份'));
    } catch (e) {
      toast(errorText(e));
    } finally {
      backingUp = false;
    }
  }
</script>

<PageHead title={tr('通用')} />
<Group title={tr('界面')}>
  <Srow label={tr('主题')}>
    <Seg
      name="theme"
      label={tr('主题')}
      items={[
        ['light', tr('浅色')],
        ['dark', tr('深色')],
        ['system', tr('跟随系统')],
      ]}
      bind:value={th}
      onchange={(t) => applyTheme(t as Theme)}
    />
  </Srow>
  <!-- option labels name each language in that language; it applies at once, like the theme -->
  <Srow id="g-lang" label={tr('语言')} hint={tr('只影响这个浏览器')}>
    <Dropdown
      id="g-lang"
      options={[
        ['auto', tr('跟随浏览器')],
        ['zh-CN', '简体中文', 'zh-CN'],
        ['en', 'English', 'en'],
      ]}
      bind:value={lang}
      onchange={(l) => i18n.set(l as LangPref).then(() => announce(tr('界面语言已切换')))}
    />
  </Srow>
</Group>
<div class="settings__set" bind:this={root} use:v.attach>
  <Group title={tr('阅读')}>
    <SwitchRow label={tr('打开文章时标为已读')} bind:checked={s.mark_read_on_open} />
    <SwitchRow label={tr('键盘快捷键')} bind:checked={s.keyboard_shortcuts}>
      {#snippet hint()}{#each tr('按 {key} 查看全部快捷键').split('{key}') as part, i (i)}{#if i}<kbd>?</kbd>{/if}{part}{/each}{/snippet}
    </SwitchRow>
    <Srow id="g-page" label={tr('每页文章数')} error={v.errors['g-page']}>
      <NumInput id="g-page" unit={tr('篇')} min="10" max="100" required bind:value={s.page_size} />
    </Srow>
  </Group>
  <Group title={tr('抓取')}>
    <Srow id="g-interval" label={tr('默认抓取间隔')} hint={tr('实际间隔会按订阅更新频率自适应')} error={v.errors['g-interval']}>
      <NumInput id="g-interval" unit={tr('分钟')} min="5" max="1440" required bind:value={s.default_interval} />
    </Srow>
    <Srow id="g-proxy" label={tr('默认代理')} hint={tr('订阅没有单独设置网络时使用')}>
      <Dropdown id="g-proxy" options={proxyOpts} bind:value={s.proxy} />
    </Srow>
    <!-- a long value: the control takes a line of its own under the label -->
    <Srow id="g-ua" label="User-Agent" hint={tr('抓取时向站点表明身份。留空使用默认值，订阅可以单独设置')} error={v.errors['g-ua']} cls="srow--wide">
      <input
        class="input input--mono"
        id="g-ua"
        maxlength="512"
        pattern="[ -~]*"
        data-pattern-msg={tr('只能使用英文字母、数字和常见符号')}
        placeholder={s.default_user_agent}
        autocorrect="off"
        autocapitalize="none"
        spellcheck="false"
        bind:value={s.user_agent}
      />
    </Srow>
    <SwitchRow
      label={tr('获取网站图标')}
      hint={tr('按每个订阅的网络设置（含代理）获取并保存在服务器上，浏览器不会访问来源网站')}
      bind:checked={s.fetch_favicons}
    />
  </Group>
  <Group title={tr('数据保留')} note={tr('星标文章永不清理。')}>
    <Srow id="g-read" label={tr('已读文章')} error={v.errors['g-read']}>
      <NumInput id="g-read" unit={tr('天')} min="1" max="3650" required bind:value={s.retain_read_days} />
    </Srow>
    <Srow id="g-unread" label={tr('未读文章')} error={v.errors['g-unread']}>
      <NumInput id="g-unread" unit={tr('天')} min="1" max="3650" required bind:value={s.retain_unread_days} />
    </Srow>
  </Group>
</div>
<Savebar
  {dirty}
  {busy}
  ondiscard={() => {
    s = pick(base);
    v.reset();
    saveText?.focus();
  }}
  onsave={save}
  bind:text={saveText}
/>
{#each status?.warnings ?? [] as w (w)}<Notice kind="warn" body={tr(WARN[w])} />{/each}
{#if status}
  <Group title={tr('系统')}>
    <ValueRow label={tr('版本')}>
      <a class="link" href="{REPO}/releases/tag/v{status.version}" target="_blank" rel="noopener noreferrer">{status.version}<Icon id="external" /></a>
    </ValueRow>
    <ValueRow label={tr('启动于')} value={dateTime(status.started_at)} />
    <ValueRow label={tr('数据库')} value={bytes(status.db_size_bytes)} />
    <ValueRow label={tr('正在抓取')} value={tr('{n} 个订阅', { n: status.fetching })} />
    <Srow label={tr('备份数据库')}>
      {#snippet hint()}
        {#if backedUp}
          <!-- the result stays where the action is: which file, how large -->
          {#each tr('已备份到 {path}（{size}）', { size: bytes(backedUp.size_bytes) }).split('{path}') as part, i (i)}{#if i}<code>{backedUp.file}</code
              >{/if}{part}{/each}
        {:else}
          {#each tr('写入数据目录下的 {path}').split('{path}') as part, i (i)}{#if i}<code>backups/</code>{/if}{part}{/each}
        {/if}
      {/snippet}
      <button type="button" class="btn" class:is-busy={backingUp} aria-busy={backingUp || undefined} onclick={backup}
        ><Icon id="database" /><span class="btn__label">{tr('立即备份')}</span></button
      >
    </Srow>
  </Group>
{/if}
<!-- product credit: fixed wording, not translated -->
<p class="credit">
  <Icon id="logo" cls="credit__mark" /><span
    ><a class="link" href={REPO} target="_blank" rel="noopener noreferrer">NanoRSS</a> by
    <a class="link" href="https://dejavu.moe" target="_blank" rel="noopener noreferrer">DejavuMoe</a></span
  >
</p>
