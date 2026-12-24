<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
<script lang="ts">
  let { provider }: { provider: 'IMDb' | 'Douban' | 'Rotten Tomatoes' } = $props();
</script>

{#if provider === 'IMDb'}
  <svg role="img" aria-label={provider} viewBox="0 0 43 21">
    <path
      fill-rule="evenodd"
      d="M4 0H39Q43 0 43 4V17Q43 21 39 21H4Q0 21 0 17V4Q0 0 4 0Z
      M4 4H7.6V17H4Z
      M9 4H13.5L15 11L16.5 4H21V17H18V8.5L16.3 17H13.7L12 8.5V17H9Z
      M22.5 4H26.6Q31 4 31 7.6V13.4Q31 17 26.6 17H22.5Z
      M26 6.5V14.5H26.5Q27.6 14.5 27.6 13V8Q27.6 6.5 26.5 6.5Z
      M32.3 4H35.5V7.7C37.6 6.1 40 7.2 40 9.4V14.4C40 17.2 37.6 17.8 35.4 16.3V17H32.3Z
      M35.5 10V14Q36.2 15.6 36.9 14V10Q36.2 8.4 35.5 10Z"
    />
  </svg>
{:else if provider === 'Douban'}
  <svg role="img" aria-label={provider} viewBox="0 0 24 24">
    <path
      fill-rule="evenodd"
      d="M6 0H18Q24 0 24 6V18Q24 24 18 24H6Q0 24 0 18V6Q0 0 6 0Z
      M4 4H20V6H4Z M5.2 7.6H18.8V14H5.2Z M7.6 9.5V12H16.4V9.5Z
      M6 15H8.6L10 18H14L15.4 15H18L16.5 18H20.5V20H3.5V18H7.5Z"
    />
  </svg>
{:else}
  <svg role="img" aria-label={provider} viewBox="0 0 24 24">
    <path
      d="M11.2 4.7Q10 2.4 11.7.2L14 .9Q12.2 2.7 12.8 4.6Q15.5 2.4 19.1 3.4L15 5.5Q17.6 5.9 19 8.2Q15.1 6.8 13.1 7.4Q12.5 9.2 10.4 10.2L10.7 7.2Q7.8 6.6 5 8.2Q6.2 6.1 9 5.6L5.6 3.3Q8.4 2.9 11.2 4.7Z"
    />
    <path
      fill-rule="evenodd"
      d="M5.9 5.6Q2.9 7.2 2.8 10.8Q6.5 8.6 9.1 8.6L8.8 12.1Q12.4 11.7 14.1 8.7Q17.6 8.7 21.1 10.8Q20.7 7.3 18 5.6C21.2 6.3 23.5 9.6 23.5 13.2C23.5 19 18.6 23.1 12 23.1C5.5 23.1.5 19 .5 13.2Q.5 7.8 5.9 5.6Z
      M3.3 13.6C3.4 12.2 5 12.2 5.2 13.4Q5.5 16.5 8 18.3C8.9 19.2 8.1 20.1 7 19.5Q3.5 17.6 3.3 13.6Z"
    />
  </svg>
{/if}

<style>
  svg {
    display: block;
    height: 1.1em;
    width: auto;
    flex: none;
    fill: currentColor;
    stroke: none;
    opacity: 0.9;
  }
</style>
