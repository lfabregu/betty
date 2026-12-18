// What the interface shows, refreshed from the engine after every action.
// Selection and focus are view state; everything else comes from the engine.
import { run, type MediaFile, type Plan, type ScanResult, type StructureState } from './engine';
import { clearThumbs } from './thumbs';
import { clearPlayback } from './player';

export const session = $state({
  scan: null as ScanResult | null,
  model: { structure: { folders: [] }, moments: [], counts: {}, canUndo: false, canRedo: false } as StructureState,
  files: [] as MediaFile[],
  plan: null as Plan | null,
  project: '',
  work: '',
  backup: '',
  /** Selected files (keys). */
  selected: new Set<string>(),
  /** File shown in the viewer. */
  focus: null as string | null,
  /** One sub-folder per camera in each folder. */
  byCamera: true,
  /** Kinds of media to copy. */
  kinds: { photo: true, video: true, audio: true, sidecars: true },
});

/** Sorting options; the base folder names follow the language. */
export async function setOptions(lang: string) {
  session.model = await run<StructureState>('options.set', { byCamera: session.byCamera, lang, ...session.kinds });
  await refresh();
}

export async function refresh() {
  const s = session;
  if (!s.scan) return;
  const [files, plan] = await Promise.all([
    run<MediaFile[]>('files.list'),
    run<Plan>('copy.plan', { project: s.project, dests: [s.work, s.backup].filter(Boolean) }),
  ]);
  s.files = files;
  s.plan = plan;
}

async function structureCommand(name: string, args: unknown = null) {
  session.model = await run<StructureState>(name, args);
  await refresh();
}

export const apply = (op: Record<string, unknown>) => structureCommand('structure.apply', op);
export const undo = () => structureCommand('structure.undo');
export const redo = () => structureCommand('structure.redo');
export const clear = () => structureCommand('structure.clear');
export const loadStructure = () => structureCommand('structure.get');
/** "Add to dérush…": this card goes into an existing dérush. */
export const openDerush = (path: string) => structureCommand('derush.open', { path });
export const closeDerush = () => structureCommand('derush.close');
/** Re-sort the card from one rush whose moment is known (none: by order). */
export const anchor = (file: string | null, moment: string | null) => structureCommand('derush.anchor', { file, moment });

export async function setScan(scan: ScanResult) {
  forgetMedia();
  session.scan = scan;
  session.project = '';
  session.selected = new Set();
  session.focus = null;
  await loadStructure();
  session.focus = session.files.find((f) => !f.rawOf)?.key ?? null;
}

/** The source is gone (ejected): back to the empty screen. */
export function clearSource() {
  forgetMedia();
  session.scan = null;
  session.files = [];
  session.plan = null;
  session.selected = new Set();
  session.focus = null;
}

/** Opens a drive or folder as the source (also from the menu bar icon). */
/** Keys are paths on the card: another card may reuse them. */
function forgetMedia() {
  clearThumbs();
  clearPlayback();
}

export async function openSource(path: string) {
  if (session.scan?.root === path) return;
  await setScan(await run<ScanResult>('card.scan', { path }));
}

/** A click on empty space (not on a tile or a control) clears the selection. */
export function clearOnEmpty(e: MouseEvent) {
  if ((e.target as HTMLElement).closest('.tile, button, input, a, [role="menu"]')) return;
  session.selected = new Set();
}

/** Click, ⌘-click and ⇧-click selection over an ordered list of keys. */
export function select(key: string, e: MouseEvent, order: string[]) {
  const sel = new Set(session.selected);
  if (e.shiftKey && session.focus) {
    const a = order.indexOf(session.focus);
    const b = order.indexOf(key);
    const [lo, hi] = a < b ? [a, b] : [b, a];
    for (const k of order.slice(lo, hi + 1)) sel.add(k);
  } else if (e.metaKey || e.ctrlKey) {
    if (sel.has(key)) sel.delete(key);
    else sel.add(key);
  } else {
    sel.clear();
    sel.add(key);
  }
  session.selected = sel;
  session.focus = key;
}

export const selectedKeys = () => [...session.selected];

/** Keys plus the JPEG twin of each RAW (one shot, one tile). */
export function withPairs(keys: Iterable<string>): string[] {
  const set = new Set(keys);
  for (const f of session.files) if (f.rawOf && set.has(f.rawOf)) set.add(f.key);
  return [...set];
}

export const include = (keys: Iterable<string>, on: boolean) =>
  apply({ op: 'include', files: withPairs(keys), include: on });

export const assign = (keys: Iterable<string>, moment: string | null) =>
  apply({ op: 'assign', files: withPairs(keys), moment });

export const addMoment = (name: string, keys: Iterable<string> = []) =>
  apply({ op: 'addMoment', name, files: withPairs(keys) });

/** One tile per shot: a JPEG whose RAW is on the card is shown with it. */
export function tiles(files: typeof session.files) {
  const twins = new Set(files.filter((f) => f.rawOf).map((f) => f.rawOf));
  return files
    .filter((f) => !f.rawOf)
    .map((f) => ({ ...f, badge: twins.has(f.key) ? `${f.ext}+JPG` : f.ext }));
}
export type Tile = ReturnType<typeof tiles>[number];
