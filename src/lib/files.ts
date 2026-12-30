import type { FileEntry } from '../types';

export type Kind = 'image' | 'video' | 'audio' | 'pdf' | 'text' | 'other';

const KINDS: Record<Exclude<Kind, 'other'>, string> = {
  image: 'png jpg jpeg jfif gif webp avif bmp ico svg',
  video: 'mp4 m4v webm mov mkv avi 3gp ogv',
  audio: 'mp3 m4a aac wav flac ogg oga opus',
  pdf: 'pdf',
  text:
    'txt log csv tsv md markdown json jsonl xml yaml yml toml ini cfg conf env properties html htm css scss sass less ' +
    'js mjs cjs jsx ts mts cts tsx vue svelte rs py rb go java kt kts swift c h cc cpp cxx hpp cs m mm php pl lua r ' +
    'scala dart ex exs erl hs clj sh bash zsh fish ps1 bat cmd sql graphql gql proto tf gradle cmake diff patch srt vtt tex',
};

/** Files known by name rather than ending. */
const TEXT_NAMES = /^(dockerfile|makefile|readme|license|licence|changelog|gemfile|rakefile|procfile|\.[a-z]+(rc|ignore|config))$/i;

const byExtension = new Map<string, Kind>(
  Object.entries(KINDS).flatMap(([kind, list]) => list.split(' ').map((e) => [e, kind as Kind] as const)),
);

export function extension(name: string): string {
  const dot = name.lastIndexOf('.');
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : '';
}

export function kindOf(name: string): Kind {
  return byExtension.get(extension(name)) ?? (TEXT_NAMES.test(name) ? 'text' : 'other');
}

/** Names of the grammars that ship with the highlighter. */
const GRAMMARS: Record<string, string> = {
  js: 'jsx', mjs: 'jsx', cjs: 'jsx', jsx: 'jsx', ts: 'tsx', mts: 'tsx', cts: 'tsx', tsx: 'tsx',
  html: 'markup', htm: 'markup', xml: 'markup', vue: 'markup', svelte: 'markup',
  css: 'css', scss: 'css', less: 'css', json: 'json', md: 'markdown', markdown: 'markdown',
  yaml: 'yaml', yml: 'yaml', py: 'python', rs: 'rust', go: 'go', kt: 'kotlin', kts: 'kotlin', swift: 'swift',
  c: 'cpp', h: 'cpp', cc: 'cpp', cpp: 'cpp', cxx: 'cpp', hpp: 'cpp', m: 'objectivec', mm: 'objectivec',
  graphql: 'graphql', gql: 'graphql',
};

export function grammar(name: string): string | null {
  return GRAMMARS[extension(name)] ?? null;
}

export interface HexRow {
  offset: string;
  hex: string;
  text: string;
}

export function hexRows(data: Uint8Array): HexRow[] {
  const rows: HexRow[] = [];
  for (let i = 0; i < data.length; i += 16) {
    const line = [...data.subarray(i, i + 16)];
    rows.push({
      offset: i.toString(16).padStart(8, '0'),
      hex: line.map((b) => b.toString(16).padStart(2, '0')).join(' ').padEnd(47),
      text: line.map((b) => (b > 31 && b < 127 ? String.fromCharCode(b) : '.')).join(''),
    });
  }
  return rows;
}

export function total(files: { size: number | null }[]): number | null {
  let sum = 0;
  for (const f of files) {
    if (f.size === null) return null;
    sum += f.size;
  }
  return sum;
}

export function fileById(files: FileEntry[], id: string | null): FileEntry | undefined {
  return files.find((f) => f.id === id);
}

export const STRENGTHS = ['Very weak', 'Weak', 'Fair', 'Good', 'Strong'];

/** 0 to 4. Length counts most: it matters more than symbols. */
export function strength(password: string): number {
  const length = [...password].length;
  if (length < 8) return 0;
  const kinds = [/[a-z]/, /[A-Z]/, /[0-9]/, /[^A-Za-z0-9]/].filter((r) => r.test(password)).length;
  const varied = new Set(password).size;
  if (varied < 5) return 0;
  return Math.min(4, 1 + (length >= 12 ? 1 : 0) + (length >= 16 ? 1 : 0) + (kinds >= 3 ? 1 : 0));
}
