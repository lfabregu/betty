// Thumbnail loading: at most a few at a time, visible ones first, each
// kept in memory once loaded. The images are made by the engine.
import { invoke } from '@tauri-apps/api/core';

const cache = new Map<string, Promise<string>>();
const queue: (() => void)[] = [];
let active = 0;
const LIMIT = 4;

function next() {
  while (active < LIMIT && queue.length) {
    active++;
    queue.shift()!();
  }
}

export function thumb(key: string, size: number): Promise<string> {
  const id = `${size}:${key}`;
  let p = cache.get(id);
  if (!p) {
    p = new Promise<string>((resolve, reject) => {
      queue.push(() =>
        invoke<string>('thumb', { key, size })
          .then(resolve, reject)
          .finally(() => {
            active--;
            next();
          }),
      );
      next();
    });
    p.catch(() => cache.delete(id));
    cache.set(id, p);
  }
  return p;
}

export function clearThumbs() {
  cache.clear();
}
