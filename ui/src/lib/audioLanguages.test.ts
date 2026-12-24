// SPDX-License-Identifier: MIT OR Apache-2.0
import { expect, it } from 'vitest';
import { audioLabel } from './audioLanguages';

const label = (title: string) => audioLabel({ title, link: '' });
it('distinguishes language releases from titles, codecs and subtitles', () => {
  expect(label('D.3.2026.1080p.Ukr.mkv').languages).toEqual(['Ukrainian']);
  expect(label('Film.2025.1080p.ENG+JPN.Dual.Audio.AAC').languages).toEqual([
    'English',
    'Japanese',
  ]);
  expect(label('Movie (2026) Hindi Audio ENG Subs').languages).toEqual(['Hindi']);
  expect(label('Movie (2026) 1080p 日本語 国英双语 中英字幕').languages).toEqual([
    'Mandarin',
    'English',
  ]);
  for (const title of [
    'The English Patient (1996) BluRay AAC',
    'Film.2025.ENG.Subs',
    'Film 1080p Subs: ENG / FRA',
    'Film.2026.Dual.Audio',
    'Film.2026.MULTI',
    'Film.2026.English.subtitles',
    'Film.2026.Multi-Subs',
    'Film.2026.AAC.ENG.SRT',
    'Movie.2025.1080p.x264',
  ]) {
    expect(label(title).languages, title).toEqual([]);
  }
  expect(label('Film.2026.Dual.Audio').text).toBe('Dual audio');
  expect(label('Film.2026.Multi-Subs').source).toBe('unknown');
});
it('can read a display name but never takes language hints from tracker URLs', () => {
  const title = 'Film 2026';
  expect(
    audioLabel({
      title,
      link: 'magnet:?xt=urn:btih:test&dn=Film.2026.UKR&tr=https://example.org/eng',
    }).languages,
  ).toEqual(['Ukrainian']);
});
it('prioritizes actual preview tags, even if they contradict the title or are untagged', () => {
  const row = { title: 'Movie.2026.English.Audio', link: '' };
  expect(audioLabel({ ...row, previewAudio: ['ukr', 'uk-UA'] }).languages).toEqual(['Ukrainian']);
  expect(audioLabel({ ...row, previewAudio: [null] }).languages).toEqual([]);
  expect(audioLabel({ ...row, previewAudio: ['ja', 'eng', null] }).text).toBe(
    'Japanese + English + untagged',
  );
  expect(audioLabel({ ...row, previewAudio: [] }).text).toBe('No audio track');
});
