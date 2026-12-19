// Feed health as shown in the sidebar, the list header and the feeds table.

import { api, ApiError, sessionEpoch } from '../lib/api/client';
import type { Feed, RefreshResult, SystemStatus } from '../lib/api/types';
import { errorText } from '../lib/errors';
import { relative } from '../lib/format';
import { fetchSettled, health } from '../lib/model/feeds.ts';
import { tr } from '../lib/i18n.svelte';
import { data } from '../lib/stores/data.svelte';
import { flash, toast } from '../lib/ui.svelte';

export type StatusKind = 'paused' | 'error' | 'pending' | 'ok';

/** The sentence for a feed's health, shown where one line has room (the list header, the editor's notice). */
export function feedStatus(f: Feed): { kind: StatusKind; text: string } {
  const h = health(f);
  switch (h.is) {
    case 'disabled':
      return { kind: 'paused', text: tr('已停用') };
    case 'paused':
      return { kind: 'paused', text: h.after == null ? tr('已暂停：{reason}', { reason: h.reason }) : tr('已暂停：连续失败 {n} 次后自动暂停', { n: h.after }) };
    case 'failed':
      return { kind: 'error', text: tr('出错 {n} 次：{error}', { n: h.times, error: h.reason }) };
    case 'pending':
      return { kind: 'pending', text: tr('等待首次抓取') };
    case 'ok':
      return { kind: 'ok', text: tr('正常，{time}更新', { time: relative(f.last_success_at) }) };
  }
}

/**
 * The feeds table says health in two parts: a word for the state column, and a reason for the line under the name
 * (the server's error, or why fetching stopped); `kind` picks the colour.
 */
export function feedState(f: Feed): { kind: StatusKind; label: string; reason: string } {
  const h = health(f);
  switch (h.is) {
    case 'disabled':
      return { kind: 'paused', label: tr('已停用'), reason: '' };
    case 'paused':
      return { kind: 'paused', label: tr('已暂停'), reason: h.after == null ? h.reason : tr('连续失败 {n} 次后自动暂停', { n: h.after }) };
    case 'failed':
      return { kind: 'error', label: tr('出错 {n} 次', { n: h.times }), reason: h.reason };
    case 'pending':
      return { kind: 'pending', label: tr('等待抓取'), reason: '' };
    case 'ok':
      return { kind: 'ok', label: tr('正常'), reason: '' };
  }
}

/** The server's error stays in its own words. For causes we know, one sentence says what to try. */
export function errorHint(error: string | null): string {
  if (/^HTTP 403\b/.test(error ?? '')) return tr('可能被站点防火墙拦截，可以尝试更换网络或 User-Agent，并用「测试抓取」验证。');
  if (/address type not supported/.test(error ?? '')) return tr('代理没能解析这个域名：域名可能已经失效，或代理的 DNS 暂时不可用。');
  return '';
}

/** The colour of a `status` (the class is written next to it: a class built from a plain string keeps clsx out of the bundle). */
export const STATUS_CLASS: Record<StatusKind, string> = {
  paused: 'status--warn',
  error: 'status--danger',
  pending: '',
  ok: 'status--ok',
};

/** Wait (at most half a minute) for a fetch the server runs on its own, then show its result; `null`: still running or gone. */
async function fetched(f: Feed, epoch: number): Promise<Feed | null> {
  for (let i = 0; i < 20; i++) {
    await new Promise((r) => setTimeout(r, 1500));
    if (epoch !== sessionEpoch || !data.feedById.has(f.id)) return null;
    // An idle queue only proves completion for a feed read after that observation.
    const st = await api<SystemStatus>('GET', '/system/status').catch(() => null);
    if (epoch !== sessionEpoch || !data.feedById.has(f.id)) return null;
    let now: Feed;
    try {
      now = await api<Feed>('GET', `/feeds/${f.id}`);
    } catch (e) {
      if (e instanceof ApiError && e.status === 404) return null;
      throw e;
    }
    if (epoch !== sessionEpoch || !data.feedById.has(f.id)) return null;
    if (fetchSettled(f, now, st)) {
      data.putFeed(now);
      return now;
    }
  }
  return null;
}

/**
 * Fetch one feed now (resuming it first when asked); returns the number of new entries. The outcome is said in
 * place wherever this feed's status is shown (`flashes['f' + id]`); a failed fetch needs no words, the feed's own
 * status turns to the error.
 */
export async function refreshFeed(f: Feed, resume = false): Promise<number> {
  const key = `f${f.id}`;
  const epoch = sessionEpoch;
  try {
    if (resume) {
      // Resuming makes the server fetch at once. Asking for a fetch of our own would race that one and be
      // refused as busy (or as too soon), leaving the status as it was: wait for the server's instead.
      const on = await api<Feed>('PATCH', `/feeds/${f.id}`, { enabled: true });
      if (epoch !== sessionEpoch) return 0;
      data.putFeed(on);
      if ((await fetched(on, epoch))?.error_count === 0) flash(key, tr('已恢复抓取'));
      if (epoch === sessionEpoch) void data.loadCounters();
      return 0;
    }
    const r = await api<RefreshResult>('POST', `/feeds/${f.id}/refresh`);
    if (epoch !== sessionEpoch) return 0;
    data.putFeed(r.feed);
    // a failed fetch needs no words (the status turns to the error); a skipped one was not fetched at all
    if (r.outcome === 'skipped') flash(key, tr('没有抓取：这个订阅已停用或已删除'));
    else if (r.outcome !== 'failed') {
      flash(key, r.inserted ? tr('已更新，新增 {n} 篇', { n: r.inserted }) : tr('没有新文章'));
      if (r.inserted) void data.loadCounters();
    }
    return r.inserted;
  } catch (e) {
    if (epoch !== sessionEpoch) return 0;
    // The scheduler got there first: its fetch is the one asked for. A 404 means the feed was deleted meanwhile.
    if (e instanceof ApiError && e.status === 404) return 0;
    if (e instanceof ApiError && e.code === 'busy') {
      await fetched(f, epoch).catch(() => {});
      if (epoch === sessionEpoch) void data.loadCounters();
    } else toast(errorText(e));
    return 0;
  }
}
