import { readFileSync } from 'node:fs';
import { expect, it } from 'vitest';

it('has one version for the app, the packages and the changelog', () => {
  const { version } = JSON.parse(readFileSync('package.json', 'utf8'));
  expect(readFileSync('Cargo.toml', 'utf8')).toContain(`\nversion = "${version}"`);
  expect(JSON.parse(readFileSync('src-tauri/tauri.conf.json', 'utf8')).version).toBe('../package.json');
  // Pinned, so an older app is never offered under the claims of a newer one.
  for (const page of ['README.md', 'astro-landing/src/pages/index.astro']) {
    const links = [...readFileSync(page, 'utf8').matchAll(/releases\/(?:download|tag)\/([^/"`)]+)/g)].map((m) => m[1]);
    expect(readFileSync(page, 'utf8'), page).not.toContain('releases/latest');
    expect(links.length, page).toBeGreaterThan(1);
    expect(new Set(links), page).toEqual(new Set([`v${version}`]));
  }
  expect(readFileSync('CHANGELOG.md', 'utf8')).toMatch(new RegExp(`^## ${version.replaceAll('.', '\\.')} `, 'm'));
});
