<script lang="ts">
  // What goes into the copy: photos, videos, audio. Sidecars follow their clip.
  import { session } from '../lib/session.svelte';
  import { t } from '../lib/i18n.svelte';
  import Toggle from './Toggle.svelte';

  const count = (k: 'photo' | 'video' | 'audio') => session.files.filter((f) => f.kind === k && !f.rawOf).length;
</script>

<section>
  <h2 class="label">{t('kinds')}</h2>
  <Toggle bind:checked={session.kinds.photo} label={`${t('filter.photo')}${session.scan ? ` · ${count('photo')}` : ''}`} />
  <Toggle bind:checked={session.kinds.video} label={`${t('filter.video')}${session.scan ? ` · ${count('video')}` : ''}`} />
  <Toggle bind:checked={session.kinds.audio} label={`${t('filter.audio')}${session.scan ? ` · ${count('audio')}` : ''}`} />
</section>

<style>
  section { display: flex; flex-direction: column; gap: 8px; }
</style>
