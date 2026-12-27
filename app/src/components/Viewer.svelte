<script lang="ts">
  import Thumb from './Thumb.svelte';
  import Player from './Player.svelte';
  import { session } from '../lib/session.svelte';
  import { t } from '../lib/i18n.svelte';
  import { bytes } from '../lib/format';
  import { dateTime } from '../lib/time';

  let { compact = false }: { compact?: boolean } = $props();
  const f = $derived(session.files.find((x) => x.key === session.focus) ?? null);
  // Part of the copy as it stands: not left out, and ticked if some files are.
  const copied = $derived(!!f && !f.excluded && (!session.selected.size || session.selected.has(f.key)));
  const twin = $derived(f ? session.files.find((x) => x.rawOf === f.key) : undefined);
</script>

<section class="viewer" class:compact>
  <div class="stage">
    {#if f}
      {#key f.key}
        {#if f.kind === 'photo'}<Thumb key={f.key} kind={f.kind} size={1280} />{:else}<Player key={f.key} kind={f.kind} />{/if}
      {/key}
    {:else}
      <p class="muted">{t('viewer.empty')}</p>
    {/if}
  </div>
  {#if f && compact}
    <span class="name small">{f.name}</span>
  {:else if f}
    <div class="meta">
      <span class="name">{f.name}{twin ? ' + JPG' : ''}</span>
      <dl>
        <dt>{t('meta.type')}</dt><dd>{t(`filter.${f.kind}`)} · {f.ext}</dd>
        <dt>{t('meta.camera')}</dt><dd>{f.camera ?? '—'}</dd>
        <dt>{t('meta.shot')}</dt><dd>{dateTime(f.modified)}</dd>
        <dt>{t('meta.size')}</dt><dd>{bytes(f.size + (twin?.size ?? 0))}</dd>
        <dt>{t('meta.moment')}</dt><dd>{f.moment ?? '—'}</dd>
        <dt>{t('meta.folder')}</dt><dd class="accent">{f.excluded ? '—' : f.dest}</dd>
        <dt>{t('meta.copy')}</dt><dd class:off={!copied}>{copied ? t('meta.included') : t('meta.excluded')}</dd>
        <dt>{t('meta.card')}</dt><dd class="path" title={f.key}>{f.key}</dd>
      </dl>
    </div>
  {/if}
</section>

<style>
  .viewer { height: 42%; min-height: 220px; display: flex; gap: 16px; padding: 14px; border-bottom: 1px solid var(--line); }
  .compact { height: auto; min-height: 0; flex-direction: column; gap: 8px; padding: 0; border: 0; }
  .compact .stage { flex: none; aspect-ratio: 16 / 9; }
  .small { font-size: var(--size-small); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .stage { flex: 1; min-width: 0; border-radius: 8px; overflow: hidden; background: #141414; display: grid; place-items: center; }
  .meta { width: 240px; flex-shrink: 0; display: flex; flex-direction: column; gap: 12px; overflow: auto; }
  .name { font-weight: 600; color: var(--text-strong); word-break: break-all; }
  dl { display: grid; grid-template-columns: auto 1fr; gap: 6px 12px; margin: 0; font-size: var(--size-small); }
  dt { color: var(--text-muted); }
  dd { margin: 0; min-width: 0; }
  .accent { color: var(--accent-text); word-break: break-all; }
  .off { color: #ff8a80; }
  .path { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--text-muted); }
</style>
