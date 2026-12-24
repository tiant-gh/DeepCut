// SPDX-License-Identifier: MIT OR Apache-2.0
import { invoke } from '@tauri-apps/api/core';
import { marked } from './collection';
import { read, write } from './discoveryCache';

export const press = {
  nyt: ['The New York Times', 'www.nytimes.com'],
  guardian: ['The Guardian', 'www.theguardian.com'],
  ebert: ['RogerEbert.com', 'www.rogerebert.com'],
  indiewire: ['IndieWire', 'www.indiewire.com'],
} as const;
export type Publication = keyof typeof press;
export interface Article {
  headline: string;
  byline: string;
  preview: string;
  url: string;
  published: number;
  film: string;
  publisher: Publication;
}
export function safeArticle(url: string, publisher: Publication) {
  try {
    const u = new URL(url);
    return (
      u.protocol === 'https:' &&
      u.host === press[publisher][1] &&
      !u.username &&
      !u.password &&
      ((/^\/\d{4}\/\d{2}\/\d{2}\/movies\//.test(u.pathname) && publisher === 'nyt') ||
        u.pathname.startsWith(
          {
            nyt: '/movies/',
            guardian: '/film/',
            ebert: '/reviews/',
            indiewire: '/criticism/movies/',
          }[publisher],
        ))
    );
  } catch {
    return false;
  }
}
export function articles(xml: string, publisher: Publication): Article[] {
  if (typeof xml !== 'string' || /<!DOCTYPE|<!ENTITY/i.test(xml)) return [];
  const doc = new DOMParser().parseFromString(xml, 'application/xml');
  if (doc.querySelector('parsererror')) return [];
  const items: Article[] = [];
  for (const node of doc.querySelectorAll('channel > item')) {
    const field = (name: string) =>
      [...node.children].find((n) => n.localName === name)?.textContent.trim() ?? '';
    const text = (name: string) =>
      field(name)
        .replace(/<[^>]*>/g, ' ')
        .replace(/&amp;/g, '&')
        .replace(/&#(?:8217|39);/g, '’')
        .replace(/&quot;/g, '”')
        .replace(/\s+/g, ' ')
        .trim();
    const url = field('link'),
      headline = text('title'),
      published = Date.parse(field('pubDate'));
    if (
      !safeArticle(url, publisher) ||
      !headline ||
      !Number.isFinite(published) ||
      marked(headline)
    )
      continue;
    const preview = text('description')
      .replace(/Continue reading…?.*$/, '')
      .slice(0, 320);
    if (marked(preview)) continue;
    const film =
      publisher === 'ebert'
        ? headline
        : publisher === 'guardian'
          ? /^(.+?) review\b/i.exec(headline)?.[1]
          : /^[‘“](.+?)[’”] review\b/i.exec(headline)?.[1];
    items.push({
      url,
      headline: headline.slice(0, 220),
      preview,
      published,
      publisher,
      byline: text('creator').slice(0, 70),
      film: film?.slice(0, 120) ?? '',
    });
  }
  if (publisher === 'nyt') {
    const priority = (title: string) =>
      /stream|watch|recommend|best .*movies|movies .*best|picks|what to see/i.test(title)
        ? 2
        : /review/i.test(title)
          ? 1
          : 0;
    items.sort((a, b) => priority(b.headline) - priority(a.headline));
  }
  return items.slice(0, 5);
}
export async function readPress(publisher: Publication, force: boolean) {
  const key = 'press:' + publisher;
  const saved = await read<{ at: number; items: Article[] }>('feeds', key);
  if (!force && saved && Date.now() - saved.at < 3600000) return saved;
  try {
    const items = articles(await invoke<string>('film_press', { publisher }), publisher);
    if (items.length) {
      const value = { at: Date.now(), items };
      void write('feeds', key, value);
      return value;
    }
  } catch {
    /* Use the last successful issue when offline. */
  }
  return saved && Date.now() - saved.at < 86400000 ? saved : null;
}
