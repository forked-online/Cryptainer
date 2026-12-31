import { ipc } from './ipc';

const covering = () => document.getElementById('splash');

/** The page's colour also shows around it: behind the keyboard, while resizing, under the status bar. */
export function reportBackground() {
  if (covering()) return;
  const color = getComputedStyle(document.documentElement).getPropertyValue('--bg').trim();
  ipc.setBackground(color).catch(console.error);
}

const recheck = () => endSplash();
// A click or key press skips the animation. Showing the window again makes up for a late timer.
const events = ['click', 'keydown', 'visibilitychange'];

/**
 * Fade out the splash from index.html once its animation is over, or `now`. The app is already
 * usable below it. public/splash.js says when that is, and moves it up when the user skips.
 */
export function endSplash(now = false) {
  const splash = covering();
  if (!splash) return;
  const left = Number(splash.dataset.ends ?? 0) - performance.now();
  if (left > 0 && !now) {
    setTimeout(recheck, left);
    events.forEach((e) => window.addEventListener(e, recheck, true));
    return;
  }
  events.forEach((e) => window.removeEventListener(e, recheck, true));
  splash.removeAttribute('id');
  splash.style.opacity = '0';
  splash.style.pointerEvents = 'none';
  setTimeout(() => splash.remove(), 150);
  reportBackground();
}
