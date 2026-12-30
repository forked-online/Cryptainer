import { act, render, screen } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import App from '../App';
import { demo } from '../demo';
import { useIpc, type Ipc } from '../ipc';
import { useSettings } from '../settings';
import { useApp } from '../store';

const page = new DOMParser().parseFromString(readFileSync('index.html', 'utf8'), 'text/html');
const blank = useApp.getState();
let ipc: Ipc;
let splash: HTMLElement;
let painted: string[];

beforeEach(() => {
  vi.useFakeTimers();
  painted = [];
  useApp.setState(blank, true);
  ipc = { ...demo(), setBackground: async (color) => void painted.push(color) };
  useIpc(ipc);
  document.documentElement.style.setProperty('--bg', '#faf8ff');
  const found = page.getElementById('splash');
  if (!found) throw new Error('index.html has no splash');
  splash = document.importNode(found, true);
  document.body.prepend(splash);
});
afterEach(() => {
  vi.useRealTimers();
  splash.remove();
});

/** Let promises finish while the clock stands still, so any added wait shows up. */
const settle = () => act(async () => void (await vi.advanceTimersByTimeAsync(0)));

it('covers loading, then goes the moment the containers are there', async () => {
  let loaded = () => {};
  const { containers } = ipc;
  ipc.containers = async () => {
    await new Promise<void>((r) => (loaded = r));
    return containers();
  };
  render(<App />);
  await settle();
  expect(splash).toBeVisible();
  expect(splash.style.opacity).toBe('');
  expect(painted).toEqual([]);

  loaded();
  await settle();
  expect(screen.getAllByText('Goa trip')[0]).toBeVisible();
  expect(splash.style.opacity).toBe('0'); // no time has passed
  expect(splash.style.pointerEvents).toBe('none');
  expect(painted).toEqual(['#faf8ff']);
  vi.advanceTimersByTime(150);
  expect(splash).not.toBeInTheDocument();
});

it.each<[string, (ipc: Ipc) => void]>([
  ['the vault can’t be opened', (ipc) => {
    const { start } = ipc;
    ipc.start = async () => ({ ...(await start()), problem: 'The disk is broken.' });
  }],
  ['the app doesn’t answer', (ipc) => (ipc.start = () => Promise.reject(new Error('The disk is broken.')))],
  ['the containers can’t be read', (ipc) => (ipc.containers = () => Promise.reject({ code: 'io', message: 'The disk is broken.' }))],
])('gives way to the problem when %s', async (_, breakIt) => {
  breakIt(ipc);
  render(<App />);
  await settle();
  expect(screen.getByText('The disk is broken.')).toBeVisible();
  expect(splash.style.opacity).toBe('0');
  vi.advanceTimersByTime(150);
  expect(splash).not.toBeInTheDocument();
});

it('reports a new background when the theme changes later', async () => {
  render(<App />);
  await settle();
  document.documentElement.style.setProperty('--bg', '#121318');
  useSettings.getState().set({ theme: 'cipher' });
  expect(painted).toEqual(['#faf8ff', '#121318']);
});

it('is silent for screen readers, holds no focus and needs no script or style element', () => {
  expect(splash).toHaveAttribute('aria-hidden', 'true');
  expect(splash.querySelector('a, button, input, [tabindex]')).toBeNull();
  // Tauri adds a nonce for a style element, and a nonce switches off 'unsafe-inline'.
  expect(page.querySelector('style, script:not([src])')).toBeNull();
});

it('draws the mark where Android’s own splash does', () => {
  const mark = readFileSync('src/assets/mark.webp');
  const icon = readFileSync('src-tauri/gen/android/app/src/main/res/drawable-nodpi/ic_mark.png');
  // The same picture at the same size; the icon only adds a clear margin around it.
  const width = mark.readUIntLE(24, 3) + 1;
  const canvas = icon.readUInt32BE(16);
  const dp = 288 / canvas; // Android draws the icon 288 dp wide in the middle of the screen
  const style = page.querySelector('#splash > div')?.getAttribute('style') ?? '';
  const [drawn] = [...style.matchAll(/-?[\d.]+(?=px)/g)].map(Number);
  expect(drawn).toBeCloseTo(width * dp, 0);
});
