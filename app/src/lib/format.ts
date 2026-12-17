export function bytes(n: number): string {
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let i = 0;
  while (n >= 1000 && i < units.length - 1) { n /= 1000; i++; }
  return `${n.toFixed(i < 2 ? 0 : 1)} ${units[i]}`;
}

export function duration(s: number): string {
  if (!isFinite(s) || s < 0) return '–';
  const m = Math.floor(s / 60);
  const sec = Math.round(s % 60);
  return m ? `${m} min ${String(sec).padStart(2, '0')} s` : `${sec} s`;
}

/** Smallest and largest of a list in one pass (no spread: safe on 100k+ items). */
export function range(xs: Iterable<number>): [number, number] | null {
  let lo = Infinity;
  let hi = -Infinity;
  for (const x of xs) {
    if (x < lo) lo = x;
    if (x > hi) hi = x;
  }
  return lo === Infinity ? null : [lo, hi];
}
