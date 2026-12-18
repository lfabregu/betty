//! Which camera made a file.
//!
//! - Photos: EXIF Make, Model and body serial (RW2, ARW, NEF, DNG and JPEG
//!   are TIFF inside; only the first bytes are read).
//! - Videos: the camera's own XML (Panasonic, Sony) or the QuickTime
//!   `©mak` / `©mod` tags, found by walking the file's boxes without
//!   reading the image data.
//! - Sony sidecars (`C0001M01.XML`) are read when there is one.
//!
//! Read-only, and nothing here needs FFmpeg.

use betty_media::{classify, MediaKind};
use serde::Serialize;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Camera {
    pub make: String,
    pub model: String,
    pub serial: Option<String>,
}

impl Camera {
    fn new(make: &str, model: &str, serial: Option<String>) -> Option<Self> {
        let make = brand(make);
        let model = model_name(&make, model);
        (!make.is_empty() && !model.is_empty()).then_some(Self::built(make, model, serial))
    }

    /// A device that gives one name only (a sound recorder: "MixPre-6 II").
    fn named(name: &str, serial: Option<String>) -> Option<Self> {
        let model = model_name("", name);
        (!model.is_empty()).then(|| Self::built(String::new(), model, serial))
    }

    fn built(make: String, model: String, serial: Option<String>) -> Self {
        Self { make, model, serial: serial.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) }
    }

    /// Folder name: `Panasonic_DC-S1M2`, `Sony_ILME-FX3`.
    pub fn folder(&self) -> String {
        if self.make.is_empty() {
            self.model.clone()
        } else {
            format!("{}_{}", self.make.replace(' ', "_"), self.model)
        }
    }
}

/// "NIKON CORPORATION" → "Nikon", "SONY" → "Sony", "FUJIFILM" → "Fujifilm".
fn brand(make: &str) -> String {
    let first = make.split_whitespace().next().unwrap_or("").trim_matches(|c: char| !c.is_alphanumeric());
    let mut c = first.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c.flat_map(|x| x.to_lowercase())).collect(),
        None => String::new(),
    }
}

/// Model without the brand, spaces turned into dashes, safe as a folder name.
fn model_name(brand: &str, model: &str) -> String {
    let m = model.trim();
    let m = if m.to_lowercase().starts_with(&brand.to_lowercase()) { m[brand.len()..].trim() } else { m };
    m.split_whitespace()
        .collect::<Vec<_>>()
        .join("-")
        .chars()
        .map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '-' } else { c })
        .collect()
}

/// The camera of a file, if it says. `sidecar` is a Sony-style XML next to a clip.
pub fn camera(path: &Path, sidecar: Option<&Path>) -> Option<Camera> {
    if let Some(c) = sidecar.and_then(|s| std::fs::read(s).ok()).and_then(|x| from_xml(&String::from_utf8_lossy(&x))) {
        return Some(c);
    }
    match classify(path) {
        MediaKind::Photo => photo(path).ok().flatten(),
        MediaKind::Video => video(path).ok().flatten(),
        MediaKind::Audio => audio(path).ok().flatten(),
        _ => None,
    }
}

fn photo(path: &Path) -> io::Result<Option<Camera>> {
    let mut head = Vec::new();
    File::open(path)?.take(512 << 10).read_to_end(&mut head)?;
    // Panasonic RW2 is TIFF with its own magic number.
    if head.len() > 4 && &head[..4] == b"IIU\0" {
        head[2] = 0x2A;
    }
    let reader = exif::Reader::new();
    let exif = if head.starts_with(b"II*\0") || head.starts_with(b"MM\0*") {
        reader.read_raw(head.clone())
    } else {
        reader.read_from_container(&mut io::Cursor::new(&head))
    };
    // RAW files also carry a JPEG preview with its own EXIF: try that next.
    let exif = exif.or_else(|e| {
        let i = head.windows(4).position(|w| w == [0xFF, 0xD8, 0xFF, 0xE1]).ok_or(e)?;
        reader.read_from_container(&mut io::Cursor::new(&head[i..]))
    });
    let Ok(exif) = exif else { return Ok(None) };
    let text = |tag| {
        exif.get_field(tag, exif::In::PRIMARY).map(|f| match &f.value {
            exif::Value::Ascii(v) => v.iter().map(|s| String::from_utf8_lossy(s).trim().to_string()).collect::<Vec<_>>().join(" "),
            v => v.display_as(tag).to_string(),
        })
    };
    let (Some(make), Some(model)) = (text(exif::Tag::Make), text(exif::Tag::Model)) else { return Ok(None) };
    Ok(Camera::new(&make, &model, text(exif::Tag::BodySerialNumber)))
}

/// Camera XML: Panasonic `<Manufacturer>…<ModelName>…`, Sony
/// `<Device manufacturer="Sony" modelName="ILME-FX3" serialNo="…"/>`.
fn from_xml(x: &str) -> Option<Camera> {
    let element = |name: &str| {
        let open = format!("<{name}>");
        let i = x.find(&open)? + open.len();
        let j = x[i..].find('<')? + i;
        Some(x[i..j].trim().to_string())
    };
    let attribute = |name: &str| {
        let key = format!("{name}=\"");
        let i = x.find(&key)? + key.len();
        let j = x[i..].find('"')? + i;
        Some(x[i..j].to_string())
    };
    let make = element("Manufacturer").or_else(|| attribute("manufacturer"))?;
    let model = element("ModelName").or_else(|| attribute("modelName"))?;
    let serial = element("SerialNo").or_else(|| attribute("serialNo"));
    Camera::new(&make, &model, serial)
}

/// Walks the top boxes of a QuickTime / MP4 file. Inside `moov`, only the
/// metadata boxes are read; tracks and image data are skipped.
fn video(path: &Path) -> io::Result<Option<Camera>> {
    let mut f = File::open(path)?;
    let len = f.metadata()?.len();
    let mut at = 0u64;
    while at + 8 <= len {
        let (kind, size, header) = read_box(&mut f, at, len)?;
        if &kind == b"moov" {
            return moov(&mut f, at + header, at + size);
        }
        if size == 0 {
            break;
        }
        at += size;
    }
    Ok(None)
}

fn moov(f: &mut File, start: u64, end: u64) -> io::Result<Option<Camera>> {
    let mut at = start;
    let mut mak = None;
    let mut mod_ = None;
    while at + 8 <= end {
        let (kind, size, header) = read_box(f, at, end)?;
        if size == 0 {
            break;
        }
        if matches!(&kind, b"udta" | b"meta" | b"uuid" | b"XMP_") && size <= 8 << 20 {
            let mut body = vec![0u8; (size - header) as usize];
            f.seek(SeekFrom::Start(at + header))?;
            f.read_exact(&mut body)?;
            if let Some(c) = from_xml(&String::from_utf8_lossy(&body)) {
                return Ok(Some(c));
            }
            if let Some(c) = nikon(&body) {
                return Ok(Some(c));
            }
            mak = mak.or_else(|| qt_text(&body, b"\xa9mak"));
            mod_ = mod_.or_else(|| qt_text(&body, b"\xa9mod"));
        }
        at += size;
    }
    Ok(match (mak, mod_) {
        (Some(a), Some(b)) => Camera::new(&a, &b, None),
        _ => None,
    })
}

/// Nikon writes its own tags (`NCDT`): "NIKON CORPORATION", then the
/// model ("NIKON Z 6_2"), as plain strings.
fn nikon(body: &[u8]) -> Option<Camera> {
    body.windows(4).position(|w| w == b"NCDT")?;
    let strings: Vec<String> = body
        .split(|&b| b == 0 || !(0x20..0x7f).contains(&b))
        .filter(|s| s.len() >= 5)
        .map(|s| String::from_utf8_lossy(s).trim().to_string())
        .collect();
    let make = strings.iter().position(|s| s.to_uppercase().starts_with("NIKON CORP"))?;
    let model = strings[make + 1..].iter().find(|s| s.to_uppercase().starts_with("NIKON "))?;
    Camera::new(&strings[make], model, None)
}

/// Broadcast WAV (sound recorders): the `bext` chunk names the device
/// that recorded ("Originator"); the `iXML` chunk may say more.
fn audio(path: &Path) -> io::Result<Option<Camera>> {
    let mut f = File::open(path)?;
    let mut h = [0u8; 12];
    if f.read(&mut h)? < 12 || &h[..4] != b"RIFF" || &h[8..] != b"WAVE" {
        return Ok(None);
    }
    let len = f.metadata()?.len();
    let mut at = 12u64;
    let mut originator = None;
    while at + 8 <= len {
        let mut c = [0u8; 8];
        f.seek(SeekFrom::Start(at))?;
        f.read_exact(&mut c)?;
        let size = u32::from_le_bytes([c[4], c[5], c[6], c[7]]) as u64;
        let id = &c[..4];
        if (id == b"bext" || id == b"iXML") && size <= 1 << 20 {
            let mut body = vec![0u8; size as usize];
            f.read_exact(&mut body)?;
            if id == b"iXML" {
                if let Some(cam) = from_xml(&String::from_utf8_lossy(&body)) {
                    return Ok(Some(cam));
                }
            } else if body.len() >= 288 {
                // bext: Description (256 bytes), then Originator (32 bytes).
                let o = String::from_utf8_lossy(&body[256..288]).trim_matches(char::from(0)).trim().to_string();
                if !o.is_empty() {
                    originator = Some(o);
                }
            }
        }
        at += 8 + size + (size & 1);
    }
    Ok(originator.and_then(|o| recorder(&o)))
}

/// When a sound recorder started the take, by its own clock: bext
/// OriginationDate and OriginationTime ("2026-12-15", "15:04:52"), local time.
/// The file's date can differ (MixPre writes it in another time zone).
pub fn recorded_at(path: &Path) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let mut h = [0u8; 12];
    if f.read(&mut h).ok()? < 12 || &h[..4] != b"RIFF" || &h[8..] != b"WAVE" {
        return None;
    }
    let len = f.metadata().ok()?.len();
    let mut at = 12u64;
    while at + 8 <= len {
        let mut c = [0u8; 8];
        f.seek(SeekFrom::Start(at)).ok()?;
        f.read_exact(&mut c).ok()?;
        let size = u32::from_le_bytes([c[4], c[5], c[6], c[7]]) as u64;
        if &c[..4] == b"bext" && size >= 338 {
            let mut b = [0u8; 338];
            f.read_exact(&mut b).ok()?;
            let date = std::str::from_utf8(&b[320..330]).ok()?;
            let time = std::str::from_utf8(&b[330..338]).ok()?;
            // Some recorders write ':' or '/' or ' ' as separators.
            let norm = |s: &str, sep: char| s.chars().map(|ch| if ch.is_ascii_digit() { ch } else { sep }).collect::<String>();
            let (d, t) = (norm(date, '-'), norm(time, ':'));
            return d.chars().filter(char::is_ascii_digit).count().eq(&8).then(|| format!("{d} {t}"));
        }
        if &c[..4] == b"data" {
            return None; // bext comes before the sound
        }
        at += 8 + size + (size & 1);
    }
    None
}

/// A recorder's bext Originator: "SoundDev: MixPre-3 II TE09211234" →
/// Sound Devices, MixPre-3-II, serial TE09211234. Without a maker prefix,
/// the whole text is the model.
fn recorder(o: &str) -> Option<Camera> {
    let Some((maker, rest)) = o.split_once(':') else { return Camera::named(o, None) };
    let mut words: Vec<&str> = rest.split_whitespace().collect();
    let serial = match words.last() {
        Some(w) if words.len() > 1 && w.len() >= 6 && w.chars().any(|c| c.is_ascii_digit()) && w.chars().any(|c| c.is_ascii_alphabetic()) => {
            words.pop().map(str::to_string)
        }
        _ => None,
    };
    let make = match maker.trim().to_ascii_lowercase().as_str() {
        "sounddev" | "sound devices" => "Sound Devices".to_string(),
        m => brand(m),
    };
    let model = model_name(&make, &words.join(" "));
    if model.is_empty() {
        return None;
    }
    Some(if make.is_empty() { Camera::built(String::new(), model, serial) } else { Camera::built(make, model, serial) })
}

/// A QuickTime user-data string: box `©mak`, then length, language, text.
fn qt_text(body: &[u8], tag: &[u8; 4]) -> Option<String> {
    let i = body.windows(4).position(|w| w == tag)?;
    let rest = body.get(i + 4..)?;
    let n = u16::from_be_bytes([*rest.first()?, *rest.get(1)?]) as usize;
    let s = rest.get(4..4 + n)?;
    Some(String::from_utf8_lossy(s).trim_matches(char::from(0)).trim().to_string())
}

/// Box at `at`: (type, total size, header size).
fn read_box(f: &mut File, at: u64, end: u64) -> io::Result<([u8; 4], u64, u64)> {
    let mut h = [0u8; 16];
    f.seek(SeekFrom::Start(at))?;
    let n = f.read(&mut h)?;
    if n < 8 {
        return Ok((*b"\0\0\0\0", 0, 8));
    }
    let size32 = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as u64;
    let kind = [h[4], h[5], h[6], h[7]];
    let (size, header) = match size32 {
        1 if n >= 16 => (u64::from_be_bytes(h[8..16].try_into().unwrap()), 16),
        0 => (end - at, 8),
        s => (s, 8),
    };
    Ok((kind, if size < header { 0 } else { size }, header))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(Camera::new("NIKON CORPORATION", "NIKON Z 6_2", None).unwrap().folder(), "Nikon_Z-6_2");
        assert_eq!(Camera::new("SONY", "ILME-FX3", None).unwrap().folder(), "Sony_ILME-FX3");
        assert_eq!(Camera::new("Panasonic", "DC-S1M2", None).unwrap().folder(), "Panasonic_DC-S1M2");
        assert_eq!(Camera::new("Canon", "Canon EOS R5", None).unwrap().folder(), "Canon_EOS-R5");
    }

    #[test]
    fn sony_sidecar() {
        let x = r#"<NonRealTimeMeta><Device manufacturer="Sony" modelName="ILME-FX3" serialNo="1234567"/></NonRealTimeMeta>"#;
        let c = from_xml(x).unwrap();
        assert_eq!(c.folder(), "Sony_ILME-FX3");
        assert_eq!(c.serial.as_deref(), Some("1234567"));
    }

    /// Real files from a LUMIX card, if present on this machine (not in the repo).
    #[test]
    fn real_lumix_files() {
        let dir = Path::new("/mnt/user-data/uploads/LUMIX/DCIM/101_PANA");
        if !dir.is_dir() {
            return;
        }
        for f in ["P1012771.RW2", "P1012771.JPG", "P1012770.MOV"] {
            let t = std::time::Instant::now();
            let c = camera(&dir.join(f), None).unwrap_or_else(|| panic!("{f}: no camera"));
            eprintln!("{f}: {c:?} in {:?}", t.elapsed());
            assert_eq!(c.folder(), "Panasonic_DC-S1M2");
        }
    }

    #[test]
    fn sound_recorder_from_bext() {
        let mut bext = vec![0u8; 602];
        bext[256..256 + 11].copy_from_slice(b"MixPre-6 II");
        let mut wav = b"RIFF\0\0\0\0WAVE".to_vec();
        wav.extend_from_slice(b"bext");
        wav.extend_from_slice(&(bext.len() as u32).to_le_bytes());
        wav.extend_from_slice(&bext);
        wav.extend_from_slice(b"data\x04\0\0\0\0\0\0\0");
        let p = std::env::temp_dir().join(format!("betty-meta-{}.wav", std::process::id()));
        std::fs::write(&p, wav).unwrap();
        assert_eq!(camera(&p, None).unwrap().folder(), "MixPre-6-II");
    }

    #[test]
    fn recorder_clock() {
        let mut bext = vec![0u8; 602];
        bext[320..338].copy_from_slice(b"2026-12-1515:04:52");
        let mut wav = b"RIFF\0\0\0\0WAVE".to_vec();
        wav.extend_from_slice(b"bext");
        wav.extend_from_slice(&(bext.len() as u32).to_le_bytes());
        wav.extend_from_slice(&bext);
        let p = std::env::temp_dir().join(format!("betty-meta-clock-{}.wav", std::process::id()));
        std::fs::write(&p, wav).unwrap();
        assert_eq!(recorded_at(&p).as_deref(), Some("2026-12-15 15:04:52"));
    }

    #[test]
    fn mixpre_originator() {
        let c = recorder("SoundDev: MixPre-3 II TE09211234").unwrap();
        assert_eq!((c.make.as_str(), c.model.as_str(), c.serial.as_deref()), ("Sound Devices", "MixPre-3-II", Some("TE09211234")));
        assert_eq!(c.folder(), "Sound_Devices_MixPre-3-II");
        assert_eq!(recorder("ZOOM: F3").unwrap().folder(), "Zoom_F3");
    }

    #[test]
    fn nikon_tags() {
        let body = b"xxNCDT\0\0NCTG\0\x01NIKON CORPORATION\0\0\x02NIKON Z 6_2\0";
        assert_eq!(nikon(body).unwrap().folder(), "Nikon_Z-6_2");
    }
}
