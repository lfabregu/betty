// What the interface shows, refreshed from the engine after every action.
// Selection and focus are view state; everything else comes from the engine.
import { run, type MediaFile, type Plan, type ScanResult, type StructureState } from './engine';
import { clearThumbs } from './thumbs';
import { clearPlayback } from './player';
import { forgetCopy } from './copy.svelte';

export const session = $state({
  scan: null as ScanResult | null,
  model: { structure: { folders: [] }, moments: [], counts: {}, canUndo: false, canRedo: false } as StructureState,
  files: [] as MediaFile[],
  plan: null as Plan | null,
  project: '',
  work: '',
  backup: '',
  /** Ticked files (keys): what gets copied. None: the whole card. */
  selected: new Set<string>(),
  /** Files being dragged onto a moment. */
  dragged: [] as string[],
  /** File shown in the viewer. */
  focus: null as string | null,
  /** One sub-folder per camera in each folder. */
  byCamera: true,
  /** Kinds of media to copy. */
  kinds: { photo: true, video: true, audio: true, sidecars: true },
});

/** Sorting options; the base folder names follow the language. */
export async function setOptions(lang: string) {
  forgetCopy();
  session.model = await run<StructureState>('options.set', { byCamera: session.byCamera, lang, ...session.kinds });
  await refresh();
}

export async function refresh() {
  const s = session;
  if (!s.scan) return;
  const [files] = await Promise.all([run<MediaFile[]>('files.list'), refreshPlan()]);
  s.files = files;
}

/** What a copy started now would take. */
export const copyArgs = () => ({
  project: session.project,
  dests: [session.work, session.backup].filter(Boolean),
  only: session.selected.size ? withPairs(session.selected) : null,
});

let asked = 0;
export async function refreshPlan(): Promise<Plan | null> {
  if (!session.scan) return null;
  const mine = ++asked;
  const plan = await run<Plan>('copy.plan', copyArgs());
  // Ticking fast: only the latest answer counts.
  if (mine === asked && session.scan) session.plan = plan;
  return plan;
}

async function structureCommand(name: string, args: unknown = null) {
  forgetCopy();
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
  forgetCopy();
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
  forgetCopy();
  session.files = [];
  session.plan = null;
  session.selected = new Set();
  session.focus = null;
}

/** Keys are paths on the card: another card may reuse them. */
function forgetMedia() {
  clearThumbs();
  clearPlayback();
}

/** Opens a drive or folder as the source (also from the menu bar icon). */
export async function openSource(path: string) {
  if (session.scan?.root === path) return;
  await setScan(await run<ScanResult>('card.scan', { path }));
}

/** A click on empty space (not on a tile or a control) clears the selection. */
export function clearOnEmpty(e: MouseEvent) {
  if ((e.target as HTMLElement).closest('.tile, button, input, a, [role="menu"]')) return;
  session.selected = new Set();
}

/** A click shows the file. ⌘-click ticks it, ⇧-click ticks everything
 *  from the file shown to this one, over an ordered list of keys. */
export function select(key: string, e: MouseEvent, order: string[]) {
  if (e.shiftKey) {
    const a = Math.max(0, order.indexOf(session.focus ?? key));
    const b = order.indexOf(key);
    const [lo, hi] = a < b ? [a, b] : [b, a];
    session.selected = new Set([...session.selected, ...order.slice(lo, hi + 1)]);
  } else if (e.metaKey || e.ctrlKey) {
    toggle([key]);
  }
  session.focus = key;
}

/** Ticks files, or unticks them when they all are. */
export function toggle(keys: string[]) {
  const sel = new Set(session.selected);
  const on = !keys.every((k) => sel.has(k));
  for (const k of keys) on ? sel.add(k) : sel.delete(k);
  session.selected = sel;
}

/** How much of a group is ticked. */
export function ticked(keys: string[]) {
  let n = 0;
  for (const k of keys) if (session.selected.has(k)) n++;
  return { on: n > 0 && n === keys.length, some: n > 0 && n < keys.length };
}

/** Dragging a ticked file drags every ticked one; else just this one. */
export function startDrag(e: DragEvent, key: string) {
  session.dragged = session.selected.has(key) ? [...session.selected] : [key];
  e.dataTransfer?.setData('text/plain', 'betty-files');
  if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move';
}

/** Files dropped on a moment. They are done: unticked, ready for the next. */
export async function dropInto(moment: string) {
  const files = session.dragged;
  session.dragged = [];
  if (!files.length) return;
  await assign(files, moment);
  untick(files);
}

export function untick(keys: Iterable<string>) {
  const sel = new Set(session.selected);
  for (const k of keys) sel.delete(k);
  session.selected = sel;
}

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
