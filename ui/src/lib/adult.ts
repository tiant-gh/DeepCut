// SPDX-License-Identifier: MIT OR Apache-2.0
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { verification, windows } from './platform';
import { shelf } from './shelf.svelte';

let generation = 0;
let apply: ((enabled: boolean) => void) | undefined;

function hide() {
  generation++;
  apply?.(false);
}

export function lockAdult() {
  hide();
  void invoke('lock_adult_content').catch(() => undefined);
}

// Only the reply to our current native prompt can grant access. Events can only lock.
export function followAdultLock(setVisibility: (enabled: boolean) => void) {
  let disposed = false;
  const subscription = listen('adult-content-locked', hide)
    .then((unsubscribe) => {
      if (!disposed) apply = setVisibility;
      return unsubscribe;
    })
    .catch(() => undefined);
  function blur() {
    if (shelf.allow) lockAdult();
  }
  function visibility() {
    if (document.hidden) lockAdult();
  }
  window.addEventListener('blur', blur);
  document.addEventListener('visibilitychange', visibility);
  return () => {
    disposed = true;
    window.removeEventListener('blur', blur);
    document.removeEventListener('visibilitychange', visibility);
    lockAdult();
    apply = undefined;
    void subscription.then((off) => off?.());
  };
}

export async function unlockAdult(): Promise<string> {
  if (!apply) return 'Couldn’t connect to ' + verification + '. Reopen DeepCut and try again.';
  const request = ++generation;
  const status = await invoke<string>('unlock_adult_content').catch(() => 'failed');
  if (request !== generation) return '';
  if (status === 'unlocked') {
    // Give the system sheet a moment to return focus to the webview.
    if (!document.hasFocus()) await new Promise((resolve) => setTimeout(resolve, 450));
    if (request !== generation) return '';
    if (document.hidden || !document.hasFocus()) lockAdult();
    else apply(true);
    return '';
  }
  if (status === 'cancelled') return '';
  if (windows) {
    if (status === 'unavailable')
      return 'Set up Windows Hello under Settings → Accounts → Sign-in options.';
    if (status === 'lockedOut') return 'Windows Hello is locked. Unlock your PC, then try again.';
    return 'Windows Hello couldn’t verify you. Try again.';
  }
  if (status === 'lockedOut') return 'Touch ID is locked. Unlock your Mac, then try again.';
  if (status === 'unavailable')
    return 'Touch ID is unavailable. Check Touch ID in System Settings.';
  return 'Touch ID couldn’t verify your fingerprint. Try again.';
}
