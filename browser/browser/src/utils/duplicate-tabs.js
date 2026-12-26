// Finds open tabs that point at the same page. URLs are normalized first, so differences
// that do not change the page (fragment, www., tracking parameters, parameter order,
// trailing slash) do not hide a duplicate. Only http, https and file URLs are compared.

const COMPARABLE = new Set(['http:', 'https:', 'file:']);
const TRACKING = /^(utm_[a-z]+|fbclid|gclid|dclid|msclkid|mc_cid|mc_eid|igshid|ref|ref_src|si)$/i;

// Returns the comparison key for a URL, or null if it cannot be compared.
export function normalizeUrl(raw) {
  let url;
  try {
    url = new URL(String(raw ?? '').trim());
  } catch {
    return null;
  }
  if (!COMPARABLE.has(url.protocol)) return null;
  const host = url.hostname.toLowerCase().replace(/^www\./, '');
  const port = url.port && !(url.protocol === 'http:' && url.port === '80')
    && !(url.protocol === 'https:' && url.port === '443') ? `:${url.port}` : '';
  let path = url.pathname.replace(/\/+$/, '');
  if (path === '') path = '/';
  const params = [];
  for (const [key, value] of url.searchParams) {
    if (!TRACKING.test(key)) params.push([key, value]);
  }
  params.sort((a, b) => (a[0] === b[0] ? (a[1] < b[1] ? -1 : a[1] > b[1] ? 1 : 0) : a[0] < b[0] ? -1 : 1));
  const query = params.length
    ? '?' + params.map(([k, v]) => `${encodeURIComponent(k)}=${encodeURIComponent(v)}`).join('&')
    : '';
  return `${url.protocol}//${host}${port}${path}${query}`;
}

// tabs: [{ id, url, title? }]. Returns groups of two or more tabs that share a key, in the
// order their first member appears: [{ key, tabs: [{ id, url, title }] }].
export function findDuplicateTabs(tabs) {
  const groups = new Map();
  for (const tab of Array.isArray(tabs) ? tabs : []) {
    const key = normalizeUrl(tab?.url);
    if (key === null) continue;
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key).push({ id: tab.id, url: tab.url, title: tab.title ?? '' });
  }
  return [...groups.entries()]
    .filter(([, members]) => members.length > 1)
    .map(([key, members]) => ({ key, tabs: members }));
}

// Ids of every tab that duplicates an earlier one, so the caller can offer "close duplicates".
export function duplicateIdsToClose(tabs) {
  const ids = [];
  for (const group of findDuplicateTabs(tabs)) {
    for (const tab of group.tabs.slice(1)) ids.push(tab.id);
  }
  return ids;
}
