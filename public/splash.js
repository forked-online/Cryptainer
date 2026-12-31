// @ts-check
// The story in the splash: the whale takes the crate, and the crate locks. A plain script beside
// the page, because it must start before the app has loaded. SMIL would wait for the load event.
(() => {
  const splash = document.getElementById('splash');
  if (!splash) return;
  // Android's own splash showed the whale already, at this size. A desktop window has room for more.
  const box = splash.querySelector('div');
  if (box && !navigator.userAgent.includes('Android')) box.style.width = '260px';

  // Older JavaScript only in this file: web views that can’t read newer need the message most.
  // Without this, a web view too old for the app would show the whale forever.
  const failed = () => {
    const root = document.getElementById('root');
    if (!splash.id || (root && root.hasChildNodes())) return;
    removeEventListener('error', failed, true);
    removeEventListener('unhandledrejection', failed);
    splash.removeAttribute('aria-hidden');
    splash.setAttribute('role', 'alert');
    splash.style.cssText += 'padding: 32px; color: #eef2f4; font: 17px/1.5 system-ui, sans-serif; text-align: center';
    splash.textContent = 'Cryptainer couldn’t start. On Android, updating “Android System WebView” may help. Your containers are untouched.';
    const retry = document.createElement('button');
    retry.textContent = 'Try again';
    retry.style.cssText = 'margin-top: 16px; padding: 12px 24px; border: 1px solid; border-radius: 99px; color: inherit; font: inherit';
    retry.addEventListener('click', () => location.reload());
    splash.append(retry);
    removeEventListener('click', skip, true);
    removeEventListener('keydown', skip, true);
    retry.focus();
  };
  // Capturing, because a script that can't be fetched reports it only to itself.
  addEventListener('error', failed, true);
  addEventListener('unhandledrejection', failed);

  /** @type {Animation[]} */
  const running = [];

  /**
   * @param {string} part
   * @param {number} from
   * @param {number} to
   * @param {Keyframe[]} keyframes offsets in milliseconds from the start
   */
  const move = (part, from, to, keyframes) => {
    for (const target of splash.querySelectorAll(`[data-p="${part}"]`)) play(target, from, to, keyframes);
  };
  /** @type {(target: Element, from: number, to: number, keyframes: Keyframe[]) => void} */
  const play = (target, from, to, keyframes) => {
    const timed = keyframes.map((k) => ({ ...k, offset: (Number(k.offset) - from) / (to - from) }));
    running.push(target.animate(timed, { delay: from, duration: to - from, fill: 'both' }));
  };

  const fall = 'cubic-bezier(.45, 0, .85, .6)';
  const out = 'cubic-bezier(.2, .7, .3, 1)';
  const sway = 'ease-in-out';

  // It rises to meet the crate, sinks under the weight, and floats back up. The lock gives a last nudge.
  move('whale', 0, 1300, [
    { offset: 0, transform: 'translateY(-8.3%)', easing: sway },
    { offset: 420, transform: 'translateY(-10%)', easing: out },
    { offset: 580, transform: 'translateY(4%)', easing: sway },
    { offset: 780, transform: 'translateY(-1.4%)', easing: sway },
    { offset: 960, transform: 'none' },
    { offset: 1050, transform: 'none', easing: out },
    { offset: 1120, transform: 'translateY(1.2%)', easing: sway },
    { offset: 1300, transform: 'none' },
  ]);
  for (const part of ['crate', 'chains']) {
    move(part, 40, 430, [
      { offset: 40, transform: 'translate(9%, -62%) rotate(9deg)', easing: fall },
      { offset: 430, transform: 'none' },
    ]);
    move(part, 40, 160, [{ offset: 40, opacity: 0 }, { offset: 160, opacity: 1 }]);
  }
  move('shade', 405, 450, [{ offset: 405, opacity: 0 }, { offset: 450, opacity: 1 }]);

  splash.querySelectorAll('[data-p="chain"]').forEach((chain, i) => {
    const late = i * 50;
    play(chain, 40, 760 + late, [
      { offset: 40, transform: 'rotate(-10deg)', easing: sway },
      { offset: 430, transform: 'rotate(-24deg)', easing: sway },
      { offset: 540 + late, transform: 'rotate(-34deg) scaleY(.92)', easing: 'ease-in' },
      { offset: 640 + late, transform: 'rotate(5deg) scaleY(1.05)', easing: out },
      { offset: 760 + late, transform: 'none' },
    ]);
  });
  move('anchors', 630, 720, [{ offset: 630, opacity: 0 }, { offset: 720, opacity: 1 }]);

  move('wheel', 0, 1040, [
    { offset: 0, transform: 'rotate(-270deg)' },
    { offset: 600, transform: 'rotate(-270deg)', easing: 'cubic-bezier(.5, 0, .25, 1)' },
    { offset: 970, transform: 'rotate(6deg)', easing: sway },
    { offset: 1040, transform: 'none' },
  ]);
  move('shackle', 0, 1050, [
    { offset: 0, transform: 'translateY(-5px) rotate(24deg)' },
    { offset: 960, transform: 'translateY(-5px) rotate(24deg)', easing: 'ease-in' },
    { offset: 1050, transform: 'none' },
  ]);
  move('lit', 1050, 1110, [{ offset: 1050, opacity: 0 }, { offset: 1110, opacity: 1 }]);

  // Encrypted: light runs out from the chains to the nose and the tail, plate by plate.
  for (const plate of splash.querySelectorAll('[data-at]')) {
    const at = 1050 + 2.4 * Number(plate.getAttribute('data-at'));
    play(plate, at, at + 240, [
      { offset: at, opacity: 0, easing: 'ease-out' },
      { offset: at + 70, opacity: 1, easing: 'ease-in' },
      { offset: at + 240, opacity: 0 },
    ]);
  }

  // The finished picture rests for a moment. src/splash.ts waits for this.
  splash.dataset.ends = String(performance.now() + 1620);

  const finish = () => {
    splash.dataset.ends = '0';
    for (const animation of running) animation.finish();
  };
  /** @param {Event} event */
  const skip = (event) => {
    removeEventListener('click', skip, true);
    removeEventListener('keydown', skip, true);
    if (!splash.id) return;
    finish();
    // A dialog, such as a job still running, is above the splash and can be used already.
    if (document.querySelector('dialog[open]')) return;
    if (!(event instanceof KeyboardEvent) || event.ctrlKey || event.altKey || event.metaKey) return;
    event.preventDefault();
    event.stopPropagation();
  };
  addEventListener('click', skip, true);
  addEventListener('keydown', skip, true);
  if (matchMedia('(prefers-reduced-motion: reduce)').matches) finish();
})();
