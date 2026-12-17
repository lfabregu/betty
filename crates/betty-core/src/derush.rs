//! The dérush key: what a dérush folder remembers so another card can be
//! added to it later ("Add to dérush…"). Written in `<dérush>/.betty/derush.json`
//! after each verified copy.
//!
//! The key is relative: moments are written as offsets from the first one
//! (durations and gaps), never as times of day. Camera clocks are not in
//! sync (three phones at a wedding), so each new card needs a starting
//! point: the order of its blocks (cut at its own pauses), or one rush the
//! user knows the moment of. The result is checked by hand before copying.

use crate::plan::{groups, is_media, key, Ctx, Group};
use betty_structure::Structure;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Key {
    pub version: u32,
    /// The structure (folders and rules), without any file.
    pub structure: Structure,
    /// Moments in shooting order, in seconds from the start of the first.
    pub moments: Vec<Moment>,
    /// Pause that cuts a card into blocks, in minutes.
    #[serde(default = "gap")]
    pub gap_minutes: u64,
    pub cards: Vec<Card>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Moment {
    pub name: String,
    /// Seconds from the start of the first moment.
    pub start: u64,
    pub end: u64,
}

fn gap() -> u64 {
    GAP_MINUTES
}

/// Times of day → offsets from the first moment.
fn relative(mut ms: Vec<Moment>) -> Vec<Moment> {
    if let Some(t0) = ms.iter().map(|m| m.start).min() {
        for m in &mut ms {
            m.start -= t0;
            m.end -= t0;
        }
    }
    ms
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Card {
    pub source: String,
    pub camera: Option<String>,
    pub copied: String,
}

/// Gap between shots that starts a new block (same default as Moments).
pub const GAP_MINUTES: u64 = 15;

fn path(folder: &Path) -> PathBuf {
    folder.join(".betty").join("derush.json")
}

pub fn read(folder: &Path) -> io::Result<Key> {
    let json = std::fs::read_to_string(path(folder))?;
    serde_json::from_str(&json).map_err(io::Error::other)
}

pub fn write(folder: &Path, k: &Key) -> io::Result<()> {
    std::fs::create_dir_all(folder.join(".betty"))?;
    std::fs::write(path(folder), serde_json::to_string_pretty(k).map_err(io::Error::other)?)
}

/// The moments of the card on screen, with their time span (its clock).
pub fn spans(c: &Ctx) -> Vec<Moment> {
    let mut by: BTreeMap<&str, (u64, u64)> = BTreeMap::new();
    for f in c.scan.files.iter().filter(|f| is_media(f)) {
        let (Some(m), Some(t)) = (c.s.moments.get(&key(f)), f.modified) else { continue };
        let e = by.entry(m.as_str()).or_insert((t, t));
        e.0 = e.0.min(t);
        e.1 = e.1.max(t);
    }
    let mut out: Vec<Moment> = by.into_iter().map(|(n, (a, b))| Moment { name: n.to_string(), start: a, end: b }).collect();
    out.sort_by_key(|m| m.start);
    relative(out)
}

/// The key after a verified copy of the card on screen into `existing`
/// (or a new key for a new dérush).
pub fn updated(existing: Option<Key>, c: &Ctx, card: Card) -> Key {
    let mut s = c.s.clone();
    s.moments.clear();
    s.excluded.clear();
    let mine = spans(c);
    match existing {
        None => Key { version: 1, structure: s, moments: mine, gap_minutes: GAP_MINUTES, cards: vec![card] },
        Some(mut k) => {
            k.structure = s;
            // New moment names join the list (placed after the others: this
            // card's clock says nothing about the first card's).
            let end = k.moments.iter().map(|m| m.end).max().unwrap_or(0);
            for m in mine {
                if !k.moments.iter().any(|x| x.name.eq_ignore_ascii_case(&m.name)) {
                    let len = m.end - m.start;
                    k.moments.push(Moment { name: m.name, start: end + 1, end: end + 1 + len });
                }
            }
            k.cards.push(card);
            k
        }
    }
}

/// A moment for each block of the new card: by order when the counts match,
/// else with the clock offset that best lines the blocks up with the
/// moments. O(B²·M) on a handful of blocks.
pub fn propose(moments: &[Moment], blocks: &[Group], gap_minutes: u64) -> Vec<(usize, String)> {
    if moments.is_empty() || blocks.is_empty() {
        return Vec::new();
    }
    if moments.len() == blocks.len() {
        return blocks.iter().enumerate().map(|(i, _)| (i, moments[i].name.clone())).collect();
    }
    let mid = |b: &Group| (b.start as i64 + b.end as i64) / 2;
    let margin = (gap_minutes * 60) as i64;
    let inside = |t: i64, m: &Moment| t >= m.start as i64 - margin && t <= m.end as i64 + margin;
    // Candidate offsets: one block's start on one moment's start.
    let mut best = (0i64, -1i64);
    for b in blocks {
        for m in moments {
            let off = b.start as i64 - m.start as i64;
            let score: i64 = blocks
                .iter()
                .filter(|x| moments.iter().any(|m| inside(mid(x) - off, m)))
                .map(|x| x.files.len() as i64)
                .sum();
            if score > best.1 {
                best = (off, score);
            }
        }
    }
    by_offset(moments, blocks, best.0, gap_minutes)
}

/// Each block goes to the moment its middle falls in (or the nearest),
/// once this card's clock is moved by `off` seconds onto the key.
pub fn by_offset(moments: &[Moment], blocks: &[Group], off: i64, gap_minutes: u64) -> Vec<(usize, String)> {
    if moments.is_empty() {
        return Vec::new();
    }
    let mid = |b: &Group| (b.start as i64 + b.end as i64) / 2;
    let margin = (gap_minutes * 60) as i64;
    let inside = |t: i64, m: &Moment| t >= m.start as i64 - margin && t <= m.end as i64 + margin;
    blocks
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let t = mid(b) - off;
            let near = moments
                .iter()
                .min_by_key(|m| if inside(t, m) { 0 } else { (t - m.start as i64).abs().min((t - m.end as i64).abs()) })
                .expect("moments is not empty");
            (i, near.name.clone())
        })
        .collect()
}

/// Files of the card on screen per moment. `anchor`: one rush the user
/// knows the moment of (its time, the moment's name); else by order.
pub fn proposal(c: &Ctx, k: &Key, anchor: Option<(u64, &str)>) -> Vec<(String, Vec<String>)> {
    let blocks = groups(c.scan, k.gap_minutes);
    let picked = match anchor.and_then(|(t, name)| Some((t, k.moments.iter().find(|m| m.name.eq_ignore_ascii_case(name))?))) {
        // The rush sits in the middle of its moment: that fixes the clock.
        Some((t, m)) => by_offset(&k.moments, &blocks, t as i64 - ((m.start + m.end) / 2) as i64, k.gap_minutes),
        None => propose(&k.moments, &blocks, k.gap_minutes),
    };
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for (i, name) in picked {
        let files = blocks[i].files.clone();
        match out.iter_mut().find(|(n, _)| *n == name) {
            Some((_, f)) => f.extend(files),
            None => out.push((name, files)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(start: u64, end: u64, n: usize) -> Group {
        Group { start, end, files: (0..n).map(|i| format!("f{start}_{i}")).collect() }
    }
    fn m(name: &str, start: u64, end: u64) -> Moment {
        Moment { name: name.into(), start, end }
    }

    #[test]
    fn same_count_goes_by_order_whatever_the_clock() {
        let ms = [m("ceremonie", 1000, 4000), m("cocktail", 9000, 12000)];
        // This camera's clock is 2 days off.
        let bs = [g(173_800, 176_000, 5), g(181_000, 183_000, 3)];
        let p = propose(&ms, &bs, GAP_MINUTES);
        assert_eq!(p, vec![(0, "ceremonie".to_string()), (1, "cocktail".to_string())]);
    }

    #[test]
    fn a_shifted_clock_is_found() {
        let ms = [m("prepa", 0, 3000), m("ceremonie", 8000, 11000), m("soiree", 30000, 40000)];
        // Same day, clock 1 hour ahead; this camera missed the prep.
        let bs = [g(11600, 14000, 10), g(33600, 36000, 4)];
        let p = propose(&ms, &bs, GAP_MINUTES);
        assert_eq!(p, vec![(0, "ceremonie".to_string()), (1, "soiree".to_string())]);
    }
}
