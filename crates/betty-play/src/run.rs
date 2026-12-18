//! Running FFmpeg.

use crate::probe::{parse, Info};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::OnceLock;

/// Frames in a hover strip.
pub const STRIP: usize = 10;

/// Betty's FFmpeg: next to the app's executable, else `BETTY_FFMPEG`, else
/// one installed on the machine (PATH, Homebrew: apps started from the
/// Finder do not get the shell's PATH).
pub fn ffmpeg() -> Option<&'static Path> {
    static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOUND
        .get_or_init(|| {
            let exe = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
            let bundled = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join(exe)));
            let path = std::env::var_os("PATH").unwrap_or_default();
            bundled
                .into_iter()
                .chain(std::env::var_os("BETTY_FFMPEG").map(PathBuf::from))
                .chain(std::env::split_paths(&path).map(|d| d.join(exe)))
                .chain(["/opt/homebrew/bin", "/usr/local/bin"].map(|d| Path::new(d).join(exe)))
                .find(|p| p.is_file())
        })
        .as_deref()
}

/// An FFmpeg command that never opens a console window (Windows) and
/// never waits on the keyboard.
pub fn command() -> io::Result<Command> {
    let exe = ffmpeg().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "FFmpeg not found"))?;
    let mut c = Command::new(exe);
    c.args(["-hide_banner", "-nostdin"]).stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    Ok(c)
}

/// Reads a file's streams.
pub fn probe(src: &Path) -> io::Result<Info> {
    let out = command()?.arg("-i").arg(src).stdout(Stdio::null()).output()?;
    let info = parse(&String::from_utf8_lossy(&out.stderr));
    if info.video.is_none() && info.audio.is_none() {
        return Err(io::Error::other("no picture or sound in this file"));
    }
    Ok(info)
}

/// H.264 encoders this FFmpeg has, best first: the Mac's hardware one,
/// x264, then Windows' own.
fn encoders() -> &'static [&'static str] {
    static LIST: OnceLock<Vec<&'static str>> = OnceLock::new();
    LIST.get_or_init(|| {
        let text = command()
            .and_then(|mut c| c.arg("-encoders").stderr(Stdio::null()).output())
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default();
        let has = |name: &str| text.split_whitespace().any(|w| w == name);
        ["h264_videotoolbox", "libx264", "h264_mf"].into_iter().filter(|e| has(e)).collect()
    })
}

fn encoder_args(name: &str) -> &'static [&'static str] {
    match name {
        "h264_videotoolbox" => &["-b:v", "6M", "-realtime", "1", "-allow_sw", "1", "-profile:v", "high"],
        "libx264" => &["-preset", "ultrafast", "-tune", "zerolatency", "-crf", "23", "-profile:v", "high"],
        _ => &["-b:v", "6M", "-profile:v", "high"],
    }
}

/// A light version of a rush, streamed as fragmented MP4 for the window's
/// player (Media Source). FFmpeg writes only as fast as [`Preview::read`]
/// takes: the pipe holds it back.
pub struct Preview {
    child: Child,
    out: ChildStdout,
    /// Media type for the player, codecs included.
    pub mime: &'static str,
    src: PathBuf,
    start: f64,
    video: bool,
    hw: bool,
    sound: Sound,
    encoder: usize,
    sent: u64,
}

impl Preview {
    /// Starts at `start` seconds. Picture up to 720 lines, stereo sound.
    pub fn open(src: &Path, info: &Info, start: f64) -> io::Result<Preview> {
        let video = info.video.is_some();
        if video && encoders().is_empty() {
            return Err(io::Error::other("no H.264 encoder in FFmpeg"));
        }
        let hw = hardware(info);
        let sound = Sound::of(info);
        let (child, out) = spawn(src, video, hw, sound, start, 0)?;
        let mime = match (video, info.audio.is_some()) {
            (true, true) => r#"video/mp4; codecs="avc1.640028, mp4a.40.2""#,
            (true, false) => r#"video/mp4; codecs="avc1.640028""#,
            _ => r#"audio/mp4; codecs="mp4a.40.2""#,
        };
        Ok(Preview { child, out, mime, src: src.to_path_buf(), start, video, hw, sound, encoder: 0, sent: 0 })
    }

    /// The next piece of the stream, at most `max` bytes; empty at the end.
    pub fn read(&mut self, max: usize) -> io::Result<Vec<u8>> {
        let mut buf = vec![0u8; max];
        loop {
            let n = self.out.read(&mut buf)?;
            if n == 0 && self.sent == 0 && self.video && self.encoder + 1 < encoders().len() {
                // That encoder refused this machine or this picture: next one.
                let _ = self.child.wait();
                self.encoder += 1;
                (self.child, self.out) = spawn(&self.src, true, self.hw, self.sound, self.start, self.encoder)?;
                continue;
            }
            self.sent += n as u64;
            buf.truncate(n);
            return Ok(buf);
        }
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Hardware decoding only where the machine's decoder takes the picture:
/// Apple's refuses H.264 4:2:2 / 10-bit (Panasonic, Sony) without falling
/// back, and FFmpeg then drops nearly every frame. Those go to the CPU,
/// which still runs faster than real time.
fn hardware(info: &Info) -> bool {
    info.video.as_ref().is_some_and(|v| match v.codec.as_str() {
        "h264" => v.pix == "yuv420p" || v.pix == "yuvj420p",
        "hevc" => v.pix.starts_with("yuv420p") || cfg!(target_os = "macos"),
        "prores" => cfg!(target_os = "macos"),
        _ => false,
    })
}

fn hwaccel(c: &mut Command) {
    c.args(["-hwaccel", if cfg!(target_os = "macos") { "videotoolbox" } else { "auto" }]);
}

/// How the preview makes stereo from the file's sound.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Sound {
    /// Mono or stereo: as it is.
    Plain,
    /// More than two channels in one stream (a sound recorder: MixL, MixR,
    /// then each mic): channels 1 and 2, the recorder's mix. Plain
    /// downmixing would read 3 channels as 2.1 and drop the third.
    FirstTwo,
    /// One mono stream per channel (Sony, Canon): streams 1 and 2, left
    /// and right, so a mic on CH2 is heard too.
    MonoPair,
}

impl Sound {
    fn of(info: &Info) -> Sound {
        match &info.audio {
            Some(a) if a.channels > 2 => Sound::FirstTwo,
            Some(a) if a.channels == 1 && a.tracks > 1 => Sound::MonoPair,
            _ => Sound::Plain,
        }
    }
}

fn spawn(src: &Path, video: bool, hw: bool, sound: Sound, start: f64, encoder: usize) -> io::Result<(Child, ChildStdout)> {
    let mut c = command()?;
    c.args(["-v", "error"]);
    if video && hw {
        hwaccel(&mut c);
    }
    c.args(["-ss", &format!("{:.3}", start.max(0.0))]).arg("-i").arg(src);
    if video {
        let enc = encoders()[encoder];
        c.args(["-map", "0:v:0"]);
        if sound != Sound::MonoPair {
            c.args(["-map", "0:a:0?"]);
        }
        c.args(["-vf", "scale=-2:'min(720,ih)':flags=bilinear,format=yuv420p"])
            .args(["-c:v", enc])
            .args(encoder_args(enc))
            .args(["-g", "30"]);
    } else {
        c.arg("-vn");
        if sound != Sound::MonoPair {
            c.args(["-map", "0:a:0"]);
        }
    }
    match sound {
        Sound::Plain => c.args(["-ac", "2"]),
        Sound::FirstTwo => c.args(["-af", "pan=stereo|c0=c0|c1=c1"]),
        Sound::MonoPair => c.args(["-filter_complex", "[0:a:0][0:a:1]amerge=inputs=2[a]", "-map", "[a]"]),
    };
    c.args(["-c:a", "aac", "-b:a", "192k", "-ar", "48000"])
        .args(["-write_tmcd", "0", "-f", "mp4", "-movflags", "empty_moov+default_base_moof+frag_keyframe", "-frag_duration", "500000", "pipe:1"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = c.spawn()?;
    let out = child.stdout.take().ok_or_else(|| io::Error::other("no output"))?;
    Ok((child, out))
}

/// [`STRIP`] frames side by side (JPEG), evenly spread over the rush, each
/// `width` pixels wide. Each frame is the keyframe nearest a seek point:
/// one picture decoded per frame, so a long rush costs the same as a short
/// one. The frames are decoded at the same time, one FFmpeg each: a single
/// 4K 10-bit keyframe keeps one core busy, so ten in a row took 4 s.
pub fn strip(src: &Path, info: &Info, width: u32) -> io::Result<Vec<u8>> {
    if info.video.is_none() || info.duration <= 0.0 {
        return Err(io::Error::other("nothing to scrub"));
    }
    let width = width.max(2) & !1;
    let hw = hardware(info);
    let mut children = Vec::with_capacity(STRIP);
    for i in 0..STRIP {
        let t = info.duration * (i as f64 + 0.5) / STRIP as f64;
        let mut c = command()?;
        // Keyframes land before the seek points: keep their own times, or
        // FFmpeg drops them as negative.
        c.args(["-v", "error", "-copyts", "-threads", "1"]);
        if hw {
            hwaccel(&mut c);
        }
        c.args(["-skip_frame", "nokey", "-noaccurate_seek", "-ss", &format!("{t:.3}")])
            .arg("-i")
            .arg(src)
            .args(["-map", "0:v:0", "-vf", &format!("scale={width}:-2:flags=fast_bilinear"), "-frames:v", "1"])
            .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        children.push(c.spawn()?);
    }
    // Rotated rushes come out upright: the height is read from the size.
    let row = width as usize * 3;
    let frames: Vec<Vec<u8>> = children
        .into_iter()
        .map(|c| c.wait_with_output().map(|o| o.stdout).unwrap_or_default())
        .collect();
    let Some(h) = frames.iter().map(|f| f.len() / row).filter(|&h| h > 0).max() else {
        return Err(io::Error::other("no frames"));
    };
    let size = row * h;
    // A seek point past the last keyframe repeats the frame before it.
    let mut last: Option<&[u8]> = frames.iter().find(|f| f.len() == size).map(|f| f.as_slice());
    let mut rgb = vec![0u8; size * STRIP];
    for (i, f) in frames.iter().enumerate() {
        if f.len() == size {
            last = Some(f);
        }
        let Some(f) = last else { continue };
        for y in 0..h {
            let at = y * row * STRIP + i * row;
            rgb[at..at + row].copy_from_slice(&f[y * row..(y + 1) * row]);
        }
    }
    let mut out = Vec::with_capacity(size / 4);
    jpeg_encoder::Encoder::new(&mut out, 75)
        .encode(&rgb, (width as usize * STRIP) as u16, h as u16, jpeg_encoder::ColorType::Rgb)
        .map_err(io::Error::other)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 4-second test clip made by FFmpeg, when FFmpeg is installed.
    fn clip(dir: &Path, name: &str, args: &[&str]) -> Option<PathBuf> {
        let p = dir.join(name);
        let ok = command()
            .ok()?
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=640x360:rate=25:duration=4"])
            .args(["-f", "lavfi", "-i", "sine=frequency=440:duration=4"])
            .args(args)
            .arg(&p)
            .status()
            .ok()?
            .success();
        ok.then_some(p)
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("betty-play-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn previews_a_clip_from_any_point_and_scrubs_it() {
        let dir = tmp("clip");
        // 4:2:2 10-bit, like a camera: the window cannot play it as is.
        let Some(src) = clip(&dir, "c.mov", &["-c:v", "prores_ks", "-profile:v", "3", "-c:a", "pcm_s24le"]) else {
            eprintln!("FFmpeg not installed: skipped");
            return;
        };
        let info = probe(&src).unwrap();
        assert!((info.duration - 4.0).abs() < 0.1, "{info:?}");
        assert!(!crate::direct(&info));
        if encoders().is_empty() {
            eprintln!("no H.264 encoder: preview skipped");
        } else {
            let mut p = Preview::open(&src, &info, 2.0).unwrap();
            let mut all = Vec::new();
            loop {
                let b = p.read(1 << 16).unwrap();
                if b.is_empty() {
                    break;
                }
                all.extend(b);
            }
            assert_eq!(&all[4..8], b"ftyp");
            assert!(all.windows(4).any(|w| w == b"moof"));
            assert!(p.mime.contains("mp4a"));
            // The preview is a playable file of about 2 seconds.
            let back = dir.join("p.mp4");
            std::fs::write(&back, &all).unwrap();
            let d = probe(&back).unwrap();
            assert!(d.video.unwrap().height == 360);
        }
        let jpg = strip(&src, &info, 96).unwrap();
        assert_eq!(&jpg[..2], &[0xFF, 0xD8]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn strips_a_rush_whose_keyframes_fall_between_seek_points() {
        let dir = tmp("gop");
        // A single keyframe at the start: every seek point lands after it.
        let Some(src) = clip(&dir, "g.mp4", &["-c:v", "mpeg4", "-g", "100", "-c:a", "aac"]) else { return };
        let info = probe(&src).unwrap();
        let jpg = strip(&src, &info, 64).unwrap();
        assert_eq!(&jpg[..2], &[0xFF, 0xD8]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_closed_preview_stops_ffmpeg() {
        let dir = tmp("stop");
        let Some(src) = clip(&dir, "c.mp4", &["-c:v", "mpeg4", "-c:a", "aac"]) else { return };
        let info = probe(&src).unwrap();
        if encoders().is_empty() {
            return;
        }
        let mut p = Preview::open(&src, &info, 0.0).unwrap();
        assert!(!p.read(4096).unwrap().is_empty());
        drop(p); // must not hang
        let _ = std::fs::remove_dir_all(dir);
    }
}
