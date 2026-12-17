//! Copy report: a CSV next to the copied files, one line per file and destination.

/// `betty_report.csv`, then `betty_report_2.csv`… : one per copy, never
/// overwritten (several cards can go into one dérush).
pub fn is_report(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    (n.starts_with("betty_report") || n.starts_with("betty report")) && n.ends_with(".csv")
}

use crate::{Item, Report};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub struct Row {
    source: String,
    dest: String,
    size: u64,
    xxh64: String,
    status: &'static str,
}

impl Row {
    pub fn new(item: &Item, dest_root: &Path, file: &str, xxh64: &str, status: &'static str) -> Self {
        Self {
            source: item.src.display().to_string(),
            dest: dest_root.join(file).display().to_string(),
            size: item.size,
            xxh64: xxh64.to_string(),
            status,
        }
    }
}

fn csv(s: &str) -> String {
    if s.contains([',', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn write(project: &Path, rows: &[Row], r: &Report) -> io::Result<PathBuf> {
    fs::create_dir_all(project)?;
    let mut out = String::from("source,destination,size,xxh64,status\n");
    for row in rows {
        out += &format!("{},{},{},{},{}\n", csv(&row.source), csv(&row.dest), row.size, row.xxh64, row.status);
    }
    out += &format!(
        "# files {} · copied {} · skipped {} · renamed {} · failed {} · {:.1}s{}\n",
        r.files,
        r.copied,
        r.skipped,
        r.renamed,
        r.failed.len(),
        r.seconds,
        if r.cancelled { " · cancelled" } else { "" }
    );
    let path = (1..)
        .map(|n| project.join(if n == 1 { "betty_report.csv".to_string() } else { format!("betty_report_{n}.csv") }))
        .find(|p| !p.exists())
        .expect("a free name");
    fs::write(&path, out)?;
    Ok(path)
}
