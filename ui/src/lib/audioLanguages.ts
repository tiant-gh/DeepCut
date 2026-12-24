// SPDX-License-Identifier: MIT OR Apache-2.0
import type { SearchResultDto } from './bindings/SearchResultDto';

type Release = Pick<SearchResultDto, 'title' | 'link'> & {
  previewAudio?: readonly (string | null)[];
};
export interface AudioLabel {
  languages: string[];
  text: string;
  detail: string;
  source: 'file' | 'listing' | 'unknown';
}

const aliases = {
  English: 'eng english en',
  Ukrainian: 'ukr ukrainian українська укр',
  Russian: 'rus russian русский рус',
  Japanese: 'jpn japanese ja',
  Korean: 'kor korean ko',
  Chinese: 'chi zho chinese zh',
  Mandarin: 'cmn mandarin',
  Cantonese: 'yue cantonese',
  Spanish: 'spa esp spanish castellano latino es',
  French: 'fre fra french truefrench vff vfq fr',
  German: 'ger deu german deutsch de',
  Portuguese: 'por portuguese ptbr dublado pt',
  Italian: 'ita italian italiano it',
  Dutch: 'dut nld dutch nl',
  Danish: 'dan danish da',
  Finnish: 'fin finnish fi',
  Swedish: 'swe swedish sv',
  Norwegian: 'nor norwegian',
  Polish: 'pol polish pl',
  Turkish: 'tur turkish tr',
  Czech: 'cze ces czech cs',
  Hungarian: 'hun hungarian hu',
  Arabic: 'ara arabic ar',
  Hindi: 'hin hindi hi',
  Tamil: 'tam tamil ta',
  Telugu: 'tel telugu te',
  Malayalam: 'mal malayalam ml',
  Kannada: 'kan kannada kn',
  Bengali: 'ben bengali bn',
  Thai: 'tha thai th',
  Vietnamese: 'vie vietnamese vi',
  Indonesian: 'ind indonesian id',
  Persian: 'fas per persian farsi fa',
};
const names = new Map(
  Object.entries(aliases).flatMap(([language, words]) =>
    words.split(' ').map((word) => [word, language] as const),
  ),
);
const displayNames = new Intl.DisplayNames(['en'], { type: 'language', fallback: 'none' });
function trackName(tag: string): string | undefined {
  const code = tag.toLowerCase().split('-')[0] ?? '';
  if (!/^[a-z]{2,3}$/.test(code) || ['und', 'mul', 'mis', 'zxx'].includes(code)) return;
  return names.get(code) ?? displayNames.of(code);
}

const audio = /^(?:audio|dubs?|dubbed|dubbing|voice|aac\d*|ac3|eac3|dts|ddp?\d*)$/;
const subs =
  /^(?:(?:multi|hard|soft|forced|full|eng)?sub(?:title)?s?|subbed|srt|vtt|sdh|cc|hardsubbed|softsubbed|forced)$/;
const technical =
  /^(?:(?:19|20)\d{2}|s\d{1,3}(?:e\d{1,4})?|(?:480|576|720|1080|2160|4320)[pi]|4k|uhd|bluray|webrip|web|bdrip|hdr|[xh]26[45]|hevc|av1)$/;

function fromName(title: string): AudioLabel | null {
  const clean = title
    .slice(0, 700)
    .toLowerCase()
    .replace(/\bpt[-_. ]?br\b/g, 'ptbr')
    .replace(/\b(eng|english|jpn|ukr|rus|hindi|french|german)(dub(?:bed)?|audio)\b/g, '$1 $2');
  const tokens = clean.match(/[\p{L}\d]+/gu) ?? [];
  const languages = new Set<string>();
  const marker = tokens.findIndex((t) => technical.test(t));
  for (let i = 0; i < tokens.length; i++) {
    const token = tokens[i] ?? '';
    const language = names.get(token);
    if (!language) continue;
    const before = tokens[i - 1] ?? '';
    const after = tokens[i + 1] ?? '';
    const explicit =
      !subs.test(after) && !subs.test(before) && (audio.test(after) || audio.test(before));
    // Strip subtitle lists in either order, including "Subs: ENG / FRA".
    let left = i,
      right = i;
    while (left > 0 && names.has(tokens[left - 1] ?? '')) left--;
    while (right + 1 < tokens.length && names.has(tokens[right + 1] ?? '')) right++;
    if (
      subs.test(after) ||
      subs.test(before) ||
      (!explicit && (subs.test(tokens[left - 1] ?? '') || subs.test(tokens[right + 1] ?? '')))
    )
      continue;
    // Avoid interpreting movie titles and country codes as language tags.
    const bracketed = clean.includes('[' + token + ']') || clean.includes('(' + token + ')');
    if (!explicit && !bracketed && (marker < 0 || i <= marker || token.length < 3)) continue;
    languages.add(language);
  }
  if (/国语配音|普通话配音|国语音轨|国英双语|国粤双语/u.test(title)) languages.add('Mandarin');
  if (/粤语配音|粤语音轨|国粤双语/u.test(title)) languages.add('Cantonese');
  if (/英语原声|英语音轨|国英双语/u.test(title)) languages.add('English');
  const dual = /\bdual(?:[ ._-]*audio)?\b(?![ ._-]*sub)/i.test(title) || /双语音轨/u.test(title);
  const multi = /\bmulti(?:[ ._-]*audio|\d+)?\b(?![ ._-]*sub)/i.test(title);
  const dubbed = /\bdub(?:bed)?\b/i.test(title);
  const list = [...languages];
  const more = dual ? 'Dual audio' : multi ? 'Multiple languages' : dubbed ? 'Dubbed' : '';
  const text = list.length
    ? list.join(' + ') + ((dual || multi) && list.length === 1 ? ' + more' : '')
    : more;
  return text
    ? {
        languages: list,
        text,
        source: 'listing',
        detail: 'Listed in the release name. The file’s audio tracks haven’t been checked.',
      }
    : null;
}

export function audioLabel(result: Release): AudioLabel {
  if (result.previewAudio) {
    const tags = result.previewAudio.map((tag) => (tag ? trackName(tag) : undefined));
    const languages = [...new Set(tags.filter((name): name is string => !!name))];
    const text = !tags.length
      ? 'No audio track'
      : !languages.length
        ? 'Language unknown'
        : languages.join(' + ') + (tags.includes(undefined) ? ' + untagged' : '');
    return {
      languages,
      text,
      source: 'file',
      detail: 'From the preview file’s audio track tags. Other files in a pack may differ.',
    };
  }
  const listing = fromName(result.title);
  if (listing) return listing;
  if (result.link.startsWith('magnet:?')) {
    const name = new URLSearchParams(result.link.slice(8)).get('dn');
    if (name && name !== result.title) {
      const alternate = fromName(name);
      if (alternate) return alternate;
    }
  }
  return {
    languages: [],
    text: 'Not listed',
    source: 'unknown',
    detail: 'The release doesn’t identify an audio language. Subtitle languages are separate.',
  };
}
