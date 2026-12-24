<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
<script lang="ts">
  import { art, describeMedia, mediaKey, type Media } from '../collection';
  import { isListing } from '../discovery';
  import { loadArt, shelf } from '../shelf.svelte';
  let {
    item,
    large = false,
    poster = false,
  }: { item: Media; large?: boolean; poster?: boolean } = $props();
  const meta = $derived(describeMedia(item));
  let loaded = $state<{ key: string; url: string | null }>();
  const frame = $derived(loaded?.key === mediaKey(item) ? loaded.url : null);
  $effect(() => {
    const version = shelf.revision;
    const target = item;
    if (isListing(target)) return;

    let active = true;
    void loadArt(target).then((url) => {
      if (active && version === shelf.revision) loaded = { key: mediaKey(target), url };
    });
    return () => {
      active = false;
    };
  });
  const url = $derived(
    isListing(item)
      ? shelf.posters
        ? item.details?.poster
        : null
      : (frame ?? (meta.pick ? art(meta.pick, poster) : null)),
  );
  const hue = $derived(
    Array.from(meta.title).reduce((n, c) => (n * 31 + c.charCodeAt(0)) % 360, 0),
  );
</script>

<div class="art" class:large style:--tone={String(hue) + 'deg'} aria-hidden="true">
  {#if url}
    {#if (frame || isListing(item)) && large}
      <div class="matte" style:background-image={'url(' + url + ')'}></div>
      <div class="inset">
        <img src={url} alt="" />
      </div>
    {:else}
      <img
        style:object-position={poster
          ? 'center'
          : meta.pick?.slug === 'bunny'
            ? '86% center'
            : meta.pick?.slug === 'elephants'
              ? '88% center'
              : '62% center'}
        src={url}
        alt=""
        loading={large ? 'eager' : 'lazy'}
      />
    {/if}
  {:else}
    <div class="wash"></div>
    <div class="treatment">{isListing(item) ? item.title : meta.title}</div>
  {/if}
</div>

<style>
  .art,
  .wash,
  .art > img {
    width: 100%;
    height: 100%;
    position: absolute;
    inset: 0;
    overflow: hidden;
  }
  .art {
    background: #24242a;
    container-type: inline-size;
  }
  @media (prefers-reduced-motion: no-preference) {
    img,
    .matte {
      animation: reveal 230ms ease-out;
    }
  }
  @keyframes reveal {
    from {
      opacity: 0;
    }
  }
  .art > img {
    object-fit: cover;
  }
  .wash {
    background:
      radial-gradient(ellipse at 80% 20%, #ffebbf66, transparent 50%),
      linear-gradient(33deg, #01040bc4, #27213b00 70%),
      url('/horizon.svg') 85% center/cover;
    filter: hue-rotate(var(--tone)) saturate(0.29);
  }
  .treatment {
    position: absolute;
    inset: 12% 8%;
    display: grid;
    place-items: center;
    text-align: center;
    font-size: clamp(14px, 10cqw, 48px);
    font-weight: 760;
    letter-spacing: -0.055em;
    line-height: 1.07;
    overflow-wrap: anywhere;
    text-shadow: 0 2px 10px #1117;
    overflow: hidden;
  }
  .large .treatment {
    display: none;
  }
  .matte {
    position: absolute;
    inset: -25%;
    filter: blur(48px) brightness(0.52) saturate(0.82);
    background-size: cover;
    background-position: center;
  }
  .inset {
    position: absolute;
    inset: clamp(18px, 9%, 52px) 5% clamp(18px, 9%, 52px) var(--art-left, 5%);
    display: flex;
    justify-content: center;
    align-items: center;
  }
  .inset img {
    flex: none;
    max-width: 100%;
    max-height: 100%;
    border-radius: clamp(7px, 1cqw, 14px);
    box-shadow:
      0 0 0 1px #ffffff20,
      0 8px 24px #0004,
      0 18px 40px #0003;
  }
</style>
