//! Diagnostic: `cargo run -p betty-meta --example camera -- <file>...`
//! The recording device Betty reads in each file (never from folder names).
fn main() {
    for f in std::env::args().skip(1) {
        let c = betty_meta::camera(std::path::Path::new(&f), None);
        println!("{f}: {:?} → folder {:?}", c, c.as_ref().map(|c| c.folder()));
    }
}
