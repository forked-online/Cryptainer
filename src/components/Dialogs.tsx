import { useEffect, useState } from 'react';
import { ipc } from '../ipc';
import { kindOf } from '../lib/files';
import { bytes, count } from '../lib/format';
import { useApp } from '../store';
import type { Picked } from '../types';
import { useAddFiles } from './Create';
import { merge, PasswordField, PickedList, TextField } from './Fields';
import { Icon } from './Icon';
import { Modal } from './Modal';

export function Edit({ id, added }: { id: string; added: Picked[] }) {
  const { open, show, startJob } = useApp();
  const opened = open[id];
  const [removed, setRemoved] = useState<string[]>([]);
  const [add, setAdd] = useState(added);
  const [password, setPassword] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [starting, setStarting] = useState(false);
  const pick = useAddFiles(add, setAdd);
  const close = () => show(null);
  useEffect(() => setAdd((f) => merge(f, added)), [added]);
  // It locked itself while this was open.
  useEffect(() => {
    if (!opened) show(null);
  }, [opened, show]);
  if (!opened) return null;

  const changed = removed.length + add.length > 0;
  const save = async () => {
    if (starting) return;
    if (!changed) return setError('Add or remove a file first.');
    if (removed.length === opened.files.length && !add.length) {
      return setError('A container needs at least one file. To remove everything, delete the container.');
    }
    if (!password) return setError('Enter the password to save.');
    setStarting(true);
    const failed = await startJob({ kind: 'edit', id, password, remove: removed, add });
    setStarting(false);
    if (failed) setError(failed.message);
  };
  const toggle = (file: string) => setRemoved(removed.includes(file) ? removed.filter((r) => r !== file) : [...removed, file]);

  return (
    <Modal
      title={`Edit ${opened.container.name}`}
      onClose={close}
      onSubmit={save}
      actions={
        <>
          <button className="button primary" disabled={starting}>
            Save changes
          </button>
          <button type="button" className="button" onClick={close}>
            Cancel
          </button>
        </>
      }
    >
      <div className="row between">
        <b>
          {changed
            ? [add.length && `${add.length} to add`, removed.length && `${removed.length} to remove`].filter(Boolean).join(', ')
            : count(opened.files.length, 'file')}
        </b>
        <button type="button" className="button text" onClick={pick}>
          Add files
        </button>
      </div>
      <PickedList files={add} onRemove={(path) => setAdd(add.filter((f) => f.path !== path))} />
      <ul className="picked">
        {opened.files.map((f) => {
          const gone = removed.includes(f.id);
          return (
            <li key={f.id} className={gone ? 'gone' : ''}>
              <Icon name={kindOf(f.name)} />
              <span className="cut">{f.name}</span>
              <small className="dim">{bytes(f.size)}</small>
              <button type="button" className="button text" onClick={() => toggle(f.id)} aria-label={`${gone ? 'Keep' : 'Remove'} ${f.name}`}>
                {gone ? 'Keep' : 'Remove'}
              </button>
            </li>
          );
        })}
      </ul>
      <PasswordField label="Password for this container" value={password} onChange={setPassword} error={error} />
    </Modal>
  );
}

export function Copies({ id, preselected }: { id: string; preselected: string[] }) {
  const { open, show, startJob, fail } = useApp();
  const files = open[id]?.files;
  const [chosen, setChosen] = useState(new Set(preselected));
  useEffect(() => {
    if (!files) show(null);
  }, [files, show]);
  if (!files) return null;
  const all = chosen.size === files.length;
  const size = files.filter((f) => chosen.has(f.id)).reduce((n, f) => n + f.size, 0);
  const toggle = (file: string) => {
    const next = new Set(chosen);
    if (!next.delete(file)) next.add(file);
    setChosen(next);
  };
  const save = async () => {
    if (!chosen.size) return;
    try {
      const folder = await ipc.pickFolder();
      if (!folder) return;
      const failed = await startJob({ kind: 'copies', id, files: files.filter((f) => chosen.has(f.id)).map((f) => f.id), folder });
      if (failed) fail(failed);
    } catch (e) {
      fail(e);
    }
  };
  return (
    <Modal
      title="Save copies"
      onClose={() => show(null)}
      onSubmit={save}
      actions={
        <>
          <button className="button primary" disabled={!chosen.size}>
            Choose folder
          </button>
          <button type="button" className="button" onClick={() => show(null)}>
            Cancel
          </button>
        </>
      }
    >
      <p className="dim">Copies are not encrypted. Anyone who can use this device can open them.</p>
      <div className="row between">
        <b>{chosen.size ? `${count(chosen.size, 'file')}, ${bytes(size)}` : 'Choose files'}</b>
        <button type="button" className="button text" onClick={() => setChosen(new Set(all ? [] : files.map((f) => f.id)))}>
          {all ? 'Select none' : 'Select all'}
        </button>
      </div>
      <ul className="picked">
        {files.map((f) => (
          <li key={f.id}>
            <label className="row grow">
              <input type="checkbox" checked={chosen.has(f.id)} onChange={() => toggle(f.id)} />
              <span className="cut grow">{f.name}</span>
              <small className="dim">{bytes(f.size)}</small>
            </label>
          </li>
        ))}
      </ul>
    </Modal>
  );
}

export function Delete({ id }: { id: string }) {
  const { containers, show, remove } = useApp();
  const [busy, setBusy] = useState(false);
  const c = containers?.find((c) => c.id === id);
  if (!c) return null;
  return (
    <Modal
      title={`Delete ${c.name}?`}
      onClose={() => show(null)}
      onSubmit={() => {
        if (busy) return;
        setBusy(true);
        void remove(id);
      }}
      actions={
        <>
          <button className="button danger" disabled={busy}>
            Delete
          </button>
          <button type="button" className="button" autoFocus onClick={() => show(null)}>
            Keep it
          </button>
        </>
      }
    >
      <p>
        This removes the container and its {count(c.file_count, 'file')} from this device. It can’t be undone. Export it first if you want to
        keep a copy.
      </p>
    </Modal>
  );
}

export function Tags({ id }: { id: string }) {
  const { containers, show, refresh, fail } = useApp();
  const c = containers?.find((c) => c.id === id);
  const [tags, setTags] = useState(c?.tags ?? '');
  if (!c) return null;
  const save = async () => {
    try {
      await ipc.setTags(id, tags.trim() || null);
      await refresh();
      show(null);
    } catch (e) {
      fail(e);
    }
  };
  return (
    <Modal
      title={`Tags for ${c.name}`}
      onClose={() => show(null)}
      onSubmit={save}
      actions={
        <>
          <button className="button primary">Save tags</button>
          <button type="button" className="button" onClick={() => show(null)}>
            Cancel
          </button>
        </>
      }
    >
      <TextField label="Tags" value={tags} onChange={setTags} hint="Separate with commas. Tags are visible without the password." autoFocus maxLength={250} />
    </Modal>
  );
}
