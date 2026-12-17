use super::*;
use std::sync::atomic::AtomicBool;

fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("betty-copy-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

fn card(root: &Path, files: &[(&str, usize)]) -> Vec<Item> {
    files
        .iter()
        .map(|(name, size)| {
            let src = root.join(name);
            fs::create_dir_all(src.parent().unwrap()).unwrap();
            let data: Vec<u8> = (0..*size).map(|i| (i * 31 % 251) as u8).collect();
            fs::write(&src, data).unwrap();
            Item { src, rel: PathBuf::from("Shoot").join("Video").join(Path::new(name).file_name().unwrap()), size: *size as u64 }
        })
        .collect()
}

fn job(items: Vec<Item>, dests: Vec<PathBuf>) -> Job {
    Job { items, dests, project: PathBuf::from("Shoot"), dirs: vec![PathBuf::from("Shoot/Export")] }
}

#[test]
fn copies_to_two_destinations_and_verifies() {
    let base = tmp("two");
    let items = card(&base.join("card"), &[("DCIM/A.MOV", CHUNK * 2 + 17), ("DCIM/B.MOV", 10)]);
    let j = job(items, vec![base.join("work"), base.join("backup")]);
    let mut last = None;
    let r = run(&j, &AtomicBool::new(false), |p| last = Some(p.clone())).unwrap();
    assert!(r.ok(), "{r:?}");
    assert_eq!(r.copied, 2);
    let last = last.unwrap();
    assert_eq!(last.work_done, last.work_total);
    for d in ["work", "backup"] {
        let a = fs::read(base.join(d).join("Shoot/Video/A.MOV")).unwrap();
        assert_eq!(a, fs::read(base.join("card/DCIM/A.MOV")).unwrap());
        assert!(base.join(d).join("Shoot/betty_report.csv").exists());
        assert!(!base.join(d).join("Shoot/Video/A.MOV.betty-part").exists());
        assert!(base.join(d).join("Shoot/Export").is_dir());
    }
}

#[test]
fn resumes_without_copying_again() {
    let base = tmp("resume");
    let items = card(&base.join("card"), &[("A.MOV", 100), ("B.MOV", 200)]);
    let j = job(items, vec![base.join("work")]);
    run(&j, &AtomicBool::new(false), |_| {}).unwrap();
    let r = run(&j, &AtomicBool::new(false), |_| {}).unwrap();
    assert_eq!((r.copied, r.skipped), (0, 2));
}

#[test]
fn never_overwrites_a_different_file() {
    let base = tmp("collide");
    let items = card(&base.join("card"), &[("A.MOV", 100)]);
    let target = base.join("work/Shoot/Video/A.MOV");
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(&target, b"someone else's file").unwrap();
    let r = run(&job(items, vec![base.join("work")]), &AtomicBool::new(false), |_| {}).unwrap();
    assert!(r.ok());
    assert_eq!(r.renamed, 1);
    assert_eq!(fs::read(&target).unwrap(), b"someone else's file");
    assert_eq!(fs::metadata(base.join("work/Shoot/Video/A_1.MOV")).unwrap().len(), 100);
}

#[test]
fn identical_file_already_there_is_kept() {
    let base = tmp("same");
    let items = card(&base.join("card"), &[("A.MOV", 100)]);
    let target = base.join("work/Shoot/Video/A.MOV");
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::copy(&items[0].src, &target).unwrap();
    let r = run(&job(items, vec![base.join("work")]), &AtomicBool::new(false), |_| {}).unwrap();
    assert!(r.ok());
    assert_eq!(r.renamed, 0);
    assert!(!base.join("work/Shoot/Video/A_1.MOV").exists());
}

#[test]
fn cancel_leaves_no_partial_file() {
    let base = tmp("cancel");
    let items = card(&base.join("card"), &[("A.MOV", CHUNK * 3)]);
    let cancel = AtomicBool::new(false);
    let r = run(&job(items, vec![base.join("work")]), &cancel, |p| {
        if p.work_done > 0 {
            cancel.store(true, Ordering::Relaxed);
        }
    })
    .unwrap();
    assert!(r.cancelled);
    assert!(!base.join("work/Shoot/Video/A.MOV").exists());
    assert!(!base.join("work/Shoot/Video/A.MOV.betty-part").exists());
}

#[test]
fn source_is_never_touched() {
    let base = tmp("source");
    let items = card(&base.join("card"), &[("A.MOV", 1000)]);
    let before = fs::metadata(&items[0].src).unwrap().modified().unwrap();
    run(&job(items.clone(), vec![base.join("work")]), &AtomicBool::new(false), |_| {}).unwrap();
    assert_eq!(fs::metadata(&items[0].src).unwrap().modified().unwrap(), before);
    assert_eq!(fs::read_dir(base.join("card")).unwrap().count(), 1);
}

#[test]
fn a_second_copy_never_mixes_with_the_first() {
    let base = tmp("unique");
    let items = card(&base.join("card"), &[("A.MOV", 100)]);
    let dests = vec![base.join("work")];
    assert_eq!(free_project(&dests, "Shoot"), "Shoot");
    run(&job(items, dests.clone()), &AtomicBool::new(false), |_| {}).unwrap();
    assert_eq!(free_project(&dests, "Shoot"), "Shoot_2");
}

#[test]
fn removing_a_copy_keeps_what_betty_did_not_write() {
    let base = tmp("remove");
    let items = card(&base.join("card"), &[("A.MOV", 100), ("B.MOV", 50)]);
    let work = base.join("work");
    run(&job(items, vec![work.clone()]), &AtomicBool::new(false), |_| {}).unwrap();
    let mine = work.join("Shoot/Video/notes.txt");
    fs::write(&mine, "keep me").unwrap();
    assert_eq!(remove(&work, Path::new("Shoot")).unwrap(), 2);
    assert!(mine.exists());
    assert!(!work.join("Shoot/Video/A.MOV").exists());
    assert!(!work.join("Shoot/.betty").exists());
    assert!(!work.join("Shoot/Export").exists());
    // Without the note, nothing is left at all.
    fs::remove_file(&mine).unwrap();
    let items = card(&base.join("card"), &[("A.MOV", 100)]);
    run(&job(items, vec![work.clone()]), &AtomicBool::new(false), |_| {}).unwrap();
    remove(&work, Path::new("Shoot")).unwrap();
    assert!(!work.join("Shoot").exists());
    // A folder Betty did not make is never touched.
    fs::create_dir_all(work.join("Other")).unwrap();
    assert_eq!(remove(&work, Path::new("Other")).unwrap(), 0);
    assert!(work.join("Other").exists());
}
