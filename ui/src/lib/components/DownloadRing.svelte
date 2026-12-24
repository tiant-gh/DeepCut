<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
<script lang="ts">
  interface Props {
    progress: number | null;
    paused?: boolean;
    complete?: boolean;
  }
  let { progress, paused = false, complete = false }: Props = $props();
</script>

<svg viewBox="0 0 24 24" aria-hidden="true">
  {#if complete}
    <path d="m5.5 12.4 4.2 4.2 8.8-9.2" />
  {:else}
    <circle cx="12" cy="12" r="9.5" opacity="0.3" />
    {#if progress !== null && progress > 0}
      <circle
        class="fill"
        cx="12"
        cy="12"
        r="9.5"
        transform="rotate(-90 12 12)"
        stroke-dasharray={2 * Math.PI * 9.5}
        stroke-dashoffset={(1 - progress) * 2 * Math.PI * 9.5}
      />
    {/if}
    {#if paused}
      <path d="M10 9v6m4-6v6" />
    {:else if progress === null || progress === 0}
      <path stroke-dasharray="0 3" d="M9 12h6" />
    {/if}
  {/if}
</svg>

<style>
  svg {
    display: block;
    width: 21px;
    height: 21px;
    flex: none;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.6;
    stroke-linejoin: round;
    stroke-linecap: round;
  }
  @media (prefers-reduced-motion: no-preference) {
    .fill {
      transition: stroke-dashoffset 350ms ease;
    }
  }
</style>
