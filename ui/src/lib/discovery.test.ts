// SPDX-License-Identifier: MIT OR Apache-2.0
import { assert, describe, expect, it } from 'vitest';
import { features } from './editorial';
import { accepts, defaults } from './browse';
import { safeArticle } from './press';
import type { SearchResultDto } from './ipc';
import {
  groupListings,
  episodeCodes,
  withEpisodeResults,
  recentFirst,
  identify,
  titleQuery,
  searchGroups,
  selectEpisode,
  topRated,
  type Listing,
  type TitleInfo,
} from './discovery';

function row(title: string, key: string, adult = false) {
  return {
    title,
    adult,
    quality: { kind: 'video' },
    key,
    infoHash: key,
    link: 'magnet:?xt=urn:btih:' + key,
    published: '2026-01-05T18:31:00Z',
  } as SearchResultDto;
}
describe('Discovery', () => {
  it('combines encodes, but not remakes, other episodes or duplicates', () => {
    const movies = groupListings(
      [
        row('North.1990.2160p.mkv', 'a'),
        row('North (1990) WEB-DL', 'b'),
        row('North.1990.2160p.mkv', 'a'),
        row('North.2024.1080p.mkv', 'c'),
      ],
      false,
      () => false,
    );
    expect(movies.map((i) => [titleQuery(i), i.rows.length])).toEqual([
      ['North 1990', 2],
      ['North 2024', 1],
    ]);
    const tv = groupListings(
      [
        row('[Group] North.S02E03.1080p.mkv', 'b'),
        row('North 2x03 720p', 'c'),
        row('North S02E02', 'd'),
      ],
      true,
      () => false,
    );
    expect(tv.map((i) => [titleQuery(i), i.rows.map((r) => r.key)])).toEqual([
      ['North S02E03', ['b', 'c']],
    ]);
  });
  it('prefers a new release over a fresh upload of an older film and honors catalog corrections', () => {
    const films = groupListings(
      [
        { ...row('Classic.1960.1080p', '1'), published: '2026-11-01T00:00:00Z' },
        row('Premiere.2026.1080p', '2'),
        row('Recent.2025.1080p', '3'),
      ],
      false,
      () => false,
    );
    expect(recentFirst(films, 2026).map((m) => m.title)).toEqual(['Premiere', 'Recent', 'Classic']);
    const first = films[0];
    assert(first);
    first.details = { year: 1999 } as TitleInfo;
    expect(recentFirst(films, 2026)[0]?.title).toBe('Recent');
  });
  it('separates dates, numbers in titles and release years', () => {
    expect(identify('1917.2019.1080p.mkv', false, false)).toMatchObject({
      year: 2019,
      title: '1917',
    });
    expect(identify('An.Example.2026.12.21.720p.mp4', true, false)).toMatchObject({
      year: null,
      title: 'An Example',
      episode: '2026-12-21',
    });
    expect(identify('Example.S01E04.2026.HD.mkv', false, false)).toBeNull();
    expect(identify('The LEGO Movie (2014) [1080p]', false, false)?.title).toBe('The LEGO Movie');
  });
  it('keeps marked or private titles, paths and link data out of metadata queries', () => {
    const rows = [
      row('Adult Film.2023.1080p', 'e'),
      row('Test (2000)', 'b', true),
      row('Personal.2002.1080p', 'c'),
      row('Hentai.2022.1080p', 'd'),
      row('Animation.2024.1080p', 'a'),
    ];
    expect(groupListings(rows, false, (i) => i.infoHash === 'c').map((i) => i.title)).toEqual([
      'Animation',
    ]);
    for (const s of [
      'magnet:?xt=123',
      '/media/Example.2023.1080p',
      'https://site.test/foo',
      'a'.repeat(40),
    ])
      expect(identify(s, false, true)).toBeNull();
  });
  it('changes the query, sources and hash together when selecting a season or episode', () => {
    const rows = [
      row('North.S02E03.1080p', 'a'),
      row('North Season 1 Episode 8', 'b'),
      row('North.1x08.720p', 'c'),
      row('North.1x08.720p', 'c'),
      row('North.S01.Complete', 'd'),
    ];
    const show = groupListings(rows, true, () => false)[0];
    assert(show);
    const selected = selectEpisode(show, 'S01E08');
    expect(titleQuery(selected)).toBe('North S01E08');
    expect(selected.rows.map((r) => r.key)).toEqual(['b', 'c']);
    expect(selected.infoHash).toBe('b');
    expect(selectEpisode(selected, 'S01').rows.map((r) => r.key)).toEqual(['d']);
    expect(titleQuery(show)).toBe('North S02E03');
    expect(selectEpisode(selected, 'S09E99')).toBe(selected);
  });
  it('opens a guide-only episode without reusing another episode’s play or download target', () => {
    const original = row('North S02E09', 'a');
    const show = groupListings([original], true, () => false)[0];
    assert(show);
    show.details = {
      episodes: { S01E01: 'Pilot', S02E09: '', S02E10: '' },
      year: 2025,
      id: 'tt1234567',
      title: 'North',
      kind: 'tvSeries',
      genres: [],
      cast: '',
      rating: null,
      runtime: '',
      description: '',
      poster: null,
      restricted: false,
    };
    expect(episodeCodes(['S02E09', 'S02'], show.details)).toEqual([
      'S02E09',
      'S02',
      'S01E01',
      'S02E10',
    ]);
    const empty = selectEpisode(show, 'S02E10');
    expect(titleQuery(empty)).toBe('North S02E10');
    expect(empty).toMatchObject({ rows: [], source: '', infoHash: null, uploaded: 0 });
    const matches = withEpisodeResults(empty, [
      original,
      row('North S02', 'pack'),
      row('North 1980 S02E10', 'remake'),
      row('Northern S02E10', 'other'),
      row('North.2x10.1080p', 'right'),
    ]);
    expect(matches.rows.map((r) => r.key)).toEqual(['right']);
    expect(selectEpisode(matches, 'S02E09').rows).toEqual([original]);
    expect(selectEpisode(selectEpisode(matches, 'S01E01'), 'S02E10').infoHash).toBe('right');
    expect(searchGroups([original], {})[0]?.picker?.[0]?.code).toBe('S02E09');
  });
  it('keeps search results for the selected episode together as more sources arrive', () => {
    const rows = [
      row('North S02E05', 'a'),
      row('Lake 2023', 'b'),
      row('North 2x04', 'c'),
      row('North.S02E04.1080p', 'd'),
    ];
    const series = searchGroups(rows, {})[0];
    assert(series?.id);
    expect(series.picker?.map((v) => v.code)).toEqual(['S02E05', 'S02E04']);
    const selected = searchGroups([row('North S02E06', 'e'), ...rows], {
      [series.id.key]: 'S02E04',
    });
    expect(selected.map((g) => g.row.key)).toEqual(['c', 'd', 'b']);
    expect(selected.filter((g) => g.picker)).toHaveLength(1);
  });
  it('ranks distinct rated IDs with reported seeders and skips restricted or unreliable releases', () => {
    function film(
      id: string,
      rating: number,
      seeders: number | null,
      restricted = false,
      suspicious = false,
    ): Listing {
      const r = { ...row('North.2023.1080p', id), seeders, suspicious };
      const media = groupListings([r], false, () => false)[0];
      assert(media);
      return { ...media, details: { id, rating, restricted } as TitleInfo };
    }
    const chart = topRated([
      film('low', 6.9, 30),
      film('second', 7, 1),
      film('missing', 9, null),
      film('zero', 9.1, 0),
      film('first', 8, 2),
      film('first', 8, 1),
      film('hidden', 10, 3, true),
      film('fake', 10, 99, false, true),
    ]);
    expect(chart.map((i) => i.details?.id)).toEqual(['first', 'second']);
  });
});

describe('discovery selections', () => {
  const info: TitleInfo = {
    id: 'tt10633456',
    title: 'Minari',
    kind: 'movie',
    year: 2020,
    rating: 7.4,
    genres: ['Drama'],
    countries: ['United States'],
    cast: '',
    runtime: '115 min',
    description: 'A family starts a farm in Arkansas and a grandmother comes to stay.',
    poster: 'cover',
    restricted: false,
  };
  it('waits for a movie or series match without requiring a poster or rating', () => {
    expect(accepts(defaults, false, undefined, 2026)).toBe(false);
    expect(accepts(defaults, true, null)).toBe(false);
    expect(accepts(defaults, false, { ...info, id: '' })).toBe(false);
    expect(accepts(defaults, true, { ...info, title: ' ' })).toBe(false);
    expect(accepts(defaults, false, { ...info, poster: null, rating: null })).toBe(true);
  });
  it('only features a seeded title with real artwork, a plot and a reason', () => {
    const [item] = groupListings(
      [{ ...row('Minari.2020.1080p', 'a'), seeders: 2 }],
      false,
      () => false,
    );
    assert(item);
    const pick = (details: TitleInfo) => features([{ ...item, details }], true, () => null);
    expect(pick(info)[0]?.feature).toMatchObject({
      label: 'The DeepCut Edit',
      plot: info.description,
    });
    expect(pick({ ...info, poster: null })).toEqual([]);
    expect(pick({ ...info, description: 'Plot unknown' })).toEqual([]);
    expect(pick({ ...info, restricted: true })).toEqual([]);
    expect(features([{ ...item, details: info, rows: [] }], true, () => null)).toEqual([]);
  });
  it('combines premiere year, region, genre, format and rating without guessing missing fields', () => {
    const f = {
      ...defaults,
      tab: 'Movies',
      year: 2020,
      region: 'North America',
      genre: 'Drama',
      score: 7,
    };
    expect(accepts(f, false, info)).toBe(true);
    expect(accepts(f, true, info)).toBe(false);
    expect(accepts(f, false, { ...info, rating: null })).toBe(false);
    expect(accepts(f, false, { ...info, countries: [] })).toBe(false);
    expect(accepts(f, false, { ...info, year: 2021 }, 2020)).toBe(false);
  });
  it('only opens article links for the configured publisher and film section', () => {
    expect(safeArticle('https://www.nytimes.com/2026/01/02/movies/review.html', 'nyt')).toBe(true);
    expect(safeArticle('https://www.nytimes.com.example.org/movies/film', 'nyt')).toBe(false);
    expect(safeArticle('https://www.theguardian.com/politics/example', 'guardian')).toBe(false);
    expect(safeArticle('https://www.theguardian.com/film/review', 'nyt')).toBe(false);
  });
});
