// Sample data for working on the interface in a browser. Never part of the app:
// `connect` only loads it outside Tauri, in development or demo builds.
import type { Ipc } from './ipc';
import type { AuditEvent, Container, FileEntry, Job, JobSpec, Picked } from './types';
import { LEVELS } from './types';

const MB = 1024 * 1024;
const wait = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));
const ago = (days: number) => new Date(Date.now() - days * 86_400_000).toISOString();
const hash = 'a3f5c8e9d2b1a3f5c8e9d2b1a3f5c8e9d2b1a3f5c8e9d2b1a3f5c8e9d2b1a3f5';

const drawing = (hue: number) =>
  `data:image/svg+xml,${encodeURIComponent(
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1200 800"><rect width="1200" height="800" fill="hsl(${hue} 60% 78%)"/><circle cx="880" cy="230" r="90" fill="hsl(${hue + 30} 90% 92%)"/><path d="M0 560 300 340 560 540 800 380 1200 600V800H0Z" fill="hsl(${hue + 60} 32% 42%)"/><path d="M0 660 420 520 900 690 1200 610V800H0Z" fill="hsl(${hue + 70} 36% 28%)"/></svg>`,
  )}`;

const CODE = `use std::io::Read;

/// Read one chunk, never more.
fn chunk(source: &mut impl Read) -> std::io::Result<Vec<u8>> {
    let mut buf = Vec::new();
    source.take(2 * 1024 * 1024).read_to_end(&mut buf)?;
    Ok(buf)
}
`;

export function demo(): Ipc {
  const files = (list: [string, number][]): FileEntry[] =>
    list.map(([name, size], i) => ({ id: `f${i}`, name, mime: '', size, token: drawing(i * 47 + 190) }));
  const contents: Record<string, FileEntry[]> = {
    trip: files([['beach.jpg', 4.2 * MB], ['harbour at dusk.jpg', 3.1 * MB], ['boat ride.mp4', 812 * MB], ['notes.md', 640], ['chunk.rs', CODE.length], ['tickets.dat', 5000]]),
    papers: files([['passport.jpg', 2 * MB], ['lease.pdf', 1.2 * MB]]),
    work: files([['plan.txt', 900]]),
  };
  const make = (id: string, name: string, tags: string | null, days: number, hint: string | null): Container => ({
    id, name, tags, hint, algo: 'AES-GCM-256', kdf_params: LEVELS[1].kdf, file_count: contents[id].length,
    total_size: Math.round(contents[id].reduce((n, f) => n + f.size, 0)), blob_sha256: hash,
    created_at: ago(days), modified_at: ago(days), format_version: 2,
  });
  let containers = [
    make('trip', 'Goa trip', 'photos, 2026', 2, 'the usual, with the year'),
    make('papers', 'Papers', 'important', 40, null),
    make('work', 'Client work', 'work, 2026', 9, null),
  ];
  const events: AuditEvent[] = [];
  const record = (action: string, name: string, details: object | null = null) =>
    events.unshift({ id: crypto.randomUUID(), ts: new Date().toISOString(), action, container_id: null, container_name: name, details: details && JSON.stringify(details) });
  containers.forEach((c) => record('create', c.name));

  let job: Job | null = null;
  let jobs = 0;
  let onJob: (job: Job) => void = () => {};
  const error = (code: string, message: string) => ({ code, message });

  async function run(spec: JobSpec, current: Job) {
    const start = Date.now();
    await wait(400);
    while (current.done < current.total) {
      await wait(200);
      if (current.state === 'stopping') {
        onJob({ ...current, state: 'stopped' });
        job = { ...current, state: 'stopped' };
        return;
      }
      current.done = Math.min(current.total, current.done + 28 * MB);
      const written = Math.min(current.done, current.total / 2);
      current.stage = current.done < current.total / 2 ? 'working' : 'checking';
      current.filesDone = Math.floor((written / (current.total / 2)) * (current.files - 0.01));
      if (spec.kind === 'create') current.fileName = spec.files[current.filesDone]?.name ?? '';
      current.elapsed = (Date.now() - start) / 1000;
      current.remaining = current.elapsed < 1.2 ? null : ((current.total - current.done) * current.elapsed) / current.done;
      job = { ...current };
      onJob(job);
    }
    const result: Job['result'] = {};
    const container = 'id' in spec ? containers.find((c) => c.id === spec.id) : undefined;
    if (spec.kind === 'create') {
      const id = crypto.randomUUID();
      contents[id] = files(spec.files.map((f) => [f.name, f.size ?? 0]));
      const made = { ...make(id, spec.name, spec.tags, 0, spec.hint), kdf_params: spec.kdf };
      containers = [made, ...containers];
      result.container = made;
    } else if (spec.kind === 'edit' && container) {
      const added = files(spec.add.map((f) => [f.name, f.size ?? 0])).map((f) => ({ ...f, id: crypto.randomUUID() }));
      contents[spec.id] = [...contents[spec.id].filter((f) => !spec.remove.includes(f.id)), ...added];
      Object.assign(container, { file_count: contents[spec.id].length, total_size: contents[spec.id].reduce((n, f) => n + f.size, 0) });
      Object.assign(result, { container: { ...container }, files: contents[spec.id], complete: true });
    } else if (spec.kind === 'copies') {
      result.folder = spec.folder;
      result.copies = spec.files.map((id) => {
        const f = contents[spec.id].find((f) => f.id === id);
        return { file_id: id, name: f?.name ?? '', written_path: `${spec.folder}/${f?.name}`, bytes: f?.size ?? 0, error: null };
      });
    } else if (spec.kind === 'export') result.path = spec.to;
    else if (spec.kind === 'check') Object.assign(result, { damaged: [], repaired: false });
    else if (spec.kind === 'import') {
      Object.assign(result, { imported: ['Old photos'], failed: [{ name: 'broken.ctnr', message: 'This file is damaged or incomplete, so it wasn’t imported.' }] });
    }
    record(spec.kind === 'copies' ? 'download' : spec.kind, current.name);
    job = { ...current, state: 'done', remaining: null, result };
    onJob(job);
  }

  const picks: Picked[] = [
    { path: '/demo/sunset.jpg', name: 'sunset.jpg', size: 5 * MB },
    { path: '/demo/dive with turtles.mp4', name: 'dive with turtles.mp4', size: 640 * MB },
    { path: '/demo/market.mp4', name: 'market.mp4', size: 410 * MB },
  ];
  return {
    start: async () => {
      const platform = new URLSearchParams(location.search).get('os') ?? (/Android/.test(navigator.userAgent) ? 'android' : 'linux');
      return { platform, version: '2.0.1 demo', mediaBase: '', problem: null, interrupted: [] };
    },
    containers: async () => containers.map((c) => ({ ...c })),
    events: async () => [...events],
    estimate: async (bytes, kdf) => {
      await wait(500);
      return (bytes * 2) / (140 * MB) + ((kdf.memory_kb ?? 0) * kdf.iterations) / 1.7e6;
    },
    unlock: async (id, password) => {
      await wait(500);
      if (password.length < 4) throw error('wrong_password', 'Wrong password.');
      const container = containers.find((c) => c.id === id);
      if (!container) throw error('not_found', 'That item no longer exists.');
      record('unlock', container.name);
      return { container, files: contents[id], complete: true };
    },
    files: async (id) => contents[id],
    lock: async (id) => void record('lock', containers.find((c) => c.id === id)?.name ?? ''),
    read: async (id, file, at, len) => {
      const f = contents[id].find((f) => f.id === file);
      const text = f?.name.endsWith('.rs') ? CODE : f?.name.endsWith('.dat') ? null : '# Goa\n\n- Ferry leaves at 7:40\n- Ask about the turtles\n';
      const data = text ? new TextEncoder().encode(text) : Uint8Array.from({ length: f?.size ?? 0 }, (_, i) => (i * 37) % 256);
      return data.slice(at, at + len).buffer;
    },
    remove: async (id) => {
      record('delete', containers.find((c) => c.id === id)?.name ?? '');
      containers = containers.filter((c) => c.id !== id);
    },
    setTags: async (id, tags) => {
      containers = containers.map((c) => (c.id === id ? { ...c, tags } : c));
    },
    describe: async () => ({ files: picks, refused: [] }),
    pickFiles: async () => ({ files: picks, refused: [] }),
    pickFolder: async () => '/home/you/Pictures',
    pickExport: async (name) => `/home/you/${name}.ctnr`,
    startJob: async (spec) => {
      const size = spec.kind === 'create' ? spec.files.reduce((n, f) => n + (f.size ?? 0), 0) : 180 * MB;
      const name = spec.kind === 'create' ? spec.name : spec.kind === 'import' ? `${spec.files.length} containers` : (containers.find((c) => c.id === spec.id)?.name ?? '');
      const count = spec.kind === 'copies' || spec.kind === 'create' || spec.kind === 'import' ? spec.files.length : 1;
      const next: Job = {
        id: ++jobs, kind: spec.kind, name, containerId: null, state: 'running', stage: 'preparing', done: 0, total: size * 2,
        filesDone: 0, files: count, fileName: '', elapsed: 0, remaining: null, result: null, error: null,
      };
      job = { ...next };
      current = next;
      void run(spec, next);
      return { ...next };
    },
    job: async () => job,
    stopJob: async () => {
      if (current) current.state = 'stopping';
    },
    dismissJob: async () => {
      job = null;
    },
    touch: async () => {},
    autoLock: async () => {},
    hideFromScreenshots: async () => false,
    setBackground: async () => {},
    onJob: (f) => {
      onJob = f;
    },
    onLocked: () => {},
    onBack: async () => async () => undefined,
    onDrop: () => {},
  };
}

let current: Job | null = null;
