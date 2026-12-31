import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import App from '../App';
import { demo } from '../demo';
import { useIpc } from '../ipc';
import { useApp } from '../store';

const WIDTH = 400;
const blank = useApp.getState();
const { matchMedia } = window;

beforeEach(() => {
  useApp.setState(blank, true);
  useIpc(demo());
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockReturnValue(WIDTH);
  HTMLElement.prototype.scrollTo = function (this: HTMLElement, to?: ScrollToOptions | number) {
    this.scrollLeft = (to as ScrollToOptions).left ?? 0;
  } as typeof HTMLElement.prototype.scrollTo;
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
const swipeTo = (index: number) => {
  pager().scrollLeft = index * WIDTH;
  fireEvent.scroll(pager());
};

it('swiping shows the next and the previous file, once it comes to rest', async () => {
  await look('harbour at dusk.jpg', true);
  expect(pager().scrollLeft).toBe(WIDTH);
  expect(screen.getByText('2 of 6')).toBeVisible();
  swipeTo(1.6);
  expect(viewed()).toBe('f1'); // still under the finger
  swipeTo(2);
  await waitFor(() => expect(viewed()).toBe('f2'));
  expect(screen.getByText('3 of 6')).toBeVisible();
  swipeTo(1);
  await waitFor(() => expect(viewed()).toBe('f1'));
});

it('keeps only the neighbours, and never opens a video before its turn', async () => {
  await look('harbour at dusk.jpg', true);
  expect(pager().children).toHaveLength(3);
  expect(pager().querySelectorAll('img')).toHaveLength(2);
  expect(pager().querySelector('video')).toBeNull();
  expect([...pager().children].map((c) => c.getAttribute('aria-hidden'))).toEqual(['true', null, 'true']);
  swipeTo(2);
  await waitFor(() => expect(pager().querySelector('video')).not.toBeNull());
});

it('turning the phone keeps the file', async () => {
  await look('boat ride.mp4', true);
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockReturnValue(WIDTH * 2);
  fireEvent.scroll(pager());
  await act(() => new Promise((r) => setTimeout(r, 200)));
  expect(viewed()).toBe('f2');
  expect(pager().scrollLeft).toBe(2 * WIDTH * 2);
});

it('the drawer lists the files, jumps to one, and Back closes only the drawer', async () => {
  const user = await look('beach.jpg', true);
  await user.click(screen.getByLabelText('All files'));
  const drawer = screen.getByRole('dialog', { name: 'Goa trip' });
  expect(within(drawer).getByText('beach.jpg').closest('button')).toHaveAttribute('aria-current', 'true');
  await user.click(within(drawer).getByText('chunk.rs'));
  expect(screen.queryByRole('dialog')).toBeNull();
  expect(viewed()).toBe('f4');
  expect(pager().scrollLeft).toBe(4 * WIDTH);
  await user.click(screen.getByLabelText('All files'));
  act(() => void useApp.getState().back());
  expect(screen.queryByRole('dialog')).toBeNull();
  expect(viewed()).toBe('f4');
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
