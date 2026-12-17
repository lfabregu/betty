<script lang="ts">
  import { run, type StructureState, type Folder } from '../lib/engine';
  import { t } from '../lib/i18n.svelte';

  let { model = $bindable<StructureState>(), project = $bindable('') }: { model: StructureState; project?: string } = $props();
  let newName = $state('');

  const folders = $derived(model.structure.folders);

  function depth(f: Folder): number {
    let d = 0;
    let p = f.parent;
    while (p !== null) {
      d++;
      p = folders.find((x) => x.id === p)?.parent ?? null;
    }
    return d;
  }

  // Parents first, children right under them.
  const ordered = $derived.by(() => {
    const out: Folder[] = [];
    const walk = (parent: number | null) => {
      for (const f of folders.filter((x) => x.parent === parent)) {
        out.push(f);
        walk(f.id);
      }
    };
    walk(null);
    return out;
  });

  async function add(e: SubmitEvent) {
    e.preventDefault();
    if (!newName.trim()) return;
    model = await run('structure.apply', { op: 'add', name: newName, parent: null, rule: { type: 'fixed' } });
    newName = '';
  }

  async function clear() {
    model = await run('structure.clear');
  }
</script>

<div class="top">
  <label>
    <span class="label">{t('project')}</span>
    <input class="field" bind:value={project} placeholder="2026-06-14_Project" spellcheck="false" />
  </label>
  <div class="row">
    <label class="grow">
      <span class="label">{t('preset')}</span>
      <select class="field"><option>{t('preset.none')}</option></select>
    </label>
    <button class="btn" onclick={clear} disabled={!folders.length}>{t('action.clear')}</button>
  </div>
</div>

<div class="tree">
  <h2 class="label">{t('structure')}</h2>
  {#if !folders.length}
    <p class="empty">{t('structure.empty')}</p>
  {/if}
  {#each ordered as f (f.id)}
    <div class="node" style:padding-left="{8 + depth(f) * 16}px">
      <svg width="14" height="14" viewBox="0 0 14 14" fill="none" stroke="currentColor" stroke-width="1.3" aria-hidden="true"><path d="M1.5 3.5a1 1 0 011-1h3l1.5 1.5h4.5a1 1 0 011 1v5.5a1 1 0 01-1 1h-9a1 1 0 01-1-1z"/></svg>
      <span>{f.name}</span>
    </div>
  {/each}
  <form onsubmit={add}>
    <input class="field" placeholder={t('folder.name')} aria-label={t('folder.name')} bind:value={newName} />
    <button class="btn" aria-label={t('action.addFolder')} title={t('action.addFolder')}>+</button>
  </form>
</div>

<style>
  .top { padding: 14px; display: flex; flex-direction: column; gap: 12px; border-bottom: 1px solid var(--line); }
  label { display: flex; flex-direction: column; gap: 6px; }
  .row { display: flex; gap: 8px; align-items: flex-end; }
  .grow { flex: 1; }
  .tree { padding: 12px 14px; display: flex; flex-direction: column; gap: 2px; overflow: auto; }
  .tree h2 { margin-bottom: 8px; }
  .empty {
    margin: 0 0 8px; padding: 20px 12px; border: 1px dashed var(--line-strong); border-radius: 10px;
    color: var(--text-muted); text-align: center; font-size: var(--size-small);
  }
  .node { display: flex; align-items: center; gap: 8px; padding: 6px 8px; border-radius: 7px; color: var(--text); }
  .node svg { color: var(--text-muted); }
  form { display: flex; gap: 6px; margin-top: 8px; }
</style>
