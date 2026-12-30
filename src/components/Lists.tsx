import { useMemo, useState } from 'react';
import { ipc } from '../ipc';
import { bytes, count, date, tagList } from '../lib/format';
import { useApp } from '../store';
import type { Container } from '../types';
import { Icon } from './Icon';
import { JobCard } from './JobView';

const SORTS = {
  created_at: 'Newest first',
  name: 'Name',
  total_size: 'Largest first',
  file_count: 'Most files first',
};
type Sort = keyof typeof SORTS;

function compare(sort: Sort) {
  return (a: Container, b: Container) =>
    sort === 'name'
      ? a.name.localeCompare(b.name, undefined, { numeric: true })
      : sort === 'created_at'
        ? b.created_at.localeCompare(a.created_at)
        : b[sort] - a[sort];
}

export async function importFiles() {
  const { startJob, fail } = useApp.getState();
  try {
    const { files } = await ipc.pickFiles(true);
    if (!files.length) return;
    const failed = await startJob({ kind: 'import', files });
    if (failed) fail(failed);
  } catch (e) {
    fail(e);
  }
}

export const facts = (c: Container) => `${count(c.file_count, 'file')}, ${bytes(c.total_size)}`;

export function List({ narrow }: { narrow: boolean }) {
  const { containers, open, current, page, select, go, show } = useApp();
  const [query, setQuery] = useState('');
  const [tag, setTag] = useState('');
  const [sort, setSort] = useState<Sort>('created_at');
  const tags = useMemo(() => [...new Set((containers ?? []).flatMap((c) => tagList(c.tags)))].sort(), [containers]);
  // A tag that no longer exists must not hide everything.
  const chosen = tags.includes(tag) ? tag : '';
  const shown = useMemo(() => {
    const q = query.trim().toLowerCase();
    return (containers ?? [])
      .filter((c) => !chosen || tagList(c.tags).includes(chosen))
      .filter((c) => !q || c.name.toLowerCase().includes(q) || (c.tags ?? '').toLowerCase().includes(q))
      .sort(compare(sort));
  }, [containers, query, chosen, sort]);

  const item = (c: Container) => (
    <li key={c.id}>
      <button className="item" aria-current={current === c.id} onClick={() => select(c.id)}>
        <span className={open[c.id] ? 'disc on' : 'disc'}>
          <Icon name={open[c.id] ? 'open' : 'lock'} size={narrow ? 22 : 17} />
        </span>
        <span className="grow">
          <span className="cut">{c.name}</span>
          <small className="dim cut">{[facts(c), narrow && tagList(c.tags).join(', ')].filter(Boolean).join('. ')}</small>
        </span>
      </button>
    </li>
  );
  const group = (title: string, list: Container[]) =>
    list.length > 0 && (
      <section>
        <h2>{title}</h2>
        <ul>{list.map(item)}</ul>
      </section>
    );

  const some = !!containers?.length;
  return (
    <aside aria-label="Containers">
      <header>
        <button className="home" onClick={() => go('home')} aria-current={!narrow && page === 'home' && !current}>
          <h1>Cryptainer</h1>
        </button>
        <span className="grow" />
        {narrow && (
          <>
            <button className="icon-button" onClick={() => go('activity')} aria-label="Activity">
              <Icon name="activity" />
            </button>
            <button className="icon-button" onClick={() => go('settings')} aria-label="Settings">
              <Icon name="settings" />
            </button>
          </>
        )}
        <button className="icon-button" onClick={importFiles} aria-label="Import a container" title="Import a container">
          <Icon name="import" />
        </button>
        {!narrow && (
          <button className="icon-button" onClick={() => show({ type: 'create', files: [] })} aria-label="New container" title="New container">
            <Icon name="plus" />
          </button>
        )}
      </header>
      {some && (
        <div className="find">
          <label className="search">
            <Icon name="search" size={18} />
            <input type="search" aria-label="Search by name or tag" placeholder="Search" value={query} onChange={(e) => setQuery(e.target.value)} />
            {query && (
              <button type="button" className="icon-button" aria-label="Clear search" onClick={() => setQuery('')}>
                <Icon name="close" size={16} />
              </button>
            )}
          </label>
          <div className="row">
            <select aria-label="Sort" value={sort} onChange={(e) => setSort(e.target.value as Sort)}>
              {Object.entries(SORTS).map(([value, label]) => (
                <option key={value} value={value}>
                  {label}
                </option>
              ))}
            </select>
            {tags.length > 0 && (
              <select aria-label="Filter by tag" value={chosen} onChange={(e) => setTag(e.target.value)}>
                <option value="">All tags</option>
                {tags.map((t) => (
                  <option key={t}>{t}</option>
                ))}
              </select>
            )}
          </div>
        </div>
      )}
      <div className="scroll">
        {narrow && <JobCard />}
        {group('Open now', shown.filter((c) => open[c.id]))}
        {group('Locked', shown.filter((c) => !open[c.id]))}
        {some && !shown.length && (
          <div className="empty">
            <p>No containers match.</p>
            <button
              className="button"
              onClick={() => {
                setQuery('');
                setTag('');
              }}
            >
              Show all
            </button>
          </div>
        )}
        {containers === null && <p className="empty dim">Loading…</p>}
        {narrow && containers?.length === 0 && <Welcome />}
      </div>
      {narrow ? (
        <button className="fab" onClick={() => show({ type: 'create', files: [] })}>
          <Icon name="plus" size={24} />
          New
        </button>
      ) : (
        <footer>
          <JobCard />
          <button className="item" aria-current={page === 'activity'} onClick={() => go('activity')}>
            <Icon name="activity" size={17} />
            Activity
          </button>
          <button className="item" aria-current={page === 'settings'} onClick={() => go('settings')}>
            <Icon name="settings" size={17} />
            Settings
          </button>
        </footer>
      )}
    </aside>
  );
}

function Welcome() {
  const { show } = useApp();
  return (
    <div className="empty">
      <Icon name="lock" size={44} />
      <h2>Nothing locked yet</h2>
      <p className="dim">Put files in a container and lock it with a password. Everything stays on this device.</p>
      <button className="button primary" onClick={() => show({ type: 'create', files: [] })}>
        New container
      </button>
      <button className="button text" onClick={importFiles}>
        Import a .ctnr file
      </button>
    </div>
  );
}

/** What a wide window shows before a container is chosen. */
export function Overview() {
  const { containers, select, open } = useApp();
  if (containers === null) return null;
  if (!containers.length) return <Welcome />;
  const files = containers.reduce((n, c) => n + c.file_count, 0);
  const size = containers.reduce((n, c) => n + c.total_size, 0);
  return (
    <>
      <header>
        <h1>{count(containers.length, 'container')}</h1>
      </header>
      <div className="scroll page">
        <p>
          {count(files, 'file')}, {bytes(size)} in all. Encrypted with AES-256-GCM on this device.
        </p>
        <table>
          <thead>
            <tr>
              <th>Name</th>
              <th>Tags</th>
              <th className="number">Files</th>
              <th className="number">Size</th>
              <th>Created</th>
            </tr>
          </thead>
          <tbody>
            {[...containers].sort(compare('created_at')).map((c) => (
              <tr key={c.id}>
                <td>
                  <button className="link" onClick={() => select(c.id)}>
                    <Icon name={open[c.id] ? 'open' : 'lock'} size={16} />
                    <span className="cut">{c.name}</span>
                  </button>
                </td>
                <td className="dim cut">{tagList(c.tags).join(', ')}</td>
                <td className="number">{c.file_count.toLocaleString()}</td>
                <td className="number">{bytes(c.total_size)}</td>
                <td>{date(c.created_at)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </>
  );
}
