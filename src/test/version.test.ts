import { readFileSync } from 'node:fs';
import { expect, it } from 'vitest';

it('has one version for the app, the packages and the changelog', () => {
  const { version } = JSON.parse(readFileSync('package.json', 'utf8'));
  expect(readFileSync('Cargo.toml', 'utf8')).toContain(`\nversion = "${version}"`);
  expect(JSON.parse(readFileSync('src-tauri/tauri.conf.json', 'utf8')).version).toBe('../package.json');
  expect(readFileSync('CHANGELOG.md', 'utf8')).toMatch(new RegExp(`^## ${version.replaceAll('.', '\\.')} `, 'm'));
});
