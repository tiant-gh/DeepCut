// SPDX-License-Identifier: MIT OR Apache-2.0
import catalog from '../../../crates/torrentplayer-search/src/extra/films.json';

export const collections = catalog.shelves;
export type ShelfName = keyof typeof collections;
export const shelves = Object.keys(collections) as ShelfName[];
export function target(entry: string) {
  return { title: entry.slice(0, -5), year: Number(entry.slice(-4)), tv: false };
}
function normalized(name: string) {
  return name
    .normalize('NFKD')
    .toLowerCase()
    .replaceAll('&', 'and')
    .replace(/[^\p{N}\p{L}]/gu, '');
}
const aliases = new Map<string, string>();
export const identities = new Map<string, string>();
for (const [entry, movie] of Object.entries(catalog.titles)) {
  const { title, year } = target(entry);
  const key = 'movie:' + normalized(title) + ':' + String(year);
  identities.set(key, movie.id);
  if ('aliases' in movie)
    for (const alias of movie.aliases) {
      aliases.set('movie:' + normalized(alias) + ':' + String(year), key);
    }
}
export function titleKey(title: string, year: number | null, tv: boolean) {
  const key = [tv ? 'series' : 'movie', normalized(title), year].join(':');
  return aliases.get(key) ?? key;
}
