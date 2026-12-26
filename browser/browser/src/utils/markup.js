// Text helpers for untrusted markup (HTML and XML). Everything returned is plain text.
// Tags are removed before entities are decoded, so decoded "&lt;b&gt;" stays as text.

const NAMED_ENTITIES = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: ' ' };

export function decodeEntities(input) {
  return String(input).replace(/&(#x[0-9a-fA-F]+|#[0-9]+|[a-zA-Z]+);/g, (match, body) => {
    if (body[0] === '#') {
      const hex = body[1] === 'x' || body[1] === 'X';
      const code = parseInt(body.slice(hex ? 2 : 1), hex ? 16 : 10);
      if (!Number.isFinite(code) || code <= 0 || code > 0x10ffff || (code >= 0xd800 && code <= 0xdfff)) {
        return '\uFFFD';
      }
      return String.fromCodePoint(code);
    }
    return Object.prototype.hasOwnProperty.call(NAMED_ENTITIES, body) ? NAMED_ENTITIES[body] : match;
  });
}

export function stripTags(input) {
  return String(input)
    .replace(/<!--[\s\S]*?-->/g, '')
    .replace(/<br\b[^>]*>/gi, ' ')
    .replace(/<\/?[a-zA-Z!][^>]*>/g, '');
}

export function collapseWhitespace(input) {
  return String(input).replace(/\s+/g, ' ').trim();
}

// Tags out, entities decoded once, whitespace collapsed.
export function cleanText(input) {
  return collapseWhitespace(decodeEntities(stripTags(input)));
}
