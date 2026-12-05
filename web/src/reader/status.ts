// Feed health as shown in the sidebar, the list header and the feeds table.

import { api, ApiError, sessionEpoch } from '../lib/api/client';
import type { Feed, RefreshResult } from '../lib/api/types';
import { errorText } from '../lib/errors';
import { relative } from '../lib/format';
import { health } from '../lib/model/feeds.ts';
import { tr } from '../lib/i18n.svelte';
import { data } from '../lib/stores/data.svelte';
import { flash, toast } from '../lib/ui.svelte';

export type StatusKind = 'paused' | 'error' | 'pending' | 'ok';

// The server's pause reason is a fixed English string: map the known form, show anything else verbatim.
function pausedText(reason: string | null): string {
  if (!reason) return tr('已停用');
  const m = /^paused after (\d+) consecutive failures$/.exec(reason);
  return m ? tr('已暂停：连续失败 {n} 次后自动暂停', { n: Number(m[1]) }) : tr('已暂停：{reason}', { reason });
}

export function feedStatus(f: Feed): { kind: StatusKind; text: string } {
  if (!f.enabled) return { kind: 'paused', text: pausedText(f.paused_reason) };
  if (f.error_count > 0) return { kind: 'error', text: tr('出错 {n} 次：{error}', { n: f.error_count, error: f.last_error ?? '' }) };
  if (f.last_success_at == null) return { kind: 'pending', text: tr('等待首次抓取') };
  return { kind: 'ok', text: tr('正常，{time}更新', { time: relative(f.last_success_at) }) };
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

export const STATUS_CLASS: Record<StatusKind, string> = {
  paused: 'status status--warn',
  error: 'status status--danger',
  pending: 'status',
  ok: 'status status--ok',
};

/** Wait (at most half a minute) for a fetch the server runs on its own, then show its result; `null`: still running. */
async function fetched(f: Feed, epoch: number): Promise<Feed | null> {
  for (let i = 0; i < 20; i++) {
    await new Promise((r) => setTimeout(r, 1500));
    if (epoch !== sessionEpoch) return null;
    const now = await api<Feed>('GET', `/feeds/${f.id}`);
    if (epoch !== sessionEpoch) return null;
    if (now.last_fetched_at !== f.last_fetched_at) {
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
    if (r.outcome !== 'failed') {
      flash(key, r.inserted ? tr('已更新，新增 {n} 篇', { n: r.inserted }) : tr('没有新文章'));
      if (r.inserted) void data.loadCounters();
    }
    return r.inserted;
  } catch (e) {
    if (epoch !== sessionEpoch) return 0;
    // The scheduler got there first: its fetch is the one asked for.
    if (e instanceof ApiError && e.code === 'busy') {
      await fetched(f, epoch).catch(() => {});
      if (epoch === sessionEpoch) void data.loadCounters();
    } else toast(errorText(e));
    return 0;
  }
}
