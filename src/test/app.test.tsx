import { act, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, expect, it } from 'vitest';
import App from '../App';
import { demo } from '../demo';
import { useIpc, type Ipc } from '../ipc';
import { useApp } from '../store';
import type { Job, JobSpec } from '../types';

let calls: JobSpec[];
let send: (job: Job) => void;
let lockAll: () => void;
let ipc: Ipc;
const blank = useApp.getState();

const running = (spec: JobSpec): Job => ({
  id: 1, kind: spec.kind, name: 'Holiday', containerId: null, state: 'running', stage: 'working', done: 25, total: 100,
  filesDone: 1, files: 3, fileName: 'b.mp4', elapsed: 5, remaining: 90, result: null, error: null,
});

beforeEach(() => {
  calls = [];
  useApp.setState(blank, true);
  ipc = {
    ...demo(),
    onJob: (f) => (send = f),
    onLocked: (f) => (lockAll = f),
    startJob: async (spec) => {
      calls.push(spec);
      return running(spec);
    },
  };
  useIpc(ipc);
});

const open = async () => {
  render(<App />);
  await screen.findAllByText('Goa trip');
  return userEvent.setup();
};
const sidebar = () => within(screen.getByRole('complementary'));
const unlock = async (user: ReturnType<typeof userEvent.setup>) => {
  await user.click(sidebar().getByText('Goa trip'));
  await user.type(screen.getByLabelText('Password'), 'password{Enter}');
  await screen.findByText('beach.jpg');
};

it('creates with an estimate, progress, background and a result', async () => {
  const user = await open();
  await user.click(screen.getByLabelText('New container'));
  await user.click(screen.getByText('Next'));
  expect(screen.getByText('Give it a name.')).toBeVisible();
  await user.type(screen.getByLabelText('Name'), 'Goa trip');
  await user.click(screen.getByText('Next'));
  expect(screen.getByText('You already have a container with this name.')).toBeVisible();
  await user.clear(screen.getByLabelText('Name'));
  await user.type(screen.getByLabelText('Name'), 'Holiday');
  await user.click(screen.getByText('Add files'));
  await user.click(screen.getByText('Add files'));
  expect(await screen.findByText('3 files, 1 GB')).toBeVisible(); // the second pick adds nothing twice
  await user.click(screen.getByText('Next'));
  await user.type(screen.getByLabelText('Password'), 'short');
  await user.click(screen.getByText('Lock files'));
  expect(screen.getByText('Use at least 8 characters.')).toBeVisible();
  await user.click(screen.getByText('Back'));
  expect(screen.getByLabelText('Name')).toHaveValue('Holiday');
  await user.click(screen.getByText('Next'));
  await user.type(screen.getByLabelText('Password'), ' and longer');
  await user.type(screen.getByLabelText('Password again'), 'short and longer');
  expect(await screen.findByText(/Takes about/)).toBeVisible();
  await user.click(screen.getByText('Lock files'));
  expect(await screen.findByText('Locking Holiday')).toBeVisible();
  expect(calls[0]).toMatchObject({ kind: 'create', name: 'Holiday', password: 'short and longer', kdf: { memory_kb: 65536 } });
  act(() => send(running(calls[0])));
  expect(screen.getByText('About 2 minutes left')).toBeVisible();
  expect(screen.getByText('File 2 of 3')).toBeVisible();
  await user.click(screen.getByText('Continue in background'));
  expect(sidebar().getByText('Locking Holiday')).toBeVisible();
  act(() => send({ ...running(calls[0]), state: 'done', result: {} }));
  await user.click(await sidebar().findByText('Holiday is locked'));
  expect(screen.getByText(/Every file was checked/)).toBeVisible();
});

it('a failed job says why, and a late update cannot revive it', async () => {
  await open();
  await act(async () => void (await useApp.getState().startJob({ kind: 'check', id: 'trip' })));
  act(() => send({ ...running({ kind: 'check', id: 'trip' }), state: 'failed', error: { code: 'disk_full', message: 'There isn’t enough free space.' } }));
  expect(screen.getByText('There isn’t enough free space.')).toBeVisible();
  act(() => send(running({ kind: 'check', id: 'trip' })));
  expect(screen.getByText('There isn’t enough free space.')).toBeVisible();
});

it('shows a wrong password in place and keeps the container locked', async () => {
  const user = await open();
  await user.click(sidebar().getByText('Goa trip'));
  await user.type(screen.getByLabelText('Password'), 'no{Enter}');
  expect(await screen.findByText('Wrong password.')).toBeVisible();
  expect(screen.queryByText('beach.jpg')).toBeNull();
});

it('leaving while it unlocks does not leave it open', async () => {
  const locked: string[] = [];
  ipc.lock = async (id) => void locked.push(id);
  const user = await open();
  await user.click(sidebar().getByText('Goa trip'));
  await user.type(screen.getByLabelText('Password'), 'password{Enter}');
  await user.click(screen.getByText('Settings'));
  await waitFor(() => expect(locked).toEqual(['trip']));
  expect(useApp.getState().open).toEqual({});
});

it('automatic locking clears everything on screen', async () => {
  const user = await open();
  await unlock(user);
  await user.click(screen.getByText('beach.jpg'));
  expect(screen.getByAltText('beach.jpg')).toBeInTheDocument();
  await user.click(screen.getByText('Edit'));
  act(() => lockAll());
  expect(screen.queryByAltText('beach.jpg')).toBeNull();
  expect(screen.queryByRole('dialog')).toBeNull();
  expect(screen.getByLabelText('Password')).toBeVisible();
});

it('an unlock that finishes after everything locked does not show the container', async () => {
  const opened = ipc.unlock;
  let finish = () => {};
  const locked: string[] = [];
  ipc.lock = async (id) => void locked.push(id);
  ipc.unlock = async (id, password) => {
    const result = await opened(id, password);
    await new Promise<void>((r) => (finish = r));
    return result;
  };
  const user = await open();
  await user.click(sidebar().getByText('Goa trip'));
  await user.type(screen.getByLabelText('Password'), 'password{Enter}');
  await new Promise((r) => setTimeout(r, 600));
  act(() => lockAll());
  await act(async () => finish());
  await waitFor(() => expect(locked).toEqual(['trip']));
  expect(screen.queryByText('beach.jpg')).toBeNull();
  expect(screen.getByLabelText('Password')).toBeVisible();
});

it('a job names files only while its container is open, and keeps its result for later', async () => {
  const user = await open();
  await unlock(user);
  const spec: JobSpec = { kind: 'copies', id: 'trip', files: ['f0', 'f1'], folder: '/out' };
  const job = { ...running(spec), containerId: 'trip', fileName: 'secret.jpg' };
  await act(async () => void (await useApp.getState().startJob(spec)));
  act(() => send(job));
  expect(screen.getByText('secret.jpg')).toBeVisible();
  await user.click(screen.getByText('Continue in background'));
  await act(async () => useApp.getState().lock('trip')); // by hand, not automatically
  await user.click(sidebar().getByText('Saving copies from Holiday'));
  expect(document.body).not.toHaveTextContent('secret');

  // It ends while locked. Android's reasons can hold a path.
  const copy = { file_id: 'f0', name: 'secret.jpg', written_path: null, bytes: 0, error: 'EIO: /Trip/secret.jpg' };
  const fine = { ...copy, file_id: 'f1', name: 'secret2.jpg', written_path: '/out/secret2.jpg', error: null };
  act(() => send({ ...job, state: 'done', result: { copies: [copy, fine], folder: '/out' } }));
  expect(screen.getByText('1 of 2 copies saved')).toBeVisible();
  expect(document.body).not.toHaveTextContent('secret');

  let dismissed = false;
  ipc.dismissJob = async () => void (dismissed = true);
  await user.click(screen.getByText('Unlock to see which'));
  await user.type(screen.getByLabelText('Password'), 'password{Enter}');
  await screen.findByText('beach.jpg');
  expect(dismissed).toBe(false);
  await user.click(sidebar().getByText('1 of 2 copies saved'));
  expect(screen.getByText('EIO: /Trip/secret.jpg')).toBeVisible();
});

it('a job that ends while the window reopens is not shown as still running', async () => {
  const job = running({ kind: 'export', id: 'trip', to: '/trip.ctnr' });
  let answer = (_: Job) => {};
  ipc.job = () => new Promise((r) => (answer = r));
  await open();
  act(() => send({ ...job, state: 'done', result: { path: '/trip.ctnr' } }));
  await act(async () => answer(job)); // asked before it ended, answered after
  expect(await screen.findByText('Holiday exported')).toBeVisible();
  expect(screen.queryByText('Stop')).toBeNull();
});

it('a failed job keeps back a reason that could name a file while locked', async () => {
  await open();
  const spec: JobSpec = { kind: 'edit', id: 'trip', password: 'password', remove: [], add: [] };
  const fail = (code: string, message: string) => {
    act(() => useApp.setState({ job: null }));
    act(() => send({ ...running(spec), containerId: 'trip', state: 'failed', error: { code, message } }));
  };
  await act(async () => void (await useApp.getState().startJob(spec)));
  fail('invalid', 'No access to secret.jpg');
  expect(document.body).not.toHaveTextContent('secret');
  fail('disk_full', 'There isn’t enough free space.');
  expect(screen.getByText('There isn’t enough free space.')).toBeVisible();
});

it('edits: remove, undo, add, and refuses to empty a container', async () => {
  const user = await open();
  await unlock(user);
  await user.click(screen.getByText('Edit'));
  for (const b of screen.getAllByText('Remove')) await user.click(b);
  await user.click(screen.getByText('Save changes'));
  expect(screen.getByText(/needs at least one file/)).toBeVisible();
  for (const b of screen.getAllByText('Keep').slice(1)) await user.click(b);
  await user.click(screen.getByText('Add files'));
  expect(screen.getByText('3 to add, 1 to remove')).toBeVisible();
  await user.type(screen.getByLabelText('Password for this container'), 'password');
  await user.click(screen.getByText('Save changes'));
  await waitFor(() => expect(calls[0]).toMatchObject({ kind: 'edit', id: 'trip', remove: ['f0'], password: 'password' }));
});

it('finds by name and tag, filters and sorts', async () => {
  const user = await open();
  const names = () => sidebar().getAllByRole('listitem').map((li) => li.querySelector('.cut')?.textContent);
  expect(names()).toEqual(['Goa trip', 'Client work', 'Papers']);
  await user.selectOptions(screen.getByLabelText('Sort'), 'name');
  expect(names()).toEqual(['Client work', 'Goa trip', 'Papers']);
  await user.selectOptions(screen.getByLabelText('Filter by tag'), '2026');
  expect(names()).toEqual(['Client work', 'Goa trip']);
  await user.type(screen.getByLabelText('Search by name or tag'), 'photos');
  expect(names()).toEqual(['Goa trip']);
  await user.type(screen.getByLabelText('Search by name or tag'), 'zzz');
  await user.click(screen.getByText('Show all'));
  expect(names()).toHaveLength(3);
});

it('previews text and unknown files, and reports activity', async () => {
  const user = await open();
  await unlock(user);
  await user.click(screen.getByText('chunk.rs'));
  expect(await screen.findByText('take')).toBeVisible();
  await user.click(screen.getByText('tickets.dat'));
  expect(await screen.findByText('00000010')).toBeVisible();
  expect(screen.getByText(/904 B more not shown/)).toBeVisible();
  await user.click(screen.getByText('Activity'));
  expect(await screen.findByText('Unlocked')).toBeVisible();
});

it('asks before deleting', async () => {
  const user = await open();
  await user.click(sidebar().getByText('Papers'));
  await user.click(screen.getByText('Delete'));
  expect(screen.getByText(/can’t be undone/)).toBeVisible();
  await user.click(within(screen.getByRole('dialog')).getByText('Delete'));
  await waitFor(() => expect(sidebar().queryByText('Papers')).toBeNull());
});

it('Android’s Back button steps out one layer at a time, then is left to Android', async () => {
  let press: (() => void) | null = null;
  ipc.start = async () => ({ platform: 'android', version: '2', mediaBase: '', problem: null, interrupted: [] });
  ipc.onBack = async (f) => {
    press = f;
    return async () => void (press = null);
  };
  const user = await open();
  expect(press).toBeNull();
  await unlock(user);
  await user.click(screen.getByText('beach.jpg'));
  expect(useApp.getState().file).not.toBeNull();
  act(() => press?.());
  expect(useApp.getState().file).toBeNull();
  expect(useApp.getState().current).not.toBeNull();
  act(() => press?.());
  expect(useApp.getState().current).toBeNull();
  await waitFor(() => expect(press).toBeNull());
});
