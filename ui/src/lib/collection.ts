// SPDX-License-Identifier: MIT OR Apache-2.0
import { torrentLoadKeys } from './torrent-loads';
import type { Queue } from './bindings/Queue';

export interface Media {
  source: string;
  infoHash: string | null;
  title: string;
  torrentName?: string | null;
  fileIndex?: number | null;
}
export interface Film extends Media {
  slug: string;
  year: string;
  genre: string;
  runtime: string;
  description: string;
}
const filmHashes: Record<string, string> = {
  steel: '0a5d4a3285e9e9d5989c55ed1da337f28fc286c3',
  sintel: '5301d943b64fa79bc6e1ab36fae18dec67995bfb',
  friday: '0fbeea49965c7511ea7b69b0aec22f7bcab4cb6e',
  bunny: '68ab7e0045144c33878900df2c5cac0a2ec2dc5b',
  detour: '3e9983567429a44abf1bf9deb29b52615c67966b',
  elephants: 'acb47ba3958759fdf09f36eeb80fe51c45c1abc9',
  general: '192cc0a651de95857902131fde0b58a6f007c5bb',
};
function film(
  slug: string,
  id: string,
  title: string,
  year: string,
  genre: string,
  runtime: string,
  description: string,
): Film {
  return {
    slug,
    title,
    year,
    genre,
    runtime,
    description,
    infoHash: filmHashes[slug] ?? null,
    source: 'https://archive.org/download/' + id + '/' + id + '_archive.torrent',
  };
}
export const picks = [
  film(
    'steel',
    'tearsofsteelblendervfxopenmovie800p',
    'Tears of Steel',
    '2012',
    'Sci-Fi',
    '12 min',
    'In a ruined Amsterdam, a band of survivors stages one last encounter to turn back a robot invasion.',
  ),
  film(
    'sintel',
    'Sintel',
    'Sintel',
    '2010',
    'Fantasy',
    '15 min',
    'A young traveler crosses a frozen wilderness in search of the little dragon she once rescued.',
  ),
  film(
    'friday',
    'HisGirlFriday',
    'His Girl Friday',
    '1940',
    'Comedy',
    '1 hr 28 min',
    'A newspaper editor has one story left to keep his star reporter from leaving town.',
  ),
  film(
    'bunny',
    'BigBuckBunny_328',
    'Big Buck Bunny',
    '2008',
    'Comedy',
    '10 min',
    'A gentle giant hatches an elaborate plan to get even with three woodland troublemakers.',
  ),
  film(
    'detour',
    'Detour',
    'Detour',
    '1945',
    'Film Noir',
    '1 hr 8 min',
    'A piano player hitchhiking west trades identities with a stranger and finds himself trapped by a fellow traveler.',
  ),
  film(
    'elephants',
    'ElephantsDream',
    'Elephants Dream',
    '2006',
    'Sci-Fi',
    '11 min',
    'Two explorers walk through a strange machine, each seeing a different world.',
  ),
  film(
    'general',
    'TheGeneral',
    'The General',
    '1926',
    'Adventure',
    '1 hr 7 min',
    'A locomotive engineer sets off in pursuit of his stolen train in Buster Keaton’s silent railway adventure.',
  ),
];
export const art = (film: Film, poster = false): string =>
  '/stills/' + film.slug + (poster ? '-card' : '') + '.webp';
export function filmFor(item: Media): Film | undefined {
  const raw = item.title.toLowerCase().replace(/[._-]/g, ' ').trim();
  return (
    picks.find((p) => p.source === item.source || p.infoHash === item.infoHash) ??
    picks.find((p) => {
      const name = p.title.toLowerCase();
      return (
        raw === name ||
        raw.startsWith(name + ' •') ||
        raw.startsWith(name + ' ' + p.year) ||
        raw.startsWith(name + ' (' + p.year + ')') ||
        (name.split(' ').length > 1 && raw.startsWith(name + ' '))
      );
    })
  );
}
export type Labels = Record<string, boolean>;
export function aliases(item: Pick<Media, 'source' | 'infoHash'>): string[] {
  const keys = torrentLoadKeys(item.source, item.infoHash);
  return keys.sort((a, b) => Number(b.startsWith('hash:')) - Number(a.startsWith('hash:')));
}
export function mediaKey(item: Media): string {
  return (aliases(item)[0] ?? item.source) + ':' + String(item.fileIndex ?? 'main');
}
export function marked(text: string): boolean {
  return /(?:^|[^a-z0-9])(?:xxx|porn(?:o|ography)?|gayporn|pornhub|hentai|nsfw|onlyfans|jav|for[ ._-]+cum|cum[ ._-]?shots?|creampies?|gangbangs?|18\+|adult[ ._-](?:movie|video|film)s?)(?![a-z0-9])|成人影片|成人電影|成人视频|色情片/i.test(
    text,
  );
}
export function adultLabel(item: Media, labels: Labels): boolean {
  for (const key of aliases(item)) if (Object.hasOwn(labels, key)) return labels[key] === true;
  return marked(item.title + ' ' + (item.torrentName ?? ''));
}
export function visiblePlaylist(queue: Queue, show: boolean, labels: Labels): Queue {
  if (show) return queue;
  const items = queue.items.filter((i) => !adultLabel(i, labels));
  return { items, current: items.some((i) => i.id === queue.current) ? queue.current : null };
}
export function describeMedia(item: Media) {
  const pick = filmFor(item);
  const name = item.title
    .replace(/\.(?:mp4|mkv|mov|m4v|ts|webm|avi|m4a|mp3|flac|wmv|ogg|ogv|wav|mpg|mpeg)$/i, '')
    .replace(/[._]+/g, ' ')
    .replace(/\s+/g, ' ')
    .trim();
  const episode = /\b(?:S(\d{1,3})\s*E(\d{1,3})|(\d{1,2})x(\d{1,3}))\b/i.exec(name);

  const quality =
    /\b(2160p|1080p|720p|4K|UHD|HDR|BluRay|WEB[ -]?DL|WEBRip|x26[45]|HEVC|H[ .]?26[45]|DVDRip)\b/i;
  const year =
    pick?.year ??
    /^.+[\s([-]+((?:19|20)\d{2})\b/.exec(
      name.slice(0, episode?.index).split(quality)[0] ?? '',
    )?.[1];
  const clean = (s: string): string =>
    s
      .split(quality)[0]
      ?.replace(/^(.+)[\s([-]+(?:19|20)\d{2}\b.*$/, '$1')
      .replace(/[\s•()[\]-]+$/, '')
      .trim() ?? '';
  const title =
    pick?.title ??
    (clean(name.slice(0, episode?.index)) ||
      clean(item.torrentName?.replace(/[._]/g, ' ') ?? '') ||
      name ||
      item.title);
  const series =
    !!episode ||
    /\b(?:season\s*\d+|s\d\d|episode\s*\d+|tv series)\b/i.test(
      name + ' ' + (item.torrentName ?? '').replace(/[._]/g, ' '),
    );
  const kind = series
    ? 'TV Shows'
    : /\.(mp3|m4a|flac|ogg|wav)$/i.test(item.title)
      ? 'Music'
      : 'Movies';
  const sub = episode
    ? 'S' +
      String(Number(episode[1] ?? episode[3])) +
      ' · E' +
      String(Number(episode[2] ?? episode[4]))
    : pick
      ? [pick.year, pick.genre].join(' · ')
      : [year, series ? 'TV Show' : kind === 'Music' ? 'Audio' : 'Movie', quality.exec(name)?.[0]]
          .filter(Boolean)
          .join(' · ');
  const episodeId: [number, number] | null = episode
    ? [Number(episode[1] ?? episode[3]), Number(episode[2] ?? episode[4])]
    : null;
  return { title, sub, kind, pick, year: year ? Number(year) : null, episode: episodeId };
}

/** Keep source links, paths, episode labels and release tags out of catalog requests. */
export function catalogQuery(item: Media) {
  const { title, year, episode, kind } = describeMedia(item);
  const clean = title.replace(/\s+(?:season\s*\d+|s\d{1,3}|episode\s*\d+)\b.*$/i, '').trim();
  if (
    kind === 'Music' ||
    !clean ||
    /[\\/|?#]|^(?:magnet|https?|drift-local):|^[0-9a-f]{32,64}$/i.test(clean) ||
    marked(item.title + ' ' + (item.torrentName ?? ''))
  )
    return null;
  return { title: clean, year, tv: kind === 'TV Shows', episode };
}
