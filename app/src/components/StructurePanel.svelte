<script lang="ts">
  import { run, type Folder, type Rule } from '../lib/engine';
  import { session, apply, clear, assign, loadStructure, openDerush, closeDerush } from '../lib/session.svelte';
  import { t, i18n, type Key } from '../lib/i18n.svelte';
  import { open as openFile, save as saveFile } from '@tauri-apps/plugin-dialog';
  import Dropdown from './Dropdown.svelte';

  const folders = $derived(session.model.structure.folders);
  let current = $state<number | null>(null);
  let newName = $state('');
  let editing = $state<number | null>(null);
  let dropOn = $state<number | null>(null);
  type Preset = { id: string; name: string; user: boolean };
  let presets = $state<Preset[]>([]);
  let preset = $state('');
  let saving = $state(false);
  let presetName = $state('');

  const listPresets = () => run<Preset[]>('presets.list', { lang: i18n.lang }).then((p) => (presets = p));
  $effect(() => {
    void i18n.lang;
    listPresets();
  });
  const builtIn = $derived(presets.filter((p) => !p.user));
  const mine = $derived(presets.filter((p) => p.user));
  const current_ = $derived(presets.find((p) => p.id === preset));

  // Save the structure on screen as one of my presets (kept after quitting).
  async function savePreset(e: SubmitEvent) {
    e.preventDefault();
    const name = presetName.trim();
    if (!name) return;
    const r = await run<{ id: string }>('presets.save', { name });
    await listPresets();
    preset = r.id;
    presetName = '';
    saving = false;
  }

  let note = $state('');
  const addTo = $derived(session.model.addTo ?? null);
  async function pickDerush() {
    const path = await openFile({ directory: true, title: t('derush.pick') });
    if (typeof path !== 'string') return;
    try {
      await openDerush(path);
    } catch {
      flash(t('derush.bad'));
    }
  }

  const flash = (text: string) => {
    note = text;
    setTimeout(() => note === text && (note = ''), 3000);
  };

  async function presetAction(v: string) {
    if (v === '__save') {
      presetName = current_?.user ? current_.name : '';
      saving = true;
    } else if (v === '__import') {
      const path = await openFile({ filters: [{ name: 'Betty preset', extensions: ['json'] }] });
      if (typeof path !== 'string') return;
      try {
        const r = await run<{ id: string }>('presets.import', { path });
        await listPresets();
        preset = r.id;
        await loadPreset();
        flash(t('preset.imported'));
      } catch {
        flash(t('preset.bad'));
      }
    } else if (v === '__export') {
      const name = current_?.name ?? (session.project || 'Preset');
      const path = await saveFile({ defaultPath: `${name}.json`, filters: [{ name: 'Betty preset', extensions: ['json'] }] });
      if (!path) return;
      await run('presets.export', { id: '', path });
      flash(t('preset.exported'));
    } else if (v === '__delete') {
      await deletePreset();
    } else {
      preset = v;
      await loadPreset();
    }
  }

  async function deletePreset() {
    if (!current_?.user) return;
    await run('presets.delete', { id: current_.id });
    preset = '';
    await listPresets();
  }

  async function loadPreset() {
    if (!preset) {
      current = null;
      await clear();
      return;
    }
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
    { id: 'camera', rule: { type: 'splitBy', by: 'camera' } },
    { id: 'fixed', rule: { type: 'fixed' } },
  ];
  // Compare rules by content: key order differs between engine and interface.
  const same = (a: Rule, b: Rule) => {
    const ka = Object.keys(a) as (keyof Rule)[];
    return ka.length === Object.keys(b).length && ka.every((k) => a[k] === b[k]);
  };
  const ruleId = (r: Rule) => RULES.find((x) => same(x.rule, r))?.id ?? (r.type === 'match' ? 'auto' : r.type);
  const chip = (r: Rule) => (r.type === 'splitBy' ? 'camera' : r.type === 'manual' ? 'manual' : r.type === 'fixed' ? 'fixed' : 'auto');

  // One folder per camera, inside the selected folder.
  const addCamera = () => apply({ op: 'add', name: t('rule.camera'), parent: current, rule: { type: 'splitBy', by: 'camera' } });

  // Folders move by drag and drop (onto another folder, or the empty area
  // for the top level). Thumbnails dropped on a Moment folder go in it.
  let dragging = $state<number | null>(null);
  const canMove = (to: number | null) =>
    dragging !== null && dragging !== to && (to === null || !under(to, dragging));
  const under = (id: number, root: number): boolean => {
    for (let f = folders.find((x) => x.id === id); f; f = folders.find((x) => x.id === f!.parent)) if (f.id === root) return true;
    return false;
  };
  async function moveTo(to: number | null) {
    const id = dragging;
    dragging = null;
    dropOn = null;
    if (id === null || !canMove(to) || folders.find((f) => f.id === id)?.parent === to) return;
    await apply({ op: 'move', id, parent: to });
  }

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
    e.stopPropagation();
    if (dragging !== null) return void moveTo(f.id);
    dropOn = null;
    if (f.rule.type === 'manual' && session.selected.size) assign(session.selected, f.name);
  }
</script>

<div class="top">
  <label>
    <span class="label">{t('project')}</span>
    {#if addTo}
      <div class="addto">
        <span class="strong" title={`${addTo.root}/${addTo.name}`}>{t('derush.into', { name: addTo.name })}</span>
        <button class="x" title={t('derush.close')} onclick={closeDerush}>×</button>
      </div>
    {:else}
      <input class="field" bind:value={session.project} placeholder={t('project.placeholder')} spellcheck="false" />
    {/if}
  </label>
  {#if !addTo}
    <button class="link" onclick={pickDerush}>{t('derush.add')}</button>
  {/if}
  <div class="row">
    <label class="grow">
      <span class="label">{t('preset')}</span>
      <Dropdown
        value={preset}
        options={[
          { value: '', label: t('preset.none') },
          ...builtIn.map((p) => ({ value: p.id, label: p.name })),
          ...mine.map((p) => ({ value: p.id, label: p.name, group: t('preset.mine') })),
          { value: '__save', label: t('preset.saveAs'), action: true, disabled: !folders.length },
          { value: '__import', label: t('preset.import'), action: true },
          { value: '__export', label: t('preset.export'), action: true, disabled: !folders.length },
          ...(current_?.user ? [{ value: '__delete', label: t('preset.deleteNamed', { name: current_.name }), action: true }] : []),
        ]}
        onchange={presetAction}
      />
    </label>
    <button class="btn" onclick={() => { preset = ''; current = null; clear(); }} disabled={!folders.length && !session.model.canUndo}>{t('action.clear')}</button>
  </div>
  {#if saving}
    <form class="save" onsubmit={savePreset}>
      <!-- svelte-ignore a11y_autofocus -->
      <input class="field" autofocus placeholder={t('preset.name')} bind:value={presetName} onkeydown={(e) => e.key === 'Escape' && (saving = false)} />
      <button class="btn">{t('preset.save')}</button>
    </form>
  {/if}
  {#if note}<p class="note">{note}</p>{/if}
</div>

<div
  class="tree"
  role="tree"
  tabindex="-1"
  onclick={(e) => e.target === e.currentTarget && (current = null)}
  onkeydown={(e) => e.key === 'Escape' && (current = null)}
  ondragover={(e) => dragging !== null && e.preventDefault()}
  ondrop={(e) => { if (dragging !== null) { e.preventDefault(); moveTo(null); } }}
>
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
      draggable={editing !== f.id}
      ondragstart={(e) => { dragging = f.id; e.dataTransfer?.setData('text/plain', ''); }}
      ondragend={() => { dragging = null; dropOn = null; }}
      ondragover={(e) => {
        if (dragging !== null ? !canMove(f.id) : f.rule.type !== 'manual') return;
        e.preventDefault();
        dropOn = f.id;
      }}
      ondragleave={() => dropOn === f.id && (dropOn = null)}
      ondrop={(e) => drop(e, f)}
    >
      {#if f.rule.type === 'splitBy'}
        <svg class="cam" width="14" height="14" viewBox="0 0 14 14" fill="none" stroke="currentColor" stroke-width="1.3" aria-hidden="true"><rect x="1.5" y="4" width="8" height="6.5" rx="1.2"/><path d="M9.5 6.5l3-1.7v5.4l-3-1.7"/></svg>
      {:else}
        <svg width="14" height="14" viewBox="0 0 14 14" fill="none" stroke="currentColor" stroke-width="1.3" aria-hidden="true"><path d="M1.5 3.5a1 1 0 011-1h3l1.5 1.5h4.5a1 1 0 011 1v5.5a1 1 0 01-1 1h-9a1 1 0 01-1-1z"/></svg>
      {/if}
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
    <div class="rule">
      <div class="ruleHead">
        <span class="label">{t('rule.title', { name: selectedFolder.name })}</span>
        <button class="x" title={t('action.done')} aria-label={t('action.done')} onclick={() => (current = null)}>×</button>
      </div>
      <Dropdown
        value={ruleId(selectedFolder.rule)}
        options={RULES.map((r) => ({ value: r.id, label: t(`rule.long.${r.id}` as Key) }))}
        onchange={setRule}
      />
    </div>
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
  <button class="camBtn" type="button" title={t('camera.tip')} onclick={addCamera}>
    <svg width="13" height="13" viewBox="0 0 14 14" fill="none" stroke="currentColor" stroke-width="1.3" aria-hidden="true"><rect x="1.5" y="4" width="8" height="6.5" rx="1.2"/><path d="M9.5 6.5l3-1.7v5.4l-3-1.7"/></svg>
    + {t('action.addCamera')}{#if selectedFolder}<span class="in">&nbsp;· {selectedFolder.name}</span>{/if}
  </button>
  {#if folders.some((f) => f.rule.type === 'manual')}
    <p class="tip">{t('structure.dragTip')}</p>
  {/if}
  {#if folders.length > 1}
    <p class="tip">{t('structure.moveTip')}</p>
  {/if}
</div>

<div class="legend">
  <span><i class="auto"></i>{t('legend.auto')}</span>
  <span><i class="manual"></i>{t('legend.manual')}</span>
  <span><i class="camera"></i>{t('legend.camera')}</span>
  <span><i class="fixed"></i>{t('legend.fixed')}</span>
</div>

<style>
  .top { padding: 14px; display: flex; flex-direction: column; gap: 12px; border-bottom: 1px solid var(--line); }
  label { display: flex; flex-direction: column; gap: 6px; }
  .row { display: flex; gap: 8px; align-items: flex-end; }
  .grow { flex: 1; }
  .save { display: flex; gap: 6px; margin: 0; }
  .presetActions { display: flex; gap: 14px; margin-top: -4px; }
  .link { background: none; border: none; padding: 0; font-size: var(--size-small); color: var(--accent-text); }
  .link:disabled { color: var(--text-muted); }
  .link.danger { color: var(--text-muted); }
  .link.danger:hover { color: #ff8a80; }
  .tree { flex: 1; min-height: 0; padding: 12px 10px; display: flex; flex-direction: column; gap: 1px; overflow: auto; }
  .head { display: flex; justify-content: space-between; align-items: center; padding: 0 4px 8px; }
  .empty {
    margin: 0 4px 8px; padding: 20px 12px; border: 1px dashed var(--line-strong); border-radius: 10px;
    color: var(--text-muted); text-align: center; font-size: var(--size-small);
  }
  .node {
    display: flex; align-items: center; gap: 7px; padding: 5px 6px; border-radius: 7px;
    color: var(--text); cursor: default; outline: none; user-select: none; -webkit-user-select: none;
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
  .chip.camera { background: #1f4a45; color: #a6e3d8; }
  .node svg.cam { color: #6fc7b8; }
  .camBtn {
    display: flex; align-items: center; gap: 6px; margin: 8px 4px 0; padding: 5px 8px; align-self: flex-start;
    background: none; border: 1px dashed var(--line-strong); border-radius: 7px; color: var(--text-muted); font-size: 11px;
  }
  .camBtn:hover { color: #a6e3d8; border-color: #6fc7b8; }
  .camBtn .in { color: var(--text-muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; max-width: 120px; }
  .count { width: 30px; text-align: right; font-size: 11px; color: var(--text-muted); font-variant-numeric: tabular-nums; }
  .del { border: none; background: none; color: var(--text-muted); width: 16px; padding: 0; opacity: 0; }
  .node:hover .del { opacity: 1; }
  .del:hover { color: #ff8a80; }
  .rule { margin: 10px 4px 0; display: flex; flex-direction: column; gap: 6px; }
  .ruleHead { display: flex; justify-content: space-between; align-items: center; }
  .x { background: none; border: none; color: var(--text-muted); font-size: 15px; line-height: 1; padding: 0 2px; }
  .x:hover { color: var(--text-strong); }
  .note { margin: 0; font-size: var(--size-small); color: var(--ok); }
  form { display: flex; gap: 6px; margin: 10px 4px 0; }
  .tip { margin: 10px 4px 0; font-size: 11px; color: var(--text-muted); }
  .legend { display: flex; gap: 14px; padding: 10px 14px; border-top: 1px solid var(--line); font-size: 11px; color: var(--text-muted); }
  .legend i { display: inline-block; width: 8px; height: 8px; border-radius: 2px; margin-right: 5px; }
  .legend .auto { background: #4a6aa8; }
  .legend .manual { background: #8a6aad; }
  .legend .fixed { background: #555; }
  .legend .camera { background: #3f9486; }
  .addto {
    display: flex; align-items: center; justify-content: space-between; gap: 8px; padding: 8px 10px;
    border-radius: var(--radius); background: var(--accent-soft); color: var(--accent-text); font-size: 12px;
  }
  .addto .strong { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .addto .x { background: none; border: none; color: var(--accent-text); font-size: 15px; line-height: 1; padding: 0 2px; }
  .link { align-self: flex-start; background: none; border: none; padding: 0; color: var(--accent-text); font-size: var(--size-small); }
  .link:hover { text-decoration: underline; }
</style>
