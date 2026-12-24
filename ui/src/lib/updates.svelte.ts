// SPDX-License-Identifier: MIT OR Apache-2.0
import { checkForUpdates, errorMessage, installUpdate } from './ipc';

// The startup check and any download outlive the About panel.
interface UpdateState {
  checking: boolean;
  installing: boolean;
  version: string | null;
  percent: number | null;
  error: string | null;
}

export const updates = $state<UpdateState>({
  checking: false,
  installing: false,
  version: null,
  percent: null,
  error: null,
});

export async function checkUpdates() {
  if (updates.checking || updates.installing) return;
  updates.checking = true;
  updates.error = null;
  try {
    updates.version = await checkForUpdates();
  } catch (reason) {
    updates.version = null;
    updates.error = errorMessage(reason);
  } finally {
    updates.checking = false;
  }
}

export async function installAndRestart(save: () => Promise<void>) {
  if (!updates.version || updates.checking || updates.installing) return;
  updates.installing = true;
  updates.percent = null;
  try {
    await save();
    await installUpdate(updates.version, (percent) => {
      updates.percent = percent;
    });
  } catch (reason) {
    updates.installing = false;
    updates.version = null;
    updates.error = errorMessage(reason);
  }
}
