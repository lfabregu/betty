<script lang="ts">
  // Quick offload: pick the card, pick where it goes, copy the whole card.
  // Sorted by type and camera, verified like any Betty copy. Its own engine:
  // the full window is never touched.
  import { open } from '@tauri-apps/plugin-dialog';
  import { invoke } from '@tauri-apps/api/core';
  import { revealItemInDir } from '@tauri-apps/plugin-opener';
  import { onDestroy } from 'svelte';
  import { run, type Plan, type ScanResult, type Volume } from './lib/engine';
  import { copy, startCopy, cancelCopy } from './lib/copy.svelte';
  import { t, i18n, type Key } from './lib/i18n.svelte';
  import { bytes, duration } from './lib/format';
  import Dropdown from './components/Dropdown.svelte';
  import Toggle from './components/Toggle.svelte';
  import logo from './assets/logo.svg';

  import { getCurrentWindow } from '@tauri-apps/api/window';

  const isMac = navigator.userAgent.includes('Mac');
  $effect(() => {
    getCurrentWindow().setTitle(t('quick.title'));
  });
  let drives = $state<Volume[]>([]);
  let manual = $state<Volume[]>([]);
  let scan = $state<ScanResult | null>(null);
  let dest = $state('');
  let plan = $state<Plan | null>(null);
  let kinds = $state({ photo: true, video: true, audio: true, sidecars: true });
  const all = $derived(kinds.photo && kinds.video && kinds.audio);
  const setAll = (on: boolean) => (kinds.photo = kinds.video = kinds.audio = on);
  let busy = $state(false);
  let error = $state('');
  let ejected = $state(false);
  let showReport = $state(false);

  const name = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() ?? p;
  const sources = $derived([...drives, ...manual.filter((m) => !drives.some((d) => d.path === m.path))]);
  const isDrive = $derived(!!scan && drives.some((d) => d.path === scan!.root));

  // One listing at a time: a card that stops answering must not pile them up.
  let listing = false;
  async function list() {
    if (listing) return;
    listing = true;
    try {
      drives = await run<Volume[]>('volumes.list');
    } finally {
      listing = false;
    }
  }
  list();
  const timer = setInterval(list, 2000);
  onDestroy(() => clearInterval(timer));

  async function pick(path: string) {
    if (path === '__folder') {
      const p = await open({ directory: true, title: t('source.choose') });
      if (typeof p !== 'string') return;
      if (!sources.some((v) => v.path === p)) manual = [...manual, { path: p, name: name(p), card: null }];
      path = p;
    }
    if (!path || path === scan?.root) return;
    busy = true;
    error = '';
    ejected = false;
    try {
      scan = await run<ScanResult>('card.scan', { path });
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function chooseDest() {
    const p = await open({ directory: true, title: t('dest.work') });
    if (typeof p === 'string') dest = p;
  }

  // Sorted by type, then by camera; the plan follows every choice.
  $effect(() => {
    const opts = { byCamera: true, lang: i18n.lang, ...kinds };
    void scan;
    void dest;
    void copy.report;
    (async () => {
      await run('options.set', opts);
      plan = scan ? await run<Plan>('copy.plan', { project: '', dests: dest ? [dest] : [] }) : null;
    })();
  });

  const canCopy = $derived(!!scan && !!dest && !!plan?.count && !!plan.folder && !copy.running && !busy);
  const p = $derived(copy.progress);
  const pct = $derived(p && p.workTotal ? Math.round((p.workDone / p.workTotal) * 100) : 0);
  const r = $derived(copy.report);
  const ok = $derived(!!r && !r.cancelled && !r.failed.length);
  let copied = $state('');

  async function start() {
    showReport = false;
    copied = plan?.folder ?? '';
    await startCopy({ project: '', dests: [dest] }, plan);
  }

  $effect(() => {
    if (r) showReport = true;
  });

  async function eject() {
    if (!scan) return;
    error = '';
    try {
      await run('volume.eject', { path: scan.root });
      ejected = true;
      scan = null;
      await list();
    } catch {
      error = t('eject.failed');
    }
  }

  const full = () => invoke('full_betty', { source: scan?.root ?? null });
</script>

<div class="quick">
  <header data-tauri-drag-region class:mac={isMac}>
    <img class="logo" src={logo} alt="" data-tauri-drag-region />
    <span class="title" data-tauri-drag-region>{t('quick.title')}</span>
  </header>

  <main>
    <section>
      <h2 class="label">{t('copy.source')}</h2>
      <Dropdown
        value={scan?.root ?? ''}
        disabled={busy || copy.running}
        placeholder={sources.length ? t('source.pick') : t('card.none')}
        options={[
          ...sources.map((v) => ({ value: v.path, label: v.name })),
          { value: '__folder', label: t('source.choose'), action: true },
        ]}
        onchange={pick}
      />
      {#if busy}
        <p class="muted small">{t('source.reading')}</p>
      {:else if scan}
        <p class="muted small">
          {t(`card.kind.${scan.card ?? 'unknown'}` as Key)}
          {#if scan.totals.photos} · {t('count.photos', { n: scan.totals.photos })}{/if}
          {#if scan.totals.videos} · {t('count.videos', { n: scan.totals.videos })}{/if}
          {#if scan.totals.audio} · {t('count.audio', { n: scan.totals.audio })}{/if}
        </p>
      {:else if ejected}
        <p class="ok small">{t('quick.ejected')}</p>
      {/if}
    </section>

    <section>
      <h2 class="label">{t('quick.dest')}</h2>
      {#if dest}
        <button class="pick" title={dest} disabled={copy.running} onclick={chooseDest}>
          <span class="strong">{name(dest)}</span>
          <span class="path">{dest}</span>
        </button>
      {:else}
        <button class="btn" class:next={!!scan} onclick={chooseDest}>{t('destination.choose')}</button>
      {/if}
    </section>

    <section class="kinds">
      <Toggle bind:checked={() => all, setAll} label={t('kinds.all')} disabled={copy.running} />
      <hr />
      <Toggle bind:checked={kinds.photo} label={t('filter.photo')} disabled={copy.running} />
      <Toggle bind:checked={kinds.video} label={t('filter.video')} disabled={copy.running} />
      <Toggle bind:checked={kinds.audio} label={t('filter.audio')} disabled={copy.running} />
      <hr />
      <Toggle bind:checked={kinds.sidecars} label={t('kinds.sidecars')} disabled={copy.running} />
    </section>

    {#if plan && dest && scan}
      <p class="muted small folder" title={`${dest}/${plan.folder}`}>
        → {plan.folder} · {t('summary.files', { n: plan.count, size: bytes(plan.bytes) })}
      </p>
    {/if}
    {#if error}<p class="bad small">{error}</p>{/if}
  </main>

  <footer>
    {#if copy.running}
      <div class="bar"><div style:width="{pct}%"></div></div>
      <div class="row">
        <span class="muted small">{p ? `${p.filesDone} / ${p.filesTotal} · ${p.phase === 'verify' ? t('copy.st.verify') : t('copy.st.copy')}` : ''}</span>
        <span class="strong">{pct} %</span>
      </div>
      <button class="btn" onclick={cancelCopy}>{t('action.stop')}</button>
    {:else}
      <button class="btn-primary big" disabled={!canCopy} onclick={start}>{t(plan?.left ? 'action.startCopy' : 'action.copyAll')}</button>
    {/if}
    <button class="link" onclick={full}>{t('quick.full')}</button>
  </footer>

  {#if showReport && r}
    <div class="scrim">
      <div class="report">
        <div class="mark" class:fail={!ok}>{ok ? '✓' : '!'}</div>
        <h3>{r.cancelled ? t('quick.stopped') : ok ? t('quick.done') : t('quick.failed', { n: r.failed.length })}</h3>
        <p class="muted small">{t('summary.files', { n: r.files, size: bytes(r.bytes) })} · {duration(r.seconds)}</p>
        <p class="muted small folder">{copied}</p>
        <div class="actions">
          {#if ok && isDrive}
            <button class="btn-primary" onclick={async () => { await eject(); showReport = false; }}>{t('quick.eject')}</button>
          {/if}
          <button class="btn" onclick={() => revealItemInDir(`${dest}/${copied}`)}>{t('quick.show')}</button>
          <button class="btn" onclick={() => (showReport = false)}>{t('action.close')}</button>
        </div>
      </div>
    </div>
  {/if}
</div>

<style>
  .quick { height: 100%; display: flex; flex-direction: column; }
  header { height: 48px; flex-shrink: 0; display: flex; align-items: center; gap: 10px; padding: 0 18px; }
  header.mac { padding-left: 84px; }
  .logo { width: 20px; height: 20px; }
  .title { font-weight: 600; color: var(--text-strong); }
  main { flex: 1; min-height: 0; overflow: auto; padding: 8px 18px; display: flex; flex-direction: column; gap: 18px; }
  section { display: flex; flex-direction: column; gap: 8px; }
  .kinds { gap: 6px; }
  hr { border: none; border-top: 1px solid var(--line); margin: 2px 0; width: 100%; }
  .pick {
    display: flex; flex-direction: column; align-items: flex-start; gap: 2px; text-align: left;
    background: #262626; border: none; border-radius: 10px; padding: 10px 12px; min-width: 0;
  }
  .pick:hover:not(:disabled) { background: var(--raised); }
  .path { font-size: 11px; color: var(--text-muted); max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .next { background: var(--accent); border-color: var(--accent); color: #fff; font-weight: 600; }
  .folder { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  footer { flex-shrink: 0; padding: 14px 18px 18px; display: flex; flex-direction: column; gap: 10px; }
  .big { height: 44px; font-size: 14px; }
  .row { display: flex; justify-content: space-between; align-items: center; }
  .bar { height: 6px; border-radius: 3px; background: var(--raised); overflow: hidden; }
  .bar div { height: 100%; background: var(--accent); transition: width 0.2s; }
  .link { background: none; border: none; color: var(--text-muted); font-size: var(--size-small); align-self: center; }
  .link:hover { color: var(--text-strong); }
  .strong { color: var(--text-strong); font-weight: 600; }
  .small { font-size: var(--size-small); margin: 0; }
  .muted { color: var(--text-muted); }
  .ok { color: var(--ok); }
  .bad { color: #ff8a80; }
  .scrim { position: fixed; inset: 0; background: rgba(0, 0, 0, 0.55); display: grid; place-items: center; padding: 20px; }
  .report {
    width: 100%; background: #232323; border: 1px solid var(--line-strong); border-radius: 14px;
    padding: 22px; display: flex; flex-direction: column; align-items: center; gap: 8px; text-align: center;
    box-shadow: 0 12px 40px rgba(0, 0, 0, 0.5);
  }
  .report h3 { margin: 4px 0 0; color: var(--text-strong); font-size: 15px; }
  .mark { width: 40px; height: 40px; border-radius: 50%; display: grid; place-items: center; background: rgba(52, 199, 89, 0.15); color: #34c759; font-size: 20px; font-weight: 700; }
  .mark.fail { background: rgba(255, 138, 128, 0.15); color: #ff8a80; }
  .actions { display: flex; flex-direction: column; gap: 8px; width: 100%; margin-top: 8px; }
  .report .folder { max-width: 100%; }
</style>
