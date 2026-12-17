<script lang="ts">
  import { thumb } from '../lib/thumbs';

  let { key, size = 320, kind = 'photo' }: { key: string; size?: number; kind?: string } = $props();

  let el: HTMLDivElement;
  let src = $state('');
  let failed = $state(false);

  // Load only once on screen.
  $effect(() => {
    const k = key;
    src = '';
    failed = false;
    const io = new IntersectionObserver(
      (entries) => {
        if (!entries.some((e) => e.isIntersecting)) return;
        io.disconnect();
        thumb(k, size).then((s) => k === key && (src = s), () => (failed = true));
      },
      { rootMargin: '300px' },
    );
    io.observe(el);
    return () => io.disconnect();
  });
</script>

<div class="thumb {kind}" bind:this={el}>
  {#if src}
    <img {src} alt="" draggable="false" />
  {:else if failed || kind === 'audio'}
    <svg width="22" height="22" viewBox="0 0 22 22" fill="none" stroke="currentColor" stroke-width="1.4" aria-hidden="true">
      {#if kind === 'audio'}<path d="M3 11h2M7 7v8M11 4v14M15 8v6M19 10v2"/>{:else}<rect x="3" y="5" width="16" height="12" rx="2"/><circle cx="8" cy="10" r="1.5"/><path d="M19 15l-5-4-7 6"/>{/if}
    </svg>
  {/if}
</div>

<style>
  .thumb {
    width: 100%; height: 100%; display: grid; place-items: center; overflow: hidden;
    background: #1b1b1b; color: #555;
  }
  .thumb.audio { background: #232a24; color: #7fcf9f; }
  img { width: 100%; height: 100%; object-fit: contain; }
</style>
