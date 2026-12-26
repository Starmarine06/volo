import { test } from 'node:test';
import assert from 'node:assert/strict';
import { convert, parseConversion, findUnit, _internal } from './units.js';

test('lookup keys do not collide when lowercased', () => {
  assert.equal(_internal.LOWER_COLLISIONS.size, 0);
  assert.equal(findUnit('MB').unit, 'MB');
  assert.equal(findUnit('KiB').unit, 'KiB');
});

test('linear conversions go through the base unit', () => {
  assert.equal(convert(10, 'km', 'mi').result, 6.213711922);
  assert.equal(convert(1, 'ft', 'in').result, 12);
  assert.equal(convert(2, 'lb', 'g').result, 907.18474);
  assert.equal(convert(1, 'GB', 'MiB').result, 953.6743164);
  assert.equal(convert(60, 'km/h', 'mph').result, 37.28227153);
});

test('temperature converts through kelvin', () => {
  assert.equal(convert(100, 'C', 'F').result, 212);
  assert.equal(convert(32, 'F', 'C').result, 0);
  assert.equal(convert(0, 'C', 'K').result, 273.15);
  assert.equal(convert(-40, 'F', 'C').result, -40);
});

test('cross-category and unknown units are errors', () => {
  assert.equal(convert(1, 'kg', 'm').ok, false);
  assert.match(convert(1, 'kg', 'm').error, /Cannot convert/);
  assert.equal(convert(1, 'furlong', 'm').ok, false);
  assert.equal(convert('abc', 'm', 'ft').ok, false);
  assert.equal(convert(Infinity, 'm', 'ft').ok, false);
});

test('parseConversion reads common phrasings', () => {
  const a = parseConversion('10 km to mi');
  assert.equal(a.ok, true);
  assert.equal(a.result, 6.213711922);
  assert.equal(parseConversion('100°F in C').result, 37.77777778);
  assert.equal(parseConversion('5 gal = l').result, 18.92705892);
  assert.equal(parseConversion('3 in in mm').result, 76.2);
});

test('text that is not a conversion is rejected', () => {
  assert.equal(parseConversion('weather in paris').ok, false);
  assert.equal(parseConversion('').ok, false);
  assert.equal(parseConversion('2 + 2').ok, false);
});
