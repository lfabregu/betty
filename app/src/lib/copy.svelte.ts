// Copy session as seen by the interface: start, cancel, and the events
// the shell streams back. The copy itself runs in the engine.
import { invoke } from '@tauri-apps/api/core';
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow';
import type { Plan } from './engine';

// Copy events go to the window that started the copy only.
const listen = getCurrentWebviewWindow().listen.bind(getCurrentWebviewWindow());

export type Progress = {
  filesDone: number; filesTotal: number; bytesDone: number; bytesTotal: number;
  workDone: number; workTotal: number; current: string; phase: 'copy' | 'verify';
};
export type Failure = { file: string; dest: string; error: string };
export type Report = {
  files: number; bytes: number; copied: number; skipped: number; renamed: number;
  failed: Failure[]; cancelled: boolean; seconds: number; reports: string[];
};

export const copy = $state({
  running: false,
  progress: null as Progress | null,
  report: null as Report | null,
  /** The plan this copy started with: its progress and report are about it. */
  plan: null as Plan | null,
  error: '' as string,
  startedAt: 0,
});

listen<Progress>('copy-progress', (e) => (copy.progress = e.payload));
listen<Report>('copy-done', (e) => {
  copy.report = e.payload;
  copy.running = false;
});
listen<string>('copy-error', (e) => {
  copy.error = e.payload;
  copy.running = false;
});

/** The last copy's result no longer matches what is on screen. */
export function forgetCopy() {
  if (copy.running) return;
  copy.report = copy.progress = copy.plan = null;
  copy.error = '';
}

export async function startCopy(args: { project: string; dests: string[]; only?: string[] | null; replace?: boolean }, plan: Plan | null) {
  copy.plan = plan;
  copy.report = null;
  copy.error = '';
  copy.progress = null;
  copy.running = true;
  copy.startedAt = performance.now();
  try {
    await invoke('copy_start', { args });
  } catch (e) {
    copy.running = false;
    copy.error = String(e);
  }
}

export const cancelCopy = () => invoke('copy_cancel');
