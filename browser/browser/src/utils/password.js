// Password generation with the platform CSPRNG (globalThis.crypto). Uniform sampling via
// rejection, so no character is favoured by modulo bias.

export const CHARSETS = {
  lower: 'abcdefghijklmnopqrstuvwxyz',
  upper: 'ABCDEFGHIJKLMNOPQRSTUVWXYZ',
  digits: '0123456789',
  symbols: '!@#$%^&*()-_=+[]{};:,.?',
};

const AMBIGUOUS = /[il1Lo0O]/g;

export function defaultRandomInt(bound) {
  const cryptoObj = globalThis.crypto;
  if (!cryptoObj || typeof cryptoObj.getRandomValues !== 'function') {
    throw new Error('No CSPRNG available');
  }
  const range = 0x100000000;
  const limit = range - (range % bound);
  const buf = new Uint32Array(1);
  for (;;) {
    cryptoObj.getRandomValues(buf);
    if (buf[0] < limit) return buf[0] % bound;
  }
}

// Returns the characters the options allow. Throws on invalid options.
export function poolFor({ lower = true, upper = true, digits = true, symbols = true, excludeAmbiguous = false } = {}) {
  const sets = [];
  if (lower) sets.push(CHARSETS.lower);
  if (upper) sets.push(CHARSETS.upper);
  if (digits) sets.push(CHARSETS.digits);
  if (symbols) sets.push(CHARSETS.symbols);
  if (sets.length === 0) throw new RangeError('Choose at least one character set');
  return sets.map((s) => (excludeAmbiguous ? s.replace(AMBIGUOUS, '') : s));
}

// Generates a password with at least one character from every enabled set.
export function generatePassword(options = {}, randomInt = defaultRandomInt) {
  const length = options.length ?? 20;
  if (!Number.isInteger(length) || length < 8 || length > 128) {
    throw new RangeError('Length must be an integer from 8 to 128');
  }
  const sets = poolFor(options);
  if (length < sets.length) throw new RangeError('Length is shorter than the number of sets');

  const chars = [];
  for (const set of sets) chars.push(set[randomInt(set.length)]);
  const all = sets.join('');
  while (chars.length < length) chars.push(all[randomInt(all.length)]);

  for (let i = chars.length - 1; i > 0; i--) {
    const j = randomInt(i + 1);
    [chars[i], chars[j]] = [chars[j], chars[i]];
  }
  return chars.join('');
}

// Entropy in bits of one uniform draw of `length` characters from the options' pool.
// The one-per-set rule shifts the real figure slightly, so treat this as an estimate.
export function entropyBits(length, options = {}) {
  const pool = poolFor(options).join('').length;
  return Math.round(length * Math.log2(pool) * 10) / 10;
}
