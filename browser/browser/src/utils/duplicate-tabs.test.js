import { test } from 'node:test';
import assert from 'node:assert/strict';
import { normalizeUrl, findDuplicateTabs, duplicateIdsToClose } from './duplicate-tabs.js';

test('cosmetic differences normalize to the same key', () => {
  const key = normalizeUrl('https://example.com/docs');
  assert.equal(normalizeUrl('https://www.example.com/docs/'), key);
  assert.equal(normalizeUrl('HTTPS://EXAMPLE.com/docs#section-2'), key);
  assert.equal(normalizeUrl('https://example.com:443/docs?utm_source=x&fbclid=abc'), key);
});

test('query order does not matter, but query values do', () => {
  assert.equal(
    normalizeUrl('https://a.test/s?b=2&a=1'),
    normalizeUrl('https://a.test/s?a=1&b=2'),
  );
  assert.notEqual(normalizeUrl('https://a.test/s?q=1'), normalizeUrl('https://a.test/s?q=2'));
});

test('http and https, and different paths, stay distinct', () => {
  assert.notEqual(normalizeUrl('http://a.test/'), normalizeUrl('https://a.test/'));
  assert.notEqual(normalizeUrl('https://a.test/a'), normalizeUrl('https://a.test/b'));
});

test('non-page and unparseable URLs are not compared', () => {
  assert.equal(normalizeUrl('about:blank'), null);
  assert.equal(normalizeUrl('javascript:alert(1)'), null);
  assert.equal(normalizeUrl('not a url'), null);
  assert.equal(normalizeUrl(undefined), null);
});

test('groups duplicate tabs and ignores singletons', () => {
  const tabs = [
    { id: 1, url: 'https://news.test/a', title: 'A' },
    { id: 2, url: 'https://mail.test/' },
    { id: 3, url: 'https://news.test/a/?utm_medium=feed' },
    { id: 4, url: 'about:newtab' },
    { id: 5, url: 'https://mail.test' },
  ];
  const groups = findDuplicateTabs(tabs);
  assert.equal(groups.length, 2);
  assert.deepEqual(groups[0].tabs.map((t) => t.id), [1, 3]);
  assert.deepEqual(groups[1].tabs.map((t) => t.id), [2, 5]);
  assert.equal(groups[0].tabs[0].title, 'A');
});

test('duplicateIdsToClose keeps the first tab of each group', () => {
  const tabs = [
    { id: 'x', url: 'https://a.test/' },
    { id: 'y', url: 'https://a.test/' },
    { id: 'z', url: 'https://a.test/' },
    { id: 'w', url: 'https://b.test/' },
  ];
  assert.deepEqual(duplicateIdsToClose(tabs), ['y', 'z']);
});

test('bad input is tolerated', () => {
  assert.deepEqual(findDuplicateTabs(null), []);
  assert.deepEqual(findDuplicateTabs([null, {}, { id: 1 }]), []);
});
