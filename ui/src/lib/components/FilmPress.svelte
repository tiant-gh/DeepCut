<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
<script lang="ts">
  import { openLink } from '../ipc';
  import { press, readPress, safeArticle, type Publication, type Article } from '../press';
  let {
    active,
    refresh,
    find,
  }: { active: boolean; refresh: number; find: (title: string) => void } = $props();
  const sources = Object.keys(press) as Publication[];
  let issues = $state.raw<Partial<Record<Publication, Article[]>>>({});
  let last = 0,
    expanded = $state(false),
    failed = $state('');
  const date = new Intl.DateTimeFormat(undefined, { month: 'short', day: 'numeric' });
  const items = $derived(
    Array.from({ length: expanded ? 5 : 1 }, (_, n) => sources.map((p) => issues[p]?.[n]))
      .flat()
      .filter((v): v is Article => !!v),
  );
  $effect(() => {
    if (!active) return;
    const force = refresh !== last;
    last = refresh;
    let current = true;
    const load = (force: boolean) => {
      for (const publisher of sources)
        void readPress(publisher, force).then((data) => {
          if (current && data) issues = { ...issues, [publisher]: data.items };
        });
    };
    load(force);
    const timer = setInterval(() => {
      load(false);
    }, 3600000);
    return () => {
      clearInterval(timer);
      current = false;
    };
  });
  async function open(a: Article) {
    failed = '';
    if (!safeArticle(a.url, a.publisher)) return;
    try {
      await openLink(a.url);
    } catch {
      failed = 'Couldn’t open your browser.';
    }
  }
</script>

{#if items.length}
  <section aria-label="Reviews & Reads">
    <header>
      <h2>Reviews &amp; Reads</h2>
      <button
        aria-expanded={expanded}
        onclick={() => {
          expanded = !expanded;
        }}
        >{expanded ? 'Show less' : 'More stories'}
        <span aria-hidden="true">{expanded ? '−' : '+'}</span></button
      >
    </header>
    <div class="stories">
      {#each items as item (item.url)}
        <article>
          <div class="source">
            {press[item.publisher][0]} <span>{date.format(item.published)}</span>
          </div>
          <a
            href={item.url}
            onclick={(event) => {
              event.preventDefault();
              void open(item);
            }}
          >
            <h3>{item.headline}</h3>
            {#if item.preview}<p>{item.preview}</p>{/if}
          </a>
          <div class="foot">
            <span>{item.byline}</span>
            {#if item.film}<button
                title={'Find ' + item.film}
                onclick={() => {
                  find(item.film);
                }}>Find film</button
              >{/if}
            <button
              class="out"
              aria-label={'Read ' + item.headline}
              title="Open article in browser"
              onclick={() => void open(item)}
            >
              <svg viewBox="0 0 20 20"><path d="M5 15 15 5M6 5h9v9" /></svg>
            </button>
          </div>
        </article>
      {/each}
    </div>
    {#if failed}<p role="status">{failed}</p>{/if}
  </section>
{/if}

<style>
  section {
    margin: 0 0 28px;
  }
  header,
  .foot,
  .source,
  button {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  header,
  .source {
    justify-content: space-between;
  }
  header {
    margin-bottom: 13px;
  }
  h2 {
    margin: 0;
    font-size: clamp(20px, 1.73vw, 28px);
    letter-spacing: -0.038em;
  }
  .stories {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 15px;
  }
  article {
    display: flex;
    flex-direction: column;
    position: relative;
    border: 1px solid var(--line);
    border-radius: 18px;
    background: var(--panel);
    padding: 19px 19px 12px;
    min-width: 0;
  }
  article:hover {
    background-color: var(--panel);
  }
  .source {
    font-size: 13px;
    font-weight: 630;
    letter-spacing: -0.015em;
  }
  .source span,
  .foot span {
    font-weight: 450;
    color: var(--text-muted);
    font-size: 12px;
  }
  .foot span {
    margin-right: auto;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  a {
    color: inherit;
    text-decoration: none;
    flex: 1;
  }
  a:after {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: 18px;
  }
  h3,
  p {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  h3 {
    font:
      600 clamp(19px, 1.5vw, 25px)/1.17 'New York',
      Georgia,
      serif;
    letter-spacing: -0.027em;
    margin: 17px 0 9px;
    -webkit-line-clamp: 3;
    line-clamp: 3;
  }
  p {
    font-size: 14px;
    line-height: 1.4;
    color: var(--text-muted);
    -webkit-line-clamp: 3;
    line-clamp: 3;
    margin: 0 0 13px;
  }
  button {
    font: inherit;
    color: var(--secondary);
    background: none;
    border: 0;
    padding: 6px 0;
    cursor: pointer;
    font-size: 14px;
  }
  .foot button {
    position: relative;
    flex: none;
    font-size: 13px;
  }
  button:hover {
    color: var(--text);
    text-decoration: underline;
  }
  .out {
    justify-content: center;
    width: 30px;
    height: 30px;
    border-radius: 50%;
    background: var(--surface-control);
  }
  svg {
    width: 17px;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
    fill: none;
  }
  @media (max-width: 1140px) {
    .stories {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
</style>
