<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
<script lang="ts">
  import RatingMark from './RatingMark.svelte';
  import Scores from './Scores.svelte';
  import Cover from './Cover.svelte';
  import DownloadRing from './DownloadRing.svelte';
  import { caption, isListing, latestAvailable } from '../discovery';
  import { describeMedia, mediaKey, type Media } from '../collection';
  import { watchedFraction, resumePosition } from '../library';
  import type { LibraryItem } from '../ipc';
  import { isAdult } from '../shelf.svelte';
  import { formatTime } from '../seekbar';
  interface Props {
    heading: string;
    summary?: import('svelte').Snippet<[Media]>;
    total?: number;
    more?: () => void;
    onEdge?: (near: boolean) => void;
    toggleGrid?: () => void;
    hideHeading?: boolean;
    items: readonly Media[];
    onPlay: (item: Media) => void;
    onDetails?: (item: Media) => void;
    isBusy?: (item: Media) => boolean;
    grid?: boolean;
    posters?: boolean;
    transfer?: (item: Media) => { label: string; progress: number | null; paused: boolean } | null;
    onDownload?: (item: Media) => void;
    inLibrary?: (item: Media) => boolean;
    editorial?: boolean;
    ranked?: boolean;
    latestOffline?: (item: Media) => string | undefined;
    groupLabel?: (item: Media) => string | undefined;
  }
  let {
    heading,
    summary,
    total = 0,
    more,
    onEdge,
    toggleGrid,
    hideHeading = false,
    items,
    onPlay,
    onDetails,
    isBusy,
    grid = false,
    posters = false,
    transfer,
    onDownload,
    inLibrary,
    editorial = false,
    ranked = false,
    latestOffline,
    groupLabel,
  }: Props = $props();
  const rowId = $props.id();
  let track = $state<HTMLDivElement>();
  let before = $state(false),
    after = $state(false);
  let nearRow = false;
  function measure() {
    if (!track) return;
    before = track.scrollLeft > 3;
    const remaining = track.scrollWidth - track.scrollLeft - track.clientWidth;
    after = remaining > 3;
    if (nearRow && total > items.length && remaining < 280) more?.();
    onEdge?.(nearRow && !grid && remaining < 480);
  }
  $effect(() => {
    if (!items.length) return;
    if (!track) return;
    const watch = new ResizeObserver(measure);
    watch.observe(track);
    const frame = requestAnimationFrame(measure);
    return () => {
      watch.disconnect();
      cancelAnimationFrame(frame);
    };
  });
  $effect(() => {
    if (!track || (!total && !onEdge)) return;
    const observer = new IntersectionObserver(
      (entries) => {
        nearRow = entries.some((e) => e.isIntersecting);
        measure();
      },
      { rootMargin: '240px 0px' },
    );
    observer.observe(track);
    return () => {
      observer.disconnect();
      nearRow = false;
      onEdge?.(false);
    };
  });
  function scroll(direction: number) {
    if (!track) return;
    track.scrollBy({
      left:
        direction *
        (posters && track.firstElementChild
          ? (track.firstElementChild.getBoundingClientRect().width +
              parseFloat(getComputedStyle(track).columnGap)) *
            Number(getComputedStyle(track).getPropertyValue('--columns'))
          : track.clientWidth * 0.8),
      behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'instant' : 'smooth',
    });
  }
  function progress(item: Media) {
    return 'positionSecs' in item ? (item as LibraryItem) : null;
  }
  function subtitle(item: Media) {
    if (isListing(item)) return caption(item);
    const meta = describeMedia(item);
    const entry = progress(item);
    if (entry?.completed) return meta.kind === 'TV Shows' ? meta.sub + ' · Watched' : 'Watched';
    if (entry && resumePosition(entry) !== null) {
      const remaining = entry.durationSecs
        ? String(Math.max(1, Math.ceil((entry.durationSecs - entry.positionSecs) / 60))) +
          ' min left'
        : formatTime(entry.positionSecs);
      return meta.kind === 'TV Shows' ? meta.sub + ' · ' + remaining : remaining;
    }
    return meta.sub;
  }
</script>

{#if items.length}
  <section class="rail" aria-label={heading}>
    {#if !hideHeading}<header>
        <h2>
          {#if toggleGrid}
            <button
              class="expand"
              onclick={toggleGrid}
              aria-expanded={grid}
              title={grid ? 'Show all collections' : 'Browse all recommendations'}
            >
              {heading}<svg class:expanded={grid} viewBox="0 0 24 24" aria-hidden="true"
                ><path d="m9 5 7 7-7 7" /></svg
              >
            </button>
          {:else}{heading}{/if}{#if total}<span class="count">{total}</span>{/if}{#if ranked}<span
              class="chart"
              title="Ranked by IMDb rating"><RatingMark provider="IMDb" />Available now</span
            >{/if}
        </h2>
        {#if !grid && (before || after)}
          <div class="arrows">
            <button
              disabled={!before}
              aria-label={'Previous in ' + heading}
              onclick={() => {
                scroll(-1);
              }}><svg viewBox="0 0 24 24"><path d="m14 5-7 7 7 7" /></svg></button
            >
            <button
              disabled={!after}
              aria-label={'Next in ' + heading}
              onclick={() => {
                scroll(1);
              }}><svg viewBox="0 0 24 24"><path d="m9 5 7 7-7 7" /></svg></button
            >
          </div>
        {/if}
      </header>{/if}
    <div
      class="scroller"
      class:ranked
      class:grid
      class:posters
      bind:this={track}
      onscroll={measure}
    >
      {#each items as item, index (isListing(item) ? item.key : mediaKey(item))}
        {@const meta = describeMedia(item)}
        {@const listing = isListing(item) ? item : null}
        {@const latest = listing ? latestAvailable(listing.versions) : latestOffline?.(item)}
        {@const state = transfer?.(item)}
        {@const entry = progress(item)}
        {@const busy = isBusy?.(item) ?? false}
        {@const resume = entry && resumePosition(entry) !== null}
        {@const watched = resume ? watchedFraction(entry) : 0}
        {@const percent =
          state && state.progress !== null ? Math.floor(state.progress * 100) : null}
        {@const transferText = state
          ? [state.label, percent === null ? null : String(percent) + '% downloaded']
              .filter(Boolean)
              .join(' · ')
          : 'Available offline'}
        <article>
          <div class="card">
            <button
              class="tile"
              title={item.title}
              aria-describedby={[
                latest ? rowId + '-latest-' + String(index) : '',
                watched ? rowId + '-watched-' + String(index) : '',
                state !== undefined
                  ? rowId + '-transfer-' + String(index)
                  : listing?.details
                    ? rowId + '-scores-' + String(index)
                    : undefined,
              ]
                .filter(Boolean)
                .join(' ') || undefined}
              aria-label={listing
                ? (ranked
                    ? 'Top rated: '
                    : listing.rows.length
                      ? 'View sources for '
                      : 'Search sources for ') + listing.title
                : groupLabel?.(item)
                  ? 'Episodes of ' + meta.title
                  : (resume ? 'Resume ' : 'Play ') + meta.title}
              disabled={busy}
              onclick={() => {
                onPlay(item);
              }}
            >
              <div class="image">
                <Cover {item} poster={posters} />
                {#if latest}
                  <span
                    class="episode-tag"
                    class:local={!listing}
                    id={rowId + '-latest-' + String(index)}
                    title={listing
                      ? 'Latest available from your sources'
                      : 'Latest available offline'}
                  >
                    {listing ? 'Latest' : 'Offline'}
                    {latest}
                  </span>
                {/if}
                {#if !latest && state && meta.episode && !isAdult(item)}
                  <span class="episode-tag local">{meta.sub}</span>
                {/if}
                {#if ranked}<span class="ranking">{index + 1}</span>{/if}
                {#if state !== undefined}
                  <span
                    class="availability"
                    class:withPercent={percent !== null}
                    id={rowId + '-transfer-' + String(index)}
                    title={transferText}
                    role="img"
                    aria-label={transferText}
                  >
                    <DownloadRing
                      progress={state?.progress ?? null}
                      paused={state?.paused ?? false}
                      complete={state === null}
                    />
                    {#if percent !== null}{percent}%{/if}
                  </span>
                {/if}
                {#if isAdult(item)}<span class="badge">18+</span>{/if}
                {#if editorial && meta.pick}<span class="length">{meta.pick.runtime}</span>{/if}

                <div class="shade" class:busy>
                  <span
                    >{#if busy}<i></i>{:else if listing && !listing.rows.length}<svg
                        class="search"
                        viewBox="0 0 24 24"
                        ><circle cx="10" cy="10" r="7" /><path d="m15 15 6 6" /></svg
                      >{:else if listing}<svg viewBox="0 0 24 24"
                        ><path
                          d="M5 4h3v3H5zm5 0h10v3H10zm-5 6h3v3H5zm5 0h10v3H10zm-5 6h3v3H5zm5 0h10v3H10z"
                        /></svg
                      >{:else}<svg viewBox="0 0 24 24"
                        ><path d="M6 4Q6 2 8 3L21 11Q22 12 21 13L8 21Q6 22 6 20Z" /></svg
                      >{/if}</span
                  >
                </div>
                {#if watched}
                  <div
                    class="watch-progress"
                    id={rowId + '-watched-' + String(index)}
                    role="img"
                    title={subtitle(item)}
                    aria-label={String(Math.floor(watched * 100)) + '% watched · ' + subtitle(item)}
                  >
                    <div style:width={String(100 * watched) + '%'}></div>
                  </div>
                {/if}
              </div>
              <div class="label" class:full={listing !== null}>
                <strong>{listing ? listing.details?.title || listing.title : meta.title}</strong
                ><small>{groupLabel?.(item) ?? (state ? state.label : subtitle(item))}</small>
                {#if listing?.details}<Scores
                    id={rowId + '-scores-' + String(index)}
                    info={listing.details}
                    compact
                  />{/if}
              </div>
            </button>
            {#if onDetails}
              <button
                class="more"
                aria-label={'Details for ' + meta.title}
                title="Details and artwork"
                onclick={() => {
                  onDetails(item);
                }}>•••</button
              >
            {:else if editorial && onDownload}
              <button
                class="more plus"
                disabled={inLibrary?.(item)}
                aria-label={(inLibrary?.(item) ? 'In Library: ' : 'Download ') + meta.title}
                title={inLibrary?.(item) ? 'In Library' : 'Download'}
                onclick={() => {
                  onDownload(item);
                }}
              >
                <svg viewBox="0 0 24 24"
                  ><path
                    d={inLibrary?.(item) ? 'm5 12 5 5 10-10' : 'M12 3v12m-5-5 5 5 5-5M5 16v4h14v-4'}
                  /></svg
                ></button
              >
            {/if}
          </div>
          {@render summary?.(item)}
        </article>
      {/each}
    </div>
  </section>
{/if}

<style>
  .chart {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    vertical-align: middle;
    margin-left: 12px;
    color: var(--text-muted);
    font-size: 14px;
    letter-spacing: -0.01em;
    font-weight: 510;
  }
  .episode-tag {
    position: absolute;
    right: 9px;
    top: 10px;
    padding: 5px 9px;
    background: rgb(9 9 12 / 73%);
    color: #fff;
    backdrop-filter: blur(14px);
    box-shadow: inset 0 0 0 1px #ffffff24;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 590;
    font-variant-numeric: tabular-nums;
    letter-spacing: -0.01em;
  }
  .episode-tag.local {
    left: 9px;
    right: auto;
  }
  .ranking {
    color: white;
    position: absolute;
    top: 10px;
    left: 10px;
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    border-radius: 50%;
    background: var(--glass-dark);
    box-shadow: var(--rim);
    backdrop-filter: var(--blur);
    font-size: 17px;
    font-weight: 710;
    font-variant-numeric: tabular-nums;
  }
  .rail {
    container-type: inline-size;
    --width: clamp(205px, 20vw, 345px);
    margin: 0 0 23px;
    min-width: 0;
  }
  header,
  .arrows,
  button,
  .shade,
  .shade span {
    display: flex;
    align-items: center;
  }
  header {
    justify-content: space-between;
    margin-bottom: 1px;
    min-height: var(--compact);
  }
  h2 {
    margin: 0;
    font-size: clamp(20px, 1.73vw, 28px);
    line-height: 1.18;
    font-weight: 680;
    letter-spacing: -0.038em;
  }
  button {
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    justify-content: center;
    cursor: pointer;
  }
  button:disabled {
    cursor: default;
  }
  .expand {
    gap: 5px;
    letter-spacing: inherit;
  }
  .expand svg {
    width: 18px;
    stroke-width: 2.7;
    color: var(--text-muted);
  }
  .expand:hover svg {
    color: var(--text);
  }
  .expand svg.expanded {
    transform: rotate(90deg);
  }
  .arrows {
    gap: 6px;
  }
  .arrows button,
  .more {
    width: 27px;
    height: 27px;
    border-radius: 50%;
    color: var(--secondary);
    background: var(--surface-control);
  }
  .arrows button:hover:enabled,
  .more:hover {
    background: var(--hover);
  }
  .arrows button:disabled {
    opacity: 0.27;
  }
  svg {
    width: 16px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .scroller {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: var(--width);
    --gutter: clamp(14px, 1.38vw, 23px);
    gap: var(--gutter);
    overflow-x: auto;
    scroll-snap-type: x proximity;
    scroll-padding: var(--edge);
    scrollbar-width: none;
    margin: 0 calc(-1 * var(--edge));
    padding: 10px var(--edge) 6px;
  }
  .scroller.ranked {
    scroll-snap-type: none;
    overflow-anchor: none;
  }
  .scroller::-webkit-scrollbar {
    display: none;
  }
  /* Match the expanded grid exactly so opening a row doesn't resize the artwork. */
  .scroller.posters {
    --columns: 5;
    --width: calc((100% + var(--gutter)) / var(--columns) - var(--gutter));
  }
  @container (width < 1050px) {
    .scroller.posters {
      --columns: 4;
    }
  }
  @container (width < 790px) {
    .scroller.posters {
      --columns: 3;
    }
  }
  @container (width >= 1680px) {
    .scroller.posters {
      --columns: 6;
    }
  }
  @container (width >= 1960px) {
    .scroller.posters {
      --columns: 7;
    }
  }
  .scroller.grid {
    grid-template-columns: repeat(var(--columns), minmax(0, 1fr));
    grid-auto-flow: row;
    grid-auto-columns: unset;
    row-gap: 24px;
  }
  article {
    position: relative;
    min-width: 0;
    scroll-snap-align: start;
  }
  .card {
    position: relative;
  }
  .tile {
    width: 100%;
    display: block;
    text-align: left;
    border-radius: 13px;
  }
  .image {
    width: 100%;
    aspect-ratio: 16/9;
    border-radius: 13px;
    overflow: hidden;
    position: relative;
    background: #242429;
    isolation: isolate;
    box-shadow: 0 3px 12px #0002;
    transition:
      transform 0.23s ease,
      box-shadow 0.23s;
  }
  .image:after {
    position: absolute;
    inset: 0;
    content: '';
    border-radius: inherit;
    box-shadow: inset 0 0 0 1px var(--surface-control);
  }
  .posters .image {
    aspect-ratio: 2/3;
  }
  .tile:enabled:hover .image,
  .tile:focus-visible .image {
    transform: scale(1.025);
    box-shadow: 0 6px 16px #0005;
  }
  .label {
    display: grid;
    gap: 3px;
    padding: 10px 32px 0 2px;
  }
  .count {
    color: var(--text-muted);
    font-size: 14px;
    font-weight: 500;
    letter-spacing: 0;
    margin-left: 9px;
  }
  .shade svg.search {
    fill: none;
    stroke: currentColor;
  }
  .label.full {
    grid-template-rows: auto auto minmax(21px, auto);
    padding-right: 2px;
  }
  strong,
  small {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  strong {
    font-size: 15px;
    letter-spacing: -0.025em;
    font-weight: 590;
  }
  small {
    font-size: 13px;
    color: var(--text-muted);
    letter-spacing: -0.012em;
  }
  .more {
    position: absolute;
    right: 0;
    bottom: 9px;
    font-size: 11px;
    letter-spacing: 0.5px;
    background: transparent;
    color: var(--text-muted);
  }
  .plus {
    font-size: 21px;
    line-height: 1;
    background: var(--surface-control);
  }
  .plus svg {
    width: 16px;
    height: 16px;
  }
  .shade {
    position: absolute;
    inset: 0;
    opacity: 0;
    justify-content: center;
    background: #08080e55;
    transition: opacity 0.2s;
  }
  .shade span {
    height: 54px;
    width: 54px;
    background: #fffe;
    color: #14141a;
    border-radius: 50%;
    justify-content: center;
  }
  .shade svg {
    fill: currentColor;
    width: 20px;
    stroke: none;
  }
  .tile:hover .shade,
  .tile:focus-visible .shade,
  .busy {
    opacity: 1;
  }
  .length,
  .badge {
    position: absolute;
    background: #08080bd6;
    color: white;
    font-size: 11px;
    font-weight: 600;
    right: 9px;
    bottom: 9px;
    backdrop-filter: blur(8px);
  }
  .length,
  .badge {
    padding: 3px 6px;
    border-radius: 5px;
  }
  .badge {
    right: auto;
    bottom: auto;
    top: 9px;
    left: 9px;
  }
  .availability {
    position: absolute;
    top: 10px;
    right: 10px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    height: 30px;
    min-width: 30px;
    border-radius: 999px;
    font-size: 12px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    color: white;
    background: rgb(12 12 15 / 70%);
    box-shadow: inset 0 0 0 1px #ffffff2b;
    backdrop-filter: blur(12px);
    z-index: 1;
  }
  .availability.withPercent {
    padding: 0 10px 0 5px;
  }
  .watch-progress {
    position: absolute;
    bottom: 9px;
    left: 11px;
    right: 11px;
    background: rgb(118 118 122 / 66%);
    height: 4px;
    border-radius: 8px;
    overflow: hidden;
    box-shadow:
      0 1px 4px #0006,
      0 0 0 1px #0002;
  }
  .watch-progress div {
    background: white;
    height: 100%;
  }
  i {
    width: 16px;
    height: 16px;
    border: 2px solid #333;
    border-right-color: transparent;
    border-radius: 50%;
    animation: spin 1s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .image,
    .shade {
      transition: none;
    }
  }
</style>
