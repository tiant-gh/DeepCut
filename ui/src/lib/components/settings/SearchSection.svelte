<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
<script lang="ts">
  import { shelf, usePosters } from '../../shelf.svelte';
  import SecretField from './SecretField.svelte';
  import type { SecretStatus, Settings } from '../../ipc';
  import Field from './Field.svelte';
  import Toggle from './Toggle.svelte';

  interface Props {
    settings: Settings;
    secrets: SecretStatus | null;
    onSecrets: (status: SecretStatus) => void;
    errors: Record<string, string>;
    update: (path: string, value: unknown) => void;
  }

  let { settings, errors, update, secrets, onSecrets }: Props = $props();

  const s = $derived(settings.search);
</script>

<section class="card" aria-labelledby="search-title">
  <h3 id="search-title">Search &amp; Library</h3>
  <Field
    id="search-posters"
    label="Find covers online"
    path="posters"
    help="Look up posters on IMDb, Cinemeta and Wikipedia. DeepCut saves covers on this device and skips titles marked as adult."
  >
    <Toggle
      id="search-posters"
      checked={shelf.posters}
      describedby="search-posters-help"
      onchange={usePosters}
    />
  </Field>
  <p class="note">
    Discovery uses IMDb and Cinemeta for title details, and Wikidata to match Douban and Rotten
    Tomatoes scores where available.
  </p>
  <h4>Sources</h4>
  <Field
    id="search-emberglow"
    label="Emberglow"
    path="search.sources.emberglow"
    help="Search public torrent indexes through search.emberglow.tech."
  >
    <Toggle
      id="search-emberglow"
      checked={s.sources.emberglow}
      describedby="search-emberglow-help"
      onchange={(v) => {
        update('search.sources.emberglow', v);
      }}
    />
  </Field>
  <Field
    id="search-ia"
    label="Internet Archive"
    path="search.sources.internetArchive"
    help="Search films and audio that offer a torrent on archive.org. Your search terms go to the Archive when enabled."
  >
    <Toggle
      id="search-ia"
      checked={s.sources.internetArchive}
      onchange={(v) => {
        update('search.sources.internetArchive', v);
      }}
    />
  </Field>
  <Field
    id="search-jackett"
    label="Local Jackett"
    path="search.sources.jackett"
    help="Include magnets and info hashes from your Jackett indexers at 127.0.0.1:9117. Jackett uses its own network settings."
  >
    <Toggle
      id="search-jackett"
      checked={s.sources.jackett}
      onchange={(v) => {
        update('search.sources.jackett', v);
      }}
    />
  </Field>
  {#if s.sources.jackett}
    <Field
      id="jackett-key"
      label="Jackett API key"
      path="search.sources.jackett"
      help="Copy the key from your Jackett dashboard. DeepCut stores it in the system keychain."
    >
      <SecretField
        id="jackett-key"
        secret="jackettApiKey"
        isSet={secrets?.jackettApiKey ?? false}
        available={secrets?.storeAvailable ?? false}
        onStatus={onSecrets}
      />
    </Field>
  {/if}
  {#if !(s.sources.emberglow || s.sources.jackett || s.sources.internetArchive)}
    <p role="status">Enable a source to search. You can still open links and torrent files.</p>
  {/if}
  <h4>Results</h4>
  <Field
    id="search-open"
    label="Openly licensed only"
    path="search.openLicenseOnly"
    help="Show only results with a known open license, such as Creative Commons."
  >
    <Toggle
      id="search-open"
      checked={s.openLicenseOnly}
      describedby="search-open-help"
      onchange={(v) => {
        update('search.openLicenseOnly', v);
      }}
    />
  </Field>
  <Field
    id="search-preload"
    label="Preload the best result"
    path="search.preloadTopResult"
    help="Starts loading the first minutes of the top result in the background so it plays at once. Nothing is uploaded unless you play it."
  >
    <Toggle
      id="search-preload"
      checked={s.preloadTopResult}
      describedby="search-preload-help"
      onchange={(v) => {
        update('search.preloadTopResult', v);
      }}
    />
  </Field>
  <Field
    id="search-count"
    label="Results per search"
    path="search.resultsPerSearch"
    error={errors['search.resultsPerSearch']}
  >
    <input
      id="search-count"
      class="number"
      type="number"
      min="10"
      max="500"
      step="10"
      value={s.resultsPerSearch}
      aria-invalid={errors['search.resultsPerSearch'] !== undefined}
      oninput={(e: Event) => {
        update('search.resultsPerSearch', (e.currentTarget as HTMLInputElement).valueAsNumber);
      }}
    />
  </Field>
</section>
