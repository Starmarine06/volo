import { test } from 'node:test';
import assert from 'node:assert/strict';
import { encode, toSvg, chooseVersion, byteCapacity, _internal } from './qr.js';

const { EC_M, ALIGN, rsRemainder, bchFormat, formatCells, maskBit, functionMap } = _internal;

// Test-only decoder: reads the matrix back, checks format bits, de-interleaves, verifies each
// block's Reed-Solomon ECC by recomputing it, and returns the byte-mode payload.
function decodeMatrix(size, modules) {
  const version = (size - 17) / 4;
  const n = size;
  const at = (r, c) => modules[r * n + c];
  const [total, dataCw, eccN, g1c, g1d, g2c, g2d] = EC_M[version];

  const { first, second } = formatCells(n);
  const readFormat = (cells) => cells.reduce((acc, [r, c], i) => acc | (at(r, c) << i), 0);
  const fmt = readFormat(first);
  assert.equal(readFormat(second), fmt, 'format copies must match');
  const data5 = (fmt >> 10) ^ 0x15; // top 5 bits, XORed with the format mask 0x5412
  const mask = data5 & 7;
  assert.equal(data5 >> 3, 0, 'ECC level must be M');
  assert.equal(fmt, bchFormat((0 << 3) | mask), 'format BCH must be valid');

  // Walk the data area in the spec's order, unmasking as we go.
  const fn = functionMap(version);
  const bits = [];
  for (let right = n - 1; right >= 1; right -= 2) {
    if (right === 6) right = 5;
    for (let vert = 0; vert < n; vert++) {
      for (let j = 0; j < 2; j++) {
        const x = right - j;
        const upward = ((right + 1) & 2) === 0;
        const y = upward ? n - 1 - vert : vert;
        if (!fn[y * n + x]) bits.push(at(y, x) ^ (maskBit(mask, y, x) ? 1 : 0));
      }
    }
  }
  const codewords = [];
  for (let i = 0; i < total; i++) {
    let cw = 0;
    for (let b = 0; b < 8; b++) cw = (cw << 1) | bits[i * 8 + b];
    codewords.push(cw);
  }

  const lens = [...Array(g1c).fill(g1d), ...Array(g2c).fill(g2d)];
  const blocks = lens.map(() => []);
  const eccs = lens.map(() => []);
  let pos = 0;
  for (let i = 0; i < Math.max(...lens); i++) {
    lens.forEach((len, b) => { if (i < len) blocks[b][i] = codewords[pos++]; });
  }
  for (let i = 0; i < eccN; i++) {
    lens.forEach((_, b) => { eccs[b][i] = codewords[pos++]; });
  }
  assert.equal(pos, total);
  blocks.forEach((data, b) => {
    assert.deepEqual(rsRemainder(data, eccN), eccs[b], `Reed-Solomon ECC mismatch in block ${b}`);
  });

  const payload = blocks.flat();
  const stream = payload.flatMap((cw) => Array.from({ length: 8 }, (_, i) => (cw >> (7 - i)) & 1));
  assert.deepEqual(stream.slice(0, 4), [0, 1, 0, 0], 'byte mode indicator');
  const ccBits = version <= 9 ? 8 : 16;
  let len = 0;
  for (let i = 0; i < ccBits; i++) len = (len << 1) | stream[4 + i];
  const bytes = [];
  for (let i = 0; i < len; i++) {
    let b = 0;
    for (let k = 0; k < 8; k++) b = (b << 1) | stream[4 + ccBits + i * 8 + k];
    bytes.push(b);
  }
  return { version, mask, text: new TextDecoder('utf-8', { fatal: true }).decode(Uint8Array.from(bytes)) };
}

test('matrix size follows the version', () => {
  for (const text of ['HELLO', 'https://example.com/a/b?c=d']) {
    const { size, version } = encode(text);
    assert.equal(size, 17 + 4 * version);
  }
});

test('finder, separator and timing patterns are in place', () => {
  const { size: n, modules } = encode('https://example.com');
  const at = (r, c) => modules[r * n + c];
  for (const [r0, c0] of [[0, 0], [0, n - 7], [n - 7, 0]]) {
    for (let i = 0; i < 7; i++) {
      assert.equal(at(r0, c0 + i), 1, 'outer top edge');
      assert.equal(at(r0 + 6, c0 + i), 1, 'outer bottom edge');
      assert.equal(at(r0 + i, c0), 1, 'outer left edge');
      assert.equal(at(r0 + i, c0 + 6), 1, 'outer right edge');
    }
    assert.equal(at(r0 + 3, c0 + 3), 1, 'centre');
    assert.equal(at(r0 + 1, c0 + 1), 0, 'inner ring is light');
  }
  for (let i = 8; i < n - 8; i++) {
    assert.equal(at(6, i), i % 2 === 0 ? 1 : 0);
    assert.equal(at(i, 6), i % 2 === 0 ? 1 : 0);
  }
  assert.equal(at(n - 8, 8), 1, 'dark module');
});

test('round-trips at the byte capacity of every version (covers block layouts)', () => {
  for (let v = 1; v <= 10; v++) {
    const text = 'a'.repeat(byteCapacity(v));
    const { size, version, modules } = encode(text);
    assert.equal(version, chooseVersion(text.length));
    assert.equal(version, v);
    const out = decodeMatrix(size, modules);
    assert.equal(out.text, text, `version ${v}`);
    assert.equal(out.version, v);
  }
});

test('round-trips short, URL and multi-byte text', () => {
  for (const text of ['HELLO', 'https://example.com/path?q=1&x=2', 'héllo ✓ 日本語', 'x']) {
    const { size, modules } = encode(text);
    assert.equal(decodeMatrix(size, modules).text, text);
  }
});

test('the mask is the one with the lowest penalty', () => {
  const { size, modules, mask } = encode('https://example.com/some/longer/path');
  assert.ok(mask >= 0 && mask <= 7);
  assert.equal(decodeMatrix(size, modules).mask, mask);
});

test('oversized input is rejected', () => {
  assert.throws(() => encode('a'.repeat(byteCapacity(10) + 1)), RangeError);
});

test('SVG output contains only numbers and fixed markup, never the input text', () => {
  const svg = toSvg('<script>alert(1)</script>');
  assert.match(svg, /^<svg xmlns="http:\/\/www\.w3\.org\/2000\/svg" viewBox="0 0 \d+ \d+"/);
  assert.equal(svg.includes('script'), false);
  assert.equal(svg.includes('alert'), false);
  assert.match(svg, /<path fill="#000" d="M\d+ \d+h1v1h-1z/);
});

test('alignment pattern tables are consistent with the version', () => {
  for (let v = 2; v <= 10; v++) {
    assert.equal(ALIGN[v][0], 6);
    assert.equal(ALIGN[v][ALIGN[v].length - 1], 17 + 4 * v - 7);
  }
});
