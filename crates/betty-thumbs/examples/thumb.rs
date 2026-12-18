//! Diagnostic: `cargo run -p betty-thumbs --example thumb -- <file>...`
use std::time::Instant;

fn main() {
    for f in std::env::args().skip(1) {
        let t = Instant::now();
        match betty_thumbs::thumbnail(std::path::Path::new(&f), 360) {
            Ok(th) => println!("{f}: {} {} bytes in {:?}", th.mime, th.bytes.len(), t.elapsed()),
            Err(e) => println!("{f}: FAILED {e} after {:?}", t.elapsed()),
        }
    }
}
