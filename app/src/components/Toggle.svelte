<script lang="ts">
  // Betty's switch: never a native checkbox.
  let { checked = $bindable(false), label, disabled = false }: { checked?: boolean; label: string; disabled?: boolean } = $props();
</script>

<button class="toggle" role="switch" aria-checked={checked} {disabled} onclick={() => (checked = !checked)}>
  <span class="text">{label}</span>
  <span class="track" class:on={checked}><span class="knob"></span></span>
</button>

<style>
  .toggle {
    display: flex; align-items: center; justify-content: space-between; gap: 12px; width: 100%;
    background: none; border: none; padding: 2px 0; color: var(--text); font-size: 12px; text-align: left; cursor: pointer;
  }
  .toggle:hover .track:not(.on) { background: var(--raised-2); }
  .track {
    position: relative; flex: none; width: 28px; height: 16px; border-radius: 8px;
    background: var(--raised); border: 1px solid var(--line-strong); transition: background 0.15s, border-color 0.15s;
  }
  .track.on { background: var(--accent); border-color: var(--accent); }
  .knob {
    position: absolute; top: 2px; left: 2px; width: 10px; height: 10px; border-radius: 50%;
    background: #9a9a9a; transition: transform 0.15s, background 0.15s;
  }
  .on .knob { transform: translateX(12px); background: #fff; }
  .toggle:disabled { opacity: 0.4; cursor: default; }
</style>
