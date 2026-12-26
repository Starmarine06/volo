import { test } from 'node:test';
import assert from 'node:assert/strict';
import { generatePassword, poolFor, entropyBits, CHARSETS } from './password.js';

// Deterministic stand-in for the CSPRNG: cycles through values below the bound.
function counter() {
  let n = 0;
  return (bound) => (n++ * 7 + 3) % bound;
}

test('default password has the requested length and only allowed characters', () => {
  const pw = generatePassword({ length: 32 });
  assert.equal(pw.length, 32);
  const allowed = poolFor().join('');
  for (const ch of pw) assert.ok(allowed.includes(ch), `unexpected ${ch}`);
});

test('every enabled set is represented', () => {
  for (let i = 0; i < 50; i++) {
    const pw = generatePassword({ length: 8 });
    assert.match(pw, /[a-z]/);
    assert.match(pw, /[A-Z]/);
    assert.match(pw, /[0-9]/);
    assert.ok([...pw].some((c) => CHARSETS.symbols.includes(c)));
  }
});

test('disabled sets are absent', () => {
  for (let i = 0; i < 20; i++) {
    const pw = generatePassword({ length: 24, symbols: false, upper: false });
    assert.equal(/[!@#$%^&*()\-_=+[\]{};:,.?]/.test(pw), false);
    assert.equal(/[A-Z]/.test(pw), false);
  }
});

test('excludeAmbiguous removes look-alike characters', () => {
  for (let i = 0; i < 20; i++) {
    const pw = generatePassword({ length: 64, excludeAmbiguous: true });
    assert.equal(/[il1Lo0O]/.test(pw), false);
  }
});

test('invalid options throw', () => {
  assert.throws(() => generatePassword({ length: 4 }), RangeError);
  assert.throws(() => generatePassword({ length: 200 }), RangeError);
  assert.throws(() => generatePassword({ length: 12.5 }), RangeError);
  assert.throws(() => generatePassword({ lower: false, upper: false, digits: false, symbols: false }), RangeError);
});

test('injected random source drives the output (shuffle and picks are deterministic)', () => {
  const a = generatePassword({ length: 12 }, counter());
  const b = generatePassword({ length: 12 }, counter());
  assert.equal(a, b);
  assert.equal(a.length, 12);
});

test('entropy estimate uses the pool size', () => {
  // 4 sets: 26 + 26 + 10 + 23 = 85 characters.
  assert.equal(entropyBits(16), Math.round(16 * Math.log2(85) * 10) / 10);
  assert.ok(entropyBits(16, { symbols: false }) < entropyBits(16));
});
