<script lang="ts">
  import { revealItemInDir } from '@tauri-apps/plugin-opener';
  import { copy, cancelCopy } from '../lib/copy.svelte';
  import { t } from '../lib/i18n.svelte';
  import { bytes, duration } from '../lib/format';

  let { onnew }: { onnew: () => void } = $props();

  const p = $derived(copy.progress);
  const pct = $derived(p && p.workTotal ? (p.workDone / p.workTotal) * 100 : 0);
  // Speed in source bytes per second, ETA from the overall work left.
  const stats = $derived.by(() => {
    if (!p) return null;
    const secs = (performance.now() - copy.startedAt) / 1000;
    const speed = secs > 0.5 ? p.bytesDone / secs : 0;
    const rate = secs > 0.5 ? p.workDone / secs : 0;
    return { speed, eta: rate ? (p.workTotal - p.workDone) / rate : NaN };
  });
  const r = $derived(copy.report);
</script>

<div class="wrap">
  {#if copy.running || (!r && !copy.error)}
    <div class="box">
      <div class="title">
        <span class="strong">{p?.phase === 'verify' ? t('copy.verifying') : t('copy.copying')}</span>
        <span class="pct">{pct.toFixed(0)} %</span>
      </div>
      <div class="bar"><div style:width="{pct}%"></div></div>
      {#if p}
        <div class="stats muted">
          <span>{t('copy.files', { a: p.filesDone, b: p.filesTotal })}</span>
          <span>{bytes(p.bytesDone)} / {bytes(p.bytesTotal)}</span>
          {#if stats?.speed}<span>{bytes(stats.speed)}/s</span><span>{t('copy.eta', { t: duration(stats.eta) })}</span>{/if}
        </div>
        <div class="current muted">{p.current}</div>
      {/if}
      <button class="btn" onclick={cancelCopy}>{t('action.cancel')}</button>
    </div>
  {:else if r}
    <div class="box">
      <div class="title">
        {#if r.failed.length}
          <span class="strong bad">{t('copy.failed', { n: r.failed.length })}</span>
        {:else if r.cancelled}
          <span class="strong">{t('copy.cancelled')}</span>
        {:else}
          <span class="strong ok">{t('copy.done')}</span>
        {/if}
        <span class="muted">{duration(r.seconds)}</span>
      </div>
      <div class="stats muted">
        <span>{t('copy.verified', { n: r.copied })}</span>
        {#if r.skipped}<span>{t('copy.skipped', { n: r.skipped })}</span>{/if}
        {#if r.renamed}<span>{t('copy.renamed', { n: r.renamed })}</span>{/if}
        <span>{bytes(r.bytes)} · xxHash64</span>
      </div>
      {#each r.failed.slice(0, 20) as f}
        <div class="fail"><span>{f.file}</span><span class="muted">{f.error}</span></div>
      {/each}
      {#if r.reports.length}
        <div class="reports">
          <span class="label">{t('copy.report')}</span>
          {#each r.reports as path}
            <button class="link mono" title={t('copy.reveal')} onclick={() => revealItemInDir(path)}>{path}</button>
          {/each}
        </div>
      {/if}
      <div class="actions">
        {#if r.cancelled || r.failed.length}<span class="muted">{t('copy.resumeHint')}</span>{/if}
        <button class="btn" onclick={onnew}>{t('copy.back')}</button>
      </div>
    </div>
  {:else}
    <div class="box">
      <span class="strong bad">{copy.error}</span>
      <div class="actions"><button class="btn" onclick={onnew}>{t('copy.back')}</button></div>
    </div>
  {/if}
</div>

<style>
  .wrap { height: 100%; display: grid; place-items: center; padding: 24px; overflow: auto; }
  .box { width: min(560px, 100%); display: flex; flex-direction: column; gap: 14px; }
  .title { display: flex; justify-content: space-between; align-items: baseline; }
  .strong { color: var(--text-strong); font-weight: 600; font-size: 15px; }
  .ok { color: var(--ok); }
  .bad { color: #ff8a80; }
  .pct { font-variant-numeric: tabular-nums; color: var(--text-strong); }
  .bar { height: 6px; border-radius: 3px; background: var(--raised-2); overflow: hidden; }
  .bar div { height: 100%; background: var(--accent); transition: width 0.15s linear; }
  .stats { display: flex; flex-wrap: wrap; gap: 6px 18px; font-variant-numeric: tabular-nums; }
  .current { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .fail { display: flex; flex-direction: column; font-size: var(--size-small); }
  .reports { display: flex; flex-direction: column; gap: 4px; }
  .mono { font-family: var(--mono); font-size: 11px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; user-select: text; }
  .link { background: none; border: none; padding: 0; text-align: left; color: var(--accent-text); }
  .link:hover { text-decoration: underline; }
  .actions { display: flex; justify-content: flex-end; align-items: center; gap: 12px; }
  .btn { align-self: flex-start; }
  .actions .btn { align-self: auto; }
</style>
