import { forwardRef, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { ipc } from '../ipc';
import { fileById, kindOf } from '../lib/files';
import { bytes, date, tagList } from '../lib/format';
import { active, useApp } from '../store';
import type { AppError, Container, FileEntry, Opened } from '../types';
import { useNarrow } from '../App';
import { PasswordField } from './Fields';
import { Icon } from './Icon';
import { facts } from './Lists';
import { Pager } from './Pager';

export function ContainerPage({ id }: { id: string }) {
  const { containers, open, file, view, select, lock, show } = useApp();
  const narrow = useNarrow();
  const container = containers?.find((c) => c.id === id);
  const opened = open[id];
  const viewing = opened && fileById(opened.files, file);
  const list = useRef<HTMLUListElement>(null);
  const listed = !!opened && !(narrow && viewing);
  // The unlock form or the viewer took the focus with it when it went.
  useEffect(() => {
    if (listed && document.activeElement === document.body) list.current?.querySelector('button')?.focus({ preventScroll: true });
  }, [listed]);
  if (!container) return null;
  if (narrow && opened && viewing) return <Viewer id={id} files={opened.files} file={viewing} />;
  return (
    <>
      <header>
        {narrow && (
          <button className="icon-button" onClick={() => select(null)} aria-label="Back">
            <Icon name="back" />
          </button>
        )}
        <h1 className="cut">{container.name}</h1>
        <span className="grow" />
        {opened && !narrow && (
          <button className="button" onClick={() => show({ type: 'edit', id, add: [] })}>
            Edit
          </button>
        )}
        {opened && !narrow && (
          <button className="button" onClick={() => show({ type: 'copies', id, files: opened.files.map((f) => f.id) })}>
            Save copies
          </button>
        )}
        <Menu container={container} opened={opened} narrow={narrow} />
        {opened && (
          <button className="button primary" onClick={() => lock(id)}>
            <Icon name="lock" size={16} />
            Lock
          </button>
        )}
      </header>
      {opened ? (
        <div className={narrow ? 'files' : 'files split'}>
          <FileList ref={list} files={opened.files} current={file} narrow={narrow} onPick={view} />
          {!narrow &&
            (viewing ? (
              <section aria-label="Preview" className="preview">
                <Pager id={id} files={opened.files} file={viewing} />
                <Caption id={id} file={viewing} />
              </section>
            ) : (
              <div className="empty dim">
                <p>Choose a file to look at it. Looking doesn’t save a copy to this device.</p>
              </div>
            ))}
        </div>
      ) : (
        <Unlock container={container} />
      )}
    </>
  );
}

const FileList = forwardRef<HTMLUListElement, { files: FileEntry[]; current: string | null; narrow: boolean; onPick: (id: string) => void }>(
  function FileList({ files, current, narrow, onPick }, ref) {
    const here = useRef<HTMLButtonElement>(null);
    useEffect(() => {
      here.current?.scrollIntoView?.({ block: 'nearest' });
    }, [current]);
    return (
      <ul ref={ref} className="scroll" aria-label="Files">
        {files.map((f) => (
          <li key={f.id}>
            <button ref={current === f.id ? here : undefined} className="file" aria-current={current === f.id} onClick={() => onPick(f.id)}>
              <Icon name={kindOf(f.name)} size={narrow ? 24 : 19} />
              <span className="cut grow">{f.name}</span>
              <small className="dim">{bytes(f.size)}</small>
            </button>
          </li>
        ))}
      </ul>
    );
  },
);

/** On a phone, every file one tap away from the one on screen. */
export function FilesDrawer({ id }: { id: string }) {
  const { containers, open, file, view } = useApp();
  const opened = open[id];
  const ref = useRef<HTMLDialogElement>(null);
  const close = () => useApp.setState({ dialog: null });
  // Before the page changes, or the browser can't give the focus back.
  useLayoutEffect(() => {
    // Locked meanwhile: don't come back by itself after the next unlock.
    if (!opened) return close();
    const dialog = ref.current;
    dialog?.showModal();
    dialog?.querySelector<HTMLElement>('[aria-current="true"]')?.focus();
    return () => dialog?.close();
  }, [opened]);
  if (!opened) return null;
  const pick = (chosen: string) => {
    close();
    view(chosen);
  };
  return (
    <dialog
      ref={ref}
      className="drawer"
      aria-label={containers?.find((c) => c.id === id)?.name}
      onCancel={(e) => {
        e.preventDefault();
        close();
      }}
      onClick={(e) => e.target === e.currentTarget && close()}
    >
      <div>
        <h2 className="cut">{containers?.find((c) => c.id === id)?.name}</h2>
        <FileList files={opened.files} current={file} narrow onPick={pick} />
      </div>
    </dialog>
  );
}

function Caption({ id, file }: { id: string; file: FileEntry }) {
  const { show } = useApp();
  return (
    <div className="caption">
      <span className="cut grow">
        <b>{file.name}</b> <span className="dim">{bytes(file.size)}</span>
      </span>
      <button className="button" onClick={() => show({ type: 'copies', id, files: [file.id] })}>
        Save a copy
      </button>
    </div>
  );
}

function Viewer({ id, files, file }: { id: string; files: FileEntry[]; file: FileEntry }) {
  const { view, show } = useApp();
  return (
    <>
      <header>
        <button className="icon-button" onClick={() => view(null)} aria-label="Back to files">
          <Icon name="back" />
        </button>
        <div className="grow">
          <h1 className="cut small">{file.name}</h1>
          <small className="dim">
            {files.indexOf(file) + 1} of {files.length}
          </small>
        </div>
        <button className="icon-button" onClick={() => show({ type: 'files', id })} aria-label="All files">
          <Icon name="files" />
        </button>
        <button className="icon-button" onClick={() => show({ type: 'copies', id, files: [file.id] })} aria-label="Save a copy">
          <Icon name="save" />
        </button>
      </header>
      <section aria-label="Preview" className="preview">
        <Pager id={id} files={files} file={file} />
      </section>
    </>
  );
}

function Menu({ container, opened, narrow }: { container: Container; opened: Opened | undefined; narrow: boolean }) {
  const { show, startJob, fail, job } = useApp();
  const ref = useRef<HTMLDetailsElement>(null);
  const { id } = container;
  const run = (f: () => void) => () => {
    ref.current?.removeAttribute('open');
    f();
  };
  useEffect(() => {
    const close = (e: Event) => {
      const outside = e instanceof KeyboardEvent ? e.key === 'Escape' : !ref.current?.contains(e.target as Node);
      if (outside) ref.current?.removeAttribute('open');
    };
    document.addEventListener('pointerdown', close);
    document.addEventListener('keydown', close);
    return () => {
      document.removeEventListener('pointerdown', close);
      document.removeEventListener('keydown', close);
    };
  }, []);
  const exportIt = async () => {
    try {
      const to = await ipc.pickExport(container.name);
      const failed = to && (await startJob({ kind: 'export', id, to }));
      if (failed) fail(failed);
    } catch (e) {
      fail(e);
    }
  };
  const check = async () => {
    const failed = await startJob({ kind: 'check', id });
    if (failed) fail(failed);
  };
  const busy = active(job);
  return (
    <details className="menu" ref={ref}>
      <summary className="icon-button" aria-label="More actions">
        <Icon name="more" />
      </summary>
      <div>
        {opened && narrow && <button onClick={run(() => show({ type: 'edit', id, add: [] }))}>Edit files</button>}
        {opened && narrow && <button onClick={run(() => show({ type: 'copies', id, files: opened.files.map((f) => f.id) }))}>Save copies</button>}
        <button onClick={run(() => show({ type: 'tags', id }))}>Change tags</button>
        <button onClick={run(exportIt)} disabled={busy}>
          Export
        </button>
        {opened && (
          <button onClick={run(check)} disabled={busy}>
            Check container
          </button>
        )}
        <button className="bad" onClick={run(() => show({ type: 'delete', id }))}>
          Delete
        </button>
      </div>
    </details>
  );
}

function Unlock({ container: c }: { container: Container }) {
  const { unlock } = useApp();
  const [password, setPassword] = useState('');
  const [error, setError] = useState<AppError | null>(null);
  const [busy, setBusy] = useState(false);
  const submit = async () => {
    if (busy) return;
    if (!password) return setError({ code: 'empty', message: 'Enter the password.' });
    setBusy(true);
    setError(null);
    setError(await unlock(c.id, password));
    setBusy(false);
  };
  return (
    <div className="scroll unlock">
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void submit();
        }}
      >
        <span className="disc big">
          <Icon name="lock" size={30} />
        </span>
        <p className="dim">{facts(c)}</p>
        <PasswordField label="Password" value={password} onChange={setPassword} error={error?.message} hint={c.hint && `Hint: ${c.hint}`} autoFocus />
        {error && c.hint && <p className="dim">Hint: {c.hint}</p>}
        <button className="button primary" disabled={busy}>
          {busy ? 'Unlocking…' : 'Unlock'}
        </button>
        {c.format_version === 1 && <p className="dim">This is an older container. The first unlock converts it, which can take a moment.</p>}
      </form>
      <dl>
        <dt>Created</dt>
        <dd>{date(c.created_at)}</dd>
        <dt>Changed</dt>
        <dd>{date(c.modified_at)}</dd>
        {c.tags && (
          <>
            <dt>Tags</dt>
            <dd>{tagList(c.tags).join(', ')}</dd>
          </>
        )}
        <dt>Encryption</dt>
        <dd>{c.algo === 'AES-GCM-256' ? 'AES-256-GCM' : c.algo}</dd>
        <dt>Checksum</dt>
        <dd title={c.blob_sha256}>
          <code>{c.blob_sha256.slice(0, 16)}</code>
        </dd>
      </dl>
    </div>
  );
}
