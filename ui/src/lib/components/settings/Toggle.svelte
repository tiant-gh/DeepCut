<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
<script lang="ts">
  /* An on/off switch. Labelled by a <label for={id}> in the surrounding Field. */
  interface Props {
    id: string;
    checked: boolean;
    disabled?: boolean;
    describedby?: string;
    onchange: (checked: boolean) => void;
  }

  let { id, checked, disabled = false, describedby, onchange }: Props = $props();
</script>

<!-- svelte-ignore a11y_consider_explicit_label (named by the <label for={id}> around it) -->
<button
  {id}
  type="button"
  role="switch"
  class="switch"
  aria-checked={checked}
  aria-describedby={describedby}
  {disabled}
  onclick={() => {
    onchange(!checked);
  }}
>
  <span class="thumb" aria-hidden="true"></span>
</button>

<style>
  .switch {
    position: relative;
    display: flex;
    align-items: center;
    width: 54px;
    height: 42px;
    padding: 0 4px;
    border: 0;
    background: transparent;
    border-radius: 24px;
    cursor: pointer;
  }
  .switch:before {
    content: '';
    position: absolute;
    inset: 6px 0;
    background: #626268;
    border-radius: 99px;
    box-shadow: var(--rim);
  }
  .thumb {
    width: 26px;
    height: 22px;
    position: relative;
    border-radius: 20px;
    background: linear-gradient(#fff, #eeeef1);
    box-shadow: 0 2px 6px #0005;
  }
  .switch[aria-checked='true']:before {
    background: #37ac68;
  }
  .switch[aria-checked='true'] .thumb {
    transform: translateX(20px);
  }
  .switch:disabled {
    cursor: default;
    opacity: 0.45;
  }
  @media (prefers-reduced-motion: no-preference) {
    .thumb,
    .switch:before {
      transition:
        transform 195ms cubic-bezier(0.2, 0.8, 0.3, 1),
        background-color 180ms;
    }
  }
</style>
