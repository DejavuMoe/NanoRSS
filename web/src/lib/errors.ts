// API errors in the interface language. The server's messages are fixed English strings;
// known codes get our own wording, anything else is shown as the server sent it.

import { ApiError } from './api/client';
import { tr } from './i18n.svelte';

/** The error as the first of two sentences: without a full stop of its own. */
export const errorLead = (e: unknown): string => errorText(e).replace(/[。.]$/, '');

export function errorText(e: unknown): string {
  if (!(e instanceof ApiError)) return e instanceof Error ? e.message : String(e);
  const m = e.message;
  switch (e.code) {
    case 'network':
      return tr('网络连接失败，请检查网络后重试。');
    case 'too_many_attempts':
      return tr('尝试次数过多，请 {n} 秒后再试', { n: e.retryAfter ?? 60 });
    case 'invalid_credentials':
      return tr('用户名或密码不正确');
    case 'wrong_password':
      return tr('当前密码不正确');
    case 'invalid_setup_token':
      return tr('设置令牌不正确');
    case 'weak_password':
      return /at least/.test(m)
        ? tr('至少需要 {n} 个字符', { n: 12 })
        : /common|simple/.test(m)
          ? tr('密码太常见或太简单')
          : m;
    case 'fetch_failed':
      return tr('无法订阅这个地址（{error}）', { error: m });
    case 'no_feed_found':
      return tr('这个地址没有找到订阅源');
    case 'invalid_url':
      return tr('网址无效');
    case 'invalid_repo':
      return tr('请输入 owner/repo 或 GitHub 仓库地址');
    case 'private_repo':
      return tr('不支持非公开仓库');
    case 'duplicate':
      return /folder/.test(m) ? tr('已有同名文件夹') : /proxy/.test(m) ? tr('已有同名代理') : tr('已经订阅过这个地址');
    case 'slug_taken':
      return tr('这个地址已被占用');
    case 'invalid_token':
      return tr('GitHub 拒绝了这个 Token');
    case 'too_soon':
      return tr('刚刚已执行过，请稍后再试');
    case 'busy':
      return tr('这个订阅正在抓取');
    case 'no_fulltext': {
      const http = /HTTP (\d{3}[^)]*)$/.exec(m);
      return http ? tr('原网页返回 HTTP {status}', { status: http[1] }) : /no article/.test(m) ? tr('原网页里没有找到正文') : m;
    }
    default:
      return m;
  }
}
