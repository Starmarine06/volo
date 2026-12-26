// Unit conversion for the address bar, e.g. "10 km to mi" or "100 °F in C".
// Linear categories convert through a base unit. Temperature converts through kelvin.

const CATEGORIES = {
  length: {
    mm: 0.001, cm: 0.01, m: 1, km: 1000, in: 0.0254, ft: 0.3048, yd: 0.9144, mi: 1609.344, nmi: 1852,
  },
  mass: {
    mg: 1e-6, g: 0.001, kg: 1, t: 1000, oz: 0.028349523125, lb: 0.45359237, st: 6.35029318,
  },
  volume: {
    ml: 0.001, l: 1, tsp: 0.00492892159375, tbsp: 0.01478676478125, floz: 0.0295735295625,
    cup: 0.2365882365, pt: 0.473176473, qt: 0.946352946, gal: 3.785411784, m3: 1000,
  },
  speed: {
    'm/s': 1, 'km/h': 1000 / 3600, mph: 0.44704, kn: 0.514444,
  },
  data: {
    B: 1, KB: 1e3, MB: 1e6, GB: 1e9, TB: 1e12, KiB: 1024, MiB: 1024 ** 2, GiB: 1024 ** 3, TiB: 1024 ** 4,
  },
  temperature: {
    C: true, F: true, K: true,
  },
};

const ALIASES = {
  '°c': 'C', celsius: 'C', '°f': 'F', fahrenheit: 'F', kelvin: 'K', '°k': 'K',
  meter: 'm', meters: 'm', metre: 'm', metres: 'm', kilometer: 'km', kilometers: 'km',
  mile: 'mi', miles: 'mi', foot: 'ft', feet: 'ft', inch: 'in', inches: 'in', pound: 'lb', pounds: 'lb',
  kph: 'km/h', 'kilometers per hour': 'km/h', knot: 'kn', knots: 'kn', litre: 'l', liter: 'l',
};

// Case-sensitive exact match first, then a lowercase match. Keys that collide when lowercased
// are excluded from the fallback so "MB" and "mb" never silently swap.
const INDEX = new Map();
const LOWER_INDEX = new Map();
const LOWER_COLLISIONS = new Set();
for (const [category, units] of Object.entries(CATEGORIES)) {
  for (const unit of Object.keys(units)) {
    INDEX.set(unit, { category, unit });
    const low = unit.toLowerCase();
    if (LOWER_INDEX.has(low)) LOWER_COLLISIONS.add(low);
    LOWER_INDEX.set(low, { category, unit });
  }
}

export function findUnit(name) {
  const raw = String(name ?? '').trim();
  if (!raw) return null;
  if (INDEX.has(raw)) return INDEX.get(raw);
  const alias = ALIASES[raw] ?? ALIASES[raw.toLowerCase()];
  if (alias && INDEX.has(alias)) return INDEX.get(alias);
  const low = raw.toLowerCase();
  if (LOWER_COLLISIONS.has(low)) return null;
  if (LOWER_INDEX.has(low)) return LOWER_INDEX.get(low);
  if (ALIASES[low] && INDEX.has(ALIASES[low])) return INDEX.get(ALIASES[low]);
  return null;
}

function toKelvin(value, unit) {
  if (unit === 'C') return value + 273.15;
  if (unit === 'F') return ((value - 32) * 5) / 9 + 273.15;
  return value;
}

function fromKelvin(kelvin, unit) {
  if (unit === 'C') return kelvin - 273.15;
  if (unit === 'F') return ((kelvin - 273.15) * 9) / 5 + 32;
  return kelvin;
}

function round(value) {
  return Number(value.toPrecision(10));
}

// Returns { ok: true, value, from, to, result, display } or { ok: false, error }.
export function convert(value, fromName, toName) {
  const num = Number(value);
  if (!Number.isFinite(num)) return { ok: false, error: 'Not a number' };
  const from = findUnit(fromName);
  const to = findUnit(toName);
  if (!from || !to) return { ok: false, error: 'Unknown unit' };
  if (from.category !== to.category) {
    return { ok: false, error: `Cannot convert ${from.category} to ${to.category}` };
  }
  let result;
  if (from.category === 'temperature') {
    result = fromKelvin(toKelvin(num, from.unit), to.unit);
  } else {
    const units = CATEGORIES[from.category];
    result = (num * units[from.unit]) / units[to.unit];
  }
  if (!Number.isFinite(result)) return { ok: false, error: 'Result is out of range' };
  result = round(result);
  return {
    ok: true,
    value: num,
    from: from.unit,
    to: to.unit,
    result,
    display: `${round(num)} ${from.unit} = ${result} ${to.unit}`,
  };
}

const PATTERN = /^\s*([-+]?(?:\d+\.?\d*|\.\d+))\s*(\S+?)\s+(?:to|in|as|=|->)\s+(\S+)\s*$/i;

// Parses "10 km to mi", "100°F in C", "5 gal = l". Returns the convert() result or { ok: false }.
export function parseConversion(text) {
  const m = PATTERN.exec(String(text ?? ''));
  if (!m) return { ok: false, error: 'Not a unit conversion' };
  return convert(m[1], m[2], m[3]);
}

export const _internal = { CATEGORIES, LOWER_COLLISIONS };
