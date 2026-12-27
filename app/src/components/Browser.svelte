<script lang="ts">
  import Tile from './Tile.svelte';
  import SelectionBar from './SelectionBar.svelte';
  import Check from './Check.svelte';
  import { session, select, tiles, clearOnEmpty, toggle, ticked, startDrag } from '../lib/session.svelte';
  import { t } from '../lib/i18n.svelte';
  import { bytes, range } from '../lib/format';
  import { clock, dateTime, day, shootingDay } from '../lib/time';

  type Filter = 'all' | 'photo' | 'video' | 'audio';
  let filter = $state<Filter>('all');
  let size = $state(Number(localStorage.getItem('betty.tileSize') ?? 150));
  $effect(() => localStorage.setItem('betty.tileSize', String(size)));

  let view = $state<'grid' | 'list'>(localStorage.getItem('betty.view') === 'list' ? 'list' : 'grid');
  $effect(() => localStorage.setItem('betty.view', view));

  const all = $derived(tiles(session.files));
  const shown = $derived(filter === 'all' ? all : all.filter((f) => f.kind === filter));

  // Sections: one per shooting day, or one per folder of the card (MixPre
  // bins, DCIM/100_PANA…). A card with several days opens by day; a sound
  // recorder keeps its bins.
  const parent = (k: string) => (k.includes('/') ? k.slice(0, k.lastIndexOf('/')) : '');
  const days = $derived(new Set(all.map((f) => (f.modified === null ? null : shootingDay(f.modified)))).size);
  const folders = $derived(new Set(all.map((f) => parent(f.key))).size);
  let chosen = $state<'day' | 'folder' | null>(null);
  $effect(() => {
    void session.scan;
    chosen = null; // another card, another start
  });
  const by = $derived(chosen ?? (days > 1 && session.scan?.card !== 'audio' ? 'day' : 'folder'));
  type Sort = 'name' | 'camera' | 'time' | 'size';
  let sort = $state<{ by: Sort; up: boolean }>({ by: 'name', up: true });
  const cmp: Record<Sort, (a: (typeof shown)[number], b: (typeof shown)[number]) => number> = {
    name: (a, b) => a.name.localeCompare(b.name, undefined, { numeric: true }),
    camera: (a, b) => (a.camera ?? '').localeCompare(b.camera ?? ''),
    time: (a, b) => (a.modified ?? 0) - (b.modified ?? 0),
    size: (a, b) => a.size - b.size,
  };
  function sortBy(by: Sort) {
    sort = { by, up: sort.by === by ? !sort.up : true };
  }
  const groups = $derived.by(() => {
    const m = new Map<string | number, typeof shown>();
    const c = cmp[sort.by];
    const sorted = [...shown].sort((a, b) => (sort.up ? c(a, b) : c(b, a)) || cmp.name(a, b));
    for (const f of sorted) {
      const p = by === 'folder' ? parent(f.key) : f.modified === null ? '' : shootingDay(f.modified);
      let g = m.get(p);
      if (!g) m.set(p, (g = []));
      g.push(f);
    }
    return [...m]
      .sort(([a], [b]) => (typeof a === 'number' && typeof b === 'number' ? a - b : String(a).localeCompare(String(b), undefined, { numeric: true })))
      .map(([id, files]) => ({ id, name: title(id), files, keys: files.map((f) => f.key), info: info(files) }));
  });
  const title = (id: string | number) => (typeof id === 'number' ? day(id) : by === 'folder' ? id || '/' : t('browser.noDate'));
  /** "14:02 – 18:30 · 84 items · 12.4 GB" */
  function info(files: typeof shown) {
    const r = by === 'day' ? range(files.flatMap((f) => (f.modified === null ? [] : [f.modified]))) : null;
    const size = files.reduce((n, f) => n + f.size, 0);
    return [r && `${clock(r[0])} – ${clock(r[1])}`, t('summary.items', { n: files.length }), bytes(size)].filter(Boolean).join(' · ');
  }
  let closed = $state(new Set<string | number>());
  const order = $derived(groups.flatMap((g) => (closed.has(g.id) ? [] : g.keys)));

  function fold(folder: string | number) {
    const c = new Set(closed);
    if (c.has(folder)) c.delete(folder);
    else c.add(folder);
    closed = c;
  }
  const everything = $derived(shown.map((f) => f.key));
  const count = (k: Filter) => (k === 'all' ? all.length : all.filter((f) => f.kind === k).length);

  function onkeydown(e: KeyboardEvent) {
    if ((e.target as HTMLElement).closest('input, select, textarea')) return;
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'a') {
      e.preventDefault();
      session.selected = new Set(everything);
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
    <Check {...ticked(everything)} label={t('sel.all')} ontoggle={() => toggle(everything)} />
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
    {#if days > 1 || folders > 1}
      <div class="views text">
        {#each ['day', 'folder'] as const as k}
          <button class:on={by === k} onclick={() => (chosen = k)}>{t(`browser.${k}`)}</button>
        {/each}
      </div>
    {/if}
    {#if view === 'grid'}<input type="range" min="96" max="320" bind:value={size} aria-label={t('browser.size')} />{/if}
    <div class="views">
      <button class:on={view === 'grid'} onclick={() => (view = 'grid')} title={t('browser.grid')} aria-label={t('browser.grid')}>
        <svg width="14" height="14" viewBox="0 0 14 14" fill="currentColor"><rect x="1" y="1" width="5" height="5" rx="1"/><rect x="8" y="1" width="5" height="5" rx="1"/><rect x="1" y="8" width="5" height="5" rx="1"/><rect x="8" y="8" width="5" height="5" rx="1"/></svg>
      </button>
      <button class:on={view === 'list'} onclick={() => (view = 'list')} title={t('browser.list')} aria-label={t('browser.list')}>
        <svg width="14" height="14" viewBox="0 0 14 14" fill="currentColor"><rect x="1" y="2" width="12" height="2" rx="1"/><rect x="1" y="6" width="12" height="2" rx="1"/><rect x="1" y="10" width="12" height="2" rx="1"/></svg>
      </button>
    </div>
  </div>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="body" style:--stick={view === 'list' ? '22px' : '-6px'} onclick={clearOnEmpty}>
    {#if view === 'list'}
      <div class="row cols">
        <span></span>
        {#each [['name', 'list.name'], [null, 'list.type'], ['camera', 'meta.camera'], ['time', 'meta.shot'], ['size', 'meta.size'], [null, 'meta.folder']] as const as [by, label]}
          {#if by}
            <button class:num={by === 'size'} class:active={sort.by === by} onclick={() => sortBy(by)}>
              {t(label)}{#if sort.by === by}<span class="arrow">{sort.up ? '▲' : '▼'}</span>{/if}
            </button>
          {:else}<span>{t(label)}</span>{/if}
        {/each}
      </div>
    {/if}
    {#each groups as g (g.id)}
      {#if groups.length > 1}
        <div class="folder">
          <button class="caret" class:shut={closed.has(g.id)} onclick={() => fold(g.id)} aria-label={g.name}>
            <svg width="10" height="10" viewBox="0 0 10 10"><path d="M2 3.5l3 3 3-3" fill="none" stroke="currentColor" stroke-width="1.5"/></svg>
          </button>
          <Check {...ticked(g.keys)} label={t('sel.group', { name: g.name })} ontoggle={() => toggle(g.keys)} />
          <button class="fname" onclick={() => toggle(g.keys)}>{g.name}</button>
          <span class="n">{g.info}</span>
        </div>
      {/if}
      {#if !closed.has(g.id)}
        {#if view === 'grid'}
          <div class="grid" style:--tile="{size}px">
            {#each g.files as tile (tile.key)}
              <Tile {tile} label={tile.name} onpick={(e) => select(tile.key, e, order)} />
            {/each}
          </div>
        {:else}
          <div class="list">
            {#each g.files as f (f.key)}
              <div
                class="row tile"
                class:selected={session.selected.has(f.key)}
                class:focus={session.focus === f.key}
                class:excluded={f.excluded}
                role="button"
                tabindex="-1"
                draggable="true"
                ondragstart={(e) => startDrag(e, f.key)}
                onclick={(e) => select(f.key, e, order)}
              >
                <Check on={session.selected.has(f.key)} label={t('sel.tick')} ontoggle={() => toggle([f.key])} />
                <span class="name">{f.name}</span>
                <span class="badge">{f.badge}</span>
                <span class="cell">{f.camera ?? '—'}</span>
                <span class="cell">{dateTime(f.modified)}</span>
                <span class="cell num">{bytes(f.size)}</span>
                <span class="cell dest">{f.excluded ? '—' : f.dest}</span>
              </div>
            {/each}
          </div>
        {/if}
      {/if}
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
  input[type='range'] { width: 110px; }
  .body { flex: 1; overflow: auto; padding: 6px 14px 14px; }
  .grid {
    display: grid; gap: 14px 10px; align-content: start; padding: 8px 0 12px;
    grid-template-columns: repeat(auto-fill, minmax(var(--tile), 1fr));
  }
  .views { display: flex; gap: 2px; padding: 2px; border-radius: 7px; background: var(--raised); }
  .views button { width: 26px; height: 22px; padding: 0; border: 0; border-radius: 5px; background: none; color: var(--text-muted); display: grid; place-items: center; }
  .views.text button { width: auto; padding: 0 9px; font-size: var(--size-small); }
  .views button.on { background: var(--raised-2); color: var(--text-strong); }
  .folder {
    position: sticky; top: var(--stick, -6px); z-index: 1; display: flex; align-items: center; gap: 8px;
    margin: 0 -14px; padding: 8px 14px 6px; background: var(--panel); font-size: var(--size-small);
  }
  .folder + .folder, .grid + .folder, .list + .folder { border-top: 1px solid var(--line); }
  .caret { width: 18px; height: 18px; padding: 0; border: 0; background: none; color: var(--text-muted); display: grid; place-items: center; transition: transform 0.12s; }
  .caret.shut { transform: rotate(-90deg); }
  .fname { padding: 2px 4px; border: 0; border-radius: 5px; background: none; font-weight: 600; color: var(--text-strong); }
  .fname:hover { background: var(--raised-2); }
  .n { color: var(--text-muted); }
  .list { display: flex; flex-direction: column; padding: 4px 0 10px; }
  .row {
    display: grid; grid-template-columns: 18px minmax(140px, 1.6fr) 74px minmax(90px, 1fr) minmax(120px, 1fr) 70px minmax(100px, 1.2fr);
    align-items: center; gap: 10px; height: 30px; padding: 0 8px; border-radius: 5px; font-size: var(--size-small); cursor: default;
  }
  .row:nth-child(even) { background: rgba(255, 255, 255, 0.02); }
  .row:hover { background: rgba(255, 255, 255, 0.05); }
  .row.focus { box-shadow: inset 0 0 0 1px #6a6a6a; }
  .row.selected { background: rgba(74, 140, 255, 0.22); }
  .row.excluded .name { text-decoration: line-through; color: var(--text-muted); }
  .row .name { color: var(--text-strong); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .row .badge { justify-self: start; padding: 1px 5px; border-radius: 4px; background: var(--raised-2); font-size: 10px; font-weight: 600; color: #ccc; }
  .cell { color: #bdbdbd; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .num { text-align: right; font-variant-numeric: tabular-nums; }
  .dest { color: var(--accent-text); }
  .cols {
    position: sticky; top: -6px; z-index: 2; margin: 0 -14px; padding: 0 22px; height: 28px; border-radius: 0;
    background: var(--panel); border-bottom: 1px solid var(--line); color: var(--text-muted); font-size: 11px;
  }
  .cols:hover { background: var(--panel); }
  .cols button { padding: 0; border: 0; background: none; color: inherit; font: inherit; text-align: left; display: flex; gap: 4px; align-items: center; }
  .cols button.num { justify-content: flex-end; }
  .cols button.active { color: var(--text-strong); }
  .arrow { font-size: 7px; }
</style>
