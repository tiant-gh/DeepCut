<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
<script lang="ts">
  import { windows } from '../platform';
  import { SvelteMap } from 'svelte/reactivity';
  import { tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { byId, withPause, progressOf, formatEta, describeDownload } from '../downloads';
  import { errorMessage, type DownloadsSnapshot, type LibraryItem } from '../ipc';
  import { resumePosition, watchedFraction } from '../library';
  import type { Queue, QueueItem } from '../queue';
  import { formatTime } from '../seekbar';
  import { formatBytes, formatRate } from '../format';
  import { shelf, isAdult, fetchPoster, saveArt, imageCopy } from '../shelf.svelte';
  import { describeMedia, catalogQuery, picks, art, type Media } from '../collection';
  import EpisodePicker from './EpisodePicker.svelte';
  import { identify, newestEpisode, titleKey, type TitleInfo } from '../discovery';
  import { lastMatch, matchTitle } from '../discoveryCache';
  import TitleLinks from './TitleLinks.svelte';
  import Scores from './Scores.svelte';
  import Cover from './Cover.svelte';
  import DownloadRing from './DownloadRing.svelte';
  import MediaRow from './MediaRow.svelte';
  interface Props {
    activePage: boolean;
    queue: Queue;
    downloads: DownloadsSnapshot | null;
    items: readonly LibraryItem[];
    onPlayDownload: (item: QueueItem) => void;
    onDiscover: () => void;
    onAdd: () => void;
    isTorrentBusy: (source: string, hash: string | null) => boolean;
    onLabel: (item: Media, value: boolean) => void;
    onRemove: (item: QueueItem) => Promise<void>;
    onPause: (item: QueueItem) => void;
    onFiles: (item: QueueItem) => void;
  }
  let {
    activePage,
    queue,
    downloads,
    items,
    onPlayDownload,
    onDiscover,
    onAdd,
    isTorrentBusy,
    onLabel,
    onRemove,
    onPause,
    onFiles,
  }: Props = $props();
  let section = $state('All');
  let filter = $state('');
  const stats = $derived(byId(downloads));
  const entries = $derived.by(() => {
    const result = queue.items.map((q) => {
      const history = items.find(
        (i) =>
          (q.infoHash ? q.infoHash === i.infoHash : q.source === i.source) &&
          (q.fileIndex === null || q.fileIndex === i.fileIndex),
      );
      return { ...history, ...q, fileIndex: q.fileIndex ?? history?.fileIndex ?? null, history };
    });
    return result.sort((a, b) => (b.addedAt ?? 0) - (a.addedAt ?? 0));
  });
  const byItem = $derived(new Map(entries.map((i) => [i.id, i])));
  const watching = $derived(
    entries
      .filter((e) => e.history && resumePosition(e.history) !== null)
      .sort((a, b) => (b.history?.updatedAtSecs ?? 0) - (a.history?.updatedAtSecs ?? 0)),
  );
  const hero = $derived(watching[0] ?? entries[0]);
  const current = $derived(filter.trim().toLocaleLowerCase());
  const filtered = $derived(
    entries.filter(
      (i) =>
        (section === 'All' || section === describeMedia(i).kind) &&
        (!current ||
          [i.title, describeMedia(i).title, i.torrentName]
            .join(' ')
            .toLocaleLowerCase()
            .includes(current)),
    ),
  );
  const series = $derived.by(() => {
    const grouped = new SvelteMap<string, { item: (typeof entries)[number]; code: string }[]>();
    for (const item of entries) {
      if (isAdult(item)) continue;
      const id = identify(item.title, true, false);
      if (!id?.episode) continue;
      const rows = grouped.get(id.key) ?? [];
      rows.push({ item, code: id.episode });
      grouped.set(id.key, rows);
    }
    const byId = new SvelteMap<string, NonNullable<ReturnType<typeof grouped.get>>>();
    for (const rows of grouped.values())
      if (rows.length > 1) for (const { item } of rows) byId.set(item.id, rows);
    return byId;
  });
  // Group episodes once, retaining the same poster and sort position through completion.
  const library = $derived.by(() => {
    const grouped = new SvelteMap<string, (typeof entries)[number]>();
    for (const item of filtered) {
      const key = series.get(item.id)?.[0]?.item.id ?? item.id;
      if (!grouped.has(key)) grouped.set(key, item);
    }
    return [...grouped.values()];
  });
  function latestOffline(item: Media) {
    const rows = series.get((item as QueueItem).id);
    if (rows) return newestEpisode(rows.filter((r) => ready(r.item)).map((r) => r.code));
    if (!('id' in item) || isAdult(item) || !ready(item)) return;
    return newestEpisode([identify(item.title, true, false)?.episode ?? '']);
  }
  function groupLabel(item: Media) {
    const rows = series.get((item as QueueItem).id);
    if (!rows) return undefined;
    const count = new Set(rows.map((r) => r.code)).size;
    const saved = rows.filter((r) => ready(r.item)).length;
    if (saved < rows.length) return String(saved) + ' of ' + String(rows.length) + ' offline';
    return String(count) + (count === 1 ? ' release' : ' releases');
  }
  const sections = $derived(['All', ...new Set(entries.map((i) => describeMedia(i).kind))]);
  let detailId = $state('');
  const detail = $derived(byItem.get(detailId));
  const related = $derived(series.get(detailId) ?? []);
  const selectedCode = $derived(related.find((r) => r.item.id === detailId)?.code);
  const versions = $derived(related.filter((r) => r.code === selectedCode));
  // All three surfaces share a match. Progress ticks must not clear or refetch it.
  const matches = new SvelteMap<string, TitleInfo>();
  const visible = new SvelteMap<HTMLElement, Media>();
  const requested = new SvelteMap<string, number>();
  function lookup(item: Media | undefined) {
    if (!item || !shelf.posters || isAdult(item)) return null;
    const query = catalogQuery(item);
    if (!query) return null;
    const { title, year, tv } = query;
    return { title, year, tv, key: titleKey(title, year, tv) };
  }
  function metadata(item: Media | undefined) {
    const query = lookup(item);
    return query ? matches.get(query.key) : undefined;
  }
  async function loadInfo(item: Media | undefined) {
    const query = lookup(item);
    if (!query || (requested.get(query.key) ?? 0) > Date.now()) return;
    const { key } = query;
    requested.set(key, Date.now() + 30 * 60000);
    const cached = await lastMatch(key);
    if (cached?.info && !cached.info.restricted) matches.set(key, cached.info);
    if (!activePage || lookup(item)?.key !== key) {
      requested.delete(key);
      return;
    }
    const match = await matchTitle(query, false);
    if (match?.restricted) matches.delete(key);
    else if (match) matches.set(key, match);
  }
  function nearScreen(node: HTMLElement, item: Media) {
    const observer = new IntersectionObserver(
      ([entry]) => {
        if (entry?.isIntersecting) visible.set(node, item);
        else visible.delete(node);
      },
      { rootMargin: '180px' },
    );
    observer.observe(node);
    return {
      update(next: Media) {
        item = next;
        if (visible.has(node)) visible.set(node, item);
      },
      destroy() {
        observer.disconnect();
        visible.delete(node);
      },
    };
  }
  const info = $derived(metadata(detail) ?? null);
  const heroInfo = $derived(metadata(hero));
  $effect(() => {
    if (!activePage) return;
    void loadInfo(hero);
    void loadInfo(detail);
    for (const item of visible.values()) void loadInfo(item);
  });
  let dialog = $state<HTMLDialogElement>();
  let moreOpen = $state(false);
  let compactHeader = $state(false);
  let moreButton = $state<HTMLButtonElement>();
  let morePanel = $state<HTMLDivElement>();
  let upload = $state<HTMLInputElement>();
  function dismissMore() {
    moreOpen = false;
    moreButton?.focus({ preventScroll: true });
  }
  function outsideMore(event: Event) {
    if (
      moreOpen &&
      event.target instanceof Node &&
      !moreButton?.contains(event.target) &&
      !morePanel?.contains(event.target)
    )
      moreOpen = false;
  }
  async function navigateMore(event: KeyboardEvent) {
    if (!dialog?.open || (!moreOpen && event.target !== moreButton)) return;
    if (event.key === 'Escape' && moreOpen) {
      event.preventDefault();
      dismissMore();
      return;
    }
    if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return;
    event.preventDefault();
    moreOpen = true;
    await tick();
    if (!morePanel) return;
    const options = Array.from(morePanel.querySelectorAll<HTMLButtonElement>('button:enabled'));
    if (!options.length) return;
    const index = options.findIndex((button) => button === document.activeElement);
    const next = event.key === 'ArrowDown' ? index + 1 : (index < 0 ? 0 : index) - 1;
    options.at((next + options.length) % options.length)?.focus();
  }
  let changing = $state(false);
  let confirm = $state(false);
  let message = $state('');
  $effect(() => {
    if (!activePage) dialog?.close();
    else if (shelf.posters) for (const item of entries) void fetchPoster(item);
  });
  $effect(() => {
    if (!sections.includes(section)) section = 'All';
  });
  function download(item: Media) {
    const q = item as QueueItem;
    return withPause(q.paused, stats.get(q.id));
  }
  function ready(item: Media) {
    const d = stats.get((item as QueueItem).id);
    return d?.state === 'complete' || !!(d?.length && d.downloaded >= d.length);
  }
  function transferLabel(item: QueueItem, d: ReturnType<typeof download>) {
    if (item.paused || d?.state === 'paused') return 'Paused';
    if (d?.state === 'downloading' || d?.state === 'watching') return 'Downloading';
    if (d?.state === 'connecting') return 'Finding peers';
    if (d?.state === 'starting') return 'Getting details…';
    if (d?.state === 'failed') return 'Retrying…';
    return 'Waiting to download';
  }
  function status(item: Media, includePercent = false) {
    const d = download(item);
    const label = transferLabel(item as QueueItem, d);
    const progress = d ? progressOf(d) : null;
    const time =
      !(item as QueueItem).paused && (d?.state === 'downloading' || d?.state === 'watching')
        ? formatEta(d.etaSecs)
        : null;
    return [
      label,
      includePercent && progress !== null ? String(Math.floor(100 * progress)) + '%' : null,
      time
        ? includePercent
          ? time + ' left'
          : time.replace(/ min/g, 'm').replace(/ ([hs])/g, '$1')
        : null,
    ]
      .filter(Boolean)
      .join(' · ');
  }
  function transfer(item: Media) {
    const rows = series.get((item as QueueItem).id);
    if (rows) {
      const pending = rows.filter((row) => !ready(row.item));
      if (!pending.length) return null;
      // Report the whole selection, never just the first episode's download.
      let bytes = 0;
      let saved = 0;
      let known = true;
      for (const row of rows) {
        const d = download(row.item);
        const length = d?.length ?? row.item.sizeBytes;
        if (!length || length < 0) {
          known = false;
          break;
        }
        bytes += length;
        saved += ready(row.item) ? length : Math.min(length, d?.downloaded ?? 0);
      }
      const paused = pending.every((row) => row.item.paused);
      return {
        label: paused ? 'Downloads paused' : 'Series download',
        progress: known && bytes ? saved / bytes : null,
        paused,
      };
    }
    if (ready(item)) return null;
    const d = download(item);
    return {
      label: status(item),
      progress: d ? progressOf(d) : null,
      paused: (item as QueueItem).paused || d?.state === 'paused',
    };
  }
  function busy(item: Media) {
    return isTorrentBusy(item.source, item.infoHash);
  }
  function play(item: Media) {
    dialog?.close();
    onPlayDownload(item as QueueItem);
  }
  function action(item: Media) {
    const entry = byItem.get((item as QueueItem).id)?.history;
    return busy(item)
      ? 'Opening…'
      : entry && resumePosition(entry) !== null
        ? 'Resume'
        : entry?.completed
          ? 'Play Again'
          : 'Play';
  }
  function show(item: Media) {
    const id = (item as QueueItem).id;
    moreOpen = false;
    detailId = id;
    confirm = false;
    message = '';
    if (!dialog?.open)
      void tick().then(() => {
        if (activePage) dialog?.showModal();
      });
  }
  async function remove(item: QueueItem) {
    changing = true;
    try {
      await onRemove(item);
      dialog?.close();
    } catch (reason) {
      message = errorMessage(reason);
    } finally {
      changing = false;
    }
  }
  async function reveal(item: QueueItem) {
    try {
      await invoke('reveal_download', { hash: item.infoHash, file: item.fileIndex });
    } catch (e) {
      message = errorMessage(e);
    }
  }
  async function find(item: QueueItem) {
    changing = true;
    message = 'Looking for a poster…';
    const ok = await fetchPoster(item, true);
    if (item.id === detailId)
      message = ok
        ? 'Cover saved.'
        : 'No matching poster found. You can choose an image from this device.';
    changing = false;
  }
  async function artwork(file: File | undefined, item: Media) {
    if (!file) return;
    try {
      if (!(await saveArt(item, await imageCopy(file, 1400), true))) throw Error();
      message = 'Artwork updated.';
    } catch {
      message = 'Choose a smaller JPEG, PNG or WebP image.';
    }
  }
</script>

<svelte:window onkeydown={(e: KeyboardEvent) => void navigateMore(e)} />

<section class="library" aria-label="Library">
  {#if !hero}
    <div class="welcome">
      <div class="wall" aria-hidden="true">
        {#each [2, 1, 6, 0, 4, 3, 5, 2, 1] as n, i (i)}
          {@const film = picks[n]}
          {#if film}<img src={art(film, true)} alt="" />{/if}
        {/each}
      </div>
      <div class="veil"></div>
      <div class="intro">
        <h1 tabindex="-1">Your Library</h1>
        <p>
          Find a movie or show and press Play. Watch as it downloads, then keep it on this device.
        </p>
        <div class="actions">
          <button class="play action prominent" onclick={onDiscover}
            ><svg class="lens" viewBox="0 0 24 24"
              ><circle cx="10.5" cy="10.5" r="7" /><path d="m16 16 5 5" /></svg
            >Search</button
          >
          <button class="secondary" onclick={onAdd}>Add Torrent</button>
        </div>
      </div>
    </div>
  {:else}
    {#if !current && section === 'All'}
      {@const meta = describeMedia(hero)}
      {@const progress = hero.history}
      {@const plot = heroInfo?.description || (!isAdult(hero) && meta.pick?.description)}
      <div class="feature">
        <Cover item={hero} large />
        <div class="overlay"></div>
        <div class="copy">
          <div class="kicker">
            {watching.length ? 'Continue Watching' : ready(hero) ? 'Recently Added' : 'Downloading'}
          </div>
          <h2>{meta.title}</h2>
          <p>
            {[
              heroInfo?.year && !meta.year && !meta.pick ? heroInfo.year : null,
              meta.sub,
              !meta.pick ? heroInfo?.genres.slice(0, 2).join(' / ') : null,
              heroInfo?.runtime ||
                (progress?.durationSecs ? formatTime(progress.durationSecs) : meta.pick?.runtime),
              !ready(hero) ? status(hero, true) : null,
            ]
              .filter(Boolean)
              .join(' · ')}
          </p>
          <Scores info={heroInfo} />
          {#if plot}<p class="synopsis">{plot}</p>{/if}
          {#if progress && resumePosition(progress) !== null && watchedFraction(progress) > 0}
            <div
              class="meter"
              role="img"
              aria-label={String(Math.floor(watchedFraction(progress) * 100)) + '% watched'}
            >
              <span style:width={String(watchedFraction(progress) * 100) + '%'}></span>
            </div>
          {/if}
          <div class="actions">
            <button
              class="play action prominent"
              disabled={busy(hero)}
              onclick={() => {
                play(hero);
              }}
              ><svg viewBox="0 0 24 24"
                ><path d="M5 4Q5 2 7 3L21 11Q22 12 21 13L7 21Q5 22 5 20Z" /></svg
              >{action(hero)}</button
            >
            <button
              class="details glass"
              aria-label={'More Info about ' + meta.title}
              onclick={() => {
                show(hero);
              }}
              ><svg viewBox="0 0 24 24" aria-hidden="true"
                ><circle cx="12" cy="12" r="9" /><path d="M12 11v5m0-9v.35" /></svg
              >More Info</button
            >
          </div>
        </div>
      </div>
    {/if}
    <header>
      <h1 tabindex="-1">Library</h1>
      {#if sections.length > 2}
        <div role="group" aria-label="Library filters" class="filters segments">
          {#each sections as tab (tab)}<button
              aria-pressed={section === tab}
              class:chosen={section === tab}
              onclick={() => {
                section = tab;
              }}>{tab}</button
            >{/each}
        </div>{/if}
      {#if entries.length > 5 || filter}
        <label class="search glass"
          ><svg viewBox="0 0 24 24"><circle cx="10.5" cy="10.5" r="7" /><path d="m16 16 5 5" /></svg
          >
          <input
            type="search"
            aria-label="Filter library"
            placeholder="Filter library"
            bind:value={filter}
          /></label
        >
      {/if}
    </header>
    {#if !filtered.length}<p class="nothing">No matching downloads.</p>{/if}
    <MediaRow
      heading="Library titles"
      hideHeading
      items={library}
      onPlay={(item: Media) => {
        if (series.has((item as QueueItem).id)) show(item);
        else play(item);
      }}
      isBusy={busy}
      onDetails={show}
      {groupLabel}
      {latestOffline}
      {transfer}
      grid
      posters
    >
      {#snippet summary(item: Media)}
        {@const data = metadata(item)}
        {@const synopsis =
          data?.description || (!isAdult(item) && describeMedia(item).pick?.description)}
        <div class="summary" use:nearScreen={item}>
          <Scores info={data} compact />
          {#if synopsis}
            <button
              class="preview"
              onclick={() => {
                show(item);
              }}
              aria-label={'Read more about ' + describeMedia(item).title}>{synopsis}</button
            >
          {/if}
        </div>
      {/snippet}
    </MediaRow>
  {/if}
</section>
<dialog
  bind:this={dialog}
  onscroll={(event) => {
    compactHeader = event.currentTarget.scrollTop > 108;
  }}
  onpointerdown={outsideMore}
  onfocusin={outsideMore}
  onclose={() => {
    moreOpen = false;
    compactHeader = false;
    detailId = '';
  }}
  aria-label="Media details"
>
  {#if detail}
    {@const item = detail}
    {@const meta = describeMedia(item)}
    {@const d = download(item)}
    {@const local = item.source.startsWith('drift-local:')}
    {@const autoStop = ready(item) && !downloads?.keepSharingAfterDownload}
    {@const fraction = d ? progressOf(d) : null}
    {@const percent = fraction === null ? undefined : Math.floor(fraction * 100)}
    {@const eta = d && formatEta(d.etaSecs)}
    {@const moving = d?.state === 'downloading' || d?.state === 'watching'}
    <div class="dialog-tools" class:compactHeader>
      <button class="tool" aria-label="Close details" title="Close" onclick={() => dialog?.close()}>
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="m5.5 5.5 13 13m0-13-13 13" /></svg>
      </button>
      {#if !confirm}
        <button
          class="tool"
          bind:this={moreButton}
          aria-label="More options"
          title="More options"
          aria-expanded={moreOpen}
          aria-controls="library-options"
          onclick={() => {
            moreOpen = !moreOpen;
          }}
        >
          <svg class="dots" viewBox="0 0 24 24" aria-hidden="true">
            <circle cx="5" cy="12" r="2" /><circle cx="12" cy="12" r="2" /><circle
              cx="19"
              cy="12"
              r="2"
            />
          </svg>
        </button>
        <div
          hidden={!moreOpen}
          bind:this={morePanel}
          class="more-panel"
          id="library-options"
          role="group"
          aria-label="Artwork and labels"
        >
          <button
            disabled={changing}
            onclick={() => {
              dismissMore();
              upload?.click();
            }}
          >
            <svg viewBox="0 0 24 24" aria-hidden="true"
              ><rect x="3" y="4" width="18" height="16" rx="3" /><circle
                cx="8.5"
                cy="9"
                r="1.6"
              /><path d="m4 18 5-5 3 3 5-6 4 4" /></svg
            >
            Choose Cover…
          </button>
          {#if !isAdult(item)}
            <button
              disabled={changing}
              onclick={() => {
                dismissMore();
                void find(item);
              }}
            >
              <svg viewBox="0 0 24 24" aria-hidden="true"
                ><circle cx="10" cy="10" r="6.8" /><path d="m15 15 5.5 5.5" /></svg
              >
              Find Cover Online
            </button>
          {/if}
          <div class="divider"></div>
          <button
            disabled={changing}
            onclick={() => {
              moreOpen = false;
              onLabel(item, !isAdult(item));
              dialog?.close();
            }}
          >
            <svg viewBox="0 0 24 24" aria-hidden="true"
              ><rect x="4.5" y="10" width="15" height="11" rx="2.5" /><path
                d={isAdult(item) ? 'M7.5 10V7a4.5 4.5 0 0 1 9 0' : 'M7.5 10V7a4.5 4.5 0 0 1 9 0v3'}
              /></svg
            >
            {isAdult(item) ? 'Remove adult label' : 'Mark as adult'}
          </button>
        </div>
      {/if}
    </div>
    <input
      hidden
      type="file"
      accept="image/jpeg,image/png,image/webp"
      bind:this={upload}
      onchange={(e) => {
        void artwork(e.currentTarget.files?.[0], item);
        e.currentTarget.value = '';
      }}
    />
    <div class="artwork"><Cover {item} large /></div>
    <div class="body">
      <h2>{meta.title}</h2>
      {#if message}<p role="status">{message}</p>{/if}
      {#if selectedCode && !confirm}
        <div class="series-picker">
          <EpisodePicker
            title="In Library"
            latest={latestOffline(item)}
            local
            codes={related.map((r) => r.code)}
            selected={selectedCode}
            {info}
            disabled={changing}
            choose={(code) => {
              const next = related.find((r) => r.code === code);
              if (next) show(next.item);
            }}
          />
          {#if versions.length > 1}
            <select
              class="drift-menu"
              aria-label="Version"
              value={detailId}
              onchange={(e) => {
                const next = byItem.get(e.currentTarget.value);
                if (next) show(next);
              }}
            >
              {#each versions as version (version.item.id)}<option value={version.item.id}
                  >{version.item.title}</option
                >{/each}
            </select>
          {/if}
        </div>
      {/if}
      <p>
        {[
          meta.sub,
          d?.length || item.sizeBytes ? formatBytes(d?.length ?? item.sizeBytes ?? 0) : null,
          isAdult(item) ? '18+' : null,
        ]
          .filter(Boolean)
          .join(' · ')}
      </p>
      {#if info && !isAdult(item)}
        <Scores {info} />
      {/if}
      {#if ready(item)}
        <div class="saved">
          <DownloadRing complete progress={1} />
          Available offline
        </div>
      {:else}
        <div class="download" title={d ? (describeDownload(d) ?? undefined) : undefined}>
          <div class="summary-line">
            <span
              class="detail-ring"
              role="progressbar"
              aria-label="Download progress"
              aria-valuenow={percent}
            >
              <DownloadRing progress={fraction} paused={item.paused || d?.state === 'paused'} />
            </span>
            <strong>{transferLabel(item, d)}</strong>
            {#if moving && !item.paused && d}
              <span
                >{[formatRate(d.downloadBps), eta ? eta + ' left' : null]
                  .filter(Boolean)
                  .join(' · ')}</span
              >
            {/if}
            {#if percent !== undefined}<strong class="percent">{percent}%</strong>{/if}
          </div>
        </div>
      {/if}
      {#if confirm}
        <p>
          {#if item.source.startsWith('drift-local:')}Delete this imported file from this device?
            You can’t undo this.{:else}Delete this torrent and all its files from this device? This
            includes any other episodes in the same torrent. You can’t undo this.{/if}
        </p>
        <div class="actions">
          <button class="danger" disabled={changing || busy(item)} onclick={() => void remove(item)}
            >{changing ? 'Deleting…' : 'Delete Download'}</button
          >
          <button
            disabled={changing}
            onclick={() => {
              confirm = false;
            }}>Cancel</button
          >
        </div>
      {:else}
        <div class="actions">
          <button
            class="play action prominent"
            disabled={busy(item) || changing}
            onclick={() => {
              play(item);
            }}
            ><svg viewBox="0 0 24 24"
              ><path d="M5 4Q5 2 7 3L21 11Q22 12 21 13L7 21Q5 22 5 20Z" /></svg
            >{action(item)}</button
          >
          {#if !local && !autoStop}
            <button
              onclick={() => {
                onPause(item);
              }}>{item.paused ? 'Resume' : 'Pause'} {ready(item) ? 'Sharing' : 'Download'}</button
            >{/if}
        </div>
        {#if info && !isAdult(item)}
          <p class="catalog">
            {[info.genres.join(', '), info.runtime].filter(Boolean).join('  ·  ')}
          </p>
          {#if info.description || meta.pick?.description}<p>
              {info.description || meta.pick?.description}
            </p>{/if}
          {#if info.cast}<p class="cast">{info.cast}</p>{/if}
        {:else if meta.pick}<p>{meta.pick.description}</p>{/if}
        {#if !isAdult(item) && catalogQuery(item)}
          <TitleLinks {info} title={catalogQuery(item)?.title ?? meta.title} />
        {/if}
        <div class="files">
          {#if item.title !== meta.title}<p class="file" title={item.title}>{item.title}</p>{/if}
          <div class="options">
            {#if ready(item)}<button onclick={() => void reveal(item)}
                >{windows ? 'Show in File Explorer' : 'Show in Finder'}</button
              >{/if}
            <button
              onclick={() => {
                dialog?.close();
                onFiles(item);
              }}>View Files</button
            >
            <button
              class="danger"
              disabled={changing}
              onclick={() => {
                message = '';
                confirm = true;
              }}>Delete…</button
            >
          </div>
        </div>
      {/if}
    </div>
  {/if}
</dialog>

<style>
  .library {
    max-width: 2160px;
    margin: auto;
    padding: 8px var(--edge) 50px;
    box-sizing: border-box;
    overflow-x: clip;
  }
  header,
  .search,
  .filters,
  .actions,
  .options,
  button,
  .feature {
    display: flex;
    align-items: center;
  }
  header {
    justify-content: space-between;
    margin-bottom: 19px;
  }
  h1,
  h2,
  p {
    margin: 0;
  }
  h1 {
    font-size: clamp(29px, 2.55vw, 46px);
    line-height: 1.12;
    letter-spacing: -0.047em;
    font-weight: 695;
    outline: 0;
  }
  .search {
    border-radius: 12px;
    background: #1e1e23;
    padding: 10px 15px;
    gap: 9px;
    color: var(--text-muted);
  }
  .search:focus-within {
    box-shadow: 0 0 0 1px #ffffff55;
  }
  input {
    min-width: 220px;
    background: none;
    outline: 0;
    border: 0;
    color: var(--text);
    font: inherit;
    font-size: 14px;
    padding: 0;
  }
  input::placeholder {
    color: var(--text-muted);
  }
  svg {
    width: 17px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
  }
  .filters {
    gap: 5px;
    margin-bottom: 22px;
    flex-wrap: wrap;
  }
  button {
    font: inherit;
    color: inherit;
    background: var(--surface-control);
    cursor: pointer;
    border-radius: 30px;
    border: 0;
    padding: 10px 15px;
    font-size: 14px;
    letter-spacing: -0.015em;
    font-weight: 540;
    justify-content: center;
    transition:
      background 0.18s,
      transform 0.18s;
  }
  button:hover:enabled {
    background: var(--hover);
  }
  button:disabled {
    opacity: 0.55;
    cursor: wait;
  }
  .filters button {
    padding: 8px 15px;
    background: transparent;
    color: var(--text-muted);
  }
  .filters button.chosen,
  .filters button.chosen:hover {
    background: #f2f2f4;
    color: #111115;
  }
  .feature {
    position: relative;
    overflow: hidden;
    --art-left: 56%;
    min-height: clamp(260px, 39vh, 600px);
    margin-bottom: 32px;
    border-radius: 22px;
    background: var(--surface);
  }
  .overlay {
    position: absolute;
    inset: 0;
    background: linear-gradient(90deg, #08080be3, #08080ba3 36%, #08080b70 49%, transparent 69%);
    box-shadow: inset 0 0 0 1px var(--surface-control);
    border-radius: inherit;
  }
  .copy {
    position: relative;
    box-sizing: border-box;
    padding: clamp(30px, 3.6vw, 72px) 0 clamp(30px, 3.6vw, 72px) clamp(34px, 4.2vw, 80px);
    width: 53%;
    --text: #fff;
    color: #fff;
  }
  .kicker {
    text-transform: uppercase;
    font-size: 11px;
    letter-spacing: 0.13em;
    font-weight: 620;
    color: #ffffffb8;
  }
  .copy h2 {
    font-size: clamp(38px, 4.1vw, 82px);
    line-height: 1.32;
    letter-spacing: -0.035em;
    margin: 11px 0 10px;
    font-weight: 650;
    text-wrap: balance;
    overflow-wrap: anywhere;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
  }
  .copy p {
    font-size: 15px;
    color: #f5f5f7cf;
    font-weight: 480;
    line-height: 1.45;
  }
  .copy .synopsis,
  .preview {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    overflow: hidden;
    overflow-wrap: anywhere;
  }
  .copy .synopsis {
    margin-top: 12px;
    max-width: 60ch;
    color: #ffffffe0;
    font-weight: 420;
    font-size: clamp(14px, 1.2vw, 18px);
    line-height: 1.48;
  }
  .summary {
    padding: 0 2px;
    min-height: 1px;
  }
  .summary button.preview {
    margin-top: 6px;
    color: var(--text-muted);
    background: transparent;
    border: none;
    border-radius: 0;
    padding: 0;
    text-align: left;
    font-size: 13px;
    font-weight: 410;
    line-height: 1.43;
    height: auto;
    white-space: normal;
  }
  .summary button.preview:hover {
    color: var(--text);
  }
  .meter {
    width: min(232px, 80%);
    height: 4px;
    background: #ffffff42;
    border-radius: 10px;
    overflow: hidden;
    margin-top: 19px;
  }
  .meter span {
    display: block;
    height: 100%;
    background: #fff;
  }
  .actions {
    margin-top: 23px;
    gap: 11px;
  }
  button.play {
    background: #fff;
    color: #141419;
    gap: 8px;
    min-width: 116px;
    font-size: 15px;
    letter-spacing: -0.01em;
    font-weight: 640;
    padding: 0 22px;
    height: 42px;
  }
  .play svg {
    fill: currentColor;
    stroke: none;
    width: 19px;
  }
  button.play:hover:enabled {
    transform: scale(1.03);
    background: #fffffff0;
  }
  .details {
    height: 42px;
    padding: 0 18px;
    gap: 7px;
    color: #fff;
    background: #ffffff24;
    backdrop-filter: blur(18px);
    letter-spacing: -0.01em;
  }
  .details svg {
    width: 18px;
    stroke-width: 2;
  }
  dialog {
    background: #1a1a1f;
    max-height: 88vh;
    overflow: auto;
    border-radius: 22px;
    border: 1px solid #ffffff1f;
    width: min(512px, 84vw);
    scroll-padding-top: 68px;
    padding: 0;
    color: var(--text);
    box-shadow: 0 24px 98px #0009;
  }
  dialog::backdrop {
    background: #020207a8;
    backdrop-filter: blur(15px);
  }
  .artwork {
    position: relative;
    height: clamp(140px, 22vh, 196px);
  }
  .dialog-tools {
    position: sticky;
    z-index: 2;
    top: 0;
    height: 0;
    display: flex;
    justify-content: space-between;
    padding: 0 15px;
  }
  .dialog-tools.compactHeader::before {
    content: '';
    position: absolute;
    inset: 0 0 auto;
    height: 70px;
    pointer-events: none;
    background: var(--sheet);
    -webkit-backdrop-filter: blur(18px);
    backdrop-filter: blur(18px);
    mask-image: linear-gradient(black 65%, transparent);
  }
  .dialog-tools svg {
    width: 19px;
    height: 19px;
    fill: none;
    stroke: currentColor;
    stroke-linecap: round;
    stroke-linejoin: round;
    stroke-width: 2;
  }
  .dialog-tools .dots {
    stroke: none;
    fill: currentColor;
    width: 22px;
    height: 22px;
  }
  button.tool {
    position: relative;
    width: var(--compact);
    height: var(--compact);
    padding: 0;
    margin-top: 15px;
    color: white;
    background: var(--glass-dark);
    box-shadow: var(--rim);
    -webkit-backdrop-filter: var(--blur);
    backdrop-filter: var(--blur);
    border-radius: 50%;
  }
  button.tool:hover:enabled,
  button.tool[aria-expanded='true'] {
    background: #424246e0;
  }
  .more-panel {
    position: absolute;
    top: calc(var(--compact) + 23px);
    right: 15px;
    border-radius: 18px;
    padding: 6px;
    background: var(--sheet);
    -webkit-backdrop-filter: var(--blur);
    backdrop-filter: var(--blur);
    box-shadow:
      var(--rim),
      0 12px 35px #0006;
  }
  .more-panel button {
    width: 100%;
    min-height: var(--control);
    padding: 0 12px;
    gap: 10px;
    justify-content: flex-start;
    font: var(--control-font);
    font-weight: 470;
    border-radius: 12px;
    background: transparent;
  }
  .more-panel button svg {
    stroke-width: 1.8;
  }
  .more-panel button:focus-visible,
  .more-panel button:hover:enabled {
    background: var(--line);
  }
  .divider {
    margin: 4px 11px;
    height: 1px;
    background: var(--line);
  }
  .body {
    padding: 21px 26px 20px;
  }
  .download,
  .saved {
    font-size: 14px;
    margin-top: 18px;
    font-variant-numeric: tabular-nums;
  }
  .saved,
  .summary-line {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .summary-line {
    gap: 5px 11px;
  }
  .summary-line strong {
    font-weight: 590;
  }
  .summary-line span {
    color: var(--text-muted);
    font-size: 13px;
  }
  .percent {
    margin-left: auto;
  }
  .summary-line .detail-ring {
    color: var(--text);
  }
  .body .actions {
    margin: 17px 0;
  }
  .body .actions button {
    flex: 1 1 0;
    white-space: nowrap;
  }
  .body h2 {
    font-size: 29px;
    letter-spacing: -0.04em;
    line-height: 1.06;
    overflow-wrap: anywhere;
  }
  .body p {
    font-size: 14px;
    line-height: 1.43;
    margin-top: 10px;
    color: var(--secondary);
  }
  .series-picker {
    margin: 18px 0 8px;
  }
  .series-picker select {
    max-width: 100%;
  }
  .body .catalog {
    font-weight: 600;
    color: var(--text);
  }
  .body .cast {
    font-size: 13px;
    color: var(--text-muted);
  }
  @media (prefers-reduced-motion: no-preference) {
    dialog[open] {
      animation: detail-in 215ms cubic-bezier(0.2, 0.75, 0.2, 1);
    }
    dialog[open]::backdrop {
      animation: veil-in 195ms ease-out;
    }
  }
  @keyframes detail-in {
    from {
      transform: translateY(9px) scale(0.988);
      opacity: 0;
    }
  }
  @keyframes veil-in {
    from {
      opacity: 0;
    }
  }
  .files {
    border-top: 1px solid var(--line);
    margin-top: 14px;
    padding-top: 5px;
  }
  .files .file {
    white-space: nowrap;
    text-overflow: ellipsis;
    overflow: hidden;
    font-size: 13px;
    color: var(--text-muted);
  }
  .options {
    margin-top: 11px;
    gap: 9px;
    flex-wrap: wrap;
  }
  .danger {
    color: var(--error);
  }

  header {
    gap: 22px;
    justify-content: flex-start;
    margin-bottom: 24px;
  }
  .search {
    margin-left: auto;
    border-radius: 24px;
    padding: 9px 14px;
    background: var(--surface-control);
  }
  input {
    min-width: 0;
    width: 135px;
  }
  .filters {
    margin: 0;
    gap: 2px;
    background: var(--surface-control);
    border-radius: 22px;
    padding: 3px;
  }
  .filters button {
    padding: 6px 15px;
    font-size: 13px;
  }
  .filters button.chosen,
  .filters button.chosen:hover {
    background: var(--selected);
    color: var(--text);
  }
  .welcome {
    position: relative;
    overflow: hidden;
    isolation: isolate;
    min-height: calc(100vh - 110px);
    border-radius: 26px;
    display: flex;
    align-items: center;
    background: #11131a;
  }
  .intro {
    position: relative;
    max-width: min(38%, 560px);
    padding: 6%;
    z-index: 1;
  }
  .intro h1 {
    font-size: clamp(43px, 5vw, 90px);
    line-height: 1.05;
    letter-spacing: -0.057em;
  }
  .intro p {
    margin: 18px 0 28px;
    max-width: 405px;
    font-size: clamp(16px, 1.42vw, 23px);
    letter-spacing: -0.016em;
    line-height: 1.5;
    color: #e1e1e7;
  }
  .wall {
    position: absolute;
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 1.25vw;
    width: 68%;
    top: 50%;
    right: -7%;
    transform: translateY(-50%) rotate(-10deg);
  }
  .wall img {
    width: 100%;
    aspect-ratio: 2/3;
    object-fit: cover;
    border-radius: 1.15vw;
    box-shadow: 0 8px 24px #0006;
  }
  .wall img:nth-child(3n + 2) {
    transform: translateY(-18%);
  }
  .veil {
    position: absolute;
    inset: 0;
    background:
      linear-gradient(90deg, #101219 8%, #101219fa 28%, #101219b0 42%, transparent 74%),
      linear-gradient(0deg, #07070d8f, transparent 45%, #09091142);
  }
  .welcome .play,
  .secondary {
    height: 47px;
    padding: 0 24px;
    font-size: 16px;
  }
  .secondary {
    background: var(--line);
    backdrop-filter: blur(18px);
  }
  .play .lens {
    stroke: currentColor;
    fill: none;
    stroke-width: 2.2;
  }
  .nothing {
    text-align: center;
    margin: 100px 0;
    color: var(--text-muted);
  }
  .options button.danger {
    margin-left: auto;
    color: var(--error);
  }
  .actions {
    flex-wrap: wrap;
  }
  @media (max-height: 680px) {
    .feature {
      min-height: 220px;
      margin-bottom: 22px;
    }
    .copy {
      padding: 25px 32px;
    }
    .welcome {
      min-height: calc(100vh - 90px);
    }
    header {
      margin-bottom: 16px;
    }
  }

  header .filters {
    margin-bottom: 0;
  }
  .search {
    min-height: var(--control);
    padding: 0 15px;
  }
  .search:focus-within {
    outline: 2px solid #bfcce799;
  }
  .search input {
    font-size: 15px;
  }
  .actions {
    flex-wrap: wrap;
  }
  .body p {
    line-height: 1.5;
  }
</style>
