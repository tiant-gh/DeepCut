<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
<script lang="ts">
  import { verification } from '../../platform';
  import { onDestroy } from 'svelte';
  import { shelf } from '../../shelf.svelte';
  import { unlockAdult, lockAdult } from '../../adult';

  let pending = $state(false);
  let error = $state('');
  async function unlock() {
    if (pending) return;
    error = '';
    pending = true;
    try {
      error = await unlockAdult();
    } finally {
      pending = false;
    }
  }
  onDestroy(() => {
    if (pending) lockAdult();
  });
</script>

<section class="card" aria-labelledby="adult-title">
  <h3 id="adult-title">Adult Content</h3>
  <div class="access">
    <div class="icon">
      <svg viewBox="0 0 36 36" aria-hidden="true">
        <rect x="8" y="15" width="20" height="17" rx="4" />
        <path d={shelf.allow ? 'M12 15V10a6 6 0 0112 0' : 'M12 15V10a6 6 0 0112 0v5'} />
        <path d="M18 22v3" />
      </svg>
    </div>
    <h4>{shelf.allow ? 'Unlocked' : 'Locked'}</h4>
    <p>
      {shelf.allow
        ? 'Adult content is visible in Search and Library.'
        : 'Use ' + verification + ' to show adult content in Search and Library.'} DeepCut locks it again
      when you switch apps.
    </p>
    {#if shelf.allow}
      <button onclick={lockAdult}>Lock Now</button>
    {:else}
      <button disabled={pending} onclick={() => void unlock()}>
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path
            d="M4 6a10.5 10.5 0 0116 0M2 12a10 10 0 011.2-3M20.8 9a10 10 0 011 5M4 19c1-2 1-4 1-6a7 7 0 0114 0v2.5M7 21c1.2-2.5 1.4-5 1.4-8.2a3.6 3.6 0 017.2 0c0 3.7-.3 6.3-1.4 9M12 13c0 4-.6 7-1.4 9M18.8 18.5l-.6 2"
          />
        </svg>
        {pending ? 'Waiting for ' + verification + '…' : 'Unlock with ' + verification}
      </button>
    {/if}
    {#if error}<p role="alert">{error}</p>{/if}
  </div>
</section>

<style>
  .access {
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    padding: clamp(1.5rem, 6vh, 4rem) 1rem;
  }
  .icon {
    display: grid;
    place-items: center;
    width: 68px;
    height: 68px;
    border-radius: 50%;
    background: var(--surface-control);
    border: 1px solid var(--line);
  }
  svg {
    width: 32px;
    height: 32px;
    stroke: currentColor;
    stroke-width: 2;
    fill: none;
    stroke-linecap: round;
  }
  .card .access h4 {
    font-family: var(--font-display);
    font-size: 1.35rem;
    text-transform: none;
    letter-spacing: -0.03em;
    margin: 1rem 0 0.45rem;
    color: var(--text);
    font-weight: 600;
  }
  p {
    margin: 0;
    font-size: 0.94rem;
    line-height: 1.5;
    color: var(--text-muted);
    max-width: 24rem;
  }
  .card .access button {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
    font: inherit;
    font-size: 0.9rem;
    font-weight: 600;
    border: none;
    color: #161617;
    background: #f3f3f5;
    border-radius: 2rem;
    padding: 0.7rem 1.3rem;
    cursor: pointer;
    margin-top: 1.4rem;
  }
  button svg {
    width: 20px;
    height: 20px;
    stroke-width: 1.55;
  }
  .card .access button:hover {
    background: white;
  }
  button:disabled {
    opacity: 0.65;
    cursor: default;
  }
  p[role='alert'] {
    margin-top: 1rem;
  }
</style>
