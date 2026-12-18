// Plays a rush in a <video>. Two ways, same controls:
// - direct: the original file, read in pieces from `media://`;
// - preview: a light H.264 version made by Betty's FFmpeg, fed to Media
//   Source piece by piece. FFmpeg only runs ~30 s ahead of the playhead;
//   a jump outside what is loaded restarts it at the new time.
import { convertFileSrc, invoke } from '@tauri-apps/api/core';

export type MediaInfo = {
  duration: number;
  direct: boolean;
  video: { codec: string; width: number; height: number; fps: number } | null;
  audio: { codec: string; rate: number; channels: number } | null;
};

const infos = new Map<string, Promise<MediaInfo>>();
export function mediaInfo(key: string): Promise<MediaInfo> {
  let p = infos.get(key);
  if (!p) {
    p = invoke<MediaInfo>('media_info', { key });
    p.catch(() => infos.delete(key));
    infos.set(key, p);
  }
  return p;
}

export const mediaUrl = (key: string) => convertFileSrc(key, 'media');

/** Trace for diagnosis (app log folder, player.log). */
export function trace(msg: string) {
  invoke('player_log', { msg }).catch(() => {});
}
const ranges = (b: TimeRanges) => [...Array(b.length)].map((_, i) => `${b.start(i).toFixed(2)}-${b.end(i).toFixed(2)}`).join(',');

const AHEAD = 30; // seconds loaded ahead of the playhead
const BEHIND = 20; // seconds kept behind it

const once = (t: EventTarget, name: string) => new Promise<void>((r) => t.addEventListener(name, () => r(), { once: true }));

function rangeAt(b: TimeRanges, t: number): [number, number] | null {
  for (let i = 0; i < b.length; i++) if (b.start(i) <= t + 0.05 && t < b.end(i)) return [b.start(i), b.end(i)];
  return null;
}

export class Preview {
  private ms = new MediaSource();
  private sb: SourceBuffer | null = null;
  private id: number | null = null;
  private gen = 0;
  private url: string;
  private opened: Promise<void>;
  /** The time a stream was just started at: the matching seek is ours. */
  private pending: number | null = null;
  /** Where the running FFmpeg started; null once it has finished. */
  private feedFrom: number | null = null;

  constructor(
    private video: HTMLVideoElement,
    private key: string,
    private duration: number,
  ) {
    trace(`preview ${key} dur=${duration} MSE=${typeof MediaSource}`);
    for (const ev of ['loadedmetadata', 'loadeddata', 'canplay', 'playing', 'waiting', 'stalled', 'error', 'ended'])
      video.addEventListener(ev, () => trace(`video ${ev} t=${video.currentTime.toFixed(2)} rs=${video.readyState} err=${video.error?.code ?? ''}:${video.error?.message ?? ''} buf=${ranges(video.buffered)}`));
    this.ms.addEventListener('sourceopen', () => trace('sourceopen'));
    this.ms.addEventListener('sourceended', () => trace('sourceended'));
    this.ms.addEventListener('sourceclose', () => trace('sourceclose'));
    this.url = URL.createObjectURL(this.ms);
    this.opened = once(this.ms, 'sourceopen');
    video.src = this.url;
    video.addEventListener('seeking', this.onseek);
    video.addEventListener('waiting', this.onseek);
  }

  /** The running stream will reach `t` soon: no need to restart it. */
  private coming(t: number) {
    if (this.feedFrom === null || t < this.feedFrom - 0.1) return false;
    const r = this.sb && rangeAt(this.sb.buffered, this.feedFrom);
    return t - (r ? r[1] : this.feedFrom) < 3;
  }

  // A jump (or playback reaching a hole) outside what is loaded restarts
  // FFmpeg there, unless the running stream is about to get there.
  private onseek = () => {
    const t = this.video.currentTime;
    if (this.pending !== null && Math.abs(t - this.pending) < 0.05) return;
    if (this.sb && rangeAt(this.sb.buffered, t) && rangeAt(this.sb.buffered, t)![1] - t > 0.3) return;
    if (this.duration && t >= this.duration - 0.1) return;
    if (!this.coming(t)) this.start(t);
  };

  /** Starts (or restarts) the stream at `t` seconds. */
  async start(t: number) {
    const gen = ++this.gen;
    this.pending = t;
    this.feedFrom = t;
    this.close();
    const { id, mime } = await invoke<{ id: number; mime: string }>('preview_open', { key: this.key, start: t });
    if (gen !== this.gen) return void invoke('preview_close', { id });
    trace(`open t=${t} id=${id} mime=${mime} supported=${MediaSource.isTypeSupported(mime)}`);
    this.id = id;
    await this.opened;
    if (gen !== this.gen) return;
    if (!this.sb) {
      this.sb = this.ms.addSourceBuffer(mime);
      if (this.duration > 0) this.ms.duration = this.duration;
    } else {
      if (this.sb.updating) await once(this.sb, 'updateend');
      if (this.ms.readyState === 'open') this.sb.abort();
    }
    if (gen !== this.gen) return;
    this.sb.timestampOffset = t;
    this.pump(gen, id);
  }

  private async pump(gen: number, id: number) {
    const v = this.video;
    const sb = this.sb!;
    while (gen === this.gen) {
      const r = rangeAt(sb.buffered, v.currentTime);
      if (r && r[1] - v.currentTime > AHEAD) {
        await Promise.race([once(v, 'timeupdate'), once(v, 'seeking')]);
        continue;
      }
      let bytes: ArrayBuffer | Uint8Array<ArrayBuffer>;
      try {
        // Raw bytes; a plain number list where the window falls back to text messages.
        const got = await invoke<ArrayBuffer | number[]>('preview_read', { id });
        bytes = Array.isArray(got) ? new Uint8Array(got) : got;
      } catch (e) {
        trace(`read failed: ${e}`);
        if (gen === this.gen) this.feedFrom = null;
        return;
      }
      if (gen !== this.gen) return;
      trace(`read ${bytes?.byteLength ?? 'none'} ${Object.prototype.toString.call(bytes)}`);
      if (bytes.byteLength === 0) {
        this.feedFrom = null;
        if (this.ms.readyState === 'open' && !sb.updating && this.endsAll()) this.ms.endOfStream();
        return;
      }
      try {
        await this.append(bytes);
      } catch (e) {
        trace(`append failed: ${e}`);
        throw e;
      }
      trace(`appended sb=${ranges(sb.buffered)} t=${v.currentTime.toFixed(2)} rs=${v.readyState}`);
      this.pending = null;
      // The first pictures may start a hair after the asked time: step onto them.
      if (!rangeAt(sb.buffered, v.currentTime)) {
        for (let i = 0; i < sb.buffered.length; i++) {
          const s = sb.buffered.start(i);
          if (s > v.currentTime && s - v.currentTime < 0.6) v.currentTime = s;
        }
      }
    }
  }

  /** Everything from the playhead to the end is loaded. */
  private endsAll() {
    const r = rangeAt(this.sb!.buffered, this.video.currentTime);
    return !!r && r[1] >= this.duration - 0.5;
  }

  private async append(bytes: ArrayBuffer | Uint8Array<ArrayBuffer>) {
    const sb = this.sb!;
    const t = this.video.currentTime;
    for (let tries = 0; tries < 3; tries++) {
      try {
        sb.appendBuffer(bytes);
        await once(sb, 'updateend');
        break;
      } catch (e) {
        // Full: drop what is far behind the playhead, then retry.
        if ((e as DOMException).name !== 'QuotaExceededError' || t <= BEHIND) throw e;
        sb.remove(0, t - BEHIND);
        await once(sb, 'updateend');
      }
    }
    if (sb.buffered.length && t - sb.buffered.start(0) > BEHIND * 3 && !sb.updating) {
      sb.remove(0, t - BEHIND);
      await once(sb, 'updateend');
    }
  }

  private close() {
    if (this.id !== null) invoke('preview_close', { id: this.id });
    this.id = null;
  }

  destroy() {
    this.gen++;
    this.close();
    this.video.removeEventListener('seeking', this.onseek);
    this.video.removeEventListener('waiting', this.onseek);
    this.video.removeAttribute('src');
    this.video.load();
    URL.revokeObjectURL(this.url);
  }
}

const strips = new Map<string, Promise<string>>();
/** Frame strip for scrubbing a tile on hover (10 frames side by side). */
export function strip(key: string): Promise<string> {
  let p = strips.get(key);
  if (!p) {
    p = invoke<string>('scrub', { key });
    strips.set(key, p);
  }
  return p;
}
export const STRIP = 10;

export function clearPlayback() {
  infos.clear();
  strips.clear();
}
