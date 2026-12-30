import { create } from 'zustand';
import { reportBackground } from './splash';
import { LEVELS } from './types';

export const THEMES = { system: 'Match system', prism: 'Light', cipher: 'Dark', terminal: 'Terminal' } as const;
export type Theme = keyof typeof THEMES;

export const AUTO_LOCK: [number | null, string][] = [
  [60_000, '1 minute'],
  [300_000, '5 minutes'],
  [900_000, '15 minutes'],
  [null, 'Never'],
];

export interface Settings {
  theme: Theme;
  defaultPreset: number;
  autoLockTimeout: number | null;
  hideFromScreenshots: boolean;
}

// The names version 1 used, so choices carry over.
const THEME_KEY = 'cryptainer.theme';
const SETTINGS_KEY = 'cryptainer_settings';

const DEFAULTS: Settings = { theme: 'system', defaultPreset: 1, autoLockTimeout: 300_000, hideFromScreenshots: true };

/** Keep each saved value only if it is one we still offer. */
export function parse(theme: string | null, saved: string | null): Settings {
  const out = { ...DEFAULTS };
  if (theme !== null && theme in THEMES) out.theme = theme as Theme;
  let data: unknown = null;
  try {
    data = JSON.parse(saved ?? 'null');
  } catch {
    // Unreadable settings are the same as none.
    return out;
  }
  if (typeof data !== 'object' || data === null) return out;
  const { defaultPreset, autoLockTimeout, hideFromScreenshots } = data as Record<string, unknown>;
  if (typeof defaultPreset === 'number' && LEVELS[defaultPreset]) out.defaultPreset = defaultPreset;
  const lock = AUTO_LOCK.find(([ms]) => ms === autoLockTimeout);
  if (lock) out.autoLockTimeout = lock[0];
  if (typeof hideFromScreenshots === 'boolean') out.hideFromScreenshots = hideFromScreenshots;
  return out;
}

const dark = window.matchMedia('(prefers-color-scheme: dark)');

function apply(theme: Theme) {
  const shown = theme === 'system' ? (dark.matches ? 'cipher' : 'prism') : theme;
  document.documentElement.dataset.theme = shown;
  document.documentElement.style.colorScheme = shown === 'prism' ? 'light' : 'dark';
  reportBackground();
}

export const useSettings = create<Settings & { set: (change: Partial<Settings>) => void }>((set, get) => ({
  ...parse(localStorage.getItem(THEME_KEY), localStorage.getItem(SETTINGS_KEY)),
  set: (change) => {
    set(change);
    const { theme, defaultPreset, autoLockTimeout, hideFromScreenshots } = get();
    localStorage.setItem(THEME_KEY, theme);
    localStorage.setItem(SETTINGS_KEY, JSON.stringify({ defaultPreset, autoLockTimeout, hideFromScreenshots }));
    apply(theme);
  },
}));

export function applyTheme() {
  apply(useSettings.getState().theme);
  dark.addEventListener('change', () => apply(useSettings.getState().theme));
}
