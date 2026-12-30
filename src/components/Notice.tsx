import { useEffect } from 'react';
import { useApp } from '../store';
import { Icon } from './Icon';

/** Shown in the open dialog if there is one: everything behind it is out of reach. */
export function Notice() {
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
