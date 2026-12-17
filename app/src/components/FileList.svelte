<script lang="ts">
  import type { Plan } from '../lib/engine';
  import { t, i18n } from '../lib/i18n.svelte';
  import { bytes } from '../lib/format';

  let { plan }: { plan: Plan } = $props();

  // Files grouped by the folder they will land in.
  const groups = $derived.by(() => {
    const map = new Map<string, Plan['files']>();
    for (const f of plan.files) {
      const i = f.dest.lastIndexOf('/');
      const folder = i < 0 ? '' : f.dest.slice(0, i);
      map.set(folder, [...(map.get(folder) ?? []), f]);
    }
    return [...map.entries()];
  });

  const fileName = (p: string) => p.slice(p.lastIndexOf('/') + 1);
  const time = (s: number | null) =>
    s ? new Date(s * 1000).toLocaleString(i18n.lang, { dateStyle: 'short', timeStyle: 'short' }) : '';
</script>

<div class="list">
  {#each groups as [folder, files] (folder)}
    <div class="group">
      <div class="folder">
        <span class="path">{plan.project || '…'}/{folder}</span>
        <span class="muted">{t('summary.files', { n: files.length, size: bytes(files.reduce((a, f) => a + f.size, 0)) })}</span>
      </div>
      {#each files as f (f.source)}
        <div class="row">
          <span class="kind {f.kind}"></span>
          <span class="name">{fileName(f.dest)}</span>
          <span class="muted src">{f.source}</span>
          <span class="muted">{time(f.modified)}</span>
          <span class="muted size">{bytes(f.size)}</span>
        </div>
      {/each}
    </div>
  {/each}
  {#if plan.skipped}
    <p class="muted foot">{t('plan.skipped', { n: plan.skipped })}</p>
  {/if}
</div>

<style>
  .list { height: 100%; overflow: auto; padding: 8px 16px 16px; }
  .group { margin-top: 12px; }
  .folder {
    position: sticky; top: -8px; display: flex; justify-content: space-between; gap: 12px;
    padding: 8px 4px; background: var(--panel); border-bottom: 1px solid var(--line);
  }
  .path { font-weight: 600; color: var(--text-strong); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .row {
    display: grid; grid-template-columns: 8px minmax(120px, 1fr) minmax(0, 2fr) auto 72px;
    gap: 12px; align-items: center; padding: 5px 4px; border-bottom: 1px solid #262626;
  }
  .row:hover { background: #262626; }
  .src { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .size { text-align: right; font-variant-numeric: tabular-nums; }
  .kind { width: 8px; height: 8px; border-radius: 2px; background: var(--text-muted); }
  .kind.photo { background: #6fa8ff; }
  .kind.video { background: #e0a050; }
  .kind.audio { background: #7fcf9f; }
  .kind.sidecar { background: #555; }
  .foot { padding: 12px 4px; }
</style>
