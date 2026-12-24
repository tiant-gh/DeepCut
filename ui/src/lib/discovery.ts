// SPDX-License-Identifier: MIT OR Apache-2.0
import { marked, type Media } from './collection';
import { titleKey } from './filmCatalog';
export { titleKey } from './filmCatalog';
import type { SearchResultDto } from './ipc';

export interface TitleInfo {
  id: string;
  title: string;
  kind: string;
  year: number | null;
  rating: number | null;
  genres: string[];
  countries?: string[];
  cast: string;
  episodes?: Record<string, string>;
  runtime: string;
  description: string;
  poster: string | null;
  restricted: boolean;
}

export interface Listing extends Media {
  key: string;
  year: number | null;
  tv: boolean;
  episode: string;
  uploaded: number;
  rows: SearchResultDto[];
  details?: TitleInfo | null;
  feature?: { label: string; note: string; plot: string };
  versions?: Episode<SearchResultDto>[];
}

export function isListing(item: Media): item is Listing {
  return 'rows' in item && 'uploaded' in item;
}

export function caption(item: Listing): string {
  if (!item.rows.length) return [item.year, 'Search sources'].filter(Boolean).join('  ·  ');
  const info = item.details;
  return [
    item.versions && item.versions.length > 1
      ? String(item.versions.length) + ' releases'
      : item.episode || info?.year || item.year,
    info?.genres[0] ?? item.rows[0]?.quality.resolution ?? (item.tv ? 'TV Show' : 'Movie'),
  ]
    .filter(Boolean)
    .join('  ·  ');
}

// Only submit the clean prefix to IMDb. Do not invent a premiere year from an
// airdate or merge different years of remakes or cuts of different episodes.
export function identify(raw: string, tv: boolean, archive: boolean) {
  if (marked(raw) || /[|\\/]|https?:|magnet:|www\.|[a-f0-9]{32,}/i.test(raw)) return null;
  const text = raw
    .replace(/^(?:\s*\[[^\]]{1,45}\]\s*[-–]?\s*)+/, '')
    .replace(/[._]+/g, ' ')
    .replace(/\s+/g, ' ')
    .trim();
  const ep =
    /\b(?:s(\d{1,3})\s*[- ]?\s*(?:e(?:p(?:isode)?)?\s*(\d{1,4}))?|(\d{1,2})x(\d{1,3})|season\s*(\d{1,3})(?:\s*[- ]?\s*(?:ep(?:isode)?|e)\s*(\d{1,4}))?)\b/i.exec(
      text,
    );
  const daily = /\b((?:19|20)\d\d)[ -](0[1-9]|1[0-2])[ -]([0-2]\d|3[01])\b/.exec(text);
  if (!tv && (ep || daily || /\bep(?:isode)?\s*\d+\b/i.test(text))) return null;
  if (tv && !ep && !daily && !archive) return null;
  const anchor = ep ?? daily;
  const prefix =
    text
      .slice(0, anchor?.index)
      .split(
        /\b(?:2160p|1080[pi]|720p|480p|4k|bluray|web[ -]?(?:dl|rip)|hdtv|dvdrip|x26[45]|hevc)\b/i,
      )[0] ?? '';
  const parts = /^(.+)[\s([-]+((?:19|20)\d{2})\b/.exec(prefix.trim());
  if (!tv && !parts && !archive) return null;
  const year = parts?.[2] ? Number(parts[2]) : null;
  if (year !== null && year > new Date().getFullYear() + 1) return null;
  const title = (parts?.[1] ?? prefix).replace(/[\s:•([)\]–-]+$/g, '').trim();
  if (
    !title ||
    title.length > 125 ||
    !/[\p{N}\p{L}]/u.test(title) ||
    /[<>{}?#]|\[[^\]]*$/.test(title)
  )
    return null;
  const season = ep?.[1] ?? ep?.[3] ?? ep?.[5];
  const num = ep?.[2] ?? ep?.[4] ?? ep?.[6];
  const episode = season
    ? 'S' + season.padStart(2, '0') + (num ? 'E' + num.padStart(2, '0') : '')
    : (daily?.[0].replaceAll(' ', '-') ?? '');
  return { key: titleKey(title, year, tv), title, year, episode, tv };
}

export function groupListings(
  rows: SearchResultDto[],
  tv: boolean,
  hidden: (item: Media) => boolean,
  limit = 20,
) {
  const groups = new Map<string, Listing>();
  for (const row of rows) {
    const uploaded = row.published == null ? 0 : Date.parse(row.published);
    const item = { title: row.title, source: row.link, infoHash: row.infoHash };
    if (row.adult || row.quality.kind !== 'video' || hidden(item) || !Number.isFinite(uploaded))
      continue;
    const id = identify(row.title, tv, row.link.startsWith('https://archive.org/download/'));
    if (!id) continue;
    const prev = groups.get(id.key);
    if (!prev) {
      const rows = [row];
      groups.set(id.key, {
        ...item,
        ...id,
        uploaded,
        rows,
        ...(id.episode ? { versions: [{ code: id.episode, rows }] } : {}),
      });
    } else if (prev.versions && id.episode) {
      addEpisode(prev.versions, id.episode, row);
    } else if (!prev.versions && !id.episode && !prev.rows.some((r) => r.key === row.key)) {
      prev.rows.push(row);
    }
  }
  return [...groups.values()].slice(0, limit).map((item) => {
    const latest = latestAvailable(item.versions);
    return latest && item.episode !== latest ? selectEpisode(item, latest) : item;
  });
}

// A fresh torrent or a new episode of an old show is not a new premiere.
// When the release year is unknown, retain the provider's upload ordering.
export function releaseYear(item: Listing, year: number) {
  const premiere = item.details?.year ?? item.year;
  return premiere && premiere <= year ? premiere : 0;
}
export function recentFirst<T extends Listing>(items: T[], year: number) {
  return items.sort(
    (a, b) => releaseYear(b, year) - releaseYear(a, year) || b.uploaded - a.uploaded,
  );
}

export function titleQuery(item: Listing): string {
  return [item.title, item.episode || item.year].filter(Boolean).join(' ');
}

export interface Episode<T> {
  code: string;
  rows: T[];
}

function addEpisode<T extends { key: string }>(episodes: Episode<T>[], code: string, row: T) {
  const match = episodes.find((entry) => entry.code === code);
  if (!match) episodes.push({ code, rows: [row] });
  else if (!match.rows.some((r) => r.key === row.key)) match.rows.push(row);
}

const episodeOrder = new Intl.Collator('en', { numeric: true });

// Compare release codes rather than upload times: an old episode can be re-encoded today.
// A season pack does not tell us which individual episodes it contains.
export function newestEpisode(codes: string[]) {
  const numbered = codes.filter((code) => /^S\d{2,3}E\d{2,4}$/.test(code));
  const dated = codes.filter((code) => /^\d{4}-\d{2}-\d{2}$/.test(code));
  return (numbered.length ? numbered : dated).sort(episodeOrder.compare).at(-1);
}

export function latestAvailable(versions?: Episode<SearchResultDto>[]) {
  if (!versions) return;
  return newestEpisode(
    versions
      .filter(({ rows }) =>
        rows.some(
          (r) =>
            !r.adult &&
            !r.suspicious &&
            r.health !== 'dead' &&
            (r.seeders ?? 0) > 0 &&
            r.quality.kind === 'video',
        ),
      )
      .map((v) => v.code),
  );
}

export function seasonName(code: string) {
  if (code.includes('-')) return code.slice(0, 4);
  const season = Number(code.slice(1).split('E')[0]);
  return season ? 'Season ' + String(season) : 'Specials';
}

export function episodeName(code: string, info?: TitleInfo | null) {
  if (code.includes('-')) return code;
  const number = code.split('E')[1];
  if (!number) return 'Season pack';
  return ['Episode ' + String(Number(number)), info?.episodes?.[code]].filter(Boolean).join(' · ');
}

// The episode guide is independent of the sources returned by the current search.
// A date-based release and a season pack can still be selected alongside the guide.
export function episodeCodes(codes: string[], info?: TitleInfo | null) {
  const guide = Object.keys(info?.episodes ?? {}).filter((code) => /^S\d{2,3}E\d{2,4}$/.test(code));
  return [...new Set([...codes, ...guide])];
}

export function selectEpisode(item: Listing, code: string): Listing {
  const rows = item.versions?.find((v) => v.code === code)?.rows;
  const row = rows?.[0];
  if (!row) {
    if (!item.tv || !Object.hasOwn(item.details?.episodes ?? {}, code)) return item;
    return { ...item, episode: code, rows: [], source: '', infoHash: null, uploaded: 0 };
  }
  return {
    ...item,
    episode: code,
    rows,
    uploaded: Date.parse(row.published ?? '') || 0,
    source: row.link,
    infoHash: row.infoHash,
  };
}

// Search providers can return nearby episodes, packs, remakes and similarly named
// shows. Only a matching release becomes playable under the selected episode.
export function withEpisodeResults(item: Listing, results: SearchResultDto[]): Listing {
  const names = [item.title, item.details?.title].map((title) => titleKey(title ?? '', null, true));
  const year = item.details?.year ?? item.year;
  const rows = results.filter((row) => {
    if (row.adult || row.quality.kind === 'notVideo' || row.quality.kind === 'audio') return false;
    const id = identify(row.title, true, false);
    return (
      id &&
      id.episode === item.episode &&
      names.includes(titleKey(id.title, null, true)) &&
      (!year || !id.year || year === id.year)
    );
  });
  if (!rows.length) return item;
  const versions = [
    ...(item.versions ?? []).filter((v) => v.code !== item.episode),
    { code: item.episode, rows },
  ];
  return selectEpisode({ ...item, versions }, item.episode);
}

// The chart is drawn from the local source snapshot only. No catalog-only
// titles, unrelated episodes, unseeded swarms, or estimates enter the ranking.
export function topRated(items: Listing[]) {
  const ids = new Set<string>();
  return items
    .filter(
      (item) =>
        item.details &&
        !item.details.restricted &&
        (item.details.rating ?? 0) >= 7 &&
        item.rows.some(
          (r) => !r.suspicious && !r.adult && r.health !== 'dead' && (r.seeders ?? 0) > 0,
        ),
    )
    .sort((a, b) => (b.details?.rating ?? 0) - (a.details?.rating ?? 0) || b.uploaded - a.uploaded)
    .filter(({ details }) => {
      if (!details?.id || ids.has(details.id)) return false;
      ids.add(details.id);
      return true;
    })
    .slice(0, 10);
}

export function resultIdentity(row: SearchResultDto) {
  if (row.adult || row.quality.kind !== 'video') return null;
  const tv = identify(row.title, true, false);
  if (tv) return tv;
  if (/^tv\b/i.test(row.category ?? '')) return null;
  return identify(row.title, false, row.link.startsWith('https://archive.org/download/'));
}

export function searchGroups(rows: SearchResultDto[], selected: Record<string, string>) {
  const series = new Map<string, Episode<SearchResultDto>[]>();
  const identities = new Map<string, ReturnType<typeof resultIdentity>>();
  for (const row of rows) {
    const id = resultIdentity(row);
    identities.set(row.key, id);
    if (!id?.episode) continue;
    const episodes = series.get(id.key) ?? [];
    addEpisode(episodes, id.episode, row);
    series.set(id.key, episodes);
  }
  const result: {
    row: SearchResultDto;
    id: ReturnType<typeof resultIdentity>;
    picker?: Episode<SearchResultDto>[];
  }[] = [];
  for (const row of rows) {
    const id = identities.get(row.key) ?? null;
    const episodes = id?.episode ? series.get(id.key) : null;
    if (!id || !episodes || episodes.length < 2) {
      const first = episodes?.[0]?.rows[0] === row;
      result.push({ row, id, ...(first ? { picker: episodes } : {}) });
      continue;
    }
    // One block at the best-ranked result's position, newest selection retained
    // while sources arrive. Never silently play an encode of a different episode.
    if (episodes[0]?.rows[0] !== row) continue;
    const current = episodes.find((v) => v.code === selected[id.key]) ?? episodes[0];
    current.rows.forEach((r, n) =>
      result.push({
        row: r,
        id: { ...id, episode: current.code },
        ...(n === 0 ? { picker: episodes } : {}),
      }),
    );
  }
  return result;
}
