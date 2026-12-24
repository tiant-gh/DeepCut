// SPDX-License-Identifier: MIT OR Apache-2.0
import { assert, describe, expect, it } from 'vitest';
import { groupListings, identify, latestAvailable, titleKey, type TitleInfo } from './discovery';
import { combineListings, mergeInfo, mergeSnapshot, stableOrder } from './discoveryMerge';
import { catalogEntry, type Snapshot } from './discoveryCache';
import { catalogRows } from './editorial';
import { identities } from './filmCatalog';
import type { SearchResultDto } from './ipc';

const release = (title: string, key: string) =>
  ({
    title,
    key,
    link: 'magnet:?xt=urn:btih:' + key,
    infoHash: key,
    seeders: 3,
    quality: { kind: 'video' },
    published: null,
  }) as SearchResultDto;
function listing(row: SearchResultDto, tv: boolean) {
  const [item] = groupListings([row], tv, () => false);
  assert(item);
  return item;
}
const movie = (title: string) => listing(release(title + ' 2024', title), false);
const sample: TitleInfo = {
  id: 'tt1234567',
  title: 'Harbor',
  kind: 'movie',
  year: 2024,
  rating: 7.8,
  description: 'A village on the coast.',
  cast: 'A. Lee',
  runtime: '99 min',
  genres: ['Drama', 'Crime'],
  countries: ['Japan'],
  poster: 'saved',
  restricted: false,
};
describe('Discovery continuity', () => {
  it('adds fields and corrects scores without losing richer data for the same film', () => {
    const incomplete = {
      ...sample,
      description: '',
      genres: ['Drama'],
      year: null,
      cast: '',
      runtime: '',
      poster: null,
      rating: null,
      countries: [],
    };
    expect(mergeInfo(sample, incomplete)).toEqual(sample);
    expect(mergeInfo(sample, null)).toEqual(sample);
    expect(mergeInfo(sample, { ...incomplete, rating: 8, countries: ['France'] })).toMatchObject({
      rating: 8,
      countries: ['France', 'Japan'],
    });
    expect(mergeInfo(sample, { ...incomplete, id: 'tt9876543' })?.poster).toBeNull();
    expect(mergeInfo(sample, { ...incomplete, restricted: true })?.poster).toBeNull();
  });
  it('keeps late data in its original slot while adding arrivals to a full row', () => {
    const order = stableOrder(),
      a = movie('Harbor'),
      b = movie('Glass'),
      c = movie('Beach');
    order([a, b], 'Movies', 2);
    const now = order([c, { ...a, details: sample }, b], 'Movies', 2);
    expect(now.map((i) => i.title)).toEqual(['Harbor', 'Glass', 'Beach']);
    expect(now[0]?.details?.rating).toBe(7.8);
    expect(order([c, b], 'Drama', 2)).toEqual([c, b]);
  });
  it('expires omitted swarms from their actual sighting and keeps a search-only identity', () => {
    const a = movie('Harbor'),
      b = movie('Glass');
    const snapshot = (rows: SearchResultDto[], hours: number): Snapshot => ({
      rows,
      at: hours * 3600000,
      missing: [],
    });
    const first = mergeSnapshot(snapshot(a.rows, 0), snapshot(b.rows, 4));
    expect(first.rows).toHaveLength(2);
    const later = mergeSnapshot(first, snapshot(b.rows, 7));
    expect(later.rows).toEqual(b.rows);
    expect(catalogEntry(a)).toMatchObject({ title: 'Harbor', year: 2024, rows: [] });
    expect(
      mergeSnapshot(
        first,
        snapshot(
          a.rows.map((r) => ({ ...r, adult: true })),
          5,
        ),
      ).rows,
    ).toEqual(b.rows);
  });
  it('rejects miscategorized releases in fresh and preexisting public feeds', () => {
    const bad = release('Clip.For.Cum.(20.12.2026).1080p', 'bad');
    const safe = release('Summa Cum Laude 2024 1080p', 'safe');
    const before = { at: 1, missing: [], rows: [bad, safe] };
    expect(mergeSnapshot(null, before).rows).toEqual([safe]);
    expect(mergeSnapshot(before, { at: 2, missing: [], rows: [] }).rows).toEqual([safe]);
    expect(identify('Clip For Cum (20 12 2026)', false, false)).toBeNull();
  });
  it('determines the newest available episode numerically, ignoring packs and dead releases', () => {
    const show = (code: string, seeders = 2) =>
      listing({ ...release('Harbor.' + code, code), seeders }, true);
    const merged = combineListings([
      show('S10E02'),
      show('S09E99'),
      show('S10E03', 0),
      show('S11'),
    ])[0];
    expect(merged?.episode).toBe('S10E02');
    expect(latestAvailable(merged?.versions)).toBe('S10E02');
    expect(latestAvailable(show('S10').versions)).toBeUndefined();
  });
  it('keeps IDs specific to film, year and type across languages, punctuation and memberships', () => {
    const id = titleKey('Parasite', 2019, false);
    expect(identify('[Group] 기생충.2019.1080p', false, false)?.key).toBe(id);
    expect(titleKey('기생충', 2020, false)).not.toBe(id);
    expect(titleKey('기생충', 2019, true)).not.toBe(id);
    expect(titleKey('Café & Co.', 1999, false)).toBe(titleKey('Cafe and Co', 1999, false));
    expect(identify('2001.A.Space.Odyssey.1968.1080p', false, false)?.year).toBe(1968);
    const moonlight = titleKey('Moonlight', 2016, false);
    for (const name of ['A24', 'Oscar Winners · Best Picture'] as const)
      expect(catalogRows.get(name)?.some((i) => i.key === moonlight)).toBe(true);
    for (const shelf of catalogRows.values()) {
      expect(new Set(shelf.map((i) => i.key)).size).toBe(shelf.length);
      expect(shelf.every((i) => identities.has(i.key))).toBe(true);
    }
  });
});
