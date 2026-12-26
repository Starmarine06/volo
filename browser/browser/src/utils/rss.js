// RSS 2.0 and Atom parsing for the news widget. Input is untrusted XML, handled as text:
// tags are stripped, entities are decoded once, and only http(s) links are kept.
// Regex-based on purpose (no XML parser dependency). Input is capped in size and item count.
import { cleanText } from './markup.js';

const MAX_INPUT = 2 * 1024 * 1024;
const MAX_SUMMARY = 300;

function unwrapCdata(raw) {
  const m = /^\s*<!\[CDATA\[([\s\S]*?)\]\]>\s*$/.exec(raw);
  return m ? m[1] : raw;
}

// Text of the first <name> element in body, or ''.
function field(body, name) {
  const re = new RegExp(`<${name}\\b[^>]*>([\\s\\S]*?)<\\/${name}\\s*>`, 'i');
  const m = re.exec(body);
  return m ? cleanText(unwrapCdata(m[1])) : '';
}

function safeLink(raw) {
  const value = String(raw ?? '').trim();
  if (!value) return null;
  try {
    const url = new URL(value);
    return url.protocol === 'http:' || url.protocol === 'https:' ? url.href : null;
  } catch {
    return null;
  }
}

function atomLink(body) {
  const tags = body.match(/<link\b[^>]*\/?>/gi) || [];
  for (const tag of tags) {
    const rel = /\brel\s*=\s*["']([^"']*)["']/i.exec(tag);
    if (rel && rel[1].toLowerCase() !== 'alternate') continue;
    const href = /\bhref\s*=\s*["']([^"']*)["']/i.exec(tag);
    const link = href ? safeLink(decodeHref(href[1])) : null;
    if (link) return link;
  }
  return null;
}

function decodeHref(value) {
  return value.replace(/&amp;/g, '&');
}

function isoDate(raw) {
  if (!raw) return null;
  const t = Date.parse(raw);
  return Number.isFinite(t) ? new Date(t).toISOString() : null;
}

function summarize(text) {
  return text.length > MAX_SUMMARY ? `${text.slice(0, MAX_SUMMARY - 1).trimEnd()}…` : text;
}

function parseRss(body) {
  return {
    title: field(body, 'title'),
    link: safeLink(field(body, 'link')),
    published: isoDate(field(body, 'pubDate') || field(body, 'dc:date')),
    summary: summarize(field(body, 'description') || field(body, 'content:encoded')),
  };
}

function parseAtom(body) {
  return {
    title: field(body, 'title'),
    link: atomLink(body),
    published: isoDate(field(body, 'published') || field(body, 'updated')),
    summary: summarize(field(body, 'summary') || field(body, 'content')),
  };
}

// Returns { kind: 'rss' | 'atom' | 'unknown', title, items: [{ title, link, published, summary }] }.
// Items without a title or a valid http(s) link are dropped.
export function parseFeed(xml, { maxItems = 50 } = {}) {
  const text = String(xml ?? '').replace(/^\uFEFF/, '').slice(0, MAX_INPUT);
  let kind = 'unknown';
  let itemRe;
  let parse;
  if (/<rss\b/i.test(text) || /<channel\b/i.test(text)) {
    kind = 'rss';
    itemRe = /<item\b[^>]*>([\s\S]*?)<\/item\s*>/gi;
    parse = parseRss;
  } else if (/<feed\b/i.test(text)) {
    kind = 'atom';
    itemRe = /<entry\b[^>]*>([\s\S]*?)<\/entry\s*>/gi;
    parse = parseAtom;
  } else {
    return { kind, title: '', items: [] };
  }

  const items = [];
  const bodies = [];
  let m;
  while ((m = itemRe.exec(text)) !== null) bodies.push(m[1]);
  // Feed-level title: look in the text with the item bodies removed.
  const channel = text.replace(itemRe, '');
  const feedTitle = field(channel, 'title');

  for (const body of bodies) {
    if (items.length >= maxItems) break;
    const item = parse(body);
    if (item.title && item.link) items.push(item);
  }
  return { kind, title: feedTitle, items };
}
