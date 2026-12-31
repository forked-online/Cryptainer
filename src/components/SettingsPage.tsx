import type { ReactNode } from 'react';
import { ipc } from '../ipc';
import { AUTO_LOCK, canHide, THEMES, useSettings, type Settings, type Theme } from '../settings';
import { useApp } from '../store';
import { LEVELS } from '../types';
import { PageHeader } from './Activity';

function Row({ label, note, children }: { label: string; note?: string; children: ReactNode }) {
  return (
    <label className="setting">
      <span className="grow">
        {label}
        {note && <small className="dim">{note}</small>}
      </span>
      {children}
    </label>
  );
}

export function SettingsPage() {
  const { go, about, exposed, fail, say } = useApp();
  const settings = useSettings();
  const platform = about?.platform;
  const change = (choice: Partial<Settings>) => {
    if (!settings.set(choice)) say('This choice couldn’t be saved. It lasts until you close Cryptainer.', true);
  };
  // The switch moves only once the window is protected, or no longer is.
  const hide = async (on: boolean) => {
    if (!(await ipc.hideFromScreenshots(on))) return say('Screenshot protection couldn’t be changed.', true);
    useApp.setState({ exposed: false });
    change({ hideFromScreenshots: on });
  };
  return (
    <>
      <PageHeader title="Settings" onBack={() => go('home')} />
      <div className="scroll page">
        <Row label="Theme">
          <select value={settings.theme} onChange={(e) => change({ theme: e.target.value as Theme })}>
            {Object.entries(THEMES).map(([value, label]) => (
              <option key={value} value={value}>
                {label}
              </option>
            ))}
          </select>
        </Row>
        <Row label="Lock everything after" note="Counts time without using Cryptainer. A running job still finishes.">
          <select
            value={String(settings.autoLockTimeout)}
            onChange={(e) => {
              const ms = e.target.value === 'null' ? null : Number(e.target.value);
              change({ autoLockTimeout: ms });
              ipc.autoLock(ms).catch(fail);
            }}
          >
            {AUTO_LOCK.map(([ms, label]) => (
              <option key={label} value={String(ms)}>
                {label}
              </option>
            ))}
          </select>
        </Row>
        <Row label="Protection for new containers" note={LEVELS[settings.defaultPreset].note}>
          <select value={settings.defaultPreset} onChange={(e) => change({ defaultPreset: Number(e.target.value) })}>
            {LEVELS.map((l, i) => (
              <option key={l.name} value={i}>
                {l.name}
              </option>
            ))}
          </select>
        </Row>
        {canHide(platform) ? (
          <Row label="Hide from screenshots" note="Also hides Cryptainer in the list of recent apps.">
            <input
              type="checkbox"
              role="switch"
              checked={settings.hideFromScreenshots && !exposed}
              onChange={(e) => void hide(e.target.checked).catch(fail)}
            />
          </Row>
        ) : (
          <div className="setting">
            <span className="grow">
              Hide from screenshots
              <small className="dim">{platform === 'macos' ? 'macOS' : 'Linux'} has no reliable way to do this.</small>
            </span>
            <span className="dim">Not available</span>
          </div>
        )}
        <section className="about">
          <h2>About</h2>
          <p>
            Cryptainer {about?.version}, by VIXYZ
            <br />
            <span className="dim">forked.online, vixyz@forked.online</span>
          </p>
          <p className="dim">
            Works entirely on this device: no account, no network. Containers use AES-256-GCM, with keys made from your password by Argon2id.
          </p>
        </section>
      </div>
    </>
  );
}
