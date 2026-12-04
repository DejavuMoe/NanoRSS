// Synthetic fixtures for the baseline capture. Every name, article and address is invented; nothing refers to a
// real publication or person. `demo` is what a reader with a handful of feeds sees; `worst` is the plausible worst
// case: long names in two scripts, no title, huge counts, failing feeds.

export interface Item {
  title: string;
  html: string;
  author?: string;
  /** hours before now */
  age: number;
  enclosure?: { url: string; type: string; length: number };
}
export interface FeedFixture {
  title: string;
  site: string;
  items: Item[];
  /** HTTP status the feed server answers with; 200 when absent */
  status?: number;
  set: 'demo' | 'worst';
}

const P = (s: string): string => `<p>${s}</p>`;

const LONG_ARTICLE = [
  P('本地优先的软件把数据的主副本放在用户自己的设备上，服务器只负责同步。这样做的直接收益是速度：读写都不必等网络。'),
  '<h2>为什么现在值得重新考虑</h2>',
  P('过去十年，几乎所有协作软件都默认数据住在云端。浏览器存储容量变大、CRDT 库成熟之后，这个默认值开始松动。'),
  '<ul><li>离线时一切照常工作</li><li>延迟只取决于本机</li><li>导出就是复制一个文件</li></ul>',
  '<blockquote><p>如果断网时软件不能用，那它其实是一个远程终端。</p></blockquote>',
  '<h3>一个最小的同步循环</h3>',
  '<pre><code>loop {\n    let changes = local.since(cursor);\n    remote.push(&amp;changes)?;\n    cursor = local.apply(remote.pull(cursor)?);\n}</code></pre>',
  P('循环本身很短，难点在冲突：两台设备同时改了同一段文字。这里用的是按字符位置合并的 <code>text-crdt</code>，代价是每个字符多带十几个字节的元数据。'),
  '<table><thead><tr><th>方案</th><th>离线</th><th>冲突处理</th></tr></thead><tbody><tr><td>云端为主</td><td>否</td><td>服务器裁决</td></tr><tr><td>本地优先</td><td>是</td><td>CRDT 合并</td></tr></tbody></table>',
  P('下一期会把这个循环放进一个真实的笔记应用，看看在三台设备、一周的使用里元数据会涨到多大。'),
  ...Array.from({ length: 8 }, (_, i) => P(`第 ${i + 1} 段补充说明：同步日志按设备分片保存，每片只追加不修改，压缩在空闲时进行，读取时按向量时钟排序。`)),
].join('');

const EN_ARTICLE = [
  P('A release note is a promise about behaviour. This one covers the new scheduler, which replaces the fixed polling interval with one that follows how often a source actually publishes.'),
  '<h2>What changed</h2>',
  '<ol><li>Sources that publish daily are checked every few hours.</li><li>Sources that have been quiet for a month are checked twice a day.</li><li>A source that fails backs off exponentially, up to a day.</li></ol>',
  P('The interval is visible in the editor, next to the time of the last successful fetch, so nothing about it is hidden.'),
  '<pre><code>next = clamp(median_gap / 2, 15 min, 24 h)</code></pre>',
  ...Array.from({ length: 6 }, (_, i) => P(`Paragraph ${i + 1}. Long enough to give the article some height so the reader has to scroll, as a real article would.`)),
].join('');

function items(n: number, make: (i: number) => Omit<Item, 'age'>, step = 5): Item[] {
  return Array.from({ length: n }, (_, i) => ({ ...make(i), age: 1 + i * step }));
}

const CN_TITLES = [
  '本地优先软件的同步循环，到底有多短',
  '把阅读器的列表做成一行一篇',
  '为什么我们不再在设置页放横幅',
  '一次关于字号阶梯的讨论记录',
  '离线时，表单应该怎样保存草稿',
  '小屏幕上的三栏布局',
  '键盘快捷键的十个约定',
  '暗色主题不是把颜色反过来',
];
const EN_TITLES = [
  'Scheduler 2.0: polling that follows the source',
  'Notes on a quieter dashboard',
  'Why the list keeps its height when it loads more',
  'Small tools, long lives',
  'Release 0.9: proxies per feed',
  'The case for one feedback system',
];

export const FEEDS: Record<string, FeedFixture> = {
  // ---- demo ----
  localfirst: {
    set: 'demo',
    title: '本地优先周刊',
    site: 'localfirst',
    items: items(14, (i) => ({ title: CN_TITLES[i % CN_TITLES.length]!, html: LONG_ARTICLE, author: '林间' }), 7),
  },
  quiet: {
    set: 'demo',
    title: 'Quiet Tools',
    site: 'quiet',
    items: items(9, (i) => ({ title: EN_TITLES[i % EN_TITLES.length]!, html: EN_ARTICLE, author: 'M. Okafor' }), 11),
  },
  type: {
    set: 'demo',
    title: '字与格',
    site: 'type',
    items: items(6, (i) => ({ title: `排版笔记 ${i + 1}：${CN_TITLES[(i + 3) % CN_TITLES.length]}`, html: LONG_ARTICLE }), 30),
  },
  radio: {
    set: 'demo',
    title: 'Night Shift Radio',
    site: 'radio',
    items: items(4, (i) => ({
      title: `Episode ${40 - i}: building things that stay small`,
      html: P('Show notes for this episode. Topics: keeping a binary small, reading release notes, and why the settings page has no banner.'),
      author: 'Night Shift Radio',
      enclosure: { url: `episode-${40 - i}.mp3`, type: 'audio/mpeg', length: 38_000_000 },
    }), 48),
  },
  // ---- worst case ----
  longname: {
    set: 'worst',
    title:
      '一个名字非常非常长的订阅源：它的标题包含中文、English words、数字 2026 和一个没有空格的地址 https://example.invalid/a/very/long/path/without/any/break/points',
    site: 'longname',
    items: [
      {
        age: 0.2,
        title:
          '这是一篇标题长到需要换三行的文章：本地优先、同步、冲突、CRDT、离线草稿、键盘快捷键、暗色主题、小屏幕三栏、字号阶梯、设置页横幅，全部挤在同一个标题里，再加上一些 English words that keep going without a natural stopping point until the line has to break somewhere',
        html: `<p>${'没有标点的超长段落'.repeat(40)}</p><p>https://example.invalid/${'segment/'.repeat(30)}end</p>`,
        author: '一位名字也很长的作者（Guest Writer from Somewhere Far Away）',
      },
      { age: 0.5, title: '', html: P('这一篇没有标题。'), author: '' },
      { age: 1, title: 'ok', html: '', author: '' },
      ...items(60, (i) => ({ title: `批量条目 ${i + 1}`, html: P('填充条目，用来撑大计数和列表长度。') }), 2),
    ],
  },
  failing: { set: 'worst', title: '会失败的源', site: 'failing', status: 500, items: [] },
  forbidden: { set: 'worst', title: 'Forbidden Source', site: 'forbidden', status: 403, items: [] },
};

const esc = (s: string): string => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

export function rss(id: string, f: FeedFixture, port: number): string {
  const base = `http://127.0.0.1:${port}/${f.site}`;
  const now = Date.now();
  const body = f.items
    .map((it, i) => {
      const enc = it.enclosure ? `<enclosure url="${base}/${it.enclosure.url}" type="${it.enclosure.type}" length="${it.enclosure.length}"/>` : '';
      const author = it.author ? `<dc:creator>${esc(it.author)}</dc:creator>` : '';
      return `<item><title>${esc(it.title)}</title><link>${base}/${i + 1}</link><guid>${id}-${i + 1}</guid><pubDate>${new Date(now - it.age * 3_600_000).toUTCString()}</pubDate>${author}<description><![CDATA[${it.html}]]></description>${enc}</item>`;
    })
    .join('');
  return `<?xml version="1.0" encoding="UTF-8"?><rss version="2.0" xmlns:dc="http://purl.org/dc/elements/1.1/"><channel><title>${esc(f.title)}</title><link>${base}/</link><description>Synthetic fixture</description>${body}</channel></rss>`;
}
