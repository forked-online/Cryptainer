import { create } from 'zustand';
import { asError, ipc } from './ipc';
import { useSettings } from './settings';
import type { About, AppError, Container, Job, JobSpec, Opened, Picked } from './types';

export type Page = 'home' | 'activity' | 'settings';

export type Dialog =
  | { type: 'create'; files: Picked[] }
  | { type: 'edit'; id: string; add: Picked[] }
  | { type: 'copies'; id: string; files: string[] }
  | { type: 'delete'; id: string }
  | { type: 'tags'; id: string }
  | { type: 'job' };

interface State {
  about: About | null;
  containers: Container[] | null;
  open: Record<string, Opened>;
  page: Page;
  /** The container being looked at. */
  current: string | null;
  /** The file being previewed. */
  file: string | null;
  dialog: Dialog | null;
  job: Job | null;
  notice: { text: string; bad: boolean } | null;

  begin(): Promise<void>;
  refresh(): Promise<void>;
  go(page: Page): void;
  select(id: string | null): void;
  view(file: string | null): void;
  show(dialog: Dialog | null): void;
  say(text: string, bad?: boolean): void;
  fail(e: unknown): void;
  clearNotice(): void;
  unlock(id: string, password: string): Promise<AppError | null>;
  lock(id: string): Promise<void>;
  remove(id: string): Promise<void>;
  startJob(spec: JobSpec): Promise<AppError | null>;
  onJob(job: Job): void;
  closeJob(): Promise<void>;
  /** Ask again: file names in a job are hidden while its container is locked. */
  syncJob(): Promise<void>;
  /** Step out of whatever is on top. False if there is nothing left to leave. */
  back(): boolean;
}

export type ActiveJob = Job & { state: 'running' | 'stopping' };
export const active = (job: Job | null): job is ActiveJob => job?.state === 'running' || job?.state === 'stopping';

const interrupted = (kind: string, name: string, platform: string) => {
  const partial =
    platform === 'android'
      ? 'The last file it was saving may be incomplete. Delete it, and don’t rely on it.'
      : 'An unfinished file ending in “.part” may be left where you were saving. You can delete it.';
  const [what, then] = {
    create: [`Locking “${name}”`, 'Your original files are unchanged.'],
    edit: [`Saving changes to “${name}”`, 'The container is as it was before.'],
    import: [`Importing ${name}`, 'The file you were importing is unchanged.'],
    export: [`Exporting “${name}”`, partial],
  }[kind] ?? [`Saving copies from “${name}”`, partial];
  return `${what} was interrupted. ${then} Start it again when you’re ready.`;
};

/** Goes up each time everything locks, so an unlock that ends later knows it lost. */
let locks = 0;

export const useApp = create<State>((set, get) => ({
  about: null,
  containers: null,
  open: {},
  page: 'home',
  current: null,
  file: null,
  dialog: null,
  job: null,
  notice: null,

  begin: async () => {
    const about = await ipc.start();
    set({ about });
    document.documentElement.dataset.platform = about.platform;
    if (about.problem) return;
    ipc.onJob((job) => get().onJob(job));
    ipc.onLocked(() => {
      locks++;
      set({ open: {}, file: null });
      void get().syncJob();
    });
    const { autoLockTimeout, hideFromScreenshots } = useSettings.getState();
    await Promise.all([ipc.autoLock(autoLockTimeout), ipc.hideFromScreenshots(hideFromScreenshots), get().refresh()]);
    const last = about.interrupted[0];
    if (last) {
      get().say(interrupted(last.kind, last.name, about.platform), true);
    }
    // The window can be reopened while a job runs.
    const job = await ipc.job();
    if (job) set({ job, dialog: { type: 'job' } });
  },

  refresh: async () => {
    set({ containers: await ipc.containers() });
  },

  go: (page) => set({ page, current: null, file: null, notice: null }),
  select: (current) => set({ page: 'home', current, file: null, notice: null }),
  view: (file) => set({ file }),
  show: (dialog) => set({ dialog, notice: null }),
  say: (text, bad = false) => set({ notice: { text, bad } }),
  fail: (e) => set({ notice: { text: asError(e).message, bad: true } }),
  clearNotice: () => set({ notice: null }),

  syncJob: async () => {
    const { job } = get();
    if (!job) return;
    try {
      const now = await ipc.job();
      if (now && get().job?.id === now.id) set({ job: now });
    } catch (e) {
      get().fail(e);
    }
  },

  unlock: async (id, password) => {
    const before = locks;
    try {
      const opened = await ipc.unlock(id, password);
      if (get().current !== id || locks !== before) {
        // They went elsewhere, or everything locked meanwhile. Don't leave it open unseen.
        await ipc.lock(id);
        return null;
      }
      set((s) => ({ open: { ...s.open, [id]: opened } }));
      if (!opened.complete) get().say('Part of this container’s encrypted file is missing. Save copies of what still opens.', true);
      await Promise.all([get().refresh(), get().syncJob()]);
      return null;
    } catch (e) {
      return asError(e);
    }
  },

  lock: async (id) => {
    set((s) => {
      const { [id]: _, ...open } = s.open;
      return { open, file: null };
    });
    await ipc.lock(id).catch(get().fail);
  },

  remove: async (id) => {
    try {
      await ipc.remove(id);
      get().say('Container deleted.');
    } catch (e) {
      get().fail(e);
    }
    set((s) => {
      const { [id]: _, ...open } = s.open;
      return { open, dialog: null, current: null, file: null };
    });
    await get().refresh().catch(get().fail);
  },

  startJob: async (spec) => {
    try {
      const job = await ipc.startJob(spec);
      // A very short job can finish before this answer arrives.
      set((s) => ({ job: s.job?.id === job.id ? s.job : job, dialog: { type: 'job' }, notice: null }));
      return null;
    } catch (e) {
      return asError(e);
    }
  },

  onJob: (job) => {
    const before = get().job;
    if (before && (job.id < before.id || (job.id === before.id && !active(before)))) return;
    set({ job });
    if (active(job)) return;
    get().refresh().catch(get().fail);
    const { container, files, complete } = job.result ?? {};
    if (job.state === 'done' && job.kind === 'edit' && container && files) {
      // An empty list means it locked itself while saving.
      set((s) => {
        if (!s.open[container.id] || files.length === 0) return s;
        const file = files.some((f) => f.id === s.file) ? s.file : null;
        return { file, open: { ...s.open, [container.id]: { container, files, complete: complete ?? true } } };
      });
    }
  },

  closeJob: async () => {
    const { job } = get();
    set({ dialog: null });
    if (active(job)) return;
    set({ job: null });
    await ipc.dismissJob().catch(get().fail);
  },

  back: () => {
    const { dialog, file, current, page } = get();
    if (dialog?.type === 'job') void get().closeJob();
    else if (dialog) set({ dialog: null });
    else if (file) set({ file: null });
    else if (current) set({ current: null });
    else if (page !== 'home') set({ page: 'home' });
    else return false;
    return true;
  },
}));
