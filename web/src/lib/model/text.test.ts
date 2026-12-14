import assert from 'node:assert/strict';
import { test } from 'node:test';
import { compactCount, fileName, isLongTitle, keySteps, monogram, repeatsTitle, spaced, titleWidth } from './text.ts';

test('Chinese and Latin letters or digits are kept apart by one half-width space', () => {
  assert.equal(spaced('4天前'), '4 天前');
  assert.equal(spaced('1分钟前'), '1 分钟前');
  assert.equal(spaced('12月2日星期三'), '12 月 2 日 星期三');
  assert.equal(spaced('出错 3 次'), '出错 3 次');
  assert.equal(spaced('Quiet Tools'), 'Quiet Tools');
  // applying it twice changes nothing
  assert.equal(spaced(spaced('2026年12月4日')), '2026 年 12 月 4 日');
});

test('a count reads the same in the list header and the sidebar', () => {
  assert.equal(compactCount(7, 'zh-CN'), '7');
  assert.equal(compactCount(999, 'zh-CN'), '999');
  assert.equal(compactCount(12345, 'zh-CN'), '1.2 万');
  assert.equal(compactCount(12345, 'en'), '12.3K');
});

test('a count is worded the same on every call, per language, also past the memo size', () => {
  for (let round = 0; round < 2; round++) {
    assert.equal(compactCount(12345, 'zh-CN'), '1.2 万');
    assert.equal(compactCount(12345, 'en'), '12.3K');
    assert.equal(compactCount(1500, 'en'), '1.5K');
  }
  for (let n = 1000; n < 1000 + 5000; n++) compactCount(n * 3, 'en');
  assert.equal(compactCount(12345, 'en'), '12.3K');
  assert.equal(compactCount(12345, 'zh-CN'), '1.2 万');
});

test('one pass leaves no space where the rule wants none and adds each one once', () => {
  assert.equal(spaced('A中B'), 'A 中 B');
  assert.equal(spaced('中A中'), '中 A 中');
  assert.equal(spaced('3日星期三 周日'), '3 日 星期三 周日');
  assert.equal(spaced('今天 12月2日周三'), '今天 12 月 2 日 周三');
  assert.equal(spaced('日本語'), '日本語');
});

test('an enclosure is named by the file at the end of its URL', () => {
  assert.equal(fileName('https://example.com/shows/ep%2012.mp3?x=1'), 'ep 12.mp3');
  assert.equal(fileName('https://example.com/'), '');
  assert.equal(fileName('not a url'), '');
  assert.equal(fileName('https://example.com/%E0%A4%A'), '%E0%A4%A');
});

test('a Chinese character counts as two Latin letters, and only very long titles step down', () => {
  assert.equal(titleWidth('ab字'), 4);
  assert.equal(isLongTitle('短标题'), false);
  assert.equal(isLongTitle('长'.repeat(61)), true);
  assert.equal(isLongTitle(null), false);
  // the same boundary as the public page: 120 Latin letters are long, 119 are not
  assert.equal(isLongTitle('a'.repeat(120)), true);
  assert.equal(isLongTitle('a'.repeat(119)), false);
  assert.equal(isLongTitle('长'.repeat(60)), true);
  assert.equal(isLongTitle('长'.repeat(59) + 'a'), false);
});

test('a summary that only repeats the title is not shown', () => {
  const text = '这是一条没有标题的动态，它的标题取自正文的前八十个字。';
  assert.equal(repeatsTitle(text, text), true);
  assert.equal(repeatsTitle('ok', 'ok'), true);
  assert.equal(repeatsTitle('Release 1.0', 'Release 1.0 is out with many fixes and a new reader layout'), false);
  assert.equal(repeatsTitle('', 'anything'), false);
  assert.equal(repeatsTitle('title', null), false);
});

test('keys held together and keys pressed in turn are told apart', () => {
  assert.deepEqual(keySteps('Shift+A'), [['Shift', 'A']]);
  assert.deepEqual(keySteps('g u'), [['g'], ['u']]);
  assert.deepEqual(keySteps('+'), [['+']]);
});

test('a monogram skips characters that would read as a sign', () => {
  assert.equal(monogram('一周新闻'), '周');
  assert.equal(monogram('十二'), '#');
  assert.equal(monogram('quiet'), 'Q');
  assert.equal(monogram('  '), '#');
  assert.equal(monogram(undefined), '#');
});
