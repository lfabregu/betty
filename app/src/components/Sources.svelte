<script lang="ts">
  import { open } from '@tauri-apps/plugin-dialog';
  import { onDestroy } from 'svelte';
  import { run, type Volume, type ScanResult } from '../lib/engine';
  import { session, setScan } from '../lib/session.svelte';
  import { t, type Key } from '../lib/i18n.svelte';
  import { copy } from '../lib/copy.svelte';

  const scan = $derived(session.scan);


  let mountedVols = $state<Volume[]>([]);
  // Folders chosen by hand stay listed while Betty is open.
  let manual = $state<Volume[]>([]);
  const volumes = $derived([...mountedVols, ...manual.filter((m) => !mountedVols.some((v) => v.path === m.path))]);
  let searched = $state(false);
  let busy = $state(false);

  /** Lists drives. Only a camera card or recorder is opened on its own:
   *  when it is inserted, or at launch if it is the only one. Any other
   *  drive waits for a click. */
  async function detect() {
    if (busy) return;
    const before = new Set(mountedVols.map((v) => v.path));
    mountedVols = await run<Volume[]>('volumes.list');
    const firstRun = !searched;
    searched = true;
    if (copy.running) return;
    const cards = mountedVols.filter((v) => v.card);
    const inserted = cards.filter((v) => !before.has(v.path));
    if (!firstRun && inserted.length === 1) await pick(inserted[0]);
    else if (firstRun && !scan && cards.length === 1) await pick(cards[0]);
  }

  /** Any drive or folder: a card with an odd name, or a card already copied to disk. */
  async function chooseManually() {
    const path = await open({ directory: true, title: t('source.choose') });
    if (typeof path !== 'string') return;
    const name = path.split(/[\\/]/).filter(Boolean).pop() ?? path;
    if (!volumes.some((v) => v.path === path)) manual = [...manual, { path, name, card: null }];
    await pick({ path, name, card: null });
  }

  // Watch for cards being inserted while Betty is open.
  const timer = setInterval(detect, 2000);
  onDestroy(() => clearInterval(timer));

  async function pick(v: Volume) {
    busy = true;
    try {
      await setScan(await run<ScanResult>('card.scan', { path: v.path }));
    } finally {
      busy = false;
    }
  }

  detect();
</script>

<section>
  <div class="head">
    <h2 class="label">{t('sources')}</h2>
    <button class="btn small" onclick={detect}>{t('action.detect')}</button>
  </div>

  {#if searched && volumes.length === 0}
    <p class="muted">{t('card.none')}</p>
  {/if}

  {#each volumes as v (v.path)}
    {@const selected = scan?.root === v.path}
    <button class="card" class:selected disabled={busy} onclick={() => pick(v)}>
      <span class="name">{v.name}</span>
      <span class="muted">{t(`card.kind.${v.card ?? 'unknown'}` as Key)}</span>
      {#if selected && scan}
        {#if !v.card && scan.card}<span class="muted">{t(`card.kind.${scan.card}` as Key)}</span>{/if}
        <span class="chips">
          {#if scan.totals.photos}<span>{t('count.photos', { n: scan.totals.photos })}</span>{/if}
          {#if scan.totals.videos}<span>{t('count.videos', { n: scan.totals.videos })}</span>{/if}
          {#if scan.totals.audio}<span>{t('count.audio', { n: scan.totals.audio })}</span>{/if}
        </span>
        <span class="ro">{t('card.readOnly')}</span>
      {/if}
    </button>
  {/each}

  <button class="btn manual" onclick={chooseManually}>{t('source.choose')}</button>
</section>

<style>
  section { display: flex; flex-direction: column; gap: 8px; }
  .head { display: flex; align-items: center; justify-content: space-between; }
  .small { padding: 4px 10px; border-radius: 14px; font-size: var(--size-small); }
  .card {
    display: flex; flex-direction: column; align-items: flex-start; gap: 6px; text-align: left;
    background: #262626; border: none; border-radius: 10px; padding: 12px;
  }
  .card.selected { background: var(--raised); box-shadow: inset 0 0 0 1.5px #4a8cff; }
  .name { font-weight: 600; color: var(--text-strong); }
  .chips { display: flex; flex-wrap: wrap; gap: 6px; }
  .chips span { padding: 3px 8px; border-radius: 6px; background: var(--raised-2); font-size: var(--size-small); }
  .ro { color: var(--ok); font-size: var(--size-small); }
  .manual { font-size: var(--size-small); color: var(--text-muted); border-style: dashed; }
</style>
