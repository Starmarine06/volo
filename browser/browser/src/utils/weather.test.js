import { test } from 'node:test';
import assert from 'node:assert/strict';
import { buildForecastUrl, parseForecast, fetchWeather, describeWeatherCode } from './weather.js';

const SAMPLE = {
  latitude: 51.5,
  longitude: -0.12,
  current: { time: '2026-12-27T10:00', temperature_2m: 6.4, relative_humidity_2m: 81.2, weather_code: 61, wind_speed_10m: 14.7 },
};

test('URL uses Open-Meteo without a key and only numeric coordinates', () => {
  const url = buildForecastUrl({ latitude: 51.5, longitude: -0.12, unit: 'fahrenheit' });
  assert.ok(url.startsWith('https://api.open-meteo.com/v1/forecast?'));
  const params = new URL(url).searchParams;
  assert.equal(params.get('latitude'), '51.5000');
  assert.equal(params.get('temperature_unit'), 'fahrenheit');
  assert.equal(params.get('wind_speed_unit'), 'kmh');
  assert.equal(params.has('apikey'), false);
});

test('coordinates are range checked', () => {
  assert.throws(() => buildForecastUrl({ latitude: 91, longitude: 0 }), RangeError);
  assert.throws(() => buildForecastUrl({ latitude: 0, longitude: 181 }), RangeError);
  assert.throws(() => buildForecastUrl({ latitude: 'x', longitude: 0 }), RangeError);
  assert.throws(() => buildForecastUrl({ latitude: 0, longitude: 0, unit: 'kelvin' }), RangeError);
});

test('parses current conditions', () => {
  const f = parseForecast(SAMPLE);
  assert.deepEqual(f, {
    temperature: 6,
    temperatureUnit: 'C',
    humidity: 81,
    windSpeed: 15,
    windUnit: 'km/h',
    condition: 'Slight rain',
    icon: 'rain',
    time: '2026-12-27T10:00',
  });
});

test('rejects malformed responses', () => {
  assert.throws(() => parseForecast({}), /no current/);
  assert.throws(() => parseForecast({ current: { temperature_2m: '6', wind_speed_10m: 1, weather_code: 0 } }), /not numbers/);
  assert.throws(() => parseForecast({ current: { temperature_2m: 1, wind_speed_10m: 1, weather_code: 1.5 } }), /integer/);
});

test('unknown weather codes map to Unknown', () => {
  assert.deepEqual(describeWeatherCode(999), { text: 'Unknown', icon: 'unknown' });
  assert.equal(describeWeatherCode(95).icon, 'storm');
});

test('fetchWeather uses the injected fetch and never the network in tests', async () => {
  let seen = null;
  const fakeFetch = async (url, opts) => {
    seen = { url, opts };
    return { ok: true, status: 200, json: async () => SAMPLE };
  };
  const f = await fetchWeather({ latitude: 51.5, longitude: -0.12, fetchImpl: fakeFetch });
  assert.equal(f.condition, 'Slight rain');
  assert.match(seen.url, /api\.open-meteo\.com/);
  assert.equal(seen.opts.credentials, 'omit');
});

test('fetchWeather rejects on HTTP errors', async () => {
  const fakeFetch = async () => ({ ok: false, status: 503 });
  await assert.rejects(
    fetchWeather({ latitude: 0, longitude: 0, fetchImpl: fakeFetch }),
    /failed \(503\)/,
  );
});
