import { act, fireEvent, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import App from '../App';
import { demo } from '../demo';
import { useIpc } from '../ipc';
import { useApp } from '../store';

const WIDTH = 503.453125; // panes are rarely whole pixels wide
let width = WIDTH;
const blank = useApp.getState();
const { matchMedia } = window;

beforeEach(() => {
  useApp.setState(blank, true);
  useIpc(demo());
  width = WIDTH;
  // What a browser would lay out: slides at their `left`, moved by the scrolling.
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
    const scroller = this.parentElement?.className === 'pager' ? this.parentElement : null;
    return new DOMRect(scroller ? (parseFloat(this.style.left) / 100) * width - scroller.scrollLeft : 0, 0, width, 700);
  });
});
afterEach(() => {
  window.matchMedia = matchMedia;
  vi.restoreAllMocks();
});

/** Unlock the sample container and look at one of its files. */
async function look(name: string, narrow: boolean) {
  if (narrow) window.matchMedia = (query) => ({ ...matchMedia(query), matches: query.includes('max-width') });
  const user = userEvent.setup();
  render(<App />);
  await user.click((await screen.findAllByText('Goa trip'))[0]);
  await user.type(screen.getByLabelText('Password'), 'password{Enter}');
  await user.click(await screen.findByText(name));
  return user;
}
const preview = () => screen.getByRole('region', { name: 'Preview' });
const pager = () => preview().firstElementChild as HTMLElement;
const viewed = () => useApp.getState().file;
/** The slide in the middle of the screen, which must be the one named and saved. */
const centred = () => [...pager().children].find((c) => Math.abs(c.getBoundingClientRect().left) < 1);
/** Move the slides under a finger, by a number of files, and wait longer than it takes to settle. */
const drag = async (by: number) => {
  pager().scrollLeft += by * width;
  fireEvent.scroll(pager());
  await act(() => new Promise((r) => setTimeout(r, 200)));
};

it('swiping shows the next and the previous file, once it comes to rest', async () => {
  await look('harbour at dusk.jpg', true);
  expect(centred()).not.toHaveAttribute('aria-hidden');
  expect(screen.getByText('2 of 6')).toBeVisible();
  await drag(0.6);
  expect(viewed()).toBe('f1'); // held still, still under the finger
  expect(pager().querySelector('video')).toBeNull();
  await drag(-0.6);
  expect(viewed()).toBe('f1');
  await drag(1);
  expect(viewed()).toBe('f2');
  expect(centred()).not.toHaveAttribute('aria-hidden');
  expect(screen.getByText('3 of 6')).toBeVisible();
  await drag(-1);
  expect(viewed()).toBe('f1');
});

it('shows the file it names, however many there are', async () => {
  await look('beach.jpg', true);
  const many = Array.from({ length: 10_000 }, (_, i) => ({ id: `n${i}`, name: `${i}.jpg`, mime: '', size: 9, token: `data:${i}` }));
  act(() => useApp.setState((s) => ({ open: { trip: { ...s.open.trip, files: many } }, file: 'n9000' })));
  expect(centred()?.querySelector('img')).toHaveAttribute('alt', '9000.jpg');
  await drag(1);
  expect(viewed()).toBe('n9001');
  expect(centred()?.querySelector('img')).toHaveAttribute('alt', '9001.jpg');
  expect(pager().scrollLeft).toBeLessThan(3 * width); // browsers can't scroll millions of pixels
});

it('keeps only the neighbours, and never opens a video before its turn', async () => {
  await look('harbour at dusk.jpg', true);
  expect(pager().children).toHaveLength(3);
  expect(pager().querySelectorAll('img')).toHaveLength(2);
  expect(pager().querySelector('video')).toBeNull();
  expect([...pager().children].map((c) => c.getAttribute('aria-hidden'))).toEqual(['true', null, 'true']);
  await drag(1);
  expect(pager().querySelector('video')).not.toBeNull();
});

it('turning the phone keeps the file', async () => {
  await look('boat ride.mp4', true);
  width = WIDTH * 2;
  fireEvent(window, new Event('resize'));
  fireEvent.scroll(pager());
  await act(() => new Promise((r) => setTimeout(r, 200)));
  expect(viewed()).toBe('f2');
  expect(centred()).not.toHaveAttribute('aria-hidden');
});

it('the drawer lists the files, jumps to one, and Back closes only the drawer', async () => {
  const user = await look('beach.jpg', true);
  await user.click(screen.getByLabelText('All files'));
  const drawer = screen.getByRole('dialog', { name: 'Goa trip' });
  expect(within(drawer).getByText('beach.jpg').closest('button')).toHaveAttribute('aria-current', 'true');
  await user.click(within(drawer).getByText('chunk.rs'));
  expect(screen.queryByRole('dialog')).toBeNull();
  expect(viewed()).toBe('f4');
  expect(centred()).not.toHaveAttribute('aria-hidden');
  expect(screen.getByLabelText('All files')).toHaveFocus();
  await user.click(screen.getByLabelText('All files'));
  act(() => void useApp.getState().back());
  expect(screen.queryByRole('dialog')).toBeNull();
  expect(viewed()).toBe('f4');
});

it('works where scrolling returns a promise, as newer browsers do', async () => {
  const scroll = vi.fn(() => Promise.resolve());
  HTMLElement.prototype.scrollIntoView = scroll as unknown as typeof HTMLElement.prototype.scrollIntoView;
  const user = await look('beach.jpg', false);
  await user.keyboard('{ArrowRight}{ArrowRight}');
  expect(viewed()).toBe('f2');
  expect(preview()).toBeVisible();
  expect(scroll).toHaveBeenCalled();
  Reflect.deleteProperty(HTMLElement.prototype, 'scrollIntoView');
});

it('locking takes the drawer and its file names away', async () => {
  const user = await look('beach.jpg', true);
  await user.click(screen.getByLabelText('All files'));
  act(() => useApp.setState({ open: {}, file: null }));
  expect(screen.queryByRole('dialog')).toBeNull();
  expect(screen.queryByText('chunk.rs')).toBeNull();
});

it('arrow keys go through the files, but not past the ends or inside a player', async () => {
  const user = await look('beach.jpg', false);
  await user.keyboard('{ArrowLeft}');
  expect(viewed()).toBe('f0');
  await user.keyboard('{ArrowRight}{ArrowRight}');
  expect(viewed()).toBe('f2');
  fireEvent.keyDown(preview().querySelector('video') as Element, { key: 'ArrowRight' });
  expect(viewed()).toBe('f2');
  act(() => useApp.getState().show({ type: 'tags', id: 'trip' }));
  await user.keyboard('{ArrowRight}');
  expect(viewed()).toBe('f2');
});
