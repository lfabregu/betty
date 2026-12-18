<script lang="ts">
  // What goes into the copy: photos, videos, audio. Sidecars follow their clip.
  import { session } from '../lib/session.svelte';
  import { t } from '../lib/i18n.svelte';
  import Toggle from './Toggle.svelte';

  const k = session.kinds;
  // A preset with type folders decides what is copied: the switches step aside.
  const locked = $derived(!!session.model.structureSorts);
  // On when everything is on; switching it sets all three.
  const all = $derived(k.photo && k.video && k.audio);
  function setAll(on: boolean) {
    k.photo = k.video = k.audio = on;
  }

  // All three counts in one pass.
  const counts = $derived.by(() => {
    const n = { photo: 0, video: 0, audio: 0 };
    for (const f of session.files) if (!f.rawOf) n[f.kind]++;
    return n;
  });
  const count = (k: 'photo' | 'video' | 'audio') => counts[k];
</script>

<section>
  <h2 class="label">{t('kinds')}</h2>
  {#if locked}<p class="hint">{t('kinds.byStructure')}</p>{/if}
  <Toggle bind:checked={() => all, setAll} label={t('kinds.all')} disabled={locked} />
  <hr />
  <Toggle disabled={locked} bind:checked={session.kinds.photo} label={`${t('filter.photo')}${session.scan ? ` · ${count('photo')}` : ''}`} />
  <Toggle disabled={locked} bind:checked={session.kinds.video} label={`${t('filter.video')}${session.scan ? ` · ${count('video')}` : ''}`} />
  <Toggle disabled={locked} bind:checked={session.kinds.audio} label={`${t('filter.audio')}${session.scan ? ` · ${count('audio')}` : ''}`} />
  <hr />
  <Toggle bind:checked={session.kinds.sidecars} label={t('kinds.sidecars')} />
</section>

<style>
  section { display: flex; flex-direction: column; gap: 8px; }
  hr { border: none; border-top: 1px solid var(--line); margin: 0; }
  .hint { margin: 0; font-size: var(--size-small); color: var(--text-muted); }
</style>
