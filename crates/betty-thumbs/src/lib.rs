//! Thumbnails.
//!
//! - JPEG: decoded at 1/2, 1/4 or 1/8 scale straight from the DCT (fast),
//!   turned upright from the EXIF orientation, re-encoded small.
//! - RAW: the camera already stores a JPEG preview inside the file; Betty
//!   takes the largest one found near the start of the file.
//! - Video: one frame from Betty's FFmpeg, else from macOS Quick Look.
//!
//! Read-only: the source file is only opened for reading. Results are
//! cached by the caller.

use betty_media::{classify, photo_format, MediaKind, PhotoFormat};
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::process::Stdio;

/// An encoded image ready to show.
pub struct Thumb {
    pub bytes: Vec<u8>,
    pub mime: &'static str,
}

pub fn thumbnail(src: &Path, max: u16) -> io::Result<Thumb> {
    match classify(src) {
        MediaKind::Photo => match photo_format(src) {
            Some(PhotoFormat::Jpeg) => {
                let data = std::fs::read(src)?;
                jpeg_thumb(&data, max, orientation(&data))
            }
            Some(PhotoFormat::Raw) => raw_thumb(src, max),
            _ => Err(io::Error::other("format not supported yet")),
        },
        MediaKind::Video => video_thumb(src, max),
        _ => Err(io::Error::other("no thumbnail for this file")),
    }
}

/// Same as [`thumbnail`], kept in `cache` so each file is decoded once.
/// The cache name changes when the file changes (size, date).
pub fn cached(src: &Path, max: u16, cache: &Path) -> io::Result<Thumb> {
    use std::hash::{Hash, Hasher};
    let meta = std::fs::metadata(src)?;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (src, meta.len(), meta.modified().ok(), max).hash(&mut h);
    let name = format!("{:016x}", h.finish());
    for (ext, mime) in [("jpg", "image/jpeg"), ("png", "image/png")] {
        if let Ok(bytes) = std::fs::read(cache.join(format!("{name}.{ext}"))) {
            return Ok(Thumb { bytes, mime });
        }
    }
    let t = thumbnail(src, max)?;
    let ext = if t.mime == "image/png" { "png" } else { "jpg" };
    if std::fs::create_dir_all(cache).is_ok() {
        let _ = std::fs::write(cache.join(format!("{name}.{ext}")), &t.bytes);
    }
    Ok(t)
}

/// EXIF orientation (1 = upright) of a JPEG or TIFF-based file.
fn orientation(data: &[u8]) -> u16 {
    let exif = exif::Reader::new().read_from_container(&mut io::Cursor::new(data));
    exif.ok()
        .and_then(|e| e.get_field(exif::Tag::Orientation, exif::In::PRIMARY).and_then(|f| f.value.get_uint(0)))
        .map(|o| o as u16)
        .unwrap_or(1)
}

fn jpeg_thumb(data: &[u8], max: u16, orient: u16) -> io::Result<Thumb> {
    let mut dec = jpeg_decoder::Decoder::new(data);
    dec.scale(max, max).map_err(io::Error::other)?;
    let pixels = dec.decode().map_err(io::Error::other)?;
    let info = dec.info().ok_or_else(|| io::Error::other("no image"))?;
    let (w, h) = (info.width as usize, info.height as usize);
    let rgb = match info.pixel_format {
        jpeg_decoder::PixelFormat::RGB24 => pixels,
        jpeg_decoder::PixelFormat::L8 => pixels.iter().flat_map(|&l| [l, l, l]).collect(),
        _ => return Err(io::Error::other("pixel format not supported")),
    };
    let (rgb, w, h) = shrink(rgb, w, h, max as usize);
    let (rgb, w, h) = rotate(rgb, w, h, orient);
    let mut out = Vec::new();
    jpeg_encoder::Encoder::new(&mut out, 82)
        .encode(&rgb, w as u16, h as u16, jpeg_encoder::ColorType::Rgb)
        .map_err(io::Error::other)?;
    Ok(Thumb { bytes: out, mime: "image/jpeg" })
}

/// Box downscale so the longest side is at most `max`.
fn shrink(rgb: Vec<u8>, w: usize, h: usize, max: usize) -> (Vec<u8>, usize, usize) {
    let f = w.max(h).div_ceil(max);
    if f <= 1 {
        return (rgb, w, h);
    }
    let (nw, nh) = (w / f, h / f);
    let mut out = vec![0u8; nw * nh * 3];
    for y in 0..nh {
        for x in 0..nw {
            let mut acc = [0u32; 3];
            for dy in 0..f {
                let row = (y * f + dy) * w;
                for dx in 0..f {
                    let i = (row + x * f + dx) * 3;
                    acc[0] += rgb[i] as u32;
                    acc[1] += rgb[i + 1] as u32;
                    acc[2] += rgb[i + 2] as u32;
                }
            }
            let o = (y * nw + x) * 3;
            let n = (f * f) as u32;
            out[o] = (acc[0] / n) as u8;
            out[o + 1] = (acc[1] / n) as u8;
            out[o + 2] = (acc[2] / n) as u8;
        }
    }
    (out, nw, nh)
}

/// Applies EXIF orientations 3 (180°), 6 (90° clockwise) and 8 (90° counter-clockwise).
fn rotate(rgb: Vec<u8>, w: usize, h: usize, orient: u16) -> (Vec<u8>, usize, usize) {
    let px = |x: usize, y: usize| {
        let i = (y * w + x) * 3;
        [rgb[i], rgb[i + 1], rgb[i + 2]]
    };
    match orient {
        3 => {
            let mut out = Vec::with_capacity(rgb.len());
            for y in (0..h).rev() {
                for x in (0..w).rev() {
                    out.extend(px(x, y));
                }
            }
            (out, w, h)
        }
        6 | 8 => {
            let mut out = Vec::with_capacity(rgb.len());
            for ny in 0..w {
                for nx in 0..h {
                    let (x, y) = if orient == 6 { (ny, h - 1 - nx) } else { (w - 1 - ny, nx) };
                    out.extend(px(x, y));
                }
            }
            (out, h, w)
        }
        _ => (rgb, w, h),
    }
}

/// The largest JPEG preview stored in the first megabytes of a RAW file.
fn raw_thumb(src: &Path, max: u16) -> io::Result<Thumb> {
    let mut head = Vec::new();
    File::open(src)?.take(8 << 20).read_to_end(&mut head)?;
    let orient = orientation(&head);
    // Every embedded JPEG, largest first: a false start (bytes that look
    // like a JPEG header) is skipped for the next one that decodes.
    let mut found: Vec<(usize, &[u8])> = Vec::new();
    let mut i = 0;
    while let Some(p) = find(&head[i..], &[0xFF, 0xD8, 0xFF]) {
        let start = i + p;
        let slice = &head[start..];
        let mut dec = jpeg_decoder::Decoder::new(slice);
        if dec.read_info().is_ok() {
            if let Some(info) = dec.info() {
                found.push((info.width as usize * info.height as usize, slice));
            }
        }
        i = start + 3;
    }
    found.sort_by_key(|&(area, _)| std::cmp::Reverse(area));
    let mut last = io::Error::other("no preview in this RAW");
    for (_, jpeg) in found {
        let inner = orientation(jpeg);
        match jpeg_thumb(jpeg, max, if inner != 1 { inner } else { orient }) {
            Ok(t) => return Ok(t),
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn video_thumb(src: &Path, max: u16) -> io::Result<Thumb> {
    if let Ok(mut c) = betty_play::command() {
        let out = c
            // Nearest keyframe only: one picture decoded, whatever the GOP.
            .args(["-v", "error", "-skip_frame", "nokey", "-noaccurate_seek", "-ss", "1", "-i"])
            .arg(src)
            .args(["-frames:v", "1", "-vf", &format!("scale={max}:{max}:force_original_aspect_ratio=decrease"), "-f", "mjpeg", "-"])
            .stderr(Stdio::null())
            .output()?;
        if out.status.success() && !out.stdout.is_empty() {
            return Ok(Thumb { bytes: out.stdout, mime: "image/jpeg" });
        }
    }
    quick_look(src, max)
}

#[cfg(target_os = "macos")]
fn quick_look(src: &Path, max: u16) -> io::Result<Thumb> {
    let dir = std::env::temp_dir().join(format!("betty-ql-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let status = std::process::Command::new("/usr/bin/qlmanage")
        .args(["-t", "-s", &max.to_string(), "-o"])
        .arg(&dir)
        .arg(src)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    let name = format!("{}.png", src.file_name().unwrap_or_default().to_string_lossy());
    let png = dir.join(name);
    let bytes = std::fs::read(&png);
    let _ = std::fs::remove_file(&png);
    match bytes {
        Ok(b) if status.success() => Ok(Thumb { bytes: b, mime: "image/png" }),
        _ => Err(io::Error::other("no video frame")),
    }
}

#[cfg(not(target_os = "macos"))]
fn quick_look(_: &Path, _: u16) -> io::Result<Thumb> {
    Err(io::Error::other("FFmpeg not found"))
}
