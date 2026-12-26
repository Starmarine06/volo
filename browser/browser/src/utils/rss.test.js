import { test } from 'node:test';
import assert from 'node:assert/strict';
import { parseFeed } from './rss.js';

const RSS = `<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0" xmlns:content="http://purl.org/rss/1.0/modules/content/">
<channel>
  <title>Daily &amp; Co</title>
  <link>https://news.test/</link>
  <item>
    <title><![CDATA[Big <b>news</b> &amp; more]]></title>
    <link>https://news.test/a?x=1&amp;y=2</link>
    <pubDate>Sun, 27 Dec 2026 08:00:00 GMT</pubDate>
    <description><![CDATA[<p>Short <em>summary</em>.</p>]]></description>
  </item>
  <item>
    <title>Second &amp;lt;tag&amp;gt; story</title>
    <link>javascript:alert(1)</link>
  </item>
  <item>
    <title>Third</title>
    <link>https://news.test/c</link>
    <description>Plain &lt;i&gt;text&lt;/i&gt;</description>
  </item>
</channel>
</rss>`;

const ATOM = `<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <title>Atom Feed</title>
  <link rel="self" href="https://feeds.test/self.xml"/>
  <entry>
    <title>Hello atom</title>
    <link rel="alternate" href="https://feeds.test/1?a=1&amp;b=2"/>
    <published>2026-12-26T12:30:00Z</published>
    <summary>Atom summary</summary>
  </entry>
  <entry>
    <title>No link here</title>
    <updated>2026-12-25T00:00:00Z</updated>
  </entry>
</feed>`;

test('RSS 2.0: channel title, items, CDATA, entities, dates', () => {
  const feed = parseFeed(RSS);
  assert.equal(feed.kind, 'rss');
  assert.equal(feed.title, 'Daily & Co');
  assert.equal(feed.items.length, 2, 'javascript: link item is dropped');
  const [a, c] = feed.items;
  assert.equal(a.title, 'Big news & more');
  assert.equal(a.link, 'https://news.test/a?x=1&y=2');
  assert.equal(a.published, '2026-12-27T08:00:00.000Z');
  assert.equal(a.summary, 'Short summary.');
  assert.equal(c.title, 'Third');
  assert.equal(c.published, null);
  assert.equal(c.summary, 'Plain <i>text</i>', 'entity-encoded markup stays text');
});

test('Atom: alternate link, published date, summary, entries without links dropped', () => {
  const feed = parseFeed(ATOM);
  assert.equal(feed.kind, 'atom');
  assert.equal(feed.title, 'Atom Feed');
  assert.equal(feed.items.length, 1);
  assert.equal(feed.items[0].link, 'https://feeds.test/1?a=1&b=2');
  assert.equal(feed.items[0].published, '2026-12-26T12:30:00.000Z');
  assert.equal(feed.items[0].summary, 'Atom summary');
});

test('unknown documents give no items', () => {
  assert.deepEqual(parseFeed('<html><body>not a feed</body></html>'), { kind: 'unknown', title: '', items: [] });
  assert.deepEqual(parseFeed(null), { kind: 'unknown', title: '', items: [] });
});

test('maxItems caps the output and a BOM is tolerated', () => {
  const many = '\uFEFF<rss><channel><title>T</title>'
    + Array.from({ length: 10 }, (_, i) => `<item><title>i${i}</title><link>https://x.test/${i}</link></item>`).join('')
    + '</channel></rss>';
  const feed = parseFeed(many, { maxItems: 3 });
  assert.equal(feed.items.length, 3);
  assert.equal(feed.title, 'T');
});

test('long summaries are truncated', () => {
  const xml = `<rss><channel><item><title>x</title><link>https://x.test/</link><description>${'y'.repeat(1000)}</description></item></channel></rss>`;
  const [item] = parseFeed(xml).items;
  assert.ok(item.summary.length <= 300);
  assert.ok(item.summary.endsWith('…'));
});
