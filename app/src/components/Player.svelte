<script lang="ts">
  // The viewer's player: the original file when the window can read it,
  // else Betty's light preview. Same controls either way.
  import { onDestroy } from 'svelte';
  import { mediaInfo, mediaUrl, Preview, trace, type MediaInfo } from '../lib/player';
  import { thumb } from '../lib/thumbs';
  import { t } from '../lib/i18n.svelte';

  let { key, kind }: { key: string; kind: 'video' | 'audio' } = $props();

  let video: HTMLVideoElement;
  let info = $state<MediaInfo | null>(null);
  let poster = $state('');
  let mode = $state<'direct' | 'preview' | 'none'>('none');
  let playing = $state(false);
  let waiting = $state(false);
  let failed = $state(false);
  let muted = $state(localStorage.getItem('betty.muted') === '1');
  let time = $state(0);
  let dragging = $state(false);
  let preview: Preview | null = null;

  const duration = $derived(info?.duration || 0);

  $effect(() => {
    if (kind === 'video') thumb(key, 1280).then((s) => (poster = s), () => {});
    mediaInfo(key).then(
      (i) => {
        trace(`info ${key} ${JSON.stringify(i)}`);
        info = i;
        if (i.direct) {
          mode = 'direct';
          video.src = mediaUrl(key);
        } else mode = 'preview';
      },
      () => (failed = true),
    );
  });

  onDestroy(() => preview?.destroy());

  /** The original would not play after all: switch to the preview. */
  function onerror() {
    if (mode !== 'direct' || !info) return;
    const at = video.currentTime;
    mode = 'preview';
    start(at, playing);
  }

  async function start(at: number, play: boolean) {
    if (!info) return;
    preview?.destroy();
    preview = new Preview(video, key, info.duration);
    waiting = true;
    try {
      await preview.start(at);
      if (at > 0) video.currentTime = at;
      if (play) await video.play();
    } catch (e) {
      trace(`start failed: ${e}`);
      failed = true;
    }
  }

  async function toggle() {
    if (failed || !info) return;
    if (mode === 'preview' && !preview) return start(time, true);
    if (video.paused) await video.play().catch(() => {});
    else video.pause();
  }

  function seek(to: number) {
    to = Math.max(0, Math.min(duration || video.duration || 0, to));
    time = to;
    if (mode === 'preview' && !preview) start(to, false);
    else video.currentTime = to;
  }

  // Timeline: click or drag anywhere on it.
  let bar: HTMLDivElement;
  const at = (e: PointerEvent) => {
    const r = bar.getBoundingClientRect();
    return ((e.clientX - r.left) / r.width) * duration;
  };
  function down(e: PointerEvent) {
    if (!duration) return;
    bar.setPointerCapture(e.pointerId);
    dragging = true;
    seek(at(e));
  }
  const move = (e: PointerEvent) => dragging && seek(at(e));
  const up = () => (dragging = false);

  function onkeydown(e: KeyboardEvent) {
    const el = e.target as HTMLElement;
    if (el.closest('input, textarea, [role="listbox"], [role="menu"]') || (el.closest('button') && !el.closest('.player'))) return;
    if (e.key === ' ' || e.key.toLowerCase() === 'k') {
      e.preventDefault();
      toggle();
    } else if (e.key.toLowerCase() === 'j') seek(time - 5);
    else if (e.key.toLowerCase() === 'l') seek(time + 5);
  }

  $effect(() => localStorage.setItem('betty.muted', muted ? '1' : '0'));

  const pad = (n: number) => String(Math.floor(n)).padStart(2, '0');
  const tc = (s: number) => (s >= 3600 ? `${Math.floor(s / 3600)}:` : '') + `${pad((s / 60) % 60)}:${pad(s % 60)}`;
</script>

<svelte:window {onkeydown} />

<div class="player" class:audio={kind === 'audio'}>
  <!-- svelte-ignore a11y_media_has_caption -->
  <video
    bind:this={video}
    {poster}
    preload="metadata"
    playsinline
    bind:muted
    onclick={toggle}
    onplay={() => (playing = true)}
    onpause={() => (playing = false)}
    onwaiting={() => (waiting = true)}
    onplaying={() => (waiting = false)}
    onseeked={() => (waiting = false)}
    ontimeupdate={() => !dragging && (time = video.currentTime)}
    onended={() => (playing = false)}
    {onerror}
  ></video>

  {#if kind === 'audio'}
    <svg class="wave" width="56" height="56" viewBox="0 0 22 22" fill="none" stroke="currentColor" stroke-width="1.2" aria-hidden="true"><path d="M3 11h2M7 7v8M11 4v14M15 8v6M19 10v2"/></svg>
  {/if}

  {#if failed}
    <span class="note">{t('player.error')}</span>
  {:else if !playing && !waiting}
    <button class="big" onclick={toggle} aria-label={t('player.play')}>
      <svg width="22" height="22" viewBox="0 0 22 22"><path d="M8 4.5v13l10.5-6.5z" fill="currentColor"/></svg>
    </button>
  {:else if waiting && playing}
    <span class="spin" aria-hidden="true"></span>
  {/if}

  <div class="bar" class:show={!playing || dragging}>
    <button class="icon" onclick={toggle} aria-label={playing ? t('player.pause') : t('player.play')} disabled={failed}>
      {#if playing}
        <svg width="14" height="14" viewBox="0 0 14 14"><path d="M3.5 2.5h2.2v9H3.5zM8.3 2.5h2.2v9H8.3z" fill="currentColor"/></svg>
      {:else}
        <svg width="14" height="14" viewBox="0 0 14 14"><path d="M4 2.3v9.4l7.6-4.7z" fill="currentColor"/></svg>
      {/if}
    </button>
    <span class="tc">{tc(time)}</span>
    <div
      class="track"
      bind:this={bar}
      role="slider"
      tabindex="-1"
      aria-label={t('player.position')}
      aria-valuemin={0}
      aria-valuemax={duration}
      aria-valuenow={time}
      onpointerdown={down}
      onpointermove={move}
      onpointerup={up}
      onpointercancel={up}
    >
      <div class="rail"><div class="fill" style:width="{duration ? (time / duration) * 100 : 0}%"></div></div>
      <div class="knob" style:left="{duration ? (time / duration) * 100 : 0}%"></div>
    </div>
    <span class="tc muted">{tc(duration)}</span>
    {#if mode === 'preview'}<span class="tag" title={t('player.proxyHint')}>{t('player.proxy')}</span>{/if}
    <button class="icon" onclick={() => (muted = !muted)} aria-label={muted ? t('player.unmute') : t('player.mute')}>
      <svg width="15" height="15" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.3">
        <path d="M2.5 5.5h2.2L8 3v9L4.7 9.5H2.5z" fill="currentColor" stroke="none"/>
        {#if muted}<path d="M10.2 5.6l3 3.8M13.2 5.6l-3 3.8"/>{:else}<path d="M10.3 5.2c.8.7.8 3.9 0 4.6M12 3.8c1.8 1.6 1.8 5.8 0 7.4"/>{/if}
      </svg>
    </button>
  </div>
</div>

<style>
  .player { container-type: inline-size; position: relative; width: 100%; height: 100%; display: grid; place-items: center; background: #0e0e0e; }
  video { width: 100%; height: 100%; object-fit: contain; display: block; }
  .audio video { position: absolute; inset: 0; opacity: 0; }
  .audio { background: #1d241f; }
  .wave { color: #7fcf9f; pointer-events: none; }
  .big {
    position: absolute; width: 52px; height: 52px; padding: 0; border-radius: 50%; display: grid; place-items: center;
    background: rgba(20, 20, 20, 0.72); color: #fff; border: 1px solid rgba(255, 255, 255, 0.14);
    backdrop-filter: blur(8px); transition: transform 0.12s, background 0.12s;
  }
  .big:hover { transform: scale(1.06); background: rgba(40, 40, 40, 0.85); }
  .note { position: absolute; font-size: var(--size-small); color: var(--text-muted); }
  .spin {
    position: absolute; width: 26px; height: 26px; border-radius: 50%;
    border: 2px solid rgba(255, 255, 255, 0.18); border-top-color: #fff; animation: spin 0.8s linear infinite;
  }
  @keyframes spin { to { transform: rotate(360deg); } }
  .bar {
    position: absolute; left: 10px; right: 10px; bottom: 10px; height: 34px; padding: 0 6px;
    display: flex; align-items: center; gap: 8px; border-radius: 8px;
    background: rgba(18, 18, 18, 0.78); border: 1px solid rgba(255, 255, 255, 0.08); backdrop-filter: blur(10px);
    opacity: 0; transition: opacity 0.15s;
  }
  .player:hover .bar, .bar.show { opacity: 1; }
  .audio .bar { opacity: 1; }
  .icon {
    width: 26px; height: 26px; padding: 0; border: 0; background: none;
    display: grid; place-items: center; border-radius: 5px; color: #e6e6e6; flex-shrink: 0;
  }
  .icon:hover { background: rgba(255, 255, 255, 0.08); }
  .tc { font-size: 11px; font-variant-numeric: tabular-nums; color: #e6e6e6; flex-shrink: 0; }
  .tc.muted { color: var(--text-muted); }
  .track { position: relative; flex: 1; height: 100%; display: flex; align-items: center; cursor: pointer; touch-action: none; }
  .rail { width: 100%; height: 4px; border-radius: 2px; background: rgba(255, 255, 255, 0.16); overflow: hidden; }
  .fill { height: 100%; background: var(--accent); }
  .knob {
    position: absolute; width: 12px; height: 12px; margin-left: -6px; border-radius: 50%;
    background: #fff; box-shadow: 0 1px 4px rgba(0, 0, 0, 0.5); opacity: 0; transition: opacity 0.1s;
  }
  .track:hover .knob, .bar.show .knob { opacity: 1; }
  .tag {
    font-size: 10px; font-weight: 600; padding: 1px 5px; border-radius: 4px; flex-shrink: 0;
    color: #cfcfcf; background: rgba(255, 255, 255, 0.1);
  }
  @container (max-width: 340px) { .tag, .tc.muted { display: none; } }
</style>
