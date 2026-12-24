// SPDX-License-Identifier: MIT OR Apache-2.0
import { invoke } from '@tauri-apps/api/core';
import { mergeInfo } from './discoveryMerge';
import { identities } from './filmCatalog';
import type { Listing, TitleInfo } from './discovery';
import type { SearchResultDto } from './ipc';

export const interval = 10 * 60 * 1000;
export interface Listings {
  rows: SearchResultDto[];
  missing: string[];
}
export interface Snapshot extends Listings {
  at: number;
  retained?: Record<string, number>;
}

let connection: Promise<IDBDatabase> | undefined;
// Title identities and successful matches are durable. Only transient source pages rotate.
function database() {
  connection ??= new Promise<IDBDatabase>((resolve, reject) => {
    const db = indexedDB.open('drift-discovery', 3);
    db.onupgradeneeded = () => {
      if (!db.result.objectStoreNames.contains('matches')) {
        db.result.createObjectStore('matches').createIndex('age', 'at');
        db.result.createObjectStore('feeds');
      }
      if (!db.result.objectStoreNames.contains('pages'))
        db.result.createObjectStore('pages').createIndex('age', 'at');
      db.result.createObjectStore('catalog');
    };
    db.onsuccess = () => {
      resolve(db.result);
    };
    db.onerror = () => {
      reject(db.error ?? new Error('Discovery cache unavailable'));
    };
  });
  return connection;
}

export async function read<T>(store: string, key: string): Promise<T | null> {
  try {
    const db = await database();
    return await new Promise<T | null>((resolve, reject) => {
      const q = db.transaction(store).objectStore(store).get(key);
      q.onsuccess = () => {
        resolve((q.result as T | undefined) ?? null);
      };
      q.onerror = () => {
        reject(q.error ?? new Error('Cache unavailable'));
      };
    });
  } catch {
    return null;
  }
}

export async function write(store: string, key: string, value: unknown) {
  try {
    const db = await database();
    const rows = db.transaction(store, 'readwrite').objectStore(store);
    rows.put(value, key);
    if (store === 'pages') {
      const keys = rows.index('age').getAllKeys();
      keys.onsuccess = () => {
        for (const old of keys.result.slice(0, -480)) rows.delete(old);
      };
    }
  } catch {
    /* The live response can still be used. */
  }
}

// Persist a compact, searchable record, not a promise that a swarm still exists.
// The source configuration is part of the key; private index results never enter this store.
export type CatalogEntry = Listing & { recommended?: boolean };
export function catalogEntry(item: Listing, recommended = false): CatalogEntry {
  const { key, title, tv, year, uploaded, infoHash } = item;
  return {
    key,
    recommended,
    title,
    tv,
    year,
    uploaded,
    infoHash,
    source: infoHash ? 'catalog:' + key : item.source,
    episode: '',
    rows: [],
  };
}
export async function remember(scope: string, items: CatalogEntry[]) {
  if (!items.length) return;
  try {
    const db = await database();
    const store = db.transaction('catalog', 'readwrite').objectStore('catalog');
    for (const item of items) store.put(item, [scope, item.key]);
  } catch {
    /* The live catalog remains usable without storage. */
  }
}
export async function recalled(scope: string): Promise<CatalogEntry[]> {
  try {
    const db = await database();
    return await new Promise<CatalogEntry[]>((resolve, reject) => {
      const q = db
        .transaction('catalog')
        .objectStore('catalog')
        .getAll(IDBKeyRange.bound([scope], [scope, []]));
      q.onsuccess = () => {
        resolve(q.result as CatalogEntry[]);
      };
      q.onerror = () => {
        reject(q.error ?? new Error('Catalog unavailable'));
      };
    });
  } catch {
    return [];
  }
}

// Only public catalog pages and their availability checks come through here.
// Keep page data out of the poster budget. Never let a network error replace a hit.
const inFlight = new Map<string, Promise<unknown>>();
export async function publicBatch<K, T>(
  items: K[],
  keyOf: (k: K) => string,
  lifetime: number,
  force: boolean,
  fetch: (misses: K[]) => Promise<T[]>,
  isEmpty?: (value: T) => boolean,
): Promise<T[]> {
  const keys = items.map(keyOf);
  const saved = await Promise.all(keys.map((key) => read<{ at: number; value: T }>('pages', key)));
  const now = Date.now();
  const misses: K[] = [];
  // Collect every miss synchronously before invoking the batched endpoint.
  const batch = Promise.resolve().then(async () => (misses.length ? fetch(misses) : []));
  const requests = items.map((item, i) => {
    const key = keyOf(item);
    const cached = saved[i];
    const age = cached ? now - cached.at : Infinity;
    if (!force && cached && age >= 0 && age < lifetime) return Promise.resolve(cached.value);
    const active = inFlight.get(key);
    if (active) return active as Promise<T>;
    const index = misses.push(item) - 1;
    const request = batch
      .then(async (values) => {
        const value = values[index];
        if (value === undefined) throw new Error('Missing public listing response');
        // A timeout for one member of a batch can look like an empty response.
        if (cached && age >= 0 && age < 6 * 3600000 && isEmpty?.(value) && !isEmpty(cached.value))
          return cached.value;
        await write('pages', key, { at: Date.now(), value });
        return value;
      })
      .catch((error: unknown) => {
        if (cached && age >= 0 && age < 86400000) return cached.value;
        throw error;
      })
      .finally(() => {
        inFlight.delete(key);
      });
    inFlight.set(key, request);
    return request;
  });
  return Promise.all(requests);
}

export async function savedFeed(key: string) {
  const snap = await read<Snapshot>('feeds', key);
  return snap && Date.now() >= snap.at && Date.now() - snap.at < 24 * 60 * 60 * 1000 ? snap : null;
}

export async function fetchFeed(tv: boolean): Promise<Snapshot> {
  const data = await invoke<Listings | null>('recent_listings', { tv });
  if (!data || !Array.isArray(data.rows)) throw new Error('Unavailable');
  return { ...data, at: Date.now() };
}

interface StoredMatch {
  at: number;
  info: TitleInfo | null;
  fullGuide?: boolean;
  checkedArt?: boolean;
}
function matchKey(key: string) {
  return 'v3:poster:' + key;
}
export async function lastMatch(key: string) {
  const cached = await read<StoredMatch>('matches', matchKey(key));
  const entry = cached?.info
    ? cached
    : ((await read<StoredMatch>('matches', 'v3:info:' + key)) ?? cached);
  if (
    entry?.info &&
    !entry.info.restricted &&
    identities.has(key) &&
    identities.get(key) !== entry.info.id
  )
    return null;
  return entry;
}
const pending = new Map<string, Promise<TitleInfo | null>>();
export function matchTitle(
  item: Pick<Listing, 'key' | 'title' | 'year' | 'tv' | 'details'>,
  art: boolean,
  guide = false,
) {
  const key = matchKey(item.key);
  const active = pending.get(key);
  if (active) return active;
  const request = (async () => {
    const cached = await lastMatch(item.key);
    const base = cached?.info?.restricted ? cached.info : mergeInfo(item.details, cached?.info);
    if (!cached?.info && base) void write('matches', key, { at: 0, info: base });
    const lifetime =
      cached?.info?.rating &&
      cached.info.genres.length &&
      cached.info.description &&
      cached.info.countries?.length &&
      (!art || cached.info.poster)
        ? (item.tv ? 24 : 24 * 7) * 3600000
        : cached?.info
          ? 3 * 3600000
          : 30 * 60000;
    // Older caches kept only the last 500 named episodes. Refresh those on opening a show.
    const age = cached ? Date.now() - cached.at : Infinity;
    const freshGuide = cached?.fullGuide && age < 3600000;
    if (
      cached &&
      age >= 0 &&
      age < lifetime &&
      (!guide || freshGuide) &&
      (!art || !base || base.poster || cached.checkedArt)
    )
      return base;
    try {
      const info = await invoke<TitleInfo | null>('title_info', {
        title: item.title,
        year: item.year,
        tv: item.tv,
        art,
      });
      const expected = identities.get(item.key);
      if (info && !info.restricted && expected && expected !== info.id) return base;
      const value = mergeInfo(base, info);
      void write('matches', key, {
        at: Date.now(),
        info: value,
        checkedArt: art,
        fullGuide: item.tv && !!Object.keys(info?.episodes ?? {}).length,
      });
      return value;
    } catch {
      return base;
    }
  })().finally(() => {
    pending.delete(key);
  });
  pending.set(key, request);
  return request;
}
