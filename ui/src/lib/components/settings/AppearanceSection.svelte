<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
<script lang="ts">
  import {
    appearance,
    backgroundDefaults,
    changeBackground,
    changeTheme,
  } from '../../shelf.svelte';
  const modes = ['light', 'dark'] as const;
  const palette = [
    { name: 'Default', ...backgroundDefaults },
    { name: 'Slate', light: '#dce6f0', dark: '#1b2735' },
    { name: 'Sage', light: '#e0e9e2', dark: '#1a2c29' },
    { name: 'Sand', light: '#f1e8db', dark: '#302820' },
    { name: 'Rose', light: '#f1e1df', dark: '#352329' },
    { name: 'Iris', light: '#e7e4f2', dark: '#29263a' },
  ];
  const mode = $derived(appearance.theme);
  const chosen = $derived(appearance.colors[mode]);
  const current = $derived(chosen || backgroundDefaults[mode]);
  const preset = $derived(palette.find((tone) => tone[mode] === current));
</script>

<section class="card" aria-labelledby="appearance-title">
  <h3 id="appearance-title">Appearance</h3>
  <div class="choices" role="group" aria-label="Color scheme">
    {#each modes as scheme (scheme)}
      <button
        class="choice"
        aria-pressed={appearance.theme === scheme}
        onclick={() => {
          changeTheme(scheme);
        }}
      >
        <span
          class="sample"
          class:light={scheme === 'light'}
          aria-hidden="true"
          style:background-color={appearance.colors[scheme] || backgroundDefaults[scheme]}
        >
          <span class="bar"><img src="/marks/slant.svg" alt="" /><i></i><i></i></span>
          <span class="banner"><i></i><i></i><i></i></span>
          <span class="shelf"><i></i><i></i><i></i><i></i><i></i></span>
        </span>
        <span class="caption"
          >{scheme === 'light' ? 'Light' : 'Dark'}
          {#if appearance.theme === scheme}
            <svg class="check" viewBox="0 0 20 20" aria-hidden="true"
              ><circle cx="10" cy="10" r="10" /><path d="m5.5 10 3 3 6-6" /></svg
            >
          {/if}
        </span>
      </button>
    {/each}
  </div>
  <div class="background">
    <div>
      <strong>Background color</strong>
      <p>{preset?.name ?? current.toUpperCase()}</p>
    </div>
    <div class="swatches" role="group" aria-label="Background colors">
      {#each palette as tone (tone.name)}
        <button
          class="tone"
          aria-label={tone.name}
          title={tone.name}
          aria-pressed={current === tone[mode]}
          onclick={() => {
            changeBackground(tone[mode]);
          }}
        >
          <span style:background-color={tone[mode]}></span>
        </button>
      {/each}
    </div>
    <label class="custom" class:selected={!preset}>
      <span class="chip" style:background-color={current}></span>
      Custom…
      <input
        type="color"
        aria-label="Background color"
        value={current}
        onchange={(event) => {
          changeBackground(event.currentTarget.value);
        }}
      />
    </label>
    <button
      class="reset"
      disabled={!chosen}
      onclick={() => {
        changeBackground('');
      }}>Reset</button
    >
  </div>
</section>

<style>
  .choices {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 22px;
    margin: 22px 2px 20px;
  }
  :global(#app .page .card) .choices button.choice {
    display: grid;
    grid-template-columns: 1fr;
    border-radius: 15px;
    background: none;
    height: auto;
    padding: 0;
    gap: 12px;
    box-shadow: none;
    filter: none;
  }
  .sample {
    position: relative;
    isolation: isolate;
    display: grid;
    grid-template-rows: 13% 53% 1fr;
    gap: 8%;
    overflow: hidden;
    height: clamp(112px, 12vw, 174px);
    padding: 5% 6% 0;
    color: white;
    background: #171719;
    box-shadow: 0 0 0 1px #8883;
    border-radius: 15px;
  }
  .sample.light {
    color: #151517;
    background: #f7f7f9;
  }
  .sample.light .bar img {
    filter: invert(1);
  }
  .choice:hover .sample {
    box-shadow: 0 0 0 1px var(--text-muted);
  }
  .choice[aria-pressed='true'] .sample {
    outline: 2px solid var(--text);
    outline-offset: 3px;
  }
  .bar,
  .shelf,
  .caption,
  .background,
  .swatches,
  .custom {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .bar {
    justify-content: space-between;
  }
  .bar img {
    width: 21%;
    max-height: 100%;
  }
  .bar i {
    width: 25%;
    height: 86%;
  }
  .bar i:last-child {
    width: 13%;
    margin-left: 8%;
  }
  i {
    display: block;
    background: currentColor;
    opacity: 0.15;
    border-radius: 999px;
  }
  .banner {
    background: linear-gradient(115deg, #202022, #505055 56%, #98989d);
    border-radius: 9px;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 9%;
    padding-left: 6%;
    color: white;
  }
  .banner i {
    opacity: 0.88;
    width: 31%;
    height: 11%;
  }
  .banner i:nth-child(2) {
    opacity: 0.46;
    width: 43%;
    height: 5%;
  }
  .banner i:last-child {
    width: 15%;
    height: 18%;
    margin-top: 1.5%;
  }
  .shelf i {
    flex: 1;
    height: 100%;
    border-radius: 6px 6px 0 0;
    opacity: 0.19;
  }
  .shelf i:nth-child(even) {
    opacity: 0.33;
  }
  .shelf i:nth-child(3) {
    opacity: 0.26;
  }
  .caption {
    justify-content: center;
    min-height: 22px;
    font-size: 14px;
  }
  .check {
    width: 17px;
    fill: currentColor;
  }
  .check path {
    stroke: var(--bg);
    fill: none;
    stroke-width: 1.8;
    stroke-linejoin: round;
    stroke-linecap: round;
  }
  .background {
    border-top: 1px solid var(--line);
    padding: 21px 0 11px;
    gap: 15px;
    flex-wrap: wrap;
  }
  .background > div:first-child {
    margin-right: auto;
  }
  .swatches {
    gap: 2px;
  }
  :global(#app .page .card) button.tone {
    height: 40px;
    width: 40px;
    padding: 4px;
    box-shadow: none;
    background: transparent;
    filter: none;
    backdrop-filter: none;
  }
  .tone span,
  .chip {
    width: 30px;
    height: 30px;
    border-radius: 50%;
    box-shadow: inset 0 0 0 1px #80808868;
  }
  .tone:hover span {
    outline: 1px solid var(--text-muted);
    outline-offset: 2px;
  }
  .tone[aria-pressed='true'] span,
  .custom.selected .chip {
    outline: 2px solid var(--text);
    outline-offset: 2px;
  }
  .custom {
    position: relative;
    min-height: var(--control);
    padding: 0 15px;
    gap: 10px;
    font: var(--control-font);
    background: var(--glass);
    box-shadow: var(--rim);
    border-radius: var(--pill);
  }
  .chip {
    width: 18px;
    height: 18px;
  }
  .custom:hover {
    background: var(--hover);
  }
  .custom:focus-within {
    outline: 2px solid var(--focus);
    outline-offset: 3px;
  }
  .custom input {
    position: absolute;
    opacity: 0;
    width: 100%;
    height: 100%;
    inset: 0;
    margin: 0;
    padding: 0;
    cursor: pointer;
  }
  strong {
    font-size: 15px;
    font-weight: 580;
  }
  p {
    margin: 4px 0 0;
    font-size: 13px;
    color: var(--text-muted);
  }
  @media (max-width: 1170px) {
    .background > div:first-child {
      flex-basis: 100%;
    }
    .swatches {
      margin-right: auto;
    }
  }
</style>
