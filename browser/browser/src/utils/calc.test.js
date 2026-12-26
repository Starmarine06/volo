import { test } from 'node:test';
import assert from 'node:assert/strict';
import { evaluate, looksLikeExpression, formatNumber } from './calc.js';

test('basic precedence and parentheses', () => {
  assert.equal(evaluate('2 + 3 * 4').display, '14');
  assert.equal(evaluate('(2 + 3) * 4').display, '20');
  assert.equal(evaluate('10 - 4 - 3').display, '3');
  assert.equal(evaluate('100 / 8 / 5').display, '2.5');
});

test('power is right-associative and binds tighter than unary minus', () => {
  assert.equal(evaluate('2 ^ 3 ^ 2').display, '512');
  assert.equal(evaluate('-2 ^ 2').display, '-4');
  assert.equal(evaluate('2 ^ -1').display, '0.5');
});

test('modulo, unary plus and minus, multiplication signs', () => {
  assert.equal(evaluate('17 % 5').display, '2');
  assert.equal(evaluate('--3').display, '3');
  assert.equal(evaluate('3 × 4').display, '12');
  assert.equal(evaluate('6 ÷ 3').display, '2');
  assert.equal(evaluate('2x3').display, '6');
});

test('float noise is trimmed', () => {
  assert.equal(evaluate('0.1 + 0.2').display, '0.3');
});

test('errors are returned, not thrown', () => {
  assert.equal(evaluate('1 / 0').ok, false);
  assert.match(evaluate('1 / 0').error, /Division by zero/);
  assert.equal(evaluate('(1 + 2').ok, false);
  assert.equal(evaluate('1 + 2)').ok, false);
  assert.equal(evaluate('').ok, false);
  assert.equal(evaluate('2 + abc').ok, false);
  assert.equal(evaluate('9 ^ 9 ^ 9').ok, false);
});

test('hostile input is rejected without eval', () => {
  assert.equal(evaluate('alert(1)').ok, false);
  assert.equal(evaluate('constructor.constructor("x")').ok, false);
  assert.equal(evaluate('1;2').ok, false);
  assert.equal(evaluate('('.repeat(60) + '1' + ')'.repeat(60)).ok, false);
  assert.equal(evaluate('1+'.repeat(150) + '1').ok, false);
});

test('address bar only treats real arithmetic as math', () => {
  assert.equal(looksLikeExpression('2 + 2'), true);
  assert.equal(looksLikeExpression('(3 * 4) - 1'), true);
  assert.equal(looksLikeExpression('2 - 1'), true);
  assert.equal(looksLikeExpression('2024'), false);
  assert.equal(looksLikeExpression('2024-01-01'), false);
  assert.equal(looksLikeExpression('1.2.3'), false);
  assert.equal(looksLikeExpression('example.com'), false);
  assert.equal(looksLikeExpression('-5'), false);
  assert.equal(looksLikeExpression('1/0'), false);
});

test('formatNumber keeps integers exact and rounds long decimals', () => {
  assert.equal(formatNumber(42), '42');
  assert.equal(formatNumber(1 / 3), '0.333333333333');
});
