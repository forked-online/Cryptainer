import { useEffect, useRef, useState } from 'react';
import { ipc } from './ipc';
import { Activity } from './components/Activity';
import { ContainerPage } from './components/ContainerPage';
import { Create } from './components/Create';
import { Copies, Delete, Edit, Tags } from './components/Dialogs';
import { Icon } from './components/Icon';
import { JobDialog } from './components/JobView';
import { List, Overview } from './components/Lists';
import { SettingsPage } from './components/SettingsPage';
import { useApp } from './store';

export function useNarrow(): boolean {
  const query = '(max-width: 719px)';
  const [narrow, setNarrow] = useState(() => window.matchMedia(query).matches);
  useEffect(() => {
    const media = window.matchMedia(query);
    const update = () => setNarrow(media.matches);
    media.addEventListener('change', update);
    return () => media.removeEventListener('change', update);
  }, []);
  return narrow;
}

/** Report use, at most every ten seconds, so the app knows when to lock itself. */
function useActivity() {
  useEffect(() => {
    let last = 0;
    const used = () => {
      if (Date.now() - last < 10_000) return;
      last = Date.now();
      ipc.touch().catch(console.error);
    };
    const events = ['pointerdown', 'pointermove', 'keydown', 'wheel', 'touchmove'];
    events.forEach((e) => window.addEventListener(e, used, { passive: true }));
    return () => events.forEach((e) => window.removeEventListener(e, used));
  }, []);
}

/** The phone's Back button steps out of the top layer instead of leaving the app. */
function useSystemBack() {
  const depth = useApp((s) => Number(!!s.dialog) + Number(!!s.file) + Number(!!s.current) + Number(s.page !== 'home'));
  // Whether our one history entry is in place, and whether we are removing it.
  const entry = useRef(false);
  const leaving = useRef(false);
  useEffect(() => {
    const onPop = () => {
      entry.current = false;
      if (leaving.current) leaving.current = false;
      else useApp.getState().back();
    };
    window.addEventListener('popstate', onPop);
    return () => window.removeEventListener('popstate', onPop);
  }, []);
  useEffect(() => {
    if (depth > 0 && !entry.current) {
      history.pushState(null, '');
      entry.current = true;
    } else if (depth === 0 && entry.current && !leaving.current) {
      leaving.current = true;
      history.back();
    }
  }, [depth]);
}

function useDrop() {
  const [over, setOver] = useState(false);
  useEffect(() => {
    ipc.onDrop(setOver, async (paths) => {
      const { dialog, current, open, show, say, fail, startJob } = useApp.getState();
      if (dialog?.type === 'job') return;
      try {
        const { files, refused } = await ipc.describe(paths);
        if (refused.length) say(`Folders and unreadable files were left out: ${refused.join(', ')}.`, true);
        if (!files.length) return;
        const containers = files.filter((f) => f.name.toLowerCase().endsWith('.ctnr'));
        if (containers.length === files.length && !dialog) {
          const failed = await startJob({ kind: 'import', files });
          if (failed) fail(failed);
        } else if (dialog?.type === 'edit') show({ ...dialog, add: files });
        else if (!dialog && current && open[current]) show({ type: 'edit', id: current, add: files });
        else show({ type: 'create', files });
      } catch (e) {
        fail(e);
      }
    });
  }, []);
  return over;
}

function Notice() {
  const { notice, clearNotice } = useApp();
  useEffect(() => {
    if (!notice || notice.bad) return;
    const t = setTimeout(clearNotice, 5000);
    return () => clearTimeout(t);
  }, [notice, clearNotice]);
  if (!notice) return null;
  return (
    <div className={notice.bad ? 'notice bad' : 'notice'} role={notice.bad ? 'alert' : 'status'}>
      <span>{notice.text}</span>
      <button className="icon-button" onClick={clearNotice} aria-label="Dismiss">
        <Icon name="close" size={16} />
      </button>
    </div>
  );
}

function Dialogs() {
  const { dialog, job } = useApp();
  switch (dialog?.type) {
    case 'create':
      return <Create initial={dialog.files} />;
    case 'edit':
      return <Edit id={dialog.id} added={dialog.add} />;
    case 'copies':
      return <Copies id={dialog.id} preselected={dialog.files} />;
    case 'delete':
      return <Delete id={dialog.id} />;
    case 'tags':
      return <Tags id={dialog.id} />;
    case 'job':
      return job && <JobDialog job={job} />;
    default:
      return null;
  }
}

export default function App() {
  const { about, page, current } = useApp();
  const narrow = useNarrow();
  const over = useDrop();
  const [broken, setBroken] = useState<string | null>(null);
  useActivity();
  useSystemBack();
  useEffect(() => {
    useApp
      .getState()
      .begin()
      .catch((e: unknown) => setBroken(e instanceof Error ? e.message : String((e as { message?: unknown })?.message ?? e)));
  }, []);

  const problem = about?.problem ?? broken;
  if (problem) {
    return (
      <main className="empty">
        <Icon name="alert" size={40} />
        <h1>Cryptainer couldn’t open your vault</h1>
        <p>{problem}</p>
        <p className="dim">Your containers haven’t been changed. Close Cryptainer and try again.</p>
      </main>
    );
  }
  if (!about) return null;

  const content =
    page === 'activity' ? <Activity /> : page === 'settings' ? <SettingsPage /> : current ? <ContainerPage key={current} id={current} /> : null;
  return (
    <>
      <div className={narrow ? 'app narrow' : 'app'}>
        {(!narrow || !content) && <List narrow={narrow} />}
        {(!narrow || content) && <main>{content ?? <Overview />}</main>}
      </div>
      {over && <div className="drop-target">Drop files to lock them</div>}
      <Dialogs />
      <Notice />
    </>
  );
}
