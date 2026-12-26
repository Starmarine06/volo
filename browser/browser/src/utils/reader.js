// Reader-mode extraction from untrusted HTML. Returns plain text blocks only: no markup, no
// links, no scripts. Uses regex passes, not a DOM, so it runs in Node tests and in a worker.
import { cleanText } from './markup.js';

const MAX_INPUT = 2 * 1024 * 1024;
const MAX_BLOCKS = 2000;

// Removed with their contents before any other step.
const DROP_WITH_CONTENT = [
  'head', 'script', 'style', 'noscript', 'template', 'svg', 'canvas', 'iframe', 'object',
  'embed', 'form', 'button', 'select', 'textarea', 'nav', 'aside', 'footer', 'header',
];

const BLOCK_RE = /<(h[1-6]|p|li|pre)\b[^>]*>([\s\S]*?)<\/\1\s*>/gi;

function stripDropped(html) {
  let out = html.replace(/<!--[\s\S]*?-->/g, '');
  for (const tag of DROP_WITH_CONTENT) {
    out = out.replace(new RegExp(`<${tag}\\b[\\s\\S]*?<\\/${tag}\\s*>`, 'gi'), ' ');
  }
  return out;
}

// Pulls heading, paragraph, list item and preformatted blocks, in document order.
function extractBlocks(html) {
  const blocks = [];
  BLOCK_RE.lastIndex = 0;
  let m;
  while ((m = BLOCK_RE.exec(html)) !== null && blocks.length < MAX_BLOCKS) {
    const tag = m[1].toLowerCase();
    const text = cleanText(m[2]);
    if (!text) continue;
    if (tag[0] === 'h') {
      blocks.push({ type: 'heading', level: Number(tag[1]), text });
    } else if (tag === 'li') {
      blocks.push({ type: 'item', text });
    } else if (tag === 'pre') {
      blocks.push({ type: 'code', text });
    } else {
      blocks.push({ type: 'paragraph', text });
    }
  }
  return blocks;
}

function textLength(blocks) {
  return blocks.reduce((sum, b) => sum + (b.type === 'heading' ? 0 : b.text.length), 0);
}

function findTitle(html, blocks) {
  const t = /<title\b[^>]*>([\s\S]*?)<\/title\s*>/i.exec(html);
  const fromTitle = t ? cleanText(t[1]) : '';
  if (fromTitle) return fromTitle;
  const h1 = blocks.find((b) => b.type === 'heading' && b.level === 1);
  return h1 ? h1.text : '';
}

function findByline(html) {
  const m = /<meta\b[^>]*name\s*=\s*["']author["'][^>]*content\s*=\s*["']([^"']{1,200})["']/i.exec(html);
  return m ? cleanText(m[1]) : '';
}

const MIN_ARTICLE_TEXT = 200;

// Uses the longest <article> or <main> when it has enough text. Otherwise the whole body,
// since a page with no semantic container is usually all content.
function pickBlocks(html) {
  let best = null;
  let bestLen = -1;
  for (const tag of ['article', 'main']) {
    const re = new RegExp(`<${tag}\\b[^>]*>([\\s\\S]*?)<\\/${tag}\\s*>`, 'gi');
    let m;
    while ((m = re.exec(html)) !== null) {
      const blocks = extractBlocks(m[1]);
      const len = textLength(blocks);
      if (len > bestLen) {
        best = blocks;
        bestLen = len;
      }
    }
  }
  if (best && bestLen >= MIN_ARTICLE_TEXT) return best;
  const body = /<body\b[^>]*>([\s\S]*)<\/body\s*>/i.exec(html);
  return extractBlocks(body ? body[1] : html);
}

// Returns { title, byline, blocks, text, wordCount }. An empty result has no blocks.
export function extractReader(input) {
  const raw = String(input ?? '').slice(0, MAX_INPUT);
  const best = pickBlocks(stripDropped(raw));
  const text = best.map((b) => b.text).join('\n\n');
  return {
    title: findTitle(raw, best),
    byline: findByline(raw),
    blocks: best,
    text,
    wordCount: text ? text.split(/\s+/).filter(Boolean).length : 0,
  };
}
