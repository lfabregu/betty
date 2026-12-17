<script lang="ts">
  import TopBar from './components/TopBar.svelte';
  import Sources from './components/Sources.svelte';
  import StructurePanel from './components/StructurePanel.svelte';
  import Destinations from './components/Destinations.svelte';
  import FileList from './components/FileList.svelte';
  import CopyView from './components/CopyView.svelte';
  import { run, type Plan, type ScanResult, type StructureState } from './lib/engine';
  import { copy, startCopy } from './lib/copy.svelte';
  import { t } from './lib/i18n.svelte';
  import { bytes } from './lib/format';
  import { checkForUpdate } from './lib/updates.svelte';

  checkForUpdate();

  let tab = $state<'import' | 'moments' | 'copy'>('import');
  let scan = $state<ScanResult | null>(null);
  let structure = $state<StructureState>({ structure: { folders: [] }, canUndo: false, canRedo: false });

  let project = $state('');
  let work = $state('');
  let backup = $state('');
  let plan = $state<Plan | null>(null);

  // A new card suggests a project name from its shooting date.
  let lastRoot = '';
  $effect(() => {
    if (scan && scan.root !== lastRoot) {
      lastRoot = scan.root;
      project = scan.project;
    }
  });

  // Where each file will go, recomputed by the engine on every change.
  $effect(() => {
    const args = { project, structure: structure.structure };
    if (!scan) return;
    run<Plan>('copy.plan', { project: args.project }).then((p) => (plan = p));
  });

  const dests = $derived([work, backup].filter(Boolean));
  const canCopy = $derived(!!scan && !!work && !!plan?.project && !!plan?.count && !copy.running);

  async function start() {
    tab = 'copy';
    await startCopy({ project, dests });
  }
  const showCopy = $derived(tab === 'copy' && (copy.running || !!copy.report || !!copy.error));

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

</script>

<svelte:window {onkeydown} />

<div class="app">
  <TopBar bind:tab canUndo={structure.canUndo} canRedo={structure.canRedo} onundo={undo} onredo={redo} />

  <div class="body">
    <aside class="panel left">
      <Sources bind:scan />
      <Destinations bind:work bind:backup next={!!scan && !work} />
    </aside>

    <main class="panel center">
      {#if showCopy}
        <CopyView onnew={() => (tab = 'import')} />
      {:else if scan && plan}
        <FileList {plan} />
      {:else}
        <p class="muted empty">{t('card.select')}</p>
      {/if}
    </main>

    <aside class="panel right">
      <StructurePanel bind:model={structure} bind:project />
    </aside>
  </div>

  <footer>
    {#if plan}
      <span class="strong">{t('summary.files', { n: plan.count, size: bytes(plan.bytes) })}</span>
      {#if dests.length}<span class="muted">{t(dests.length > 1 ? 'copy.twoDest' : 'copy.oneDest')} · xxHash64</span>{/if}
    {/if}
    <span class="spacer"></span>
    {#if scan && !work}<span class="muted">{t('dest.needed')}</span>{/if}
    <button class="btn-primary" disabled={!canCopy} onclick={start}>{t('action.startCopy')}</button>
  </footer>
</div>

<style>
  .app { height: 100%; display: flex; flex-direction: column; }
  .body { flex: 1; min-height: 0; display: flex; gap: var(--gap); padding: 0 var(--gap) var(--gap); }
  .left { width: 256px; flex-shrink: 0; padding: 14px; display: flex; flex-direction: column; gap: 22px; overflow: auto; }
  .center { flex: 1; min-width: 0; overflow: hidden; }
  .empty { height: 100%; display: grid; place-items: center; margin: 0; }
  .right { width: 320px; flex-shrink: 0; display: flex; flex-direction: column; overflow: hidden; }
  footer { height: 60px; flex-shrink: 0; display: flex; align-items: center; gap: 24px; padding: 0 16px 0 24px; }
  .strong { color: var(--text-strong); font-weight: 600; }
  .spacer { flex: 1; }
</style>
