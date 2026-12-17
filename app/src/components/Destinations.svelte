<script lang="ts">
  import { open } from '@tauri-apps/plugin-dialog';
  import { t, type Key } from '../lib/i18n.svelte';

  let { work = $bindable(''), backup = $bindable(''), next = false }: { work?: string; backup?: string; next?: boolean } = $props();

  // Remember the last drives used: the same ones come back shoot after shoot.
  work ||= localStorage.getItem('betty.dest.work') ?? '';
  backup ||= localStorage.getItem('betty.dest.backup') ?? '';
  $effect(() => localStorage.setItem('betty.dest.work', work));
  $effect(() => localStorage.setItem('betty.dest.backup', backup));

  const name = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() ?? p;

  async function choose(which: 'work' | 'backup') {
    const path = await open({ directory: true, title: t(`dest.${which}` as Key) });
    if (typeof path !== 'string') return;
    if (which === 'work') work = path;
    else backup = path;
  }
</script>

<section>
  <h2 class="label">{t('destinations')}</h2>
  {#each [['work', work], ['backup', backup]] as [which, path] (which)}
    <div class="dest" class:set={path}>
      <div class="head">
        <span class="muted">{t(`dest.${which}` as Key)}</span>
        {#if which === 'backup' && path}
          <button class="x" title={t('action.remove')} onclick={() => (backup = '')}>×</button>
        {/if}
      </div>
      {#if path}
        <button class="pick" title={path} onclick={() => choose(which as 'work' | 'backup')}>
          <span class="name">{name(path)}</span>
          <span class="path">{path}</span>
        </button>
      {:else}
        <button class="btn" class:next={next && which === 'work'} onclick={() => choose(which as 'work' | 'backup')}>{t('destination.choose')}</button>
      {/if}
    </div>
  {/each}
</section>

<style>
  section { display: flex; flex-direction: column; gap: 8px; }
  .dest { display: flex; flex-direction: column; gap: 6px; }
  .head { display: flex; justify-content: space-between; align-items: center; }
  .pick {
    display: flex; flex-direction: column; align-items: flex-start; gap: 2px; text-align: left;
    background: #262626; border: none; border-radius: 10px; padding: 10px 12px; min-width: 0;
  }
  .pick:hover { background: var(--raised); }
  .name { font-weight: 600; color: var(--text-strong); }
  .path { font-size: 11px; color: var(--text-muted); max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  /* The next step, once a card is chosen. */
  .next { background: var(--accent); border-color: var(--accent); color: #fff; font-weight: 600; animation: pulse 1.6s ease-in-out 3; }
  .next:hover:not(:disabled) { background: #4a8cff; }
  @keyframes pulse { 50% { box-shadow: 0 0 0 4px var(--accent-soft); } }
  .x { background: none; border: none; color: var(--text-muted); font-size: 15px; line-height: 1; padding: 0 2px; }
  .x:hover { color: var(--text-strong); }
</style>
