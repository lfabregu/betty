<script lang="ts">
  import { ask, message } from '@tauri-apps/plugin-dialog';
  import { invoke } from '@tauri-apps/api/core';
  import { t } from '../lib/i18n.svelte';
  import { updates, checkForUpdate, installUpdate } from '../lib/updates.svelte';

  let open = $state(false);

  async function checkNow() {
    open = false;
    const u = await checkForUpdate();
    if (!u) await message(t('update.none'), { title: 'Betty' });
  }

  async function uninstall() {
    open = false;
    const ok = await ask(t('uninstall.confirm'), { title: t('uninstall.title'), kind: 'warning', okLabel: t('uninstall.ok'), cancelLabel: t('action.cancel') });
    if (ok) await invoke('uninstall');
  }
</script>

{#if updates.available}
  <button class="update" disabled={updates.busy} onclick={installUpdate}>
    {updates.busy ? t('update.installing') : t('update.available', { v: updates.available.version })}
  </button>
{/if}

<div class="wrap">
  <button class="icon" aria-label={t('menu')} aria-expanded={open} onclick={() => (open = !open)}>
    <svg width="16" height="16" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><circle cx="3.5" cy="8" r="1.3"/><circle cx="8" cy="8" r="1.3"/><circle cx="12.5" cy="8" r="1.3"/></svg>
  </button>
  {#if open}
    <div class="menu" role="menu">
      <button role="menuitem" onclick={() => { open = false; invoke('quick_offload'); }}>{t('quick.menu')}</button>
      <hr />
      <button role="menuitem" onclick={checkNow}>{t('update.check')}</button>
      <hr />
      <button role="menuitem" class="danger" onclick={uninstall}>{t('uninstall.title')}…</button>
    </div>
  {/if}
</div>

<svelte:window onclick={(e) => { if (!(e.target as HTMLElement).closest('.wrap')) open = false; }} />

<style>
  .wrap { position: relative; }
  .icon {
    width: 32px; height: 32px; border-radius: var(--radius); border: none;
    background: transparent; color: #c8c8c8; display: grid; place-items: center;
  }
  .icon:hover { background: var(--raised); }
  .menu {
    position: absolute; right: 0; top: 36px; z-index: 10; min-width: 200px;
    background: #2a2a2a; border: 1px solid var(--line-strong); border-radius: 10px; padding: 4px;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.45); display: flex; flex-direction: column;
  }
  .menu button {
    text-align: left; padding: 7px 10px; border: none; border-radius: 6px; background: transparent;
  }
  .menu button:hover { background: var(--accent); color: #fff; }
  .menu hr { border: none; border-top: 1px solid var(--line-strong); margin: 4px 2px; }
  .danger { color: #ff8a80; }
  .update {
    padding: 5px 12px; border-radius: 14px; border: none; background: var(--accent-soft);
    color: var(--accent-text); font-size: var(--size-small); font-weight: 600;
  }
</style>
