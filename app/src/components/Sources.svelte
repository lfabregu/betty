<script lang="ts">
  import { open } from '@tauri-apps/plugin-dialog';
  import { onDestroy } from 'svelte';
  import { run, type Volume, type ScanResult } from '../lib/engine';
  import { session, setScan, clearSource } from '../lib/session.svelte';
  import { t, type Key } from '../lib/i18n.svelte';
  import Dropdown from './Dropdown.svelte';
  import { copy } from '../lib/copy.svelte';

  const scan = $derived(session.scan);

  // Drives are listed by name only. Nothing is opened until one is picked,
  // so macOS never asks for access to a drive you did not choose.
  let mounted = $state<Volume[]>([]);
  let manual = $state<Volume[]>([]);
  let fresh = $state(new Set<string>());
  let busy = $state(false);
  let error = $state('');
  let first = true;

  const sources = $derived([...mounted, ...manual.filter((m) => !mounted.some((v) => v.path === m.path))]);
  const selectedPath = $derived(scan?.root ?? '');
  // The last drive plugged in, until it is picked.
  const detected = $derived([...fresh].map((p) => mounted.find((v) => v.path === p)?.name).filter(Boolean).pop() ?? '');
  const selectedName = $derived(sources.find((v) => v.path === selectedPath)?.name ?? '');

  // One listing at a time: a card that stops answering must not pile them up.
  let listing = false;
  async function list() {
    if (listing) return;
    listing = true;
    const before = new Set(mounted.map((v) => v.path));
    try {
      mounted = await run<Volume[]>('volumes.list');
    } finally {
      listing = false;
    }
    if (!first) {
      const added = mounted.filter((v) => !before.has(v.path)).map((v) => v.path);
      if (added.length) fresh = new Set([...fresh, ...added]);
    }
    first = false;
  }

  const timer = setInterval(list, 2000);
  onDestroy(() => clearInterval(timer));
  list();

  async function pick(path: string) {
    if (path === '__folder') return chooseFolder();
    if (!path || path === selectedPath) return;
    busy = true;
    error = '';
    fresh.delete(path);
    fresh = new Set(fresh);
    try {
      await setScan(await run<ScanResult>('card.scan', { path }));
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  let ejecting = $state(false);
  async function eject(path: string) {
    ejecting = true;
    error = '';
    try {
      await run('volume.eject', { path });
      clearSource();
      await list();
    } catch (e) {
      error = t('eject.failed');
    } finally {
      ejecting = false;
    }
  }

  /** Any folder: a card already copied to disk, a dérush on an SSD… */
  async function chooseFolder() {
    const path = await open({ directory: true, title: t('source.choose') });
    if (typeof path !== 'string') return;
    const name = path.split(/[\\/]/).filter(Boolean).pop() ?? path;
    if (!sources.some((v) => v.path === path)) manual = [...manual, { path, name, card: null }];
    await pick(path);
  }
</script>

<section>
  <h2 class="label">{t('sources')}</h2>

  <Dropdown
    value={selectedPath}
    disabled={busy}
    placeholder={sources.length ? t('source.pick') : t('card.none')}
    options={[
      ...sources.map((v) => ({ value: v.path, label: v.name, hint: fresh.has(v.path) ? t('source.new') : '' })),
      { value: '__folder', label: t('source.choose'), action: true },
    ]}
    onchange={pick}
  />



  {#if detected && !busy}
    <p class="hint">{t('source.detected', { name: detected })}</p>
  {/if}

  {#if busy}
    <p class="muted">{t('source.reading')}</p>
  {:else if error}
    <p class="err">{error}</p>
  {:else if scan}
    <div class="card">
      <span class="name">{selectedName}</span>
      <span class="muted">{t(`card.kind.${scan.card ?? 'unknown'}` as Key)}</span>
      <span class="chips">
        {#if scan.totals.photos}<span>{t('count.photos', { n: scan.totals.photos })}</span>{/if}
        {#if scan.totals.videos}<span>{t('count.videos', { n: scan.totals.videos })}</span>{/if}
        {#if scan.totals.audio}<span>{t('count.audio', { n: scan.totals.audio })}</span>{/if}
      </span>
      <span class="foot">
        <span class="ro">{t('card.readOnly')}</span>
        {#if mounted.some((v) => v.path === scan.root)}
          <button class="eject" disabled={copy.running || ejecting} onclick={() => eject(scan.root)}>
            <svg width="11" height="11" viewBox="0 0 12 12" fill="currentColor" aria-hidden="true"><path d="M6 1.5 11 7H1z"/><rect x="1" y="8.5" width="10" height="2" rx=".5"/></svg>
            {ejecting ? t('eject.busy') : t('eject')}
          </button>
        {/if}
      </span>
    </div>
  {/if}
</section>

<style>
  section { display: flex; flex-direction: column; gap: 8px; }
  .card {
    display: flex; flex-direction: column; align-items: flex-start; gap: 6px;
    background: var(--raised); border-radius: 10px; padding: 12px; box-shadow: inset 0 0 0 1.5px #4a8cff;
  }
  .name { font-weight: 600; color: var(--text-strong); }
  .chips { display: flex; flex-wrap: wrap; gap: 6px; }
  .chips span { padding: 3px 8px; border-radius: 6px; background: var(--raised-2); font-size: var(--size-small); }
  .ro { color: var(--ok); font-size: var(--size-small); }
  .err { margin: 0; font-size: var(--size-small); color: #ff8a80; }
  p { margin: 0; }
  .foot { display: flex; align-items: center; justify-content: space-between; width: 100%; }
  .eject {
    display: flex; align-items: center; gap: 5px; background: none; border: 1px solid var(--line-strong);
    border-radius: 6px; padding: 3px 8px; font-size: var(--size-small); color: var(--text);
  }
  .eject:hover:not(:disabled) { background: var(--raised-2); color: var(--text-strong); }
  .eject:disabled { opacity: 0.5; }
  .hint { margin: 0; font-size: var(--size-small); color: var(--accent-text); }
</style>
