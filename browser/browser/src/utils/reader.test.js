import { test } from 'node:test';
import assert from 'node:assert/strict';
import { extractReader } from './reader.js';
import { cleanText, decodeEntities } from './markup.js';

const LONG = 'Lorem ipsum dolor sit amet, consectetur adipiscing elit. '.repeat(6);

test('keeps article paragraphs and headings in order', () => {
  const html = `<html><head><title>Hello &amp; welcome</title></head><body>
    <nav><a href="/">Home</a><p>Menu text</p></nav>
    <article><h1>Main heading</h1><p>First paragraph. ${LONG}</p>
    <h2>Sub</h2><p>Second paragraph.</p><ul><li>One</li><li>Two</li></ul></article>
    <footer><p>Copyright</p></footer></body></html>`;
  const r = extractReader(html);
  assert.equal(r.title, 'Hello & welcome');
  assert.deepEqual(r.blocks.map((b) => b.type), ['heading', 'paragraph', 'heading', 'paragraph', 'item', 'item']);
  assert.equal(r.blocks[0].level, 1);
  assert.equal(r.blocks[2].text, 'Sub');
  assert.ok(!r.text.includes('Menu text'));
  assert.ok(!r.text.includes('Copyright'));
});

test('scripts, styles, forms and comments never reach the output', () => {
  const html = `<body><script>var x = "<p>evil</p>"</script><style>p{}</style>
    <!-- <p>hidden</p> --><p>Visible text here ${LONG}</p>
    <form><p>Enter password</p></form><iframe><p>frame</p></iframe></body>`;
  const r = extractReader(html);
  assert.equal(r.blocks.length, 1);
  assert.match(r.text, /^Visible text here/);
});

test('markup inside text is treated as text, not as tags', () => {
  const html = `<body><p>&lt;img src=x onerror=alert(1)&gt; ${LONG}</p></body>`;
  const r = extractReader(html);
  assert.equal(r.blocks[0].text.startsWith('<img src=x onerror=alert(1)>'), true);
});

test('falls back to the whole body when there is no article', () => {
  const html = `<body><div><p>${LONG}</p><p>Another</p></div></body>`;
  const r = extractReader(html);
  assert.equal(r.blocks.length, 2);
  assert.equal(r.wordCount > 40, true);
});

test('short article falls back to the body', () => {
  const html = '<body><p>Side bar text on the page long enough to matter, but still in the body.</p>'
    + '<article><p>Tiny.</p></article></body>';
  const r = extractReader(html);
  assert.equal(r.blocks.length, 2);
});

test('byline comes from the author meta tag', () => {
  const html = '<head><meta name="author" content="Jane Doe"></head><body><p>Text</p></body>';
  assert.equal(extractReader(html).byline, 'Jane Doe');
});

test('empty and non-string input give an empty result', () => {
  for (const input of ['', null, undefined, 42]) {
    const r = extractReader(input);
    assert.deepEqual(r.blocks, []);
    assert.equal(r.wordCount, 0);
  }
});

test('entity decoding is single pass', () => {
  assert.equal(decodeEntities('&amp;lt;'), '&lt;');
  assert.equal(decodeEntities('&#65;&#x42;&#0;'), 'AB\uFFFD');
  assert.equal(cleanText('<b>Bold</b>&nbsp;text'), 'Bold text');
});
