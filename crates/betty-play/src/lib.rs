//! Playback of rushes.
//!
//! Betty ships its own small FFmpeg (built by `scripts/ffmpeg.sh`, next to
//! the app's executable), so playback is the same on every machine:
//!
//! - [`probe`] reads a file's streams (duration, codec, size).
//! - [`direct`] says when the window can play the original file as is.
//! - Otherwise a [`Preview`] decodes the rush (in hardware on a Mac) and
//!   streams a light H.264/AAC version, read on demand: FFmpeg only runs
//!   ahead as far as the player asks.
//! - [`strip`] makes a row of frames for scrubbing a tile on hover.
//!
//! Sources are only read.

mod probe;
mod run;

pub use probe::{parse, AudioInfo, Info, VideoInfo};
pub use run::{command, ffmpeg, probe, strip, Preview, STRIP};

/// The original file can go straight to the window's player (best image,
/// no work). Codecs the window decodes in hardware only.
pub fn direct(info: &Info) -> bool {
    let audio_ok = info.audio.as_ref().is_none_or(|a| matches!(a.codec.as_str(), "aac" | "mp3"));
    match &info.video {
        Some(v) => {
            let mac = cfg!(target_os = "macos");
            let video_ok = match v.codec.as_str() {
                "h264" => v.pix == "yuv420p" || v.pix == "yuvj420p",
                "hevc" => mac && (v.pix == "yuv420p" || v.pix == "yuv420p10le"),
                _ => false,
            };
            // A MOV with PCM sound (Panasonic, Sony) still plays on a Mac.
            video_ok && (audio_ok || (mac && info.audio.as_ref().is_some_and(|a| a.codec.starts_with("pcm_s"))))
        }
        // WAV and MP3 play as they are, except 32-bit float WAV off the Mac.
        None => info.audio.as_ref().is_some_and(|a| match a.codec.as_str() {
            "mp3" | "aac" | "pcm_s16le" | "pcm_s24le" => a.channels <= 2,
            "pcm_f32le" => cfg!(target_os = "macos") && a.channels <= 2,
            _ => false,
        }),
    }
}
