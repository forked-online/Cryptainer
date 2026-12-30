import { useEffect, useState } from 'react';
import { ipc } from '../ipc';
import { total } from '../lib/files';
import { bytes, count, duration } from '../lib/format';
import { useSettings } from '../settings';
import { useApp } from '../store';
import { LEVELS, type Picked } from '../types';
import { merge, PasswordField, PickedList, TextField } from './Fields';
import { Modal } from './Modal';

export function useAddFiles(files: Picked[], setFiles: (files: Picked[]) => void) {
  const { say, fail } = useApp.getState();
  return async () => {
    try {
      const { files: more, refused } = await ipc.pickFiles(false);
      setFiles(merge(files, more));
      if (refused.length) say(`Couldn’t read ${refused.join(', ')}.`, true);
    } catch (e) {
      fail(e);
    }
  };
}

function summary(files: Picked[]): string {
  const size = total(files);
  return `${count(files.length, 'file')}${size === null ? '' : `, ${bytes(size)}`}`;
}

export function Create({ initial }: { initial: Picked[] }) {
  const { show, startJob, containers } = useApp();
  const [step, setStep] = useState(1);
  const [name, setName] = useState('');
  const [tags, setTags] = useState('');
  const [files, setFiles] = useState(initial);
  const [password, setPassword] = useState('');
  const [again, setAgain] = useState('');
  const [hint, setHint] = useState('');
  const [level, setLevel] = useState(useSettings.getState().defaultPreset);
  const [estimate, setEstimate] = useState<number | null | 'unknown'>(null);
  const [error, setError] = useState<{ field: string; text: string } | null>(null);
  const [starting, setStarting] = useState(false);
  const add = useAddFiles(files, setFiles);
  const err = (field: string) => (error?.field === field ? error.text : null);

  // Files dropped while this is open join the list.
  useEffect(() => setFiles((f) => merge(f, initial)), [initial]);

  useEffect(() => {
    if (step !== 2) return;
    let stale = false;
    const size = total(files);
    setEstimate(null);
    if (size === null) return setEstimate('unknown');
    ipc.estimate(size, LEVELS[level].kdf).then(
      (s) => !stale && setEstimate(s),
      () => !stale && setEstimate('unknown'),
    );
    return () => {
      stale = true;
    };
  }, [step, files, level]);

  const next = () => {
    if (!name.trim()) return setError({ field: 'name', text: 'Give it a name.' });
    if (containers?.some((c) => c.name === name.trim())) {
      return setError({ field: 'name', text: 'You already have a container with this name.' });
    }
    if (!files.length) return setError({ field: 'files', text: 'Add at least one file.' });
    setError(null);
    setStep(2);
  };

  const lock = async () => {
    if (starting) return;
    if ([...password].length < 8) return setError({ field: 'password', text: 'Use at least 8 characters.' });
    if (password !== again) return setError({ field: 'again', text: 'The passwords don’t match.' });
    setError(null);
    setStarting(true);
    const failed = await startJob({
      kind: 'create',
      name: name.trim(),
      password,
      kdf: LEVELS[level].kdf,
      hint: hint.trim() || null,
      tags: tags.trim() || null,
      files,
    });
    setStarting(false);
    if (failed) setError({ field: 'all', text: failed.message });
  };

  const close = () => show(null);
  if (step === 1) {
    return (
      <Modal
        title="New container"
        step={1}
        onClose={close}
        onSubmit={next}
        actions={
          <>
            <button className="button primary">Next</button>
            <button type="button" className="button" onClick={close}>
              Cancel
            </button>
          </>
        }
      >
        <TextField label="Name" value={name} onChange={setName} error={err('name')} autoFocus maxLength={80} />
        <TextField label="Tags" optional value={tags} onChange={setTags} hint="Separate with commas: work, 2026" maxLength={250} />
        <div className="row between">
          <b>{files.length ? summary(files) : 'Files'}</b>
          <button type="button" className="button text" onClick={add}>
            Add files
          </button>
        </div>
        {err('files') && (
          <p className="bad" role="alert">
            {err('files')}
          </p>
        )}
        {!files.length && !err('files') && <p className="dim">Photos, videos, documents: any kind of file, any size.</p>}
        <PickedList files={files} onRemove={(path) => setFiles(files.filter((f) => f.path !== path))} />
      </Modal>
    );
  }
  return (
    <Modal
      key="protect"
      pinned={
        <>
          <p className="estimate" aria-live="polite">
            <b>
              {estimate === null
                ? 'Measuring this device…'
                : estimate === 'unknown'
                  ? 'Time not known yet'
                  : `Takes about ${duration(estimate)}`}
            </b>
            <small>To lock {summary(files)}. You can keep using this device while it runs.</small>
          </p>
          {err('all') && (
            <p className="bad" role="alert">
              {err('all')}
            </p>
          )}
        </>
      }
      title="Protect it"
      step={2}
      onClose={close}
      onSubmit={lock}
      actions={
        <>
          <button className="button primary" disabled={starting}>
            Lock files
          </button>
          <button type="button" className="button" onClick={() => setStep(1)}>
            Back
          </button>
        </>
      }
    >
      <PasswordField
        label="Password"
        value={password}
        onChange={setPassword}
        error={err('password')}
        hint="At least 8 characters. If you forget it, nobody can open this container."
        autoFocus
        meter
      />
      <PasswordField label="Password again" value={again} onChange={setAgain} error={err('again')} />
      <TextField label="Hint" optional value={hint} onChange={setHint} hint="Anyone with this device can read the hint." maxLength={80} />
      <fieldset className="levels">
        <legend>Protection</legend>
        {LEVELS.map((l, i) => (
          <label key={l.name}>
            <input type="radio" name="level" checked={level === i} onChange={() => setLevel(i)} />
            <span>
              {l.name}
              <small className="dim">
                {l.note}. Argon2id, {(l.kdf.memory_kb ?? 0) / 1024} MB, {count(l.kdf.iterations, 'pass', 'passes')}
              </small>
            </span>
          </label>
        ))}
      </fieldset>
    </Modal>
  );
}

