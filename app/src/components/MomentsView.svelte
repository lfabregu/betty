<script lang="ts">
  import { range } from '../lib/format';
  import Tile from './Tile.svelte';
  import Check from './Check.svelte';
  import SelectionBar from './SelectionBar.svelte';
  import { run, type Group } from '../lib/engine';
  import Viewer from './Viewer.svelte';
  import { session, select, tiles, addMoment, dropInto, apply, clearOnEmpty, toggle, ticked, untick } from '../lib/session.svelte';
  import { t } from '../lib/i18n.svelte';
  import { clock, day } from '../lib/time';

  let gap = $state(Number(localStorage.getItem('betty.gap') ?? 15));
  $effect(() => localStorage.setItem('betty.gap', String(gap)));
  let groups = $state<Group[]>([]);
  let newMoment = $state('');

  $effect(() => {
    const g = gap;
    void session.files; // regroup when the card changes
    run<Group[]>('moments.groups', { gapMinutes: g }).then((r) => (groups = r));
  });

  const byKey = $derived(new Map(tiles(session.files).map((f) => [f.key, f])));
  const blocks = $derived(
    groups
      .map((g) => ({ ...g, tiles: g.files.map((k) => byKey.get(k)).filter((x) => x !== undefined) }))
      .filter((g) => g.tiles.length),
  );
  const order = $derived(blocks.flatMap((b) => b.tiles.map((x) => x.key)));

  // Timeline: the span of the day, a histogram of shots, moments as bands.
  const span = $derived.by(() => {
    const r = range(session.files.flatMap((f) => (f.modified === null ? [] : [f.modified])));
    if (!r) return null;
    const [a, b] = r;
    return { a, b: Math.max(b, a + 60) };
  });
  const pct = (s: number) => (span ? ((s - span.a) / (span.b - span.a)) * 100 : 0);
  const BINS = 120;
  const bins = $derived.by(() => {
    const out = new Array(BINS).fill(0);
    if (!span) return out;
    for (const f of session.files) {
      if (f.modified === null) continue;
      out[Math.min(BINS - 1, Math.floor(((f.modified - span.a) / (span.b - span.a)) * BINS))]++;
    }
    const max = Math.max(...out, 1);
    return out.map((n) => n / max);
  });
  const COLORS = ['#4a8cff', '#b08ad9', '#5fb88a', '#e07a5f', '#d9b44a', '#5fc2c9', '#c9739b'];
  const color = (m: string) => COLORS[session.model.moments.indexOf(m) % COLORS.length] ?? '#777';
  // One pass over the files for all moments (not one pass per moment).
  const bands = $derived.by(() => {
    const by = new Map<string, { a: number; b: number; n: number }>();
    for (const f of session.files) {
      if (f.rawOf || !f.moment || f.modified === null) continue;
      const x = by.get(f.moment);
      if (x) {
        x.a = Math.min(x.a, f.modified);
        x.b = Math.max(x.b, f.modified);
        x.n++;
      } else by.set(f.moment, { a: f.modified, b: f.modified, n: 1 });
    }
    return session.model.moments.map((m) => ({ m, ...(by.get(m) ?? { a: 0, b: 0, n: 0 }) }));
  });
  const members = $derived.by(() => {
    const by = new Map<string, string[]>();
    for (const f of session.files) {
      if (f.rawOf || !f.moment) continue;
      const keys = by.get(f.moment);
      if (keys) keys.push(f.key);
      else by.set(f.moment, [f.key]);
    }
    return by;
  });
  const inMoment = (m: string) => members.get(m) ?? [];
  const unassigned = $derived(tiles(session.files).filter((f) => !f.moment).length);
  // Several days on the card: one tick per day, at local midnight.
  const days = $derived(!!span && span.b - span.a > 30 * 3600);
  const ticks = $derived.by(() => {
    if (!span) return [];
    if (days) {
      const out = [];
      const d = new Date(span.a * 1000);
      d.setHours(24, 0, 0, 0);
      for (let s = d.getTime() / 1000; s <= span.b; s += 86400) out.push(s);
      return out;
    }
    const hour = 3600;
    const step = span.b - span.a > 8 * hour ? 2 * hour : span.b - span.a > 2 * hour ? hour : 15 * 60;
    const out = [];
    for (let s = Math.ceil(span.a / step) * step; s <= span.b; s += step) out.push(s);
    return out;
  });

  /** The time, with its day when the card holds several. */
  const when = (s: number | null) => (days && s ? `${day(s)} ${clock(s)}` : clock(s));

  const selRange = $derived.by(() => {
    const r = range(session.files.flatMap((f) => (session.selected.has(f.key) && f.modified ? [f.modified] : [])));
    return r ? `${when(r[0])} → ${when(r[1])}` : '';
  });

  const blockMoment = (b: (typeof blocks)[number]) => {
    const m = b.tiles[0]?.moment;
    return m && b.tiles.every((x) => x.moment === m) ? m : null;
  };

  // Accept every suggested cut: each block not yet in a moment becomes one,
  // named after its start time. Undo takes it all back.
  async function acceptAll() {
    for (const b of blocks) {
      if (b.tiles.some((x) => !x.moment)) await addMoment(when(b.start).replace(':', 'h').replace(/\.$/, ''), b.tiles.filter((x) => !x.moment).map((x) => x.key));
    }
  }

  async function createMoment(e: SubmitEvent) {
    e.preventDefault();
    if (!newMoment.trim()) return;
    const keys = [...session.selected];
    await addMoment(newMoment.trim(), keys);
    untick(keys);
    newMoment = '';
  }

  // Double-click a moment's name to rename it (its folders and its files).
  let renaming = $state<string | null>(null);
  async function rename(from: string, to: string) {
    renaming = null;
    to = to.trim();
    if (to && to !== from) await apply({ op: 'renameMoment', from, to });
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape' && !(e.target as HTMLElement).closest('input, textarea')) session.selected = new Set();
  }
</script>

<svelte:window {onkeydown} />

<div class="layout">
  <main class="panel center">
    {#if span}
      <section class="timeline">
        <div class="head">
          <h2 class="label">{t('moments.timeline')}</h2>
          <span class="muted">{days ? `${day(span.a)} – ${day(span.b)}` : `${day(span.a)} · ${clock(span.a)} – ${clock(span.b)}`}</span>
        </div>
        <div class="bands">
          {#each bands as b}
            {#if b.n}
              <div class="band" style:left="{pct(b.a)}%" style:width="max(4px, {pct(b.b) - pct(b.a)}%)" style:--c={color(b.m)}>{b.m}</div>
            {/if}
          {/each}
        </div>
        <div class="hist">
          {#each bins as h}<div style:height="{h * 100}%"></div>{/each}
          {#each blocks.slice(1) as b}<span class="cut" style:left="{pct(b.start)}%"></span>{/each}
        </div>
        <div class="ticks">
          {#each ticks as s}<span style:left="{pct(s)}%">{days ? day(s) : clock(s)}</span>{/each}
        </div>
      </section>

      <div class="cutbar">
        <span class="dot"></span>
        <span class="strong">{t('moments.cuts', { n: Math.max(0, blocks.length - 1) })}</span>
        <label class="muted">
          {t('moments.gap')}
          <input type="range" min="2" max="90" step="1" bind:value={gap} />
          <span class="num">{gap} min</span>
        </label>
        <span class="spacer"></span>
        <button class="btn" onclick={acceptAll} disabled={!blocks.some((b) => b.tiles.some((x) => !x.moment))}>{t('moments.acceptAll')}</button>
      </div>

      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div class="groups" onclick={clearOnEmpty}>
        {#each blocks as b (b.start)}
          {@const m = blockMoment(b)}
          {@const keys = b.tiles.map((x) => x.key)}
          <section class="group">
            <div class="ghead">
              <Check {...ticked(keys)} label={t('moments.selectBlock')} ontoggle={() => toggle(keys)} />
              <span class="gdot" style:background={m ? color(m) : '#555'}></span>
              <h3 title={m ? t('moments.rename') : undefined} ondblclick={(e) => { if (m) { e.stopPropagation(); renaming = m; } }}>{m ?? t('moments.unassigned')}</h3>
              <span class="muted">{when(b.start)} – {clock(b.end)} · {t('summary.items', { n: b.tiles.length })}</span>
            </div>
            <div class="strip">
              {#each b.tiles as tile (tile.key)}
                <Tile {tile} label={clock(tile.modified)} onpick={(e) => select(tile.key, e, order)} />
              {/each}
            </div>
          </section>
        {/each}
      </div>
    {:else}
      <p class="muted empty">{t('card.select')}</p>
    {/if}
    <SelectionBar extra={selRange} />
  </main>

  <aside class="panel right">
    {#if session.focus}<div class="viewer"><Viewer compact /></div>{/if}
    <h2 class="label">{t('nav.moments')}</h2>
    <div class="list">
      {#each bands as b}
        <div
          class="mrow"
          role="listitem"
          ondragover={(e) => e.preventDefault()}
          ondrop={(e) => {
            e.preventDefault();
            dropInto(b.m);
          }}
        >
          {#if b.n}
            {@const keys = inMoment(b.m)}
            <Check {...ticked(keys)} label={t('moments.select', { name: b.m })} ontoggle={() => toggle(keys)} />
          {/if}
          <span class="gdot" style:background={color(b.m)}></span>
          {#if renaming === b.m}
            <!-- svelte-ignore a11y_autofocus -->
            <input
              class="rename"
              autofocus
              value={b.m}
              onblur={(e) => rename(b.m, e.currentTarget.value)}
              onkeydown={(e) => {
                if (e.key === 'Enter') e.currentTarget.blur();
                if (e.key === 'Escape') renaming = null;
              }}
            />
          {:else}
            <span class="mname" role="button" tabindex="-1" title={t('moments.rename')} ondblclick={() => (renaming = b.m)} onkeydown={(e) => e.key === 'Enter' && (renaming = b.m)}>{b.m}</span>
          {/if}
          <span class="muted">{b.n}</span>
        </div>
      {/each}
    </div>
    <form onsubmit={createMoment}>
      <input class="field" placeholder={t('moment.add')} bind:value={newMoment} />
      <button class="btn">+</button>
    </form>
    <div class="sep"></div>
    <div class="mrow"><span class="mname muted">{t('moments.unassigned')}</span><span class="muted">{unassigned}</span></div>
    <p class="tip">{t('moments.tip')}</p>
  </aside>
</div>

<style>
  .viewer { margin: -4px -4px 8px; }
  .rename { flex: 1; min-width: 0; background: var(--raised-2); border: 1px solid var(--accent); border-radius: 5px; padding: 1px 5px; color: var(--text-strong); font: inherit; }
  .layout { flex: 1; min-height: 0; display: flex; gap: var(--gap); padding: 0 var(--gap) var(--gap); }
  .center { flex: 1; min-width: 0; display: flex; flex-direction: column; overflow: hidden; }
  .right { width: 260px; flex-shrink: 0; padding: 14px; display: flex; flex-direction: column; gap: 10px; overflow: auto; }
  .empty { flex: 1; display: grid; place-items: center; margin: 0; }
  .timeline { padding: 14px 18px 8px; border-bottom: 1px solid var(--line); }
  .head { display: flex; justify-content: space-between; align-items: baseline; margin-bottom: 10px; }
  .bands { position: relative; height: 22px; margin-bottom: 4px; }
  .band {
    position: absolute; top: 0; height: 20px; border-radius: 5px; padding: 0 6px; overflow: hidden;
    background: color-mix(in srgb, var(--c) 25%, transparent); border: 1px solid var(--c);
    font-size: 11px; line-height: 18px; color: #eee; white-space: nowrap; text-overflow: ellipsis;
  }
  .hist { position: relative; height: 56px; display: flex; align-items: flex-end; gap: 1px; background: #1c1c1c; border-radius: 6px; padding: 0 2px; }
  .hist div { flex: 1; background: #4a6aa8; border-radius: 1px 1px 0 0; min-height: 0; }
  .cut { position: absolute; top: -4px; bottom: -4px; width: 2px; margin-left: -1px; background: #e0a050; border-radius: 1px; }
  .ticks { position: relative; height: 16px; margin-top: 4px; }
  .ticks span { position: absolute; transform: translateX(-50%); font-size: 10px; white-space: nowrap; color: var(--text-muted); }
  .cutbar { display: flex; align-items: center; gap: 14px; padding: 10px 18px; border-bottom: 1px solid var(--line); }
  .cutbar label { display: flex; align-items: center; gap: 8px; }
  .cutbar input { width: 120px; accent-color: #e0a050; }
  .num { width: 46px; font-variant-numeric: tabular-nums; }
  .dot { width: 8px; height: 8px; border-radius: 50%; background: #e0a050; }
  .strong { color: var(--text-strong); font-weight: 600; }
  .spacer { flex: 1; }
  .groups { flex: 1; overflow: auto; padding: 6px 18px 18px; }
  .group { margin-top: 14px; }
  .ghead { display: flex; align-items: center; gap: 10px; padding: 4px 0 8px; }
  .ghead h3 { margin: 0; font-size: 13px; color: var(--text-strong); }
  .gdot { width: 8px; height: 8px; border-radius: 50%; flex-shrink: 0; align-self: center; }
  .strip { display: grid; grid-template-columns: repeat(auto-fill, minmax(118px, 1fr)); gap: 10px 8px; }
  .list { display: flex; flex-direction: column; gap: 2px; }
  .mrow { display: flex; align-items: center; gap: 8px; padding: 6px 6px; border-radius: 7px; }
  .mrow:hover { background: #2a2a2a; }
  .mname { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  form { display: flex; gap: 6px; }
  .sep { height: 1px; background: var(--line); margin: 4px 0; }
  .tip { margin: 0; font-size: 11px; color: var(--text-muted); }
</style>
