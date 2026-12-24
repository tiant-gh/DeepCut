<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
<script lang="ts">
  /*
   * The Settings page: a section list on the left, grouped cards on the right. Every change is
   * validated as it is made and saved shortly after (merged into one update), with a quiet
   * "Saved" confirmation. Esc or Back returns to the previous screen.
   */
  import { onDestroy, onMount, untrack } from 'svelte';
  import {
    errorMessage,
    getSettings,
    secretStatus,
    updateSettings,
    type SecretStatus,
    type Settings,
    type SettingsView,
  } from '../../ipc';
  import {
    createSaver,
    fieldError,
    patchAt,
    validate,
    withPatch,
    type SettingsSection,
  } from '../../settings';
  import AppearanceSection from './AppearanceSection.svelte';
  import AdultSection from './AdultSection.svelte';
  import { shelf } from '../../shelf.svelte';
  import AboutSection from './AboutSection.svelte';
  import AdvancedSection from './AdvancedSection.svelte';
  import BandwidthSection from './BandwidthSection.svelte';
  import NetworkSection from './NetworkSection.svelte';
  import PlaybackSection from './PlaybackSection.svelte';
  import SearchSection from './SearchSection.svelte';
  import StorageSection from './StorageSection.svelte';

  interface Props {
    onBack: () => void;
    saveQueue: () => Promise<void>;
    /** The embedded player has no main navigation bar. */
    backLabel?: string;
    /** The section shown first. */
    section?: SettingsSection;
  }

  let { onBack, saveQueue, section = 'playback', backLabel }: Props = $props();

  type SectionId = SettingsSection;

  const SECTIONS: { id: SectionId; label: string }[] = [
    { id: 'playback', label: 'Playback' },
    { id: 'appearance', label: 'Appearance' },
    { id: 'storage', label: 'Downloads & storage' },
    { id: 'bandwidth', label: 'Bandwidth & sharing' },
    { id: 'search', label: 'Search & Library' },
    { id: 'adult', label: 'Adult Content' },
    { id: 'network', label: 'Network & VPN' },
    { id: 'advanced', label: 'Advanced' },
    { id: 'about', label: 'About' },
  ];

  const icons: Record<SectionId, string> = {
    playback: 'M9 7l8 5-8 5z M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0',
    appearance: 'M4 19 10 4h1l6 15M6 14h9M16 11h5v8h-3a2 2 0 0 1 0-4h3',
    storage: 'M12 3v12m-5-5 5 5 5-5M4 15v5h16v-5',
    bandwidth: 'M3 17v-2m5 2v-6m5 6V7m5 10V3',
    search: 'M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0m-2 5 6 6',
    adult: 'M8 11V7a4 4 0 0 1 8 0v4M6 11h12v10H6zM12 15v2',
    network: 'M2 8q10-9 20 0M5 12q7-6 14 0M8 16q4-4 8 0M12 19h.1',
    advanced:
      'M3 7h4m5 0h9M3 17h9m5 0h4M12 7a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0m5 10a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0',
    about: 'M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0M12 11v6m0-10v.2',
  };
  const RESTART_NAMES: Record<string, string> = {
    'storage.downloadDir': 'download folder',
    'advanced.engine': 'torrent engine',
  };

  let view = $state<SettingsView | null>(null);
  // What the page shows: the saved settings plus changes not yet saved.
  let local = $state<Settings | null>(null);
  let errors = $state<Record<string, string>>({});
  let loadError = $state<string | null>(null);
  let secrets = $state<SecretStatus | null>(null);
  let active = $state<SectionId>(untrack(() => section));
  let toast = $state<{ text: string; error: boolean } | null>(null);
  let toastTimer: ReturnType<typeof setTimeout> | undefined;
  let navButtons = $state<HTMLButtonElement[]>([]);

  function showToast(text: string, error = false): void {
    toast = { text, error };
    clearTimeout(toastTimer);
    toastTimer = setTimeout(
      () => {
        toast = null;
      },
      error ? 6000 : 1600,
    );
  }

  function showSaved(next: SettingsView): void {
    view = next;
    local = withPatch(next.settings, saver.pending() ?? {});
  }

  const saver = createSaver({
    save: (patch) => updateSettings(patch),
    onSaved: (next, more) => {
      showSaved(next);
      if (!more) {
        showToast('Saved');
      }
    },
    onError: (reason) => {
      const field = fieldError(reason);
      if (field) {
        errors = { ...errors, [field.field]: field.message };
      }
      showToast(`Not saved: ${field ? field.message : errorMessage(reason)}`, true);
      if (view) {
        showSaved(view);
      }
    },
  });

  function update(path: string, value: unknown): void {
    const problem = validate(path, value);
    if (problem !== null) {
      errors = { ...errors, [path]: problem };
      return;
    }
    if (path in errors) {
      errors = Object.fromEntries(Object.entries(errors).filter(([key]) => key !== path));
    }
    const patch = patchAt(path, value);
    if (local) {
      local = withPatch(local, patch);
    }
    saver.queue(patch);
  }

  function refreshSecrets(): void {
    secretStatus()
      .then((status) => {
        secrets = status;
      })
      .catch(() => undefined);
  }

  // Back (or Escape) waits for the last save; a second press meanwhile must not leave twice.
  let leaving = $state(false);

  async function leave(): Promise<void> {
    if (leaving) {
      return;
    }
    leaving = true;
    try {
      await saver.flush();
      onBack();
    } finally {
      leaving = false;
    }
  }

  let page = $state<HTMLDivElement>();
  function select(id: SectionId): void {
    active = id;
    page?.scrollTo({ top: 0 });
  }

  function onNavKey(event: KeyboardEvent, index: number): void {
    const step = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0;
    if (step === 0) {
      return;
    }
    event.preventDefault();
    const next = (index + step + SECTIONS.length) % SECTIONS.length;
    const section = SECTIONS[next];
    if (section) {
      select(section.id);
      navButtons[next]?.focus();
    }
  }

  function onKeydown(event: KeyboardEvent): void {
    if (event.key === 'Escape' && !event.defaultPrevented) {
      event.preventDefault();
      void leave();
    }
  }

  onMount(() => {
    getSettings()
      .then((next) => {
        view = next;
        local = next.settings;
      })
      .catch((reason: unknown) => {
        loadError = errorMessage(reason);
      });
    refreshSecrets();
  });

  onDestroy(() => {
    void saver.flush();
    clearTimeout(toastTimer);
  });
</script>

<svelte:window onkeydown={onKeydown} />

{#if backLabel}
  <div class="return" data-tauri-drag-region>
    <button
      type="button"
      class="return-video glass"
      aria-label={backLabel}
      title={backLabel + ' (Esc)'}
      disabled={leaving}
      onclick={() => void leave()}
    >
      <svg aria-hidden="true" viewBox="0 0 24 24"><path d="M15 5l-7 7 7 7" /></svg>
    </button>
  </div>
{/if}
<div bind:this={page} class="page" class:inPlayer={!!backLabel}>
  <header>
    <h2>Settings</h2>
  </header>
  <div class="layout">
    <nav class="sheet" aria-label="Settings sections">
      <ul>
        {#each SECTIONS as section, i (section.id)}
          <li>
            <button
              type="button"
              bind:this={navButtons[i]}
              class:active={active === section.id}
              aria-current={active === section.id ? 'page' : undefined}
              onclick={() => {
                select(section.id);
              }}
              onkeydown={(event: KeyboardEvent) => {
                onNavKey(event, i);
              }}
              ><svg class="symbol" aria-hidden="true" viewBox="0 0 24 24"
                ><path d={icons[section.id]} /></svg
              >{section.label}{#if section.id === 'adult' && shelf.allow}<svg
                  class="lock"
                  aria-hidden="true"
                  viewBox="0 0 24 24"
                  ><rect x="5" y="10" width="14" height="11" rx="3" /><path
                    d="M8 10V7a4 4 0 018 0"
                  /></svg
                >{/if}</button
            >
          </li>
        {/each}
      </ul>
    </nav>
    <div class="content">
      {#if loadError}
        <p class="load-error" role="alert">Settings could not be loaded: {loadError}</p>
      {:else if !view || !local}
        <p class="muted">Loading…</p>
      {:else}
        {#if view.warnings.length > 0}
          <ul class="warnings" role="status">
            {#each view.warnings as warning, i (i)}
              <li>{warning}</li>
            {/each}
          </ul>
        {/if}
        {#if view.restartRequired.length > 0}
          <p class="restart" role="status">
            Restart DeepCut to use the new {view.restartRequired
              .map((path) => RESTART_NAMES[path] ?? path)
              .join(' and ')}.
          </p>
        {/if}
        {#if active === 'playback'}
          <PlaybackSection settings={local} {errors} {update} />
        {:else if active === 'appearance'}
          <AppearanceSection />
        {:else if active === 'storage'}
          <StorageSection settings={local} {view} {errors} {update} onView={showSaved} />
        {:else if active === 'bandwidth'}
          <BandwidthSection settings={local} {errors} {update} />
        {:else if active === 'search'}
          <SearchSection
            settings={local}
            {errors}
            {update}
            {secrets}
            onSecrets={(status: SecretStatus) => {
              secrets = status;
            }}
          />
        {:else if active === 'adult'}
          <AdultSection />
        {:else if active === 'network'}
          <NetworkSection
            settings={local}
            {errors}
            {update}
            {secrets}
            onSecrets={(status: SecretStatus) => {
              secrets = status;
            }}
            onView={(next: SettingsView) => {
              showSaved(next);
              refreshSecrets();
            }}
          />
        {:else if active === 'advanced'}
          <AdvancedSection settings={local} {view} {errors} {update} onView={showSaved} />
        {:else}
          <AboutSection
            save={async () => {
              await Promise.all([saver.flush(), saveQueue()]);
            }}
          />
        {/if}
      {/if}
    </div>
  </div>
  <div class="toast-region" aria-live="polite">
    {#if toast}
      <span class="toast" class:error={toast.error}>{toast.text}</span>
    {/if}
  </div>
</div>

<style>
  .page {
    position: relative;
    box-sizing: border-box;
    height: 100%;
    overflow-y: auto;
    padding: 1.25rem clamp(1rem, 5vw, 4rem) 3rem;
    background: var(--bg);
  }

  header {
    max-width: 64rem;
    margin: 0 auto 1.5rem;
  }

  h2 {
    margin: 0.75rem 0 0;
    font-family: var(--font-display);
    font-size: clamp(1.6rem, 3.5vw, 2.4rem);
    font-weight: 690;
    letter-spacing: -0.045em;
  }

  .return {
    display: flex;
    flex: none;
    align-items: center;
    height: var(--window-row, 56px);
    padding-left: max(var(--window-inset, 0px), var(--edge), (100vw - 1080px) / 2);
  }
  .page.inPlayer {
    padding-top: 0;
    min-height: 0;
  }

  .return-video {
    display: grid;
    place-items: center;
    width: var(--control);
    height: var(--control);
    padding: 0;
    border: 0;
    border-radius: 50%;
    color: var(--text);
    cursor: pointer;
  }
  .return-video svg {
    width: 22px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .layout {
    display: grid;
    grid-template-columns: 12rem minmax(0, 1fr);
    gap: 2rem;
    max-width: 64rem;
    margin: 0 auto;
  }

  nav {
    position: sticky;
    top: 0;
    align-self: start;
  }

  nav ul {
    display: flex;
    flex-direction: column;
    gap: 0.15rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  nav button {
    width: 100%;
    padding: 0.5rem 0.75rem;
    border: none;
    border-radius: 0.5rem;
    background: none;
    color: var(--text-muted);
    font: inherit;
    font-size: 0.9rem;
    text-align: left;
    cursor: pointer;
  }

  .lock {
    float: right;
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
  }
  nav button:hover {
    color: var(--text);
  }

  nav button.active {
    background: var(--surface);
    color: var(--text);
  }

  .content {
    display: flex;
    flex-direction: column;
    gap: 1.25rem;
    min-width: 0;
  }

  .muted {
    color: var(--text-muted);
  }

  .load-error {
    color: var(--error);
  }

  .warnings,
  .restart {
    margin: 0;
    padding: 0.75rem 1rem;
    border-radius: 0.6rem;
    background: rgb(238 238 242 / 8%);
    font-size: 0.85rem;
    line-height: 1.45;
  }

  .warnings {
    padding-left: 2rem;
  }

  .toast-region {
    position: fixed;
    right: 1.5rem;
    bottom: 2.75rem;
    pointer-events: none;
  }

  .toast {
    display: inline-block;
    padding: 0.4rem 0.9rem;
    border-radius: 999px;
    background: rgb(21 21 28 / 92%);
    box-shadow: 0 4px 18px rgb(0 0 0 / 35%);
    color: var(--text-muted);
    font-size: 0.8rem;
    animation: fade-in 150ms ease;
  }

  .toast.error {
    color: var(--error);
  }

  @media (prefers-reduced-motion: no-preference) {
    .content :global(.card) {
      animation: section-in 200ms cubic-bezier(0.2, 0.75, 0.2, 1);
    }
  }
  @keyframes section-in {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
  }
  @keyframes fade-in {
    from {
      opacity: 0;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .toast {
      animation: none;
    }
  }

  @media (width < 760px) {
    .layout {
      grid-template-columns: 1fr;
      gap: 1rem;
    }

    nav {
      position: static;
      overflow-x: auto;
    }

    nav ul {
      flex-direction: row;
    }

    nav button {
      white-space: nowrap;
    }
  }

  /* Shared by the section components. */
  .page :global(.card) {
    padding: 1.25rem 1.5rem;
    border: 1px solid var(--line);
    border-radius: 0.9rem;
    background: rgb(255 255 255 / 2.5%);
  }

  .page :global(.card h3) {
    margin: 0 0 0.75rem;
    font-family: var(--font-display);
    font-size: 1.25rem;
    font-weight: 400;
  }

  .page :global(.card h4) {
    margin: 1rem 0 0.25rem;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 500;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }

  .page :global(.card h3 + h4) {
    margin-top: 0;
  }

  .page :global(input[type='text']),
  .page :global(input[type='number']),
  .page :global(input[type='password']),
  .page :global(select) {
    box-sizing: border-box;
    padding: 0.4rem 0.6rem;
    border: 1px solid var(--line);
    border-radius: 0.45rem;
    background: var(--inset);
    color: var(--text);
    font: inherit;
    font-size: 0.9rem;
  }

  .page :global(input:disabled),
  .page :global(select:disabled) {
    opacity: 0.5;
  }

  .page :global(input[aria-invalid='true']) {
    border-color: rgb(232 144 122 / 70%);
  }

  .page :global(input:focus-visible),
  .page :global(select:focus-visible),
  .page :global(button:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }

  .page :global(input.wide) {
    width: min(22rem, 100%);
  }

  .page :global(input.number) {
    width: 6.5rem;
    font-variant-numeric: tabular-nums;
  }

  .page :global(.unit) {
    color: var(--text-muted);
    font-size: 0.85rem;
  }

  .page :global(label.inline) {
    display: inline-flex;
    gap: 0.4rem;
    align-items: center;
    color: var(--text-muted);
    font-size: 0.85rem;
    cursor: pointer;
  }

  .page :global(.card button:not([role='switch'])) {
    padding: 0.4rem 0.85rem;
    border: 1px solid var(--line);
    border-radius: 0.45rem;
    background: var(--line);
    color: var(--text);
    font: inherit;
    font-size: 0.85rem;
    cursor: pointer;
  }

  .page :global(.card button:not([role='switch']):hover:not(:disabled)) {
    background: var(--line);
  }

  .page :global(.card button:disabled) {
    cursor: default;
    opacity: 0.5;
  }

  .page :global(.card button.primary) {
    border-color: transparent;
    background: var(--accent);
    color: #171719;
  }

  .page :global(.card button.primary:hover:not(:disabled)) {
    background: #f1f1f3;
  }

  .page :global(.card button.danger) {
    border-color: transparent;
    background: #c9634b;
    color: #fff;
  }

  .page :global(.card button.danger-quiet) {
    color: var(--error);
  }

  .page :global(.note) {
    margin: 0.5rem 0 0;
    color: var(--text-muted);
    font-size: 0.85rem;
  }

  .page :global(code) {
    font-family: ui-monospace, 'Cascadia Mono', Consolas, monospace;
    font-size: 0.85em;
  }

  .page {
    background: transparent;
    padding: 8px var(--edge) 40px;
  }
  h2 {
    margin: 0;
    font-size: clamp(30px, 2.65vw, 40px);
  }
  .layout {
    grid-template-columns: 242px minmax(0, 1fr);
    gap: 24px;
  }
  .layout,
  header {
    max-width: 1080px;
  }
  header {
    margin-bottom: 22px;
  }
  nav {
    padding: 8px;
    max-height: calc(100vh - 130px);
    overflow: auto;
  }
  nav button {
    display: flex;
    align-items: center;
    gap: 11px;
    min-height: 44px;
    padding: 0 13px;
    font: var(--control-font);
    font-weight: 490;
    border-radius: 18px;
    letter-spacing: -0.012em;
    color: var(--secondary);
  }
  nav button:hover {
    background: var(--surface-control);
  }
  nav button.active {
    background: var(--glass);
    box-shadow: var(--rim);
    font-weight: 600;
    color: var(--text);
  }
  .symbol {
    stroke: currentColor;
    fill: none;
    stroke-linecap: round;
    stroke-linejoin: round;
    stroke-width: 1.8;
    width: 20px;
    height: 20px;
    flex: none;
  }
  .page :global(.card) {
    border-radius: 24px;
    padding: 22px 26px 12px;
    background: var(--panel);
    border-color: var(--surface-control);
    overflow-wrap: anywhere;
  }
  .page :global(.card h3) {
    font-size: 23px;
    font-weight: 650;
    letter-spacing: -0.032em;
    margin-bottom: 12px;
  }
  .page :global(.card h4) {
    font-size: 15px;
    font-weight: 600;
    text-transform: none;
    letter-spacing: -0.015em;
    color: var(--text);
  }
  .page :global(.card .note) {
    font-size: 14px;
    line-height: 1.45;
  }
  .page :global(.card select) {
    max-width: min(270px, 30vw);
  }
  @media (max-width: 1080px) {
    .layout {
      gap: 16px;
      grid-template-columns: 232px minmax(0, 1fr);
    }
    .page :global(.card) {
      padding: 20px 20px 10px;
    }
    nav button {
      padding: 0 10px;
    }
  }
</style>
