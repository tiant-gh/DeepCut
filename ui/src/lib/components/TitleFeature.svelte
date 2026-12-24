<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
<script lang="ts">
  import { episodeName, latestAvailable, type Listing } from '../discovery';
  import { formatBytes } from '../format';
  import TitleLinks from './TitleLinks.svelte';
  import Scores from './Scores.svelte';
  import Cover from './Cover.svelte';
  let {
    items,
    onView,
    detail = false,
    searching = false,
  }: {
    items: Listing[];
    onView: (item: Listing) => void;
    detail?: boolean;
    searching?: boolean;
  } = $props();
  let choice = $state('');
  const film = $derived(items.find((i) => i.key === choice) ?? items[0]);
  const info = $derived(film?.details);
  const uploaded = new Intl.DateTimeFormat(undefined, {
    month: 'short',
    day: 'numeric',
    hour: 'numeric',
    minute: '2-digit',
  });
  function step(direction: number) {
    const i = items.findIndex((x) => x.key === film?.key);
    choice = items[(i + direction + items.length) % items.length]?.key ?? '';
  }
</script>

{#if film}
  {@const current = film}
  {@const row = current.rows[0]}
  <section class="spot" class:detail aria-label={detail ? 'Title information' : 'Featured uploads'}>
    {#key current.key}
      <div class="stage"><Cover item={current} large /></div>
      <div class="copy">
        <div class="eyebrow">
          {#if !detail && current.feature}{current.feature.label}<i></i>{/if}
          {current.tv
            ? info?.kind === 'tvMiniSeries'
              ? 'Miniseries'
              : 'TV Show'
            : info?.kind === 'short'
              ? 'Short Film'
              : 'Movie'}
          {#if current.episode}<span
              >{!detail && current.episode === latestAvailable(current.versions)
                ? 'Latest · '
                : ''}{current.episode}</span
            >{/if}
        </div>
        <h2 class:long={(info?.title ?? current.title).length > 26}>
          {info?.title || current.title}
        </h2>
        <div class="facts">
          {#each [info?.year ?? current.year, info?.runtime, info?.genres
              .slice(0, detail ? 5 : 3)
              .join(', '), detail ? info?.countries?.join(', ') : ''].filter(Boolean) as value, k (k)}
            <span>{value}</span>
          {/each}
        </div>
        <Scores {info} />
        {#if !detail && current.feature}
          <p class="lead">{current.feature.note}</p>
          <p class="plot">{current.feature.plot}</p>
        {:else if info?.description}<p class="summary">{info.description}</p>
        {:else if info?.cast}<p class="summary">With {info.cast}</p>{/if}
        {#if detail || !info?.description}
          {@const availability = [
            current.episode ? episodeName(current.episode, info) : null,
            current.rows.length
              ? String(current.rows.length) + (current.rows.length === 1 ? ' source' : ' sources')
              : null,
            ...new Set(current.rows.map((r) => r.quality.resolution).filter(Boolean)),
            current.rows.length === 1 && row?.sizeBytes ? formatBytes(row.sizeBytes) : null,
          ]
            .filter(Boolean)
            .join(' · ')}
          <p class="availability" title={availability}>{availability}</p>
        {/if}
        {#if detail && info?.cast && info.description}<p class="cast">{info.cast}</p>{/if}
        {#if detail}<TitleLinks {info} title={current.title} />{/if}
        <div class="actions">
          <button
            class="primary action prominent"
            disabled={searching}
            onclick={() => {
              onView(current);
            }}
          >
            {#if detail}
              <svg viewBox="0 0 24 24"><circle cx="10" cy="10" r="7" /><path d="m15 15 6 6" /></svg>
              {searching ? 'Searching…' : 'Search all sources'}
            {:else}
              <svg viewBox="0 0 24 24"
                ><path d="M8 6h12M8 12h12M8 18h12M3 6h.5M3 12h.5M3 18h.5" /></svg
              > View sources
            {/if}
          </button>
          {#if detail && current.uploaded}<small
              title={'Listed by ' + (row?.indexers.join(', ') ?? '')}
              >Listed {uploaded.format(current.uploaded)}</small
            >{/if}
        </div>
      </div>
    {/key}
    {#if items.length > 1}
      <div class="pager">
        <button
          aria-label="Previous feature"
          onclick={() => {
            step(-1);
          }}><svg viewBox="0 0 24 24"><path d="m15 5-7 7 7 7" /></svg></button
        >
        {#each items as item (item.key)}
          <button
            class="dot"
            aria-label={'Feature ' + item.title}
            aria-pressed={current.key === item.key}
            onclick={() => {
              choice = item.key;
            }}><span></span></button
          >
        {/each}
        <button
          aria-label="Next feature"
          onclick={() => {
            step(1);
          }}><svg viewBox="0 0 24 24"><path d="m9 5 7 7-7 7" /></svg></button
        >
      </div>
    {/if}
  </section>
{/if}

<style>
  .spot {
    position: relative;
    overflow: hidden;
    border-radius: 21px;
    isolation: isolate;
    margin-bottom: 23px;
    background: #1b1b1f;
    min-height: clamp(300px, min(31vw, 43vh), 555px);
    display: flex;
    align-items: center;
    --art-left: 56%;
    box-shadow: 0 8px 22px #0002;
  }
  .stage {
    position: absolute;
    inset: 0;
    z-index: -1;
  }
  .stage:after {
    content: '';
    position: absolute;
    inset: 0;
    box-shadow: inset 0 0 0 1px #ffffff17;
    border-radius: 21px;
    background: linear-gradient(90deg, #08090df0, #090a0eb8 32%, transparent 71%);
  }
  .copy {
    padding: clamp(24px, 3.1vw, 60px);
    width: 53%;
    box-sizing: border-box;
  }
  .eyebrow,
  .facts,
  .actions,
  button,
  .pager {
    display: flex;
    align-items: center;
  }
  .eyebrow {
    gap: 12px;
    letter-spacing: 0.13em;
    text-transform: uppercase;
    font-weight: 660;
    font-size: 11px;
    color: #eeeef1c9;
  }
  .eyebrow i {
    height: 1px;
    width: 24px;
    background: #fff7;
  }
  .spot .lead {
    font:
      540 clamp(18px, 1.52vw, 26px)/1.25 'New York',
      Georgia,
      serif;
    letter-spacing: -0.019em;
    color: white;
    text-wrap: pretty;
    margin-top: 16px;
  }
  .spot .plot {
    margin-top: 8px;
    color: #efeff1d6;
    line-height: 1.4;
  }
  .spot:not(.detail) .copy {
    width: 59%;
    padding-right: 0;
  }
  .spot:not(.detail) {
    --art-left: 59%;
  }
  .eyebrow span {
    letter-spacing: 0.03em;
  }
  h2 {
    font-size: clamp(36px, 4.1vw, 83px);
    font-weight: 680;
    letter-spacing: -0.047em;
    line-height: 1.045;
    text-wrap: balance;
    margin: 10px 0 12px;
    overflow-wrap: anywhere;
  }
  h2.long {
    font-size: clamp(28px, 3vw, 58px);
  }
  .facts {
    gap: 5px 0;
    flex-wrap: wrap;
    color: #eeeff2da;
    font-size: clamp(13px, 1.1vw, 17px);
    font-weight: 540;
  }
  .facts span:not(:first-child):before {
    content: '·';
    margin: 0 9px;
    color: #fff9;
  }
  p {
    font-size: clamp(14px, 1.2vw, 18px);
    text-wrap: pretty;
    line-height: 1.46;
    color: #f2f2f4e3;
    letter-spacing: -0.009em;
    margin: 12px 0 0;
  }
  .spot:not(.detail) .summary,
  .spot:not(.detail) h2 {
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .spot:not(.detail) h2 {
    line-height: 1.32;
    margin-block: 3px;
  }
  .cast,
  .availability,
  small {
    font-size: 13px;
    color: #eff0f5b5;
  }
  .cast {
    margin-top: 8px;
  }
  .actions {
    gap: 16px;
    margin-top: 21px;
    flex-wrap: wrap;
  }
  button {
    background: none;
    color: inherit;
    padding: 0;
    border: none;
    cursor: pointer;
    font: inherit;
    justify-content: center;
  }
  .primary {
    background: white;
    color: #111115;
    border-radius: 99px;
    font-size: 15px;
    font-weight: 620;
    letter-spacing: -0.015em;
    gap: 8px;
    padding: 0 20px;
    height: 42px;
  }
  .primary:hover {
    background: #ebebef;
  }
  svg {
    width: 18px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .pager {
    position: absolute;
    right: 20px;
    bottom: 16px;
    gap: 2px;
  }
  .pager button:not(.dot) {
    width: 28px;
    height: 28px;
    border-radius: 50%;
    background: #09090f55;
    margin: 0 4px;
    backdrop-filter: blur(8px);
  }
  .pager button:hover:not(.dot) {
    background: #09090f99;
  }
  .pager svg {
    width: 14px;
  }
  .dot {
    height: 30px;
    padding: 0 3px;
  }
  .dot span {
    width: 6px;
    height: 6px;
    border-radius: 10px;
    background: #ffffff75;
  }
  .dot[aria-pressed='true'] span {
    width: 16px;
    background: white;
  }

  .spot:not(.detail) .stage :global(.inset) {
    right: 8%;
  }
  .detail {
    min-height: 260px;
  }
  @media (max-height: 690px) {
    .spot {
      min-height: 256px;
      margin-bottom: 16px;
    }
    .copy {
      padding: 20px 27px;
      width: 57%;
    }
    h2 {
      margin: 7px 0 10px;
    }
    .actions {
      margin-top: 14px;
    }
    .spot:not(.detail) .summary {
      -webkit-line-clamp: 2;
      line-clamp: 2;
    }
    .primary {
      height: 38px;
    }
    .pager {
      bottom: 10px;
      right: 12px;
    }
  }
  @media (max-width: 970px) {
    .actions {
      gap: 10px;
    }
    .primary {
      font-size: 14px;
      padding: 0 16px;
    }
    small {
      font-size: 12px;
    }
  }
  @media (prefers-reduced-motion: no-preference) {
    .copy,
    .stage {
      animation: appear 280ms ease-out;
    }
    .dot span,
    .primary {
      transition:
        width 180ms,
        background 180ms,
        transform 180ms;
    }
    .primary:hover {
      transform: scale(1.025);
    }
  }
  @keyframes appear {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
  }

  .pager {
    border-radius: var(--pill);
    padding: 3px;
    bottom: 14px;
    right: 17px;
    gap: 0;
  }
  .pager button:not(.dot) {
    width: 36px;
    height: 36px;
    margin: 0;
    background: none;
    backdrop-filter: none;
  }
  .pager svg {
    width: 17px;
  }
  .pager .dot {
    height: 36px;
    padding: 0 5px;
  }
  .spot:not(.detail) .stage :global(.inset) {
    bottom: clamp(64px, 16%, 84px);
    top: 7%;
    right: 6%;
  }
  .spot:not(.detail) .pager {
    right: 24%;
    transform: translateX(50%);
  }
  .spot {
    border-radius: 26px;
  }
  .stage:after {
    border-radius: 26px;
  }
  .copy {
    padding-block: clamp(23px, 3.2vh, 42px);
  }
  .actions {
    margin-top: 18px;
  }
  .cast,
  .availability {
    margin-top: 9px;
    line-height: 1.4;
  }
  .eyebrow {
    font-size: 12px;
  }
  .detail .copy {
    width: 60%;
    padding-block: clamp(20px, 2.8vh, 36px);
  }
  .detail h2 {
    font-size: clamp(30px, 3.35vw, 66px);
    margin: 8px 0;
  }
  .detail .summary {
    margin-top: 10px;
  }
  .detail .actions {
    margin-top: 14px;
    flex-wrap: nowrap;
  }
  .detail .primary {
    flex: none;
    min-width: 180px;
  }
  .detail .availability,
  .detail small {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
</style>
