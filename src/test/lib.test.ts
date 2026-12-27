import { describe, expect, it } from 'vitest';
import { describe as details } from '../components/Activity';
import { grammar, hexRows, kindOf, strength, total } from '../lib/files';
import { bytes, duration, tagList } from '../lib/format';
import { parse } from '../settings';

describe('format', () => {
  it('sizes', () => {
    expect([0, 999, 1024, 1_500_000, 1023.9 * 1024 * 1024, 5 * 1024 ** 3].map(bytes)).toEqual(['0 B', '999 B', '1 KB', '1.4 MB', '1 GB', '5 GB']);
  });
  it('lengths of time are rounded and never blank', () => {
    expect([0, 3, 12, 54, 56, 150, 3599, 3600, 5400, 7190].map(duration)).toEqual([
      'a few seconds', 'a few seconds', '15 seconds', '55 seconds', '1 minute', '3 minutes', '1 hour', '1 hour', '1 hour 30 minutes', '2 hours',
    ]);
  });
  it('tags', () => expect(tagList(' a, b,,a ')).toEqual(['a', 'b']));
});

describe('files', () => {
  it('chooses a preview by name', () => {
    const names = ['A.JPG', 'x.mkv', 'x.opus', 'x.pdf', 'main.rs', 'a.java', 'Dockerfile', '.gitignore', 'x.zip', 'noext'];
    expect(names.map(kindOf)).toEqual(['image', 'video', 'audio', 'pdf', 'text', 'text', 'text', 'text', 'other', 'other']);
    expect([grammar('a.rs'), grammar('a.zip')]).toEqual(['rust', null]);
  });
  it('hex rows', () => {
    const [a, b] = hexRows(new Uint8Array([...Array(16).fill(65), 0, 200]));
    expect(a).toEqual({ offset: '00000000', hex: Array(16).fill('41').join(' '), text: 'A'.repeat(16) });
    expect(b).toEqual({ offset: '00000010', hex: '00 c8'.padEnd(47), text: '..' });
  });
  it('an unknown size makes the total unknown', () => {
    expect(total([{ size: 1 }, { size: 2 }])).toBe(3);
    expect(total([{ size: 1 }, { size: null }])).toBeNull();
  });
  it('strength favours length', () => {
    expect(['short', 'aaaaaaaaaaaaaaaaaaaa', 'password', 'Passw0rd', 'correct horse battery', 'Correct horse battery 9'].map(strength)).toEqual([0, 0, 1, 2, 3, 4]);
  });
});

describe('settings from version 1', () => {
  it('carry over', () => {
    expect(parse('terminal', '{"defaultPreset":2,"autoLockTimeout":null}')).toMatchObject({ theme: 'terminal', defaultPreset: 2, autoLockTimeout: null });
  });
  it('fall back when unusable', () => {
    const plain = parse(null, null);
    expect(plain).toMatchObject({ theme: 'system', defaultPreset: 1, autoLockTimeout: 300_000 });
    for (const bad of ['{', '[]', '7', '{"defaultPreset":9,"autoLockTimeout":1}', '{"defaultPreset":"1"}']) expect(parse('nope', bad)).toEqual(plain);
  });
});

it('activity details, old and new', () => {
  expect(details('edit', '{"added":2,"removed":1}')).toBe('2 added, 1 removed');
  expect(details('download', '{"count":3,"failed":1}')).toBe('3 files, 1 failed');
  expect(details('edit', 'not json')).toBe('');
  expect(details('edit', 'null')).toBe('');
});
