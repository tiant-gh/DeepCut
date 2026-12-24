<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
<script lang="ts">
  import { shortcut } from '../platform';
  import type { SettingsSection } from '../settings';
  import type { StatusInfo } from '../stats';
  import { formatTime, type ThumbnailSource } from '../seekbar';
  import { subtitleGroups, subtitleMenuNote, type SubtitleOption } from '../subtitles';
  import {
    caption,
    captionStyles,
    styleIds,
    setCaption,
    sizes,
    backgrounds,
  } from '../captionStyle.svelte';
  import { describeMedia, marked, type Media } from '../collection';
  import { isAdult } from '../shelf.svelte';
  import type { SubtitleFileDto } from '../bindings/SubtitleFileDto';
  import type { Timing } from '../subtitleSync';
  import OnlineSubtitles from './OnlineSubtitles.svelte';
  import SeekBar from './SeekBar.svelte';

  interface Props {
    visible: boolean;
    paused: boolean;
    currentTime: number;
    duration: number;
    pieceMap: readonly number[];
    rate: number;
    muted: boolean;
    volume: number;
    fullscreen: boolean;
    canAirPlay: boolean;
    airPlaying: boolean;
    onAirPlay: (rect: DOMRect) => void;
    status: StatusInfo | null;
    menuOpen?: boolean;
    onTogglePlay: () => void;
    onSeek: (fraction: number) => void;
    onSeekBy: (seconds: number) => void;
    onRate: (rate: number) => void;
    onToggleMute: () => void;
    onVolume: (volume: number) => void;
    onToggleFullscreen: () => void;
    showTransport: boolean;
    onScrub: (dragging: boolean) => void;
    onHover: (inside: boolean) => void;
    /** Opens Settings over the player, at `section`. */
    onSettings: (section: SettingsSection) => void;
    /** Subtitle choices for the current stream. */
    subtitles?: readonly SubtitleOption[];
    media: Media;
    streamId: number;
    timing: Timing | null;
    timingStatus: string;
    onRefresh: () => void;
    findingEnglish: boolean;
    onPickOnline: (file: SubtitleFileDto) => void;
    onTiming: (change: number | 'reset' | 'auto') => void;
    /** The subtitle option showing, or null for off. */
    subtitle?: string | null;
    subtitleMenuOpen?: boolean;
    onSubtitle?: (id: string | null) => void;
    /** "Load subtitle file…": opens the file picker. */
    onLoadSubtitles?: () => void;
    /** Pictures for the seek bar, if any. */
    thumbnails?: ThumbnailSource | null;
  }

  let {
    visible,
    paused,
    currentTime,
    duration,
    pieceMap,
    rate,
    muted,
    volume,
    fullscreen,
    canAirPlay,
    airPlaying,
    onAirPlay,
    status,
    menuOpen = $bindable(false),
    onTogglePlay,
    onSeek,
    onSeekBy,
    onRate,
    onToggleMute,
    onVolume,
    onToggleFullscreen,
    showTransport,
    onScrub,
    onHover,
    onSettings,
    media,
    streamId,
    timing,
    timingStatus,
    onRefresh,
    findingEnglish,
    onPickOnline,
    onTiming,
    subtitles = [],
    subtitle = null,
    subtitleMenuOpen = $bindable(false),
    onSubtitle,
    onLoadSubtitles,
    thumbnails = null,
  }: Props = $props();

  let online = $state(false);
  const canFind = $derived(
    describeMedia(media).kind !== 'Music' &&
      !isAdult(media) &&
      !marked(media.title + ' ' + (media.torrentName ?? '')),
  );
  const groups = $derived(subtitleGroups(subtitles));
  const note = $derived(subtitleMenuNote(subtitles));
  // Unavailable skips stay focusable (aria-disabled, not disabled): reaching the start or end
  // must not drop keyboard focus to the page.
  const seekable = $derived(Number.isFinite(duration) && duration > 0);
  const canRewind = $derived(seekable && currentTime > 0);
  const canForward = $derived(seekable && currentTime < duration);

  function chooseSubtitle(id: string | null): void {
    subtitleMenuOpen = false;
    onSubtitle?.(id);
  }

  const RATES = [0.5, 0.75, 1, 1.25, 1.5, 1.75, 2, 2.5, 3];

  const rateLabel = (r: number): string => `${r.toString()}×`;
</script>

<div
  class="controls"
  class:visible
  role="group"
  aria-label="Playback controls"
  onpointerenter={() => {
    onHover(true);
  }}
  onpointerleave={() => {
    onHover(false);
  }}
  onfocusin={() => {
    onHover(true);
  }}
  onfocusout={() => {
    onHover(false);
  }}
>
  {#if showTransport && !subtitleMenuOpen && !menuOpen}
    <div class="transport">
      <button
        type="button"
        class="icon skip"
        aria-label="Rewind 10 seconds"
        title="Rewind 10 seconds (←)"
        aria-disabled={!canRewind}
        onclick={() => {
          if (canRewind) {
            onSeekBy(-10);
          }
        }}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path d="M4 10a8 8 0 1 1 1.7 8.2M4 10V4m0 6h6" />
          <text x="12" y="15.5" text-anchor="middle">10</text>
        </svg>
      </button>
      <button
        type="button"
        class="icon main"
        onclick={onTogglePlay}
        aria-label={paused ? 'Play' : 'Pause'}
      >
        {#if paused}
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8 5v14l11-7z" /></svg>
        {:else}
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 5h4v14H7zM13 5h4v14h-4z" /></svg>
        {/if}
      </button>

      <button
        type="button"
        class="icon skip"
        aria-label="Forward 10 seconds"
        title="Forward 10 seconds (→)"
        aria-disabled={!canForward}
        onclick={() => {
          if (canForward) {
            onSeekBy(10);
          }
        }}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path d="M20 10a8 8 0 1 0-1.7 8.2M20 10V4m0 6h-6" />
          <text x="12" y="15.5" text-anchor="middle">10</text>
        </svg>
      </button>
    </div>{/if}
  <div class="deck">
    <div class="timeline">
      <span class="time">{formatTime(currentTime)}</span>
      <div class="seek">
        <SeekBar {currentTime} {duration} {pieceMap} {onSeek} {onScrub} {thumbnails} />
      </div>
      <span class="time">{formatTime(duration)}</span>
    </div>
    <div class="row">
      <div class="volume-group glass-icons">
        <button
          type="button"
          class="icon"
          onclick={onToggleMute}
          aria-label={muted || volume === 0 ? 'Unmute' : 'Mute'}
        >
          {#if muted || volume === 0}
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M4 9v6h4l5 4V5L8 9zM16 9l5 6M21 9l-5 6" />
            </svg>
          {:else}
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M4 9v6h4l5 4V5L8 9zM16.5 8.5a5 5 0 0 1 0 7M19 6a8.5 8.5 0 0 1 0 12" />
            </svg>
          {/if}
        </button>
        <input
          class="volume"
          type="range"
          min="0"
          max="1"
          step="0.05"
          value={muted ? 0 : volume}
          aria-label="Volume"
          oninput={(event) => {
            onVolume(Number(event.currentTarget.value));
          }}
        />
      </div>
      <span class="spacer"></span>

      {#if status && status.fileLength > 0 && status.fileDownloaded < status.fileLength}
        <span class="saving" title="Download progress"
          >↓ {Math.floor((100 * status.fileDownloaded) / status.fileLength)}%</span
        >
      {/if}
      <div class="player-tools">
        <div class="menu">
          <button
            type="button"
            class="text"
            aria-haspopup="listbox"
            aria-expanded={menuOpen}
            aria-label="Playback speed"
            onclick={() => {
              menuOpen = !menuOpen;
              subtitleMenuOpen = false;
            }}
          >
            {rateLabel(rate)}
          </button>
          {#if menuOpen}
            <ul class="rates" role="listbox" aria-label="Playback speed">
              {#each RATES as r (r)}
                <li>
                  <button
                    type="button"
                    role="option"
                    aria-selected={r === rate}
                    class:selected={r === rate}
                    onclick={() => {
                      onRate(r);
                      menuOpen = false;
                    }}
                  >
                    {rateLabel(r)}
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
        </div>

        <div class="menu">
          <button
            type="button"
            class="icon cc"
            class:on={subtitle !== null}
            aria-haspopup="listbox"
            aria-expanded={subtitleMenuOpen}
            aria-label={subtitle === null ? 'Subtitles (off)' : 'Subtitles (on)'}
            title="Subtitles (C)"
            onclick={() => {
              online = false;
              subtitleMenuOpen = !subtitleMenuOpen;
              if (subtitleMenuOpen) onRefresh();
              menuOpen = false;
            }}
          >
            <svg viewBox="0 0 24 24" aria-hidden="true" class="outline">
              <rect x="3" y="5.5" width="18" height="13" rx="2.5" />
              <path d="M10.6 10.3a2.1 2.1 0 1 0 0 3.4M16.6 10.3a2.1 2.1 0 1 0 0 3.4" />
            </svg>
          </button>
          {#if subtitleMenuOpen}
            <div class="subs">
              {#if online && canFind}
                <OnlineSubtitles
                  {media}
                  {streamId}
                  back={() => {
                    online = false;
                  }}
                  pick={(file: SubtitleFileDto) => {
                    online = false;
                    subtitleMenuOpen = false;
                    onPickOnline(file);
                  }}
                />
              {:else}
                <div class="subtitle-title">Subtitles</div>
                <ul role="listbox" aria-label="Subtitles">
                  <li>
                    <button
                      type="button"
                      role="option"
                      aria-selected={subtitle === null}
                      class:selected={subtitle === null}
                      onclick={() => {
                        chooseSubtitle(null);
                      }}
                    >
                      <span class="label">Off</span>
                    </button>
                  </li>
                  {#if note !== null}
                    <li class="heading" role="presentation">
                      {findingEnglish ? 'Looking for English subtitles…' : note}
                    </li>
                  {:else}
                    {#each groups as group (group.title)}
                      {#if group.title !== null}
                        <li class="heading" role="presentation">{group.title}</li>
                      {/if}
                      {#each group.options as option (option.id)}
                        <li>
                          <button
                            type="button"
                            role="option"
                            aria-selected={option.id === subtitle}
                            aria-disabled={!option.enabled}
                            disabled={!option.enabled}
                            class:selected={option.id === subtitle}
                            onclick={() => {
                              chooseSubtitle(option.id);
                            }}
                          >
                            <span class="label">{option.label}</span>
                            {#if option.detail !== null}
                              <span class="detail">{option.detail}</span>
                            {/if}
                          </button>
                        </li>
                      {/each}
                    {/each}
                    <li class="divider" role="presentation"></li>
                  {/if}
                </ul>
                {#if canFind}
                  <button
                    type="button"
                    onclick={() => {
                      online = true;
                    }}
                  >
                    <span class="label">Find Subtitles Online</span>
                  </button>
                {/if}
                <button
                  type="button"
                  onclick={() => {
                    subtitleMenuOpen = false;
                    onLoadSubtitles?.();
                  }}
                >
                  <span class="label">Load subtitle file…</span>
                </button>
                {#if timing}
                  <div class="style-heading">Subtitle Timing</div>
                  <div class="timing">
                    <button
                      type="button"
                      aria-label="Show subtitles 0.5 seconds earlier"
                      onclick={() => {
                        onTiming(-500);
                      }}>−</button
                    >
                    <output aria-label="Subtitle delay"
                      >{timing.offset > 0 ? '+' : ''}{(timing.offset / 1000).toFixed(1)} s</output
                    >
                    <button
                      type="button"
                      aria-label="Show subtitles 0.5 seconds later"
                      onclick={() => {
                        onTiming(500);
                      }}>+</button
                    >
                  </div>
                  <div class="timing">
                    <button
                      type="button"
                      disabled={timingStatus === 'Matching dialogue…'}
                      onclick={() => {
                        onTiming('auto');
                      }}>Auto Sync</button
                    >
                    <button
                      type="button"
                      onclick={() => {
                        onTiming('reset');
                      }}>Reset</button
                    >
                  </div>
                  {#if timingStatus}<div class="sync-status" role="status">{timingStatus}</div>{/if}
                {/if}
                <div class="style-heading">Appearance</div>
                <div class="appearance">
                  <label
                    >Size<select
                      class="drift-menu"
                      aria-label="Subtitle size"
                      value={caption.size}
                      onchange={(e) => {
                        setCaption('size', e.currentTarget.value);
                      }}
                    >
                      {#each Object.entries(sizes) as [key, name] (key)}<option value={key}
                          >{name}</option
                        >{/each}
                    </select></label
                  >
                  <label
                    >Background<select
                      class="drift-menu"
                      aria-label="Subtitle background"
                      value={caption.background}
                      onchange={(e) => {
                        setCaption('background', e.currentTarget.value);
                      }}
                    >
                      {#each Object.entries(backgrounds) as [key, name] (key)}<option value={key}
                          >{name}</option
                        >{/each}
                    </select></label
                  >
                </div>
                <div class="styles" role="group" aria-label="Subtitle style">
                  {#each styleIds as id (id)}
                    <button
                      class="sample"
                      aria-pressed={id === caption.style}
                      aria-label={captionStyles[id]}
                      onclick={() => {
                        setCaption('style', id);
                      }}
                    >
                      <span class={id} aria-hidden="true">Aa</span>{captionStyles[id]}
                    </button>
                  {/each}
                </div>
              {/if}
            </div>
          {/if}
        </div>

        {#if canAirPlay}
          <button
            type="button"
            class="icon airplay"
            aria-label="AirPlay"
            aria-pressed={airPlaying}
            title={airPlaying ? 'Change AirPlay output' : 'AirPlay'}
            onclick={(event) => {
              onAirPlay(event.currentTarget.getBoundingClientRect());
            }}
          >
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path
                fill="none"
                d="M6.75 17h-1a2.5 2.5 0 0 1-2.5-2.5V7a2.5 2.5 0 0 1 2.5-2.5h12.5A2.5 2.5 0 0 1 20.75 7v7.5a2.5 2.5 0 0 1-2.5 2.5h-1"
              />
              <path d="M12 14 7 20.5h10z" stroke="none" />
            </svg>
          </button>
        {/if}
        <button
          type="button"
          class="icon quiet"
          onclick={() => {
            onSettings('playback');
          }}
          aria-label="Settings"
          title="Settings ({shortcut},)"
        >
          <svg viewBox="0 0 24 24" aria-hidden="true" class="gear">
            <path
              d="M19.4 13a7.5 7.5 0 0 0 0-2l2-1.6-2-3.4-2.4 1a7.4 7.4 0 0 0-1.7-1L15 3.5h-4l-.4 2.5a7.4 7.4 0 0 0-1.7 1l-2.4-1-2 3.4 2 1.6a7.5 7.5 0 0 0 0 2l-2 1.6 2 3.4 2.4-1a7.4 7.4 0 0 0 1.7 1l.4 2.5h4l.4-2.5a7.4 7.4 0 0 0 1.7-1l2.4 1 2-3.4zM13 15.5a3.5 3.5 0 1 1 0-7 3.5 3.5 0 0 1 0 7z"
              transform="translate(-1 0)"
            />
          </svg>
        </button>
        <button
          type="button"
          class="icon"
          onclick={onToggleFullscreen}
          aria-label={fullscreen ? 'Exit fullscreen' : 'Fullscreen'}
        >
          {#if fullscreen}
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M9 4v5H4M15 4v5h5M9 20v-5H4M15 20v-5h5" />
            </svg>
          {:else}
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5" />
            </svg>
          {/if}
        </button>
      </div>
    </div>
  </div>
</div>

<style>
  .controls {
    position: absolute;
    inset: 0;
    z-index: 2;
    opacity: 0;
    transition: opacity 0.28s;
    pointer-events: none;
    visibility: hidden;
  }
  .controls.visible {
    opacity: 1;
    visibility: visible;
  }
  .visible .deck,
  .visible .transport {
    pointer-events: auto;
  }
  .transport {
    position: absolute;
    top: 50%;
    left: 50%;
    transform: translate(-50%, -50%);
    display: flex;
    gap: clamp(38px, 5vw, 90px);
    align-items: center;
  }
  .transport button.icon {
    width: 56px;
    height: 56px;
    border-radius: 50%;
    filter: drop-shadow(0 2px 7px #0009);
    transition:
      transform 0.15s,
      background 0.15s;
  }
  .transport button.icon svg {
    height: 42px;
    width: 42px;
    stroke-width: 1.5;
  }
  .transport button.icon.main {
    height: 82px;
    width: 82px;
    backdrop-filter: blur(17px);
    background: #14141670;
    border: 1px solid #ffffff21;
  }
  .transport button.icon.main svg {
    width: 48px;
    height: 48px;
  }
  .transport button.icon:hover:not([aria-disabled='true']) {
    transform: scale(1.1);
    background: #ffffff29;
  }
  .deck {
    position: absolute;
    bottom: 0;
    left: 0;
    right: 0;
    padding: 34px clamp(28px, 3.1vw, 68px) 20px;
    background: linear-gradient(transparent, #0009 52%, #000b);
  }
  .timeline {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 10px;
  }
  .seek {
    flex: 1;
  }
  .saving {
    font-size: 13px;
    color: #d9d9df;
    font-variant-numeric: tabular-nums;
    margin-right: 8px;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
    margin-top: 0.2rem;
  }

  button {
    border: none;
    background: none;
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }

  .icon {
    display: grid;
    place-items: center;
    width: 2rem;
    height: 2rem;
    padding: 0;
    border-radius: 0.4rem;
    flex-shrink: 0;
  }

  .icon svg {
    width: 1.25rem;
    height: 1.25rem;
    fill: currentColor;
    stroke: currentColor;
    stroke-width: 1.6;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .icon:disabled,
  .icon[aria-disabled='true'] {
    cursor: default;
    opacity: 0.35;
  }

  .icon.skip svg {
    fill: none;
  }

  .skip text {
    fill: currentColor;
    stroke: none;
    font-size: 8px;
    font-weight: 600;
  }

  .icon:hover:not(:disabled, [aria-disabled='true']),
  .text:hover {
    background: rgb(255 255 255 / 10%);
  }

  .icon.quiet {
    opacity: 0.7;
  }

  .icon.quiet:hover,
  .icon.quiet:focus-visible {
    opacity: 1;
  }

  /* An outline gear, like the one in the footer. */
  .icon svg.gear {
    width: 1.1rem;
    height: 1.1rem;
    fill: none;
  }

  .text {
    padding: 0.3rem 0.55rem;
    border-radius: 0.4rem;
    font-size: 0.85rem;
    font-variant-numeric: tabular-nums;
  }

  .time {
    margin: 0 0.25rem;
    font-size: 0.85rem;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .menu {
    position: relative;
  }

  .rates {
    position: absolute;
    bottom: 2.4rem;
    left: 50%;
    margin: 0;
    padding: 0.3rem;
    border-radius: 0.5rem;
    background: rgb(16 16 20 / 94%);
    list-style: none;
    transform: translateX(-50%);
    box-shadow: 0 8px 24px rgb(0 0 0 / 45%);
  }

  .rates button {
    display: block;
    width: 100%;
    padding: 0.3rem 1rem;
    border-radius: 0.3rem;
    font-size: 0.85rem;
    font-variant-numeric: tabular-nums;
    text-align: center;
  }

  .rates button:hover {
    background: rgb(255 255 255 / 10%);
  }

  .rates button.selected {
    color: var(--accent);
  }

  .icon svg.outline {
    fill: none;
  }

  /* A short accent line under the CC button while subtitles show. */
  .cc {
    position: relative;
  }

  /* No subtitles: the button only offers loading a file. */

  .cc.on::after {
    position: absolute;
    left: 28%;
    right: 28%;
    bottom: 0.15rem;
    height: 2px;
    border-radius: 1px;
    background: var(--accent);
    content: '';
  }

  .subs {
    position: absolute;
    bottom: 2.4rem;
    right: -4rem;
    min-width: 15rem;
    max-width: min(24rem, 80vw);
    max-height: 55vh;
    margin: 0;
    padding: 0.3rem;
    overflow-y: auto;
    border-radius: 0.5rem;
    background: rgb(16 16 20 / 94%);
    list-style: none;
    box-shadow: 0 8px 24px rgb(0 0 0 / 45%);
  }

  .subs button {
    display: flex;
    flex-direction: column;
    width: 100%;
    padding: 0.35rem 0.75rem;
    border-radius: 0.3rem;
    font-size: 0.85rem;
    text-align: left;
  }

  .subs button:hover:not(:disabled) {
    background: rgb(255 255 255 / 10%);
  }

  .subs button.selected {
    color: var(--accent);
  }

  .subs button:disabled {
    cursor: default;
    opacity: 0.55;
  }

  .subs .label,
  .subs .detail {
    display: block;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .subs .detail {
    color: var(--text-muted);
    font-size: 0.75rem;
  }

  .subs .heading {
    padding: 0.5rem 0.75rem 0.2rem;
    color: var(--text-muted);
    font-size: 0.7rem;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }

  .subs .divider {
    height: 1px;
    margin: 0.3rem 0.5rem;
    background: rgb(255 255 255 / 12%);
  }

  .volume {
    width: 5.5rem;
    accent-color: #fff;
  }

  .spacer {
    flex: 1;
  }

  .row button.icon {
    height: 40px;
    width: 40px;
    border-radius: 50%;
  }
  .row button.icon svg {
    height: 25px;
    width: 25px;
  }
  .row .text {
    font-weight: 610;
    font-size: 16px;
    padding: 8px 12px;
    border-radius: 20px;
  }
  .rates,
  .subs {
    border: 1px solid #ffffff24;
    bottom: 74px;
    border-radius: 20px;
    background: #19191bd9;
    backdrop-filter: blur(36px) saturate(1.4);
    box-shadow: 0 15px 55px #0007;
    padding: 9px;
  }
  .subs {
    width: 308px;
    max-height: calc(100vh - 165px);
    right: -55px;
  }
  .timing {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 4px;
  }
  .timing output {
    min-width: 104px;
    text-align: center;
    font: 500 14px system-ui;
    font-variant-numeric: tabular-nums;
  }
  .subs .timing button {
    background: #ffffff0d;
    align-items: center;
    justify-content: center;
    font-size: 13px;
    padding: 7px 8px;
  }
  .sync-status {
    padding: 6px 12px;
    color: #cacace;
    font-size: 12px;
    line-height: 1.35;
  }
  .subs ul {
    max-height: min(27vh, 240px);
    overflow: auto;
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .subs button,
  .rates button {
    padding: 9px 12px;
    border-radius: 10px;
    font-size: 14px;
  }
  .subtitle-title,
  .style-heading {
    font-size: 16px;
    font-weight: 630;
    letter-spacing: -0.02em;
    padding: 9px 12px;
  }
  .style-heading {
    font-size: 13px;
    color: #c8c8ce;
    margin-top: 6px;
    border-top: 1px solid #ffffff20;
    padding-top: 14px;
  }
  .subs button.selected,
  .rates button.selected {
    background: #ffffff19;
  }
  .appearance {
    display: grid;
    gap: 8px;
    padding: 1px 4px 12px 12px;
  }
  .appearance label {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 14px;
  }
  .appearance select {
    width: 162px;
    font-size: 14px;
  }
  .sample .rounded {
    font-family: ui-rounded, system-ui, sans-serif;
  }
  .sample .mono {
    font-family: ui-monospace, monospace;
  }
  .styles {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
    padding: 3px;
  }
  .styles button.sample {
    display: flex;
    gap: 6px;
    flex-direction: row;
    white-space: nowrap;
    padding-inline: 5px;
    align-items: center;
    justify-content: center;
    background: #ffffff09;
    border: 1px solid transparent;
    font-size: 12px;
    color: #c7c7cf;
  }
  .styles button[aria-pressed='true'] {
    border-color: #eee;
    background: #ffffff16;
    color: white;
  }
  .sample span {
    font-size: 21px;
    font-weight: 620;
    padding: 0 4px;
    color: white;
    line-height: 1.14;
  }
  .sample .tv {
    background: #0008;
    border-radius: 5px;
  }
  .sample .cinema {
    font-family: Georgia, serif;
    text-shadow: 0 2px 3px black;
  }
  .sample .warm {
    color: #ffe6ac;
    text-shadow: 1px 1px 3px black;
  }
  .sample .contrast {
    background: #000;
    font-weight: 800;
  }

  .player-tools,
  .volume-group {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 4px;
    background: var(--glass-dark);
    box-shadow: var(--rim);
    border-radius: var(--pill);
  }
  .player-tools {
    position: relative;
    isolation: isolate;
    background: transparent;
    box-shadow: none;
  }
  .player-tools:before {
    position: absolute;
    content: '';
    inset: 0;
    background: var(--glass-dark);
    box-shadow: var(--rim);
    border-radius: inherit;
    backdrop-filter: var(--blur);
    z-index: -1;
  }
  .volume {
    width: 108px;
    margin: 0 14px 0 6px;
  }
  .player-tools button.icon,
  .player-tools .text {
    width: 44px;
    height: 42px;
  }
  .player-tools .text {
    width: auto;
    min-width: 54px;
  }
  .row button.icon svg {
    width: 24px;
    height: 24px;
  }
  .player-tools button.airplay[aria-pressed='true'] {
    color: #101012;
    background: #fff;
    border-radius: 50%;
  }
  .player-tools button.icon.quiet {
    opacity: 1;
  }
  .row button[aria-expanded='true'] {
    background: #ffffff26;
  }
  .player-tools .subs,
  .player-tools .rates {
    bottom: 68px;
    max-height: calc(100vh - 170px);
    overflow: auto;
  }
  .player-tools .subs {
    right: -92px;
    width: 344px;
    padding: 12px;
  }
  .subs button,
  .rates button {
    min-height: 40px;
    border-radius: 14px;
    justify-content: center;
    font-size: 15px;
  }
  .subs .timing button {
    font-size: 14px;
    font-weight: 560;
    border-radius: 22px;
    background: var(--surface-control);
  }
  .subs .detail,
  .subs .heading,
  .sync-status {
    font-size: 13px;
  }
  .subs .heading {
    text-transform: none;
    letter-spacing: 0;
  }
  .subtitle-title {
    font-size: 20px;
  }
  .style-heading {
    font-size: 15px;
    color: #eee;
  }
  .styles button.sample {
    font-size: 14px;
    min-height: 50px;
  }
  .time {
    font-size: 14px;
  }
  .deck {
    padding-bottom: 24px;
  }
  .volume-group {
    min-height: 50px;
  }
  .transport button.icon {
    width: 62px;
    height: 62px;
    filter: none;
  }
  .transport button.icon svg {
    width: 34px;
    height: 34px;
  }
  .transport button.icon.main svg {
    height: 41px;
    width: 41px;
  }
  .transport button.icon.main {
    width: 82px;
    height: 82px;
  }
</style>
