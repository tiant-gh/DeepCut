<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
<script lang="ts">
  import { onDestroy, onMount, tick, type Snippet } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { catalogQuery, marked, type Media } from '../collection';
  import type { SubtitleFileDto } from '../bindings/SubtitleFileDto';
  import { isAdult, cacheCaption, cachedCaption } from '../shelf.svelte';
  import { matchTiming, originalTiming, type Timing, type Dialogue } from '../subtitleSync';
  import { SvelteMap, SvelteSet } from 'svelte/reactivity';
  import {
    AudioDecodeWatch,
    audioNotice,
    conversionNotice,
    hasDecodeCounters,
    silenceThreshold,
    type AudioDecoding,
    type StreamAudio,
  } from '../audio';
  import { startPlayback } from '../autoplay';
  import { ConvertedPlayback } from '../converted';
  import type { StreamInfo } from '../bindings/StreamInfo';
  import type { StreamStats } from '../bindings/StreamStats';
  import { loadingMessage } from '../format';
  import {
    convertAudio,
    errorMessage,
    getSettings,
    loadSubtitles,
    parseSubtitles,
    recordPlayerMetric,
    reportPlayback,
    seekThumbnail,
    streamAudio,
    streamStats,
    streamSubtitles,
    type NetworkStatus,
    type Settings,
  } from '../ipc';
  import {
    SUBTITLE_ACCEPT,
    addCues,
    checkSubtitleFile,
    initialSubtitle,
    localEnglish,
    closestEnglish,
    rememberSubtitle,
    rememberedSubtitle,
    subtitleOptions,
    toggledSubtitle,
    type LocalSubtitle,
    type StreamSubtitles,
    type SubtitleCues,
    type SubtitleOption,
  } from '../subtitles';
  import { PlaybackTimer } from '../metrics';
  import { followNetwork, pausedMessage } from '../network';
  import { pollWhileVisible, reportDue, type ReportedPosition } from '../poll';
  import { SeekGate } from '../seekgate';
  import { thumbnailSource } from '../seekbar';
  import type { SettingsSection } from '../settings';
  import { caption } from '../captionStyle.svelte';
  import { Ewma, bufferHealth, bufferedSeconds, etaSeconds, type StatusInfo } from '../stats';
  import { endCard, endCardTakesFocus } from '../upnext';
  import Controls from './Controls.svelte';
  import DebugOverlay from './DebugOverlay.svelte';
  import SettingsPage from './settings/SettingsPage.svelte';

  interface Props {
    title: string;
    stream: StreamInfo;
    media: Media;
    /** `performance.now()` when the user chose this lecture. */
    startedAt: number;
    /** Development autoplay: seek positions (fractions of the duration), 8 s apart. */
    autoSeeks?: number[];
    /** Seconds to continue from once the duration is known (returning to the player). */
    startAt?: number;
    /** `Continuing from 12:34`: shown over the video for a while, with "Start over". */
    resumeChip?: string | null;
    onBack: () => void;
    saveQueue: () => Promise<void>;
    /** The video played to its end (it stays there; nothing plays next on its own). */
    onEnded?: () => void;
    /** The position changed; `duration` is NaN until known. */
    onCover?: (image: string) => void;
    onTime?: (currentTime: number, duration: number) => void;
    /** Keeps queue playback controls in sync with the media element. */
    onPauseChange?: (paused: boolean) => void;
    /** Shown over the video, also in fullscreen. */
    children?: Snippet;
    /**
     * The element to show fullscreen, if not the player itself: one that outlives this
     * player, so fullscreen stays on when the next video of the queue replaces it.
     */
    fullscreenTarget?: HTMLElement | undefined;
    /** Audio-only media (music, podcasts, audiobooks): shown as "now playing" artwork. */
    audio?: { title: string; album: string | null } | null;
    /** The queue's next video (what Shift+N plays), for the card shown when this one ends. */
    nextTitle?: string | null;
    /** Plays the queue's next video (the end card's "Play next"). */
    onPlayNext?: () => void;
  }

  let {
    title,
    stream,
    media,
    startedAt,
    autoSeeks = [],
    startAt = 0,
    resumeChip = null,
    onBack,
    saveQueue,
    onEnded,
    onTime,
    onCover,
    onPauseChange,
    children,
    audio = null,
    fullscreenTarget,
    nextTitle = null,
    onPlayNext,
  }: Props = $props();
  // Whether `startAt` has been applied.
  let resumed = false;

  const SEEK_STEP_SECS = 10;
  const AUTO_SEEK_INTERVAL_MS = 8000;
  /** Controls fade out after this long without pointer movement while playing. */
  const HIDE_AFTER_MS = 2500;
  /** How often the audio decoder counters are sampled. */
  const AUDIO_SAMPLE_MS = 500;
  /** The "Continuing from…" chip leaves after this long, or at the first play, pause, or seek. */
  const RESUME_CHIP_MS = 8000;
  const START_HINT = 'Press Space or the play button to start';
  /** How long the "Converting…" notice stays once the video plays. */
  const CONVERSION_NOTICE_MS = 10_000;
  /** A seek hold is released this long after `seeked` even if no frame was seen painted. */
  const SEEK_HOLD_MAX_MS = 1000;
  /** An unchanged position is reported again after this long (the backend's save interval). */
  const PROGRESS_REPEAT_MS = 30_000;

  let video: HTMLVideoElement | undefined = $state();
  type AirAction =
    | 'pick'
    | 'poll'
    | 'handoff'
    | 'play'
    | 'pause'
    | 'seek'
    | 'volume'
    | 'speed'
    | 'stop'
    | 'captions';
  type AirStatus = { state: number; position: number; duration: number; missing_track?: number };
  let airPlaying = $state(false);
  let preparingAirPlay = $state(false);
  let airPlayNotice = $state('');
  let airPlayTimer: ReturnType<typeof setTimeout> | undefined;
  let routePoll: ReturnType<typeof setTimeout> | undefined;
  let prepareTimer: ReturnType<typeof setTimeout> | undefined;
  let routeRevision = 0;
  let pickerPending = $state(false);
  let sentTrack = '';
  let missingTrack = false;
  let updatingCaptions = $state(false);
  let routeActive = false;
  const canAirPlay = $derived(document.documentElement.classList.contains('mac') && !audio);

  function airMessage(text: string): void {
    clearTimeout(airPlayTimer);
    airPlayNotice = text;
    airPlayTimer = setTimeout(() => {
      airPlayNotice = '';
    }, 8000);
  }

  function airCall(action: AirAction, value = 0, x = 0, y = 0): Promise<AirStatus> {
    const playing = !paused || seekHolding || (!firstFrameSeen && !!playbackError);
    const selection = action === 'pick' || action === 'captions' ? airSelection : null;
    if (selection) sentTrack = selection.key;
    return invoke<AirStatus>('airplay_movie', {
      streamId: stream.streamId,
      control: {
        action,
        value,
        x,
        y,
        volume: muted ? 0 : volume,
        speed: playing ? rate : -rate,
        track: selection?.track,
        captions: selection?.captions,
      },
    });
  }

  function finishAirPlay(finished = false): void {
    ++routeRevision;
    clearTimeout(routePoll);
    clearTimeout(prepareTimer);
    preparingAirPlay = pickerPending = routeActive = false;
    updatingCaptions = missingTrack = false;
    sentTrack = '';
    if (!airPlaying || !video) return;
    report();
    airPlaying = false;
    if (Number.isFinite(video.duration)) {
      duration = video.duration;
      video.currentTime = Math.min(currentTime, duration);
    }
    if (finished) {
      paused = true;
      onPauseChange?.(true);
      ended = true;
      onEnded?.();
    } else if (!paused && !playbackError) {
      void startPlaying();
    } else {
      paused = true;
      onPauseChange?.(true);
    }
    poke();
  }

  function stopAirPlay(): void {
    void airCall('stop').catch(() => undefined);
    finishAirPlay();
  }

  async function sendAir(action: AirAction, value = 0, x = 0, y = 0): Promise<void> {
    const revision = ++routeRevision;
    clearTimeout(routePoll);
    const live = () => !destroyed && routeRevision === revision;
    try {
      let result = await airCall(action, value, x, y);
      if (!live()) return;
      clearTimeout(prepareTimer);
      preparingAirPlay = pickerPending = false;
      if (result.state === 2 && video) {
        // Keep the movie running while the picker is open. Seek at handoff,
        // not when the user first clicked, which may be minutes earlier.
        const at = video.currentTime || (!resumed ? startAt : 0);
        const handoff = airCall('handoff', at);
        airPlaying = true;
        currentTime = at;
        gate.cancel();
        seekHolding = false;
        clearTimeout(seekHoldTimer);
        ++playRequest;
        video.pause();
        dismissChip();
        result = await handoff;
        if (!live()) return;
      }
      if (result.state === 3 || result.state === 4) {
        if (result.missing_track && !missingTrack)
          airMessage(
            'This embedded subtitle track isn’t available on AirPlay. Try a subtitle file or online subtitles.',
          );
        missingTrack = !!result.missing_track;
        const nowPaused = result.state === 4;
        if (paused !== nowPaused) onPauseChange?.(nowPaused);
        paused = nowPaused;
        ended = false;
        currentTime = result.position;
        if (result.duration > 0) duration = result.duration;
        onTime?.(currentTime, duration);
      } else if (result.state !== 1) {
        if (airPlaying && result.position > 0) currentTime = result.position;
        finishAirPlay(result.state === 5);
        if (result.state < 0)
          airMessage(
            result.state === -2
              ? 'AirPlay stopped responding. Try reconnecting to the TV.'
              : 'AirPlay couldn’t start this video.',
          );
        return;
      }
      routePoll = setTimeout(() => void sendAir('poll'), airPlaying ? 450 : 250);
    } catch (reason) {
      if (!live()) return;
      stopAirPlay();
      airMessage(errorMessage(reason));
    }
  }

  function chooseAirPlay(rect: DOMRect): void {
    if (!video || pickerPending || destroyed) return;
    menuOpen = subtitleMenuOpen = false;
    airPlayNotice = '';
    pickerPending = routeActive = true;
    prepareTimer = setTimeout(() => {
      preparingAirPlay = true;
    }, 650);
    void sendAir(
      'pick',
      airPlaying ? currentTime : video.currentTime,
      (rect.x + rect.width / 2) / window.innerWidth,
      (rect.y + rect.height / 2) / window.innerHeight,
    );
  }
  let container: HTMLDivElement | undefined = $state();
  let capture = $state(true);
  let sampleAfter = 3;
  function captureCover(el: HTMLVideoElement) {
    if (
      !capture ||
      !onCover ||
      audio ||
      !el.videoWidth ||
      el.readyState < 2 ||
      el.currentTime < sampleAfter
    )
      return;
    sampleAfter = el.currentTime + 7;
    try {
      const canvas = document.createElement('canvas');
      canvas.width = Math.min(el.videoWidth, 960);
      canvas.height = Math.min(960, Math.round((canvas.width * el.videoHeight) / el.videoWidth));
      const ctx = canvas.getContext('2d');
      if (!ctx) return;
      ctx.drawImage(el, 0, 0, canvas.width, canvas.height);
      const pixels = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
      let lit = 0;
      // Skip blank frames without rejecting dim scenes or cool palettes.
      for (let i = 0; i < pixels.length; i += 244) {
        if (Math.max(pixels[i] ?? 0, pixels[i + 1] ?? 0, pixels[i + 2] ?? 0) > 25) lit++;
      }
      if (lit < pixels.length / (244 * 50)) return;
      sampleAfter = Infinity;
      onCover(canvas.toDataURL('image/jpeg', 0.83));
    } catch {
      sampleAfter = Infinity;
    }
  }
  let firstFrameSeen = $state(false);
  let stalled = $state(false);
  let showDebug = $state(false);
  let needsClick = $state(false);
  let playbackError = $state<string | null>(null);
  let stats = $state<StreamStats | null>(null);
  let statsError = $state<string | null>(null);
  let seekHolding = $state(false);
  let network = $state<NetworkStatus | null>(null);
  // Settings open over the video, so closing them returns to the same position.
  let settingsSection = $state<SettingsSection | null>(null);
  let resumeAfterSettings = false;
  // `advanced.debugOverlay`: whether D shows the statistics overlay.
  let debugKey = $state(true);

  // Mirrors of the video element's state, for the custom controls.
  let paused = $state(true);
  let currentTime = $state(0);
  let duration = $state(Number.NaN);
  let rate = $state(1);
  let muted = $state(false);
  let volume = $state(1);
  let fullscreen = $state(false);
  // The video played to its end: the end card shows until it plays or seeks again.
  let ended = $state(false);
  let chipDismissed = $state(false);
  let chipTimer: ReturnType<typeof setTimeout> | undefined;
  const chip = $derived(chipDismissed || ended ? null : resumeChip);
  let endPrimary: HTMLButtonElement | undefined = $state();
  const card = $derived(endCard(onPlayNext ? nextTitle : null));
  // Seek-bar pictures of this video (not of audio). The duration is read when one is asked
  // for, so it learning the duration does not forget the pictures.
  const thumbnails = $derived.by(() => {
    if (audio !== null) {
      return null;
    }
    const streamId = stream.streamId;
    return thumbnailSource((secs) => seekThumbnail(streamId, secs, duration).catch(() => null));
  });
  // Muted only because the autoplay policy refused sound; an "unmute" button shows meanwhile.
  let autoMuted = $state(false);

  // Whether the audio can be played: the backend's probe of the container header, and the
  // decoder counters (see audio.ts).
  let audioInfo = $state<StreamAudio | null>(null);
  let audioDecoding = $state<AudioDecoding>('unknown');
  let hasCounters = $state(false);
  let audioDismissed = $state(false);
  // Audio the player can't decode is converted (see converted.ts); the video then plays from
  // the conversion instead of the stream itself.
  let convertedSrc = $state<string | null>(null);
  let converted: ConvertedPlayback | null = null;
  let converting = $state(false);
  // After a failed conversion, returns to its position once the stream itself has loaded.
  let restoreAfterConversion: (() => void) | null = null;
  let conversionFailed = $state(false);
  // The "Converting…" notice leaves on its own a while after the video starts.
  let conversionNoticed = $state(false);
  const conversionMessage = $derived(
    conversionNotice(
      converting ? (conversionNoticed ? 'off' : 'converting') : conversionFailed ? 'failed' : 'off',
      audioInfo,
    ),
  );
  const audioMessage = $derived(
    audioDismissed
      ? null
      : (conversionMessage ??
          (!firstFrameSeen || converting
            ? null
            : audioNotice(audioInfo, audioDecoding, hasCounters))),
  );
  $effect(() => {
    if (!converting || !firstFrameSeen) {
      return;
    }
    const timer = setTimeout(() => {
      conversionNoticed = true;
    }, CONVERSION_NOTICE_MS);
    return () => {
      clearTimeout(timer);
    };
  });

  // Subtitles: the torrent's files and embedded tracks, files the user loaded, and the one
  // showing (see subtitles.ts). Each is added as a text track the first time it is chosen.
  let subtitleList = $state<StreamSubtitles | null>(null);
  let localSubtitles = $state.raw<LocalSubtitle[]>([]);
  let subtitle = $state<string | null>(null);
  let subtitleLoading = $state(false);
  let subtitleError = $state<string | null>(null);
  let subtitleMenuOpen = $state(false);
  let subtitleInput: HTMLInputElement | undefined = $state();
  let nativeOptions = $state.raw<SubtitleOption[]>([]);
  const subtitleMenu = $derived(subtitleOptions(subtitleList, localSubtitles, nativeOptions));
  let nativeCount = 0;
  let manualSubtitle = false;
  const nativeIds = new WeakMap<TextTrack, string>();
  const addedTracks = new WeakSet<TextTrack>();
  // WebKit exposes in-band tracks for supported containers. Keep the browser's own
  // track objects so switching languages needs no extra torrent reads or transcoding.
  function syncNativeTracks(): void {
    if (!video || destroyed) return;
    const options: SubtitleOption[] = [];
    for (const track of Array.from(video.textTracks)) {
      if (addedTracks.has(track) || (track.kind !== 'subtitles' && track.kind !== 'captions'))
        continue;
      let id = nativeIds.get(track);
      if (!id) {
        id = 'native:' + String(++nativeCount);
        nativeIds.set(track, id);
      }
      textTracks.set(id, track);
      options.push({
        id,
        label: track.label || track.language || 'Track ' + String(options.length + 1),
        detail: null,
        group: 'embedded',
        language: track.language,
        enabled: true,
        forced: false,
      });
    }
    for (const option of nativeOptions) {
      if (!options.some((o) => o.id === option.id)) {
        textTracks.delete(option.id);
        if (subtitle === option.id) subtitle = null;
      }
    }
    nativeOptions = options;
    showSubtitleTrack(subtitle);
    if (!manualSubtitle && subtitle === null && options.length > 0) {
      autoSelectSubtitle();
    }
  }
  const textTracks = new SvelteMap<string, TextTrack>();
  // The last track shown in this video, for the C key.
  let lastSubtitle: string | null = null;
  // `playback.subtitlesByDefault`, once the settings are read (null before).
  let subtitlesByDefault: boolean | null = null;
  let restored = false;
  let onlineAttempted = false;
  let findingEnglish = $state(false);
  let autoTimer: ReturnType<typeof setTimeout> | undefined;
  const rejected = new SvelteSet<string>();
  let localCount = 0;
  let probeDone = false;
  let subtitleRefreshes = 0;

  // Control visibility: shown on pointer movement, hover, focus, pause, an open menu, or a drag.
  let recentlyActive = $state(true);
  let overControls = $state(false);
  let scrubbing = $state(false);
  let menuOpen = $state(false);

  const timer = new PlaybackTimer();
  const gate = new SeekGate();
  const decodeWatch = new AudioDecodeWatch();
  let audioTimer: ReturnType<typeof setInterval> | undefined;
  // Bumped by every start and every deliberate pause, so an interrupted start is retried only
  // while it is still the latest request.
  let playRequest = 0;
  let destroyed = false;
  const downRate = new Ewma(3);
  const upRate = new Ewma(3);
  let smoothedDown = $state(0);
  let smoothedUp = $state(0);
  const timeouts: ReturnType<typeof setTimeout>[] = [];
  let hideTimer: ReturnType<typeof setTimeout> | undefined;
  let seekHoldTimer: ReturnType<typeof setTimeout> | undefined;
  let frameHandle: number | null = null;
  let reportTimer: ReturnType<typeof setInterval> | undefined;
  let stopStats: (() => void) | undefined;
  let lastReport: ReportedPosition | null = null;
  let stopNetwork: (() => void) | undefined;
  let lastPoll = 0;
  let noPeersSince: number | null = null;
  let noPeersMs = $state(0);

  const bufferedSecs = $derived(
    stats === null
      ? null
      : bufferedSeconds(stats.bufferedSecs, stats.bufferedBytes, stats.fileLength, duration),
  );

  const statusInfo = $derived<StatusInfo | null>(
    stats === null
      ? null
      : {
          downloadBps: smoothedDown,
          uploadBps: smoothedUp,
          peersLive: stats.peersLive,
          peersConnecting: stats.peersConnecting,
          peersSeen: stats.peersSeen,
          bufferedSecs,
          health: bufferHealth(bufferedSecs, stalled),
          stalled,
          fileDownloaded: stats.fileDownloaded,
          fileLength: stats.fileLength,
          etaSecs: etaSeconds(stats.fileLength - stats.fileDownloaded, smoothedDown),
        },
  );

  const loading = $derived(
    loadingMessage({
      firstFrameSeen,
      stalled,
      hasData: stats !== null && (stats.fileDownloaded > 0 || stats.bufferedBytes > 0),
      peersSeen: stats?.peersSeen ?? 0,
      peersLive: stats?.peersLive ?? 0,
      downloadBps: smoothedDown,
      noPeersMs,
    }),
  );
  const seeking = $derived(seekHolding && firstFrameSeen);

  const controlsVisible = $derived(
    airPlaying ||
      preparingAirPlay ||
      recentlyActive ||
      paused ||
      overControls ||
      scrubbing ||
      menuOpen ||
      subtitleMenuOpen ||
      !firstFrameSeen ||
      settingsSection !== null ||
      // The status line says why the video waits.
      stalled ||
      loading !== null,
  );

  /**
   * The pill over the video: shown only while playback is actually blocked, saying why. When
   * the kill switch blocks traffic, that is the reason, not "Buffering…".
   */
  const blocked = $derived(seeking || loading !== null ? pausedMessage(network) : null);
  const status = $derived(
    airPlaying
      ? null
      : (playbackError ?? blocked ?? (seeking ? 'Seeking…' : null) ?? loading?.text ?? null),
  );
  /** What screen readers hear: the same, without the figures that change every second. */
  const spokenStatus = $derived(
    airPlaying
      ? 'AirPlay'
      : (playbackError ??
          blocked ??
          (seeking ? 'Seeking…' : null) ??
          loading?.spoken ??
          (needsClick ? START_HINT : '')),
  );

  function poke(): void {
    recentlyActive = true;
    clearTimeout(hideTimer);
    hideTimer = setTimeout(() => {
      recentlyActive = false;
    }, HIDE_AFTER_MS);
  }

  function report(): void {
    // Unloading the video on destroy pauses it and resets the position to 0: not a position.
    if (!video || destroyed) {
      return;
    }
    const known = Number.isFinite(duration) ? duration : null;
    lastReport = {
      position: airPlaying ? currentTime : video.currentTime,
      duration: known,
      at: performance.now(),
    };
    reportPlayback(stream.streamId, airPlaying ? currentTime : video.currentTime, known).catch(
      () => undefined,
    );
  }

  /**
   * The report every second: skipped while the position stands still (paused), apart from one
   * every `PROGRESS_REPEAT_MS` so the backend still saves it on its schedule. A minimized window
   * playing keeps reporting, so audio playing in the background is still saved.
   */
  function reportProgress(): void {
    if (
      video &&
      reportDue(
        lastReport,
        airPlaying ? currentTime : video.currentTime,
        Number.isFinite(duration) ? duration : null,
        performance.now(),
        PROGRESS_REPEAT_MS,
      )
    ) {
      report();
    }
  }

  /** Captures the exact final position before the parent closes this stream. */
  export function checkpoint(): Promise<void> {
    if (!video) {
      return Promise.resolve();
    }
    return reportPlayback(
      stream.streamId,
      airPlaying ? currentTime : video.currentTime,
      Number.isFinite(duration) ? duration : null,
    );
  }

  /** The queue and the player use the same pause/resume path, including seek cancellation. */
  export function togglePlayback(): void {
    togglePlay();
  }

  function frame(): void {
    const metric = timer.frame();
    if (!metric) {
      return;
    }
    recordPlayerMetric(stream.streamId, metric.kind, metric.millis).catch(() => undefined);
    if (metric.kind === 'firstFrame') {
      firstFrameSeen = true;
      poke();
      scheduleAutoSeeks();
      chipTimer = setTimeout(dismissChip, RESUME_CHIP_MS);
    }
  }

  /** A frame was painted: release a seek hold so audio and video resume together. */
  function painted(mediaTime?: number): void {
    if (gate.framePainted(mediaTime)) {
      void startPlaying();
    }
    seekHolding = gate.holding;
  }

  function onVideoFrame(_now: number, metadata: VideoFrameCallbackMetadata): void {
    frameHandle = null;
    frame();
    painted(metadata.mediaTime);
    // Frames matter only until the first one, and during a seek (its hold and its timing):
    // ordinary playback runs without a callback on every frame. `seeking` re-arms it.
    if (!firstFrameSeen || gate.holding || timer.seekPending) {
      watchFrames();
    }
  }

  /** Calls `onVideoFrame` on the next painted frame, unless already waiting for one. */
  function watchFrames(): void {
    if (video && hasFrameCallback && frameHandle === null && !destroyed) {
      frameHandle = video.requestVideoFrameCallback(onVideoFrame);
    }
  }

  function scheduleAutoSeeks(): void {
    autoSeeks.forEach((fraction, i) => {
      timeouts.push(
        setTimeout(
          () => {
            seekTo(fraction);
          },
          AUTO_SEEK_INTERVAL_MS * (i + 1),
        ),
      );
    });
  }

  /**
   * Starts playback. An interruption (a pause, a seek hold, a new load) is retried with the sound
   * unchanged; only an autoplay refusal mutes, and then the "unmute" button shows.
   */
  async function startPlaying(): Promise<void> {
    if (airPlaying) {
      await sendAir('play');
      return;
    }
    if (!video) {
      return;
    }
    const media = video;
    const request = ++playRequest;
    const outcome = await startPlayback(media, {
      // A seek hold resumes playback itself once the new position is painted.
      stillWanted: () => request === playRequest && !destroyed && !gate.holding,
    });
    switch (outcome) {
      case 'playing':
        needsClick = false;
        break;
      case 'mutedByPolicy':
        needsClick = false;
        autoMuted = true;
        break;
      case 'blocked':
        needsClick = true;
        break;
      case 'failed':
        needsClick = media.paused && playbackError === null;
        break;
      case 'cancelled':
        break;
    }
  }

  /** A deliberate pause: an interrupted start must not resume playback. */
  function pauseVideo(): void {
    if (airPlaying) {
      void sendAir('pause');
      return;
    }
    playRequest += 1;
    video?.pause();
  }

  function unmute(): void {
    if (!video) {
      return;
    }
    video.muted = false;
    if (video.volume === 0) {
      video.volume = 1;
    }
    autoMuted = false;
  }

  /**
   * Plays the video from the audio conversion instead, continuing from the current position (or
   * the one to resume from) and playing on unless the viewer has paused.
   */
  function startConversion(): void {
    if (!video || converted !== null || destroyed || !ConvertedPlayback.supported()) {
      return;
    }
    forgetRestore();
    const media = video;
    const start = resumed ? media.currentTime : startAt;
    resumed = true;
    const resume = !media.paused || !firstFrameSeen;
    const request = playRequest;
    const playback = new ConvertedPlayback(media, {
      convert: (from) => convertAudio(stream.streamId, from),
      onReady: () => {
        if (resume && request === playRequest) {
          void startPlaying();
        }
      },
      onError: () => {
        conversionFailed = true;
        audioDismissed = false;
        stopConversion();
      },
    });
    converted = playback;
    playbackError = null;
    converting = true;
    convertedSrc = playback.src;
    void playback.start(start);
  }

  /** Goes back to the stream itself (without sound) after the conversion failed. */
  function stopConversion(): void {
    if (!video || converted === null) {
      return;
    }
    const media = video;
    const position = media.currentTime;
    const resume = !media.paused;
    converted.destroy();
    converted = null;
    converting = false;
    convertedSrc = null;
    forgetRestore();
    const restore = (): void => {
      restoreAfterConversion = null;
      if (destroyed) {
        return;
      }
      media.currentTime = position;
      if (resume) {
        void startPlaying();
      }
    };
    restoreAfterConversion = restore;
    media.addEventListener('loadedmetadata', restore, { once: true });
  }

  /** Drops a pending return to the position from before the conversion stopped. */
  function forgetRestore(): void {
    if (restoreAfterConversion !== null) {
      video?.removeEventListener('loadedmetadata', restoreAfterConversion);
      restoreAfterConversion = null;
    }
  }

  /** Samples the decoder counters until they show audio being decoded. */
  function sampleAudio(): void {
    if (!video) {
      return;
    }
    decodeWatch.sample(video, !video.paused && !stalled && !seekHolding, performance.now());
    audioDecoding = decodeWatch.state(silenceThreshold(audioInfo));
    if (audioDecoding === 'decoding') {
      clearInterval(audioTimer);
    }
  }

  const originals = new SvelteMap<string, SubtitleCues>();
  const timings = new SvelteMap<string, Timing>();
  const syncNotes = new SvelteMap<string, string>();
  let analysis: Promise<Dialogue> | undefined;
  let onlineId = '';
  let syncRequest = 0;
  let pendingSync = '';
  let syncRetries = 0;
  let selection = 0;

  function adjustedCues(parsed: SubtitleCues, timing: Timing) {
    return parsed.cues
      .map((cue) => ({
        startMs: Math.max(0, Math.round(cue.startMs * timing.rate) + timing.offset),
        endMs: Math.round(cue.endMs * timing.rate) + timing.offset,
        text: cue.text,
      }))
      .filter((c) => c.endMs > c.startMs);
  }

  // WebKit's text overlay is local to this window. Send a complete, retimed
  // track for files/online captions, or select the in-band option by index.
  const airSelection = $derived.by(() => {
    const id = subtitle;
    const parsed = id && originals.get(id);
    const index = nativeOptions.findIndex((option) => option.id === id);
    if (!id || !parsed)
      return {
        key: !id || index < 0 ? 'off' : id + ':' + String(index),
        track: index + 1,
        captions: null,
      };
    const timing = timings.get(id) ?? originalTiming;
    const language = subtitleMenu.find((o) => o.id === id)?.language ?? '';
    return {
      key: [id, timing.offset, timing.rate, language].join(':'),
      track: 1,
      captions: { language, cues: adjustedCues(parsed, timing) },
    };
  });
  $effect(() => {
    if (!airPlaying || pickerPending || subtitleLoading || airSelection.key === sentTrack) return;
    let active = true;
    // A series of subtitle delay nudges only needs one new playback copy.
    const timer = setTimeout(() => {
      const notice = setTimeout(() => {
        if (active) updatingCaptions = true;
      }, 600);
      void airCall('captions')
        .catch((reason: unknown) => {
          if (active) airMessage(errorMessage(reason));
        })
        .finally(() => {
          clearTimeout(notice);
          if (active) updatingCaptions = false;
        });
    }, 350);
    return () => {
      active = false;
      updatingCaptions = false;
      clearTimeout(timer);
    };
  });

  // Rebuild from original timestamps, so changes and Reset never accumulate rounding errors.
  function retime(id: string, timing: Timing) {
    const track = textTracks.get(id),
      parsed = originals.get(id);
    if (!track || !parsed) return;
    timings.set(id, timing);
    const previous = track.mode;
    track.mode = 'hidden';
    for (const cue of Array.from(track.cues ?? [])) track.removeCue(cue);
    const adjusted = adjustedCues(parsed, timing);
    addCues(track, adjusted);
    track.mode = previous;
  }
  function saveOnline(id: string) {
    if (id !== onlineId || destroyed) return;
    const entry = localSubtitles.find((l) => l.id === id);
    if (!entry) return;
    const timing = timings.get(id) ?? originalTiming;
    void cacheCaption(media, {
      name: entry.name,
      language: entry.language ?? '',
      cues: entry.cues,
      timing,
    }).then((ok) => {
      if (!ok && subtitle === id)
        syncNotes.set(id, 'Playing for this session. Offline storage is unavailable.');
    });
  }
  async function adjust(change: number | 'auto' | 'reset') {
    const id = subtitle;
    if (!id) return;
    const parsed = originals.get(id);
    if (!parsed) return;
    const request = ++syncRequest;
    const previous = timings.get(id) ?? originalTiming;
    if (change === 'auto') {
      syncNotes.set(id, 'Matching dialogue…');
      analysis ??= invoke<Dialogue>('subtitle_timeline', {
        streamId: stream.streamId,
        duration: Number.isFinite(duration) ? duration : null,
      }).catch(() => []);
      const levels = await analysis;
      if (!levels.length) analysis = undefined;
      if (request !== syncRequest || destroyed || id !== subtitle) return;
      const match = matchTiming(parsed.cues, levels);
      const downloading = stats && stats.fileDownloaded < stats.fileLength;
      if (!levels.length && downloading) {
        pendingSync = id;
        syncRetries = 0;
        syncNotes.set(id, 'Auto Sync will run when the download finishes.');
        return;
      }
      if (levels.length) pendingSync = '';
      if (match) {
        retime(id, match);
        syncNotes.set(
          id,
          match.rate === 1 ? 'Matched to dialogue.' : 'Matched to dialogue and frame rate.',
        );
      } else {
        syncNotes.set(
          id,
          levels.length
            ? 'No clear match. Adjust the delay manually.'
            : 'Auto Sync needs a finished video with readable audio.',
        );
      }
    } else {
      pendingSync = '';
      syncNotes.delete(id);
      retime(
        id,
        change === 'reset' ? originalTiming : { ...previous, offset: previous.offset + change },
      );
    }
    saveOnline(id);
  }

  async function chooseOnline(file: SubtitleFileDto, automatic = false) {
    if (!automatic) manualSubtitle = true;
    const request = ++selection;
    subtitleLoading = true;
    subtitleError = null;
    try {
      const cues = await loadSubtitles(stream.streamId, file.fileIndex);
      if (destroyed || request !== selection || (automatic && !allowOnline())) return;
      const id = 'local:' + String(++localCount);
      const old = onlineId;
      onlineId = id;
      localSubtitles = [
        ...localSubtitles.filter((l) => l.id !== old),
        { id, name: file.label, language: file.language ?? '', cues },
      ];
      await selectSubtitle(id, !automatic);
      if (old) {
        const prior = textTracks.get(old);
        if (prior) {
          prior.mode = 'hidden';
          for (const cue of Array.from(prior.cues ?? [])) prior.removeCue(cue);
          prior.mode = 'disabled';
        }
        textTracks.delete(old);
        originals.delete(old);
        timings.delete(old);
        syncNotes.delete(old);
      }
      if (subtitle === id && originals.has(id)) {
        saveOnline(id);
        await adjust('auto');
      }
    } catch (error) {
      if (!automatic && request === selection) subtitleError = errorMessage(error);
    } finally {
      if (request === selection) subtitleLoading = false;
    }
  }
  async function restoreCaption() {
    const saved = await cachedCaption(media);
    if (!saved || destroyed || onlineId) return;
    onlineId = 'local:' + String(++localCount);
    localSubtitles = [
      ...localSubtitles,
      { id: onlineId, name: saved.name, language: saved.language, cues: saved.cues },
    ];
    timings.set(onlineId, saved.timing);
  }

  let captionText = $state('');
  // The local video is paused during handoff. Mirror the TV clock for
  // receivers which do not render a separate text track.
  const visibleCaption = $derived.by(() => {
    if (!airPlaying) return captionText;
    const cues = airSelection.captions?.cues;
    if (!cues) return '';
    const ms = currentTime * 1000;
    return cues
      .filter((cue) => cue.startMs <= ms && ms < cue.endMs)
      .map((cue) => cue.text)
      .join('\\n');
  });
  $effect(() => {
    const track = subtitle ? textTracks.get(subtitle) : undefined;
    captionText = '';
    if (!track) return;
    const render = () => {
      const lines = Array.from(track.activeCues ?? []).map((cue) => {
        if (!('text' in cue)) return '';
        const vtt = cue as VTTCue;
        return (
          typeof vtt.getCueAsHTML === 'function' ? vtt.getCueAsHTML().textContent : vtt.text
        ).trim();
      });
      captionText = [...new Set(lines.filter(Boolean))].join('\n');
    };
    render();
    track.addEventListener('cuechange', render);
    return () => {
      track.removeEventListener('cuechange', render);
    };
  });

  /** Shows only the text track of `id` (none for null). */
  function showSubtitleTrack(id: string | null): void {
    for (const [trackId, track] of textTracks) {
      // Keep WebKit's timing and seeking, but render one caption surface ourselves.
      track.mode = trackId === id ? 'hidden' : 'disabled';
    }
  }

  /** The cues of a subtitle option: downloaded from the torrent, or the parsed local file. */
  function subtitleCues(id: string): Promise<SubtitleCues> {
    const local = localSubtitles.find((l) => l.id === id);
    if (local) {
      return Promise.resolve(local.cues);
    }
    const index = Number(id.replace(/^file:/, ''));
    return loadSubtitles(stream.streamId, index);
  }

  /**
   * Shows the subtitles of option `id`, or none. A track is created the first time it is
   * chosen; `remember` keeps the choice for the next video this session.
   */
  async function selectSubtitle(id: string | null, remember = true): Promise<void> {
    const request = ++selection;
    ++syncRequest;
    if (subtitle && syncNotes.get(subtitle) === 'Matching dialogue…') syncNotes.delete(subtitle);
    subtitleLoading = false;
    subtitle = id;
    subtitleError = null;
    const option = subtitleMenu.find((o) => o.id === id) ?? null;
    if (remember) {
      manualSubtitle = true;
      rememberSubtitle(option);
    }
    showSubtitleTrack(id);
    if (id === null || option === null || textTracks.has(id)) {
      if (id !== null) {
        lastSubtitle = id;
      }
      return;
    }
    subtitleLoading = true;
    try {
      const parsed = await subtitleCues(id);
      if (!video || destroyed || request !== selection) {
        return;
      }
      const track = video.addTextTrack('subtitles', option.label, option.language);
      addedTracks.add(track);
      textTracks.set(id, track);
      originals.set(id, parsed);
      const timing = timings.get(id) ?? originalTiming;
      if (timing.rate === 1 && timing.offset === 0) {
        timings.set(id, timing);
        addCues(track, parsed.cues);
      } else retime(id, timing);
      lastSubtitle = id;
      // The choice may have changed while the file downloaded.
      showSubtitleTrack(subtitle);
    } catch (reason: unknown) {
      if (subtitle === id && request === selection) {
        subtitle = null;
        if (!remember) {
          rejected.add(id);
          autoSelectSubtitle();
        } else subtitleError = `These subtitles could not be loaded: ${errorMessage(reason)}`;
      }
    } finally {
      if (request === selection) subtitleLoading = false;
    }
  }

  function allowOnline() {
    return (
      !destroyed &&
      !manualSubtitle &&
      !subtitle &&
      subtitlesByDefault &&
      rememberedSubtitle()?.on !== false &&
      !isAdult(media) &&
      !marked(stream.fileName) &&
      !marked(media.title + ' ' + (media.torrentName ?? '')) &&
      navigator.onLine &&
      network?.trafficAllowed !== false
    );
  }
  async function findEnglish() {
    if (!allowOnline() || onlineAttempted) return;
    const query = catalogQuery(media);
    if (!query || (query.tv && !query.episode)) return;
    onlineAttempted = true;
    findingEnglish = true;
    const request = selection;
    try {
      const { title, year, episode } = query;
      const files = await invoke<SubtitleFileDto[]>('find_subtitles', {
        streamId: stream.streamId,
        title,
        year,
        episode,
      });
      if (request !== selection || !allowOnline()) return;
      const match = closestEnglish(files, media.title + ' ' + stream.fileName, episode);
      if (match) await chooseOnline(match, true);
    } catch {
      // Missing captions and offline services should never interrupt playback.
    } finally {
      findingEnglish = false;
    }
  }
  function autoSelectSubtitle(): void {
    if (
      destroyed ||
      manualSubtitle ||
      subtitle ||
      !restored ||
      !subtitleList ||
      subtitlesByDefault === null
    )
      return;
    const remembered = rememberedSubtitle();
    if (remembered?.on === false) return;
    const options = subtitleMenu.filter((o) => !rejected.has(o.id));
    const id =
      initialSubtitle(options, remembered, false, []) ??
      (subtitlesByDefault ? localEnglish(options, media.title + ' ' + stream.fileName) : null);
    if (id) {
      clearTimeout(autoTimer);
      void selectSubtitle(id, false);
    } else if (allowOnline() && !onlineAttempted) {
      // Give late in-band tracks a chance to arrive before asking an external service.
      clearTimeout(autoTimer);
      autoTimer = setTimeout(() => void findEnglish(), 700);
    }
  }

  async function loadSubtitleFile(file: File): Promise<void> {
    const problem = checkSubtitleFile(file);
    if (problem !== null) {
      subtitleError = problem;
      return;
    }
    try {
      const cues = await parseSubtitles(new Uint8Array(await file.arrayBuffer()));
      localCount += 1;
      const id = `local:${String(localCount)}`;
      localSubtitles = [...localSubtitles, { id, name: file.name, cues }];
      await selectSubtitle(id);
    } catch (reason: unknown) {
      subtitleError = `This subtitle file could not be read: ${errorMessage(reason)}`;
    }
  }

  /**
   * Lists the stream's subtitles. Embedded tracks are known only once the container probe has
   * finished (`probeDone`), so the list is fetched again then if it lacked them.
   */
  async function refreshSubtitles(): Promise<void> {
    try {
      const list = await streamSubtitles(stream.streamId);
      subtitleList = list;
      autoSelectSubtitle();
      if (list.embedded === null && probeDone && subtitleRefreshes < 2) {
        subtitleRefreshes += 1;
        void refreshSubtitles();
      }
    } catch {
      subtitleList ??= { files: [], embedded: null };
      autoSelectSubtitle();
    }
  }

  async function pollStats(): Promise<void> {
    try {
      const next = await streamStats(stream.streamId);
      const now = performance.now();
      const dt = lastPoll === 0 ? 1 : (now - lastPoll) / 1000;
      lastPoll = now;
      smoothedDown = downRate.next(next.downloadBps, dt);
      smoothedUp = upRate.next(next.uploadBps, dt);
      stats = next;
      if (
        pendingSync &&
        subtitle === pendingSync &&
        next.fileLength > 0 &&
        next.fileDownloaded >= next.fileLength
      ) {
        // The final copy may still be writing after the last piece arrived.
        if (++syncRetries % 5 === 1 && syncNotes.get(pendingSync) !== 'Matching dialogue…') {
          if (syncRetries > 30) pendingSync = '';
          void adjust('auto');
        }
      }
      statsError = null;
      // How long the video has waited with no peer connected.
      if ((firstFrameSeen && !stalled) || next.peersLive > 0) {
        noPeersSince = null;
        noPeersMs = 0;
      } else {
        noPeersSince ??= now;
        noPeersMs = now - noPeersSince;
      }
    } catch (reason: unknown) {
      statsError = errorMessage(reason);
    }
  }

  function seekTo(fraction: number): void {
    if (video && Number.isFinite(duration)) {
      const target = Math.min(Math.max(fraction, 0), 1) * duration;
      if (airPlaying) {
        currentTime = target;
        void sendAir('seek', target);
      } else video.currentTime = target;
    }
  }

  function dismissChip(): void {
    chipDismissed = true;
    clearTimeout(chipTimer);
  }

  /** The chip's "Start over": back to the beginning. */
  function startOver(): void {
    dismissChip();
    // Before the duration is known, the position to continue from must not be applied later.
    resumed = true;
    seekTo(0);
    poke();
  }

  function seekBy(secs: number): void {
    dismissChip();
    if (!video || !Number.isFinite(duration) || duration <= 0) {
      return;
    }
    seekTo(((airPlaying ? currentTime : video.currentTime) + secs) / duration);
    poke();
  }

  function togglePlay(): void {
    dismissChip();
    if (!video) {
      return;
    }
    // The user's choice overrides any hold for a seek.
    gate.cancel();
    seekHolding = false;
    if (airPlaying ? paused : video.paused) {
      // The user pressed play, so sound is allowed now.
      if (autoMuted) {
        unmute();
      }
      void startPlaying();
    } else {
      pauseVideo();
    }
    poke();
  }

  function toggleMute(): void {
    if (!video) {
      return;
    }
    if (video.muted || video.volume === 0) {
      unmute();
    } else {
      video.muted = true;
    }
  }

  function setVolume(value: number): void {
    if (!video) {
      return;
    }
    video.volume = Math.min(Math.max(value, 0), 1);
    video.muted = value === 0;
  }

  function setRate(value: number): void {
    if (video) {
      video.playbackRate = value;
    }
  }

  function toggleFullscreen(): void {
    if (document.fullscreenElement) {
      void document.exitFullscreen();
    } else {
      void (fullscreenTarget ?? container)?.requestFullscreen();
    }
  }

  /**
   * Applies the playback settings: the default speed only when the stream starts (`initial`),
   * the debug overlay key whenever settings are read.
   */
  function applySettings(settings: Settings, initial: boolean): void {
    debugKey = settings.advanced.debugOverlay;
    if (!debugKey) {
      showDebug = false;
    }
    if (initial && video) {
      video.defaultPlaybackRate = settings.playback.defaultSpeed;
      video.playbackRate = settings.playback.defaultSpeed;
    }
    if (initial) {
      subtitlesByDefault = settings.playback.subtitlesByDefault;
      autoSelectSubtitle();
    }
  }

  function loadSettings(initial: boolean): void {
    getSettings()
      .then((view) => {
        applySettings(view.settings, initial);
      })
      .catch(() => {
        if (initial) {
          subtitlesByDefault = false;
          autoSelectSubtitle();
        }
      });
  }

  /** Opens Settings over the video, pausing it until they close. */
  function openSettings(section: SettingsSection): void {
    if (settingsSection !== null) {
      return;
    }
    menuOpen = false;
    subtitleMenuOpen = false;
    resumeAfterSettings = airPlaying ? !paused : video !== undefined && !video.paused;
    pauseVideo();
    settingsSection = section;
  }

  function closeSettings(): void {
    settingsSection = null;
    loadSettings(false);
    if (resumeAfterSettings) {
      void startPlaying();
    }
    poke();
  }

  function onKey(event: KeyboardEvent): void {
    // The settings, dialogs over the player (the queue's "Choose files"), the queue panel, and
    // form controls (the volume slider) handle their own keys: one key press must not also
    // pause or seek the video. Escape on the end card still leaves the player.
    const target = event.target instanceof Element ? event.target : null;
    if (
      settingsSection !== null ||
      target?.closest('dialog, aside, [role="tree"], [role="menu"], input, select, textarea') ||
      (event.key !== 'Escape' && target?.closest('.end-card'))
    ) {
      return;
    }
    // Space/Enter activate the focused control itself rather than the global play toggle.
    if (
      (event.key === ' ' || event.key === 'Enter') &&
      event.target instanceof Element &&
      event.target.closest('button, a') !== null
    ) {
      return;
    }
    if (event.key === ',' && (event.ctrlKey || event.metaKey) && !event.altKey) {
      event.preventDefault();
      openSettings('playback');
      return;
    }
    if (event.ctrlKey || event.metaKey || event.altKey) {
      return;
    }
    switch (event.key) {
      case ' ':
        event.preventDefault();
        togglePlay();
        break;
      case 'ArrowLeft':
        event.preventDefault();
        seekBy(-SEEK_STEP_SECS);
        break;
      case 'ArrowRight':
        event.preventDefault();
        seekBy(SEEK_STEP_SECS);
        break;
      case 'f':
      case 'F':
        event.preventDefault();
        toggleFullscreen();
        break;
      case 'm':
      case 'M':
        event.preventDefault();
        toggleMute();
        poke();
        break;
      case 'd':
      case 'D':
        if (debugKey) {
          event.preventDefault();
          showDebug = !showDebug;
        }
        break;
      case 'c':
      case 'C':
        if (findingEnglish && !subtitle) {
          event.preventDefault();
          void selectSubtitle(null);
          poke();
        } else if (subtitleMenu.some((o) => o.enabled)) {
          event.preventDefault();
          void selectSubtitle(
            toggledSubtitle(subtitleMenu, subtitle, lastSubtitle, navigator.languages),
          );
          poke();
        }
        break;
      case 'Escape':
        if (menuOpen || subtitleMenuOpen) {
          event.preventDefault();
          menuOpen = false;
          subtitleMenuOpen = false;
        } else if (!document.fullscreenElement) {
          // While fullscreen, Escape only leaves fullscreen.
          event.preventDefault();
          onBack();
        }
        break;
      default:
        break;
    }
  }

  function onFullscreenChange(): void {
    fullscreen = document.fullscreenElement !== null;
  }

  onMount(() => {
    // Already fullscreen when the queue's next video replaces the last one.
    onFullscreenChange();
    timer.play(startedAt);
    watchFrames();
    reportTimer = setInterval(reportProgress, 1000);
    stopStats = pollWhileVisible(pollStats, 1000);
    window.addEventListener('keydown', onKey, { capture: true });
    document.addEventListener('fullscreenchange', onFullscreenChange);
    poke();
    loadSettings(true);
    stopNetwork = followNetwork((next) => {
      network = next;
    });
    hasCounters = video !== undefined && hasDecodeCounters(video);
    if (hasCounters) {
      audioTimer = setInterval(sampleAudio, AUDIO_SAMPLE_MS);
    }
    video?.textTracks.addEventListener('addtrack', syncNativeTracks);
    video?.textTracks.addEventListener('removetrack', syncNativeTracks);
    video?.addEventListener('loadedmetadata', syncNativeTracks);
    syncNativeTracks();
    void restoreCaption().finally(() => {
      restored = true;
      autoSelectSubtitle();
    });
    void refreshSubtitles();
    // Resolves once the backend has read the container header (or given up); the embedded
    // subtitle tracks are known then too.
    streamAudio(stream.streamId)
      .then((info) => {
        audioInfo = info;
        probeDone = true;
        if (info.convertible) {
          startConversion();
        }
        if (subtitleList?.embedded === null) {
          void refreshSubtitles();
        }
      })
      .catch(() => undefined);
    void startPlaying();
  });

  onDestroy(() => {
    destroyed = true;
    clearTimeout(prepareTimer);
    clearTimeout(routePoll);
    if (routeActive) void airCall('stop').catch(() => undefined);
    clearTimeout(autoTimer);
    clearTimeout(airPlayTimer);
    playRequest += 1;
    converted?.destroy();
    forgetRestore();
    clearInterval(audioTimer);
    stopNetwork?.();
    window.removeEventListener('keydown', onKey, { capture: true });
    document.removeEventListener('fullscreenchange', onFullscreenChange);
    clearInterval(reportTimer);
    stopStats?.();
    clearTimeout(hideTimer);
    clearTimeout(chipTimer);
    clearTimeout(seekHoldTimer);
    timeouts.forEach(clearTimeout);
    if (video) {
      if (frameHandle !== null) {
        video.cancelVideoFrameCallback(frameHandle);
      }
      video.textTracks.removeEventListener('addtrack', syncNativeTracks);
      video.textTracks.removeEventListener('removetrack', syncNativeTracks);
      video.removeEventListener('loadedmetadata', syncNativeTracks);
      // Close the connection to the stream server.
      video.pause();
      video.removeAttribute('src');
      video.load();
    }
  });

  const hasFrameCallback = $derived(video !== undefined && 'requestVideoFrameCallback' in video);
</script>

<div
  class="player"
  class:audio={audio !== null}
  class:idle={!controlsVisible}
  bind:this={container}
  role="presentation"
  onpointermove={poke}
  onpointerdown={poke}
>
  {#if audio}
    <div class="now-playing" aria-hidden="true">
      <div class="art">
        <svg viewBox="0 0 24 24"
          ><path
            d="M9 18V6l11-2v12M9 18a3 3 0 1 1-3-3 3 3 0 0 1 3 3Zm11-2a3 3 0 1 1-3-3 3 3 0 0 1 3 3Z"
          /></svg
        >
      </div>
      <p class="track">{audio.title}</p>
      {#if audio.album}<p class="album">{audio.album}</p>{/if}
    </div>
  {/if}
  <!-- svelte-ignore a11y_media_has_caption (captions are added as text tracks from script) -->
  <video
    bind:this={video}
    crossorigin={capture ? 'anonymous' : undefined}
    src={convertedSrc ?? stream.url}
    preload="auto"
    playsinline
    onclick={togglePlay}
    ondblclick={toggleFullscreen}
    onplay={() => {
      if (airPlaying) return;
      paused = false;
      onPauseChange?.(false);
      ended = false;
    }}
    onpause={() => {
      if (airPlaying) return;
      paused = true;
      onPauseChange?.(true);
      report();
    }}
    ontimeupdate={() => {
      if (airPlaying) return;
      if (video) {
        currentTime = video.currentTime;
        captureCover(video);
        onTime?.(video.currentTime, video.duration);
      }
    }}
    ondurationchange={() => {
      if (airPlaying) return;
      if (video) {
        duration = video.duration;
        if (!resumed && Number.isFinite(duration)) {
          resumed = true;
          if (startAt > 0 && startAt < duration - 1) {
            video.currentTime = startAt;
          }
        }
        onTime?.(video.currentTime, video.duration);
      }
    }}
    onended={() => {
      if (airPlaying) return;
      report();
      const active = document.activeElement;
      const takeFocus = endCardTakesFocus(
        active !== null && container?.contains(active) === true,
        active !== null && active !== document.body,
      );
      ended = true;
      onEnded?.();
      if (takeFocus) {
        void tick().then(() => endPrimary?.focus());
      }
    }}
    onratechange={() => {
      if (video) {
        rate = video.playbackRate;
        if (airPlaying) void sendAir('speed', rate);
      }
    }}
    onvolumechange={() => {
      if (video) {
        muted = video.muted;
        volume = video.volume;
        if (airPlaying) void sendAir('volume', muted ? 0 : volume);
        if (!video.muted) {
          autoMuted = false;
        }
      }
    }}
    onseeking={() => {
      if (airPlaying) return;
      ended = false;
      timer.seeking();
      converted?.seeking();
      if (video) {
        currentTime = video.currentTime;
        if (gate.seeking(video.paused, video.currentTime)) {
          video.pause();
        }
      }
      seekHolding = gate.holding;
      watchFrames();
      report();
    }}
    onseeked={() => {
      if (airPlaying) return;
      timer.seeked();
      // The new position may already be painted (WebView2 paints it before `seeked`).
      if (gate.seeked()) {
        void startPlaying();
      }
      seekHolding = gate.holding;
      if (!hasFrameCallback) {
        frame();
        painted();
      }
      // Never stay paused because a paint went unseen.
      clearTimeout(seekHoldTimer);
      seekHoldTimer = setTimeout(() => {
        if (gate.expire()) {
          void startPlaying();
        }
        seekHolding = gate.holding;
      }, SEEK_HOLD_MAX_MS);
    }}
    onplaying={() => {
      if (airPlaying) return;
      stalled = false;
      if (!hasFrameCallback) {
        frame();
      }
    }}
    onwaiting={() => {
      if (airPlaying) return;
      stalled = true;
    }}
    oncanplay={() => {
      stalled = false;
    }}
    onerror={() => {
      if (airPlaying) return;
      // A late failure from the native MKV must not tear down its replacement.
      if (converted && video && video.currentSrc !== converted.src && video.src !== converted.src)
        return;
      if (capture && converted === null && !firstFrameSeen && video) {
        capture = false;
        video.removeAttribute('crossorigin');
        video.load();
        void video.play().catch(() => {
          needsClick = true;
        });
        return;
      }
      if (converted !== null) {
        conversionFailed = true;
        audioDismissed = false;
        stopConversion();
        return;
      }
      playbackError =
        'DeepCut couldn’t play this format. Open the saved file in another player, such as VLC.';
    }}
  ></video>
  {#if airPlaying}
    <div class="air-screen" role="status">
      <svg viewBox="0 0 24 24" aria-hidden="true">
        <path d="M7 17H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-2" />
        <path d="M12 14 6 21h12Z" fill="currentColor" stroke="none" />
      </svg>
      <span>{updatingCaptions ? 'Updating subtitles…' : 'AirPlay'}</span>
    </div>
  {/if}
  {#if visibleCaption}
    <div
      class="captions"
      class:choosing={subtitleMenuOpen}
      data-style={caption.style}
      data-size={caption.size}
      data-background={caption.background}
    >
      <span>{visibleCaption}</span>
    </div>
  {/if}

  <div
    class="topbar"
    class:visible={controlsVisible}
    data-tauri-drag-region={fullscreen ? undefined : 'deep'}
  >
    <button class="back" title="Back (Esc)" aria-label="Back" onclick={onBack}
      ><svg viewBox="0 0 24 24"><path d="M15 5l-7 7 7 7" /></svg></button
    >
    <span class="title" title={stream.fileName}>{title}</span>
  </div>

  {#if status}
    <div class="pill" aria-hidden="true">{status}</div>
  {:else if needsClick && !airPlaying}
    <div class="pill" aria-hidden="true">{START_HINT}</div>
  {/if}
  <!-- Always rendered, so the first message is announced too. -->
  <p class="sr-only" role="status">{spokenStatus}</p>

  {#if chip || autoMuted || audioMessage || subtitleLoading || subtitleError || airPlayNotice || preparingAirPlay}
    <div class="notices">
      {#if preparingAirPlay}
        <div class="notice" role="status">
          <span>Preparing for AirPlay…</span>
          <button type="button" onclick={stopAirPlay}>Cancel</button>
        </div>
      {/if}
      {#if airPlayNotice}
        <div class="notice" role="status">
          <span>{airPlayNotice}</span>
          <button
            type="button"
            class="dismiss"
            aria-label="Dismiss AirPlay tip"
            onclick={() => {
              airPlayNotice = '';
            }}
          >
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18" /></svg>
          </button>
        </div>
      {/if}
      {#if chip}
        <div class="notice chip" role="status">
          <span>{chip} ·</span>
          <button type="button" class="start-over" onclick={startOver}>Start over</button>
        </div>
      {/if}
      {#if autoMuted}
        <button
          type="button"
          class="unmute"
          onclick={() => {
            unmute();
            poke();
          }}
        >
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d="M4 9v6h4l5 4V5L8 9zM16 9l5 6M21 9l-5 6" />
          </svg>
          Muted — click to unmute
        </button>
      {/if}
      {#if audioMessage && !airPlaying}
        <div class="notice" role="status">
          <span>{audioMessage}</span>
          <button
            type="button"
            class="dismiss"
            aria-label="Dismiss"
            onclick={() => {
              audioDismissed = true;
            }}
          >
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18" /></svg>
          </button>
        </div>
      {/if}
      {#if subtitleLoading}
        <div class="notice" role="status"><span>Loading subtitles…</span></div>
      {/if}
      {#if subtitleError}
        <div class="notice" role="status">
          <span>{subtitleError}</span>
          <button
            type="button"
            class="dismiss"
            aria-label="Dismiss"
            onclick={() => {
              subtitleError = null;
            }}
          >
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18" /></svg>
          </button>
        </div>
      {/if}
    </div>
  {/if}

  <input
    bind:this={subtitleInput}
    class="file-input"
    type="file"
    accept={SUBTITLE_ACCEPT}
    tabindex="-1"
    aria-hidden="true"
    onchange={(event) => {
      const input = event.currentTarget;
      const file = input.files?.[0];
      // Cleared, so choosing the same file again still fires `change`.
      input.value = '';
      if (file) {
        void loadSubtitleFile(file);
      }
    }}
  />

  <Controls
    visible={controlsVisible}
    {paused}
    {currentTime}
    {duration}
    pieceMap={stats?.pieceMap ?? []}
    {thumbnails}
    {rate}
    {muted}
    {volume}
    {fullscreen}
    {canAirPlay}
    {airPlaying}
    onAirPlay={chooseAirPlay}
    status={statusInfo}
    bind:menuOpen
    onTogglePlay={togglePlay}
    onSeekBy={seekBy}
    onSeek={(fraction: number) => {
      dismissChip();
      seekTo(fraction);
    }}
    onRate={(value: number) => {
      setRate(value);
    }}
    onToggleMute={toggleMute}
    onVolume={(value: number) => {
      setVolume(value);
    }}
    onToggleFullscreen={toggleFullscreen}
    showTransport={!ended && !status}
    onScrub={(dragging: boolean) => {
      scrubbing = dragging;
    }}
    onHover={(inside: boolean) => {
      overControls = inside;
    }}
    onSettings={openSettings}
    {media}
    streamId={stream.streamId}
    timing={subtitle && originals.has(subtitle) ? (timings.get(subtitle) ?? null) : null}
    timingStatus={subtitle ? (syncNotes.get(subtitle) ?? '') : ''}
    onRefresh={() => void refreshSubtitles()}
    {findingEnglish}
    onPickOnline={(file: SubtitleFileDto) => void chooseOnline(file)}
    onTiming={(change: number | 'reset' | 'auto') => void adjust(change)}
    subtitles={subtitleMenu}
    {subtitle}
    bind:subtitleMenuOpen
    onSubtitle={(id: string | null) => {
      void selectSubtitle(id);
    }}
    onLoadSubtitles={() => {
      subtitleInput?.click();
    }}
  />

  {#if ended}
    <section class="end-card" aria-labelledby="end-card-heading">
      <h2 id="end-card-heading">{card.heading}</h2>
      {#if card.next}<p class="next" title={card.next}>{card.next}</p>{/if}
      <div class="end-actions">
        {#if card.primary === 'next' && onPlayNext}
          <button
            bind:this={endPrimary}
            type="button"
            class="primary"
            aria-keyshortcuts="Shift+N"
            onclick={onPlayNext}>Play next <kbd>(Shift+N)</kbd></button
          >
          <button
            type="button"
            onclick={() => {
              seekTo(0);
              void startPlaying();
            }}>Replay</button
          >
        {:else}
          <button
            bind:this={endPrimary}
            type="button"
            class="primary"
            onclick={() => {
              seekTo(0);
              void startPlaying();
            }}>Replay</button
          >
        {/if}
      </div>
    </section>
  {/if}

  {@render children?.()}

  {#if showDebug}
    <DebugOverlay {stats} error={statsError} />
  {/if}

  {#if settingsSection !== null}
    <div class="settings-overlay">
      <SettingsPage
        section={settingsSection}
        backLabel="Back to the video"
        onBack={closeSettings}
        saveQueue={async () => {
          await Promise.all([checkpoint(), saveQueue()]);
        }}
      />
    </div>
  {/if}
</div>

<style>
  .player {
    position: relative;
    height: 100%;
    overflow: hidden;
    background: #000;
  }

  .player.idle {
    cursor: none;
  }

  /* Audio: artwork in place of a picture; clicks still reach the media element beneath. */
  .now-playing {
    position: absolute;
    inset: 0;
    z-index: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.4rem;
    padding: 2rem;
    background: radial-gradient(circle at 50% 40%, rgb(238 238 242 / 14%), #000 65%);
    pointer-events: none;
    text-align: center;
  }

  .now-playing .art {
    display: grid;
    width: min(14rem, 40vmin);
    aspect-ratio: 1;
    margin-bottom: 1rem;
    place-items: center;
    border: 1px solid rgb(255 255 255 / 8%);
    border-radius: 1rem;
    background: linear-gradient(145deg, #29292c, #121014);
    box-shadow: 0 1.5rem 4rem rgb(0 0 0 / 50%);
  }

  .now-playing svg {
    width: 38%;
    height: 38%;
    fill: none;
    stroke: #f4f4f5;
    stroke-width: 1.4;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .now-playing .track {
    max-width: 40rem;
    margin: 0;
    overflow: hidden;
    color: #f4f1ea;
    font-size: 1.3rem;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .now-playing .album {
    max-width: 40rem;
    margin: 0;
    overflow: hidden;
    color: rgb(244 241 234 / 60%);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* The cursor never hides over audio: there is no picture to keep clear. */
  .player.audio.idle {
    cursor: default;
  }

  video {
    /* Block, not inline: inline media adds a baseline gap that overflows the window. */
    display: block;
    width: 100%;
    height: 100%;
    background: #000;
    object-fit: contain;
  }

  .air-screen {
    position: absolute;
    inset: 0;
    background: #0c0c0e;
    color: #eee;
    display: grid;
    justify-items: center;
    align-content: center;
    gap: 16px;
    font-weight: 500;
    font-size: 18px;
    letter-spacing: -0.03em;
    pointer-events: none;
  }
  .air-screen svg {
    width: 50px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.25;
    stroke-linecap: round;
  }
  .captions {
    --shade: rgb(0 0 0 / 50%);
    --scale: 1;
    position: absolute;
    z-index: 2;
    inset: auto 6% max(6%, 24px);
    display: flex;
    justify-content: center;
    text-align: center;
    pointer-events: none;
    font-size: calc(clamp(19px, min(2.7vw, 4.8vh), 72px) * var(--scale));
    font-family: -apple-system, BlinkMacSystemFont, system-ui, sans-serif;
    font-weight: 600;
    line-height: 1.25;
    color: white;
    text-shadow:
      0 1px 3px #000,
      0 0 6px #0009;
    transition: bottom 0.2s ease;
  }
  .player:not(.idle) .captions {
    bottom: max(7%, 128px);
  }
  .captions.choosing {
    right: min(430px, 47%);
  }
  .captions span {
    background: var(--shade);
    padding: 0.12em 0.38em 0.16em;
    border-radius: 0.22em;
    white-space: pre-line;
    overflow-wrap: anywhere;
    text-wrap: balance;
  }
  .captions[data-style='cinema'] {
    --shade: transparent;
    font-family: Georgia, serif;
    color: #fffefa;
    font-weight: 500;
  }
  .captions[data-style='warm'] {
    --shade: transparent;
    color: #ffe6ac;
    font-weight: 650;
  }
  .captions[data-style='contrast'] {
    --shade: black;
    font-weight: 800;
  }
  .captions[data-style='rounded'] {
    font-family: ui-rounded, system-ui, sans-serif;
    font-weight: 650;
  }
  .captions[data-style='mono'] {
    font-family: ui-monospace, monospace;
    font-weight: 500;
  }
  .captions[data-size='small'] {
    --scale: 0.8;
  }
  .captions[data-size='large'] {
    --scale: 1.18;
  }
  .captions[data-size='xl'] {
    --scale: 1.4;
  }
  .captions[data-size='xxl'] {
    --scale: 1.65;
  }
  .captions[data-background='none'] {
    --shade: transparent;
  }
  .captions[data-background='light'] {
    --shade: rgb(0 0 0 / 25%);
  }
  .captions[data-background='dim'] {
    --shade: rgb(0 0 0 / 50%);
  }
  .captions[data-background='dark'] {
    --shade: rgb(0 0 0 / 75%);
  }
  .captions[data-background='solid'] {
    --shade: black;
  }
  @media (prefers-reduced-motion: reduce) {
    .air-screen {
      position: absolute;
      inset: 0;
      background: #0c0c0e;
      color: #eee;
      display: grid;
      justify-items: center;
      align-content: center;
      gap: 16px;
      font-weight: 500;
      font-size: 18px;
      letter-spacing: -0.03em;
      pointer-events: none;
    }
    .air-screen svg {
      width: 50px;
      fill: none;
      stroke: currentColor;
      stroke-width: 1.25;
      stroke-linecap: round;
    }
    .captions {
      transition: none;
    }
  }

  .file-input {
    display: none;
  }

  .topbar {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    padding: 0 3vw;
    padding-left: max(3vw, var(--window-inset, 0px));
    height: var(--window-row, 88px);
    -webkit-user-select: none;
    user-select: none;
    z-index: 3;
    display: flex;
    align-items: center;
    gap: 18px;
    opacity: 0;
    transition: opacity 0.35s ease;
    pointer-events: none;
  }

  .topbar::before {
    content: '';
    position: absolute;
    z-index: -1;
    inset: 0 0 -48px;
    pointer-events: none;
    background: linear-gradient(180deg, rgb(0 0 0 / 60%), transparent);
  }

  :global(html.mac) .topbar.visible[data-tauri-drag-region] {
    pointer-events: auto;
  }

  .topbar.visible {
    opacity: 1;
  }

  .back {
    border: 1px solid #ffffff14;
    width: 44px;
    height: 44px;
    flex-shrink: 0;
    display: grid;
    place-items: center;
    cursor: pointer;
    border-radius: 50%;
    background: #28282b82;
    color: white;
    backdrop-filter: blur(18px);
  }
  .topbar.visible .back {
    pointer-events: auto;
  }
  .back:hover {
    background: #ffffff40;
  }
  .back svg {
    width: 23px;
    stroke: currentColor;
    stroke-width: 2.2;
    stroke-linecap: round;
    stroke-linejoin: round;
    fill: none;
  }
  .title {
    display: block;
    overflow: hidden;
    color: var(--text);
    font-size: 21px;
    font-weight: 610;
    letter-spacing: -0.025em;
    text-shadow: 0 1px 7px #0007;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* Inside the player, so it also shows in fullscreen. */
  .settings-overlay {
    display: flex;
    flex-direction: column;
    position: absolute;
    inset: 0;
    z-index: 5;
    background: var(--bg);
    cursor: auto;
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    margin: 0;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  .pill {
    position: absolute;
    left: 50%;
    top: 50%;
    max-width: 80%;
    padding: 0.5rem 1rem;
    border-radius: 2rem;
    background: rgb(10 10 12 / 65%);
    color: var(--text);
    font-size: 0.9rem;
    text-align: center;
    letter-spacing: 0.03em;
    transform: translate(-50%, -50%);
    pointer-events: none;
  }

  /* Over a finished video, also in fullscreen. Nothing plays next until the user chooses. */
  .end-card {
    position: absolute;
    top: 50%;
    left: 50%;
    z-index: 4;
    display: grid;
    justify-items: center;
    gap: 0.5rem;
    max-width: min(28rem, 85%);
    padding: 1.1rem 1.4rem;
    border: 1px solid rgb(255 255 255 / 8%);
    border-radius: 0.8rem;
    background: rgb(15 15 20 / 88%);
    box-shadow: 0 0.75rem 2rem rgb(0 0 0 / 50%);
    transform: translate(-50%, -50%);
  }

  @media (prefers-reduced-motion: no-preference) {
    .end-card {
      animation: end-card-in 0.2s ease-out;
    }
  }

  @keyframes end-card-in {
    from {
      opacity: 0;
    }
  }

  .end-card h2 {
    margin: 0;
    font-size: 1rem;
    font-weight: 600;
  }

  .end-card .next {
    max-width: 100%;
    margin: 0;
    overflow: hidden;
    color: var(--text-muted);
    font-size: 0.875rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .end-actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 0.5rem;
    margin-top: 0.35rem;
  }

  .end-actions button {
    padding: 0.45rem 0.9rem;
    border: 1px solid rgb(255 255 255 / 14%);
    border-radius: 0.5rem;
    background: rgb(255 255 255 / 4%);
    color: var(--text);
    font: inherit;
    font-size: 0.875rem;
    cursor: pointer;
  }

  .end-actions button:hover {
    background: rgb(255 255 255 / 10%);
  }

  .end-actions button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  .end-actions .primary {
    border-color: var(--accent);
    background: var(--accent);
    color: #171719;
    font-weight: 600;
  }

  .end-actions .primary:hover {
    background: var(--accent);
    filter: brightness(1.08);
  }

  .end-actions kbd {
    margin-left: 0.3rem;
    font: inherit;
    font-size: 0.75rem;
    font-weight: 500;
  }

  /* Below the title, above the video; they stay while the controls fade. */
  .notices {
    position: absolute;
    top: 3rem;
    left: 50%;
    z-index: 3;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.5rem;
    width: max-content;
    max-width: min(36rem, 90%);
    transform: translateX(-50%);
  }

  .unmute,
  .notice {
    background: rgb(10 10 12 / 65%);
    color: var(--text);
    font: inherit;
    font-size: 0.85rem;
  }

  .unmute {
    display: inline-flex;
    align-items: center;
    gap: 0.45rem;
    padding: 0.45rem 1rem 0.45rem 0.8rem;
    border: none;
    border-radius: 2rem;
    letter-spacing: 0.03em;
    cursor: pointer;
  }

  .unmute:hover,
  .unmute:focus-visible {
    background: rgb(30 30 36 / 80%);
  }

  .notice {
    display: flex;
    align-items: flex-start;
    gap: 0.5rem;
    padding: 0.55rem 0.5rem 0.55rem 0.9rem;
    border-radius: 0.6rem;
    line-height: 1.4;
  }

  .chip {
    align-items: center;
    padding-right: 0.6rem;
  }

  .start-over {
    padding: 0.1rem 0.35rem;
    border: none;
    border-radius: 0.3rem;
    background: none;
    color: var(--accent);
    font: inherit;
    font-weight: 500;
    cursor: pointer;
  }

  .start-over:hover,
  .start-over:focus-visible {
    background: rgb(255 255 255 / 10%);
  }

  .dismiss {
    display: grid;
    flex: none;
    place-items: center;
    width: 1.5rem;
    height: 1.5rem;
    padding: 0;
    border: none;
    border-radius: 0.3rem;
    background: none;
    color: var(--text-muted);
    cursor: pointer;
  }

  .dismiss:hover,
  .dismiss:focus-visible {
    background: rgb(255 255 255 / 10%);
    color: var(--text);
  }

  .notices svg {
    width: 1.1rem;
    height: 1.1rem;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.6;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .dismiss svg {
    width: 0.9rem;
    height: 0.9rem;
  }
</style>
