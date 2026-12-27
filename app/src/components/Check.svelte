<script lang="ts">
  // Betty's tick box: ticked files are what gets copied. `some` is a group
  // ticked in part.
  let { on, some = false, label, ontoggle }: { on: boolean; some?: boolean; label: string; ontoggle: () => void } = $props();
</script>

<button
  class="check"
  class:on={on || some}
  role="checkbox"
  aria-checked={on ? true : some ? 'mixed' : false}
  aria-label={label}
  title={label}
  onclick={(e) => {
    e.stopPropagation();
    ontoggle();
  }}
>
  {#if on || some}
    <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.8"><path d={on ? 'M2 5.2l2 2 4-4.4' : 'M2 5h6'} /></svg>
  {/if}
</button>

<style>
  .check {
    flex: none; width: 18px; height: 18px; padding: 0; display: grid; place-items: center; border-radius: 5px;
    border: 1.5px solid rgba(255, 255, 255, 0.55); background: rgba(0, 0, 0, 0.35); color: #fff;
  }
  .check:hover { border-color: #fff; }
  .check.on { background: var(--accent); border-color: var(--accent); }
</style>
