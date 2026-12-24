// SPDX-License-Identifier: MIT OR Apache-2.0
import { invoke } from '@tauri-apps/api/core';
import { SvelteMap } from 'svelte/reactivity';
import { read, write } from './discoveryCache';
import type { TitleInfo } from './discovery';
interface Scores {
  doubanId?: string | null;
  douban: number | null;
  season: number | null;
  tomatoes: number | null;
  a24: boolean;
}
export const ratings = new SvelteMap<string, Scores>();
// Nonreactive bookkeeping; mounting another score strip must not restart the batch.
// eslint-disable-next-line svelte/prefer-svelte-reactivity
const pending = new Set<string>();
const queue: string[] = [];
let running = false;
async function flush() {
  while (queue.length) {
    const ids = queue.splice(0, 12);
    try {
      const data = await invoke<Record<string, Scores> | null>('title_ratings', { ids });
      for (const id of ids) {
        const next = data?.[id];
        if (!next) continue;
        const prev = ratings.get(id);
        const value = {
          ...next,
          a24: next.a24 || !!prev?.a24,
          doubanId: next.doubanId ?? prev?.doubanId ?? null,
          douban: next.douban ?? prev?.douban ?? null,
          season: next.douban == null ? (prev?.season ?? null) : next.season,
          tomatoes: next.tomatoes ?? prev?.tomatoes ?? null,
        };
        ratings.set(id, value);
        void write('matches', 'scores:' + id, { at: Date.now(), value });
      }
    } catch {
      /* Missing providers never block a title or replace known scores. */
    } finally {
      for (const id of ids) pending.delete(id);
    }
  }
  running = false;
}
export async function fetchScores(info: TitleInfo) {
  const id = info.id;
  if (info.restricted || !/^tt\d{5,12}$/.test(id) || pending.has(id)) return;
  pending.add(id);
  const saved = await read<{ at: number; value: Scores }>('matches', 'scores:' + id);
  if (saved && Date.now() >= saved.at) {
    if (!ratings.has(id)) ratings.set(id, saved.value);
    if (
      saved.value.doubanId !== undefined &&
      Date.now() - saved.at <
        (saved.value.douban != null && saved.value.tomatoes != null ? 86400000 : 6 * 3600000)
    ) {
      pending.delete(id);
      return;
    }
  }
  queue.push(id);
  if (!running) {
    running = true;
    setTimeout(() => {
      void flush();
    }, 350);
  }
}
