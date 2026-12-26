// Address-bar calculator. A recursive-descent parser: no eval, no Function, no dependencies.
// Supports + - * / % ^, parentheses, decimals, unary sign, and x or × for multiplication.

const MAX_LENGTH = 200;
const MAX_DEPTH = 50;

class CalcError extends Error {}

function normalize(input) {
  return String(input)
    .replace(/[×·]/g, '*')
    .replace(/÷/g, '/')
    .replace(/−/g, '-')
    .replace(/(?<=[\d)])\s*x\s*(?=[\d(])/gi, '*')
    .trim();
}

function tokenize(src) {
  const tokens = [];
  const numberRe = /(\d+\.?\d*|\.\d+)/y;
  let i = 0;
  while (i < src.length) {
    const ch = src[i];
    if (ch === ' ' || ch === '\t') {
      i++;
      continue;
    }
    if (/[0-9.]/.test(ch)) {
      numberRe.lastIndex = i;
      const m = numberRe.exec(src);
      if (!m) throw new CalcError('Bad number');
      tokens.push({ type: 'num', v: Number(m[1]) });
      i += m[1].length;
      continue;
    }
    if ('+-*/%^()'.includes(ch)) {
      tokens.push({ type: 'op', v: ch });
      i++;
      continue;
    }
    throw new CalcError(`Unsupported character "${ch}"`);
  }
  return tokens;
}

class Parser {
  constructor(tokens) {
    this.t = tokens;
    this.i = 0;
    this.depth = 0;
  }

  peek() {
    return this.t[this.i];
  }

  next() {
    return this.t[this.i++];
  }

  parseAll() {
    if (this.t.length === 0) throw new CalcError('Empty expression');
    const value = this.expr();
    if (this.i < this.t.length) throw new CalcError('Unexpected input');
    return value;
  }

  expr() {
    let v = this.term();
    for (;;) {
      const tk = this.peek();
      if (tk && tk.type === 'op' && (tk.v === '+' || tk.v === '-')) {
        this.i++;
        const r = this.term();
        v = tk.v === '+' ? v + r : v - r;
      } else {
        return v;
      }
    }
  }

  term() {
    let v = this.unary();
    for (;;) {
      const tk = this.peek();
      if (tk && tk.type === 'op' && (tk.v === '*' || tk.v === '/' || tk.v === '%')) {
        this.i++;
        const r = this.unary();
        if (tk.v === '*') {
          v *= r;
        } else {
          if (r === 0) throw new CalcError('Division by zero');
          v = tk.v === '/' ? v / r : v % r;
        }
      } else {
        return v;
      }
    }
  }

  unary() {
    const tk = this.peek();
    if (tk && tk.type === 'op' && (tk.v === '-' || tk.v === '+')) {
      this.i++;
      const v = this.unary();
      return tk.v === '-' ? -v : v;
    }
    return this.power();
  }

  power() {
    const base = this.primary();
    const tk = this.peek();
    if (tk && tk.type === 'op' && tk.v === '^') {
      this.i++;
      return Math.pow(base, this.unary());
    }
    return base;
  }

  primary() {
    const tk = this.next();
    if (!tk) throw new CalcError('Unexpected end of expression');
    if (tk.type === 'num') return tk.v;
    if (tk.v === '(') {
      if (++this.depth > MAX_DEPTH) throw new CalcError('Too deeply nested');
      const v = this.expr();
      const close = this.next();
      if (!close || close.v !== ')') throw new CalcError('Missing )');
      this.depth--;
      return v;
    }
    throw new CalcError('Unexpected token');
  }
}

export function formatNumber(value) {
  if (Number.isInteger(value) && Math.abs(value) < 1e21) return String(value);
  return String(Number(value.toPrecision(12)));
}

// Returns { ok: true, value, display } or { ok: false, error }.
export function evaluate(input) {
  const src = normalize(input ?? '');
  if (src.length === 0 || src.length > MAX_LENGTH) {
    return { ok: false, error: 'Expression is empty or too long' };
  }
  try {
    const value = new Parser(tokenize(src)).parseAll();
    if (!Number.isFinite(value)) throw new CalcError('Result is not a finite number');
    return { ok: true, value, display: formatNumber(value) };
  } catch (err) {
    if (err instanceof CalcError) return { ok: false, error: err.message };
    throw err;
  }
}

// Decides whether the address bar should show a calculator result instead of a search.
// Needs a real binary operator (a "-" only counts when spaced), and rejects date-like or
// version-like text such as 2024-01-01 or 1.2.3 so they still go to search.
export function looksLikeExpression(input) {
  const s = String(input ?? '').trim();
  if (!s || s.length > MAX_LENGTH) return false;
  if (!/^[\d\s.+\-*/%^()×÷·−xX]+$/.test(s)) return false;
  if (/\d+[-/.]\d+[-/.]\d+/.test(s)) return false;
  const binary = /[\d)]\s*[+*/%^×÷·−]\s*[\d(.+-]|[\d)]\s+-\s*[\d(.]|[\d)]\s*[xX×]\s*[\d(]/;
  return binary.test(s) && evaluate(s).ok;
}
