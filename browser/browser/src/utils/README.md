# Browser utils (plain JS modules)

Self-contained ES modules for the Volo UI and address bar. No dependencies, no `eval`, no
`Function()`. Untrusted input (page HTML, feed XML, user text) is handled as text only.

Run the tests from `engine/browser` (Node 21+; uses the built-in `node:test` runner, no
network access):

    node --test src/utils/*.test.js

Load in the UI page with `<script type="module">` or `import`. Nothing here is wired into
`main.rs`, `ui.html`, `home.html` or `patched/` yet. Integration is listed per module below.

## Modules

### markup.js
Helpers shared by reader and RSS. `cleanText(raw)` strips tags, decodes entities once and
collapses whitespace. Tags are stripped before decoding, so `&lt;b&gt;` stays as text.
Integrated by: no direct caller. Used by `reader.js` and `rss.js`.

### calc.js
Address-bar calculator. Recursive-descent parser with `+ - * / % ^`, parentheses, decimals,
unary sign, and `x`, `×`, `÷` as operators. Input is capped at 200 characters and nesting at
50 levels.
- `evaluate(text)` returns `{ ok, value, display }` or `{ ok: false, error }`.
- `looksLikeExpression(text)` is true only for real arithmetic. A `-` counts only when spaced,
  and date- or version-like text (`2024-01-01`, `1.2.3`) is rejected.
- Integration (frontend): in the omnibox handler, if `looksLikeExpression(input)`, show
  `display` as the first suggestion. Enter copies the result and does not navigate. Core is not
  involved.

### units.js
Unit conversion from the address bar. Length, mass, volume, speed, data (decimal and binary
prefixes) and temperature (C, F, K).
- `parseConversion("10 km to mi")` returns `{ ok, value, from, to, result, display }`. Accepts
  `to`, `in`, `as`, `=`, `->`.
- Integration (frontend): call it after `looksLikeExpression` fails. Show `display` as a
  suggestion. Covers a small unit set only; extend `CATEGORIES` and `ALIASES` to add units.

### password.js
Password generation with `crypto.getRandomValues` and rejection sampling (no modulo bias).
Guarantees at least one character from each enabled set.
- `generatePassword({ length, lower, upper, digits, symbols, excludeAmbiguous })`.
- `entropyBits(length, options)` gives an estimate for display.
- Integration (frontend + core): needs the origin check (security M1) first, per the roadmap.
  Fill goes through the existing password-fill path; the frontend only calls the generator.

### qr.js
QR encoder: byte mode, versions 1 to 10, error correction level M, mask selection by penalty.
Pure JS, no dependencies.
- `encode(text)` returns `{ size, version, mask, modules }` (row-major `Uint8Array`, 1 = dark).
- `toSvg(text, { border })` returns an SVG string built only from numbers and fixed markup.
- `chooseVersion` and `byteCapacity` report the limit (213 bytes at version 10, level M).
  Longer text throws `RangeError`.
- Tests decode the matrix back, check the format bits and Reed-Solomon ECC of every block, and
  round-trip text at each version's capacity. They do not scan with a phone or a QR reader.
  Scan a few codes from the built UI before relying on this.
- Integration (frontend): "Share page as QR" in the page menu, shown in an overlay as
  `toSvg(url)`. Insert the SVG with `innerHTML` only because it is built from numbers here.

### reader.js
Reader mode. `extractReader(html)` returns `{ title, byline, blocks, text, wordCount }`, where
each block is `{ type: 'heading' | 'paragraph' | 'item' | 'code', text, level? }`.
- Drops `script`, `style`, `nav`, `aside`, `header`, `footer`, `form`, `iframe`, comments and
  similar. Uses the longest `<article>` or `<main>` with at least 200 characters of text, else
  the body.
- Output has no markup and no links. The reader view renders blocks as text nodes.
- Regex-based, not a DOM parser. Expect misses on unusual layouts. Input is capped at 2 MB.
- Integration (frontend): reader view reads the page source (`document.documentElement.outerHTML`
  or the HTML that core already holds). Render each block with `textContent`.

### reading-time.js
`estimateReadingTime(text, { wpm = 238, cpm = 500 })` returns `{ words, minutes, label }`. Latin
words are counted per minute at `wpm`. CJK characters are counted per minute at `cpm`.
- Integration (frontend): reader view header, using `extractReader(...).text`.

### duplicate-tabs.js
Finds tabs that point at the same page.
- `normalizeUrl(url)` drops `www.`, the fragment, default ports, trailing slashes, tracking
  parameters (`utm_*`, `fbclid`, `gclid`, `ref`, `si` and similar), and sorts query parameters.
  Only `http:`, `https:` and `file:` are compared.
- `findDuplicateTabs(tabs)` takes `[{ id, url, title }]` and returns groups.
- `duplicateIdsToClose(tabs)` returns the ids after the first tab of each group.
- Integration (frontend + core): tabs page shows a "Close N duplicates" action. Core needs to
  send `url` and `title` per tab in the existing tab contract. No core change is needed for the
  helper itself.

### weather.js
Weather widget from Open-Meteo (no key).
- `buildForecastUrl({ latitude, longitude, unit })` validates coordinates and builds the URL.
- `parseForecast(json, unit)` checks the response and maps WMO codes to text and an icon key.
- `fetchWeather({ latitude, longitude, unit, fetchImpl, timeoutMs })` resolves to the parsed
  forecast. `fetchImpl` is injectable; the tests never use the network.
- Integration (frontend): widget on the new tab page. Coordinates come from the user's saved
  city (not automatic geolocation unless the user allows it). The request goes from the UI page
  with `credentials: 'omit'` and no referrer. Check that the UI page's content security policy
  allows `https://api.open-meteo.com`. Core does not need to change.

### rss.js
RSS 2.0 and Atom parsing for the news widget. `parseFeed(xml, { maxItems })` returns
`{ kind, title, items: [{ title, link, published, summary }] }`.
- Items without a title or with a link that is not `http(s)` are dropped. Dates become ISO
  strings or `null`. Summaries are text, truncated to 300 characters.
- Regex-based, so it is not a full XML parser. Malformed or unusual feeds may give fewer items,
  not unsafe output. Input is capped at 2 MB.
- Integration (frontend): the news widget receives feed text from a fetch done by the UI or
  core, then calls `parseFeed`. Links open through the normal navigation path.

## Not done in this module set

- No changes to `main.rs`, `ui.html`, `home.html`, `patched/` or any Rust code. No cargo build.
- No wiring. Each caller above is a proposal for the frontend or core owner.
- QR output has not been checked with a physical scanner (see qr.js).
