import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import App from '../App';
import { demo } from '../demo';
import { useIpc, type Ipc } from '../ipc';
import { load, useSettings } from '../settings';
import { useApp } from '../store';

const blank = useApp.getState();
const settings = useSettings.getState();
let ipc: Ipc;
let asked: boolean[];
const full = () => {
  throw new DOMException('full', 'QuotaExceededError');
};

beforeEach(() => {
  asked = [];
  useApp.setState(blank, true);
  useSettings.setState({ ...settings, hideFromScreenshots: false }, true);
  ipc = { ...demo(), hideFromScreenshots: async (on) => asked.push(on) > 0 };
  const { start } = ipc;
  ipc.start = async () => ({ ...(await start()), platform: 'android' });
  useIpc(ipc);
});
afterEach(() => vi.restoreAllMocks());

async function toggle() {
  const user = userEvent.setup();
  render(<App />);
  await user.click((await screen.findAllByRole('button', { name: 'Settings' }))[0]);
  asked = [];
  await user.click(screen.getByRole('switch'));
}

it('hides from screenshots even when the choice can’t be saved, and says it wasn’t', async () => {
  vi.spyOn(Object.getPrototypeOf(localStorage) === Object.prototype ? localStorage : Storage.prototype, 'setItem').mockImplementation(full);
  await toggle();
  await waitFor(() => expect(asked).toEqual([true]));
  expect(screen.getByRole('switch')).toBeChecked();
  expect(await screen.findByText(/couldn’t be saved/)).toBeVisible();
});

it.each<[string, () => Promise<boolean>]>([
  ['refuses', async () => false],
  ['fails', () => Promise.reject({ code: 'io', message: 'No window.' })],
])('doesn’t claim protection when the system %s', async (_, answer) => {
  await toggle();
  // toggle() turned it on; now turning it off fails, so it must still say on
  await waitFor(() => expect(screen.getByRole('switch')).toBeChecked());
  ipc.hideFromScreenshots = answer;
  await userEvent.click(screen.getByRole('switch'));
  expect(await screen.findByRole('alert')).toBeVisible();
  expect(screen.getByRole('switch')).toBeChecked();
});

it.each<[string, boolean, () => Promise<boolean>, boolean]>([
  ['warns when protection is refused', true, async () => false, true],
  ['still opens and warns when protection fails', true, () => Promise.reject({ code: 'io', message: 'No window.' }), true],
  ['says nothing when protection is off anyway', false, async () => false, false],
])('at the start: %s', async (_, wanted, answer, warned) => {
  useSettings.setState({ hideFromScreenshots: wanted });
  ipc.hideFromScreenshots = answer;
  render(<App />);
  expect((await screen.findAllByText('Goa trip'))[0]).toBeVisible();
  if (warned) expect(await screen.findByRole('alert')).toHaveTextContent('not hidden from screenshots');
  else expect(screen.queryByRole('alert')).toBeNull();
});

it('a refusal at the start stays visible: beside other news, and in Settings', async () => {
  useSettings.setState({ hideFromScreenshots: true });
  ipc.hideFromScreenshots = async () => false;
  const { start } = ipc;
  ipc.start = async () => ({ ...(await start()), interrupted: [{ kind: 'edit', name: 'Papers' }] as never });
  const user = userEvent.setup();
  render(<App />);
  const alert = await screen.findByRole('alert');
  expect(alert).toHaveTextContent('not hidden from screenshots');
  expect(alert).toHaveTextContent('Papers');
  await user.click((await screen.findAllByRole('button', { name: 'Settings' }))[0]);
  expect(screen.getByRole('switch')).not.toBeChecked();
  expect(useSettings.getState().hideFromScreenshots).toBe(true); // tried again next time
  ipc.hideFromScreenshots = async () => true;
  await user.click(screen.getByRole('switch'));
  await waitFor(() => expect(screen.getByRole('switch')).toBeChecked());
});

it('starts with the defaults when storage is blocked', () => {
  vi.spyOn(Object.getPrototypeOf(localStorage) === Object.prototype ? localStorage : Storage.prototype, 'getItem').mockImplementation(() => {
    throw new DOMException('denied', 'SecurityError');
  });
  expect(load()).toMatchObject({ theme: 'system', hideFromScreenshots: true });
});
