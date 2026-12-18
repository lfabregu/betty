<script lang="ts">
  import TopBar from './components/TopBar.svelte';
  import Sources from './components/Sources.svelte';
  import Destinations from './components/Destinations.svelte';
  import Kinds from './components/Kinds.svelte';
  import StructurePanel from './components/StructurePanel.svelte';
  import Viewer from './components/Viewer.svelte';
  import Browser from './components/Browser.svelte';
  import MomentsView from './components/MomentsView.svelte';
  import CopyView from './components/CopyView.svelte';
  import { listen } from '@tauri-apps/api/event';
  import { invoke } from '@tauri-apps/api/core';
  import { session, refresh, undo, redo, loadStructure, setOptions, openSource } from './lib/session.svelte';
  import { copy, startCopy } from './lib/copy.svelte';
  import { t, i18n } from './lib/i18n.svelte';
  import { bytes } from './lib/format';
  import { checkForUpdate } from './lib/updates.svelte';

  checkForUpdate();
  loadStructure();

  // A drive picked in the menu bar icon's menu (or in the quick window)
  // while Betty was closed: the window started over, then opens it.
  invoke<string | null>('pending_source').then((p) => {
    if (p) openSource(p);
  });

  // A drive picked in the menu bar icon's menu.
  listen<string>('source-open', (e) => {
    tab = 'import';
    if (!copy.running) openSource(e.payload);
  });

  // Import: see and choose. Moments: the day in blocks. Copy: check and go.
  let tab = $state<'import' | 'moments' | 'copy'>('import');

  // The copy plan follows the project name and the destinations
  // (a name already used there gets a number).
  $effect(() => {
    void session.project;
    void session.work;
    void session.backup;
    refresh();
  });

  $effect(() => {
    void session.byCamera;
    void session.kinds.photo, session.kinds.video, session.kinds.audio, session.kinds.sidecars;
    setOptions(i18n.lang);
  });

  const dests = $derived([session.work, session.backup].filter(Boolean));
  const canCopy = $derived(!!session.scan && (!!session.work || !!session.model.addTo) && !!session.plan?.folder && !!session.plan?.count && !copy.running);

  async function start(replace = false) {
    tab = 'copy';
    await startCopy({ project: session.project, dests, replace });
  }

  // After a copy, the plan knows it (to resume or replace it).
  $effect(() => {
    if (copy.report || copy.error) refresh();
  });

  function onkeydown(e: KeyboardEvent) {
    const mod = e.metaKey || e.ctrlKey;
    if (!mod || e.key.toLowerCase() !== 'z') return;
    if ((e.target as HTMLElement).closest('input, textarea')) return;
    e.preventDefault();
    e.shiftKey ? redo() : undo();
  }
</script>

<svelte:window {onkeydown} />

<div class="app">
  <TopBar bind:tab canUndo={session.model.canUndo} canRedo={session.model.canRedo} onundo={undo} onredo={redo} />

  {#if tab === 'import'}
    <div class="body">
      <aside class="panel left">
        <Sources />
        <Destinations bind:work={session.work} bind:backup={session.backup} next={!!session.scan && !session.work} />
        <Kinds />
      </aside>
      <main class="panel center">
        {#if session.scan}
          <Viewer />
          <Browser />
        {:else}
          <p class="muted empty">{t('card.select')}</p>
        {/if}
      </main>
      <aside class="panel right">
        <StructurePanel />
      </aside>
    </div>
  {:else if tab === 'moments'}
    <MomentsView />
  {:else}
    <CopyView {canCopy} onstart={start} />
  {/if}

  {#if tab !== 'copy'}
    <footer>
      {#if session.plan}
        <span class="strong">{t('summary.files', { n: session.plan.count, size: bytes(session.plan.bytes) })}</span>
        {#if session.plan.excluded}<span class="muted">{t('summary.excluded', { n: session.plan.excluded })}</span>{/if}
        {#if session.plan.unplaced}<span class="muted">{t('summary.unplaced', { n: session.plan.unplaced })}</span>{/if}
        {#if dests.length}<span class="muted">{t(dests.length > 1 ? 'copy.twoDest' : 'copy.oneDest')} · xxHash64</span>{/if}
      {/if}
      <span class="spacer"></span>
      {#if session.scan && !session.work && !session.model.addTo}<span class="muted">{t('dest.needed')}</span>{/if}
      {#if copy.running}
        <button class="btn" onclick={() => (tab = 'copy')}>{t('copy.copying')} {copy.progress ? Math.round((copy.progress.workDone / copy.progress.workTotal) * 100) : 0} %</button>
      {:else}
        <button class="btn-primary" disabled={!canCopy} onclick={() => start()}>{t('action.startCopy')}</button>
      {/if}
    </footer>
  {/if}
</div>

<style>
  .app { height: 100%; display: flex; flex-direction: column; }
  .body { flex: 1; min-height: 0; display: flex; gap: var(--gap); padding: 0 var(--gap) var(--gap); }
  .left { width: 256px; flex-shrink: 0; padding: 14px; display: flex; flex-direction: column; gap: 22px; overflow: auto; }
  .center { flex: 1; min-width: 0; overflow: hidden; display: flex; flex-direction: column; }
  .right { width: 320px; flex-shrink: 0; display: flex; flex-direction: column; overflow: hidden; }
  .empty { flex: 1; display: grid; place-items: center; margin: 0; }
  footer { height: 60px; flex-shrink: 0; display: flex; align-items: center; gap: 24px; padding: 0 16px 0 24px; }
  .strong { color: var(--text-strong); font-weight: 600; }
  .spacer { flex: 1; }
</style>
