<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
<script lang="ts">
  import { untrack } from 'svelte';
  import { getSettings } from '../ipc';
  import { picks, marked, type Media } from '../collection';
  import { shelf, visible, isAdult } from '../shelf.svelte';
  import {
    topRated,
    recentFirst,
    titleQuery,
    groupListings,
    isListing,
    type Listing,
    type TitleInfo,
  } from '../discovery';
  import { ratings } from '../ratings.svelte';
  import {
    fetchFeed,
    savedFeed,
    interval,
    matchTitle,
    write,
    lastMatch,
    remember,
    recalled,
    catalogEntry,
    type Snapshot,
    type CatalogEntry,
  } from '../discoveryCache';
  import {
    accepts,
    canContinue,
    countries,
    cursor,
    defaults,
    genres,
    tvGenres,
    nextBatch,
    regions,
    shelfData,
    type Filters,
  } from '../browse';
  import { collection, features, catalogRows } from '../editorial';
  import { collections, shelves, type ShelfName } from '../filmCatalog';
  import { combineListings, mergeInfo, mergeSnapshot, stableOrder } from '../discoveryMerge';
  import MediaRow from './MediaRow.svelte';
  import FilmPress from './FilmPress.svelte';
  import TitleFeature from './TitleFeature.svelte';

  let {
    activePage,
    onPlay,
    isBusy,
    inLibrary,
    onDownload,
    onView,
    find,
  }: {
    activePage: boolean;
    onPlay: (item: Media) => void;
    isBusy: (item: Media) => boolean;
    inLibrary: (item: Media) => boolean;
    onDownload: (item: Media) => void;
    onView: (item: Listing) => void;
    find: (title: string) => void;
  } = $props();
  let movies = $state.raw<Snapshot | null>(null),
    shows = $state.raw<Snapshot | null>(null);
  let edits = $state.raw<Record<string, Snapshot>>({});
  let sizes = $state.raw<Partial<Record<ShelfName, number>>>({});
  let savedTitles = $state.raw<CatalogEntry[]>([]);
  let publicScope = '';
  let info = $state.raw<Record<string, TitleInfo | null>>({});
  let loading = $state(true),
    failed = $state(false),
    disabled = $state(false),
    enabled = $state(false);
  let currentYear = $state(new Date().getFullYear());
  let filters = $state.raw<Filters>({ ...defaults });
  let scope = $state(''),
    attempt = 0,
    editing = 0,
    pressRefresh = $state(0);
  let feed = $state.raw<Listing[]>([]),
    limit = $state(20),
    busy = $state(false),
    exhausted = $state(false),
    trouble = $state(false);
  let anchor = $state<HTMLDivElement>(),
    near = $state(false),
    nearEnd = $state(false),
    expanded = $state(false),
    matching = $state(false),
    updatingShelves = $state(false);
  let walk = cursor(defaults),
    pageRun = 0,
    emptyPages = $state(0);
  const refreshing = $derived(loading || busy || matching || updatingShelves);
  const narrowed = $derived(!!(filters.year || filters.region || filters.genre || filters.score));
  const cinema = $derived(!narrowed && filters.tab !== 'TV Shows');
  const years = $derived(Array.from({ length: currentYear - 1887 }, (_, i) => currentYear - i));
  const orderMovies = stableOrder(),
    orderShows = stableOrder(),
    orderGrid = stableOrder();
  const orderFeatures = stableOrder();
  const context = $derived(JSON.stringify([scope, filters]));
  const latest = $derived.by(() => {
    const recent = (snapshot: Snapshot | null, tv: boolean) => {
      if ((tv && filters.tab === 'Movies') || (!tv && filters.tab === 'TV Shows')) return [];
      const current = groupListings(snapshot?.rows ?? [], tv, isAdult, 800);
      const present = new Set([...current, ...feed].map((item) => item.key));
      const older = archive.filter(
        (item) => !item.recommended && item.tv === tv && !present.has(item.key),
      );
      const items = [...current, ...older];
      return tv ? items : recentFirst(items, currentYear);
    };
    return [recent(movies, false), recent(shows, true)];
  });
  const live = $derived([
    ...orderMovies(latest[0] ?? [], context, 20),
    ...orderShows(latest[1] ?? [], context, 20),
  ]);
  const studios = $derived(
    !cinema || !enabled
      ? []
      : shelves.map((name) => {
          const count = sizes[name] ?? 6;
          const rows = Array.from(
            { length: Math.ceil(count / 6) },
            (_, i) => edits[name + ':' + String(i * 6)]?.rows ?? [],
          ).flat();
          return groupListings(rows, false, isAdult, count);
        }),
  );
  const selections = $derived(
    !cinema || !enabled
      ? []
      : shelves.map((name) =>
          (catalogRows.get(name) ?? []).slice(0, sizes[name] ?? 6).filter((item) => !isAdult(item)),
        ),
  );
  const archive = $derived(
    recentFirst(
      savedTitles.filter(
        (item) =>
          !isAdult(item) && (filters.tab === 'All' || item.tv === (filters.tab === 'TV Shows')),
      ),
      currentYear,
    ),
  );
  // A catalog match is a recommendation, not a new upload on the next launch.
  // Put cached cards on screen before the network confirms their sources.
  const savedPicks = $derived(archive.filter((item) => item.recommended));
  const visibleLimit = $derived(narrowed ? limit : Math.max(26, limit));
  const hasMoreLocal = $derived(
    savedPicks.length > visibleLimit || latest.some((items) => items.length > visibleLimit),
  );
  const sources = $derived([
    ...live,
    ...studios.flat(),
    ...feed.filter(
      (i) => !i.rows.some((r) => isAdult({ title: r.title, infoHash: r.infoHash, source: r.link })),
    ),
    ...latest.flatMap((items) => items.slice(0, visibleLimit).filter((i) => !liveKeys.has(i.key))),
    ...savedPicks.slice(0, visibleLimit),
  ]);
  const all = $derived(combineListings([...sources, ...selections.flat()]));
  const liveKeys = $derived(new Set(live.map((i) => i.key)));
  const filtered = $derived.by(() => {
    // eslint-disable-next-line svelte/prefer-svelte-reactivity
    const seen = new Set<string>();
    const result: Listing[] = [];
    for (const i of all) {
      const details = mergeInfo(i.details, info[i.key]);
      if (i.details && details && details.id !== i.details.id) continue;
      if (
        !accepts(filters, i.tv, details, i.year) ||
        marked(details?.title ?? '') ||
        seen.has(details?.id || i.key)
      )
        continue;
      seen.add(details?.id || i.key);
      result.push({ ...i, details });
    }
    return orderGrid(recentFirst(result, currentYear), context);
  });
  const main = $derived(
    filtered.filter((i) => liveKeys.has(i.key) || (i.rows.length && collection(i))),
  );
  const series = $derived(main.filter((i) => i.tv));
  const newer = $derived(
    main.filter((i) => liveKeys.has(i.key) && !i.tv && (i.year ?? 0) >= currentYear - 1),
  );
  const older = $derived(
    main.filter((i) => liveKeys.has(i.key) && !i.tv && (i.year ?? 0) < currentYear - 1),
  );
  const collectionRows = $derived.by(() => {
    const byKey = new Map(filtered.map((i) => [i.key, i]));
    return shelves.map((name, index) => {
      const entries = selections[index] ?? [];
      const items = entries.map((i) => byKey.get(i.key)).filter((i): i is Listing => !!i);
      const extra = filtered.filter(
        (i) =>
          !i.tv &&
          name === 'A24' &&
          i.details &&
          ratings.get(i.details.id)?.a24 &&
          !catalogRows.get(name)?.some((t) => t.key === i.key),
      );
      if (!enabled)
        return {
          name,
          items: filtered.filter(
            (i) => catalogRows.get(name)?.some((t) => t.key === i.key) || extra.includes(i),
          ),
          total: 0,
        };
      const complete = (sizes[name] ?? 6) >= collections[name].length;
      return {
        name,
        items: complete ? [...items, ...extra] : items,
        total: collections[name].length + extra.length,
      };
    });
  });
  const candidates = $derived(narrowed ? filtered.slice(0, 24) : main);
  // Commit a chart as a batch, not a cascade of resorted posters for each response.
  let chart = $state.raw<{ scope: string; keys: string[] }>({ scope: '', keys: [] });
  const ranking = $derived(topRated(candidates));
  const ranked = $derived(
    chart.scope !== context
      ? []
      : chart.keys
          .map((key) => candidates.find((i) => i.key === key))
          .filter((i): i is Listing => !!i && !!i.rows.length && !!i.details?.rating),
  );
  $effect(() => {
    const keys = ranking.map((i) => i.key);
    const view = context;
    const settled = !matching && !loading && !updatingShelves;
    if (settled) {
      chart = { scope: view, keys };
      return;
    }
    if (untrack(() => chart.scope === view && !!chart.keys.length) || !keys.length) return;
    const timer = setTimeout(() => {
      chart = { scope: view, keys };
    }, 350);
    return () => {
      clearTimeout(timer);
    };
  });
  const featured = $derived(
    orderFeatures(
      features(candidates, shelf.posters, (id) => ratings.get(id)?.tomatoes),
      context,
    ).slice(0, 6),
  );
  const extra = $derived(
    narrowed
      ? filtered
      : filtered.filter((i) => !liveKeys.has(i.key) && (!collection(i) || (enabled && !cinema))),
  );
  const missing = $derived([...new Set([...(movies?.missing ?? []), ...(shows?.missing ?? [])])]);
  const last = $derived(Math.max(movies?.at ?? 0, shows?.at ?? 0));
  const dateTime = new Intl.DateTimeFormat(undefined, { hour: 'numeric', minute: '2-digit' });
  const notice = $derived(
    disabled
      ? 'Enable a source in Settings'
      : loading
        ? 'Checking sources…'
        : failed
          ? last
            ? 'Showing saved listings'
            : 'Sources unavailable'
          : missing.length
            ? missing.join(', ') + ' unavailable'
            : (busy || matching) && narrowed
              ? 'Finding matches…'
              : last
                ? 'Updated ' + dateTime.format(last)
                : '',
  );
  const classics = $derived(picks.filter(visible));
  function inspect(item: Media) {
    if (!isListing(item)) return;
    if (item.rows.length) onView(item);
    else find(titleQuery(item));
  }
  function grow(name: ShelfName) {
    const size = sizes[name] ?? 6;
    if (enabled && size < collections[name].length)
      sizes = { ...sizes, [name]: Math.min(size + 6, collections[name].length) };
  }
  function record(items: Listing[], recommended = false) {
    if (!publicScope || !items.length) return;
    // Local index for this write only.
    // eslint-disable-next-line svelte/prefer-svelte-reactivity
    const index = new Map(savedTitles.map((i) => [i.key, i]));
    const added = items
      .filter((i) => !index.has(i.key) && !i.details?.restricted && !isAdult(i))
      .map((item) => catalogEntry(item, recommended));
    if (!added.length) return;
    for (const item of added) index.set(item.key, item);
    savedTitles = [...index.values()];
    void remember(publicScope, added);
  }
  function resetPages() {
    pageRun++;
    walk = cursor(filters);
    feed = [];
    limit = 20;
    emptyPages = 0;
    exhausted = busy = trouble = false;
  }
  function change(patch: Partial<Filters>) {
    const f = { ...filters, ...patch };
    if (f.tab === 'Movies' && tvGenres.includes(f.genre)) f.genre = '';
    filters = f;
    expanded = false;
    nearEnd = false;
    resetPages();
  }
  async function more() {
    if (!activePage || busy || disabled || exhausted || trouble) return;
    const run = pageRun;
    const valid = () => run === pageRun && activePage;
    if (!enabled || !canContinue(walk)) {
      if (loading || matching) return;
      limit += 18;
      exhausted = !hasMoreLocal;
      return;
    }
    busy = true;
    try {
      const items = await nextBatch(walk, isAdult, valid);
      if (!valid()) return;
      const before = feed.length;
      record(items, true);
      feed = combineListings([...feed, ...items]);
      limit += 6;
      emptyPages = feed.length === before && !hasMoreLocal ? emptyPages + 1 : 0;
      exhausted = !canContinue(walk) && !hasMoreLocal;
      // Slow down on sparse filters; keep advancing without asking for another click.
    } catch {
      if (valid()) {
        if (hasMoreLocal) limit += 18;
        else trouble = true;
      }
    } finally {
      if (valid()) busy = false;
    }
  }

  $effect(() => {
    if (!anchor || !activePage) return;
    const watch = new IntersectionObserver(
      (entries) => {
        near = entries.some((e) => e.isIntersecting);
      },
      { root: anchor.closest('.view'), rootMargin: '550px 0px' },
    );
    watch.observe(anchor);
    return () => {
      near = false;
      watch.disconnect();
    };
  });
  // Recheck after layout even when an empty batch leaves the sentinel in view.
  $effect(() => {
    if (!activePage || disabled || busy || exhausted || trouble || !anchor) return;
    if ((!enabled || !canContinue(walk)) && (loading || matching)) return;
    if (narrowed || expanded) {
      if (!near && !(narrowed && !feed.length && enabled && !emptyPages)) return;
    } else {
      // This shelf is above the other rows. Only its horizontal edge should
      // request the next page, never the bottom of the home screen.
      if (loading || (!nearEnd && extra.length >= 8 && (!enabled || limit > 20)) || emptyPages >= 3)
        return;
    }
    const delay = setTimeout(
      () => {
        void more();
      },
      emptyPages >= 4 ? 10000 : narrowed && !feed.length ? 220 : 120,
    );
    return () => {
      clearTimeout(delay);
    };
  });
  async function refresh(force = false) {
    const run = ++attempt;
    loading = true;
    failed = false;
    if (force) pressRefresh++;
    try {
      const {
        settings: { search: s },
      } = await getSettings();
      if (run !== attempt || !activePage) return;
      const next = JSON.stringify([s.sources, s.openLicenseOnly]);
      if (scope !== next) {
        scope = next;
        movies = shows = null;
        edits = {};
        sizes = {};
        info = {};
        savedTitles = [];
        publicScope = s.sources.jackett ? '' : scope;
        resetPages();
      }
      enabled = s.sources.emberglow && !s.openLicenseOnly;
      disabled = !(
        s.sources.internetArchive ||
        enabled ||
        (!s.openLicenseOnly && s.sources.jackett)
      );
      if (disabled) return;
      currentYear = new Date().getFullYear();
      if (publicScope && !savedTitles.length) {
        const [restored, films, tv] = await Promise.all([
          recalled(publicScope),
          savedFeed(publicScope + 'false'),
          savedFeed(publicScope + 'true'),
        ]);
        if (run !== attempt) return;
        movies ??= films;
        shows ??= tv;
        savedTitles = restored;
      }
      let head: Promise<void> | undefined;
      if (force || trouble || (last && Date.now() - last >= interval)) {
        trouble = false;
        emptyPages = 0;
        // Recheck the head without winding the pagination cursor back through old results.
        if (enabled && feed.length) {
          const page = pageRun;
          const current = () => run === attempt && page === pageRun && activePage;
          head = nextBatch(cursor(filters), isAdult, current, force)
            .then((items) => {
              if (!current()) return;
              record(items, true);
              feed = combineListings([...feed, ...items]);
            })
            .catch(() => undefined);
        } else if (exhausted && !busy) {
          walk = cursor(filters);
          exhausted = false;
        }
      }
      const load = async (tv: boolean) => {
        const key = s.sources.jackett ? null : scope + String(tv);
        const store = (snap: Snapshot) => {
          if (run !== attempt) return;
          if (tv) shows = snap;
          else movies = snap;
        };
        const previous = tv ? shows : movies;
        if (previous) {
          if (run !== attempt) return;
          store(previous);
          record(groupListings(previous.rows, tv, isAdult, 800));
        }
        if (run !== attempt || (!force && previous && Date.now() - previous.at < interval)) return;
        const fresh = await fetchFeed(tv);
        if (run !== attempt) return;
        const merged = mergeSnapshot(previous, fresh);
        store(merged);
        record(groupListings(merged.rows, tv, isAdult, 800));
        if (key) void write('feeds', key, merged);
      };
      const results = await Promise.allSettled([load(false), load(true), head]);
      if (run === attempt) failed = results.some((r) => r.status === 'rejected');
    } catch {
      if (run === attempt) failed = true;
    } finally {
      if (run === attempt) loading = false;
    }
  }
  $effect(() => {
    if (!activePage) return;
    untrack(() => {
      void refresh();
    });
    const resume = () => {
      if (!loading) void refresh();
    };
    const online = () => {
      if (!loading) void refresh(failed);
    };
    document.addEventListener('visibilitychange', resume);
    window.addEventListener('focus', resume);
    window.addEventListener('online', online);
    const timer = setInterval(() => {
      if (!loading && (failed || !last || Date.now() - last >= interval)) void refresh();
    }, 60000);
    return () => {
      document.removeEventListener('visibilitychange', resume);
      window.removeEventListener('focus', resume);
      window.removeEventListener('online', online);
      clearInterval(timer);
      attempt++;
      pageRun++;
      busy = loading = false;
    };
  });
  let lastEdit = 0;
  $effect(() => {
    if (!activePage || !enabled || !cinema || loading) return;
    const force = lastEdit !== pressRefresh;
    lastEdit = pressRefresh;
    const run = ++editing;
    const current = () => run === editing;
    const remaining = shelves.flatMap((name) =>
      Array.from({ length: Math.ceil((sizes[name] ?? 6) / 6) }, (_, i) => ({
        name,
        offset: i * 6,
      })),
    );
    const update = async () => {
      while (current() && remaining.length) {
        const job = remaining.shift();
        if (!job) return;
        const { name, offset } = job;
        const id = name + ':' + String(offset);
        const existing = untrack(() => edits[id]);
        const reload = force && offset === 0;
        if (!reload && existing && Date.now() - existing.at < 3600000) continue;
        try {
          await shelfData(
            name,
            offset,
            reload,
            (snap) => {
              edits = { ...edits, [id]: snap };
            },
            current,
          );
        } catch {
          /* An unavailable batch leaves known matches and searchable cards intact. */
        }
      }
    };
    updatingShelves = true;
    void Promise.all([update(), update()]).finally(() => {
      if (current()) updatingShelves = false;
    });
    return () => {
      updatingShelves = false;
      editing++;
    };
  });
  let infoScope = '';
  $effect(() => {
    if (!activePage) return;
    const posters = shelf.posters;
    const identity = [scope, posters, last].join(':');
    const known = untrack(() => {
      const previous = infoScope === identity ? info : {};
      infoScope = identity;
      return previous;
    });
    // Local work queue, not UI state.
    // eslint-disable-next-line svelte/prefer-svelte-reactivity
    const available = new Map(all.map((i) => [i.key, i]));
    const queue: Listing[] = [];
    const lanes = [
      feed,
      savedPicks.slice(0, visibleLimit),
      ...latest.map((items) => items.slice(0, visibleLimit)),
      ...selections,
      all,
    ];
    for (let n = 0; n < Math.max(...lanes.map((l) => l.length)); n++) {
      for (const lane of lanes) {
        const key = lane[n]?.key;
        if (!key) continue;
        const item = available.get(key);
        if (!item) continue;
        available.delete(key);
        if (!(key in known) || (!known[key] && item.details)) queue.push(item);
      }
    }
    if (!queue.length) {
      matching = false;
      return;
    }
    let running = true;
    const active = () => running;
    matching = true;
    const worker = async () => {
      while (running && queue.length) {
        const item = queue.shift();
        if (!item) return;
        const data = await matchTitle(item, posters);
        if (!active()) return;
        info = { ...info, [item.key]: mergeInfo(info[item.key], data) };
      }
    };
    const load = async () => {
      // Restore all known posters and scores in one paint before network work.
      const saved = await Promise.all(
        queue.map(async (item) => [item.key, (await lastMatch(item.key))?.info] as const),
      );
      if (!active()) return;
      const next = { ...info };
      for (const [key, value] of saved) if (value) next[key] = mergeInfo(next[key], value);
      info = next;
      await Promise.all(Array.from({ length: 4 }, worker));
      if (active()) matching = false;
    };
    void load();
    return () => {
      running = false;
    };
  });
</script>

<div class="bar">
  <div class="tabs">
    <div class="segments" role="group" aria-label="Browse titles">
      {#each ['All', 'Movies', 'TV Shows'] as name (name)}
        <button
          aria-pressed={filters.tab === name}
          onclick={() => {
            if (name !== filters.tab) change({ tab: name });
          }}>{name}</button
        >
      {/each}
    </div>
    <label class="genres">
      <select
        class="drift-menu"
        aria-label="Genre"
        value={filters.genre}
        onchange={(e) => {
          change({ genre: e.currentTarget.value });
        }}
      >
        <option value="">All genres</option>
        {#each [...genres, ...(filters.tab === 'Movies' ? [] : tvGenres)].sort() as value (value)}<option
            {value}>{value}</option
          >{/each}
      </select>
    </label>
    <select
      class="drift-menu year"
      aria-label="Release year"
      value={filters.year}
      onchange={(e) => {
        change({ year: Number(e.currentTarget.value) });
      }}
    >
      <option value={0}>Year</option>
      {#each years as y (y)}<option value={y}>{y}</option>{/each}
    </select>
    <select
      class="drift-menu region"
      aria-label="Country or region"
      value={filters.region}
      onchange={(e) => {
        change({ region: e.currentTarget.value });
      }}
    >
      <option value="">Region</option>
      <optgroup label="Regions"
        >{#each Object.keys(regions) as region (region)}<option value={region}>{region}</option
          >{/each}</optgroup
      >
      <optgroup label="Countries & territories"
        >{#each countries as country (country)}<option value={country}>{country}</option
          >{/each}</optgroup
      >
    </select>
    <select
      class="drift-menu score"
      aria-label="Minimum IMDb rating"
      value={filters.score}
      onchange={(e) => {
        change({ score: Number(e.currentTarget.value) });
      }}
    >
      <option value={0}>IMDb</option>
      {#each [6, 7, 7.5, 8, 8.5, 9] as score (score)}<option value={score}>IMDb {score}+</option
        >{/each}
    </select>
    {#if narrowed}<button
        class="clear"
        title="Clear filters"
        aria-label="Clear filters"
        onclick={() => {
          change({ ...defaults, tab: filters.tab });
        }}>×</button
      >{/if}
  </div>
  <div class="update">
    <span role="status">{notice}</span>
    {#if !disabled}<button
        class="glass"
        class:loading={refreshing}
        aria-busy={refreshing}
        aria-label="Refresh listings"
        title="Refresh listings"
        disabled={loading}
        onclick={() => {
          void refresh(true);
        }}><svg viewBox="0 0 24 24"><path d="M20 5v5h-5M20 10a8 8 0 1 0-.9 6" /></svg></button
      >{/if}
  </div>
</div>
{#key JSON.stringify(filters)}
  {#if featured.length}<TitleFeature items={featured} {onView} />{/if}
  {#if narrowed}
    <MediaRow
      heading={[
        filters.genre,
        filters.region,
        filters.year || '',
        filters.score ? 'IMDb ' + String(filters.score) + '+' : '',
      ]
        .filter(Boolean)
        .join(' · ')}
      items={extra}
      onPlay={inspect}
      posters
      grid
    />
  {:else}
    <MediaRow
      heading="Recommended"
      items={extra}
      onPlay={inspect}
      posters
      grid={expanded}
      toggleGrid={() => {
        expanded = !expanded;
        nearEnd = false;
      }}
      onEdge={(atEdge: boolean) => {
        nearEnd = atEdge;
      }}
    />
  {/if}
  {#if !narrowed && !expanded}
    <MediaRow heading="New Movies" items={newer} onPlay={inspect} posters />
    <MediaRow heading="Recently Added TV" items={series} onPlay={inspect} posters />
    <MediaRow heading="Top Rated" items={ranked} onPlay={inspect} posters ranked />
    {#if cinema}
      <FilmPress active={activePage} refresh={pressRefresh} {find} />
      {#each collectionRows as row (row.name)}
        <MediaRow
          heading={row.name}
          items={row.items}
          total={row.total}
          more={() => {
            grow(row.name);
          }}
          onPlay={inspect}
          posters
        />
      {/each}
    {/if}
    <MediaRow
      heading={newer.length ? 'More Movie Uploads' : 'Recently Added Movies'}
      items={older}
      onPlay={inspect}
      posters
    />
    {#if cinema}<MediaRow
        heading="Open Films & Classics"
        items={classics}
        {onPlay}
        {isBusy}
        {inLibrary}
        {onDownload}
        editorial
      />{/if}
  {/if}
{/key}

<div bind:this={anchor} class="anchor">
  {#if !disabled}
    {#if trouble}
      <span>Couldn’t load more titles.</span>
      <button
        onclick={() => {
          trouble = false;
          emptyPages = 0;
          void more();
        }}>Try again</button
      >
    {:else if !filtered.length && (loading || busy || matching || !exhausted)}
      <div class="placeholder" aria-label="Finding titles">
        <div></div>
        <div></div>
        <div></div>
        <div></div>
        <div></div>
      </div>
    {:else if busy}<span role="status">Finding more titles…</span>
    {:else if exhausted && !filtered.length}<span
        >{failed ? 'Couldn’t reach your sources.' : 'No matching releases found.'}</span
      >
    {/if}
  {/if}
</div>

<style>
  .bar,
  .tabs,
  .update,
  button,
  .genres {
    display: flex;
    align-items: center;
  }
  .bar {
    justify-content: space-between;
    gap: 10px;
    margin: 0 0 17px;
    flex-wrap: wrap;
  }
  .tabs {
    gap: 4px;
  }
  button,
  select {
    color: var(--text-muted);
    background: transparent;
    font: inherit;
    border: 0;
    cursor: pointer;
    font-size: 14px;
    font-weight: 550;
  }
  .tabs button {
    padding: 8px 15px;
    border-radius: 99px;
    letter-spacing: -0.015em;
  }
  .tabs button[aria-pressed='true'] {
    background: #f2f2f4;
    color: #121217;
  }
  button:not([aria-pressed='true']):hover:enabled,
  select:hover,
  .anchor button {
    color: var(--text);
  }
  .genres {
    position: relative;
    margin-left: 8px;
  }
  svg {
    width: 17px;
    stroke: currentColor;
    stroke-linecap: round;
    stroke-linejoin: round;
    stroke-width: 1.9;
    fill: none;
  }
  .update,
  .anchor {
    color: var(--text-muted);
    font-size: 13px;
    gap: 5px;
  }
  .update button {
    padding: 7px;
    justify-content: center;
    border-radius: 50%;
    background: var(--surface-control);
  }
  button:disabled {
    cursor: default;
  }
  .anchor {
    min-height: 38px;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 12px;
  }
  .tabs {
    flex-wrap: wrap;
    gap: 7px;
  }
  .tabs .drift-menu {
    max-width: 150px;
  }
  .tabs .year {
    width: 96px;
  }
  .tabs .score {
    width: 126px;
  }
  .tabs .region {
    width: 150px;
  }
  .tabs .clear {
    font-size: 22px;
    line-height: 1;
    padding: 4px 9px;
  }
  @media (max-width: 1150px) {
    .tabs .region {
      width: 116px;
    }
    .tabs .drift-menu {
      max-width: 125px;
    }
    .tabs button {
      padding-inline: 11px;
    }
    .bar {
      gap: 6px;
    }
    .tabs {
      gap: 4px;
    }
    .update span {
      display: none;
    }
  }
  .placeholder {
    width: 100%;
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    gap: 16px;
    margin: 0 0 25px;
  }
  .placeholder div {
    border-radius: 14px;
    aspect-ratio: 2/2.8;
    background: var(--surface-control);
  }
  @media (prefers-reduced-motion: no-preference) {
    .loading svg {
      transform-origin: center;
      transform-box: view-box;
      animation: turn 0.9s linear infinite;
    }
    .placeholder {
      width: 100%;
      animation: glow 1.3s ease-in-out infinite alternate;
    }
    button {
      transition:
        background 170ms,
        color 170ms;
    }
  }
  .loading svg {
    color: var(--text);
  }
  @media (prefers-reduced-motion: reduce) {
    .loading svg {
      stroke-dasharray: 4 3;
    }
  }
  @keyframes glow {
    to {
      opacity: 0.52;
    }
  }
  @keyframes turn {
    to {
      transform: rotate(360deg);
    }
  }
</style>
