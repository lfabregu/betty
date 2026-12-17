<script lang="ts">
  import { t, i18n, setLang, languages, type Lang } from '../lib/i18n.svelte';
  import AppMenu from './AppMenu.svelte';

  type Tab = 'import' | 'moments' | 'copy';
  let { tab = $bindable<Tab>('import'), canUndo, canRedo, onundo, onredo }: {
    tab?: Tab; canUndo: boolean; canRedo: boolean; onundo: () => void; onredo: () => void;
  } = $props();

  const tabs: Tab[] = ['import', 'moments', 'copy'];
  const isMac = navigator.userAgent.includes('Mac');
</script>

<header data-tauri-drag-region class:mac={isMac}>
  <div class="brand" data-tauri-drag-region>
    <span class="logo" aria-hidden="true">B</span>
    <span class="name">Betty</span>
  </div>

  <nav>
    {#each tabs as id}
      <button class:active={tab === id} onclick={() => (tab = id)}>{t(`nav.${id}`)}</button>
    {/each}
  </nav>

  <div class="tools">
    <button class="icon" aria-label={t('action.undo')} title={t('action.undo')} disabled={!canUndo} onclick={onundo}>
      <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M5 3L2 6l3 3"/><path d="M2 6h7.5a4 4 0 010 8H7"/></svg>
    </button>
    <button class="icon" aria-label={t('action.redo')} title={t('action.redo')} disabled={!canRedo} onclick={onredo}>
      <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M11 3l3 3-3 3"/><path d="M14 6H6.5a4 4 0 000 8H9"/></svg>
    </button>
    <span class="sep" aria-hidden="true"></span>
    <select aria-label={t('language')} value={i18n.lang} onchange={(e) => setLang(e.currentTarget.value as Lang)}>
      {#each languages as l}<option value={l}>{l.toUpperCase()}</option>{/each}
    </select>
    <span class="version">{__APP_VERSION__}</span>
    <AppMenu />
  </div>
</header>

<style>
  header {
    height: 48px; display: flex; align-items: center; gap: 12px;
    padding: 0 12px 0 16px; flex-shrink: 0;
  }
  header.mac { padding-left: 84px; } /* room for the window buttons */
  .brand { display: flex; align-items: center; gap: 8px; }
  .logo {
    width: 22px; height: 22px; border-radius: 6px; background: var(--text);
    color: var(--bg); font-weight: 700; display: grid; place-items: center;
  }
  .name { font-weight: 600; color: var(--text-strong); }
  nav {
    margin: 0 auto; display: flex; gap: 2px; padding: 3px;
    background: #232323; border-radius: 10px;
  }
  nav button {
    padding: 6px 16px; border-radius: 7px; border: none; background: transparent;
    color: var(--text-muted); font-weight: 500;
  }
  nav button.active { background: #3a3a3a; color: var(--text-strong); }
  .tools { display: flex; align-items: center; gap: 4px; }
  .icon {
    width: 32px; height: 32px; border-radius: var(--radius); border: none;
    background: transparent; color: #c8c8c8; display: grid; place-items: center;
  }
  .icon:hover:not(:disabled) { background: var(--raised); }
  .sep { width: 1px; height: 18px; background: #333; margin: 0 6px; }
  select { background: transparent; border: none; color: #a8a8a8; font-size: var(--size-small); }
  .version { color: #8c8c8c; font-size: 11px; margin-left: 4px; }
</style>
