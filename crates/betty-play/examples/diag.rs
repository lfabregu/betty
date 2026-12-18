//! Diagnostic: `cargo run -p betty-play --example diag -- <file>...`
//! Reads each file's streams, then makes 3 s of preview and a hover strip.
//! Only reads the files.
use std::time::Instant;

fn main() {
    println!("ffmpeg: {:?}", betty_play::ffmpeg());
    for f in std::env::args().skip(1) {
        let p = std::path::Path::new(&f);
        println!("== {f}");
        let info = match betty_play::probe(p) {
            Ok(i) => i,
            Err(e) => {
                println!("probe failed: {e}");
                continue;
            }
        };
        println!("{info:?}\ndirect: {}", betty_play::direct(&info));
        let t = Instant::now();
        match betty_play::Preview::open(p, &info, 1.0) {
            Ok(mut pv) => {
                let (mut n, mut first) = (0usize, None);
                while t.elapsed().as_secs() < 8 {
                    match pv.read(1 << 20) {
                        Ok(b) if b.is_empty() => break,
                        Ok(b) => {
                            first.get_or_insert(t.elapsed());
                            n += b.len();
                        }
                        Err(e) => {
                            println!("read error: {e}");
                            break;
                        }
                    }
                }
                println!("preview: {} bytes in {:?}, first bytes after {:?}, mime {}", n, t.elapsed(), first, pv.mime);
            }
            Err(e) => println!("preview failed: {e}"),
        }
        let t = Instant::now();
        match betty_play::strip(p, &info, 240) {
            Ok(j) => {
                println!("strip: {} bytes in {:?}", j.len(), t.elapsed());
                // BETTY_STRIP=<file.jpg> keeps the strip to look at it.
                if let Some(out) = std::env::var_os("BETTY_STRIP") {
                    let _ = std::fs::write(out, &j);
                }
            }
            Err(e) => println!("strip failed: {e}"),
        }
    }
}
