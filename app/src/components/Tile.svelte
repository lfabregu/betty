<script lang="ts">
  import Thumb from './Thumb.svelte';
  import { session, include, type Tile } from '../lib/session.svelte';
  import { t } from '../lib/i18n.svelte';
  import { strip as frames, STRIP } from '../lib/player';

  let { tile, label, onpick }: { tile: Tile; label: string; onpick: (e: MouseEvent) => void } = $props();

  const selected = $derived(session.selected.has(tile.key));

  // Video tiles: moving the pointer across shows the rush from start to end.
  let box: HTMLDivElement;
  let strip = $state<{ src: string; aspect: number } | null>(null);
  let pos = $state(-1);
  let timer = 0;
  function enter() {
    if (tile.kind !== 'video' || strip) return;
    timer = window.setTimeout(() => {
      frames(tile.key).then((src) => {
        const img = new Image();
        img.onload = () => (strip = { src, aspect: img.naturalWidth / STRIP / img.naturalHeight });
        img.src = src;
      }, () => {});
    }, 120);
  }
  function move(e: PointerEvent) {
    if (tile.kind !== 'video') return;
    const r = box.getBoundingClientRect();
    pos = Math.max(0, Math.min(0.999, (e.clientX - r.left) / r.width));
  }
  function leave() {
    clearTimeout(timer);
    pos = -1;
  }
  // The frame fits the tile like the thumbnail does.
  const fit = $derived.by(() => {
    if (!strip || !box) return '';
    const w = box.clientWidth, h = box.clientHeight;
    const [fw, fh] = w / h > strip.aspect ? [h * strip.aspect, h] : [w, w / strip.aspect];
    const i = Math.floor(pos * STRIP);
    return `width:${fw}px;height:${fh}px;background-image:url(${strip.src});background-size:${STRIP * 100}% 100%;background-position:${(i / (STRIP - 1)) * 100}% 0`;
  });

  // Dragging a tile drags the whole selection (or just this tile).
  function dragstart(e: DragEvent) {
    if (!selected) session.selected = new Set([tile.key]);
    e.dataTransfer?.setData('text/plain', 'betty-files');
    if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move';
  }
</script>

<div
  class="tile"
  class:selected
  class:excluded={tile.excluded}
  role="button"
  tabindex="-1"
  draggable="true"
  ondragstart={dragstart}
  onclick={onpick}
  onkeydown={() => {}}
>
  <div class="img" bind:this={box} onpointerenter={enter} onpointermove={move} onpointerleave={leave} role="presentation">
    <Thumb key={tile.key} kind={tile.kind} size={360} />
    {#if strip && pos >= 0}
      <div class="scrub"><div style={fit}></div></div>
      <div class="head" style:left="{pos * 100}%"></div>
    {/if}
    <span class="badge">{tile.badge}</span>
    {#if tile.moment}<span class="moment">{tile.moment}</span>{/if}
    <button
      class="check"
      class:on={!tile.excluded}
      title={tile.excluded ? t('sel.include') : t('sel.exclude')}
      aria-label={tile.excluded ? t('sel.include') : t('sel.exclude')}
      onclick={(e) => {
        e.stopPropagation();
        include([tile.key], tile.excluded);
      }}
    >
      {#if !tile.excluded}<svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.8"><path d="M2 5.2l2 2 4-4.4"/></svg>{/if}
    </button>
  </div>
  <span class="label">{label}</span>
</div>

<style>
  .tile { display: flex; flex-direction: column; gap: 5px; min-width: 0; cursor: default; }
  .img {
    position: relative; aspect-ratio: 3 / 2; border-radius: 6px; overflow: hidden;
    box-shadow: 0 0 0 1px #2c2c2c;
  }
  .selected .img { box-shadow: 0 0 0 2px #4a8cff; }
  .excluded .img { opacity: 0.35; }
  .excluded .label { text-decoration: line-through; color: var(--text-muted); }
  .scrub { position: absolute; inset: 0; display: grid; place-items: center; background: #1b1b1b; pointer-events: none; }
  .head { position: absolute; top: 0; bottom: 0; width: 1.5px; background: var(--accent); pointer-events: none; }
  .badge {
    position: absolute; left: 5px; bottom: 5px; padding: 1px 5px; border-radius: 4px;
    background: rgba(0, 0, 0, 0.65); font-size: 10px; font-weight: 600; color: #ddd;
  }
  .moment {
    position: absolute; right: 5px; bottom: 5px; padding: 1px 6px; border-radius: 4px; max-width: 60%;
    background: rgba(77, 61, 94, 0.9); font-size: 10px; color: #dccbf0;
    overflow: hidden; text-overflow: ellipsis; white-space: nowrap;
  }
  .check {
    position: absolute; top: 5px; right: 5px; width: 18px; height: 18px; padding: 0;
    display: grid; place-items: center; border-radius: 5px;
    border: 1.5px solid rgba(255, 255, 255, 0.7); background: rgba(0, 0, 0, 0.35); color: #fff;
    opacity: 0; transition: opacity 0.1s;
  }
  .check.on { background: var(--accent); border-color: var(--accent); }
  .tile:hover .check, .selected .check, .excluded .check { opacity: 1; }
  .excluded .check { opacity: 1; }
  .label { font-size: 11px; color: #bdbdbd; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
