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
 * feels native, and wide code keeps its own sideways scrolling. Players need a line in app.css.
 */
export function Pager({ id, files, file }: { id: string; files: FileEntry[]; file: FileEntry }) {
  const { view } = useApp();
  const at = files.indexOf(file);
  const near = files.slice(Math.max(0, at - 1), at + 2);
  const here = near.indexOf(file);
  const box = useRef<HTMLDivElement>(null);
  const rest = useRef<ReturnType<typeof setTimeout>>();
  const centre = useCallback(() => {
    const el = box.current;
    if (el) el.scrollLeft += offset(el, here);
  }, [here]);

  // The slides are numbered from the previous file, so they shift whenever the file changes.
  useLayoutEffect(() => {
    clearTimeout(rest.current); // that swipe is over, or something newer replaced it
    centre();
  }, [centre, file.id]);
  useEffect(() => {
    window.addEventListener('resize', centre);
    return () => window.removeEventListener('resize', centre);
  }, [centre]);
  useEffect(() => () => clearTimeout(rest.current), []);

  const scrolled = () => {
    clearTimeout(rest.current);
    rest.current = setTimeout(() => {
      const el = box.current;
      // Only a slide that has snapped into place counts, not one held halfway by a finger.
      const shown = el ? near.findIndex((_, i) => Math.abs(offset(el, i)) < 2) : -1;
      if (shown >= 0 && shown !== here) view(near[shown].id);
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
      {near.map((f, i) => (
        <div key={f.id} style={{ left: `${i * 100}%` }} aria-hidden={f !== file || undefined}>
          {f === file || (kindOf(f.name) === 'image' && f.size <= AHEAD_LIMIT) ? <Preview id={id} file={f} /> : <Waiting name={f.name} />}
        </div>
      ))}
    </div>
  );
}

/** How far a slide is from the middle, as laid out: widths are rarely whole pixels. */
const offset = (box: Element, slide: number) => (box.children[slide]?.getBoundingClientRect().left ?? 0) - box.getBoundingClientRect().left;

function Waiting({ name }: { name: string }) {
  return (
    <div className="empty dim">
      <Icon name={kindOf(name)} size={44} />
    </div>
  );
}
