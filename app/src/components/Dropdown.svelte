<script lang="ts" module>
  export type Option = { value: string; label: string; group?: string; hint?: string; disabled?: boolean; action?: boolean };
</script>

<script lang="ts">
  // Betty's own drop-down: same look on Mac and Windows, keyboard included.
  // The list opens in a layer above everything, so panels never clip it.
  let {
    value = '',
    options,
    placeholder = '',
    onchange,
    disabled = false,
    compact = false,
    label = '',
    up = false,
  }: {
    value?: string;
    options: Option[];
    placeholder?: string;
    onchange: (value: string) => void;
    disabled?: boolean;
    compact?: boolean;
    label?: string;
    up?: boolean;
  } = $props();

  let open = $state(false);
  let button: HTMLButtonElement;
  let list = $state<HTMLDivElement>();
  let pos = $state({ left: 0, top: 0, width: 0, bottom: 0 });
  let active = $state(-1);

  const current = $derived(options.find((o) => o.value === value && !o.action));
  const pickable = $derived(options.map((o, i) => (o.disabled ? -1 : i)).filter((i) => i >= 0));

  function toggle() {
    if (disabled) return;
    if (open) return close();
    const r = button.getBoundingClientRect();
    pos = { left: r.left, top: r.bottom + 4, width: r.width, bottom: window.innerHeight - r.top + 4 };
    active = options.findIndex((o) => o.value === value);
    open = true;
  }

  function close() {
    open = false;
  }

  function choose(o: Option) {
    if (o.disabled) return;
    close();
    if (o.value !== value || o.action) onchange(o.value);
    button.focus();
  }

  function onkeydown(e: KeyboardEvent) {
    if (!open) {
      if (['ArrowDown', 'ArrowUp', 'Enter', ' '].includes(e.key)) {
        e.preventDefault();
        toggle();
      }
      return;
    }
    if (e.key === 'Escape') {
      e.preventDefault();
      close();
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const at = pickable.indexOf(active);
      const next = e.key === 'ArrowDown' ? Math.min(pickable.length - 1, at + 1) : Math.max(0, at - 1);
      active = pickable[next] ?? -1;
      list?.querySelectorAll('[role=option]')[active]?.scrollIntoView({ block: 'nearest' });
    } else if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      if (options[active]) choose(options[active]);
    }
  }

  function outside(e: MouseEvent) {
    if (open && !button.contains(e.target as Node) && !list?.contains(e.target as Node)) close();
  }
</script>

<svelte:window onmousedown={outside} onresize={close} onblur={close} />

<button
  bind:this={button}
  type="button"
  class="dd"
  class:compact
  class:open
  {disabled}
  aria-haspopup="listbox"
  aria-expanded={open}
  aria-label={label || undefined}
  onclick={toggle}
  {onkeydown}
>
  <span class="value" class:placeholder={!current}>{current?.label ?? placeholder}</span>
  <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><path d="M2.5 4l2.5 2.5L7.5 4"/></svg>
</button>

{#if open}
  <div
    bind:this={list}
    class="menu"
    role="listbox"
    style:left="{pos.left}px"
    style:min-width="{pos.width}px"
    style:top={up ? 'auto' : `${pos.top}px`}
    style:bottom={up ? `${pos.bottom}px` : 'auto'}
  >
    {#each options as o, i}
      {#if o.group && o.group !== options[i - 1]?.group}
        <div class="group">{o.group}</div>
      {/if}
      {#if o.action && !options[i - 1]?.action && i > 0}<div class="sep"></div>{/if}
      <div
        role="option"
        tabindex="-1"
        aria-selected={o.value === value}
        aria-disabled={o.disabled}
        class:active={i === active}
        class:selected={o.value === value && !o.action}
        class:disabled={o.disabled}
        class:action={o.action}
        onmouseenter={() => !o.disabled && (active = i)}
        onclick={() => choose(o)}
        onkeydown={() => {}}
      >
        <span class="check">{#if o.value === value && !o.action}<svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.7"><path d="M2 5.2l2 2 4-4.4"/></svg>{/if}</span>
        <span class="label">{o.label}</span>
        {#if o.hint}<span class="hint">{o.hint}</span>{/if}
      </div>
    {/each}
  </div>
{/if}

<style>
  .dd {
    width: 100%; display: flex; align-items: center; gap: 8px; text-align: left;
    background: var(--raised); border: 1px solid #383838; border-radius: var(--radius);
    padding: 7px 10px; color: var(--text-strong); min-width: 0;
  }
  .dd:hover:not(:disabled) { border-color: #4a4a4a; background: #303030; }
  .dd.open { border-color: var(--accent); }
  .dd.compact { width: auto; padding: 4px 8px; background: transparent; border-color: transparent; color: var(--text-muted); font-size: var(--size-small); }
  .dd.compact:hover:not(:disabled) { background: var(--raised); color: var(--text-strong); }
  .value { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .placeholder { color: var(--text-muted); }
  svg { flex-shrink: 0; color: var(--text-muted); }
  .menu {
    position: fixed; z-index: 1000; max-height: 320px; overflow: auto; padding: 4px;
    background: #2b2b2b; border: 1px solid #3d3d3d; border-radius: 9px;
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.5);
  }
  [role='option'] {
    display: flex; align-items: center; gap: 6px; padding: 6px 10px 6px 6px; border-radius: 6px;
    white-space: nowrap; cursor: default; color: var(--text);
  }
  [role='option'].active { background: var(--accent); color: #fff; }
  [role='option'].active .hint, [role='option'].active .check { color: #fff; }
  [role='option'].disabled { color: var(--text-muted); }
  [role='option'].action { color: var(--accent-text); }
  [role='option'].action.active { color: #fff; }
  [role='option'].action.disabled { color: #5c5c5c; }
  .check { width: 12px; display: grid; place-items: center; color: var(--accent-text); }
  .label { flex: 1; }
  .hint { color: var(--text-muted); font-size: 11px; margin-left: 12px; }
  .group { padding: 8px 10px 4px 24px; font-size: 11px; font-weight: 600; color: var(--text-muted); }
  .sep { height: 1px; background: #3d3d3d; margin: 4px 6px; }
</style>
