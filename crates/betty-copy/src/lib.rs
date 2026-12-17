//! Verified copy.
//!
//! - The source is opened read-only and read once. Reading, hashing and
//!   writing overlap: one thread per destination writes while the next
//!   chunk is read, so two disks are fed at once at full speed.
//! - Destinations are verified in parallel too.
//! - Each file is written as `name.betty-part`, synced, then renamed: a
//!   half-written file never carries the final name.
//! - Each destination file is read back (bypassing the cache where the OS
//!   allows it) and its xxHash64 compared with the source's.
//! - Verified files go in a journal (`.betty/journal.jsonl` in each
//!   destination), so an interrupted copy resumes where it stopped.
//! - Nothing is ever overwritten: a different file with the same name gets
//!   a `_1`, `_2`… suffix.

mod journal;
mod report;

use journal::{Entry, Journal};
use serde::Serialize;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use xxhash_rust::xxh64::Xxh64;

const CHUNK: usize = 4 << 20;
/// Chunks in flight between the reader and the writers.
const RING: usize = 6;
const PART: &str = "betty-part";

/// One file to copy.
#[derive(Debug, Clone, Serialize)]
pub struct Item {
    /// Absolute source path.
    pub src: PathBuf,
    /// Path inside each destination, e.g. `2026-06-14_Wedding/Video/P1000.MOV`.
    pub rel: PathBuf,
    pub size: u64,
}

#[derive(Debug, Clone)]
pub struct Job {
    pub items: Vec<Item>,
    /// Destination roots (work drive, backup drive…).
    pub dests: Vec<PathBuf>,
    /// Folder under each destination that holds the journal and the report.
    pub project: PathBuf,
    /// Folders to create even when empty (Export, Edit…), relative to each destination.
    pub dirs: Vec<PathBuf>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub files_done: usize,
    pub files_total: usize,
    pub bytes_done: u64,
    pub bytes_total: u64,
    /// Read + write + verify work, for a smooth progress bar.
    pub work_done: u64,
    pub work_total: u64,
    pub current: String,
    pub phase: Phase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Copy,
    Verify,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Failure {
    pub file: String,
    pub dest: String,
    pub error: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub files: usize,
    pub bytes: u64,
    /// Files copied and verified in this run.
    pub copied: usize,
    /// Files already verified by an earlier run, or identical files already there.
    pub skipped: usize,
    pub renamed: usize,
    pub failed: Vec<Failure>,
    pub cancelled: bool,
    pub seconds: f64,
    pub reports: Vec<PathBuf>,
}

impl Report {
    pub fn ok(&self) -> bool {
        self.failed.is_empty() && !self.cancelled
    }
}

/// The project folder to copy into: `wanted` if it is free (absent or
/// empty) in every destination, else `wanted_2`, `wanted_3`…
/// Two copies never share a folder.
pub fn free_project(dests: &[PathBuf], wanted: &str) -> String {
    let free = |name: &str| {
        dests.iter().all(|d| {
            let dir = d.join(name);
            !dir.exists() || fs::read_dir(&dir).map(|mut r| r.next().is_none()).unwrap_or(false)
        })
    };
    (1..)
        .map(|n| if n == 1 { wanted.to_string() } else { format!("{wanted}_{n}") })
        .find(|name| free(name))
        .unwrap_or_else(|| wanted.to_string())
}

/// Deletes a copy Betty made: only the files its journal lists, its report
/// and journal, then the folders left empty. Anything else is kept.
/// Returns the number of files deleted.
pub fn remove(dest: &Path, project: &Path) -> io::Result<usize> {
    let dir = dest.join(project);
    let Some(files) = journal::Journal::files(&dir) else {
        return Ok(0); // Not a Betty copy: touch nothing.
    };
    let mut n = 0;
    for f in files {
        let path = dest.join(&f);
        // Never outside the project folder.
        if path.starts_with(&dir) && fs::remove_file(&path).is_ok() {
            n += 1;
        }
    }
    if let Ok(entries) = fs::read_dir(&dir) {
        for e in entries.flatten() {
            if report::is_report(&e.file_name().to_string_lossy()) {
                let _ = fs::remove_file(e.path());
            }
        }
    }
    fs::remove_dir_all(dir.join(".betty"))?;
    remove_empty_dirs(&dir);
    Ok(n)
}

fn remove_empty_dirs(dir: &Path) {
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                remove_empty_dirs(&e.path());
            }
        }
    }
    let _ = fs::remove_dir(dir); // Fails, as wanted, when not empty.
}

/// Runs a copy job. `on_progress` is called often; throttle on the caller side.
pub fn run(job: &Job, cancel: &AtomicBool, mut on_progress: impl FnMut(&Progress)) -> io::Result<Report> {
    let started = Instant::now();
    let nd = job.dests.len() as u64;
    let bytes_total: u64 = job.items.iter().map(|i| i.size).sum();
    let mut p = Progress {
        files_done: 0,
        files_total: job.items.len(),
        bytes_done: 0,
        bytes_total,
        work_done: 0,
        work_total: bytes_total * (1 + nd),
        current: String::new(),
        phase: Phase::Copy,
    };
    let mut report = Report { files: job.items.len(), bytes: bytes_total, ..Default::default() };

    let mut journals = Vec::new();
    for d in &job.dests {
        journals.push(Journal::open(&d.join(&job.project))?);
        for dir in &job.dirs {
            fs::create_dir_all(d.join(dir))?;
        }
    }
    let mut rows = Vec::with_capacity(job.items.len());
    // Reused for every file: no allocation (and no page faults) per chunk.
    let mut pool: Vec<Vec<u8>> = (0..RING).map(|_| vec![0u8; CHUNK]).collect();

    for item in &job.items {
        if cancel.load(Ordering::Relaxed) {
            report.cancelled = true;
            break;
        }
        let rel = item.rel.to_string_lossy().replace('\\', "/");
        p.current = rel.clone();

        // Destinations where this file still has to be written.
        let todo: Vec<usize> = (0..job.dests.len())
            .filter(|&k| !journals[k].has(&rel, item.size, &job.dests[k]))
            .collect();
        if todo.is_empty() {
            report.skipped += 1;
            for (k, d) in job.dests.iter().enumerate() {
                if let Some(e) = journals[k].get(&rel) {
                    rows.push(report::Row::new(item, d, &e.file, &e.xxh64, "verified earlier"));
                }
            }
            advance(&mut p, item.size, nd, &mut on_progress);
            continue;
        }

        match copy_one(item, job, &todo, &mut pool, cancel, &mut p, &mut on_progress) {
            Ok(None) => {
                report.cancelled = true;
                break;
            }
            Ok(Some((hash, outcomes))) => {
                let mut all_ok = true;
                for (k, out) in outcomes {
                    let dest = &job.dests[k];
                    match out {
                        Ok((file, status)) => {
                            if status == "renamed" {
                                report.renamed += 1;
                            }
                            journals[k].add(Entry { rel: rel.clone(), file: file.clone(), size: item.size, xxh64: hash.clone() })?;
                            rows.push(report::Row::new(item, dest, &file, &hash, status));
                        }
                        Err(e) => {
                            all_ok = false;
                            report.failed.push(Failure { file: rel.clone(), dest: dest.display().to_string(), error: e.to_string() });
                            rows.push(report::Row::new(item, dest, &rel, &hash, "FAILED"));
                        }
                    }
                }
                if all_ok {
                    report.copied += 1;
                }
            }
            Err(e) => {
                // The source itself could not be read.
                for d in &job.dests {
                    report.failed.push(Failure { file: rel.clone(), dest: d.display().to_string(), error: e.to_string() });
                }
            }
        }
        p.files_done += 1;
        p.bytes_done += item.size;
        p.work_done = work_before(&p, nd);
        on_progress(&p);
    }

    report.seconds = started.elapsed().as_secs_f64();
    for d in &job.dests {
        if let Ok(path) = report::write(&d.join(&job.project), &rows, &report) {
            report.reports.push(path);
        }
    }
    Ok(report)
}

fn work_before(p: &Progress, nd: u64) -> u64 {
    p.bytes_done * (1 + nd)
}

fn advance(p: &mut Progress, size: u64, nd: u64, on: &mut impl FnMut(&Progress)) {
    p.files_done += 1;
    p.bytes_done += size;
    p.work_done = work_before(p, nd);
    on(p);
}

type Outcome = io::Result<(String, &'static str)>;
/// The source hash and what happened in each destination.
type Copied = (String, Vec<(usize, Outcome)>);

/// Takes the oldest chunk of the ring once no writer holds it any more.
fn reclaim(ring: &mut std::collections::VecDeque<Arc<Vec<u8>>>) -> Arc<Vec<u8>> {
    let mut a = ring.pop_front().expect("ring is never empty");
    while Arc::get_mut(&mut a).is_none() {
        std::thread::sleep(Duration::from_micros(100));
    }
    a
}

/// Copies one file to the destinations in `todo`. Returns `None` if cancelled.
fn copy_one(
    item: &Item,
    job: &Job,
    todo: &[usize],
    pool: &mut Vec<Vec<u8>>,
    cancel: &AtomicBool,
    p: &mut Progress,
    on: &mut impl FnMut(&Progress),
) -> io::Result<Option<Copied>> {
    let nd = job.dests.len() as u64;
    let base = work_before(p, nd);
    let mut src = File::open(&item.src)?;
    let mtime = src.metadata().and_then(|m| m.modified()).ok();

    // One part file per destination. A destination that fails here is
    // reported but does not stop the others.
    let mut targets = Vec::new();
    let mut files = Vec::new();
    for &k in todo {
        let target = job.dests[k].join(&item.rel);
        let part = part_path(&target);
        let opened = target
            .parent()
            .map(fs::create_dir_all)
            .unwrap_or(Ok(()))
            .and_then(|_| OpenOptions::new().write(true).create(true).truncate(true).open(&part));
        targets.push((k, target));
        files.push(opened);
    }

    p.phase = Phase::Copy;
    let mut ring: std::collections::VecDeque<Arc<Vec<u8>>> = pool.drain(..).map(Arc::new).collect();
    let (read, hash, written, cancelled) = std::thread::scope(|sc| {
        // One writer per destination, fed through a short queue.
        let mut txs = Vec::new();
        let mut writers = Vec::new();
        for f in files {
            match f {
                Ok(mut file) => {
                    let (tx, rx) = std::sync::mpsc::sync_channel::<(Arc<Vec<u8>>, usize)>(RING - 2);
                    txs.push(Some(tx));
                    writers.push(Ok(sc.spawn(move || -> io::Result<File> {
                        for (chunk, n) in rx {
                            file.write_all(&chunk[..n])?;
                        }
                        Ok(file)
                    })));
                }
                Err(e) => {
                    txs.push(None);
                    writers.push(Err(e));
                }
            }
        }
        let mut hasher = Xxh64::new(0);
        let mut read = 0u64;
        let mut cancelled = false;
        let mut failure = None;
        loop {
            if cancel.load(Ordering::Relaxed) {
                cancelled = true;
                break;
            }
            let mut a = reclaim(&mut ring);
            let n = match src.read(Arc::get_mut(&mut a).expect("reclaimed")) {
                Ok(n) => n,
                Err(e) => {
                    ring.push_back(a);
                    failure = Some(e);
                    break;
                }
            };
            if n == 0 {
                ring.push_back(a);
                break;
            }
            hasher.update(&a[..n]);
            for tx in &mut txs {
                // A writer that failed has hung up: keep feeding the others.
                if tx.as_ref().is_some_and(|t| t.send((a.clone(), n)).is_err()) {
                    *tx = None;
                }
            }
            ring.push_back(a);
            read += n as u64;
            p.work_done = base + read;
            on(p);
        }
        drop(txs);
        let written: Vec<io::Result<File>> = writers
            .into_iter()
            .map(|w| w.and_then(|h| h.join().unwrap_or_else(|_| Err(io::Error::other("writer stopped")))))
            .collect();
        (failure.map_or(Ok(read), Err), format!("{:016x}", hasher.digest()), written, cancelled)
    });
    // Every writer is done: the chunks go back to the pool.
    pool.extend(ring.into_iter().map(|a| Arc::try_unwrap(a).unwrap_or_else(|_| vec![0u8; CHUNK])));

    let clean = |targets: &[(usize, PathBuf)]| {
        for (_, t) in targets {
            let _ = fs::remove_file(part_path(t));
        }
    };
    if cancelled {
        drop(written);
        clean(&targets);
        return Ok(None);
    }
    let read = match read {
        Ok(r) => r,
        Err(e) => {
            drop(written);
            clean(&targets);
            return Err(e);
        }
    };
    if read != item.size {
        drop(written);
        clean(&targets);
        return Err(io::Error::other(format!("size changed while reading ({} → {read})", item.size)));
    }

    // Verify every destination at the same time.
    p.phase = Phase::Verify;
    let done: Vec<AtomicU64> = targets.iter().map(|_| AtomicU64::new(0)).collect();
    let mut bufs: Vec<Vec<u8>> = (0..targets.len()).map(|_| pool.pop().unwrap_or_else(|| vec![0u8; CHUNK])).collect();
    let results = std::thread::scope(|sc| {
        let handles: Vec<_> = targets
            .iter()
            .zip(written)
            .zip(bufs.iter_mut())
            .zip(&done)
            .map(|((((k, target), w), buf), counter)| {
                let (hash, dest) = (&hash, &job.dests[*k]);
                sc.spawn(move || -> Outcome {
                    let part = part_path(target);
                    let out = w.and_then(|file| {
                        finish(file, &part, target, dest, hash, mtime, buf, |n| counter.store(n, Ordering::Relaxed))
                    });
                    if out.is_err() {
                        let _ = fs::remove_file(&part);
                    }
                    out
                })
            })
            .collect();
        // Progress while the checks run. Short waits first: a small file
        // is checked in well under a millisecond.
        let mut wait = Duration::from_micros(50);
        while !handles.iter().all(|h| h.is_finished()) {
            std::thread::sleep(wait);
            wait = (wait * 2).min(Duration::from_millis(30));
            p.work_done = base + item.size + done.iter().map(|c| c.load(Ordering::Relaxed)).sum::<u64>();
            on(p);
        }
        handles.into_iter().map(|h| h.join().unwrap_or_else(|_| Err(io::Error::other("check stopped")))).collect::<Vec<_>>()
    });
    pool.append(&mut bufs);
    let results = targets.into_iter().map(|(k, _)| k).zip(results).collect();
    Ok(Some((hash, results)))
}

/// Syncs, verifies and renames one part file to its final name.
#[allow(clippy::too_many_arguments)]
fn finish(
    file: File,
    part: &Path,
    target: &Path,
    dest_root: &Path,
    hash: &str,
    mtime: Option<SystemTime>,
    buf: &mut [u8],
    mut on: impl FnMut(u64),
) -> Outcome {
    if let Some(t) = mtime {
        let _ = file.set_modified(t);
    }
    file.sync_all()?;
    drop(file);
    let got = hash_file(part, buf, &mut on)?;
    if got != hash {
        return Err(io::Error::other(format!("checksum mismatch ({got} ≠ {hash})")));
    }
    // Never overwrite. Identical file already there: keep it.
    let mut final_path = target.to_path_buf();
    let mut status = "copied";
    let mut n = 1;
    while final_path.exists() {
        if hash_file(&final_path, buf, &mut |_| {})? == hash {
            fs::remove_file(part)?;
            return Ok((rel_string(&final_path, dest_root), "already there"));
        }
        final_path = suffixed(target, n);
        status = "renamed";
        n += 1;
    }
    fs::rename(part, &final_path)?;
    Ok((rel_string(&final_path, dest_root), status))
}

fn rel_string(p: &Path, root: &Path) -> String {
    p.strip_prefix(root).unwrap_or(p).to_string_lossy().replace('\\', "/")
}

fn part_path(target: &Path) -> PathBuf {
    let mut s = target.as_os_str().to_owned();
    s.push(".");
    s.push(PART);
    PathBuf::from(s)
}

fn suffixed(target: &Path, n: usize) -> PathBuf {
    let stem = target.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let name = match target.extension() {
        Some(ext) => format!("{stem}_{n}.{}", ext.to_string_lossy()),
        None => format!("{stem}_{n}"),
    };
    target.with_file_name(name)
}

/// xxHash64 of a file, read past the OS cache where possible so the check
/// reads what is really on the disk.
pub fn hash_file(path: &Path, buf: &mut [u8], on: &mut impl FnMut(u64)) -> io::Result<String> {
    let mut f = File::open(path)?;
    no_cache(&f);
    let mut h = Xxh64::new(0);
    let mut total = 0u64;
    loop {
        let n = f.read(buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        total += n as u64;
        on(total);
    }
    Ok(format!("{:016x}", h.digest()))
}

#[cfg(target_os = "macos")]
fn no_cache(f: &File) {
    use std::os::fd::AsRawFd;
    unsafe {
        libc::fcntl(f.as_raw_fd(), libc::F_NOCACHE, 1);
    }
}

#[cfg(target_os = "linux")]
fn no_cache(f: &File) {
    use std::os::fd::AsRawFd;
    unsafe {
        libc::posix_fadvise(f.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED);
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn no_cache(_: &File) {}

#[cfg(test)]
mod tests;
