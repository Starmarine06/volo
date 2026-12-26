// QR code encoder: byte mode, versions 1-10, error correction level M, masks 0-7.
// Pure JS, no dependencies. The input is encoded as UTF-8 and never interpreted.
// Output is a module matrix or an SVG string built only from numbers, so no input text
// reaches the markup.

// [total codewords, data codewords, ECC codewords per block, group1 blocks, group1 data,
//  group2 blocks, group2 data] for level M.
const EC_M = {
  1: [26, 16, 10, 1, 16, 0, 0],
  2: [44, 28, 16, 1, 28, 0, 0],
  3: [70, 44, 26, 1, 44, 0, 0],
  4: [100, 64, 18, 2, 32, 0, 0],
  5: [134, 86, 24, 2, 43, 0, 0],
  6: [172, 108, 16, 4, 27, 0, 0],
  7: [196, 124, 18, 4, 31, 0, 0],
  8: [242, 154, 22, 2, 38, 2, 39],
  9: [292, 182, 22, 3, 36, 2, 37],
  10: [346, 216, 26, 4, 43, 1, 44],
};

const ALIGN = {
  1: [], 2: [6, 18], 3: [6, 22], 4: [6, 26], 5: [6, 30], 6: [6, 34],
  7: [6, 22, 38], 8: [6, 24, 42], 9: [6, 26, 46], 10: [6, 28, 50],
};

const EC_BITS_M = 0b00;
const MAX_VERSION = 10;

// GF(256) arithmetic with the QR primitive polynomial 0x11D.
const EXP = new Uint8Array(512);
const LOG = new Uint8Array(256);
{
  let x = 1;
  for (let i = 0; i < 255; i++) {
    EXP[i] = x;
    LOG[x] = i;
    x <<= 1;
    if (x & 0x100) x ^= 0x11d;
  }
  for (let i = 255; i < 512; i++) EXP[i] = EXP[i - 255];
}

function gfMul(a, b) {
  if (a === 0 || b === 0) return 0;
  return EXP[LOG[a] + LOG[b]];
}

const generatorCache = new Map();

// Generator polynomial with roots a^0 .. a^(n-1). Coefficients are highest degree first.
function rsGenerator(n) {
  if (generatorCache.has(n)) return generatorCache.get(n);
  let poly = [1];
  for (let i = 0; i < n; i++) {
    const next = new Array(poly.length + 1).fill(0);
    for (let j = 0; j < poly.length; j++) {
      next[j] ^= poly[j];
      next[j + 1] ^= gfMul(poly[j], EXP[i]);
    }
    poly = next;
  }
  generatorCache.set(n, poly);
  return poly;
}

function rsRemainder(data, n) {
  const gen = rsGenerator(n);
  let ecc = new Array(n).fill(0);
  for (const byte of data) {
    const factor = byte ^ ecc[0];
    ecc = ecc.slice(1).concat([0]);
    for (let j = 0; j < n; j++) ecc[j] ^= gfMul(gen[j + 1], factor);
  }
  return ecc;
}

function bchFormat(data) {
  let rem = data;
  for (let i = 0; i < 10; i++) rem = (rem << 1) ^ ((rem >> 9) * 0x537);
  return ((data << 10) | rem) ^ 0x5412;
}

function bchVersion(version) {
  let rem = version;
  for (let i = 0; i < 12; i++) rem = (rem << 1) ^ ((rem >> 11) * 0x1f25);
  return (version << 12) | rem;
}

export function chooseVersion(byteLength) {
  for (let v = 1; v <= MAX_VERSION; v++) {
    if (byteLength <= byteCapacity(v)) return v;
  }
  throw new RangeError('Text is too long for a QR code at level M');
}

export function byteCapacity(version) {
  const [, dataCw] = EC_M[version];
  const ccBits = version <= 9 ? 8 : 16;
  return Math.floor((dataCw * 8 - 4 - ccBits) / 8);
}

function buildCodewords(bytes, version) {
  const [, dataCw] = EC_M[version];
  const bits = [];
  const push = (value, len) => {
    for (let i = len - 1; i >= 0; i--) bits.push((value >> i) & 1);
  };
  push(0b0100, 4);
  push(bytes.length, version <= 9 ? 8 : 16);
  for (const b of bytes) push(b, 8);
  const capacity = dataCw * 8;
  push(0, Math.min(4, capacity - bits.length));
  while (bits.length % 8 !== 0) bits.push(0);
  const out = [];
  for (let i = 0; i < bits.length; i += 8) {
    out.push(bits.slice(i, i + 8).reduce((acc, bit) => (acc << 1) | bit, 0));
  }
  for (let pad = 0xec; out.length < dataCw; pad = pad === 0xec ? 0x11 : 0xec) out.push(pad);
  return out;
}

// Splits data into blocks, appends ECC, and interleaves the result as the spec requires.
function interleave(data, version) {
  const [, , eccN, g1c, g1d, g2c, g2d] = EC_M[version];
  const blocks = [];
  let pos = 0;
  for (let i = 0; i < g1c; i++, pos += g1d) blocks.push(data.slice(pos, pos + g1d));
  for (let i = 0; i < g2c; i++, pos += g2d) blocks.push(data.slice(pos, pos + g2d));
  const eccBlocks = blocks.map((b) => rsRemainder(b, eccN));
  const out = [];
  const maxData = Math.max(...blocks.map((b) => b.length));
  for (let i = 0; i < maxData; i++) {
    for (const b of blocks) if (i < b.length) out.push(b[i]);
  }
  for (let i = 0; i < eccN; i++) {
    for (const e of eccBlocks) out.push(e[i]);
  }
  return out;
}

function newMatrix(version) {
  const size = 17 + 4 * version;
  return { size, version, mod: new Uint8Array(size * size), fn: new Uint8Array(size * size) };
}

function setFn(m, r, c, dark) {
  const i = r * m.size + c;
  m.mod[i] = dark ? 1 : 0;
  m.fn[i] = 1;
}

// Format bit i lives at these two cells (row, col). Copy 2 is the mirror near the other finders.
function formatCells(size) {
  const first = [];
  for (let i = 0; i <= 5; i++) first.push([i, 8]);
  first.push([7, 8], [8, 8], [8, 7]);
  for (let i = 9; i <= 14; i++) first.push([8, 14 - i]);
  const second = [];
  for (let i = 0; i <= 7; i++) second.push([8, size - 1 - i]);
  for (let i = 8; i <= 14; i++) second.push([size - 15 + i, 8]);
  return { first, second };
}

function drawFunctionPatterns(m) {
  const n = m.size;
  const finder = (r0, c0) => {
    for (let dr = -1; dr <= 7; dr++) {
      for (let dc = -1; dc <= 7; dc++) {
        const r = r0 + dr;
        const c = c0 + dc;
        if (r < 0 || c < 0 || r >= n || c >= n) continue;
        const inside = dr >= 0 && dr <= 6 && dc >= 0 && dc <= 6;
        const dark = inside && (dr === 0 || dr === 6 || dc === 0 || dc === 6
          || (dr >= 2 && dr <= 4 && dc >= 2 && dc <= 4));
        setFn(m, r, c, dark);
      }
    }
  };
  finder(0, 0);
  finder(0, n - 7);
  finder(n - 7, 0);

  for (let i = 8; i < n - 8; i++) {
    setFn(m, 6, i, i % 2 === 0);
    setFn(m, i, 6, i % 2 === 0);
  }

  const align = ALIGN[m.version];
  for (const ar of align) {
    for (const ac of align) {
      if ((ar === 6 && ac === 6) || (ar === 6 && ac === n - 7) || (ar === n - 7 && ac === 6)) continue;
      for (let dr = -2; dr <= 2; dr++) {
        for (let dc = -2; dc <= 2; dc++) {
          setFn(m, ar + dr, ac + dc, Math.max(Math.abs(dr), Math.abs(dc)) !== 1);
        }
      }
    }
  }

  const { first, second } = formatCells(n);
  for (const [r, c] of [...first, ...second]) setFn(m, r, c, false);
  setFn(m, n - 8, 8, true);

  if (m.version >= 7) {
    const bits = bchVersion(m.version);
    for (let i = 0; i < 18; i++) {
      const bit = (bits >> i) & 1;
      const a = Math.floor(i / 3);
      const b = i % 3;
      setFn(m, a, n - 11 + b, bit === 1);
      setFn(m, n - 11 + b, a, bit === 1);
    }
  }
}

function drawFormat(m, mask) {
  const bits = bchFormat(((EC_BITS_M << 3) | mask));
  const { first, second } = formatCells(m.size);
  const bitAt = (i) => (bits >> i) & 1;
  first.forEach(([r, c], i) => { m.mod[r * m.size + c] = bitAt(i); });
  second.forEach(([r, c], i) => { m.mod[r * m.size + c] = bitAt(i); });
}

function placeData(m, bits) {
  const n = m.size;
  let idx = 0;
  for (let right = n - 1; right >= 1; right -= 2) {
    if (right === 6) right = 5;
    for (let vert = 0; vert < n; vert++) {
      for (let j = 0; j < 2; j++) {
        const x = right - j;
        const upward = ((right + 1) & 2) === 0;
        const y = upward ? n - 1 - vert : vert;
        const p = y * n + x;
        if (!m.fn[p] && idx < bits.length) m.mod[p] = bits[idx++];
      }
    }
  }
}

export function maskBit(mask, r, c) {
  switch (mask) {
    case 0: return (r + c) % 2 === 0;
    case 1: return r % 2 === 0;
    case 2: return c % 3 === 0;
    case 3: return (r + c) % 3 === 0;
    case 4: return (Math.floor(r / 2) + Math.floor(c / 3)) % 2 === 0;
    case 5: return ((r * c) % 2) + ((r * c) % 3) === 0;
    case 6: return (((r * c) % 2) + ((r * c) % 3)) % 2 === 0;
    case 7: return (((r + c) % 2) + ((r * c) % 3)) % 2 === 0;
    default: throw new RangeError('Mask must be 0-7');
  }
}

function applyMask(m, mask) {
  const n = m.size;
  for (let r = 0; r < n; r++) {
    for (let c = 0; c < n; c++) {
      const p = r * n + c;
      if (!m.fn[p] && maskBit(mask, r, c)) m.mod[p] ^= 1;
    }
  }
}

const RUN_A = [1, 0, 1, 1, 1, 0, 1, 0, 0, 0, 0];
const RUN_B = [0, 0, 0, 0, 1, 0, 1, 1, 1, 0, 1];

function lineOf(m, dir, k) {
  const n = m.size;
  const out = new Array(n);
  for (let i = 0; i < n; i++) out[i] = dir === 0 ? m.mod[k * n + i] : m.mod[i * n + k];
  return out;
}

function matches(line, at, pattern) {
  for (let j = 0; j < pattern.length; j++) if (line[at + j] !== pattern[j]) return false;
  return true;
}

// Mask penalty per the spec's four rules.
function penalty(m) {
  const n = m.size;
  let score = 0;
  for (let dir = 0; dir < 2; dir++) {
    for (let k = 0; k < n; k++) {
      const line = lineOf(m, dir, k);
      let run = 1;
      for (let i = 1; i <= n; i++) {
        if (i < n && line[i] === line[i - 1]) {
          run++;
        } else {
          if (run >= 5) score += 3 + (run - 5);
          run = 1;
        }
      }
      for (let i = 0; i + RUN_A.length <= n; i++) {
        if (matches(line, i, RUN_A) || matches(line, i, RUN_B)) score += 40;
      }
    }
  }
  for (let r = 0; r < n - 1; r++) {
    for (let c = 0; c < n - 1; c++) {
      const v = m.mod[r * n + c];
      if (v === m.mod[r * n + c + 1] && v === m.mod[(r + 1) * n + c] && v === m.mod[(r + 1) * n + c + 1]) {
        score += 3;
      }
    }
  }
  let dark = 0;
  for (let i = 0; i < m.mod.length; i++) dark += m.mod[i];
  const total = n * n;
  score += 10 * Math.floor(Math.abs(dark * 20 - total * 10) / total);
  return score;
}

// Encodes text into a module matrix. Returns { size, version, mask, modules } where modules
// is a Uint8Array in row-major order, 1 = dark.
export function encode(text) {
  const bytes = Array.from(new TextEncoder().encode(String(text)));
  const version = chooseVersion(bytes.length);
  const codewords = interleave(buildCodewords(bytes, version), version);
  const bits = [];
  for (const cw of codewords) for (let i = 7; i >= 0; i--) bits.push((cw >> i) & 1);

  const base = newMatrix(version);
  drawFunctionPatterns(base);
  placeData(base, bits);

  let best = null;
  for (let mask = 0; mask < 8; mask++) {
    const candidate = { ...base, mod: Uint8Array.from(base.mod) };
    applyMask(candidate, mask);
    drawFormat(candidate, mask);
    const score = penalty(candidate);
    if (!best || score < best.score) best = { score, mask, candidate };
  }
  return {
    size: base.size,
    version,
    mask: best.mask,
    modules: best.candidate.mod,
  };
}

// SVG with one square per dark module, plus a quiet zone. Built from numbers only.
export function toSvg(text, { border = 4 } = {}) {
  const { size, modules } = encode(text);
  const total = size + border * 2;
  let path = '';
  for (let r = 0; r < size; r++) {
    for (let c = 0; c < size; c++) {
      if (modules[r * size + c]) path += `M${c + border} ${r + border}h1v1h-1z`;
    }
  }
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${total} ${total}" `
    + `shape-rendering="crispEdges"><rect width="${total}" height="${total}" fill="#fff"/>`
    + `<path fill="#000" d="${path}"/></svg>`;
}

// Function-pattern map for a version (1 = reserved). Used by tests to walk the data area.
function functionMap(version) {
  const m = newMatrix(version);
  drawFunctionPatterns(m);
  return m.fn;
}

export const _internal = {
  EC_M, ALIGN, rsRemainder, rsGenerator, bchFormat, bchVersion, formatCells, maskBit, functionMap, placeData,
};
