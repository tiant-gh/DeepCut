<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { errorMessage } from '../ipc';
  import type { SubtitleFileDto } from '../bindings/SubtitleFileDto';
  import { catalogQuery, type Media } from '../collection';
  import { rankSubtitles } from '../subtitles';
  import { isAdult } from '../shelf.svelte';
  let {
    media,
    streamId,
    back,
    pick,
  }: {
    media: Media;
    streamId: number;
    back: () => void;
    pick: (file: SubtitleFileDto) => void;
  } = $props();
  const query = $derived(catalogQuery(media));
  let term = $state('');
  let language = $state('');
  let matches = $state.raw<SubtitleFileDto[]>([]);
  let pending = $state(false);
  let message = $state('');
  const languages = $derived(
    [...new Set(matches.map((f) => f.label))].sort((a, b) => a.localeCompare(b)),
  );
  const versions = $derived(matches.filter((f) => f.label === language));

  async function search() {
    if (pending || isAdult(media)) return;
    const requested = catalogQuery({
      ...media,
      title: term.trim(),
      source: '',
      infoHash: null,
      torrentName: null,
    });
    matches = [];
    if (!requested || (requested.tv && !requested.episode)) {
      message = 'Enter a movie title, or a show and episode like North S02E04.';
      return;
    }
    pending = true;
    message = '';
    try {
      const results = await invoke<SubtitleFileDto[]>('find_subtitles', {
        streamId,
        title: requested.title,
        year: requested.year,
        episode: requested.episode,
      });
      const preferred = ['en', 'eng', ...navigator.languages].map((l) => l.split('-')[0]);
      matches = rankSubtitles(results, media.title);
      language =
        preferred
          .map((lang) => matches.find((f) => f.language?.split('-')[0] === lang)?.label)
          .find(Boolean) ??
        matches[0]?.label ??
        '';
      if (!matches.length)
        message = 'No matching tracks. Check the title and year or try another name.';
    } catch (reason) {
      message = errorMessage(reason);
    } finally {
      pending = false;
    }
  }
  onMount(() => {
    if (!query) return;
    term = [
      query.title,
      query.year ? '(' + String(query.year) + ')' : '',
      query.episode ? 'S' + String(query.episode[0]) + 'E' + String(query.episode[1]) : '',
    ]
      .filter(Boolean)
      .join(' ');
    if (!query.tv || query.episode) void search();
    else message = 'Add a season and episode, such as S02E04.';
  });
</script>

<div class="online">
  <button type="button" class="back" onclick={back}>‹ Subtitles</button>
  <h3>OpenSubtitles</h3>
  <form
    onsubmit={(event) => {
      event.preventDefault();
      void search();
    }}
  >
    <input
      type="search"
      aria-label="Movie or episode"
      placeholder="Movie or show S01E01"
      maxlength="170"
      bind:value={term}
    />
    <button type="submit" aria-label="Search subtitles" disabled={pending || !term.trim()}>
      <svg viewBox="0 0 24 24" aria-hidden="true"
        ><circle cx="10.5" cy="10.5" r="6.5" /><path d="M16 16 21 21" /></svg
      >
    </button>
  </form>
  {#if pending}
    <p role="status">Finding subtitles…</p>
  {:else if message}
    <p role="status">{message}</p>
  {:else if matches.length}
    <select aria-label="Subtitle language" bind:value={language}>
      {#each languages as lang (lang)}<option value={lang}>{lang}</option>{/each}
    </select>
    <div class="results">
      {#each versions as version, index (version.fileIndex)}
        <button
          type="button"
          onclick={() => {
            pick(version);
          }}
          title={version.fileName}
        >
          <strong>{version.label}{versions.length > 1 ? ' · ' + String(index + 1) : ''}</strong>
          <span>{version.fileName.replace(/\.(srt|vtt|ass|ssa)$/i, '').replaceAll('.', ' ')}</span>
        </button>
      {/each}
    </div>
    <p>DeepCut checks subtitle timing locally after the download finishes.</p>
  {/if}
</div>

<style>
  .online {
    padding: 4px 5px;
  }
  button,
  select {
    appearance: auto;
    border: none;
    color: inherit;
    text-align: left;
    font: inherit;
    font-size: 14px;
    border-radius: 10px;
    width: 100%;
    padding: 10px;
    background: transparent;
  }
  form {
    display: flex;
    align-items: center;
    border-radius: 10px;
    background: #ffffff14;
    margin: 12px 0 4px;
  }
  form:focus-within {
    box-shadow: inset 0 0 0 1px #ffffff60;
  }
  form input {
    width: 100%;
    min-width: 0;
    color: white;
    outline: none;
    border: 0;
    background: transparent;
    font: inherit;
    font-size: 14px;
    padding: 10px;
  }
  form button {
    width: auto;
    display: grid;
    place-items: center;
  }
  form svg {
    width: 18px;
    height: 18px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
  }
  select {
    background: #ffffff14;
    margin: 6px 0 8px;
  }
  button:hover {
    background: #ffffff15;
  }
  .back {
    color: #ddd;
    font-weight: 550;
    padding: 6px 8px;
  }
  h3 {
    font-size: 17px;
    letter-spacing: -0.035em;
    margin: 10px 8px 2px;
  }
  p,
  span {
    font-size: 12px;
    line-height: 1.4;
    color: #c6c6ca;
    overflow-wrap: anywhere;
  }
  p {
    margin: 6px 8px 10px;
  }
  strong {
    font-weight: 560;
  }
  span {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    margin-top: 4px;
  }
  .results {
    max-height: clamp(100px, calc(100vh - 430px), 340px);
    overflow: auto;
  }

  form,
  form button {
    border-radius: 24px;
  }
  form {
    padding: 2px 4px;
  }
  form input {
    font-size: 15px;
    padding-left: 14px;
  }
  button {
    min-height: 40px;
    font-size: 15px;
    cursor: pointer;
  }
  p,
  span {
    font-size: 13px;
  }
  h3 {
    font-size: 19px;
  }
  .back {
    padding-inline: 12px;
  }
</style>
