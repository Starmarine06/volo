import { test } from 'node:test';
import assert from 'node:assert/strict';
import { estimateReadingTime } from './reading-time.js';

test('empty text is zero minutes', () => {
  assert.deepEqual(estimateReadingTime(''), { words: 0, minutes: 0, label: '0 min read' });
  assert.equal(estimateReadingTime('   \n\t ').minutes, 0);
});

test('short text rounds up to one minute', () => {
  const r = estimateReadingTime('one two three');
  assert.equal(r.words, 3);
  assert.equal(r.minutes, 1);
  assert.equal(r.label, '1 min read');
});

test('about 238 words per minute, rounded up', () => {
  const text = 'word '.repeat(238 * 2 + 1);
  assert.equal(estimateReadingTime(text).minutes, 3);
  assert.equal(estimateReadingTime('word '.repeat(238 * 2)).minutes, 2);
});

test('CJK characters are counted by character at a slower rate', () => {
  const r = estimateReadingTime('日本語'.repeat(500));
  assert.equal(r.words, 1500);
  assert.equal(r.minutes, 3);
});

test('custom rates are honoured', () => {
  assert.equal(estimateReadingTime('a '.repeat(100), { wpm: 50 }).minutes, 2);
});
