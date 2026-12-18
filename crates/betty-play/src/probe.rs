//! Stream description, read from FFmpeg's own summary of the input.

#[derive(Debug, Clone, PartialEq)]
pub struct Info {
    /// Seconds (0 when unknown).
    pub duration: f64,
    pub video: Option<VideoInfo>,
    pub audio: Option<AudioInfo>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VideoInfo {
    pub codec: String,
    pub pix: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioInfo {
    pub codec: String,
    pub rate: u32,
    pub channels: u32,
    /// Audio streams in the file (Sony and Canon cameras write one mono
    /// stream per channel).
    pub tracks: u32,
}

/// Reads `ffmpeg -i` output: the first real video stream (cover images
/// skipped) and the first audio stream.
pub fn parse(text: &str) -> Info {
    let mut info = Info { duration: 0.0, video: None, audio: None };
    for line in text.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("Duration: ") {
            info.duration = rest.split(',').next().map(clock).unwrap_or(0.0);
        } else if !line.starts_with("Stream #") {
            continue;
        } else if let Some(rest) = after(line, "Video: ") {
            if info.video.is_none() && !line.contains("(attached pic)") {
                info.video = video(rest);
            }
        } else if let Some(rest) = after(line, "Audio: ") {
            match &mut info.audio {
                Some(a) => a.tracks += 1,
                None => info.audio = audio(rest),
            }
        }
    }
    info
}

fn after<'a>(line: &'a str, tag: &str) -> Option<&'a str> {
    line.find(tag).map(|i| &line[i + tag.len()..])
}

/// "00:01:02.50" → 62.5
fn clock(s: &str) -> f64 {
    s.trim().split(':').try_fold(0.0, |acc, p| p.parse::<f64>().ok().map(|v| acc * 60.0 + v)).unwrap_or(0.0)
}

/// Splits on ", " outside parentheses.
fn parts(s: &str) -> Vec<&str> {
    let (mut out, mut depth, mut start) = (Vec::new(), 0i32, 0);
    let b = s.as_bytes();
    for i in 0..b.len() {
        match b[i] {
            b'(' => depth += 1,
            b')' => depth -= 1,
            b',' if depth == 0 => {
                out.push(s[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(s[start..].trim());
    out
}

fn first_word(s: &str) -> String {
    s.split([' ', '(']).next().unwrap_or("").to_string()
}

fn video(rest: &str) -> Option<VideoInfo> {
    let p = parts(rest);
    let codec = first_word(p.first()?);
    let pix = p.get(1).map(|s| first_word(s)).unwrap_or_default();
    let (mut width, mut height, mut fps) = (0, 0, 0.0);
    for part in &p[1..] {
        if let Some((w, h)) = first_word(part).split_once('x') {
            if let (Ok(w), Ok(h)) = (w.parse(), h.parse()) {
                (width, height) = (w, h);
            }
        }
        if let Some(f) = part.strip_suffix(" fps") {
            fps = f.trim().parse().unwrap_or(0.0);
        }
    }
    Some(VideoInfo { codec, pix, width, height, fps })
}

fn audio(rest: &str) -> Option<AudioInfo> {
    let p = parts(rest);
    let codec = first_word(p.first()?);
    let mut a = AudioInfo { codec, rate: 0, channels: 0, tracks: 1 };
    for part in &p[1..] {
        if let Some(r) = part.strip_suffix(" Hz") {
            a.rate = r.trim().parse().unwrap_or(0);
        } else if a.channels == 0 {
            a.channels = match first_word(part).as_str() {
                "mono" => 1,
                "stereo" => 2,
                "2.1" | "3.0" => 3,
                "quad" | "4.0" => 4,
                "5.1" => 6,
                "7.1" => 8,
                w => w.strip_suffix("channels").or(part.strip_suffix(" channels")).and_then(|n| n.trim().parse().ok()).unwrap_or(0),
            };
        }
    }
    Some(a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panasonic_mov() {
        let t = "Input #0, mov,mp4,m4a,3gp,3g2,mj2, from 'P1000123.MOV':
  Metadata:
    major_brand     : qt
  Duration: 00:01:02.50, start: 0.000000, bitrate: 151234 kb/s
  Stream #0:0[0x1](und): Video: hevc (Main 4:2:2 10) (hvc1 / 0x31637668), yuv422p10le(tv, bt709), 3840x2160 [SAR 1:1 DAR 16:9], 150000 kb/s, 25 fps, 25 tbr, 25k tbn (default)
  Stream #0:1[0x2](und): Audio: pcm_s24le (in24 / 0x34326E69), 48000 Hz, stereo, s32 (24 bit), 2304 kb/s (default)
  Stream #0:2[0x3](und): Data: none (tmcd / 0x64636D74), 0 kb/s";
        let i = parse(t);
        assert_eq!(i.duration, 62.5);
        let v = i.video.unwrap();
        assert_eq!((v.codec.as_str(), v.pix.as_str(), v.width, v.height, v.fps), ("hevc", "yuv422p10le", 3840, 2160, 25.0));
        let a = i.audio.unwrap();
        assert_eq!((a.codec.as_str(), a.rate, a.channels), ("pcm_s24le", 48000, 2));
    }

    #[test]
    fn mixpre_wav_and_cover_art() {
        let t = "  Duration: 00:00:03.00, bitrate: 4608 kb/s
  Stream #0:0: Audio: pcm_f32le ([3][0][0][0] / 0x0003), 48000 Hz, 4 channels, flt, 6144 kb/s
  Stream #0:1: Video: mjpeg (Baseline), yuvj420p(pc), 500x500, 90k tbr, 90k tbn (attached pic)";
        let i = parse(t);
        assert_eq!(i.duration, 3.0);
        assert!(i.video.is_none());
        assert_eq!(i.audio.unwrap().channels, 4);
    }

    #[test]
    fn mono_tracks_are_counted() {
        let text = "  Duration: 00:00:04.80, start: 0.000000, bitrate: 167999 kb/s
  Stream #0:0[0x1](und): Video: h264 (High 4:2:2) (avc1 / 0x31637661), yuv422p10le(tv, bt709/bt709/arib-std-b67, progressive), 3840x2160 [SAR 1:1 DAR 16:9], 159994 kb/s, 25 fps, 25 tbr, 25k tbn (default)
  Stream #0:1[0x2](und): Audio: pcm_s24be (in24 / 0x34326E69), 48000 Hz, mono, s32 (24 bit), 1152 kb/s (default)
  Stream #0:2[0x3](und): Audio: pcm_s24be (in24 / 0x34326E69), 48000 Hz, mono, s32 (24 bit), 1152 kb/s (default)
  Stream #0:3[0x4](und): Audio: pcm_s24be (in24 / 0x34326E69), 48000 Hz, mono, s32 (24 bit), 1152 kb/s (default)
  Stream #0:4[0x5](und): Audio: pcm_s24be (in24 / 0x34326E69), 48000 Hz, mono, s32 (24 bit), 1152 kb/s (default)
  Stream #0:5[0x6](und): Data: none (rtmd / 0x646D7472), 3532 kb/s (default)";
        let a = parse(text).audio.unwrap();
        assert_eq!((a.channels, a.tracks), (1, 4));
    }

    #[test]
    fn unknown_duration() {
        assert_eq!(parse("  Duration: N/A, bitrate: N/A").duration, 0.0);
    }
}
