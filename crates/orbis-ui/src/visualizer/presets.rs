//! Preset groups on disk: one folder per pack group under Application Support. The folders are the only
//! state; Settings installs or removes whole groups and the visualizer rescans when `generation` moves.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// projectM's curated pack, pinned to a commit so a changed upstream can't swap what we unpack.
const URL: &str = "https://codeload.github.com/projectM-visualizer/presets-cream-of-the-crop/zip/0180df21f5e0bd39b9060cc5de420ed2f1f9e509";

pub struct Group {
    pub name: &'static str,
    pub desc_key: &'static str,
    pub count: u16,
    /// Unpacked size in tenths of a MB, measured on the pinned commit.
    pub tenth_mb: u16,
}

pub const GROUPS: [Group; 10] = [
    Group { name: "Hypnotic", desc_key: "viz.group.hypnotic", count: 280, tenth_mb: 33 },
    Group { name: "Supernova", desc_key: "viz.group.supernova", count: 380, tenth_mb: 34 },
    Group { name: "Particles", desc_key: "viz.group.particles", count: 389, tenth_mb: 52 },
    Group { name: "Sparkle", desc_key: "viz.group.sparkle", count: 797, tenth_mb: 87 },
    Group { name: "Geometric", desc_key: "viz.group.geometric", count: 1027, tenth_mb: 125 },
    Group { name: "Fractal", desc_key: "viz.group.fractal", count: 1354, tenth_mb: 125 },
    Group { name: "Waveform", desc_key: "viz.group.waveform", count: 1279, tenth_mb: 117 },
    Group { name: "Drawing", desc_key: "viz.group.drawing", count: 1143, tenth_mb: 145 },
    Group { name: "Reaction", desc_key: "viz.group.reaction", count: 1791, tenth_mb: 183 },
    Group { name: "Dancer", desc_key: "viz.group.dancer", count: 1351, tenth_mb: 206 },
];
/// Installed on first open: the four lightest groups (~1.8k presets, ~21 MB of 9.8k / 117 MB).
const DEFAULT: [&str; 4] = ["Hypnotic", "Supernova", "Particles", "Sparkle"];

#[derive(Default)]
struct Job {
    pending: BTreeSet<&'static str>,
    /// Groups the running download is unpacking right now.
    active: BTreeSet<&'static str>,
    running: bool,
    error: Option<String>,
}

static JOB: Mutex<Job> = Mutex::new(Job { pending: BTreeSet::new(), active: BTreeSet::new(), running: false, error: None });
static GENERATION: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum State {
    Installed,
    Installing,
    Absent,
}

fn job() -> std::sync::MutexGuard<'static, Job> {
    JOB.lock().unwrap_or_else(|e| e.into_inner())
}
pub fn root() -> PathBuf {
    orbis_control::db::OrbisStore::app_support_dir().join("visualizer-presets")
}
pub fn generation() -> u64 {
    GENERATION.load(Ordering::Relaxed)
}
pub fn busy() -> bool {
    job().running
}
pub fn last_error() -> Option<String> {
    job().error.clone()
}

pub fn state(name: &str) -> State {
    let j = job();
    if j.pending.contains(name) || j.active.contains(name) {
        State::Installing
    } else if root().join(name).is_dir() {
        State::Installed
    } else {
        State::Absent
    }
}

/// Queues a group; `true` when the caller must run [`run_pending`] on a background thread.
pub fn add(name: &'static str) -> bool {
    let mut j = job();
    j.error = None;
    j.pending.insert(name);
    !std::mem::replace(&mut j.running, true)
}

/// Removes a group from disk at background priority; the folder is renamed first so it vanishes at once.
pub fn remove(name: &'static str) {
    job().pending.remove(name);
    let dir = root().join(name);
    let trash = root().join(format!(".trash-{name}-{}", std::process::id()));
    if std::fs::rename(&dir, &trash).is_ok() {
        GENERATION.fetch_add(1, Ordering::Relaxed);
        std::thread::spawn(move || {
            let _ = std::fs::remove_dir_all(trash);
        });
    }
}

/// Installs the default groups the first time the visualizer opens; `true` if a job must run.
/// The root only appears once a download succeeded, so a failed first run seeds again next time.
pub fn seed_defaults() -> bool {
    if root().exists() {
        return false;
    }
    DEFAULT.iter().fold(false, |run, g| add(g) | run)
}

/// Downloads the pack once per batch and unpacks every queued group, until the queue is empty.
pub fn run_pending() {
    loop {
        let batch = {
            let mut j = job();
            if j.pending.is_empty() {
                j.running = false;
                j.active.clear();
                return;
            }
            j.active = std::mem::take(&mut j.pending);
            j.active.clone()
        };
        if let Err(e) = install(&batch) {
            eprintln!("orbis: visualizer presets: {e}");
            job().error = Some(e.to_string());
        }
        job().active.clear();
        GENERATION.fetch_add(1, Ordering::Relaxed);
    }
}

fn install(groups: &BTreeSet<&'static str>) -> std::io::Result<()> {
    let r = root();
    // Scratch folder beside the root (not in it), so a failed download leaves no root behind and a killed
    // one never looks installed; each group then moves in whole.
    let tmp = r.with_extension("part");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp)?;
    let res = (|| {
        let zip = tmp.join("pack.zip");
        download(&zip)?;
        // `taskpolicy -b`: background CPU/IO tier, so unpacking thousands of files never competes with the UI.
        let mut unzip = Command::new("/usr/sbin/taskpolicy");
        unzip.args(["-b", "/usr/bin/unzip", "-qq"]).arg(&zip);
        unzip.args(groups.iter().map(|g| format!("*/{g}/*"))).arg("-d").arg(&tmp);
        run(&mut unzip)?;
        // The zip's single top folder is `presets-cream-of-the-crop-<sha>`.
        let top = std::fs::read_dir(&tmp)?.flatten().map(|e| e.path()).find(|p| p.is_dir()).ok_or_else(|| std::io::Error::other("empty pack"))?;
        std::fs::create_dir_all(&r)?;
        for g in groups {
            let dest = r.join(g);
            if !dest.exists() {
                std::fs::rename(top.join(g), dest)?;
            }
        }
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    res
}

/// In-process HTTPS (rustls, like the rest of the app): the system `curl` failed TLS inside the app bundle.
fn download(zip: &Path) -> std::io::Result<()> {
    orbis_catalog::ensure_tls_provider();
    let rt = orbis_control::TokioRuntimeHost::start().map_err(std::io::Error::other)?;
    let bytes = rt
        .block_on(async {
            let client = reqwest::Client::builder()
                .connect_timeout(std::time::Duration::from_secs(15))
                .read_timeout(std::time::Duration::from_secs(60))
                .user_agent(orbis_catalog::USER_AGENT)
                .build()
                .map_err(|e| e.to_string())?;
            let resp = client.get(URL).send().await.map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Err(format!("HTTP {}", resp.status()));
            }
            // The pinned pack is ~33 MB; refuse anything far larger instead of filling the disk.
            orbis_catalog::read_body_bounded(resp, 96 << 20).await.map_err(|e| e.to_string())
        })
        .map_err(std::io::Error::other)?;
    std::fs::write(zip, bytes)
}

fn run(cmd: &mut Command) -> std::io::Result<()> {
    let st = cmd.status()?;
    if st.success() { Ok(()) } else { Err(std::io::Error::other(format!("{:?} exited with {st}", cmd.get_args().nth(1).unwrap_or_default()))) }
}

/// One group's presets as `Group/name.milk`, sorted by name.
pub fn group_presets(group: &str) -> Vec<String> {
    let mut out = Vec::new();
    walk(&root().join(group), &mut out);
    let r = root();
    let mut rel: Vec<String> = out.iter().filter_map(|p| p.strip_prefix(&r).ok()).map(|p| p.to_string_lossy().into_owned()).collect();
    rel.sort_by_key(|s| s.to_lowercase());
    rel
}

/// Every installed `.milk` file (hidden scratch and trash folders skipped).
pub fn list() -> Vec<PathBuf> {
    let mut out = Vec::new();
    walk(&root(), &mut out);
    out
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if e.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("milk")) {
            out.push(p);
        }
    }
}
