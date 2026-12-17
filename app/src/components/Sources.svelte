<script lang="ts">
  import { run, type Volume, type ScanResult } from '../lib/engine';
  import { t, type Key } from '../lib/i18n.svelte';

  let { scan = $bindable<ScanResult | null>(null) }: { scan?: ScanResult | null } = $props();

  let volumes = $state<Volume[]>([]);
  let searched = $state(false);
  let busy = $state(false);

  async function detect() {
    volumes = await run<Volume[]>('volumes.list');
    searched = true;
    const cards = volumes.filter((v) => v.card);
    if (cards.length === 1) await pick(cards[0]);
  }

  async function pick(v: Volume) {
    busy = true;
    try {
      scan = await run<ScanResult>('card.scan', { path: v.path });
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
        <span class="chips">
          {#if scan.totals.photos}<span>{t('count.photos', { n: scan.totals.photos })}</span>{/if}
          {#if scan.totals.videos}<span>{t('count.videos', { n: scan.totals.videos })}</span>{/if}
          {#if scan.totals.audio}<span>{t('count.audio', { n: scan.totals.audio })}</span>{/if}
        </span>
        <span class="ro">{t('card.readOnly')}</span>
      {/if}
    </button>
  {/each}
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
</style>
