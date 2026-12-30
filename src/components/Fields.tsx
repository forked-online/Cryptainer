import { useId, useState, type ReactNode } from 'react';
import { bytes } from '../lib/format';
import { kindOf, strength, STRENGTHS } from '../lib/files';
import type { Picked } from '../types';
import { Icon } from './Icon';

interface TextProps {
  label: string;
  value: string;
  onChange: (value: string) => void;
  hint?: ReactNode;
  error?: string | null;
  autoFocus?: boolean;
  maxLength?: number;
  optional?: boolean;
}

export function TextField({ label, value, onChange, hint, error, autoFocus, maxLength, optional }: TextProps) {
  const id = useId();
  return (
    <div className="field">
      <label htmlFor={id}>
        {label} {optional && <span className="dim">(optional)</span>}
      </label>
      <input
        id={id}
        className="input"
        value={value}
        maxLength={maxLength}
        autoFocus={autoFocus}
        data-autofocus={autoFocus}
        autoComplete="off"
        onChange={(e) => onChange(e.target.value)}
        aria-invalid={!!error}
        aria-describedby={`${id}-note`}
      />
      <Note id={`${id}-note`} hint={hint} error={error} />
    </div>
  );
}

export function PasswordField({ label, value, onChange, hint, error, autoFocus, meter }: TextProps & { meter?: boolean }) {
  const id = useId();
  const [shown, setShown] = useState(false);
  const score = strength(value);
  return (
    <div className="field">
      <label htmlFor={id}>{label}</label>
      <div className="input-row">
        <input
          id={id}
          className="input"
          type={shown ? 'text' : 'password'}
          value={value}
          autoFocus={autoFocus}
          data-autofocus={autoFocus}
          autoComplete="off"
          autoCapitalize="none"
          autoCorrect="off"
          spellCheck={false}
          onChange={(e) => onChange(e.target.value)}
          aria-invalid={!!error}
          aria-describedby={`${id}-note`}
        />
        <button type="button" className="icon-button" onClick={() => setShown(!shown)} aria-label={shown ? 'Hide password' : 'Show password'}>
          <Icon name={shown ? 'hide' : 'eye'} />
        </button>
      </div>
      {meter && value && (
        <div className="meter" data-score={score}>
          <span aria-hidden="true">
            {[1, 2, 3, 4].map((i) => (
              <i key={i} className={i <= score ? 'on' : ''} />
            ))}
          </span>
          <small>{STRENGTHS[score]}</small>
        </div>
      )}
      <Note id={`${id}-note`} hint={hint} error={error} />
    </div>
  );
}

function Note({ id, hint, error }: { id: string; hint?: ReactNode; error?: string | null }) {
  return (
    <div id={id} className="note" aria-live="polite">
      {error ? <span className="bad">{error}</span> : hint && <span className="dim">{hint}</span>}
    </div>
  );
}

export function PickedList({ files, onRemove }: { files: Picked[]; onRemove: (path: string) => void }) {
  return (
    <ul className="picked">
      {files.map((f) => (
        <li key={f.path}>
          <Icon name={kindOf(f.name)} />
          <span className="cut">{f.name}</span>
          <small className="dim">{f.size === null ? 'Size not known' : bytes(f.size)}</small>
          <button type="button" className="icon-button" aria-label={`Remove ${f.name}`} onClick={() => onRemove(f.path)}>
            <Icon name="close" size={16} />
          </button>
        </li>
      ))}
    </ul>
  );
}

/** Add to a list, leaving out files that are already in it. */
export function merge(files: Picked[], more: Picked[]): Picked[] {
  const seen = new Set(files.map((f) => f.path));
  return [...files, ...more.filter((f) => !seen.has(f.path) && seen.add(f.path))];
}
