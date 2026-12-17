<script lang="ts">
  import { run, type Folder, type Rule } from '../lib/engine';
  import { session, apply, clear, assign, loadStructure } from '../lib/session.svelte';
  import { t, i18n, type Key } from '../lib/i18n.svelte';

  const folders = $derived(session.model.structure.folders);
  let current = $state<number | null>(null);
  let newName = $state('');
  let editing = $state<number | null>(null);
  let dropOn = $state<number | null>(null);
  let presets = $state<{ id: string; name: string }[]>([]);
  let preset = $state('');

  $effect(() => {
    run<{ id: string; name: string }[]>('presets.list', { lang: i18n.lang }).then((p) => (presets = p));
  });

  async function loadPreset() {
    if (!preset) return;
    session.model = await run('presets.load', { id: preset, lang: i18n.lang });
    await loadStructure();
  }

  // Parents first, children right under them, with their depth.
  const ordered = $derived.by(() => {
    const out: { f: Folder; depth: number }[] = [];
    const walk = (parent: number | null, depth: number) => {
      for (const f of folders.filter((x) => x.parent === parent)) {
        out.push({ f, depth });
        walk(f.id, depth + 1);
      }
    };
    walk(null, 0);
    return out;
  });

  const selectedFolder = $derived(folders.find((f) => f.id === current) ?? null);

  // The rules offered in the panel. Camera, codec and frame-rate rules come
  // with metadata reading.
  const RULES: { id: string; rule: Rule }[] = [
    { id: 'manual', rule: { type: 'manual' } },
    { id: 'photo', rule: { type: 'match', by: 'kind', kind: 'photo' } },
    { id: 'video', rule: { type: 'match', by: 'kind', kind: 'video' } },
    { id: 'audio', rule: { type: 'match', by: 'kind', kind: 'audio' } },
    { id: 'raw', rule: { type: 'match', by: 'photoFormat', format: 'raw' } },
    { id: 'jpeg', rule: { type: 'match', by: 'photoFormat', format: 'jpeg' } },
    { id: 'fixed', rule: { type: 'fixed' } },
  ];
  const ruleId = (r: Rule) =>
    RULES.find((x) => JSON.stringify(x.rule) === JSON.stringify(r))?.id ?? (r.type === 'match' ? 'auto' : r.type);
  const chip = (r: Rule) => (r.type === 'manual' ? 'manual' : r.type === 'fixed' ? 'fixed' : 'auto');

  async function add(e: SubmitEvent) {
    e.preventDefault();
    if (!newName.trim()) return;
    await apply({ op: 'add', name: newName, parent: current, rule: { type: 'manual' } });
    newName = '';
  }

  async function rename(f: Folder, name: string) {
    editing = null;
    if (name.trim() && name !== f.name) await apply({ op: 'rename', id: f.id, name });
  }

  async function remove(f: Folder) {
    if (current === f.id) current = null;
    await apply({ op: 'remove', id: f.id });
  }

  async function setRule(id: string) {
    const r = RULES.find((x) => x.id === id);
    if (selectedFolder && r) await apply({ op: 'setRule', id: selectedFolder.id, rule: r.rule });
  }

  function drop(e: DragEvent, f: Folder) {
    e.preventDefault();
    dropOn = null;
    if (f.rule.type === 'manual' && session.selected.size) assign(session.selected, f.name);
  }
</script>

<div class="top">
  <label>
    <span class="label">{t('project')}</span>
    <input class="field" bind:value={session.project} placeholder="2026-06-14_Project" spellcheck="false" />
  </label>
  <div class="row">
    <label class="grow">
      <span class="label">{t('preset')}</span>
      <select class="field" bind:value={preset} onchange={loadPreset}>
        <option value="">{t('preset.none')}</option>
        {#each presets as p}<option value={p.id}>{p.name}</option>{/each}
      </select>
    </label>
    <button class="btn" onclick={() => { preset = ''; current = null; clear(); }} disabled={!folders.length && !session.model.canUndo}>{t('action.clear')}</button>
  </div>
</div>

<div class="tree">
  <div class="head">
    <h2 class="label">{t('structure')}</h2>
  </div>
  {#if !folders.length}
    <p class="empty">{t('structure.empty')}</p>
  {/if}
  {#each ordered as { f, depth } (f.id)}
    <div
      class="node"
      class:current={current === f.id}
      class:drop={dropOn === f.id}
      style:padding-left="{6 + depth * 16}px"
      role="treeitem"
      aria-selected={current === f.id}
      tabindex="0"
      onclick={() => (current = current === f.id ? null : f.id)}
      onkeydown={(e) => e.key === 'Enter' && (editing = f.id)}
      ondblclick={() => (editing = f.id)}
      ondragover={(e) => {
        if (f.rule.type !== 'manual') return;
        e.preventDefault();
        dropOn = f.id;
      }}
      ondragleave={() => dropOn === f.id && (dropOn = null)}
      ondrop={(e) => drop(e, f)}
    >
      <svg width="14" height="14" viewBox="0 0 14 14" fill="none" stroke="currentColor" stroke-width="1.3" aria-hidden="true"><path d="M1.5 3.5a1 1 0 011-1h3l1.5 1.5h4.5a1 1 0 011 1v5.5a1 1 0 01-1 1h-9a1 1 0 01-1-1z"/></svg>
      {#if editing === f.id}
        <!-- svelte-ignore a11y_autofocus -->
        <input
          class="rename"
          autofocus
          value={f.name}
          onclick={(e) => e.stopPropagation()}
          onblur={(e) => rename(f, e.currentTarget.value)}
          onkeydown={(e) => {
            if (e.key === 'Enter') e.currentTarget.blur();
            if (e.key === 'Escape') editing = null;
          }}
        />
      {:else}
        <span class="name">{f.name}</span>
      {/if}
      <span class="chip {chip(f.rule)}">{t(`rule.${ruleId(f.rule)}` as Key)}</span>
      <span class="count">{f.rule.type === 'fixed' ? '' : (session.model.counts[f.id] ?? 0)}</span>
      <button class="del" title={t('action.remove')} aria-label={t('action.remove')} onclick={(e) => { e.stopPropagation(); remove(f); }}>×</button>
    </div>
  {/each}

  {#if selectedFolder}
    <label class="rule">
      <span class="label">{t('rule.title', { name: selectedFolder.name })}</span>
      <select class="field" value={ruleId(selectedFolder.rule)} onchange={(e) => setRule(e.currentTarget.value)}>
        {#each RULES as r}<option value={r.id}>{t(`rule.long.${r.id}` as Key)}</option>{/each}
      </select>
    </label>
  {/if}

  <form onsubmit={add}>
    <input
      class="field"
      placeholder={selectedFolder ? t('folder.inside', { name: selectedFolder.name }) : t('folder.name')}
      aria-label={t('folder.name')}
      bind:value={newName}
    />
    <button class="btn" aria-label={t('action.addFolder')} title={t('action.addFolder')}>+</button>
  </form>
  {#if folders.some((f) => f.rule.type === 'manual')}
    <p class="tip">{t('structure.dragTip')}</p>
  {/if}
</div>

<div class="legend">
  <span><i class="auto"></i>{t('legend.auto')}</span>
  <span><i class="manual"></i>{t('legend.manual')}</span>
  <span><i class="fixed"></i>{t('legend.fixed')}</span>
</div>

<style>
  .top { padding: 14px; display: flex; flex-direction: column; gap: 12px; border-bottom: 1px solid var(--line); }
  label { display: flex; flex-direction: column; gap: 6px; }
  .row { display: flex; gap: 8px; align-items: flex-end; }
  .grow { flex: 1; }
  .tree { flex: 1; min-height: 0; padding: 12px 10px; display: flex; flex-direction: column; gap: 1px; overflow: auto; }
  .head { display: flex; justify-content: space-between; align-items: center; padding: 0 4px 8px; }
  .empty {
    margin: 0 4px 8px; padding: 20px 12px; border: 1px dashed var(--line-strong); border-radius: 10px;
    color: var(--text-muted); text-align: center; font-size: var(--size-small);
  }
  .node {
    display: flex; align-items: center; gap: 7px; padding: 5px 6px; border-radius: 7px;
    color: var(--text); cursor: default; outline: none;
  }
  .node:hover { background: #2a2a2a; }
  .node.current { background: var(--accent-soft); }
  .node.current svg { color: var(--accent-text); }
  .node.drop { background: #3b3150; box-shadow: inset 0 0 0 1.5px #b08ad9; }
  .node svg { color: var(--text-muted); flex-shrink: 0; }
  .name { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .rename { flex: 1; min-width: 0; background: var(--raised-2); border: 1px solid var(--accent); border-radius: 5px; padding: 1px 5px; }
  .chip { font-size: 10px; padding: 1px 6px; border-radius: 4px; white-space: nowrap; }
  .chip.auto { background: var(--rule-auto); color: #b9cdf5; }
  .chip.manual { background: var(--rule-manual); color: #dccbf0; }
  .chip.fixed { background: #333; color: #b3b3b3; }
  .count { width: 30px; text-align: right; font-size: 11px; color: var(--text-muted); font-variant-numeric: tabular-nums; }
  .del { border: none; background: none; color: var(--text-muted); width: 16px; padding: 0; opacity: 0; }
  .node:hover .del { opacity: 1; }
  .del:hover { color: #ff8a80; }
  .rule { margin: 10px 4px 0; }
  form { display: flex; gap: 6px; margin: 10px 4px 0; }
  .tip { margin: 10px 4px 0; font-size: 11px; color: var(--text-muted); }
  .legend { display: flex; gap: 14px; padding: 10px 14px; border-top: 1px solid var(--line); font-size: 11px; color: var(--text-muted); }
  .legend i { display: inline-block; width: 8px; height: 8px; border-radius: 2px; margin-right: 5px; }
  .legend .auto { background: #4a6aa8; }
  .legend .manual { background: #8a6aad; }
  .legend .fixed { background: #555; }
</style>
