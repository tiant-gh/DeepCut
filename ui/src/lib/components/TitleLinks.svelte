<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
<script lang="ts">
  import { openLink } from '../ipc';
  import { marked } from '../collection';
  import type { TitleInfo } from '../discovery';
  import { ratings } from '../ratings.svelte';
  let { info, title }: { info: TitleInfo | null | undefined; title: string } = $props();
  let failed = $state('');
  const query = $derived((info?.title || title).trim());
  const imdb = $derived(info?.id && /^tt\d{5,12}$/.test(info.id) ? info.id : null);
  const subject = $derived(imdb ? ratings.get(imdb)?.doubanId : null);
  const douban = $derived(subject && /^\d{4,12}$/.test(subject) ? subject : null);
  const links = $derived([
    {
      label: imdb ? 'IMDb' : 'Search IMDb',
      url: imdb
        ? 'https://www.imdb.com/title/' + imdb + '/'
        : 'https://www.imdb.com/find/?s=tt&q=' + encodeURIComponent(query),
    },
    {
      label: douban ? 'Douban' : 'Search Douban',
      url: douban
        ? 'https://movie.douban.com/subject/' + douban + '/'
        : 'https://www.douban.com/search?cat=1002&q=' + encodeURIComponent(query),
    },
  ]);
  async function open(url: string) {
    failed = '';
    try {
      await openLink(url);
    } catch {
      failed = 'Couldn’t open your browser.';
    }
  }
</script>

{#if query && !info?.restricted && !marked(query) && !/https?:|magnet:|[\\/|]|[a-f\d]{32}/i.test(query)}
  <div class="references">
    {#each links as link (link.url)}
      <a
        href={link.url}
        title={link.label + ' · Opens in your browser'}
        onclick={(event) => {
          event.preventDefault();
          void open(link.url);
        }}
      >
        {link.label}<svg aria-hidden="true" viewBox="0 0 16 16"
          ><path d="M4 12l8-8M4.8 4H12v7.2" /></svg
        >
      </a>
    {/each}
    {#if failed}<span role="status">{failed}</span>{/if}
  </div>
{/if}

<style>
  .references {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 16px;
    margin: 8px 0 0;
    color: var(--secondary);
    font-size: 14px;
    font-weight: 560;
  }
  a {
    display: inline-flex;
    gap: 3px;
    align-items: center;
    padding: 6px 0;
    color: inherit;
    text-decoration: none;
  }
  a:hover,
  a:focus-visible {
    color: var(--text);
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  svg {
    width: 15px;
    stroke: currentColor;
    stroke-linecap: round;
    stroke-linejoin: round;
    stroke-width: 1.65;
    fill: none;
  }
</style>
