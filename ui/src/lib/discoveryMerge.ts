// SPDX-License-Identifier: MIT OR Apache-2.0
import { marked } from './collection';
import { latestAvailable, selectEpisode, type Listing, type TitleInfo } from './discovery';
import type { Snapshot } from './discoveryCache';

// A successful response can still be a partial sample. Keep omitted sources for
// six hours from their own last sighting, never from the last successful poll.
export function mergeSnapshot(previous: Snapshot | null, fresh: Snapshot, limit = 800): Snapshot {
  const seen = new Set(fresh.rows.map((r) => r.key));
  const rows = fresh.rows
    .filter(
      (r) =>
        !r.adult &&
        !marked(r.title) &&
        !r.suspicious &&
        r.health !== 'dead' &&
        r.seeders !== 0 &&
        r.quality.kind === 'video',
    )
    .slice(0, limit);
  const retained: Record<string, number> = {};
  if (previous)
    for (const row of previous.rows) {
      if (rows.length >= limit) break;
      if (seen.has(row.key) || row.adult || marked(row.title)) continue;
      const at = previous.retained?.[row.key] ?? previous.at;
      if (fresh.at < at || fresh.at - at >= 6 * 3600000) continue;
      rows.push(row);
      retained[row.key] = at;
    }
  return { ...fresh, rows, retained };
}

export function mergeInfo(old?: TitleInfo | null, next?: TitleInfo | null): TitleInfo | null {
  if (!next) return old ?? null;
  if (!old || old.id !== next.id || old.restricted || next.restricted) return next;
  return {
    ...next,
    title: next.title || old.title,
    kind: next.kind || old.kind,
    year: next.year ?? old.year,
    runtime: next.runtime || old.runtime,
    cast: next.cast || old.cast,
    poster: next.poster || old.poster,
    description: next.description || old.description,
    rating: next.rating ?? old.rating,
    genres: [...new Set([...next.genres, ...old.genres])],
    countries: [...new Set([...(next.countries ?? []), ...(old.countries ?? [])])],
    ...(old.episodes || next.episodes
      ? {
          episodes: {
            ...old.episodes,
            ...Object.fromEntries(
              Object.entries(next.episodes ?? {}).filter(
                ([code, name]) => name || !old.episodes?.[code],
              ),
            ),
          },
        }
      : {}),
  };
}

// A catalog page and the current feed can describe the same film or different
// episodes of a show. Preserve each encode and select the newest playable episode.
export function combineListings(items: Listing[]) {
  const map = new Map<string, Listing>();
  for (const item of items) {
    const old = map.get(item.key);
    if (!old) {
      map.set(item.key, item);
      continue;
    }
    if (old.details && item.details && old.details.id !== item.details.id) continue;
    const merged = { ...old, details: mergeInfo(old.details, item.details) };
    if (old.versions && item.versions) {
      const codes = new Map(old.versions.map((v) => [v.code, v.rows]));
      for (const v of item.versions) {
        codes.set(v.code, [
          ...new Map([...(codes.get(v.code) ?? []), ...v.rows].map((r) => [r.key, r])).values(),
        ]);
      }
      merged.versions = [...codes].map(([code, rows]) => ({ code, rows }));
      map.set(item.key, selectEpisode(merged, latestAvailable(merged.versions) ?? old.episode));
    } else {
      merged.rows = [...new Map([...old.rows, ...item.rows].map((r) => [r.key, r])).values()];
      map.set(item.key, merged);
    }
  }
  return [...map.values()];
}

// Keep existing cards in their slots within a browsing session. A new filter or
// explicit refresh can establish a new order; background enrichment cannot.
export function stableOrder() {
  let context = '';
  let keys: string[] = [];
  return (items: Listing[], scope: string, head = items.length) => {
    const byKey = new Map(items.map((item) => [item.key, item]));
    const ordered: Listing[] = [];
    if (scope === context)
      for (const key of keys) {
        const item = byKey.get(key);
        if (item) {
          ordered.push(item);
          byKey.delete(key);
        }
      }
    // Keep previously displayed cards, then append newly arrived head entries.
    for (const item of items.slice(0, head)) if (byKey.has(item.key)) ordered.push(item);

    keys = ordered.map((i) => i.key);
    context = scope;
    return ordered;
  };
}
