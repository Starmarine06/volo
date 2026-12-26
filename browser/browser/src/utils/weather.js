// Weather for the new-tab widget, from Open-Meteo (no API key). The network call takes an
// injected fetch so tests never touch the network. Response fields are validated before use.

const ENDPOINT = 'https://api.open-meteo.com/v1/forecast';
const CURRENT_FIELDS = ['temperature_2m', 'relative_humidity_2m', 'weather_code', 'wind_speed_10m'];

// WMO weather interpretation codes used by Open-Meteo.
const WMO = {
  0: ['Clear sky', 'clear'],
  1: ['Mainly clear', 'clear'],
  2: ['Partly cloudy', 'cloudy'],
  3: ['Overcast', 'cloudy'],
  45: ['Fog', 'fog'],
  48: ['Depositing rime fog', 'fog'],
  51: ['Light drizzle', 'drizzle'],
  53: ['Moderate drizzle', 'drizzle'],
  55: ['Dense drizzle', 'drizzle'],
  56: ['Light freezing drizzle', 'drizzle'],
  57: ['Dense freezing drizzle', 'drizzle'],
  61: ['Slight rain', 'rain'],
  63: ['Moderate rain', 'rain'],
  65: ['Heavy rain', 'rain'],
  66: ['Light freezing rain', 'rain'],
  67: ['Heavy freezing rain', 'rain'],
  71: ['Slight snow', 'snow'],
  73: ['Moderate snow', 'snow'],
  75: ['Heavy snow', 'snow'],
  77: ['Snow grains', 'snow'],
  80: ['Slight rain showers', 'rain'],
  81: ['Moderate rain showers', 'rain'],
  82: ['Violent rain showers', 'rain'],
  85: ['Slight snow showers', 'snow'],
  86: ['Heavy snow showers', 'snow'],
  95: ['Thunderstorm', 'storm'],
  96: ['Thunderstorm with slight hail', 'storm'],
  99: ['Thunderstorm with heavy hail', 'storm'],
};

export function describeWeatherCode(code) {
  const entry = WMO[code];
  return entry ? { text: entry[0], icon: entry[1] } : { text: 'Unknown', icon: 'unknown' };
}

// unit: 'celsius' or 'fahrenheit'. Wind is always km/h.
export function buildForecastUrl({ latitude, longitude, unit = 'celsius', timezone = 'auto' } = {}) {
  const lat = Number(latitude);
  const lon = Number(longitude);
  if (!Number.isFinite(lat) || lat < -90 || lat > 90) throw new RangeError('Latitude out of range');
  if (!Number.isFinite(lon) || lon < -180 || lon > 180) throw new RangeError('Longitude out of range');
  if (unit !== 'celsius' && unit !== 'fahrenheit') throw new RangeError('Unit must be celsius or fahrenheit');
  const params = new URLSearchParams({
    latitude: lat.toFixed(4),
    longitude: lon.toFixed(4),
    current: CURRENT_FIELDS.join(','),
    timezone,
    temperature_unit: unit,
    wind_speed_unit: 'kmh',
  });
  return `${ENDPOINT}?${params.toString()}`;
}

// Validates an Open-Meteo JSON body. Throws on missing or malformed fields.
export function parseForecast(json, unit = 'celsius') {
  const current = json?.current;
  if (!current || typeof current !== 'object') throw new Error('Forecast has no current conditions');
  const temperature = current.temperature_2m;
  const humidity = current.relative_humidity_2m;
  const wind = current.wind_speed_10m;
  const code = current.weather_code;
  if (!Number.isFinite(temperature) || !Number.isFinite(wind)) throw new Error('Forecast values are not numbers');
  if (!Number.isInteger(code)) throw new Error('Forecast weather code is not an integer');
  const condition = describeWeatherCode(code);
  return {
    temperature: Math.round(temperature),
    temperatureUnit: unit === 'fahrenheit' ? 'F' : 'C',
    humidity: Number.isFinite(humidity) ? Math.round(humidity) : null,
    windSpeed: Math.round(wind),
    windUnit: 'km/h',
    condition: condition.text,
    icon: condition.icon,
    time: typeof current.time === 'string' ? current.time.slice(0, 32) : null,
  };
}

// Fetches and parses. Resolves to the parsed forecast, or rejects with an Error.
export async function fetchWeather({
  latitude,
  longitude,
  unit = 'celsius',
  fetchImpl = globalThis.fetch,
  timeoutMs = 8000,
} = {}) {
  const url = buildForecastUrl({ latitude, longitude, unit });
  const controller = typeof AbortController === 'function' ? new AbortController() : null;
  const timer = controller ? setTimeout(() => controller.abort(), timeoutMs) : null;
  try {
    const res = await fetchImpl(url, { signal: controller?.signal, credentials: 'omit', referrerPolicy: 'no-referrer' });
    if (!res || !res.ok) throw new Error(`Weather request failed (${res ? res.status : 'no response'})`);
    return parseForecast(await res.json(), unit);
  } finally {
    if (timer) clearTimeout(timer);
  }
}
