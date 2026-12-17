<script lang="ts">
  // Two clicks, never a system dialog: the first one asks, the second deletes.
  import { t } from '../lib/i18n.svelte';

  let { folder, disabled = false, onreplace }: { folder: string; disabled?: boolean; onreplace: () => void } = $props();
  let asking = $state(false);
  let timer: ReturnType<typeof setTimeout>;

  function click() {
    if (!asking) {
      asking = true;
      clearTimeout(timer);
      timer = setTimeout(() => (asking = false), 5000);
      return;
    }
    asking = false;
    clearTimeout(timer);
    onreplace();
  }
</script>

<button class="btn replace" class:asking {disabled} title={folder} onclick={click}>
  {asking ? t('copy.replaceConfirm', { name: folder }) : t('copy.replace')}
</button>

<style>
  .replace { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 100%; }
  .asking { border-color: #c94a4a; color: #ff8a8a; background: rgba(201, 74, 74, 0.12); }
  .asking:hover:not(:disabled) { background: rgba(201, 74, 74, 0.2); }
</style>
