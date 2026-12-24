<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
<script lang="ts">
  import { onMount } from 'svelte';
  import { transfers } from '../transfers';
  import { formatBytes, formatRate } from '../format';
  import type { Queue, QueueItem } from '../queue';
  import { errorMessage, type DownloadsSnapshot } from '../ipc';
  import Cover from './Cover.svelte';

  let {
    queue,
    downloads,
    onClose,
    onPause,
    onRemove,
  }: {
    queue: Queue;
    downloads: DownloadsSnapshot | null;
    onClose: () => void;
    onPause: (ids: string[], paused: boolean) => void;
    onRemove: (item: QueueItem) => Promise<void>;
  } = $props();
  let panel: HTMLDialogElement;
  let deleting = $state('');
  let removing = $state(false);
  let error = $state('');
  const rows = $derived(transfers(queue, downloads));
  const link = $derived(downloads?.link);
  const meters = $derived([
    { name: 'Download', rate: link?.usedBps, total: link?.receivedBytes },
    { name: 'Upload', rate: link?.uploadBps, total: link?.sentBytes },
  ]);
  onMount(() => {
    panel.showModal();
  });
  async function remove(item: QueueItem) {
    if (removing) return;
    removing = true;
    error = '';
    try {
      await onRemove(item);
      deleting = '';
    } catch (reason) {
      error = errorMessage(reason);
    } finally {
      removing = false;
    }
  }
</script>

<dialog
  bind:this={panel}
  aria-label="Transfers"
  onclose={onClose}
  oncancel={(e) => {
    if (deleting) {
      e.preventDefault();
      if (!removing) deleting = '';
    }
  }}
  onpointerdown={(e) => {
    if (e.target === panel && !removing) {
      const r = panel.getBoundingClientRect();
      if (e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom)
        panel.close();
    }
  }}
>
  <header>
    <h2>Transfers</h2>
    <button
      class="close"
      aria-label="Close transfers"
      onclick={() => {
        panel.close();
      }}
    >
      <svg viewBox="0 0 24 24"><path d="M6 6l12 12M6 18 18 6" /></svg>
    </button>
  </header>
  <div class="meters">
    {#each meters as meter, k (meter.name)}
      <div>
        <span
          ><svg class:up={k === 1} viewBox="0 0 24 24"><path d="M12 3v17M5 13l7 7 7-7" /></svg
          >{meter.name}</span
        >
        <strong>{meter.rate === undefined ? '–' : formatRate(meter.rate)}</strong>
        <small>{meter.total === undefined ? '–' : formatBytes(meter.total)} this session</small>
      </div>
    {/each}
  </div>
  <div class="list">
    {#each rows as row (row.key)}
      {@const action = row.paused ? 'Resume' : 'Pause'}
      <article class:paused={row.paused}>
        <div class="poster"><Cover item={row.first} poster /></div>
        <div class="file">
          <div class="name">
            <strong title={row.title}>{row.title}</strong>
            {#if row.percent !== null}<span>{row.percent}%</span>{/if}
          </div>
          {#if row.percent !== null}
            <progress aria-label={row.title} value={row.percent} max="100"></progress>
          {/if}
          <small>{row.detail}</small>
          <small>{formatBytes(row.done)}{row.total ? ' of ' + formatBytes(row.total) : ''}</small>
        </div>
        <div class="controls">
          <button
            disabled={removing || row.watching}
            aria-label={action + ' ' + row.title}
            title={action}
            onclick={() => {
              deleting = '';
              onPause(row.ids, !row.paused);
            }}
          >
            <svg class="solid" viewBox="0 0 24 24">
              {#if row.paused}<path d="M6 4Q6 2 8 3L21 11Q23 12 21 13L8 21Q6 22 6 20Z" />
              {:else}<rect x="5" y="3" width="5" height="18" rx="1.6" /><rect
                  x="14"
                  y="3"
                  width="5"
                  height="18"
                  rx="1.6"
                />{/if}
            </svg>
          </button>
          <button
            disabled={removing || row.watching}
            aria-label={'Delete ' + row.title}
            title="Delete download…"
            onclick={() => {
              deleting = row.key;
              error = '';
            }}
          >
            <svg viewBox="0 0 24 24"
              ><path d="M3 6h18M9 6V3h6v3m-10 0 1 13q0 2 2 2h8q2 0 2-2l1-13M10 10v7m4-7v7" /></svg
            >
          </button>
        </div>
        {#if deleting === row.key}
          <div class="confirm">
            <p>
              Delete this download and all its files from your device? This includes every episode in
              the same torrent.
            </p>
            {#if error}<p role="alert">{error}</p>{/if}
            <button
              disabled={removing}
              onclick={() => {
                deleting = '';
              }}>Cancel</button
            >
            <button class="delete" disabled={removing} onclick={() => void remove(row.first)}
              >{removing ? 'Deleting…' : 'Delete Download'}</button
            >
          </div>
        {/if}
      </article>
    {:else}
      <div class="empty">{downloads ? 'No active transfers' : 'Checking transfers…'}</div>
    {/each}
  </div>
</dialog>

<style>
  dialog {
    position: fixed;
    inset: var(--window-row, 72px) var(--edge) auto auto;
    margin: 0;
    padding: 0;
    color: var(--text);
    width: min(488px, calc(100vw - 2 * var(--edge)));
    max-height: calc(100dvh - var(--window-row, 72px) - 20px);
    font-variant-numeric: tabular-nums;
    overflow: hidden;
  }
  dialog[open] {
    display: flex;
    flex-direction: column;
  }
  dialog::backdrop {
    background: #0003;
    backdrop-filter: blur(4px);
    -webkit-backdrop-filter: blur(4px);
  }
  header,
  .meters,
  .controls,
  button,
  .meters span,
  .name {
    display: flex;
    align-items: center;
  }
  header,
  .name {
    justify-content: space-between;
    gap: 10px;
  }
  header {
    padding: 17px 19px 12px 22px;
  }
  h2 {
    font-size: 23px;
    letter-spacing: -0.045em;
    margin: 0;
  }
  .meters {
    margin: 0 18px 7px;
    border-radius: 17px;
    background: var(--surface-control);
    padding: 15px 0;
    box-shadow: inset 0 1px #ffffff0f;
  }
  .meters div {
    padding-left: 18px;
    flex: 1;
  }
  .meters div + div {
    border-left: 1px solid var(--line);
  }
  .meters span {
    gap: 4px;
    font-size: 13px;
    font-weight: 550;
    color: var(--secondary);
  }
  .meters strong {
    display: block;
    font-size: 24px;
    letter-spacing: -0.045em;
    margin: 3px 0;
    font-weight: 600;
  }
  svg {
    width: 19px;
    height: 19px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .solid {
    width: 16px;
    fill: currentColor;
    stroke: none;
  }
  .meters svg {
    width: 15px;
    height: 15px;
    stroke-width: 2.5;
  }
  .up {
    transform: rotate(180deg);
  }
  .list {
    padding: 0 20px 6px;
    overflow-y: auto;
    overscroll-behavior: contain;
  }
  article {
    display: grid;
    grid-template-columns: 52px minmax(0, 1fr) auto;
    align-items: center;
    gap: 14px;
    padding: 15px 0;
  }
  article + article {
    border-top: 1px solid var(--line);
  }
  .poster {
    position: relative;
    overflow: hidden;
    width: 52px;
    height: 78px;
    border-radius: 8px;
  }
  strong {
    font-weight: 600;
    font-size: 15px;
    letter-spacing: -0.018em;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  small,
  .name span {
    font-size: 12.5px;
    color: var(--text-muted);
    line-height: 1.48;
    display: block;
  }
  .name span {
    color: var(--secondary);
  }
  progress {
    width: 100%;
    height: 4px;
    margin: 8px 0;
    display: block;
    appearance: none;
    -webkit-appearance: none;
    border: 0;
    border-radius: 8px;
    overflow: hidden;
  }
  progress::-webkit-progress-bar {
    background: #ffffff26;
  }
  progress::-webkit-progress-value {
    background: var(--text);
    border-radius: 8px;
  }
  .paused progress::-webkit-progress-value {
    background: #aaaab1;
  }
  .controls {
    gap: 7px;
  }
  button {
    border: 0;
    cursor: pointer;
    background: var(--surface-control);
    height: 36px;
    min-width: 36px;
    border-radius: 32px;
    color: var(--text);
    justify-content: center;
    font: var(--control-font);
  }
  button.close {
    color: white;
  }
  button:enabled:hover {
    background: var(--hover);
  }
  button:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .confirm {
    grid-column: 1/-1;
    font-size: 14px;
    background: var(--panel);
    border-radius: 14px;
    padding: 13px;
    text-align: right;
  }
  .confirm p {
    margin: 0 0 14px;
    text-align: left;
    line-height: 1.45;
  }
  .confirm button {
    display: inline-flex;
    padding: 0 15px;
    font-size: 14px;
  }
  .delete {
    background: #e9464833;
    color: var(--error);
    margin-left: 5px;
  }
  .empty {
    text-align: center;
    color: var(--text-muted);
    padding: 34px 0;
    font-size: 15px;
  }
  @media (prefers-reduced-motion: no-preference) {
    dialog[open] {
      animation: reveal 0.19s ease-out;
      transform-origin: 91% 0;
    }
    @keyframes reveal {
      from {
        opacity: 0;
        transform: translateY(-5px) scale(0.97);
      }
    }
  }
</style>
