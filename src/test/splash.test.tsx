import { act, fireEvent, render, screen } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { inflateSync } from 'node:zlib';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import App from '../App';
import { demo } from '../demo';
import { useIpc, type Ipc } from '../ipc';
import { useSettings } from '../settings';
import { useApp } from '../store';

const whale = readFileSync('src/assets/splash.html', 'utf8');
const script = readFileSync('public/splash.js', 'utf8');
const page = new DOMParser().parseFromString(readFileSync('index.html', 'utf8').replace('<!-- whale -->', () => whale), 'text/html');
const res = 'src-tauri/gen/android/app/src/main/res';
const LONGEST = 2750; // with the fade, 2.9 s
const blank = useApp.getState();
let ipc: Ipc;
let splash: HTMLElement;
let painted: string[];
let animations: { target: Element; keyframes: Keyframe[]; start: number; end: number; finish: () => void }[];
const { matchMedia } = window;

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'setInterval', 'clearInterval', 'Date', 'performance'] });
  painted = [];
  animations = [];
  Element.prototype.animate = function (keyframes, options) {
    const { delay = 0, duration } = options as KeyframeAnimationOptions;
    const animation = { target: this, keyframes: keyframes as Keyframe[], start: delay, end: delay + Number(duration), finish: vi.fn() };
    animations.push(animation);
    return animation as unknown as Animation;
  };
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
  fireEvent.click(document.body); // lets the script drop its listeners
  vi.useRealTimers();
  window.matchMedia = matchMedia;
  splash.remove();
});

/** Let promises finish while the clock stands still, so any added wait shows up. */
const settle = () => act(async () => void (await vi.advanceTimersByTimeAsync(0)));
/** What the page does as it loads, before the app is there. */
const play = () => (0, eval)(script);
const reduceMotion = () => {
  window.matchMedia = (query) => ({ ...matchMedia(query), matches: query.includes('reduced-motion') });
};

it('covers loading, then goes the moment the containers are there if the animation is over', async () => {
  play();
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
  vi.advanceTimersByTime(LONGEST);
  expect(splash.style.opacity).toBe('');

  loaded();
  await settle();
  expect(screen.getAllByText('Goa trip')[0]).toBeVisible();
  expect(splash.style.opacity).toBe('0'); // no time has passed
  expect(splash.style.pointerEvents).toBe('none');
  expect(painted).toEqual(['#faf8ff']);
  vi.advanceTimersByTime(150);
  expect(splash).not.toBeInTheDocument();
});

it('lets the animation finish, over an app that is ready', async () => {
  play();
  render(<App />);
  await settle();
  expect(screen.getAllByText('Goa trip')[0]).toBeVisible();
  vi.advanceTimersByTime(2600);
  expect(splash.style.opacity).toBe('');
  expect(painted).toEqual([]); // it recolours the phone's bars
  vi.advanceTimersByTime(LONGEST - 2600);
  expect(splash.style.opacity).toBe('0');
  expect(painted).toEqual(['#faf8ff']);
  vi.advanceTimersByTime(150);
  expect(splash).not.toBeInTheDocument();
});

it.each<[string, () => void]>([
  ['a tap', () => fireEvent.click(splash)],
  ['a key', () => fireEvent.keyDown(document.body, { key: 'Enter' })],
])('goes at once on %s', async (_, skip) => {
  play();
  render(<App />);
  await settle();
  skip();
  expect(splash.style.opacity).toBe('0');
  expect(painted).toEqual(['#faf8ff']);
  vi.advanceTimersByTime(LONGEST);
  expect(painted).toHaveLength(1);
});

it('remembers a tap from before the app was there', async () => {
  play();
  fireEvent.click(splash);
  expect(animations.every((a) => vi.mocked(a.finish).mock.calls.length === 1)).toBe(true);
  render(<App />);
  await settle();
  expect(splash.style.opacity).toBe('0');
});

it('keeps the skipping key from the app, but not later ones', async () => {
  play();
  render(<App />);
  await settle();
  const heard = vi.fn();
  document.body.addEventListener('keydown', heard);
  expect(fireEvent.keyDown(document.body, { key: 'Enter' })).toBe(false);
  expect(heard).not.toHaveBeenCalled();
  expect(fireEvent.keyDown(document.body, { key: 'Enter' })).toBe(true);
  expect(heard).toHaveBeenCalledOnce();
  document.body.removeEventListener('keydown', heard);
});

it('leaves the skipping key to a dialog that is already open', async () => {
  play();
  const dialog = document.createElement('dialog');
  dialog.innerHTML = '<button>Stop</button>';
  document.body.append(dialog);
  dialog.showModal();
  expect(fireEvent.keyDown(dialog.querySelector('button') ?? dialog, { key: 'Enter' })).toBe(true);
  expect(splash.dataset.ends).toBe('0');
  dialog.remove();
});

it('says so when the app itself can’t load, instead of staying up forever', () => {
  const root = document.createElement('div');
  root.id = 'root';
  document.body.append(root);
  play();
  window.dispatchEvent(new ErrorEvent('error', { message: 'Unexpected token' }));
  expect(splash).toHaveTextContent('couldn’t start');
  expect(splash).toHaveAttribute('role', 'alert');
  expect(splash).not.toHaveAttribute('aria-hidden');
  root.remove();
});

it('offers a retry that the keyboard reaches, also right after a skip key', () => {
  play();
  window.dispatchEvent(new ErrorEvent('error', { message: 'Unexpected token' }));
  const retry = splash.querySelector('button');
  expect(retry).toHaveTextContent('Try again');
  expect(retry).toHaveFocus();
  expect(fireEvent.keyDown(retry ?? splash, { key: 'Enter' })).toBe(true);
});

it('is written for web views too old for the app, or its message would fail as well', () => {
  expect(script).not.toMatch(/\?\.[a-z([]|\?\?|\|\|=|&&=/i);
});

// Tauri's notification plugin asks for a permission the page doesn't have, at every start on a computer.
it('isn’t alarmed by a refused request that isn’t the app’s own', () => {
  play();
  window.dispatchEvent(new Event('unhandledrejection'));
  expect(splash).not.toHaveTextContent('couldn’t start');
});

it('leaves errors to the app once it is on screen', () => {
  const root = document.createElement('div');
  root.id = 'root';
  root.innerHTML = '<main></main>';
  document.body.append(root);
  play();
  window.dispatchEvent(new ErrorEvent('error', { message: 'later' }));
  expect(splash).not.toHaveTextContent('couldn’t start');
  root.remove();
});

it('shows the finished picture and doesn’t wait with reduced motion', async () => {
  reduceMotion();
  play();
  expect(animations.length).toBeGreaterThan(0);
  expect(animations.every((a) => vi.mocked(a.finish).mock.calls.length === 1)).toBe(true);
  render(<App />);
  await settle();
  expect(splash.style.opacity).toBe('0');
});

it('goes when the window shows again, though its timers stood still', async () => {
  play();
  render(<App />);
  await settle();
  const timers = vi.spyOn(performance, 'now').mockReturnValue(performance.now() + 60_000);
  document.dispatchEvent(new Event('visibilitychange'));
  expect(splash.style.opacity).toBe('0');
  timers.mockRestore();
});

it('doesn’t wait for an animation that never started', async () => {
  render(<App />);
  await settle();
  expect(splash.style.opacity).toBe('0');
});

it('animates only transform and opacity, and is over in time', () => {
  play();
  for (const { target, keyframes, end } of animations) {
    expect(splash).toContainElement(target as SVGElement);
    expect(end).toBeLessThanOrEqual(LONGEST);
    for (const { easing: _, offset: __, ...changed } of keyframes) {
      expect(['transform', 'opacity']).toEqual(expect.arrayContaining(Object.keys(changed)));
    }
  }
  expect(Number(splash.dataset.ends) - performance.now()).toBeLessThanOrEqual(LONGEST);
  expect(whale.length).toBeLessThan(40_000);
  expect(whale).not.toMatch(/<(filter|style|script|image)\b/);
});

it('swims from a standstill, then meets the crate, and comes to rest as the icon', () => {
  play();
  const of = (part: string) => {
    const found = animations.filter((a) => a.target.getAttribute('data-p') === part);
    expect(found, part).not.toHaveLength(0);
    return found;
  };
  const neutral = (transform: unknown) => String(transform).replace(/-?[\d.]+/g, (n) => String(Number(n)));
  for (const part of ['tail', 'tail2', 'tail3', 'flukes', 'fin', 'farfin']) {
    const [{ start, keyframes }] = of(part);
    expect(start).toBe(0);
    expect(neutral(keyframes[0].transform)).toBe('rotate(0deg)');
    expect(new Set(keyframes.map((k) => k.transform)).size).toBeGreaterThan(10);
    expect(keyframes[keyframes.length - 1].transform).toBe('none');
  }
  const [{ keyframes }] = of('whale');
  expect(neutral(keyframes[0].transform)).toBe('translate(0%, -8.3%) rotate(0deg)');
  expect(keyframes[keyframes.length - 1].transform).toBe('none');
  expect(Math.min(...of('crate').map((a) => a.start))).toBeGreaterThanOrEqual(700);
});

it.each<[string, (ipc: Ipc) => void]>([
  ['the vault can’t be opened', (ipc) => {
    const { start } = ipc;
    ipc.start = async () => ({ ...(await start()), problem: 'The disk is broken.' });
  }],
  ['the app doesn’t answer', (ipc) => (ipc.start = () => Promise.reject(new Error('The disk is broken.')))],
  ['the containers can’t be read', (ipc) => (ipc.containers = () => Promise.reject({ code: 'io', message: 'The disk is broken.' }))],
])('gives way to the problem when %s', async (_, breakIt) => {
  play();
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

it.each([
  ['Mozilla/5.0 (Linux; Android 12; wv) Chrome/100.0', '161.7px'],
  ['Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15', '260px'],
])('is larger only where no system splash came before: %s', (agent, width) => {
  const spy = vi.spyOn(navigator, 'userAgent', 'get').mockReturnValue(agent);
  play();
  spy.mockRestore();
  expect(splash.querySelector('div')?.style.width).toBe(width);
});

/** The edges of what a PNG with 8-bit RGBA shows, in pixels. */
function edges(png: Buffer) {
  const width = png.readUInt32BE(16);
  expect([...png.subarray(24, 29)]).toEqual([8, 6, 0, 0, 0]);
  const data: Buffer[] = [];
  for (let at = 8; at < png.length; at += png.readUInt32BE(at) + 12) {
    if (png.toString('latin1', at + 4, at + 8) === 'IDAT') data.push(png.subarray(at + 8, at + 8 + png.readUInt32BE(at)));
  }
  const raw = inflateSync(Buffer.concat(data));
  const row = width * 4;
  let above = new Uint8Array(row);
  const box = { left: width, top: width, right: 0, bottom: 0 };
  for (let y = 0; y * (row + 1) < raw.length; y++) {
    const start = y * (row + 1);
    const line = new Uint8Array(raw.subarray(start + 1, start + 1 + row));
    for (let i = 0; i < row; i++) {
      const [a, b, c] = [i < 4 ? 0 : line[i - 4], above[i], i < 4 ? 0 : above[i - 4]];
      const [pa, pb, pc] = [Math.abs(b - c), Math.abs(a - c), Math.abs(a + b - 2 * c)];
      const paeth = pa <= pb && pa <= pc ? a : pb <= pc ? b : c;
      line[i] += [0, a, b, (a + b) >> 1, paeth][raw[start]];
      if (i % 4 === 3 && line[i] > 127) {
        const x = (i - 3) / 4;
        box.left = Math.min(box.left, x);
        box.right = Math.max(box.right, x + 1);
        box.top = Math.min(box.top, y);
        box.bottom = Math.max(box.bottom, y + 1);
      }
    }
    above = line;
  }
  return { width, box };
}

it('starts as the still in Android’s own splash, in the same place', () => {
  const { width: canvas, box } = edges(readFileSync(`${res}/drawable-nodpi/ic_splash.png`));
  const dp = 288 / canvas; // Android draws the icon 288 dp wide in the middle of the screen
  const [width, right, down] = [...(page.querySelector('#splash > div')?.getAttribute('style') ?? '').matchAll(/-?[\d.]+(?=px)/g)].map(Number);
  const lifted = Number(/data-p="whale"[^>]*translateY\((-[\d.]+)%\)/.exec(whale)?.[1]) / 100;
  const scale = width / 416;
  const height = 360 * scale;
  const x = (at: number) => 144 - width / 2 + right + at * scale;
  const y = (at: number) => 144 - height / 2 + down + lifted * height + at * scale;
  // The nose, the tail and the tips of the fins, on the drawing's own coordinates.
  expect(Math.abs(box.left * dp - x(3))).toBeLessThan(1);
  expect(Math.abs(box.right * dp - x(412.4))).toBeLessThan(1);
  expect(Math.abs(box.top * dp - y(89))).toBeLessThan(1);
  expect(Math.abs(box.bottom * dp - y(355))).toBeLessThan(1);
  for (const later of ['crate', 'chains', 'anchors', 'shade']) {
    expect(splash.querySelector<SVGElement>(`[data-p="${later}"]`)?.style.opacity).toBe('0');
  }
  for (const file of ['values/themes.xml', 'drawable/splash.xml']) {
    expect(readFileSync(`${res}/${file}`, 'utf8')).toContain('@drawable/ic_splash');
  }
});
