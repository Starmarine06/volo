// Reading-time estimate. Latin words are counted at a words-per-minute rate. CJK ideographs,
// kana and hangul are counted by character at a separate, slower rate.

const CJK = /[\u3040-\u30ff\u3400-\u4dbf\u4e00-\u9fff\uac00-\ud7af]/g;

export function estimateReadingTime(text, { wpm = 238, cpm = 500 } = {}) {
  const input = String(text ?? '');
  const cjkChars = (input.match(CJK) || []).length;
  const latin = input.replace(CJK, ' ');
  const words = latin.split(/\s+/).filter(Boolean).length;
  if (words === 0 && cjkChars === 0) return { words: 0, minutes: 0, label: '0 min read' };
  const exact = words / wpm + cjkChars / cpm;
  const minutes = Math.max(1, Math.ceil(exact));
  return {
    words: words + cjkChars,
    minutes,
    label: `${minutes} min read`,
  };
}
