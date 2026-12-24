// SPDX-License-Identifier: MIT OR Apache-2.0
import { describe, it, expect } from 'vitest';
import {
  catalogQuery,
  adultLabel,
  describeMedia,
  visiblePlaylist,
  mediaKey,
  filmFor,
  picks,
} from './collection';
const hash = 'a'.repeat(40);
const movie = {
  title: 'The.Long.Road.2021.1080p.mkv',
  infoHash: hash,
  source: 'magnet:?xt=urn:btih:' + hash.toUpperCase(),
};
describe('Viewing collection', () => {
  it('keeps general LGBTQ cinema and unlabeled adult titles distinct', () => {
    expect(adultLabel({ ...movie, title: 'Queer cinema: gay life in Asia' }, {})).toBe(false);
    expect(adultLabel({ ...movie, title: 'Film_XXX_1080p.mp4' }, {})).toBe(true);
    expect(adultLabel({ ...movie, title: 'Film_XXX_1080p.mp4' }, { ['hash:' + hash]: false })).toBe(
      false,
    );
    expect(adultLabel({ ...movie, title: 'Video 01', torrentName: 'Collection [18+]' }, {})).toBe(
      true,
    );
  });
  it('keeps labels when a queued magnet changes to a library hash and the file name changes', () => {
    const labels = { ['hash:' + hash]: true };
    expect(adultLabel({ ...movie, infoHash: null }, labels)).toBe(true);
    expect(
      adultLabel(
        { ...movie, source: 'magnet:?xt=urn:btih:' + hash + '&dn=other', title: 'Episode 1' },
        labels,
      ),
    ).toBe(true);
    const item = {
      ...movie,
      id: 'current',
      fileIndex: 0,
      sizeBytes: null,
      torrentName: null,
      paused: false,
      played: false,
    };
    const other = {
      ...item,
      id: 'next',
      source: 'https://archive.org/example.torrent',
      infoHash: null,
    };
    const queue = { items: [item, other], current: 'current' };
    expect(visiblePlaylist(queue, false, labels)).toEqual({ items: [other], current: null });
    expect(visiblePlaylist(queue, true, labels).items).toHaveLength(2);
  });
  it('limits catalog data to a clean title, type, year and episode', () => {
    expect(catalogQuery(movie)).toEqual({
      title: 'The Long Road',
      year: 2021,
      tv: false,
      episode: null,
    });
    expect(catalogQuery({ ...movie, title: 'Across.the.Sea.S02E04.720p.mp4' })).toEqual({
      title: 'Across the Sea',
      year: null,
      tv: true,
      episode: [2, 4],
    });
    for (const title of [
      'XXX Private Film.mp4',
      'magnet:?xt=sample',
      'My Song.mp3',
      '/folder/file.mp4',
    ])
      expect(catalogQuery({ ...movie, title })).toBeNull();
  });
  it('identifies series and preserves separate covers for episodes in the same torrent', () => {
    const entry = { ...movie, title: 'Across_the_Sea_S02E04_WEB-DL.mkv' };
    expect(describeMedia(entry)).toMatchObject({
      title: 'Across the Sea',
      sub: 'S2 · E4',
      kind: 'TV Shows',
    });
    expect(describeMedia(movie)).toMatchObject({ title: 'The Long Road', kind: 'Movies' });
    expect(mediaKey({ ...entry, fileIndex: 2 })).not.toBe(mediaKey({ ...entry, fileIndex: 4 }));
  });
  it('matches playback history to the original film when only the hash survives', () => {
    for (const pick of picks)
      expect(filmFor({ ...movie, title: 'file.mp4', infoHash: pick.infoHash })).toBe(pick);
  });
});
