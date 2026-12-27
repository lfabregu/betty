// The only bridge to the engine. The interface calls named commands and
// renders what comes back; it holds no business logic of its own.
import { invoke } from '@tauri-apps/api/core';

export function run<T = unknown>(name: string, args: unknown = null): Promise<T> {
  return invoke<T>('run', { name, args });
}

export type MediaTotals = {
  photos: number; videos: number; audio: number; sidecars: number; other: number; bytes: number;
};
export type Volume = { path: string; name: string; card: string | null };
export type ScanResult = { root: string; card: string | null; totals: MediaTotals; files: number };
export type Rule = { type: 'fixed' | 'manual' | 'match' | 'splitBy'; by?: string; kind?: string; format?: string };
export type Folder = { id: number; name: string; parent: number | null; rule: Rule };
export type StructureState = {
  structure: { folders: Folder[] };
  moments: string[];
  counts: Record<string, number>;
  canUndo: boolean;
  canRedo: boolean;
  options?: { byCamera: boolean; lang: string };
  structureSorts?: boolean;
  addTo?: { name: string; root: string; moments: number; cards: number } | null;
};
export type MediaFile = {
  key: string; name: string; ext: string; kind: 'photo' | 'video' | 'audio'; size: number;
  modified: number | null; excluded: boolean; moment: string | null; dest: string; sidecars: number;
  rawOf: string | null; camera: string | null;
};
export type Group = { start: number; end: number; files: string[] };

export type PlanFile = { source: string; dest: string; size: number; kind: string; modified: number | null };
export type Plan = { project: string; folder: string; unplaced: number; left: number; resume: boolean; last: { folder: string; done: boolean; added: boolean } | null; count: number; bytes: number; files: PlanFile[]; skipped: number; excluded: number };
