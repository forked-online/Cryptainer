import { useEffect, useState } from 'react';
import { ipc } from '../ipc';
import { count, dateTime } from '../lib/format';
import { useApp } from '../store';
import type { AuditEvent } from '../types';
import { Icon } from './Icon';

const ACTIONS: Record<string, string> = {
  create: 'Created',
  unlock: 'Unlocked',
  lock: 'Locked',
  edit: 'Edited',
  delete: 'Deleted',
  export: 'Exported',
  import: 'Imported',
  download: 'Copies saved',
  check: 'Checked',
};

/** Plain words for the details, including those version 1 recorded. */
export function describe(action: string, details: string | null): string {
  let d: Record<string, unknown>;
  try {
    d = JSON.parse(details ?? '{}') ?? {};
  } catch {
    return '';
  }
  const n = (key: string) => (typeof d[key] === 'number' ? (d[key] as number) : Array.isArray(d[key]) ? (d[key] as unknown[]).length : 0);
  const parts =
    action === 'edit'
      ? [n('added') && `${n('added')} added`, n('removed') && `${n('removed')} removed`]
      : action === 'download'
        ? [n('count') && count(n('count'), 'file'), n('failed') && `${n('failed')} failed`]
        : action === 'check'
          ? [n('damaged') ? count(n('damaged'), 'damaged file') : 'Intact', d.repaired === true && 'record corrected']
          : [];
  return parts.filter(Boolean).join(', ');
}

export function Activity() {
  const { go, fail, containers, open } = useApp();
  const [events, setEvents] = useState<AuditEvent[] | null>(null);
  // Refreshes when something happens while it is on screen.
  useEffect(() => {
    ipc.events().then(setEvents).catch(fail);
  }, [fail, containers, open]);
  return (
    <>
      <PageHeader title="Activity" onBack={() => go('home')} />
      <div className="scroll page">
        {events?.length === 0 && <p className="empty dim">Nothing has happened yet.</p>}
        {!!events?.length && (
          <>
            <p className="dim">The latest {count(events.length, 'event')}, kept only on this device.</p>
            <ul className="events">
              {events.map((e) => (
                <li key={e.id}>
                  <span className="grow">
                    <b>{ACTIONS[e.action] ?? e.action}</b> {e.container_name}
                    <small className="dim">{describe(e.action, e.details)}</small>
                  </span>
                  <time className="dim" dateTime={e.ts}>
                    {dateTime(e.ts)}
                  </time>
                </li>
              ))}
            </ul>
          </>
        )}
      </div>
    </>
  );
}

export function PageHeader({ title, onBack }: { title: string; onBack: () => void }) {
  return (
    <header>
      <button className="icon-button only-narrow" onClick={onBack} aria-label="Back">
        <Icon name="back" />
      </button>
      <h1>{title}</h1>
    </header>
  );
}
