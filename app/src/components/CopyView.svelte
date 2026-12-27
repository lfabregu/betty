<script lang="ts">
  import { revealItemInDir } from '@tauri-apps/plugin-opener';
  import { copy, cancelCopy } from '../lib/copy.svelte';
  import { session } from '../lib/session.svelte';
  import { t } from '../lib/i18n.svelte';
  import { bytes, duration } from '../lib/format';
  import ReplaceLast from './ReplaceLast.svelte';

  let { canCopy, label, canAll, onstart, onall }: {
    canCopy: boolean; label: string; canAll: boolean; onstart: (replace?: boolean) => void; onall: () => void;
  } = $props();

  // While copying and for its report: the plan that copy started with.
  const plan = $derived(copy.plan ?? session.plan);
  const p = $derived(copy.progress);
  const r = $derived(copy.report);
  // Each copy has its own folder, stamped at the time of the copy.
  const folder = $derived(plan?.folder || '');
  const started = $derived(copy.running || !!r);
  const pct = $derived(r && !r.cancelled ? 100 : p && p.workTotal ? (p.workDone / p.workTotal) * 100 : 0);
  const stats = $derived.by(() => {
    if (!p || !copy.running) return null;
    const secs = (performance.now() - copy.startedAt) / 1000;
    if (secs < 0.5) return null;
    const rate = p.workDone / secs;
    return { speed: p.bytesDone / secs, eta: rate ? (p.workTotal - p.workDone) / rate : NaN };
  });
  const name = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;
  const failed = $derived(new Set(r?.failed.map((f) => f.file.split('/').slice(1).join('/')) ?? []));

  // Status of row i, from the copy's progress (files go in plan order).
  function status(i: number, dest: string): 'ok' | 'copy' | 'verify' | 'queue' | 'fail' {
    if (failed.has(dest)) return 'fail';
    if (!started) return 'queue';
    const done = r && !r.cancelled ? Infinity : (p?.filesDone ?? 0);
    if (i < done) return 'ok';
    if (i === done && copy.running) return p?.phase === 'verify' ? 'verify' : 'copy';
    return 'queue';
  }
  const ROWS = 400;
  const rows = $derived.by(() => {
    if (!plan) return [];
    // Keep the rows around the current file in view on very large cards.
    const at = Math.max(0, (p?.filesDone ?? 0) - 20);
    const from = started && plan.files.length > ROWS ? Math.min(at, plan.files.length - ROWS) : 0;
    return plan.files.slice(from, from + ROWS).map((f, j) => ({ f, i: from + j }));
  });
</script>

<div class="layout">
  <main class="panel center">
    <section class="overall">
      <div class="line">
        {#if r}
          <h1 class:ok={r.failed.length === 0 && !r.cancelled} class:bad={r.failed.length > 0}>
            {r.failed.length ? t('copy.failed', { n: r.failed.length }) : r.cancelled ? t('copy.cancelled') : t('copy.done')}
          </h1>
        {:else if copy.running}
          <h1>{pct.toFixed(0)} %</h1>
        {:else}
          <h1>{t('copy.ready')}</h1>
        {/if}
        {#if plan}
          <span class="muted">
            {#if p && started}{t('copy.files', { a: p.filesDone, b: p.filesTotal })} · {bytes(p.bytesDone)} / {bytes(p.bytesTotal)}
            {:else}{t('summary.files', { n: plan.count, size: bytes(plan.bytes) })}{/if}
          </span>
        {/if}
        {#if plan?.left}<span class="left">{t('summary.left', { n: plan.left })}</span>{/if}
        <span class="spacer"></span>
        {#if stats}<span class="muted">{bytes(stats.speed)}/s · {t('copy.eta', { t: duration(stats.eta) })}</span>{/if}
        {#if r}<span class="muted">{duration(r.seconds)}</span>{/if}
      </div>
      <div class="bar"><div style:width="{pct}%"></div></div>
    </section>

    <section class="cards">
      <div class="card">
        <div class="ct"><span class="strong">{session.scan ? name(session.scan.root) : '—'}</span><span class="ro">{t('card.readOnly')}</span></div>
        <div class="muted small">{t('copy.source')}</div>
      </div>
      {#each [[t('dest.work'), session.work], [t('dest.backup'), session.backup]] as [label, path]}
        {#if path}
          <div class="card">
            <div class="ct"><span class="strong">{name(path)}</span><span class="muted small">{label}</span></div>
            <div class="muted small path" title={path}>{path}/{folder}</div>
          </div>
        {/if}
      {/each}
      {#if !session.work}
        <div class="card warn">{t('dest.needed')}</div>
      {/if}
    </section>

    <section class="table">
      <div class="thead"><span>{t('copy.col.file')}</span><span>{t('copy.col.folder')}</span><span>{t('copy.col.size')}</span><span>{t('copy.col.status')}</span></div>
      <div class="tbody">
        {#each rows as { f, i } (f.source)}
          {@const st = status(i, f.dest)}
          {@const slash = f.dest.lastIndexOf('/')}
          <div class="tr">
            <span class="fname">{f.dest.slice(slash + 1)}</span>
            <span class="folder">{folder}/{f.dest.slice(0, Math.max(0, slash))}</span>
            <span class="size">{bytes(f.size)}</span>
            <span class="st {st}">{t(`copy.st.${st}`)}</span>
          </div>
        {/each}
        {#if plan && plan.files.length > rows.length}<div class="more muted">{t('copy.more', { n: plan.files.length - rows.length })}</div>{/if}
      </div>
    </section>
  </main>

  <aside class="panel right">
    <h2 class="label">{t('copy.report')}</h2>
    <div class="kv"><span>{t('copy.kv.verified')}</span><span class="ok">{r ? r.copied : (p?.filesDone ?? 0)}</span></div>
    <div class="kv"><span>{t('copy.kv.errors')}</span><span class:bad={!!r?.failed.length}>{r?.failed.length ?? 0}</span></div>
    <div class="kv"><span>{t('copy.kv.skipped')}</span><span>{r?.skipped ?? 0}</span></div>
    <div class="kv"><span>{t('copy.kv.renamed')}</span><span>{r?.renamed ?? 0}</span></div>
    <div class="kv"><span>{t('copy.kv.left')}</span><span>{plan?.left ?? 0}</span></div>
    <div class="kv"><span>{t('copy.kv.check')}</span><span>xxHash64</span></div>
    <div class="sep"></div>
    {#if r?.reports.length}
      {#each r.reports as path}
        <button class="btn" title={path} onclick={() => revealItemInDir(path)}>{t('copy.reveal')} · {name(path.replace(/[\\/][^\\/]*$/, ''))}</button>
      {/each}
    {/if}
    {#each r?.failed.slice(0, 8) ?? [] as f}
      <div class="fail"><span>{f.file}</span><span class="muted">{f.error}</span></div>
    {/each}
    <span class="spacer"></span>
    {#if copy.running}
      <button class="btn" onclick={cancelCopy}>{t('action.stop')}</button>
    {:else}
      {#if r && (r.cancelled || r.failed.length)}<span class="muted small">{t('copy.resumeHint')}</span>{/if}
      <button class="btn-primary" disabled={!canCopy} onclick={() => onstart()}>
        {session.plan?.resume ? t('copy.resume') : r ? t('copy.again') : label}
      </button>
      {#if canAll}<button class="btn all" onclick={onall}>{t('action.copyAll')}</button>{/if}
      {#if session.plan?.last && !session.plan.last.added && !session.model.addTo}
        <ReplaceLast folder={session.plan.last.folder} disabled={!canCopy} onreplace={() => onstart(true)} />
      {/if}
    {/if}
    {#if copy.error}<span class="bad small">{copy.error}</span>{/if}
  </aside>
</div>

<style>
  .layout { flex: 1; min-height: 0; display: flex; gap: var(--gap); padding: 0 var(--gap) var(--gap); }
  .center { flex: 1; min-width: 0; display: flex; flex-direction: column; overflow: hidden; }
  .right { width: 260px; flex-shrink: 0; padding: 16px; display: flex; flex-direction: column; gap: 10px; overflow: auto; }
  .overall { padding: 18px 20px 14px; display: flex; flex-direction: column; gap: 12px; }
  .line { display: flex; align-items: baseline; gap: 14px; flex-wrap: wrap; }
  h1 { margin: 0; font-size: 26px; font-weight: 600; color: var(--text-strong); font-variant-numeric: tabular-nums; }
  .bar { height: 6px; border-radius: 3px; background: var(--raised-2); overflow: hidden; }
  .bar div { height: 100%; background: var(--accent); transition: width 0.15s linear; }
  .cards { display: flex; gap: 10px; padding: 0 20px 14px; flex-wrap: wrap; }
  .card { flex: 1; min-width: 180px; background: #262626; border-radius: 10px; padding: 10px 12px; display: flex; flex-direction: column; gap: 4px; }
  .card.warn { color: #e0a050; justify-content: center; }
  .ct { display: flex; justify-content: space-between; gap: 8px; }
  .path { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ro { color: var(--ok); font-size: var(--size-small); }
  .table { flex: 1; min-height: 0; display: flex; flex-direction: column; border-top: 1px solid var(--line); }
  .thead, .tr {
    display: grid; grid-template-columns: minmax(130px, 1.2fr) minmax(0, 2fr) 80px 100px; gap: 12px; padding: 6px 20px;
  }
  .thead { font-size: 11px; color: var(--text-muted); border-bottom: 1px solid var(--line); }
  .tbody { flex: 1; overflow: auto; }
  .tr { border-bottom: 1px solid #262626; font-size: var(--size-small); }
  .fname { color: var(--text-strong); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .folder { color: var(--accent-text); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .size { text-align: right; color: var(--text-muted); font-variant-numeric: tabular-nums; }
  .st.ok { color: #5fb88a; }
  .st.copy, .st.verify { color: #4a8cff; }
  .st.queue { color: #8a8a8a; }
  .st.fail { color: #ff8a80; }
  .more { padding: 10px 20px; }
  .kv { display: flex; justify-content: space-between; font-size: var(--size-small); color: var(--text-muted); }
  .kv span:last-child { color: var(--text-strong); font-variant-numeric: tabular-nums; }
  .kv .ok { color: #5fb88a !important; }
  .bad { color: #ff8a80 !important; }
  .ok { color: var(--ok); }
  .sep { height: 1px; background: var(--line); margin: 4px 0; }
  .spacer { flex: 1; }
  .strong { color: var(--text-strong); font-weight: 600; }
  .small { font-size: var(--size-small); }
  .fail { display: flex; flex-direction: column; font-size: 11px; }
  .left { color: #e0a050; font-size: var(--size-small); }
  .right .btn { text-align: left; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .right .all { text-align: center; }
  .btn-primary { width: 100%; }
</style>
