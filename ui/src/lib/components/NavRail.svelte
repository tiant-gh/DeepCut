<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
<script lang="ts">
  import { shortcut, windows } from '../platform';
  import { lockAdult } from '../adult';
  import { shelf } from '../shelf.svelte';
  import { updates } from '../updates.svelte';
  import type { ViewName } from '../nav';
  let {
    current,
    transfersOpen,
    onTransfers,
    onBack,
    onNavigate,
    onUpdate,
    showBack,
  }: {
    current: ViewName;
    transfersOpen: boolean;
    onTransfers: () => void;
    onBack: () => void;
    onNavigate: (v: ViewName) => void;
    onUpdate: () => void;
    showBack: boolean;
  } = $props();
</script>

<nav aria-label="Main" data-tauri-drag-region="deep">
  {#if showBack}
    <button
      class="round glass"
      aria-label="Back"
      title={windows ? 'Back (Alt+←)' : 'Back (⌥←)'}
      onclick={onBack}><svg viewBox="0 0 24 24"><path d="M15 5l-7 7 7 7" /></svg></button
    >
  {/if}
  <div class="brand" data-tauri-drag-region="deep">
    <img src="/marks/slant.svg" alt="DeepCut" draggable="false" />
  </div>
  <div class="segments" role="group" aria-label="Sections">
    <button
      title="Discovery ({shortcut}1)"
      aria-pressed={current === 'search'}
      onclick={() => {
        onNavigate('search');
      }}>Discovery</button
    >
    <button
      title="Library ({shortcut}2)"
      aria-pressed={current === 'library'}
      onclick={() => {
        onNavigate('library');
      }}>Library</button
    >
  </div>
  <div class="space" data-tauri-drag-region="deep"></div>
  {#if updates.version && current !== 'settings'}
    <button class="action" title={'DeepCut ' + updates.version} onclick={onUpdate}
      >{updates.installing ? 'Updating…' : 'Update available'}</button
    >
  {/if}
  <div class="glass-icons">
    {#if shelf.allow}<button
        class="round"
        title="Lock Adult Content"
        aria-label="Lock Adult Content"
        onclick={lockAdult}
        ><svg viewBox="0 0 24 24"
          ><rect x="5" y="10" width="14" height="11" rx="3" /><path
            d="M8 10V7a4 4 0 018 0M12 15v1"
          /></svg
        ></button
      >{/if}
    <button
      class="round"
      title="Transfers"
      aria-label="Transfers"
      aria-haspopup="dialog"
      aria-expanded={transfersOpen}
      onclick={onTransfers}
    >
      <svg viewBox="0 0 24 24" aria-hidden="true"
        ><path
          d="M4.3 19a10 10 0 1 1 15.4 0H4.3ZM5.5 12h1M7.4 7.5l.8.8M12 5.7v1M18.5 12h-1M12 14l4.3-6.5"
        /><circle cx="12" cy="14" r="1.5" fill="currentColor" /></svg
      >
    </button>
    {#if current !== 'settings'}
      <button
        class="round"
        title="Settings ({shortcut},)"
        aria-label="Settings"
        onclick={() => {
          onNavigate('settings');
        }}
      >
        <svg viewBox="0 0 24 24"
          ><path
            d="M10 2.8h4l.6 2.3 2 .9 2.1-1.1 2.4 3.6-1.7 1.7v3.6l1.7 1.7-2.4 3.6-2.1-1.1-2 .9-.6 2.3h-4l-.6-2.3-2-.9-2.1 1.1-2.4-3.6 1.7-1.7v-3.6L2.9 8.5l2.4-3.6L7.4 6l2-.9Z"
          /><circle cx="12" cy="12" r="3.3" /></svg
        >
      </button>{/if}
  </div>
</nav>

<style>
  nav,
  .brand,
  button {
    display: flex;
    align-items: center;
  }
  nav {
    position: relative;
    box-sizing: border-box;
    flex: none;
    height: var(--window-row, 72px);
    gap: 10px;
    padding: 0 var(--edge);
    padding-left: max(var(--window-inset, 0px), var(--edge));
    -webkit-user-select: none;
    user-select: none;
    background: transparent;
    z-index: 3;
  }
  /* The scroller runs underneath the rail. Dissolve the blur before it
     reaches the first row, with no hard edge on a passing poster or title. */
  nav::before {
    content: '';
    position: absolute;
    pointer-events: none;
    z-index: -1;
    inset: 0 0 -17px;
    background: var(--toolbar);
    -webkit-backdrop-filter: blur(19px) saturate(125%);
    backdrop-filter: blur(19px) saturate(125%);
    -webkit-mask-image: linear-gradient(black 56%, #000e 67%, #0005 85%, transparent);
    mask-image: linear-gradient(black 56%, #000e 67%, #0005 85%, transparent);
  }
  button {
    border: none;
    background: var(--surface-control);
    color: var(--text);
    font: inherit;
    font-weight: 550;
    font-size: 15px;
    letter-spacing: -0.018em;
    height: var(--control);
    justify-content: center;
    border-radius: 25px;
    cursor: pointer;
    transition:
      background 0.18s,
      transform 0.18s;
    gap: 8px;
    padding: 0 17px;
  }
  button:hover {
    background: var(--hover);
  }
  button:active {
    transform: scale(0.96);
  }
  .brand {
    background: none;
    padding: 0;
    color: var(--text);
  }
  .brand img {
    display: block;
    pointer-events: none;
    width: 103px;
    height: auto;
  }
  :global(:root[data-theme='light']) .brand img {
    filter: invert(1);
  }
  .segments {
    position: absolute;
    left: 50%;
    transform: translateX(-50%);
  }
  nav .segments > button {
    width: 116px;
  }
  .space {
    flex: 1;
  }
  .round {
    width: var(--control);
    padding: 0;
  }
  svg {
    width: 19px;
    height: 19px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.85;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  @media (max-height: 680px) {
    nav {
      min-height: var(--window-row, 60px);
    }
  }
  .glass-icons svg,
  .round.glass svg {
    width: 21px;
    height: 21px;
  }
  .glass-icons:empty {
    display: none;
  }
  .glass-icons {
    gap: 4px;
  }
  .brand {
    margin-left: 4px;
  }
</style>
