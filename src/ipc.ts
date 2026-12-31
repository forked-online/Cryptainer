import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { About, AppError, AuditEvent, Chosen, Container, FileEntry, Job, JobSpec, Kdf, Opened } from './types';

/** Everything the interface can ask the app to do. */
declare global {
  interface Window {
    /** Android only: MainActivity.kt */
    CryptainerWindow?: { handleBack(on: boolean): void; secure(on: boolean): boolean; paint(color: string): void; bars(): string };
  }
}

export interface Ipc {
  start(): Promise<About>;
  containers(): Promise<Container[]>;
  events(): Promise<AuditEvent[]>;
  estimate(bytes: number, kdf: Kdf): Promise<number>;
  unlock(id: string, password: string): Promise<Opened>;
  files(id: string): Promise<FileEntry[]>;
  lock(id: string): Promise<void>;
  read(id: string, file: string, at: number, len: number): Promise<ArrayBuffer>;
  remove(id: string): Promise<void>;
  setTags(id: string, tags: string | null): Promise<void>;
  describe(paths: string[]): Promise<Chosen>;
  pickFiles(containers: boolean): Promise<Chosen>;
  pickFolder(): Promise<string | null>;
  pickExport(name: string): Promise<string | null>;
  startJob(spec: JobSpec): Promise<Job>;
  job(): Promise<Job | null>;
  stopJob(): Promise<void>;
  dismissJob(): Promise<void>;
  touch(): Promise<void>;
  autoLock(ms: number | null): Promise<void>;
  hideFromScreenshots(on: boolean): Promise<boolean>;
  /** The page's colour, as #rgb or #rrggbb. */
  setBackground(color: string): Promise<void>;
  onJob(f: (job: Job) => void): void;
  onLocked(f: () => void): void;
  /** Android only. Resolves to a function that stops listening. */
  onBack(f: () => void): Promise<() => Promise<void>>;
  onDrop(over: (inside: boolean) => void, drop: (paths: string[]) => void): void;
}

const real: Ipc = {
  start: () => invoke('start'),
  containers: () => invoke('list_containers'),
  events: () => invoke('list_audit_events', { limit: 200 }),
  estimate: (bytes, kdf) => invoke('estimate', { bytes, kdf }),
  unlock: (id, password) => invoke('unlock_container', { id, password }),
  files: (id) => invoke('list_files', { id }),
  lock: (id) => invoke('lock_container', { id }),
  read: (id, file, at, len) => invoke('read_file', { id, file, at, len }),
  remove: (id) => invoke('delete_container', { id }),
  setTags: (id, tags) => invoke('set_tags', { id, tags }),
  describe: (paths) => invoke('describe_files', { paths }),
  pickFiles: (containers) => invoke('pick_files', { containers }),
  pickFolder: () => invoke('pick_folder'),
  pickExport: (name) => invoke('pick_export', { name }),
  startJob: (spec) => invoke('start_job', { spec }),
  job: () => invoke('job_status'),
  stopJob: () => invoke('stop_job'),
  dismissJob: () => invoke('dismiss_job'),
  touch: () => invoke('touch'),
  autoLock: (ms) => invoke('set_auto_lock', { ms }),
  // On Android the page asks its own window, so requests can't overtake each other.
  hideFromScreenshots: async (on) => {
    if (!window.CryptainerWindow) return invoke('hide_from_screenshots', { on });
    return window.CryptainerWindow.secure(on);
  },
  setBackground: async (color) => {
    if (!window.CryptainerWindow) return invoke('set_background', { color });
    window.CryptainerWindow.paint(color.length === 4 ? color.replace(/[^#]/g, '$&$&') : color);
  },
  onJob: (f) => void listen<Job>('job', (e) => f(e.payload)),
  onLocked: (f) => void listen('locked', f),
  onBack: async (f) => {
    window.addEventListener('android-back', f);
    window.CryptainerWindow?.handleBack(true);
    return async () => {
      window.removeEventListener('android-back', f);
      window.CryptainerWindow?.handleBack(false);
    };
  },
  onDrop: (over, drop) => {
    void listen('tauri://drag-enter', () => over(true));
    void listen('tauri://drag-leave', () => over(false));
    void listen<{ paths: string[] }>('tauri://drag-drop', (e) => {
      over(false);
      drop(e.payload.paths);
    });
  },
};

/** Android only: lay the page out clear of the system's bars, also when they change. */
export function keepClearOfBars() {
  const bars = () => {
    const sizes = window.CryptainerWindow?.bars().split(' ') ?? [];
    ['top', 'right', 'bottom', 'left'].forEach((side, i) => {
      if (sizes[i]) document.documentElement.style.setProperty(`--bar-${side}`, `${sizes[i]}px`);
    });
  };
  window.addEventListener('android-bars', bars);
  bars();
}

export let ipc: Ipc = real;

export function useIpc(other: Ipc) {
  ipc = other;
}

/** In a plain browser there is no app behind the page, so use sample data. */
export async function connect() {
  if (!isTauri() && (import.meta.env.DEV || import.meta.env.VITE_DEMO)) useIpc((await import('./demo')).demo());
}

export function asError(e: unknown): AppError {
  if (typeof e === 'object' && e !== null && 'message' in e) {
    return { code: 'code' in e ? String(e.code) : 'unknown', message: String(e.message) };
  }
  return { code: 'unknown', message: String(e) };
}
