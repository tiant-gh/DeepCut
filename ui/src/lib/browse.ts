// SPDX-License-Identifier: MIT OR Apache-2.0
import { invoke } from '@tauri-apps/api/core';
import { marked, type Media } from './collection';
import { groupListings, type TitleInfo } from './discovery';
import { publicBatch, savedFeed, write, type Snapshot } from './discoveryCache';
import { collections, target, titleKey, identities, type ShelfName } from './filmCatalog';
import { mergeSnapshot } from './discoveryMerge';
import type { SearchResultDto } from './ipc';

export const genres = [
  'Action',
  'Adventure',
  'Animation',
  'Biography',
  'Comedy',
  'Crime',
  'Documentary',
  'Drama',
  'Family',
  'Fantasy',
  'History',
  'Horror',
  'Mystery',
  'Romance',
  'Sci-Fi',
  'Sport',
  'Thriller',
  'War',
  'Western',
];
export const tvGenres = ['Game-Show', 'Reality-TV', 'Talk-Show'];
export const regions: Record<string, string[]> = {
  'East Asia': ['China', 'Hong Kong', 'Taiwan', 'Japan', 'South Korea', 'Macao', 'Mongolia'],
  'South & Southeast Asia': [
    'India',
    'Indonesia',
    'Philippines',
    'Bangladesh',
    'Thailand',
    'Singapore',
    'Vietnam',
    'Malaysia',
    'Pakistan',
    'Sri Lanka',
    'Cambodia',
    'Myanmar',
    'Nepal',
    'Laos',
    'Bhutan',
  ],
  Europe: [
    'United Kingdom',
    'France',
    'Germany',
    'Italy',
    'Spain',
    'Sweden',
    'Ireland',
    'Denmark',
    'Norway',
    'Poland',
    'Switzerland',
    'Austria',
    'Netherlands',
    'Portugal',
    'Belgium',
    'Finland',
    'Czech Republic',
    'Czechia',
    'Greece',
    'Iceland',
    'Russia',
    'Hungary',
    'Ukraine',
    'Romania',
    'Bulgaria',
    'Luxembourg',
    'Croatia',
    'Serbia',
    'Yugoslavia',
    'Soviet Union',
    'West Germany',
    'East Germany',
    'Slovakia',
    'Slovenia',
    'Estonia',
    'Latvia',
    'Lithuania',
  ],
  'North America': ['Canada', 'United States', 'Mexico'],
  'Latin America': [
    'Brazil',
    'Argentina',
    'Mexico',
    'Chile',
    'Colombia',
    'Peru',
    'Uruguay',
    'Cuba',
    'Venezuela',
    'Ecuador',
    'Bolivia',
    'Costa Rica',
    'Guatemala',
    'Dominican Republic',
  ],
  Oceania: ['Australia', 'New Zealand', 'Fiji', 'Samoa'],
  'Africa & Middle East': [
    'Egypt',
    'South Africa',
    'Nigeria',
    'Kenya',
    'Morocco',
    'Lebanon',
    'Saudi Arabia',
    'Turkey',
    'Iran',
    'Israel',
    'Jordan',
    'Palestine',
    'United Arab Emirates',
    'Tunisia',
    'Algeria',
    'Senegal',
    'Ghana',
    'Iraq',
    'Ethiopia',
    'Syria',
    'Qatar',
  ],
};
export const countries = [...new Set(Object.values(regions).flat())].sort();
export interface Filters {
  tab: string;
  genre: string;
  year: number;
  region: string;
  score: number;
}
export const defaults: Filters = { tab: 'All', genre: '', year: 0, region: '', score: 0 };
export function accepts(
  f: Filters,
  tv: boolean,
  info: TitleInfo | undefined | null,
  year?: number | null,
): info is TitleInfo {
  return (
    !!info?.id &&
    !!info.title.trim() &&
    (f.tab === 'All' || (tv ? f.tab === 'TV Shows' : f.tab === 'Movies')) &&
    !info.restricted &&
    (!f.genre || info.genres.includes(f.genre)) &&
    (!f.year || (info.year ?? year) === f.year) &&
    (!f.score || (info.rating ?? 0) >= f.score) &&
    (!f.region || !!info.countries?.some((c) => c === f.region || regions[f.region]?.includes(c)))
  );
}
type Target = { title: string; year: number; tv: boolean };
// Share hits across genre, region and rating filters. Batch just the misses into
// one native request, retaining the association with each original target.
export async function available(targets: Target[], force = false) {
  return publicBatch(
    targets,
    (t) => 'public:2:' + JSON.stringify([t.tv, t.title, t.year]),
    3600000,
    force,
    (missing) => invoke<SearchResultDto[][]>('available_listings', { targets: missing }),
    (batch) => !batch.length,
  );
}
export async function shelfData(
  name: ShelfName,
  offset: number,
  force: boolean,
  receive: (snap: Snapshot) => void,
  current: () => boolean,
) {
  const entries = collections[name].slice(offset, offset + 6);
  const key = 'edit:2:' + name + ':' + String(offset);
  const saved = await savedFeed(key);
  if (!current()) return;
  if (saved) receive(saved);
  if (!force && saved && Date.now() - saved.at < 3600000) return;
  const targets = entries.map(target);
  const result = await available(targets, force);
  if (!current()) return;
  const rows = result.flatMap((batch, i) => {
    const wanted = entries[i];
    if (!wanted) return [];
    const t = target(wanted);
    return (
      groupListings(batch, false, () => false).find(
        (g) => g.key === titleKey(t.title, t.year, false),
      )?.rows ?? []
    );
  });
  const snap = mergeSnapshot(saved, { rows, at: Date.now(), missing: [] }, 144);
  receive(snap);
  void write('feeds', key, snap);
}

interface Candidate extends TitleInfo {
  year: number;
}
interface CatalogPage {
  items: Candidate[];
  more: boolean;
}
export function cursor(filters: Filters) {
  const types =
    filters.tab === 'Movies'
      ? [false]
      : filters.tab === 'TV Shows' || tvGenres.includes(filters.genre)
        ? [true]
        : [false, true];
  return {
    filters,
    types,
    turn: 0,
    seen: new Set<string>(),
    streams: types.map((tv) => ({ tv, page: 0, more: true, queue: [] as Candidate[] })),
  };
}
export type Cursor = ReturnType<typeof cursor>;
export function canContinue(c: Cursor) {
  return c.streams.some((s) => s.more || s.queue.length);
}
export async function nextBatch(
  c: Cursor,
  hidden: (item: Media) => boolean,
  current: () => boolean,
  force = false,
) {
  const f = c.filters;
  // Pull more catalog pages before searching for releases. Sparse region/year
  // combinations should cost catalog lookups, not hundreds of index searches.
  const loaded = await Promise.allSettled(
    c.streams.map(async (stream) => {
      for (let pages = 0; pages < 4 && stream.more && stream.queue.length < 6; pages++) {
        const query = {
          tv: stream.tv,
          year: f.year || null,
          genre: f.genre,
          page: stream.page,
        };
        const [data] = await publicBatch(
          [query],
          (q) => 'catalog:1:' + JSON.stringify(q),
          6 * 3600000,
          force,
          async () => [await invoke<CatalogPage>('catalog_page', query)],
          (page) => !page.items.length,
        );
        if (!data) throw new Error('Catalog unavailable');
        if (!current()) return;
        stream.page++;
        stream.more = data.more;
        for (const i of [...data.items].sort((a, b) => b.year - a.year)) {
          if (c.seen.has(i.id) || marked(i.title) || !accepts(f, stream.tv, i)) continue;
          c.seen.add(i.id);
          stream.queue.push({ ...i, poster: null });
        }
      }
    }),
  );
  if (!current()) return [];
  if (loaded.every((s) => s.status === 'rejected') && !c.streams.some((s) => s.queue.length))
    throw new Error('Catalog unavailable');
  const selected: { tv: boolean; info: Candidate }[] = [];
  while (selected.length < 6 && c.streams.some((s) => s.queue.length)) {
    const stream = c.streams[c.turn++ % c.streams.length];
    const info = stream?.queue.shift();
    if (stream && info) selected.push({ tv: stream.tv, info });
  }
  if (!selected.length) return [];
  const restore = () => {
    for (const { tv, info } of selected.reverse())
      c.streams.find((s) => s.tv === tv)?.queue.unshift(info);
  };
  let rows: SearchResultDto[][];
  try {
    rows = await available(
      selected.map(({ tv, info }) => ({ tv, title: info.title, year: info.year })),
      force,
    );
  } catch (error) {
    restore();
    throw error;
  }
  if (!current()) {
    // A temporary trip to title details should not consume the next page.
    restore();
    return [];
  }
  return selected.flatMap(({ info, tv }, i) => {
    const groups = groupListings(rows[i] ?? [], tv, hidden);
    const match = groups.find(
      (g) =>
        (g.year === info.year || (tv && g.year === null)) &&
        (!tv || !!g.episode) &&
        g.key === titleKey(info.title, g.year, tv) &&
        (identities.get(g.key) ?? info.id) === info.id,
    );
    return match ? [{ ...match, details: info }] : [];
  });
}
