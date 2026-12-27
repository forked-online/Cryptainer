import { readFileSync } from 'node:fs';
import { expect, it } from 'vitest';

const css = readFileSync('src/app.css', 'utf8');
type Tokens = Record<string, string>;
const tokens = (selector: string): Tokens => {
  const line = css.split('\n').find((l) => l.startsWith(`${selector} {`)) ?? '';
  return Object.fromEntries([...line.matchAll(/--([\w-]+): (#\w+)/g)].map((m) => [m[1], m[2]]));
};
const root = Object.fromEntries([...css.slice(0, css.indexOf('}')).matchAll(/--([\w-]+): (#\w+)/g)].map((m) => [m[1], m[2]]));

const light = (hex: string) => {
  const full = hex.length === 4 ? [...hex.slice(1)].map((c) => c + c).join('') : hex.slice(1);
  const [r, g, b] = [0, 2, 4].map((i) => {
    const c = parseInt(full.slice(i, i + 2), 16) / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const contrast = (a: string, b: string) => {
  const [hi, lo] = [light(a), light(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
};

// Text and the surfaces it is drawn on.
const TEXT = [
  ['ink', 'bg'], ['ink', 'side'], ['ink', 'tint'], ['dim', 'bg'], ['dim', 'side'], ['dim', 'tint'],
  ['accent', 'bg'], ['on', 'accent'], ['bad', 'bg'], ['bad', 'bad-bg'],
];

for (const platform of ['linux', 'windows', 'macos', 'android']) {
  for (const theme of ['light', 'cipher', 'terminal']) {
    it(`${platform} ${theme}: text is readable and fields have a visible edge`, () => {
      const own = `[data-platform='${platform}']`;
      const t: Tokens = {
        ...root,
        ...tokens(own),
        ...(theme === 'light' ? {} : tokens(theme === 'terminal' ? "[data-theme='terminal'][data-theme]" : "[data-theme='cipher']")),
        ...(theme === 'cipher' ? tokens(`[data-theme='cipher']${own}`) : {}),
      };
      const weak = TEXT.filter(([a, b]) => contrast(t[a], t[b]) < 4.5).map(([a, b]) => `${a} on ${b}: ${contrast(t[a], t[b]).toFixed(2)}`);
      if (contrast(t.edge, t.bg) < 3) weak.push(`edge on bg: ${contrast(t.edge, t.bg).toFixed(2)}`);
      expect(weak).toEqual([]);
    });
  }
}
