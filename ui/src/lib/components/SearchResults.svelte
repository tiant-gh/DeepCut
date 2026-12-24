<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
<script lang="ts">
  import { SvelteMap } from 'svelte/reactivity';
  import { untrack } from 'svelte';
  import { audioLabel } from '../audioLanguages';
  import { matchTitle } from '../discoveryCache';
  import { shelf, isAdult } from '../shelf.svelte';
  import {
    episodeCodes,
    latestAvailable,
    searchGroups,
    selectEpisode,
    type Listing,
    type TitleInfo,
  } from '../discovery';
  import EpisodePicker from './EpisodePicker.svelte';
  import Scores from './Scores.svelte';
  import Cover from './Cover.svelte';
  import { filmFor, art, describeMedia } from '../collection';
  import type { Snippet } from 'svelte';
  import { flip } from 'svelte/animate';
  import { fade, slide } from 'svelte/transition';
  import { toggled } from '../details';
  import ResultDetails from './ResultDetails.svelte';
  import { formatBytes } from '../format';
  import type { PreloadStatusDto, SearchResponseDto, SearchResultDto } from '../ipc';
  import {
    failedIndexerCount,
    formatPublished,
    holdOrder,
    preloadLabel,
    framePossible,
  } from '../search';
  import type { PreviewFrameDto } from '../ipc';
  import type { QueueEntryState } from '../queue';

  interface Props {
    response: SearchResponseDto;
    listing?: Listing | undefined;
    onEpisode?: (item: Listing) => void;
    activePage?: boolean;
    privateSearch?: boolean;
    isTorrentBusy: (source: string, infoHash?: string | null) => boolean;
    /** The backend's preload of the best pick, if any. */
    preload?: PreloadStatusDto | null;
    /** While the search runs, what it is still doing, for example `searching 12 more sources…`. */
    searching?: string | null;
    /** Keys of results whose torrent details are already fetched, so playing them starts sooner. */
    prefetched?: ReadonlySet<string>;
    /** Shown between the counts and the list, for example search filters. */
    filters?: Snippet;
    /** Pictures from inside the torrents, as `data:` URLs, by result key. */
    thumbnails?: ReadonlyMap<string, string>;
    /** The preloaded best pick's video, for a frame of its start. */
    frame?: PreviewFrameDto | null;
    onAdd: (result: SearchResultDto) => void;
    /** Adds a result and plays its video at once, skipping the file list. */
    onPlay?: ((result: SearchResultDto) => void) | undefined;
    /** Adds a result to the queue. */
    onQueue?: ((result: SearchResultDto) => void) | undefined;
    /** Whether this result is already queued, and where it is in playback. */
    queuedState?: ((result: SearchResultDto) => QueueEntryState | null) | undefined;
  }

  let {
    response,
    listing,
    onEpisode,
    activePage = true,
    privateSearch = false,
    isTorrentBusy,
    preload = null,
    searching = null,
    prefetched = new Set<string>(),
    filters,
    thumbnails = new SvelteMap<string, string>(),
    frame = null,
    onAdd,
    onPlay,
    onQueue,
    queuedState,
  }: Props = $props();

  // Rows slide to their new places as results arrive; less motion if the system asks for it.
  const reduceMotion =
    typeof window !== 'undefined' &&
    typeof window.matchMedia === 'function' &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  const MOVE_MS = reduceMotion ? 0 : 200;
  const FADE_MS = reduceMotion ? 0 : 150;

  // A frame a few seconds into the best pick's video (its start is preloaded), unless the
  // webview cannot decode it.
  let frameFailed = $state<string | null>(null);

  function showFrame(event: Event): void {
    const video = event.currentTarget as HTMLVideoElement;
    const at = Number.isFinite(video.duration) ? Math.min(5, video.duration / 10) : 5;
    video.currentTime = at;
  }

  // While the pointer or keyboard focus is in the list, rows keep their places and new results
  // go to the end, so what the user is about to click does not move. The ranked order returns
  // when they leave.
  let held = $state.raw<SearchResultDto[] | null>(null);
  // Rows whose details are open (several may be); they open in place, below the row.
  let expanded = $state.raw<ReadonlySet<string>>(new Set());

  function toggle(key: string): void {
    expanded = toggled(expanded, key);
  }

  // Unique per result and safe as an element id.
  const detailsId = (index: number): string => `result-details-${String(index)}`;
  let pointerIn = false;
  let focusIn = false;
  const rows = $derived(held === null ? response.results : holdOrder(held, response.results));

  let selections = $state.raw<Record<string, string>>({});
  const groups = $derived(searchGroups(rows, selections));
  let metadata = $state.raw<Record<string, TitleInfo | null>>({});
  // Enrich only parsed video titles, never the raw search or private releases.
  $effect(() => {
    if (!activePage || privateSearch || listing) return;
    const art = shelf.posters;
    const unique = new SvelteMap<
      string,
      NonNullable<ReturnType<typeof searchGroups>[number]['id']>
    >();
    for (const { row, id } of groups) {
      if (id && !isAdult({ title: row.title, source: row.link, infoHash: row.infoHash }))
        unique.set(id.key, id);
    }
    untrack(() => {
      metadata = Object.fromEntries(Object.entries(metadata).filter(([key]) => unique.has(key)));
    });
    const queue = [...unique.values()].slice(0, 40);
    let alive = true;
    const run = async () => {
      for (;;) {
        const id = queue.shift();
        if (!id) return;
        const details = await matchTitle(id, art, id.tv);
        if (!alive) return;
        metadata = { ...metadata, [id.key]: details };
      }
    };
    const timer = setTimeout(() => {
      for (let n = 0; n < 3; n++) void run();
    }, 220);
    return () => {
      alive = false;
      clearTimeout(timer);
    };
  });
  function updateHold(): void {
    if (pointerIn || focusIn) {
      held ??= response.results;
    } else {
      held = null;
    }
  }

  const failed = $derived(failedIndexerCount(response.indexers));

  function signal(r: SearchResultDto) {
    if (r.suspicious || r.seeders === null) return { text: 'Unknown', level: 0 };
    if (!r.seeders) return { text: 'No seeds', level: 0 };
    if (r.seeders < 3) return { text: 'Limited', level: 1 };
    if (r.seeders < 10) return { text: 'Fair', level: 2 };
    return r.seeders < 50 ? { text: 'Good', level: 3 } : { text: 'Strong', level: 4 };
  }
  function warning(r: SearchResultDto) {
    const q = r.quality;
    if (r.suspicious) return 'Unverified seed count';
    if (q.camera) return 'Camera copy';
    if (q.suspectSize) return 'Unusually small for 4K';
    if (q.playable === 'needsFullPlayer' || q.playable === 'unlikely')
      return 'May need another player';
    if (q.audioPlays === false) return 'Audio may be unsupported';
    return null;
  }
</script>

<section class="results" aria-label="Search results">
  {#if !listing || response.excludedAdult || searching || failed}
    <p class="counts">
      {response.results.length} result{response.results.length === 1 ? '' : 's'}
      {#if groups.length < rows.length}
        · {groups.length} shown for this selection
      {/if}
      {#if response.excludedAdult > 0}
        · {response.excludedAdult} adult result{response.excludedAdult === 1 ? '' : 's'} hidden
      {/if}
      {#if searching}
        · <span class="pending"><span class="dot" aria-hidden="true"></span>{searching}</span>
      {:else if failed > 0}
        · {failed} of {response.indexers.length} indexers did not respond
      {/if}
    </p>
  {/if}

  {@render filters?.()}

  {#if response.results.length === 0}
    {#if !searching}
      <p class="empty">
        {listing?.episode
          ? 'No matching sources for ' +
            listing.episode +
            '. Choose another episode or search again.'
          : 'Nothing found. Try different or fewer words.'}
      </p>
    {/if}
  {:else}
    <ul
      onpointerenter={() => {
        pointerIn = true;
        updateHold();
      }}
      onpointerleave={() => {
        pointerIn = false;
        updateHold();
      }}
      onfocusin={() => {
        focusIn = true;
        updateHold();
      }}
      onfocusout={(event) => {
        focusIn = event.currentTarget.contains(event.relatedTarget as Node | null);
        updateHold();
      }}
    >
      {#each groups as group, index (group.picker && group.id ? 'series:' + group.id.key : group.row.key)}
        {@const result = group.row}
        {@const id = group.id}
        {@const details = listing?.details ?? (!privateSearch && id ? metadata[id.key] : null)}
        {@const preloaded = preloadLabel(preload, result.infoHash)}
        {@const item = { source: result.link, title: result.title, infoHash: result.infoHash }}
        {@const film = filmFor(item)}
        {@const poster =
          !isAdult(item) && shelf.posters && !details?.restricted ? details?.poster : null}
        {@const picture = poster ?? thumbnails.get(result.key) ?? (film ? art(film) : undefined)}
        {@const open = expanded.has(result.key)}
        {@const queued = queuedState?.(result) ?? null}
        {@const info = describeMedia(item)}
        {@const q = result.quality}
        {@const audio = audioLabel(result)}
        {@const availability = signal(result)}
        {@const busy = isTorrentBusy(result.link, result.infoHash)}
        <li
          hidden={!!details?.restricted && !shelf.allow}
          class:best={result.bestPick}
          animate:flip={{ duration: MOVE_MS }}
          in:fade={{ duration: FADE_MS }}
        >
          {#if !listing && group.picker && id}
            {@const versions = group.picker}
            {@const codes = episodeCodes(
              versions.map((v) => v.code),
              onEpisode ? details : null,
            )}
            {#if codes.length > 1 || latestAvailable(versions)}
              <EpisodePicker
                title={details?.title ?? id.title}
                {codes}
                latest={latestAvailable(versions)}
                selected={id.episode}
                info={details}
                choose={(code: string) => {
                  if (versions.some((v) => v.code === code)) {
                    selections = { ...selections, [id.key]: code };
                  } else if (details && !details.restricted && onEpisode) {
                    const series = {
                      ...item,
                      ...id,
                      details,
                      versions,
                      rows: [result],
                      uploaded: Date.parse(result.published ?? '') || 0,
                    };
                    const selected = selectEpisode(series, code);
                    if (selected.episode === code) onEpisode(selected);
                  }
                }}
              />
            {/if}
          {/if}
          <div class="row" class:portrait={!!poster}>
            <button
              class="thumb"
              aria-label={'Show details for ' + info.title}
              onclick={() => {
                toggle(result.key);
              }}
            >
              {#if result.bestPick && frame && frame.infoHash === result.infoHash && frameFailed !== frame.url && framePossible(result.quality)}
                <video
                  src={frame.url}
                  muted
                  playsinline
                  preload="metadata"
                  tabindex="-1"
                  disablepictureinpicture
                  onloadedmetadata={showFrame}
                  onerror={() => {
                    frameFailed = frame.url;
                  }}
                ></video>
              {:else if picture}
                <img src={picture} alt="" loading="lazy" decoding="async" />
              {:else}
                <Cover {item} />
              {/if}
            </button>
            <div class="info">
              <div class="badges">
                {#if result.bestPick}<span class="pick">Top Pick</span>{/if}
                {#if result.adult}<span>18+</span>{/if}
                {#if q.resolution}<span>{q.resolution === '2160p' ? '4K' : q.resolution}</span>{/if}
                {#if q.hdr}<span>HDR</span>{/if}
                {#if q.source}<span>{q.source}</span>{/if}
                {#if q.container}<span>{q.container}</span>{/if}
                {#if q.kind === 'video' || (q.kind === 'unknown' && audio.source !== 'unknown')}
                  <span
                    class="audio-language"
                    class:known={audio.source !== 'unknown'}
                    title={audio.detail}
                  >
                    <svg viewBox="0 0 24 24" aria-hidden="true">
                      <path d="M4 9h4l5-4v14l-5-4H4zM16 9a4 4 0 0 1 0 6m3-9a8 8 0 0 1 0 12" />
                    </svg>
                    {audio.source === 'file' ? 'File audio' : 'Audio'}: {audio.text}
                  </span>
                {/if}
                {#if id?.episode}<span>{id.episode}</span>{:else if info.kind === 'TV Shows'}<span
                    >{info.sub}</span
                  >{/if}
              </div>
              <button
                class="name"
                title={result.title}
                aria-expanded={open}
                aria-controls={detailsId(index)}
                onclick={() => {
                  toggle(result.key);
                }}>{details?.title || id?.title || info.title}</button
              >
              {#if !listing && details && !isAdult(item)}
                <Scores info={details} compact />
              {/if}
              <div class="line">
                {[
                  !listing && details?.genres[0],
                  id?.episode
                    ? null
                    : (details?.year ?? result.title.match(/\b(?:19|20)\d{2}\b/)?.[0]),
                  result.sizeBytes ? formatBytes(result.sizeBytes) : null,
                  q.codec,
                  q.audio,
                  ...result.indexers.slice(0, 2),
                ]
                  .filter(Boolean)
                  .join('  ·  ')}
              </div>
              {#if warning(result)}<span class="warning">{warning(result)}</span>{/if}
            </div>
            <div class="signal" title={result.reason}>
              <div class="strength">
                <div class="bars" aria-hidden="true">
                  {#each [1, 2, 3, 4] as n (n)}<i
                      class:lit={availability.level >= n}
                      style:height={String(3 + n * 3) + 'px'}
                    ></i>{/each}
                </div>
                {availability.text}
              </div>
              <div class="source">
                {result.seeders === null || result.suspicious
                  ? 'Seeds unknown'
                  : String(result.seeders) + (result.seeders === 1 ? ' seeder' : ' seeders')}
              </div>
            </div>
            <div class="actions">
              {#if onPlay}<button
                  class="play action prominent"
                  title="Play and download to this device"
                  disabled={busy}
                  onclick={() => {
                    onPlay(result);
                  }}
                  ><svg viewBox="0 0 24 24"
                    ><path d="M5 4Q5 2 7 3L21 11Q22 12 21 13L7 21Q5 22 5 20Z" /></svg
                  >{busy ? 'Opening…' : 'Play'}</button
                >{/if}
              {#if onQueue}<button
                  class="action round"
                  disabled={queued !== null}
                  title={queued ? 'In Library' : 'Download to this device'}
                  aria-label={(queued ? 'In Library: ' : 'Download ') + info.title}
                  onclick={() => {
                    onQueue(result);
                  }}
                  ><svg viewBox="0 0 24 24"
                    ><path
                      d={queued ? 'M5 12l5 5L20 7' : 'M12 3v12m-5-5 5 5 5-5M5 16v4h14v-4'}
                    /></svg
                  ></button
                >{/if}
              <button
                class="action round more"
                aria-expanded={open}
                aria-controls={detailsId(index)}
                aria-label={'Details for ' + info.title}
                title="Details and files"
                onclick={() => {
                  toggle(result.key);
                }}>•••</button
              >
            </div>
          </div>
          {#if open}
            <div transition:slide={{ duration: MOVE_MS }}>
              <div class="extra">
                <button
                  class="action"
                  disabled={busy}
                  onclick={() => {
                    onAdd(result);
                  }}>Choose Files</button
                >
                {preloaded ?? (prefetched.has(result.key) ? 'Details ready' : '')}
                {formatPublished(result.published)}
              </div>
              {#if !listing && details?.description && !isAdult(item)}<p class="synopsis">
                  {details.description}
                </p>{/if}
              <ResultDetails {result} id={detailsId(index)} />
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  .results {
    container-type: inline-size;
  }
  .counts,
  .empty {
    font-size: 13px;
    color: var(--text-muted);
    margin: 8px 0 15px;
  }
  .pending {
    color: var(--secondary);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  li {
    border-bottom: 1px solid var(--line);
    padding: 16px 12px;
  }
  li.best {
    border: 1px solid var(--line);
    background: var(--panel);
    border-radius: 18px;
  }
  .row {
    display: grid;
    grid-template-columns: clamp(144px, 17cqw, 258px) minmax(0, 1fr) 125px auto;
    align-items: center;
    gap: clamp(15px, 1.7cqw, 28px);
  }
  button {
    font: inherit;
    color: inherit;
    cursor: pointer;
    background: none;
    border: 0;
    padding: 0;
  }
  .thumb {
    display: block;
    position: relative;
    overflow: hidden;
    aspect-ratio: 16/9;
    border-radius: 11px;
    background: #222224;
  }
  .thumb img,
  .thumb video {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .row.portrait {
    grid-template-columns: 82px minmax(0, 1fr) 115px auto;
  }
  .portrait .thumb {
    aspect-ratio: 2/3;
  }
  .synopsis {
    max-width: 68ch;
    line-height: 1.5;
    color: var(--text-muted);
    font-size: 15px;
  }
  .info {
    min-width: 0;
  }
  .badges,
  .actions,
  .play,
  .round,
  .extra,
  .strength,
  .bars {
    display: flex;
    align-items: center;
  }
  .badges {
    flex-wrap: wrap;
    gap: 5px;
    margin-bottom: 6px;
  }
  .badges span {
    font-size: 11px;
    line-height: 18px;
    font-weight: 590;
    background: var(--surface-control);
    color: var(--secondary);
    letter-spacing: 0.01em;
    padding: 0 6px;
    border-radius: 5px;
  }
  .badges .audio-language {
    display: inline-flex;
    gap: 4px;
    align-items: center;
    color: var(--text-muted);
    overflow-wrap: anywhere;
  }
  .badges .audio-language.known {
    color: var(--text);
  }
  .audio-language svg {
    flex: none;
    width: 15px;
    height: 15px;
  }
  .badges span.pick {
    background: var(--accent);
    color: var(--on-primary);
  }
  .name {
    font-size: clamp(18px, 1.75cqw, 27px);
    font-weight: 650;
    letter-spacing: -0.03em;
    line-height: 1.34;
    text-align: left;
    overflow-wrap: anywhere;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .line,
  .source,
  .warning,
  .extra {
    margin-top: 7px;
    font-size: 13px;
    color: var(--text-muted);
    white-space: nowrap;
    text-overflow: ellipsis;
    overflow: hidden;
  }
  .warning {
    color: var(--warning);
    display: block;
  }
  .signal {
    font-size: 14px;
    font-weight: 550;
  }
  .source {
    font-size: 12px;
    font-weight: 450;
  }
  .strength {
    gap: 8px;
  }
  .bars {
    align-items: flex-end;
    gap: 2px;
  }
  i {
    width: 3px;
    border-radius: 1px;
    background: var(--hover);
  }
  i.lit {
    background: var(--text);
  }
  .actions {
    gap: 9px;
  }
  .play,
  .round,
  .extra button {
    background: var(--surface-control);
    justify-content: center;
    border-radius: 24px;
    width: 38px;
    height: 38px;
    font-size: 14px;
    font-weight: 590;
  }
  .extra {
    gap: 14px;
    margin: 12px 0;
  }
  .extra button {
    width: auto;
    padding: 0 17px;
    color: var(--text);
  }
  .play {
    width: auto;
    padding: 0 19px;
    gap: 6px;
    background: var(--primary);
    color: var(--on-primary);
  }
  svg {
    width: 19px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .play svg {
    fill: currentColor;
    stroke: none;
    width: 16px;
  }
  .more {
    font-size: 11px;
    letter-spacing: 0.04em;
  }
  .round:hover:enabled,
  .extra button:hover {
    background: var(--hover);
  }
  .play:hover:enabled {
    background: var(--accent);
  }
  button:disabled {
    opacity: 0.6;
    cursor: default;
  }
  @container (max-width:960px) {
    .row {
      grid-template-columns: 140px minmax(0, 1fr) 105px auto;
      gap: 14px;
    }
    .actions {
      gap: 6px;
    }
    .play {
      padding: 0 15px;
    }
    .line {
      font-size: 12px;
    }
  }

  .actions .round {
    width: var(--control);
    height: var(--control);
  }
  .actions .round svg {
    flex: none;
    width: 21px;
  }
  .row {
    gap: 20px;
  }
  .counts,
  .line,
  .extra {
    font-size: 14px;
  }
  .badges {
    gap: 6px;
    margin-bottom: 8px;
  }
  .badges span {
    font-size: 12px;
    line-height: 22px;
    border-radius: 6px;
    padding: 0 7px;
  }
  .info .name {
    font-size: clamp(19px, 1.8cqw, 24px);
  }
  .line {
    line-height: 1.45;
    white-space: normal;
    overflow-wrap: anywhere;
  }
  .source {
    font-size: 13px;
  }
  .extra {
    flex-wrap: wrap;
  }
</style>
