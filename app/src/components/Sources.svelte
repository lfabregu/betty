<script lang="ts">
  import { open } from '@tauri-apps/plugin-dialog';
  import { onDestroy } from 'svelte';
  import { run, type Volume, type ScanResult } from '../lib/engine';
  import { session, setScan } from '../lib/session.svelte';
  import { t, type Key } from '../lib/i18n.svelte';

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
  const selectedName = $derived(sources.find((v) => v.path === selectedPath)?.name ?? '');

  async function list() {
    const before = new Set(mounted.map((v) => v.path));
    mounted = await run<Volume[]>('volumes.list');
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

  <select class="field" value={selectedPath} disabled={busy} onchange={(e) => {
      const el = e.currentTarget;
      pick(el.value).then(() => (el.value = session.scan?.root ?? ''));
    }}>
    <option value="" disabled>{sources.length ? t('source.pick') : t('card.none')}</option>
    {#each sources as v (v.path)}
      <option value={v.path}>{v.name}{fresh.has(v.path) ? ` · ${t('source.new')}` : ''}</option>
    {/each}
    <option value="__folder">{t('source.choose')}</option>
  </select>

  {#if fresh.size && !busy}
    <p class="hint">{t('source.inserted', { name: mounted.find((v) => fresh.has(v.path))?.name ?? '' })}</p>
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
      <span class="ro">{t('card.readOnly')}</span>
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
  .hint { margin: 0; font-size: var(--size-small); color: var(--accent-text); }
  .err { margin: 0; font-size: var(--size-small); color: #ff8a80; }
  p { margin: 0; }
</style>
