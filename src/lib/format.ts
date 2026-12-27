export function bytes(n: number): string {
  if (n < 1000) return `${n} B`;
  const units = ['KB', 'MB', 'GB', 'TB'];
  let value = n / 1024;
  let i = 0;
  while (value >= 999.5 && i < units.length - 1) {
    value /= 1024;
    i++;
  }
  return `${value < 10 ? value.toFixed(1).replace('.0', '') : Math.round(value)} ${units[i]}`;
}

export function count(n: number, one: string, many = `${one}s`): string {
  return `${n.toLocaleString()} ${n === 1 ? one : many}`;
}

/** A rounded length of time: precise numbers would claim too much. */
export function duration(seconds: number): string {
  if (seconds < 5) return 'a few seconds';
  if (seconds < 55) return `${Math.ceil(seconds / 5) * 5} seconds`;
  if (seconds < 3570) return count(Math.max(1, Math.round(seconds / 60)), 'minute');
  const h = Math.floor(seconds / 3600);
  const m = Math.round((seconds % 3600) / 300) * 5;
  return m === 0 || m === 60 ? count(m ? h + 1 : h, 'hour') : `${count(h, 'hour')} ${m} minutes`;
}

/** How long something took, as measured. */
export function took(seconds: number): string {
  return seconds < 60 ? count(Math.max(1, Math.round(seconds)), 'second') : duration(seconds);
}

export function date(iso: string): string {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? 'Unknown date' : d.toLocaleDateString(undefined, { dateStyle: 'medium' });
}

export function dateTime(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return 'Unknown time';
  return d.toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });
}

export function tagList(tags: string | null): string[] {
  return [...new Set((tags ?? '').split(',').map((t) => t.trim()).filter(Boolean))];
}
