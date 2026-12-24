<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
<script lang="ts">
  import { episodeName, seasonName, type TitleInfo } from '../discovery';
  let {
    title,
    codes,
    selected,
    latest,
    local = false,
    info,
    choose,
    disabled = false,
    guide = false,
  }: {
    title: string;
    codes: string[];
    selected: string;
    latest?: string | undefined;
    local?: boolean;
    info?: TitleInfo | null | undefined;
    choose: (code: string) => void;
    disabled?: boolean;
    guide?: boolean;
  } = $props();
  const collator = new Intl.Collator('en', { numeric: true });
  const ordered = $derived([...new Set(codes)].sort(collator.compare));
  const seasons = $derived([...new Set(ordered.map(seasonName))]);
  const count = $derived(ordered.filter((code) => code.includes('E') || code.includes('-')).length);
  const season = $derived(seasonName(selected));
  const current = $derived(ordered.filter((code) => seasonName(code) === season));
</script>

<div class="episodes" role="group" aria-label={guide ? 'Episode guide' : title + ' episodes'}>
  <div class="heading">
    <strong
      >{title}{#if guide && count > 1}<small>{count}</small>{/if}</strong
    >
    {#if latest}
      {@const label = (local ? 'Latest offline' : 'Latest available') + ' · ' + latest}
      {#if selected === latest}
        <span class="latest">{label}</span>
      {:else}
        <button
          class="latest"
          {disabled}
          onclick={() => {
            choose(latest);
          }}
          >{label}
          <svg width="13" height="13" viewBox="0 0 16 16" aria-hidden="true"
            ><path d="m6 3 5 5-5 5" /></svg
          >
        </button>
      {/if}
    {/if}
  </div>
  <div class="options">
    <select
      class="drift-menu"
      aria-label="Season"
      value={season}
      {disabled}
      onchange={(e) => {
        const value = e.currentTarget.value;
        const first = ordered.find((code) => seasonName(code) === value);
        if (first) choose(first);
      }}
    >
      {#each seasons as name (name)}<option value={name}>{name}</option>{/each}
    </select>
    <select
      class="drift-menu"
      aria-label="Episode"
      value={selected}
      {disabled}
      onchange={(e) => {
        choose(e.currentTarget.value);
      }}
    >
      {#each current as code (code)}<option value={code}>{episodeName(code, info)}</option>{/each}
    </select>
  </div>
</div>

<style>
  .episodes,
  .options {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
  }
  .episodes {
    margin: 0 0 18px;
    justify-content: space-between;
    container-type: inline-size;
  }
  strong {
    font-size: 19px;
    letter-spacing: -0.025em;
    overflow-wrap: anywhere;
  }
  small {
    color: var(--text-muted);
    font-size: 15px;
    font-weight: 500;
    margin-left: 8px;
    font-variant-numeric: tabular-nums;
  }
  .heading {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 14px;
    align-items: center;
  }
  .latest {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font: 560 13px/1.3 var(--font-ui);
    color: var(--secondary);
    font-variant-numeric: tabular-nums;
    letter-spacing: -0.01em;
    white-space: nowrap;
  }
  button.latest {
    min-height: var(--compact);
    padding: 0 11px 0 14px;
    background: var(--surface-control);
    border-radius: var(--pill);
    border: none;
    cursor: pointer;
  }
  button.latest:hover {
    background: var(--hover);
  }
  svg {
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .options {
    max-width: 100%;
    flex: 0 1 auto;
  }
  select {
    max-width: min(340px, 100%);
    min-width: 0;
    text-overflow: ellipsis;
  }
  @container (width < 540px) {
    .options {
      flex-wrap: nowrap;
      width: 100%;
    }
    select:first-child {
      flex: none;
    }
    select:last-child {
      flex: 1;
    }
  }
</style>
