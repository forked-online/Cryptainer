import { useCallback, useEffect, useLayoutEffect, useRef } from 'react';
import { kindOf } from '../lib/files';
import { useApp } from '../store';
import type { FileEntry } from '../types';
import { Icon } from './Icon';
import { Preview } from './Preview';

/** Larger pictures wait for their turn, to spare a phone's memory. */
const AHEAD_LIMIT = 12 * 1024 * 1024;

/**
 * The file being looked at, with its neighbours a swipe away. The browser scrolls and snaps, so it
 * feels native, and players and wide code keep their own sideways gestures.
 */
export function Pager({ id, files, file }: { id: string; files: FileEntry[]; file: FileEntry }) {
  const { view } = useApp();
  const at = files.indexOf(file);
  const box = useRef<HTMLDivElement>(null);
  const width = useRef(0);
  const rest = useRef<ReturnType<typeof setTimeout>>();
  const centre = useCallback(() => {
    const el = box.current;
    if (!el) return;
    width.current = el.clientWidth;
    const left = at * width.current;
    if (Math.abs(el.scrollLeft - left) > 1) el.scrollTo({ left, behavior: 'instant' });
  }, [at]);

  useLayoutEffect(() => {
    clearTimeout(rest.current); // that swipe is over, or something newer replaced it
    centre();
  }, [centre]);
  useEffect(() => {
    window.addEventListener('resize', centre);
    return () => window.removeEventListener('resize', centre);
  }, [centre]);
  useEffect(() => () => clearTimeout(rest.current), []);

  const scrolled = () => {
    clearTimeout(rest.current);
    rest.current = setTimeout(() => {
      const el = box.current;
      if (!el?.clientWidth) return;
      // Turning the phone moves the files too, but nobody swiped.
      if (el.clientWidth !== width.current) return centre();
      const now = Math.round(el.scrollLeft / el.clientWidth);
      if (now !== at && files[now]) view(files[now].id);
    }, 90);
  };

  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      const step = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
      if (!step || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey || document.querySelector('dialog[open]')) return;
      // These use the arrows themselves.
      if (e.target instanceof Element && e.target.closest('video, audio, input, select, textarea, pre')) return;
      const next = files[at + step];
      if (!next) return;
      e.preventDefault();
      view(next.id);
    };
    window.addEventListener('keydown', key);
    return () => window.removeEventListener('keydown', key);
  }, [files, at, view]);

  return (
    <div className="pager" ref={box} onScroll={scrolled}>
      {files.slice(Math.max(0, at - 1), at + 2).map((f) => (
        <div key={f.id} style={{ left: `${files.indexOf(f) * 100}%` }} aria-hidden={f !== file || undefined}>
          {f === file || (kindOf(f.name) === 'image' && f.size <= AHEAD_LIMIT) ? <Preview id={id} file={f} /> : <Waiting name={f.name} />}
        </div>
      ))}
    </div>
  );
}

function Waiting({ name }: { name: string }) {
  return (
    <div className="empty dim">
      <Icon name={kindOf(name)} size={44} />
    </div>
  );
}
