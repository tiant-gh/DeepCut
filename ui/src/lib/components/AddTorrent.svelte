<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
<script lang="ts">
  /*
   * The search page. It stays mounted while other views are shown, so a search, its results,
   * and the filters are exactly as they were when the user comes back. Each search is kept in
   * a small cache, so Back and Forward move between recent searches without searching again.
   */
  import { onMount, untrack } from 'svelte';
  import {
    cancelSearch,
    errorMessage,
    fetchThumbnails,
    isIpcError,
    prefetchTorrents,
    preloadStatus,
    previewFrame,
    searchTorrentsProgressive,
    type PreloadStatusDto,
    type PreviewFrameDto,
    type SearchResponseDto,
    type SearchResultDto,
  } from '../ipc';
  import { readTorrentFile } from '../files';
  import {
    DEFAULT_FILTERS,
    applyFilters,
    bestPickHidden,
    categoryChoices,
    categoryIds,
    facets,
    type SearchFilters,
  } from '../filters';
  import { evictSearches, normalizeQuery, rememberQuery } from '../recent';
  import {
    looksLikeLink,
    pendingSourcesLabel,
    framePossible,
    prefetchRequests,
    preloadActive,
    searchDelay,
    thumbnailRequests,
    withRecent,
    withRecentEntry,
  } from '../search';
  import SearchFiltersBar from './SearchFilters.svelte';
  import SearchResults from './SearchResults.svelte';
  import type { QueueEntryState } from '../queue';

  import Spotlight from './Spotlight.svelte';
  import { mergeInfo } from '../discoveryMerge';
  import TitleFeature from './TitleFeature.svelte';
  import EpisodePicker from './EpisodePicker.svelte';
  import {
    episodeCodes,
    latestAvailable,
    selectEpisode,
    titleQuery,
    withEpisodeResults,
    type Listing,
  } from '../discovery';
  import { matchTitle } from '../discoveryCache';
  import { shelf, visible, rememberResult } from '../shelf.svelte';
  import { marked, type Media } from '../collection';
  interface Props {
    activePage: boolean;
    onSources: () => void;
    inLibrary: (item: Media) => boolean;
    onDownload: (item: Media) => void;
    isTorrentBusy: (source: string, infoHash?: string | null) => boolean;
    error: string | null;
    /** The search to show, from the navigation history; null shows the empty search page. */
    searchId: number | null;
    onLink: (link: string, infoHash?: string | null) => void;
    onFile: (bytes: Uint8Array) => void;
    /** Adds a search result and plays it at once: its preloaded file, if known. */
    onPlay?: (magnet: string, fileIndex: number | null, infoHash: string | null) => void;
    /** Adds a search result to the queue: its preloaded file, if known. */
    onQueue?: (result: SearchResultDto, fileIndex: number | null) => void;
    /** Whether a search result's selected video is already in the queue. */
    queuedState?: (result: SearchResultDto, fileIndex: number | null) => QueueEntryState | null;
    /** A new search started (`id`), or the results were cleared (null): a new history entry. */
    onSearch: (id: number | null) => void;
    /** Searches dropped from the cache, so history entries for them can be removed. */
    onForget: (ids: number[]) => void;
    /** Each change puts the cursor in the search box, with its text selected. */
    focusRequest?: number;
  }

  let {
    activePage,
    onSources,
    inLibrary,
    onDownload,
    isTorrentBusy,
    error,
    searchId,
    onLink,
    onFile,
    onPlay,
    onQueue,
    queuedState,
    onSearch,
    onForget,
    focusRequest = 0,
  }: Props = $props();

  interface Search {
    listing?: Listing;
    id: number;
    query: string;
    response: SearchResponseDto | null;
    progress: { completed: number; total: number } | null;
    searching: boolean;
    /** Stopped by the user: later progress is ignored. */
    stopped: boolean;
    error: string | null;
    /** Torznab category ids the search service was asked for (empty: every category). */
    categories: readonly number[];
  }

  let link = $state('');
  const busy = $derived(looksLikeLink(link.trim()) && isTorrentBusy(link.trim()));
  let fileInput: HTMLInputElement | undefined = $state();
  let queryInput: HTMLInputElement | undefined = $state();
  let localError = $state<string | null>(null);
  let searches = $state.raw<Search[]>([]);
  let recent = $state.raw<string[]>([]);
  let recentRow = $state<HTMLDivElement>();
  let holdRecent = $state(false);
  let filters = $state<SearchFilters>({ ...DEFAULT_FILTERS });
  let preload = $state<PreloadStatusDto | null>(null);
  let preloadTimer: ReturnType<typeof setTimeout> | undefined;
  // Bumped when polling stops, so a check still waiting for its answer does not start a second
  // loop beside the new one.
  let preloadRun = 0;
  let nextId = 1;

  // How often the preload of the best pick is checked, and how many checks may pass after the
  // search ends before the backend reports it (it starts once the pick has held for 2 s, or
  // when the search finishes).
  const PRELOAD_POLL_MS = 700;
  const PRELOAD_START_CHECKS = 5;
  // Searches submitted within this long of the last one sent collapse into the last.
  const SEARCH_GAP_MS = 300;
  // The torrent details of the first results shown are fetched in the background, once the
  // list has held still for a moment, so that Play on any of them starts sooner.
  const PREFETCH_COUNT = 12;
  const PREFETCH_WAIT_MS = 1500;
  // Results (by key) remembered as prefetched (the backend keeps 64 torrents).
  const PREFETCH_REMEMBER = 64;
  let lastSentAt: number | null = null;
  let prefetched = $state.raw<ReadonlySet<string>>(new Set());
  // The info hash of each prefetched result, by key (download-only results learn theirs then).
  let prefetchedHashes = $state.raw<ReadonlyMap<string, string>>(new Map());
  let prefetchKey = '';
  // Thumbnails: a picture from inside each torrent (by key), asked for once its metadata is
  // known, and a frame of the preloaded best pick. Results tried (with or without a picture)
  // are not asked for again.
  const THUMBNAIL_COUNT = 12;
  const THUMBNAIL_WAIT_MS = 800;
  const THUMBNAIL_REMEMBER = 200;
  let thumbnails = $state.raw<ReadonlyMap<string, string>>(new Map());
  let thumbnailsTried: ReadonlySet<string> = new Set();
  let thumbnailKey = '';
  let frame = $state<PreviewFrameDto | null>(null);

  const active = $derived(searches.find((s) => s.id === searchId) ?? null);
  const searching = $derived(active?.searching ?? false);
  const all = $derived(
    (active?.response?.results ?? [])
      .filter(
        (r) =>
          shelf.allow ||
          (!r.adult && visible({ source: r.link, infoHash: r.infoHash, title: r.title })),
      )
      .map((r) =>
        frame?.audioLanguages && frame.infoHash === r.infoHash && r.bestPick
          ? { ...r, previewAudio: frame.audioLanguages }
          : r,
      ),
  );
  const menuIds = $derived(categoryIds(filters.category));
  // A search made in the chosen category was narrowed by the service, whose category labels
  // vary (`TV/Anime`, `5040`); the category is filtered here only for other searches.
  const narrowed = $derived(
    active !== null && menuIds.length > 0 && sameIds(active.categories, menuIds),
  );
  const shown = $derived(applyFilters(all, narrowed ? { ...filters, category: null } : filters));
  const shownResponse = $derived(active?.response ? { ...active.response, results: shown } : null);
  const pickHidden = $derived(bestPickHidden(all, shown));
  // Searching by category: the menu in the search box narrows the results to one category.
  const categories = $derived(categoryChoices(facets(all).categories, filters.category));
  const hasResults = $derived(active !== null && (active.response !== null || active.searching));
  // The best pick so far: the backend preloads it once it has settled, often while the search
  // is still running, so its progress is shown from then on.
  const bestHash = $derived(active?.response?.results.find((r) => r.bestPick)?.infoHash ?? null);
  const pending = $derived(
    searching
      ? pendingSourcesLabel(active?.progress?.completed ?? 0, active?.progress?.total ?? 0)
      : null,
  );

  // Choosing another category searches again in it (or shows that search, if it is cached).
  let shownCategory: string | null = DEFAULT_FILTERS.category;
  $effect(() => {
    const category = filters.category;
    if (category === shownCategory) {
      return;
    }
    shownCategory = category;
    untrack(() => {
      if (active !== null && !sameIds(active.categories, categoryIds(category))) {
        searchAgain(active.query);
      }
    });
  });

  // Showing another search (Back, Forward, or a recent search) puts its words in the box.
  let shownId: number | null = null;
  let beforeListing: SearchFilters | undefined;
  $effect.pre(() => {
    if (searchId !== shownId) {
      shownId = searchId;
      const s = searches.find((x) => x.id === searchId);
      // Browsing a show's encodes must not turn the next text search into a TV-only query.
      if (s?.listing) {
        beforeListing ??= untrack(() => ({ ...filters }));
        shownCategory = s.listing.tv ? 'TV' : 'Movies';
        filters = { ...DEFAULT_FILTERS, category: shownCategory };
      } else if (beforeListing && !s) {
        shownCategory = beforeListing.category;
        filters = beforeListing;
        beforeListing = undefined;
      }
      link = s?.query ?? '';
      localError = null;
    }
  });

  // Follows the best pick's preload; starts over when the search ends, since the final pick
  // may only be preloaded then.
  $effect(() => {
    const hash = bestHash;
    const running = searching;
    untrack(() => {
      if (preload?.infoHash !== hash) {
        preload = null;
      }
    });
    if (hash !== null) {
      void followPreload(hash, running, preloadRun);
    }
    return stopPreloadPolling;
  });

  $effect(() => {
    if (active?.listing) return;
    const requests = prefetchRequests(
      shown,
      PREFETCH_COUNT,
      untrack(() => prefetched),
    );
    const key = requests.map((r) => r.key).join(' ');
    if (key === '' || key === prefetchKey) {
      return;
    }
    // The backend replaces its previous request with this one.
    const timer = setTimeout(
      () => {
        prefetchKey = key;
        void prefetchTorrents(requests, (ready) => {
          prefetched = withRecent(prefetched, ready.key, PREFETCH_REMEMBER);
          prefetchedHashes = withRecentEntry(
            prefetchedHashes,
            ready.key,
            ready.infoHash,
            PREFETCH_REMEMBER,
          );
        }).catch(() => undefined);
      },
      searching ? PREFETCH_WAIT_MS : 0,
    );
    return () => {
      clearTimeout(timer);
    };
  });

  $effect(() => {
    const best = shown.find((r) => r.bestPick);
    const bestReady =
      best !== undefined &&
      preload !== null &&
      preload.infoHash === best.infoHash &&
      preload.phase !== 'resolving';
    if (active?.listing) return;
    const requests = thumbnailRequests(
      shown,
      THUMBNAIL_COUNT,
      prefetchedHashes,
      untrack(() => thumbnailsTried),
      bestReady,
    );
    const key = requests.map((r) => r.key).join(' ');
    if (key === '' || key === thumbnailKey) {
      return;
    }
    // The backend replaces its previous request; results it had not finished come back here.
    const timer = setTimeout(() => {
      thumbnailKey = key;
      void fetchThumbnails(requests, (thumbnail) => {
        thumbnailsTried = withRecent(thumbnailsTried, thumbnail.key, THUMBNAIL_REMEMBER);
        if (thumbnail.dataUrl !== null) {
          thumbnails = withRecentEntry(
            thumbnails,
            thumbnail.key,
            thumbnail.dataUrl,
            THUMBNAIL_REMEMBER,
          );
        }
      }).catch(() => undefined);
    }, THUMBNAIL_WAIT_MS);
    return () => {
      clearTimeout(timer);
    };
  });

  // A frame of the best pick, once its preload (the start of the video) is ready.
  $effect(() => {
    const best = shown.find((r) => r.bestPick);
    const ready =
      best !== undefined &&
      best.infoHash !== null &&
      framePossible(best.quality) &&
      preload?.infoHash === best.infoHash &&
      preload.phase === 'ready';
    if (!ready || untrack(() => frame?.infoHash) === best.infoHash) {
      return;
    }
    void previewFrame()
      .then((preview) => {
        if (preview !== null && preview.infoHash === best.infoHash) {
          frame = preview;
        }
      })
      .catch(() => undefined);
  });

  // Do not carry pending searches across a change of content settings.
  onMount(() => {
    return () => {
      stopPreloadPolling();
      searches = [];
    };
  });

  $effect(() => {
    if (focusRequest > 0) {
      queryInput?.focus();
      queryInput?.select();
    }
  });

  function stopPreloadPolling(): void {
    preloadRun += 1;
    clearTimeout(preloadTimer);
    preloadTimer = undefined;
  }

  /**
   * Follows the backend's preload of the best pick until it finishes; while the search runs
   * (`running`), keeps checking until the preload starts.
   */
  async function followPreload(
    infoHash: string,
    running: boolean,
    run: number,
    checks = 0,
  ): Promise<void> {
    let status: PreloadStatusDto | null;
    try {
      status = await preloadStatus();
    } catch {
      return;
    }
    if (run !== preloadRun || bestHash !== infoHash) {
      return;
    }
    const ours = status !== null && status.infoHash === infoHash;
    preload = ours ? status : null;
    if (ours ? preloadActive(status) : running || checks < PRELOAD_START_CHECKS) {
      preloadTimer = setTimeout(() => {
        void followPreload(infoHash, running, run, checks + 1);
      }, PRELOAD_POLL_MS);
    }
  }

  function preloadedFile(result: SearchResultDto): number | null {
    return result.infoHash !== null && preload?.infoHash === result.infoHash
      ? preload.fileIndex
      : null;
  }

  function submit(event: SubmitEvent): void {
    event.preventDefault();
    const trimmed = link.trim();
    if (trimmed.length === 0 || busy) {
      return;
    }
    localError = null;
    if (looksLikeLink(trimmed)) {
      onLink(trimmed);
    } else if (active?.listing?.episode && trimmed === titleQuery(active.listing)) {
      searchEpisode(active.id, active.listing);
    } else {
      void search(trimmed);
    }
  }

  function update(id: number, change: Partial<Search>): void {
    searches = searches.map((s) => (s.id === id ? { ...s, ...change } : s));
  }

  // An episode can change without navigating away. An old request must never
  // overwrite the new selection, even when the user switches back to the same code.
  let request = 0;
  function searchEpisode(id: number, listing: Listing) {
    const query = titleQuery(listing);
    if (marked(query) || listing.details?.restricted) return;
    const categories = categoryIds('TV');
    localError = null;
    update(id, {
      listing,
      query,
      categories,
      response: { results: listing.rows, indexers: [], excludedAdult: 0 },
      error: null,
      stopped: false,
      searching: true,
      progress: null,
    });
    void runSearch(id, query, categories);
  }

  function switchEpisode(item: Listing, code: string) {
    if (!active?.listing || item.episode === code) return;
    const listing = selectEpisode(item, code);
    if (listing.episode !== code) return;
    link = titleQuery(listing);
    if (!listing.rows.length) {
      searchEpisode(active.id, listing);
      return;
    }
    stop();
    localError = null;
    update(active.id, {
      listing,
      query: link,
      searching: false,
      stopped: false,
      progress: null,
      error: null,
      response: { results: listing.rows, indexers: [], excludedAdult: 0 },
    });
  }

  function viewSources(item: Listing) {
    const id = nextId++;
    const category = item.tv ? 'TV' : 'Movies';
    const entry: Search = {
      id,
      listing: item,
      query: titleQuery(item),
      categories: categoryIds(category),
      response: { results: item.rows, indexers: [], excludedAdult: 0 },
      progress: null,
      searching: false,
      stopped: false,
      error: null,
    };
    const { kept, dropped } = evictSearches([...searches, entry], id);
    searches = kept;
    if (dropped.length) onForget(dropped);
    onSearch(id);
    if (!item.details || item.tv)
      void matchTitle(item, shelf.posters, item.tv).then((details) => {
        if (details?.restricted)
          update(id, {
            response: { results: [], indexers: [], excludedAdult: 1 },
            listing: { ...item, rows: [], details },
            searching: false,
            stopped: true,
          });
        else if (details) {
          const current = searches.find((s) => s.id === id)?.listing;
          if (!current || (current.details && current.details.id !== details.id)) return;
          const previous = current.details;
          update(id, {
            listing: {
              ...current,
              details: mergeInfo(previous, details),
            },
          });
        }
      });
    if (item.episode && !item.rows.length) searchEpisode(id, item);
  }

  async function search(words: string): Promise<void> {
    const query = normalizeQuery(words);
    if (!shelf.allow && marked(query)) {
      localError = 'Unlock Adult Content in Settings to run this search.';
      return;
    }
    const categories = categoryIds(filters.category);
    // The same words again while they are being searched: nothing to do.
    if (active?.searching && active.query === query && sameIds(active.categories, categories)) {
      return;
    }
    const id = nextId++;
    recent = rememberQuery(recent, query);
    const { kept, dropped } = evictSearches(
      [
        ...searches,
        {
          id,
          query,
          response: null,
          progress: null,
          searching: true,
          stopped: false,
          error: null,
          categories,
        },
      ],
      id,
    );
    searches = kept;
    if (dropped.length > 0) {
      onForget(dropped);
    }
    onSearch(id);
    await runSearch(id, query, categories);
  }

  async function runSearch(id: number, query: string, categories: readonly number[]) {
    const run = ++request;
    searches = searches.map((s) =>
      s.id !== id && s.searching ? { ...s, searching: false, stopped: true } : s,
    );
    const isLive = () =>
      request === run && searches.some((s) => s.id === id && s.searching && !s.stopped);
    const receive = (response: SearchResponseDto, progress: Search['progress']) => {
      if (!isLive()) return;
      const listing = searches.find((s) => s.id === id)?.listing;
      const change = { searching: progress !== null, progress };
      if (!listing) {
        update(id, { ...change, response });
        return;
      }
      if (listing.details?.restricted) return;
      const next = withEpisodeResults(
        listing,
        response.results.filter((row) =>
          visible({ title: row.title, source: row.link, infoHash: row.infoHash }),
        ),
      );
      update(id, { ...change, listing: next, response: { ...response, results: next.rows } });
    };
    const wait = searchDelay(lastSentAt, performance.now(), SEARCH_GAP_MS);
    if (wait > 0) {
      await new Promise((resolve) => setTimeout(resolve, wait));
      if (!isLive()) {
        return;
      }
    }
    lastSentAt = performance.now();
    try {
      const response = await searchTorrentsProgressive(
        query,
        (progress) => {
          receive(progress.response, { completed: progress.completed, total: progress.total });
        },
        categories,
      );
      receive(response, null);
    } catch (reason: unknown) {
      // A newer search, or Stop, cancels this one in the backend: its results so far stay.
      const cancelled = isIpcError(reason) && reason.kind === 'cancelled';
      if (!isLive()) return;
      if (cancelled) {
        update(id, { searching: false, stopped: true });
      } else {
        update(id, { error: errorMessage(reason), searching: false });
      }
    }
  }

  /**
   * A recent search, or the same words in another category: shows cached results if that search
   * finished, otherwise searches again.
   */
  function searchAgain(query: string): void {
    const ids = categoryIds(filters.category);
    const cached = [...searches]
      .reverse()
      .find(
        (s) =>
          s.query.toLowerCase() === query.toLowerCase() &&
          sameIds(s.categories, ids) &&
          !s.listing &&
          !s.searching &&
          s.error === null &&
          s.response !== null,
      );
    if (cached) {
      recent = rememberQuery(recent, query);
      onSearch(cached.id);
    } else {
      void search(query);
    }
  }

  function sameIds(a: readonly number[], b: readonly number[]): boolean {
    return a.length === b.length && a.every((id, i) => id === b[i]);
  }

  function stop(): void {
    if (active?.searching === true) {
      update(active.id, { searching: false, stopped: true });
      cancelSearch().catch(() => undefined);
    }
  }

  function clearSearch(): void {
    stop();
    localError = null;
    onSearch(null);
    queryInput?.focus();
  }

  async function readFile(file: File): Promise<void> {
    try {
      const bytes = await readTorrentFile(file);
      localError = null;
      onFile(bytes);
    } catch (reason: unknown) {
      localError = errorMessage(reason);
    }
  }

  function chosen(event: Event): void {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (file) {
      void readFile(file);
    }
  }
</script>

<svelte:window
  onpointerup={() => (holdRecent = false)}
  onpointercancel={() => (holdRecent = false)}
/>

<section
  class="add"
  aria-label="Discovery"
  onpointerdown={() => {
    // Keep the clicked filter under the pointer when the search field loses focus.
    holdRecent = !!recentRow?.offsetHeight;
  }}
>
  <div class="hero">
    <h1>Discovery</h1>
    <form onsubmit={submit} role="search">
      <div class="entry glass">
        <svg class="lens" viewBox="0 0 24 24" aria-hidden="true"
          ><circle cx="10" cy="10" r="7" /><path d="m15 15 6 6" /></svg
        >
        <input
          bind:this={queryInput}
          type="text"
          bind:value={link}
          placeholder="Search movies, TV or paste a link"
          aria-label="Search, or paste a magnet or torrent link"
          autocomplete="off"
          spellcheck="false"
        />
        {#if link || active?.response}<button
            type="button"
            class="reset"
            aria-label="Clear search"
            onclick={() => {
              link = '';
              clearSearch();
            }}>×</button
          >{/if}
      </div>
      <select
        class="category drift-menu"
        class:set={filters.category !== null}
        bind:value={filters.category}
        aria-label="Category"
        title="Search in one category"
      >
        <option value={null}>All categories</option>
        {#each categories as choice (choice.value)}
          <option value={choice.value}
            >{choice.value}{all.length > 0 ? ' (' + String(choice.count) + ')' : ''}</option
          >
        {/each}
      </select>
      <button
        class="action"
        class:prominent={!!link.trim()}
        type="submit"
        disabled={busy || !link.trim()}
      >
        {looksLikeLink(link.trim()) ? 'Open' : 'Search'}
      </button>
    </form>
    <div class="tools glass">
      <button type="button" onclick={() => fileInput?.click()}
        ><svg viewBox="0 0 24 24"
          ><path d="M3 6q0-2 2-2h5l3 3h7q1 0 1 2v9q0 2-2 2H5q-2 0-2-2ZM3 10h18" /></svg
        >Open .torrent</button
      >
      <button type="button" onclick={onSources}
        ><svg viewBox="0 0 24 24"
          ><path d="M3 7h5m4 0h9M3 17h10m4 0h4" /><circle cx="10" cy="7" r="2.5" /><circle
            cx="15"
            cy="17"
            r="2.5"
          /></svg
        >Sources</button
      >
    </div>
    {#if !hasResults && recent.length}
      <div class="recent" class:held={holdRecent} bind:this={recentRow}>
        <h2>Recent searches</h2>
        {#each recent as query (query)}
          <button
            class="chip"
            title={query}
            onclick={() => {
              searchAgain(query);
            }}>{query}</button
          >
        {/each}
        <button
          class="link"
          aria-label="Clear recent searches"
          onclick={() => {
            recent = [];
            queryInput?.focus();
          }}>Clear</button
        >
      </div>
    {/if}
  </div>
  <input
    bind:this={fileInput}
    type="file"
    accept=".torrent,application/x-bittorrent"
    hidden
    onchange={chosen}
  />

  {#if active?.listing && (all.length || (active.listing.tv && !active.listing.rows.length)) && !active.listing.details?.restricted}
    <TitleFeature
      items={[active.listing]}
      detail
      {searching}
      onView={(item: Listing) => {
        if (item.episode) searchEpisode(active.id, item);
        else void search(titleQuery(item));
      }}
    />
    {#if active.listing.versions?.length}
      {@const series = active.listing}
      {@const codes = episodeCodes(
        active.listing.versions.map((v) => v.code),
        series.details,
      )}
      <EpisodePicker
        title="Episodes"
        {codes}
        guide
        info={series.details}
        latest={latestAvailable(series.versions)}
        selected={series.episode}
        choose={(code: string) => {
          switchEpisode(series, code);
        }}
      />
    {/if}
  {/if}
  <p class="status" aria-live="polite">
    {#if searching}
      <!-- How many sources are left is shown with the results, out of this live region. -->
      Searching your sources…
      <button type="button" class="link" onclick={stop}>Stop</button>
    {:else if localError ?? error ?? active?.error}
      <span role="alert">{localError ?? error ?? active?.error}</span>
    {:else if busy}
      Fetching torrent details…
    {:else if active?.stopped}
      Search stopped.
    {/if}
  </p>
  <div hidden={hasResults}>
    <Spotlight
      activePage={activePage && !hasResults}
      {inLibrary}
      {onDownload}
      onView={viewSources}
      find={(title: string) => {
        link = title;
        void search(title);
      }}
      isBusy={(item: Media) => isTorrentBusy(item.source, item.infoHash)}
      onPlay={(item: Media) => onPlay?.(item.source, null, item.infoHash)}
    />
  </div>
  {#if active?.response && !searching}
    {#each active.response.indexers.filter((i) => i.error && ['Internet Archive', 'Local Jackett', 'Emberglow'].includes(i.name)) as source (source.name)}
      <p class="issue">
        {source.name}: {source.error}
        <button class="link" onclick={onSources}>Manage sources</button>
      </p>
    {/each}
  {/if}
  {#if active?.response && all.length > 0 && (!active.listing || all.length > 1 || !shown.length)}
    <SearchFiltersBar bind:filters results={all} shown={shown.length} bestPickHidden={pickHidden} />
  {/if}

  {#if shownResponse && (shown.length > 0 || all.length === 0)}
    <SearchResults
      response={shownResponse}
      listing={active?.listing}
      onEpisode={viewSources}
      {activePage}
      privateSearch={marked(active?.query ?? '')}
      {isTorrentBusy}
      {preload}
      searching={pending}
      {prefetched}
      {thumbnails}
      {frame}
      onAdd={(result: SearchResultDto) => {
        rememberResult(result, thumbnails.get(result.key));
        onLink(result.link, result.infoHash);
      }}
      onPlay={onPlay
        ? (result: SearchResultDto) => {
            rememberResult(result, thumbnails.get(result.key));
            onPlay(result.link, preloadedFile(result), result.infoHash);
          }
        : undefined}
      onQueue={onQueue
        ? (result: SearchResultDto) => {
            rememberResult(result, thumbnails.get(result.key));
            onQueue(result, preloadedFile(result));
          }
        : undefined}
      queuedState={queuedState
        ? (result: SearchResultDto) => queuedState(result, preloadedFile(result))
        : undefined}
    />
  {:else if shownResponse}
    <p class="none">
      None of the {all.length} results match these filters.
      <button
        type="button"
        class="link"
        onclick={() => {
          filters = { ...DEFAULT_FILTERS, sort: filters.sort };
        }}>Reset filters</button
      >
    </p>
  {/if}
</section>

<style>
  .hero:not(:focus-within) .recent:not(.held) {
    display: none;
  }

  .add {
    box-sizing: border-box;
    max-width: 2160px;
    padding: 10px var(--edge) 40px;
    margin: auto;
    overflow-x: clip;
  }
  .hero,
  .tools,
  form,
  .tools button,
  .recent {
    display: flex;
    align-items: center;
  }
  h1,
  h2,
  p {
    margin: 0;
  }
  h1 {
    position: absolute;
    clip-path: inset(50%);
    width: 1px;
    height: 1px;
    overflow: hidden;
  }
  h2 {
    font-size: 14px;
    font-weight: 550;
    color: var(--text-muted);
  }
  button,
  input,
  select {
    font: inherit;
    color: inherit;
    background: none;
    border: 0;
    padding: 0;
    cursor: pointer;
  }

  .hero {
    flex-wrap: wrap;
    gap: 18px 14px;
    margin-bottom: 18px;
  }
  form {
    flex: 1;
    gap: 10px;
    min-width: 0;
  }
  .entry {
    display: flex;
    align-items: center;
    flex: 1;
    min-width: 0;
    height: var(--major);
    padding: 0 8px 0 16px;
  }
  .entry:focus-within {
    outline: 2px solid #becce799;
    outline-offset: 2px;
  }
  input[type='text'] {
    font-size: 16px;
    flex: 1;
    min-width: 0;
    outline: none;
    cursor: text;
    height: 100%;
  }
  input::placeholder {
    color: var(--text-muted);
  }
  svg {
    width: 19px;
    stroke: currentColor;
    stroke-linecap: round;
    stroke-linejoin: round;
    stroke-width: 1.8;
    fill: none;
    flex: none;
  }
  .lens {
    margin-right: 11px;
    color: var(--secondary);
    width: 21px;
  }
  .reset {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    font-size: 23px;
    border-radius: 50%;
    color: var(--text);
  }
  .reset:hover {
    background: var(--surface-control);
  }
  .category {
    width: 177px;
  }
  .category.set,
  .link {
    color: var(--accent);
  }
  .tools {
    gap: 3px;
    padding: 4px;
  }
  .tools button {
    border-radius: var(--pill);
    gap: 8px;
    height: 38px;
    color: var(--secondary);
    padding: 0 13px;
    white-space: nowrap;
    font: var(--control-font);
  }
  .tools button:hover {
    background: var(--surface-control);
  }
  .tools button:first-child {
    position: relative;
  }
  .tools button:first-child:after {
    position: absolute;
    right: -2px;
    content: '';
    width: 1px;
    height: 18px;
    background: var(--hover);
  }
  .link:hover {
    color: var(--text);
  }
  .status,
  .none,
  .issue {
    color: var(--text-muted);
    font-size: 14px;
  }
  .status:not(:empty),
  .issue {
    margin: 0 0 16px;
  }
  .status:empty {
    display: none;
  }
  .status span,
  .issue {
    color: var(--error);
  }
  .recent {
    flex-basis: 100%;
    min-width: 0;
    gap: 10px;
    flex-wrap: wrap;
  }
  .chip {
    max-width: min(100%, 32ch);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    background: var(--surface-control);
    border-radius: var(--pill);
    font-size: 14px;
    padding: 7px 14px;
  }
  .chip:hover {
    background: var(--hover);
  }

  @media (max-width: 1140px) {
    .hero {
      column-gap: 10px;
    }
    .tools button {
      padding: 0 10px;
    }
    .category {
      max-width: 160px;
    }
    input[type='text'] {
      font-size: 15px;
    }
  }
  @media (max-height: 680px) {
    .hero {
      row-gap: 12px;
      margin-bottom: 12px;
    }
  }
</style>
