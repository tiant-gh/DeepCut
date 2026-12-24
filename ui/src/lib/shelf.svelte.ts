// SPDX-License-Identifier: MIT OR Apache-2.0
import type { SubtitleCues } from './subtitles';
import type { Timing } from './subtitleSync';
import { invoke } from '@tauri-apps/api/core';
import {
  catalogQuery,
  filmFor,
  adultLabel,
  aliases,
  mediaKey,
  type Labels,
  type Media,
} from './collection';
import type { SearchResultDto } from './ipc';
function read<T>(key: string, empty: T): T {
  try {
    return (JSON.parse(localStorage.getItem(key) ?? 'null') as T | null) ?? empty;
  } catch {
    return empty;
  }
}
function persist(key: string, value: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
    return true;
  } catch {
    window.dispatchEvent(new Event('drift-storage-error'));
    return false;
  }
}
export type Theme = 'light' | 'dark';
export const backgroundDefaults = { dark: '#101012', light: '#f4f4f6' };
function savedColor(mode: Theme) {
  const value = read<string>('deepcut.background.' + mode, '');
  return /^#[0-9a-f]{6}$/i.test(value) ? value : '';
}
export const appearance = $state({
  theme: read<string>('deepcut.theme', 'dark') === 'light' ? ('light' as const) : ('dark' as const),
  colors: { light: savedColor('light'), dark: savedColor('dark') },
});

export function applyAppearance() {
  const root = document.documentElement;
  const mode = appearance.theme;
  root.dataset.theme = mode;
  const color = appearance.colors[mode];
  if (color) root.style.setProperty('--canvas', color);
  else root.style.removeProperty('--canvas');
  root.toggleAttribute('data-custom-color', !!color);
}

export function changeTheme(theme: Theme) {
  appearance.theme = theme;
  applyAppearance();
  persist('deepcut.theme', theme);
}

// Preserve the chosen color exactly. Select contrasting controls for the canvas,
// leaving the other appearance's color available when the user switches back.
export function changeBackground(color: string) {
  if (color && !/^#[0-9a-f]{6}$/i.test(color)) return;
  if (color) {
    const channel = (at: number) => {
      const n = parseInt(color.slice(at, at + 2), 16) / 255;
      return n <= 0.04045 ? n / 12.92 : ((n + 0.055) / 1.055) ** 2.4;
    };
    const luminance = 0.2126 * channel(1) + 0.7152 * channel(3) + 0.0722 * channel(5);
    appearance.theme = luminance > 0.18 ? 'light' : 'dark';
  }
  const mode = appearance.theme;
  appearance.colors[mode] = color === backgroundDefaults[mode] ? '' : color;
  persist('deepcut.background.' + mode, appearance.colors[mode]);
  changeTheme(mode);
}

export const shelf = $state({
  allow: false,
  labels: read<Labels>('drift.labels', {}),
  posters: read<boolean>('drift.posters', true),
  revision: 0,
});
export function flag(item: Media, adult: boolean) {
  const next = { ...shelf.labels };
  for (const key of aliases(item)) next[key] = adult;
  shelf.labels = next;
  persist('drift.labels', next);
}
export function isAdult(item: Media) {
  return adultLabel(item, shelf.labels);
}
export function visible(item: Media) {
  return shelf.allow || !isAdult(item);
}
export function usePosters(value: boolean) {
  if (persist('drift.posters', value)) {
    tried.clear();
    shelf.posters = value;
  }
}
// Bookkeeping only; changing the deduplication set must not trigger new lookups.
// eslint-disable-next-line svelte/prefer-svelte-reactivity
const tried = new Set<string>();
let lookups = Promise.resolve();
export function fetchPoster(item: Media, manual = false): Promise<boolean> {
  const meta = catalogQuery(item);
  if (!meta || isAdult(item)) return Promise.resolve(false);
  const key = mediaKey(item);
  if (!manual && (!shelf.posters || tried.has(key) || filmFor(item))) return Promise.resolve(false);
  tried.add(key);
  const lookup = async () => {
    if (!manual && (await loadArt(item, true))) return false;
    if ((!manual && !shelf.posters) || isAdult(item) || !tried.has(key)) return false;
    try {
      const cover = await invoke<string | null>('find_poster', {
        title: meta.title,
        year: meta.year,
        tv: meta.tv,
      });
      if (!cover || isAdult(item) || !tried.has(key) || (!manual && !shelf.posters)) return false;
      return await saveArt(item, cover, manual, true);
    } catch {
      return false;
    }
  };
  const result = manual ? lookup() : lookups.then(lookup);
  if (!manual) lookups = result.then(() => undefined);
  return result;
}
export function rememberResult(r: SearchResultDto, cover?: string): Media {
  const item = { source: r.link, title: r.title, infoHash: r.infoHash };
  if (r.adult || isAdult(item)) flag(item, true);
  if (cover) void saveArt(item, cover);
  return item;
}
let opening: Promise<IDBDatabase> | undefined;
function database() {
  opening ??= new Promise<IDBDatabase>((resolve, reject) => {
    const request = indexedDB.open('drift-covers', 1);
    request.onupgradeneeded = () => request.result.createObjectStore('frames');
    request.onerror = () => {
      reject(request.error ?? new Error('Artwork unavailable'));
    };
    request.onsuccess = () => {
      resolve(request.result);
    };
  });
  return opening;
}
export async function imageCopy(file: File, maxEdge: number) {
  if (file.size > 18000000 || !['image/jpeg', 'image/png', 'image/webp'].includes(file.type))
    throw new Error('Unsupported image');
  const url = URL.createObjectURL(file);
  try {
    const image = new Image();
    image.src = url;
    await image.decode();
    const scale = Math.min(1, maxEdge / Math.max(image.naturalWidth, image.naturalHeight));
    const canvas = document.createElement('canvas');
    canvas.width = Math.max(1, Math.round(image.naturalWidth * scale));
    canvas.height = Math.max(1, Math.round(image.naturalHeight * scale));
    const ctx = canvas.getContext('2d');
    if (!ctx) throw new Error('Image conversion unavailable');
    ctx.drawImage(image, 0, 0, canvas.width, canvas.height);
    const data = canvas.toDataURL('image/jpeg', 0.86);
    if (!data.startsWith('data:image/jpeg;base64,')) throw new Error('Image conversion failed');
    return data;
  } finally {
    URL.revokeObjectURL(url);
  }
}

export async function loadArt(item: Media, coversOnly = false): Promise<string | null> {
  try {
    const db = await database();
    const keys = [
      mediaKey(item),
      mediaKey({ ...item, fileIndex: null }),
      mediaKey({ ...item, fileIndex: null, infoHash: null }),
    ];
    const unique = keys.filter((k, i) => keys.indexOf(k) === i);
    for (const key of [
      ...unique.map((k) => k + ':chosen'),
      ...unique.map((k) => k + ':poster'),
      ...(coversOnly ? [] : unique),
    ]) {
      const data = await new Promise<unknown>((resolve, reject) => {
        const q = db.transaction('frames').objectStore('frames').get(key);
        q.onsuccess = () => {
          resolve(q.result);
        };
        q.onerror = () => {
          reject(q.error ?? new Error('Cover unavailable'));
        };
      });
      if (typeof data === 'string' && data.startsWith('data:image/')) return data;
    }
  } catch {
    /* The local fallback remains available. */
  }
  return null;
}
export async function saveArt(
  item: Media,
  data: string,
  manual = false,
  poster = false,
): Promise<boolean> {
  try {
    if (!manual && filmFor(item)) return true;
    if (!data.startsWith('data:image/') || data.length > 1800000) return false;
    const db = await database();
    const tx = db.transaction('frames', 'readwrite');
    const frames = tx.objectStore('frames');
    const key = mediaKey(item);
    if (manual) frames.put(data, key + ':chosen');
    else if (poster) frames.put(data, key + ':poster');
    else {
      const q = frames.get(key);
      q.onsuccess = () => {
        if (!q.result) frames.put(data, key);
      };
    }
    await new Promise<void>((resolve, reject) => {
      tx.oncomplete = () => {
        resolve();
      };
      tx.onabort = () => {
        reject(tx.error ?? new Error('Unable to save cover'));
      };
    });
    shelf.revision++;
    return true;
  } catch {
    return false;
  }
}
export async function forgetArt(items: Media[]) {
  try {
    const db = await database();
    const tx = db.transaction('frames', 'readwrite');
    for (const item of items) tried.delete(mediaKey(item));
    for (const item of items)
      for (const key of aliases(item)) {
        const range = IDBKeyRange.bound(key + ':', key + ':\uffff');
        tx.objectStore('frames').delete(range);
      }
  } catch {
    /* No artwork store. */
  }
}

// Use the existing per-title store so removing a download clears its captions too.
export interface SavedCaption {
  name: string;
  language: string;
  cues: SubtitleCues;
  timing: Timing;
}
export async function cachedCaption(item: Media): Promise<SavedCaption | null> {
  try {
    const db = await database();
    return await new Promise((resolve, reject) => {
      const q = db
        .transaction('frames')
        .objectStore('frames')
        .get(mediaKey(item) + ':caption');
      q.onsuccess = () => {
        resolve((q.result as SavedCaption | undefined) ?? null);
      };
      q.onerror = () => {
        reject(q.error ?? new Error('Could not open captions'));
      };
    });
  } catch {
    return null;
  }
}
export async function cacheCaption(item: Media, caption: SavedCaption) {
  try {
    const db = await database();
    const tx = db.transaction('frames', 'readwrite');
    tx.objectStore('frames').put(caption, mediaKey(item) + ':caption');
    await new Promise<void>((resolve, reject) => {
      tx.oncomplete = () => {
        resolve();
      };
      tx.onabort = () => {
        reject(tx.error ?? new Error('Could not save captions'));
      };
    });
    return true;
  } catch {
    return false;
  }
}
