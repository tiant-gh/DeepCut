// SPDX-License-Identifier: MIT OR Apache-2.0
import { titleKey, releaseYear, type Listing } from './discovery';

import { collections, shelves, target, type ShelfName } from './filmCatalog';

export const catalogRows = new Map<ShelfName, Listing[]>();
const membership = new Map<string, ShelfName[]>();
for (const name of shelves) {
  catalogRows.set(
    name,
    collections[name].map((entry) => {
      const t = target(entry);
      const key = titleKey(t.title, t.year, false);
      membership.set(key, [...(membership.get(key) ?? []), name]);
      return {
        ...t,
        key,
        source: 'catalog:' + key,
        infoHash: null,
        rows: [],
        episode: '',
        uploaded: 0,
      };
    }),
  );
}
export function collection(item: Listing) {
  return membership.get(item.key)?.[0];
}

// Original viewing notes keyed by title and release year, never attributed to a reviewer.
const notes: Record<string, string> = {
  'Minari 2020':
    'Watch how a boy’s idea of what a grandmother should be changes over a game of cards.',
  'The Witch 2015':
    'Listen to the family prayers. The words meant to protect this house slowly turn into accusations.',
  'The Brutalist 2024':
    'Look for the gap between the buildings László can imagine and the rooms he has to live in.',
  'We Live in Time 2024':
    'The scenes arrive out of order, so an ordinary breakfast can carry the weight of a whole relationship.',
  'The Whale 2022':
    'The living room barely changes. The way each visitor crosses it tells you how close they can get to Charlie.',
  'Indiana Jones and the Last Crusade 1989':
    'The best double act here is a father and son who can decipher ancient clues but barely understand each other.',
  'Harry Potter and the Chamber of Secrets 2002':
    'A familiar castle becomes a haunted house. Listen for what Harry hears inside its walls.',
  'Harry Potter and the Sorcerer’s Stone 2001':
    'The floating candles get the grand entrance, but the first shared sweets on the train make the magic feel real.',
  'Past Lives 2023': 'Watch the pauses. A few seconds on a New York sidewalk hold two whole lives.',
  'Moonlight 2016':
    'Three actors play Chiron. Look for the guarded glance that passes from one to the next.',
  'Aftersun 2022': 'A daughter’s home videos slowly become a portrait of what her camera missed.',
  'The Lighthouse 2019': 'The nearly square frame makes an island feel as cramped as a bunk bed.',
  'Parasite 2019': 'Follow the stairs. Every climb and descent tells you who has the upper hand.',
  'Anora 2024': 'The screwball pace makes the final stretch of quiet hit especially hard.',
  'Oppenheimer 2023':
    'Listen to the crowd. A roomful of stamping feet becomes more frightening than an explosion.',
  'The Departed 2006':
    'Two men are living each other’s lives, and even a ringing phone feels dangerous.',
  'Black Panther 2018':
    'Ruth E. Carter’s costumes tell you where each character belongs before anyone speaks.',
  'Iron Man 2008':
    'The best special effect is the sheer pleasure Tony Stark takes in building something.',
  'Guardians of the Galaxy 2014':
    'A battered cassette turns a space adventure into a surprisingly tender story about home.',
  'Thor Ragnarok 2017':
    'The joke is how little being a god helps when everyone around you has better comic timing.',
  'The Grand Budapest Hotel 2014':
    'Notice how the screen changes shape as the story slips from one era to another.',
  'La La Land 2016':
    'The opening dance turns a traffic jam into a promise. The last number asks what it cost.',
  'Brokeback Mountain 2005':
    'The wide Wyoming skies make the smallness of the life these men are allowed feel unbearable.',
  'The Banshees of Inisherin 2022':
    'A village has to take sides in a breakup between two men who used to go for a pint.',
  'In the Mood for Love 2000':
    'Each trip down the same narrow staircase feels a little more like a missed chance.',
  'Vertigo 1958': 'Watch the reds and greens. The color of a room can give away an obsession.',
  'Seven Samurai 1954':
    'By the time the rain comes, you know the village well enough to fight for it.',
  'Spirited Away 2001':
    'For all the wonders in the bathhouse, the quiet train ride may be the scene you keep.',
};
const essays = new Map(
  Object.entries(notes).map(([entry, note]) => {
    const t = target(entry);
    return [titleKey(t.title, t.year, false), note];
  }),
);

function synopsis(raw: string) {
  const text = raw.replace(/\s+/g, ' ').trim();
  if (
    text.length < 40 ||
    /^(no (overview|description)|plot (unknown|under wraps)|add a plot|n\/a|tbd)/i.test(text)
  )
    return '';
  if (text.length <= 235 && !/(?:\.\.\.|…)$/.test(text)) return text;
  const end = [...text.slice(0, 236).matchAll(/[.!?](?=\s)/g)].at(-1)?.index;
  return end && end > 39 ? text.slice(0, end + 1) : '';
}
export function features(
  items: Listing[],
  art: boolean,
  critics: (id: string) => number | null | undefined,
) {
  const year = new Date().getFullYear();
  const seen = new Set<string>();
  const shortList: Listing[] = [];
  for (const item of items) {
    const info = item.details;
    if (!info?.id || seen.has(info.id) || info.restricted || !info.title || (art && !info.poster))
      continue;
    const plot = synopsis(info.description);
    if (
      !plot ||
      !item.rows.some(
        (r) => !r.adult && !r.suspicious && r.health !== 'dead' && (r.seeders ?? 0) > 0,
      )
    )
      continue;
    const essay = essays.get(item.key);
    const score = critics(info.id);
    const shelf = collection(item);
    const label = essay
      ? 'The DeepCut Edit'
      : (shelf ?? (score != null && score >= 90 ? 'Critics’ choice' : 'Highly rated'));
    const note =
      essay ??
      (shelf?.startsWith('Oscar')
        ? 'Winner of the Academy Award for Best Picture.'
        : shelf?.startsWith('Sight')
          ? 'Selected by critics in Sight and Sound’s 2022 greatest films poll.'
          : shelf?.startsWith('Golden')
            ? 'A Golden Globe winner for Best Motion Picture.'
            : score != null && score >= 90
              ? String(score) + '% of critics on Rotten Tomatoes gave this a positive review.'
              : info.rating && info.rating >= 7
                ? 'IMDb viewers rated this ' +
                  (info.genres[0]?.toLowerCase() ?? '') +
                  (item.tv ? ' series ' : ' film ') +
                  info.rating.toFixed(1) +
                  ' out of 10.'
                : '');
    if (!note) continue;
    seen.add(info.id);
    shortList.push({ ...item, feature: { label, note, plot } });
  }
  return shortList.sort(
    (a, b) =>
      releaseYear(b, year) - releaseYear(a, year) ||
      Number(essays.has(b.key)) - Number(essays.has(a.key)) ||
      b.uploaded - a.uploaded,
  );
}
