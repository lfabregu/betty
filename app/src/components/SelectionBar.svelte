<script lang="ts">
  import { session, include, assign, addMoment, anchor, untick } from '../lib/session.svelte';
  import { t } from '../lib/i18n.svelte';
  import Dropdown from './Dropdown.svelte';

  let { extra = '' }: { extra?: string } = $props();

  const sel = $derived(session.files.filter((f) => session.selected.has(f.key)));
  const allExcluded = $derived(sel.length > 0 && sel.every((f) => f.excluded));
  let target = $state('');
  let naming = $state(false);
  let newName = $state('');

  async function move() {
    if (target && target !== '__new') await done((keys) => assign(keys, target));
  }

  // The ticked files are dealt with: untick them, ready for the next ones.
  async function done(action: (keys: string[]) => Promise<void>) {
    const keys = [...session.selected];
    await action(keys);
    untick(keys);
  }

  async function create(e: SubmitEvent) {
    e.preventDefault();
    if (!newName.trim()) return;
    await done((keys) => addMoment(newName.trim(), keys));
    target = newName.trim();
    newName = '';
    naming = false;
  }
</script>

{#if session.selected.size}
  <div class="bar">
    <span class="strong">{t('sel.count', { n: session.selected.size })}</span>
    <button class="clear" onclick={() => (session.selected = new Set())}>{t('sel.none')}</button>
    {#if extra}<span class="muted">{extra}</span>{/if}
    <span class="spacer"></span>
    {#if session.model.addTo && sel.length === 1 && session.model.moments.length}
      <div class="move">
        {t('derush.anchor')}
        <div class="pick">
          <Dropdown
            value=""
            placeholder={t('sel.pick')}
            options={[
              ...session.model.moments.map((m) => ({ value: m, label: m })),
              { value: '__order', label: t('derush.byOrder'), action: true },
            ]}
            onchange={(v) => (v === '__order' ? anchor(null, null) : anchor(sel[0].key, v))}
          />
        </div>
      </div>
    {/if}
    <button class="btn" onclick={() => done((keys) => include(keys, allExcluded))}>
      {allExcluded ? t('sel.include') : t('sel.exclude')}
    </button>
    {#if naming}
      <form onsubmit={create}>
        <!-- svelte-ignore a11y_autofocus -->
        <input class="field" autofocus placeholder={t('moment.name')} bind:value={newName} onkeydown={(e) => e.key === 'Escape' && (naming = false)} />
        <button class="btn-small primary">{t('action.ok')}</button>
      </form>
    {:else}
      <div class="move">
        {t('sel.moveTo')}
        <div class="pick">
          <Dropdown
            up
            value={target}
            placeholder={t('sel.pick')}
            options={[
              ...session.model.moments.map((m) => ({ value: m, label: m })),
              { value: '__new', label: t('moment.new'), action: true },
            ]}
            onchange={(v) => {
              target = v;
              if (v === '__new') naming = true;
            }}
          />
        </div>
      </div>
      <button class="btn-small primary" disabled={!target} onclick={move}>{t('sel.assign')}</button>
      {#if sel.some((f) => f.moment)}
        <button class="btn" onclick={() => assign(session.selected, null)}>{t('sel.unassign')}</button>
      {/if}
    {/if}
  </div>
{/if}

<style>
  .bar {
    display: flex; align-items: center; gap: 12px; padding: 10px 14px; flex-wrap: wrap;
    background: var(--raised); border-top: 1px solid var(--line);
  }
  .strong { color: var(--text-strong); font-weight: 600; }
  .clear { padding: 0; border: none; background: none; color: var(--accent-text); font-size: var(--size-small); }
  .clear:hover { text-decoration: underline; }
  .spacer { flex: 1; }
  .move { display: flex; align-items: center; gap: 8px; color: var(--text-muted); font-size: var(--size-small); }
  .pick { min-width: 160px; }
  form { display: flex; gap: 6px; }
  form input { width: 180px; padding: 5px 8px; }
  .btn-small { padding: 6px 14px; border-radius: var(--radius); border: none; }
  .primary { background: var(--accent); color: #fff; font-weight: 600; }
</style>
