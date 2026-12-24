<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
<script lang="ts">
  import type { Settings } from '../../ipc';
  import Field from './Field.svelte';
  import RateField from './RateField.svelte';
  import Toggle from './Toggle.svelte';

  interface Props {
    settings: Settings;
    errors: Record<string, string>;
    update: (path: string, value: unknown) => void;
  }

  let { settings, errors, update }: Props = $props();

  const b = $derived(settings.bandwidth);
</script>

<section class="card" aria-labelledby="bandwidth-title">
  <h3 id="bandwidth-title">Bandwidth &amp; sharing</h3>
  <Field
    id="bandwidth-keep-sharing"
    label="Keep sharing after download"
    path="bandwidth.keepSharingAfterDownload"
    help="DeepCut shares while downloading. Turn this on to keep sharing completed downloads, including those already in your Library."
  >
    <Toggle
      id="bandwidth-keep-sharing"
      checked={b.keepSharingAfterDownload}
      describedby="bandwidth-keep-sharing-help"
      onchange={(v) => {
        update('bandwidth.keepSharingAfterDownload', v);
      }}
    />
  </Field>
  <RateField
    id="bandwidth-down"
    label="Download limit"
    path="bandwidth.downloadLimitKib"
    kib={b.downloadLimitKib}
    error={errors['bandwidth.downloadLimitKib']}
    {update}
  />
  <RateField
    id="bandwidth-up"
    label="Upload limit"
    path="bandwidth.uploadLimitKib"
    kib={b.uploadLimitKib}
    error={errors['bandwidth.uploadLimitKib']}
    {update}
  />
  <Field
    id="bandwidth-peers"
    label="Peer limit per torrent"
    path="bandwidth.peerLimit"
    help="More peers can be faster but use more connections (5–500)."
    error={errors['bandwidth.peerLimit']}
  >
    <input
      id="bandwidth-peers"
      class="number"
      type="number"
      min="5"
      max="500"
      step="1"
      value={b.peerLimit}
      aria-describedby="bandwidth-peers-help"
      aria-invalid={errors['bandwidth.peerLimit'] !== undefined}
      oninput={(e: Event) => {
        update('bandwidth.peerLimit', (e.currentTarget as HTMLInputElement).valueAsNumber);
      }}
    />
  </Field>
  <Field
    id="bandwidth-downloads"
    label="Simultaneous downloads"
    path="bandwidth.maxDownloads"
    help="0 downloads everything in Library at once (0–100). The video you watch always comes first."
    error={errors['bandwidth.maxDownloads']}
  >
    <input
      id="bandwidth-downloads"
      class="number"
      type="number"
      min="0"
      max="100"
      step="1"
      value={b.maxDownloads}
      aria-describedby="bandwidth-downloads-help"
      aria-invalid={errors['bandwidth.maxDownloads'] !== undefined}
      oninput={(e: Event) => {
        update('bandwidth.maxDownloads', (e.currentTarget as HTMLInputElement).valueAsNumber);
      }}
    />
  </Field>
</section>
