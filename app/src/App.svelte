<script lang="ts">
  import TopBar from './components/TopBar.svelte';
  import Sources from './components/Sources.svelte';
  import StructurePanel from './components/StructurePanel.svelte';
  import { run, type ScanResult, type StructureState } from './lib/engine';
  import { t } from './lib/i18n.svelte';
  import { bytes } from './lib/format';
  import { checkForUpdate } from './lib/updates.svelte';

  checkForUpdate();

  let tab = $state<'import' | 'moments' | 'copy'>('import');
  let scan = $state<ScanResult | null>(null);
  let structure = $state<StructureState>({ structure: { folders: [] }, canUndo: false, canRedo: false });

  run<StructureState>('structure.get').then((s) => (structure = s));

  const undo = async () => (structure = await run('structure.undo'));
  const redo = async () => (structure = await run('structure.redo'));

  function onkeydown(e: KeyboardEvent) {
    const mod = e.metaKey || e.ctrlKey;
    if (!mod || e.key.toLowerCase() !== 'z') return;
    if ((e.target as HTMLElement).tagName === 'INPUT') return;
    e.preventDefault();
    e.shiftKey ? redo() : undo();
  }

  const total = $derived(
    scan ? scan.totals.photos + scan.totals.videos + scan.totals.audio : 0,
  );
</script>

<svelte:window {onkeydown} />

<div class="app">
  <TopBar bind:tab canUndo={structure.canUndo} canRedo={structure.canRedo} onundo={undo} onredo={redo} />

  <div class="body">
    <aside class="panel left">
      <Sources bind:scan />
      <section class="dest">
        <h2 class="label">{t('destinations')}</h2>
        <button class="btn">{t('destination.choose')}</button>
      </section>
    </aside>

    <main class="panel center">
      {#if !scan}<p class="muted">{t('card.select')}</p>{/if}
    </main>

    <aside class="panel right">
      <StructurePanel bind:model={structure} />
    </aside>
  </div>

  <footer>
    {#if scan}
      <span class="strong">{t('summary.files', { n: total, size: bytes(scan.totals.bytes) })}</span>
      <span class="muted">xxHash64</span>
    {/if}
    <span class="spacer"></span>
    <button class="btn-primary" disabled>{t('action.startCopy')}</button>
  </footer>
</div>

<style>
  .app { height: 100%; display: flex; flex-direction: column; }
  .body { flex: 1; min-height: 0; display: flex; gap: var(--gap); padding: 0 var(--gap) var(--gap); }
  .left { width: 256px; flex-shrink: 0; padding: 14px; display: flex; flex-direction: column; gap: 22px; overflow: auto; }
  .center { flex: 1; min-width: 0; display: grid; place-items: center; }
  .right { width: 320px; flex-shrink: 0; display: flex; flex-direction: column; overflow: hidden; }
  .dest { display: flex; flex-direction: column; gap: 8px; }
  footer { height: 60px; flex-shrink: 0; display: flex; align-items: center; gap: 24px; padding: 0 16px 0 24px; }
  .strong { color: var(--text-strong); font-weight: 600; }
  .spacer { flex: 1; }
</style>
