import { ipc } from './ipc';

const covering = () => document.getElementById('splash');

/** The page's colour also shows around it: behind the keyboard, while resizing, under the status bar. */
export function reportBackground() {
  if (covering()) return;
  const color = getComputedStyle(document.documentElement).getPropertyValue('--bg').trim();
  ipc.setBackground(color).catch(console.error);
}

/** Fade out the splash from index.html. The app is already usable below it. */
export function endSplash() {
  const splash = covering();
  if (!splash) return;
  splash.removeAttribute('id');
  splash.style.opacity = '0';
  splash.style.pointerEvents = 'none';
  setTimeout(() => splash.remove(), 150);
  reportBackground();
}
