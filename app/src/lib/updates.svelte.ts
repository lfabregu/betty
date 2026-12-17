// Updates are offered, never forced: Betty checks at launch and shows a
// discreet button; the user decides when to install.
import { check, type Update } from '@tauri-apps/plugin-updater';
import { relaunch } from '@tauri-apps/plugin-process';

export const updates = $state<{ available: Update | null; busy: boolean; checked: boolean }>({
  available: null,
  busy: false,
  checked: false,
});

export async function checkForUpdate(): Promise<Update | null> {
  try {
    updates.available = await check();
  } catch {
    updates.available = null; // offline or no release yet: stay quiet
  }
  updates.checked = true;
  return updates.available;
}

export async function installUpdate() {
  if (!updates.available) return;
  updates.busy = true;
  try {
    await updates.available.downloadAndInstall();
    await relaunch();
  } finally {
    updates.busy = false;
  }
}
