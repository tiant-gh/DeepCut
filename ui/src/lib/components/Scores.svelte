<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
<script lang="ts">
  import RatingMark from './RatingMark.svelte';
  import { ratings, fetchScores } from '../ratings.svelte';
  import type { TitleInfo } from '../discovery';
  let {
    info,
    compact = false,
    id,
  }: { info: TitleInfo | null | undefined; compact?: boolean; id?: string } = $props();
  const other = $derived(info && !info.restricted ? ratings.get(info.id) : null);
  $effect(() => {
    if (info && !info.restricted) void fetchScores(info);
  });
</script>

{#if info && !info.restricted && (info.rating || other?.douban || other?.tomatoes != null)}
  <span {id} class="scores" class:compact>
    {#if info.rating}
      <span title="IMDb · out of 10"><RatingMark provider="IMDb" />{info.rating.toFixed(1)}</span>
    {/if}
    {#if other?.douban}
      <span
        title={'Douban · out of 10' + (other.season ? ' · Season ' + String(other.season) : '')}
      >
        <RatingMark provider="Douban" />{other.douban.toFixed(1)}
        {#if other.season}<small>S{other.season}</small>{/if}
      </span>
    {/if}
    {#if other?.tomatoes != null}
      <span title="Rotten Tomatoes · Tomatometer (critics)">
        <RatingMark provider="Rotten Tomatoes" />{other.tomatoes}%
      </span>
    {/if}
  </span>
{/if}

<style>
  .scores {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 16px;
    margin: 12px 0 0;
    color: var(--text);
    font-size: 15px;
    line-height: 1.3;
    letter-spacing: -0.015em;
    font-weight: 630;
    font-variant-numeric: tabular-nums;
  }
  .scores span {
    white-space: nowrap;
    display: inline-flex;
    gap: 5px;
    align-items: center;
  }
  small {
    font-size: 0.84em;
    font-weight: 530;
    color: var(--text-muted);
  }
  .compact {
    font-size: 13px;
    gap: 3px 9px;
    margin: 4px 0 0;
  }
  .compact span {
    gap: 3px;
  }
  @media (max-width: 1260px) {
    .compact {
      gap: 3px 6px;
      font-size: 12px;
    }
  }
</style>
