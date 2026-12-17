<script lang="ts">
  import Tile from './Tile.svelte';
  import SelectionBar from './SelectionBar.svelte';
  import { session, select, tiles, clearOnEmpty } from '../lib/session.svelte';
  import { t } from '../lib/i18n.svelte';

  type Filter = 'all' | 'photo' | 'video' | 'audio';
  let filter = $state<Filter>('all');
  let size = $state(Number(localStorage.getItem('betty.tileSize') ?? 150));
  $effect(() => localStorage.setItem('betty.tileSize', String(size)));

  const all = $derived(tiles(session.files));
  const shown = $derived(filter === 'all' ? all : all.filter((f) => f.kind === filter));
  const order = $derived(shown.map((f) => f.key));
  const count = (k: Filter) => (k === 'all' ? all.length : all.filter((f) => f.kind === k).length);

  function onkeydown(e: KeyboardEvent) {
    if ((e.target as HTMLElement).closest('input, select, textarea')) return;
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'a') {
      e.preventDefault();
      session.selected = new Set(order);
    } else if (e.key === 'Escape') {
      session.selected = new Set();
    } else if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
      const i = order.indexOf(session.focus ?? '');
      const next = order[Math.max(0, Math.min(order.length - 1, i + (e.key === 'ArrowRight' ? 1 : -1)))];
      if (next) select(next, new MouseEvent('click', { shiftKey: e.shiftKey }), order);
    }
  }
</script>

<svelte:window {onkeydown} />

<section class="browser">
  <div class="head">
    <div class="chips">
      {#each ['all', 'photo', 'video', 'audio'] as const as k}
        {#if k === 'all' || count(k)}
          <button class:active={filter === k} onclick={() => (filter = k)}>
            {t(`filter.${k}`)} <span>{count(k)}</span>
          </button>
        {/if}
      {/each}
    </div>
    <span class="spacer"></span>
    <span class="muted hint">{t('browser.hint')}</span>
    <input type="range" min="96" max="320" bind:value={size} aria-label={t('browser.size')} />
  </div>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="grid" style:--tile="{size}px" onclick={clearOnEmpty}>
    {#each shown as tile (tile.key)}
      <Tile {tile} label={tile.name} onpick={(e) => select(tile.key, e, order)} />
    {/each}
  </div>
  <SelectionBar />
</section>

<style>
  .browser { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .head { display: flex; align-items: center; gap: 12px; padding: 10px 14px; border-bottom: 1px solid var(--line); }
  .chips { display: flex; gap: 4px; }
  .chips button {
    padding: 4px 10px; border-radius: 14px; border: 1px solid transparent; background: transparent;
    color: var(--text-muted); font-size: var(--size-small);
  }
  .chips button span { opacity: 0.7; margin-left: 2px; }
  .chips button.active { background: var(--raised-2); color: var(--text-strong); }
  .spacer { flex: 1; }
  .hint { white-space: nowrap; }
  input[type='range'] { width: 110px; }
  .grid {
    flex: 1; overflow: auto; padding: 14px; display: grid; gap: 14px 10px; align-content: start;
    grid-template-columns: repeat(auto-fill, minmax(var(--tile), 1fr));
  }
</style>
