//! Orbit Radio quality + speed on a real folder:
//! `cargo run --release -p orbis-analysis --example eval_orbit -- <music folder> [max tracks]`
//! precision@10 = share of a track's 10 nearest neighbours with the same artist / album / genre (tags as ground truth).
//! "v1" = the old 64-D Log-Mel cosine, "v2" = the full standardized + weighted vector.
#![allow(clippy::print_stdout, clippy::unwrap_used, clippy::type_complexity)]
use orbis_analysis::{OrbitIndex, analyze_track_file};
use orbis_types::{CurationState, Track};
use std::path::Path;
use std::time::Instant;

fn main() {
    let mut args = std::env::args().skip(1);
    let root = args.next().expect("music folder");
    let max: usize = args.next().and_then(|s| s.parse().ok()).unwrap_or(400);
    let mut tracks = Vec::new();
    orbis_db::scanner::scan_music_folder(Path::new(&root), max, &|_| false, std::time::UNIX_EPOCH, &mut |batch: Vec<Track>| tracks.extend(batch));
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get());
    let t0 = Instant::now();
    let chunk = tracks.len().div_ceil(workers).max(1);
    let analysed: Vec<(Track, Vec<f32>, f64)> = std::thread::scope(|s| {
        let hs: Vec<_> = tracks
            .chunks(chunk)
            .map(|part| {
                s.spawn(move || {
                    part.iter()
                        .filter_map(|t| {
                            let t1 = Instant::now();
                            let a = analyze_track_file(&t.id, &t.audio_path).ok()?;
                            Some((t.clone(), a.mel_64, t1.elapsed().as_secs_f64()))
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    let per_track: Vec<f64> = analysed.iter().map(|a| a.2 * 1e3).collect();
    println!(
        "analysed {} tracks in {:.1}s wall ({} threads); per track mean {:.0} ms, max {:.0} ms",
        analysed.len(),
        t0.elapsed().as_secs_f64(),
        workers,
        per_track.iter().sum::<f64>() / per_track.len().max(1) as f64,
        per_track.iter().cloned().fold(0.0, f64::max)
    );

    let rows = |dims: usize| analysed.iter().map(|(t, v, _)| (t.id.clone(), CurationState::Standard, true, v[..dims].to_vec())).collect();
    let label = |t: &Track, k: usize| match k {
        0 => t.artist.trim().to_lowercase(),
        1 => format!("{}|{}", t.artist.trim().to_lowercase(), t.album.trim().to_lowercase()),
        _ => t.primary_genre().trim().to_lowercase(),
    };
    let unknown = |s: &str| s.is_empty() || s.contains("unknown");
    // v1 exactly as shipped before: plain cosine of the stored (already L2-normalized) 64-D Mel vectors.
    let v1 = |seed: &str| -> Vec<String> {
        let Some((_, sv, _)) = analysed.iter().find(|(t, _, _)| t.id == seed) else { return Vec::new() };
        let mut r: Vec<(f32, &str)> = analysed
            .iter()
            .filter(|(t, _, _)| t.id != seed)
            .map(|(t, v, _)| (v[..64].iter().zip(&sv[..64]).map(|(a, b)| a * b).sum(), t.id.as_str()))
            .collect();
        r.sort_by(|a, b| b.0.total_cmp(&a.0));
        r.into_iter().take(10).map(|x| x.1.to_string()).collect()
    };
    let v2_idx = OrbitIndex::build(rows(orbis_analysis::EMBEDDING_DIM));
    let v2 = |seed: &str| -> Vec<String> { v2_idx.nearest(seed, 10).into_iter().map(|x| x.0).collect() };
    let rankers: [(&str, &dyn Fn(&str) -> Vec<String>); 2] = [("v1 mel-64", &v1), ("v2 full  ", &v2)];
    for (name, rank) in rankers {
        let mut out = String::new();
        for (k, what) in ["artist", "album", "genre"].iter().enumerate() {
            let (mut hits, mut total, mut seeds) = (0, 0, 0);
            for (t, _, _) in &analysed {
                let l = label(t, k);
                // Only score seeds whose label is known and shared by at least one other track.
                if unknown(&l) || analysed.iter().filter(|(o, _, _)| label(o, k) == l).count() < 2 {
                    continue;
                }
                seeds += 1;
                for id in rank(&t.id) {
                    total += 1;
                    hits += usize::from(analysed.iter().find(|(o, _, _)| o.id == id).is_some_and(|(o, _, _)| label(o, k) == l));
                }
            }
            out += &format!("  {what} P@10 {:>5.1}% ({seeds} seeds)", 100.0 * hits as f64 / total.max(1) as f64);
        }
        println!("{name}{out}");
    }
}
