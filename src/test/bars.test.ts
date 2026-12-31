import { afterEach, expect, it } from 'vitest';
import css from '../app.css?raw';
import { keepClearOfBars } from '../ipc';

const style = document.documentElement.style;
const sizes = () => ['top', 'right', 'bottom', 'left'].map((side) => style.getPropertyValue(`--bar-${side}`));

afterEach(() => {
  delete window.CryptainerWindow;
  style.cssText = '';
});

it('takes the size of Android’s bars from the window, and follows it', () => {
  let bars = '52 0 24 0';
  window.CryptainerWindow = { handleBack() {}, secure: () => true, paint() {}, bars: () => bars };
  keepClearOfBars();
  expect(sizes()).toEqual(['52px', '0px', '24px', '0px']);
  bars = '0 48 0 0'; // on its side, with three buttons
  window.dispatchEvent(new Event('android-bars'));
  expect(sizes()).toEqual(['0px', '48px', '0px', '0px']);
});

it('leaves other systems alone', () => {
  keepClearOfBars();
  expect(sizes()).toEqual(['', '', '', '']);
});

// Web views before 136 say 0 here, though the bar is there.
it('never trusts the web view alone for the size of a bar', () => {
  const alone = css.split('\n').filter((line) => line.includes('safe-area-inset') && !line.includes('--bar-'));
  expect(alone).toEqual([]);
});
