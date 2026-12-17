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
export type ScanResult = { root: string; card: string | null; totals: MediaTotals; files: number; project: string };
export type Folder = { id: number; name: string; parent: number | null; rule: { type: string } };
export type StructureState = { structure: { folders: Folder[] }; canUndo: boolean; canRedo: boolean };

export type PlanFile = { source: string; dest: string; size: number; kind: string; modified: number | null };
export type Plan = { project: string; count: number; bytes: number; files: PlanFile[]; skipped: number };
