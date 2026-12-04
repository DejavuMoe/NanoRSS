# Taste record

What the person who approves the work has chosen and rejected, in their own
words. Read it before proposing directions. It is evidence of preference, not a
rule: the brief, the brand and the product's users outrank it, and it never
replaces a stop for their choice.

Sources: the review record of the earlier prototype (`docs/ui/nanorss-review.md`
at commit `2d9b229`, removed when the baseline was re-adopted on 2026-12-04).
Quotes are the reviewer's words as recorded there.

## Decisions

Newest first. One row per choice the reviewer actually made; never an inferred
one.

| Date | Product and screen | Chosen | Rejected | Reason, as they said it |
|---|---|---|---|---|
| 2026-12-04 | NanoRSS, settings on a phone | The index's back link in the same place and look as a section's (「< 设置」); the large title on the cards' edge | A small grey 「返回阅读」 at an indent of its own, over a title at another | 「这个返回阅读这个布局很诡异啊 和下面的不协调」 (seen on a prototype link that showed the phone index at desktop width); approved the aligned version: 「批准可以实施」 |
| 2026-12-04 | NanoRSS, reader sidebar | Theme and settings as icon buttons in the sidebar head, beside add; no credit in the reader sidebar | A pinned foot holding 设置, the theme button and Powered by | 「这两个图标和 版权图标放这里有点奇怪 用户要滚到最下面才能看到 这不对」; picked 「设置和主题移到顶部」 over 「只撤掉署名」 |
| 2026-12-04 | NanoRSS, article view | A lighter article title (one size down, semibold) | 30px bold title, up to 7 lines | 「标题太重了」 |
| 2026-12-04 | NanoRSS, reader list | Summary-less rows must not leave an empty band | Uniform rows with ~50px of blank space | 「没有摘要有点太空了」 |
| 2026-12-04 | NanoRSS, reader list | Read / unread shown by filled / hollow dot and title tone | — | 「可以」 |
| 2026-12-04 | NanoRSS, dark theme | Primary and confirm-delete fills dimmed | Primary and 确认删除 as the brightest blocks on screen | Asked whether that fits 「柔和暗色」: 「不符合」 |
| 2026-12-04 | NanoRSS, reader sidebar | Settings always reachable without scrolling | Settings pushed below the feed list | 「最先看到未读或者全部 一般我想找设置按钮 但是他会被订阅挤到下面」 |
| 2026-12-04 | NanoRSS, reader on touch | 未读 / 全部 at the 44px touch height, as proposed | Keeping the 28px approved in round 14 | 「阅读器分段可以按照你建议得来」 |
| 2026-12-04 | NanoRSS, whole app | All remaining audit findings fixed in one batch, directly in production | Batched prototype rounds | 「其他的本次一次修复 快速一次做完」 |
| 2026-12-02 | NanoRSS, feeds settings, sidebar | Round 14: status and update time aligned as columns; a lighter segmented control; a sidebar scrollbar that does not jump | — | From their production screenshots; approved as proposed |
| 2026-12-02 | NanoRSS, whole app | Round 12: tokens as the only place for raw values, motion only for what moves or appears | — | 「按照建议的顺序，全部批准，包括原型和建议，按照你推荐的来」 |
| 2026-12-01 | NanoRSS, unsubscribe and every confirmation | Confirm in place: the button turns into Cancel / Confirm, a second press runs it | A popover with a notice bar; a countdown line under the button | 「退订不要再用浮层加提示条，参考《一个删除按钮的一生》的交互」; the countdown line 「看不出含义」 |
| 2026-12-01 | NanoRSS, reader list | Load the next page after the end has stayed in view a moment | A "load more" button only | 「应当在滑到底并停留片刻后自动续载」 |
| 2026-12-01 | NanoRSS, feeds settings, filter tabs | A count badge that does not change the tab's width | Counts inside the tab label | 「筛选标签里的数字会改变按钮宽度」 |
| 2026-12-01 | NanoRSS, list rows | Low density: a row says the essentials, details go to the editor | Three-line feed rows | 「信息太密集」 |
| 2026-11-30 | NanoRSS, settings on a phone | A two-level stack: index, then section with a back link | One long menu | 「要分清设置与菜单的层级」 |
| 2026-11-30 | NanoRSS, everywhere | No browser-default look: drawn selects, tooltips, scrollbars that show on use | Native select popups, `title` tooltips, always-on scrollbars | 「仍有浏览器默认样式」; scrollbars 「影响观感」 |
| 2026-11 (round 5) | NanoRSS, every click | Nothing shifts on press: busy buttons keep their label width, confirmations do not push content | Buttons whose text changes, inserted confirm bars | 「很多地方点击、切换菜单时页面会抖动」 |
| 2026-11 (round 3) | NanoRSS, direction | 「A 安静工具」 + 「石墨单色」 | Round 1 cards with rust-orange accent; round 2 paper book | Round 1 was 「AI 味」; round 2 was rejected |

## Standing preferences

Add a line only after the same preference shows in two separate decisions, and
cite them. Remove a line the reviewer later contradicts.

- **Nothing moves or resizes as a side effect.** Round 5 (clicks shift the page), 2026-12-01 (tab counts change width), round 14 (scrollbar jumps).
- **One feedback system, in place.** 2026-12-01 (confirm in place, no popover, no countdown), round 5 (no inserted confirm bars).
- **No browser defaults, no decoration that does not explain itself.** Round 4 (native popups), round 7 (scrollbars), 2026-12-01 (countdown line).
- **Low density, quiet monochrome.** Round 3 (quiet tool, graphite), 2026-12-01 (「信息太密集」).

## Imported from

-
