//! Resume journal: one JSON line per verified file, in `<project>/.betty/`.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    /// Planned path inside the destination.
    pub rel: String,
    /// Actual path (differs when a suffix was added).
    pub file: String,
    pub size: u64,
    pub xxh64: String,
}

pub struct Journal {
    entries: HashMap<String, Entry>,
    out: File,
    synced: std::time::Instant,
}

impl Journal {
    pub fn open(project: &Path) -> io::Result<Self> {
        let dir = project.join(".betty");
        fs::create_dir_all(&dir)?;
        let path = dir.join("journal.jsonl");
        let mut entries = HashMap::new();
        if let Ok(f) = File::open(&path) {
            for line in BufReader::new(f).lines().map_while(Result::ok) {
                if let Ok(e) = serde_json::from_str::<Entry>(&line) {
                    entries.insert(e.rel.clone(), e);
                }
            }
        }
        let out = OpenOptions::new().create(true).append(true).open(&path)?;
        Ok(Self { entries, out, synced: std::time::Instant::now() })
    }

    /// Files written by a copy (paths inside the destination).
    pub fn files(project: &Path) -> Option<Vec<String>> {
        let f = File::open(project.join(".betty").join("journal.jsonl")).ok()?;
        Some(
            BufReader::new(f)
                .lines()
                .map_while(Result::ok)
                .filter_map(|l| serde_json::from_str::<Entry>(&l).ok())
                .map(|e| e.file)
                .collect(),
        )
    }

    /// Already verified, and still on disk with the right size.
    pub fn has(&self, rel: &str, size: u64, dest: &Path) -> bool {
        self.entries.get(rel).is_some_and(|e| {
            e.size == size && fs::metadata(dest.join(&e.file)).map(|m| m.len() == size).unwrap_or(false)
        })
    }

    pub fn get(&self, rel: &str) -> Option<&Entry> {
        self.entries.get(rel)
    }

    pub fn add(&mut self, e: Entry) -> io::Result<()> {
        let line = serde_json::to_string(&e).map_err(io::Error::other)?;
        writeln!(self.out, "{line}")?;
        // Synced at most once a second: each file is already synced before
        // it gets its name, so a line lost in a crash only means that file
        // is checked again (and found "already there") on resume.
        if self.synced.elapsed() >= std::time::Duration::from_secs(1) {
            self.out.sync_data()?;
            self.synced = std::time::Instant::now();
        }
        self.entries.insert(e.rel.clone(), e);
        Ok(())
    }
}

impl Drop for Journal {
    fn drop(&mut self) {
        let _ = self.out.sync_data();
    }
}
