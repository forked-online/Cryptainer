// @ts-check
// The story in the splash: the whale swims, takes the crate, and the crate locks. A plain script beside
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
  // Capturing, because a script that can't be fetched reports it only to itself. Not failed promises:
  // Tauri's plugins have some of their own at every start. src/main.tsx turns the app's into errors.
  addEventListener('error', failed, true);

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

  const fall = 'cubic-bezier(.4, 0, .8, .6)';
  const out = 'cubic-bezier(.2, .7, .3, 1)';
  const sway = 'ease-in-out';
  const LANDS = 1330;
  const LOCKS = 2030;

  /** @type {(t: number, from: number, to: number) => number} */
  const ramp = (t, from, to) => {
    const x = Math.min(1, Math.max(0, (t - from) / (to - from)));
    return x * x * (3 - 2 * x);
  };
  /**
   * Through [time, value] points, resting at each. A third entry makes that step start at full speed.
   * @param {number} t
   * @param {[number, number, 1?][]} points
   */
  const through = (t, points) => {
    let value = points[0][1];
    for (let i = 1; i < points.length; i++) {
      const [from, before] = points[i - 1];
      const [to, after, hit] = points[i];
      if (t >= from) value = before + (after - before) * (hit ? Math.sin((ramp(t, from, to) * 0.4 + Math.min(1, (t - from) / (to - from)) * 0.6) * Math.PI / 2) : ramp(t, from, to));
    }
    return value;
  };
  /** @type {(part: string, until: number, pose: (t: number) => string) => void} */
  const swim = (part, until, pose) => {
    const keyframes = [];
    for (let t = 0; t < until; t += 30) keyframes.push({ offset: t, transform: pose(t) });
    move(part, 0, until, [...keyframes, { offset: until, transform: 'none' }]);
  };
  /** @type {(degrees: number) => string} */
  const rotate = (degrees) => `rotate(${degrees.toFixed(2)}deg)`;

  // One wave runs down the body. Each joint follows the one before, the flukes last and widest.
  // Strong while it swims, one kick under the weight, then idle until the picture rests.
  /** @type {(t: number, lag: number) => number} */
  const beat = (t, lag) => {
    const strength = ramp(t, 0, 300) * (1 - 0.8 * ramp(t, 1150, LANDS)) * (1 - ramp(t, 2150, 2400));
    const kick = 1.1 * ramp(t, LANDS + lag * 40, LANDS + 100 + lag * 40) * (1 - ramp(t, 1650, 1900));
    return (strength + kick) * Math.sin((t / 460) * 2 * Math.PI - lag);
  };
  swim('tail', 2400, (t) => rotate(5.5 * beat(t, 0.5)));
  swim('tail2', 2400, (t) => rotate(8 * beat(t, 1.1)));
  swim('tail3', 2400, (t) => rotate(10 * beat(t, 1.7)));
  // Down with the last of the light, as a small flick.
  swim('flukes', 2620, (t) => rotate(16 * beat(t, 2.7) + through(t, [[0, 0], [2290, 0], [2380, -11], [2500, 6], [2620, 0]])));
  swim('fin', 2300, (t) => rotate(through(t, [[0, 0], [330, 9], [760, -7], [1200, 6], [LANDS, 4], [1480, -11, 1], [1850, 2], [2300, 0]])));
  swim('farfin', 2300, (t) => rotate(through(t, [[0, 0], [380, -9], [820, 8], [1240, -6], [LANDS + 30, -4], [1510, 12, 1], [1880, -2], [2300, 0]])));

  // It dives a little, climbs, turns up to the crate, sinks under it and floats back. The lock gives a nudge.
  swim('whale', 2300, (t) => {
    const x = through(t, [[0, 0], [640, -10], [1300, 0.8], [1700, 0]]);
    const y = through(t, [[0, -8.3], [330, -2.5], [930, -15], [LANDS, -11], [1480, 5, 1], [1700, -1.6], [1880, 0], [LOCKS, 0], [LOCKS + 80, 1.5, 1], [2300, 0]]);
    const pitch = through(t, [[0, 0], [200, -6], [640, 8], [930, 3], [1220, 6], [LANDS, 5], [1480, -3, 1], [1700, 1.2], [1880, 0]]);
    return `translate(${x.toFixed(2)}%, ${y.toFixed(2)}%) ${rotate(pitch - 1.3 * beat(t, -0.6))}`;
  });
  // The water passes by, nearer specks faster.
  move('far', 0, 2000, [{ offset: 0, transform: 'none', easing: 'ease-in' }, { offset: 300, transform: 'translateX(6%)' }, { offset: 1300, transform: 'translateX(40%)', easing: 'ease-out' }, { offset: 2000, transform: 'translateX(50%)' }]);
  move('near', 0, 2000, [{ offset: 0, transform: 'none', easing: 'ease-in' }, { offset: 300, transform: 'translate(10%, -1%)' }, { offset: 1300, transform: 'translate(72%, -9%)', easing: 'ease-out' }, { offset: 2000, transform: 'translate(88%, -16%)' }]);
  for (const part of ['far', 'near']) {
    move(part, 60, 2000, [{ offset: 60, opacity: 0 }, { offset: 350, opacity: 0.55 }, { offset: 1300, opacity: 0.55 }, { offset: 2000, opacity: 0 }]);
  }

  for (const part of ['crate', 'chains']) {
    move(part, 860, LANDS, [
      { offset: 860, transform: 'translate(12%, -70%) rotate(10deg)', easing: fall },
      { offset: LANDS, transform: 'none' },
    ]);
    move(part, 860, 990, [{ offset: 860, opacity: 0 }, { offset: 990, opacity: 1 }]);
  }
  move('shade', LANDS - 25, LANDS + 20, [{ offset: LANDS - 25, opacity: 0 }, { offset: LANDS + 20, opacity: 1 }]);
  splash.querySelectorAll('[data-p="chain"]').forEach((chain, i) => {
    const late = i * 50;
    play(chain, 860, 1660 + late, [
      { offset: 860, transform: 'rotate(-10deg)', easing: sway },
      { offset: LANDS, transform: 'rotate(-24deg)', easing: sway },
      { offset: 1440 + late, transform: 'rotate(-34deg) scaleY(.92)', easing: 'ease-in' },
      { offset: 1540 + late, transform: 'rotate(5deg) scaleY(1.05)', easing: out },
      { offset: 1660 + late, transform: 'none' },
    ]);
  });
  move('anchors', 1530, 1610, [{ offset: 1530, opacity: 0 }, { offset: 1610, opacity: 1 }]);

  move('wheel', 0, LOCKS, [
    { offset: 0, transform: 'rotate(-405deg)' },
    { offset: 1480, transform: 'rotate(-405deg)', easing: 'cubic-bezier(.5, 0, .25, 1)' },
    { offset: 1960, transform: 'rotate(7deg)', easing: sway },
    { offset: LOCKS, transform: 'none' },
  ]);
  move('shackle', 0, LOCKS, [
    { offset: 0, transform: 'translateY(-5px) rotate(24deg)' },
    { offset: LOCKS - 90, transform: 'translateY(-5px) rotate(24deg)', easing: 'ease-in' },
    { offset: LOCKS, transform: 'none' },
  ]);
  move('lit', LOCKS, LOCKS + 60, [{ offset: LOCKS, opacity: 0 }, { offset: LOCKS + 60, opacity: 1 }]);
  move('ring', LOCKS - 40, LOCKS + 420, [
    { offset: LOCKS - 40, opacity: 0, transform: 'scale(.3)' },
    { offset: LOCKS, opacity: 1, transform: 'scale(.4)', easing: out },
    { offset: LOCKS + 420, opacity: 0, transform: 'scale(2.3)' },
  ]);

  // Encrypted: light runs out from the chains to the nose and the tail, plate by plate.
  for (const plate of splash.querySelectorAll('[data-at]')) {
    const at = LOCKS + 20 + 2.6 * Number(plate.getAttribute('data-at'));
    play(plate, at, at + 300, [
      { offset: at, opacity: 0, easing: 'ease-out' },
      { offset: at + 70, opacity: 1 },
      { offset: at + 130, opacity: 1, easing: 'ease-in' },
      { offset: at + 300, opacity: 0 },
    ]);
  }

  // The finished picture rests for a moment. src/splash.ts waits for this.
  splash.dataset.ends = String(performance.now() + 2740);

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
