//! `cargo run --release -p orbis-analysis --example bench_analyze -- <file>...`: wall time per file (peak RSS via `/usr/bin/time -l`).
#![allow(clippy::print_stdout)]
fn main() {
    for p in std::env::args().skip(1) {
        let t = std::time::Instant::now();
        let a = orbis_analysis::analyze_track_file("bench", std::path::Path::new(&p)).expect("analyze");
        println!("{:>7.0} ms  lufs={:.1} dim={}  {p}", t.elapsed().as_secs_f64() * 1e3, a.integrated_lufs, a.mel_64.len());
    }
}
