import { count, duration, took } from '../lib/format';
import { active, shown, useApp } from '../store';
import { ipc } from '../ipc';
import type { Job, JobKind } from '../types';
import { Icon } from './Icon';
import { Modal } from './Modal';

const DOING: Record<JobKind, string> = {
  create: 'Locking',
  edit: 'Saving changes to',
  export: 'Exporting',
  import: 'Importing',
  copies: 'Saving copies from',
  check: 'Checking',
};

export const title = (job: Job) => `${DOING[job.kind]} ${job.name}`;

export function timeLeft(job: Job): string {
  if (job.state === 'stopping') return 'Stopping…';
  if (job.stage === 'preparing') return 'Getting ready…';
  if (job.remaining === null) return 'Working out the time left…';
  return job.remaining < 5 ? 'Almost done' : `About ${duration(job.remaining)} left`;
}

function phase(job: Job): string {
  if (job.stage === 'preparing') return job.kind === 'create' || job.kind === 'edit' ? 'Making the key from your password' : 'Starting';
  // One pass writes, the second proves that every byte can be read back.
  if (job.stage === 'checking') return 'Checking that everything can be opened again';
  return job.fileName;
}

export function Progress({ job }: { job: Job }) {
  const known = job.total > 0;
  return (
    <progress aria-label={title(job)} max={known ? job.total : undefined} value={known ? Math.min(job.done, job.total) : undefined} />
  );
}

/** Small, always visible while something runs. */
export function JobCard() {
  const { job, show, dialog } = useApp();
  if (!job || dialog?.type === 'job') return null;
  return (
    <button className="job-card" onClick={() => show({ type: 'job' })}>
      <b className="cut">{active(job) ? title(job) : headline(job)}</b>
      {active(job) && <Progress job={job} />}
      <small>{active(job) ? timeLeft(job) : 'Show details'}</small>
    </button>
  );
}

function headline(job: Job): string {
  if (job.state === 'stopped') return 'Stopped';
  if (job.state === 'failed') return `Couldn’t finish ${title(job).replace(/^./, (c) => c.toLowerCase())}`;
  const r = job.result;
  switch (job.kind) {
    case 'create':
      return `${job.name} is locked`;
    case 'edit':
      return 'Changes saved';
    case 'export':
      return `${job.name} exported`;
    case 'import':
      return r?.failed?.length ? `${r.imported?.length ?? 0} of ${job.files} imported` : `${count(r?.imported?.length ?? 0, 'container')} imported`;
    case 'copies': {
      const good = r?.copies?.filter((c) => !c.error).length ?? 0;
      return good === r?.copies?.length ? `${count(good, 'copy', 'copies')} saved` : `${good} of ${r?.copies?.length ?? 0} copies saved`;
    }
    case 'check':
      return r?.damaged?.length ? `${count(r.damaged.length, 'damaged file')} found` : 'Everything is intact';
  }
}

const KEPT: Partial<Record<Job['kind'], string>> = {
  copies: 'Copies already finished were kept.',
  import: 'Containers already imported were kept.',
};

function Outcome({ job }: { job: Job }) {
  const r = job.result;
  if (job.state === 'stopped') return <p>{KEPT[job.kind] ?? 'Nothing was changed. Your files are where they were.'}</p>;
  if (job.state === 'failed') return <p>{job.error?.message}</p>;
  const failed = [
    ...(r?.failed ?? []),
    ...(r?.copies ?? []).filter((c) => c.error).map((c) => ({ name: c.name || 'A file', message: c.error ?? '' })),
    ...(r?.damaged ?? []).map((name) => ({ name: name || 'A file', message: 'This file can’t be read any more. Replace it from another copy if you have one.' })),
  ];
  return (
    <>
      {job.kind === 'create' && (
        <p>
          Every file was checked after locking. Finished in {took(job.elapsed)}. Your original files are still where they were; delete them
          yourself if you no longer want them outside the container.
        </p>
      )}
      {job.kind === 'edit' && <p>The new version was checked before it replaced the old one.</p>}
      {job.kind === 'copies' && (
        <p>{r?.folder?.startsWith('content:') ? 'They are in the folder you chose.' : `Saved in ${r?.folder}.`} These copies are not encrypted.</p>
      )}
      {job.kind === 'export' && (
        <p>{r?.path && !r.path.startsWith('content:') ? `Saved as ${r.path}.` : 'Saved where you chose.'} It opens with the same password.</p>
      )}
      {job.kind === 'check' && r?.repaired && <p>Its record was out of date, so it was corrected. You can export it again.</p>}
      {failed.length > 0 && (
        <ul className="failed">
          {failed.map((f, i) => (
            <li key={i}>
              <b>{f.name}</b>
              <span className="dim">{f.message}</span>
            </li>
          ))}
        </ul>
      )}
    </>
  );
}

export function JobDialog({ job: whole }: { job: Job }) {
  const { closeJob, select, show, fail, open, containers } = useApp();
  const job = shown(whole, open);
  const step = job.kind === 'create' ? 3 : undefined;
  if (active(job)) {
    return (
      <Modal
        title={title(job)}
        step={step}
        onClose={closeJob}
        onSubmit={closeJob}
        actions={
          <>
            <button className="button primary" autoFocus>
              Continue in background
            </button>
            <button type="button" className="button danger" disabled={job.state === 'stopping'} onClick={() => ipc.stopJob().catch(fail)}>
              Stop
            </button>
          </>
        }
      >
        <p className="big" aria-live="polite">
          {timeLeft(job)}
        </p>
        <p className="dim cut">{phase(job)}</p>
        <Progress job={job} />
        <p className="row between dim">
          <span>
            {job.stage === 'working' && job.files > 1 && `File ${Math.min(job.filesDone + 1, job.files)} of ${job.files}`}
          </span>
          <span>{job.total > 0 && `${Math.floor((100 * job.done) / job.total)}%`}</span>
        </p>
        <p className="panel">
          You can close this and keep going. If you close the app, this keeps running and you’ll get a notification when it’s done.
        </p>
      </Modal>
    );
  }
  const good = job.state === 'done' && !job.result?.failed?.length && !job.result?.damaged?.length && !job.result?.copies?.some((c) => c.error);
  const unlockFirst = !good && job.state !== 'stopped' && job.hidden && containers?.find((c) => c.id === job.containerId)?.id;
  const made = job.kind === 'create' ? job.result?.container : undefined;
  const done = () => {
    if (made) select(made.id);
    void closeJob();
  };
  return (
    <Modal
      key="outcome"
      title={headline(job)}
      step={job.state === 'done' ? step : undefined}
      onClose={closeJob}
      onSubmit={done}
      actions={
        <>
          <button className="button primary" autoFocus>
            Done
          </button>
          {unlockFirst && (
            <button
              type="button"
              className="button"
              onClick={() => {
                // The job stays, one click away, until they are done with it.
                show(null);
                select(unlockFirst);
              }}
            >
              Unlock to see which
            </button>
          )}
        </>
      }
    >
      <div className={good ? 'badge' : 'badge warn'}>
        <Icon name={good ? 'check' : 'alert'} size={30} />
      </div>
      <Outcome job={job} />
    </Modal>
  );
}
