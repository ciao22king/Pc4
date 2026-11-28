//! Loading-screen preload: read the game's assets into memory before the guest
//! starts, so the first frame that needs a texture or a map does not have to
//! wait for the disk.
//!
//! The split is deliberate:
//!
//! - [`plan`] decides *what* to read, as a pure function over asset metadata and
//!   a budget. It is where the interesting rules live, and it is tested without
//!   touching the disk.
//! - [`AssetCache`] is the memory the assets land in. The VFS consults it on
//!   `open`, so a cache hit skips the file system entirely.
//! - [`run`] does the reads, in parallel, reporting progress through [`Progress`]
//!   which the loading overlay polls.
//!
//! What this does not do is upload textures to the GPU ahead of time: the cache
//! removes the disk wait and the allocation hitch on first use, not the driver
//! transfer. Saying otherwise would be a lie the benchmarks would tell on us.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// What one worker read: index, bytes, and a complaint when the read failed.
type Reads = Vec<(usize, u64, Option<(PathBuf, String)>)>;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::RwLock;
use tracing::{debug, warn};

/// How deep the manifest walk goes. Games nest assets a handful of levels deep;
/// a bound keeps a symlink loop from becoming an infinite load.
const MAX_DEPTH: usize = 12;

/// What an asset is for. The order of the variants is the load priority.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AssetKind {
    /// The executable itself: without it nothing starts.
    Executable = 0,
    /// Level and world maps.
    Map,
    /// Textures and sprite sheets.
    Texture,
    /// Geometry.
    Mesh,
    /// Shader programs.
    Shader,
    /// Audio banks and streams.
    Audio,
    /// Video streams.
    Video,
    /// Localisation and configuration tables.
    Data,
    /// Everything else.
    Unknown,
}

impl AssetKind {
    /// Every kind, in priority order.
    pub const ALL: [AssetKind; 9] = [
        AssetKind::Executable,
        AssetKind::Map,
        AssetKind::Texture,
        AssetKind::Mesh,
        AssetKind::Shader,
        AssetKind::Audio,
        AssetKind::Video,
        AssetKind::Data,
        AssetKind::Unknown,
    ];

    /// Guesses the kind from the file name.
    pub fn classify(name: &str) -> Self {
        let lower = name.to_ascii_lowercase();
        let extension = lower.rsplit('.').next().unwrap_or("");

        match extension {
            "elf" | "self" | "sprx" | "prx" => AssetKind::Executable,
            "gnf" | "gnf2" | "dds" | "png" | "jpg" | "jpeg" | "bmp" | "tga" | "tex" => {
                AssetKind::Texture
            }
            "map" | "umap" | "level" | "wad" | "bsp" | "pak" | "pkgchunk" => AssetKind::Map,
            "gpr" | "mdl" | "mesh" | "obj" => AssetKind::Mesh,
            "sb" | "spv" | "vert" | "frag" | "glsl" | "hlsl" | "cso" => AssetKind::Shader,
            "at9" | "at3" | "wav" | "mp3" | "ogg" | "fsb" | "bnk" | "acb" | "awb" => {
                AssetKind::Audio
            }
            "mp4" | "usm" | "bk2" | "webm" | "m2v" => AssetKind::Video,
            "sfo" | "json" | "xml" | "csv" | "dat" | "bin" | "sdat" | "config" | "lua" => {
                AssetKind::Data
            }
            _ => AssetKind::Unknown,
        }
    }

    /// Short name for logs and the UI.
    pub fn label(self) -> &'static str {
        match self {
            AssetKind::Executable => "executable",
            AssetKind::Map => "maps",
            AssetKind::Texture => "textures",
            AssetKind::Mesh => "meshes",
            AssetKind::Shader => "shaders",
            AssetKind::Audio => "audio",
            AssetKind::Video => "video",
            AssetKind::Data => "data",
            AssetKind::Unknown => "other",
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// Loading-screen preload policy, as set in the settings window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub enabled: bool,
    /// Megabytes to cache. Zero means "derive the budget from installed RAM".
    pub budget_mb: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: true,
            budget_mb: 0,
        }
    }
}

impl Settings {
    /// Budget this policy asks for, given the installed RAM in bytes.
    pub fn budget(self, ram_bytes: u64) -> Budget {
        match self.budget_mb {
            0 => Budget::from_ram(ram_bytes),
            megabytes => Budget::from_megabytes(megabytes),
        }
    }

    /// Whether a preload pass should run at all.
    pub fn is_enabled(self) -> bool {
        self.enabled && !self.budget(8 * 1024 * 1024 * 1024).is_off()
    }
}

/// Limits for one preload pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budget {
    /// Total bytes that may be cached.
    pub max_bytes: u64,
    /// Files larger than this are left on disk.
    pub max_file_bytes: u64,
    /// Number of files that may be cached.
    pub max_files: usize,
}

impl Budget {
    /// A budget derived from installed RAM: a share of it, never more than half,
    /// and never less than a floor that still fits a few textures.
    pub fn from_ram(bytes: u64) -> Self {
        let share = bytes / 8;
        let max_bytes = share.clamp(256 * 1024 * 1024, 4 * 1024 * 1024 * 1024);
        Self {
            max_bytes,
            // One asset above a quarter of the budget is exactly what would
            // evict everything else, so it waits for its own first use.
            max_file_bytes: (max_bytes / 4).max(16 * 1024 * 1024),
            max_files: 4096,
        }
    }

    /// Fixed-size budget, in megabytes, for the settings window.
    pub fn from_megabytes(megabytes: u32) -> Self {
        let max_bytes = (megabytes as u64).max(64) * 1024 * 1024;
        Self {
            max_bytes,
            max_file_bytes: (max_bytes / 4).max(16 * 1024 * 1024),
            max_files: 4096,
        }
    }

    /// Nothing is cached.
    pub fn off() -> Self {
        Self {
            max_bytes: 0,
            max_file_bytes: 0,
            max_files: 0,
        }
    }

    fn is_off(self) -> bool {
        self.max_bytes == 0 || self.max_files == 0
    }
}

impl Default for Budget {
    fn default() -> Self {
        Self::from_ram(8 * 1024 * 1024 * 1024)
    }
}

/// One file the manifest found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    /// Path relative to the game directory.
    pub path: PathBuf,
    pub size: u64,
    pub kind: AssetKind,
}

/// Why an asset is not in the plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    /// Bigger than the per-file limit.
    TooLarge,
    /// The budget ran out before this asset's turn.
    Budget,
    /// The budget is off.
    Disabled,
}

impl SkipReason {
    pub fn label(self) -> &'static str {
        match self {
            SkipReason::TooLarge => "larger than the per-file limit",
            SkipReason::Budget => "no budget left",
            SkipReason::Disabled => "preloading is off",
        }
    }
}

/// What will be read, in order, and what will not.
#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub jobs: Vec<Asset>,
    pub skipped: Vec<(Asset, SkipReason)>,
    pub total_bytes: u64,
    pub budget: Budget,
}

impl Plan {
    pub fn is_empty(&self) -> bool {
        self.jobs.is_empty()
    }

    /// Files planned per kind, in priority order.
    pub fn counts(&self) -> [usize; 9] {
        let mut counts = [0usize; 9];
        for job in &self.jobs {
            counts[job.kind.index()] += 1;
        }
        counts
    }

    /// One line per kind that has files, for the log and the loading screen.
    pub fn summary(&self) -> String {
        let counts = self.counts();
        AssetKind::ALL
            .iter()
            .zip(counts)
            .filter(|(_, count)| *count > 0)
            .map(|(kind, count)| format!("{count} {}", kind.label()))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Builds the plan. Pure: metadata in, order and skips out.
///
/// Priority is by kind, then by discovery order, so two runs over the same
/// directory produce the same plan. A file that does not fit in the remaining
/// budget is skipped and the next, smaller one still gets a chance.
pub fn plan(mut assets: Vec<Asset>, budget: Budget) -> Plan {
    if budget.is_off() {
        let skipped = assets
            .into_iter()
            .map(|asset| (asset, SkipReason::Disabled))
            .collect();
        return Plan {
            jobs: Vec::new(),
            skipped,
            total_bytes: 0,
            budget,
        };
    }

    assets.sort_by_key(|asset| (asset.kind, asset.size));

    let mut jobs = Vec::new();
    let mut skipped = Vec::new();
    let mut total_bytes = 0u64;

    for asset in assets {
        if asset.size > budget.max_file_bytes {
            skipped.push((asset, SkipReason::TooLarge));
            continue;
        }
        if jobs.len() >= budget.max_files || total_bytes + asset.size > budget.max_bytes {
            skipped.push((asset, SkipReason::Budget));
            continue;
        }
        total_bytes += asset.size;
        jobs.push(asset);
    }

    Plan {
        jobs,
        skipped,
        total_bytes,
        budget,
    }
}

/// Progress shared with the UI while the preload runs.
#[derive(Debug, Default)]
pub struct Progress {
    files_total: AtomicUsize,
    files_done: AtomicUsize,
    bytes_total: AtomicU64,
    bytes_done: AtomicU64,
    skipped: AtomicUsize,
    cancel: AtomicBool,
    active: AtomicBool,
    elapsed_ms: AtomicU64,
}

/// Snapshot of the progress, taken once per frame by the overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgressSnapshot {
    pub files_total: usize,
    pub files_done: usize,
    pub bytes_total: u64,
    pub bytes_done: u64,
    pub skipped: usize,
}

impl ProgressSnapshot {
    /// Fraction of the planned bytes that are cached, 0.0 to 1.0.
    pub fn fraction(&self) -> f32 {
        if self.bytes_total == 0 {
            return 1.0;
        }
        (self.bytes_done as f32 / self.bytes_total as f32).clamp(0.0, 1.0)
    }

    pub fn is_empty(&self) -> bool {
        self.files_total == 0
    }
}

impl Progress {
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts a pass with the plan's totals.
    ///
    /// A cancellation request survives `begin`: a caller that reuses one
    /// `Progress` across passes calls [`Progress::reset_cancel`] first.
    pub fn begin(&self, plan: &Plan) {
        self.files_total.store(plan.jobs.len(), Ordering::Relaxed);
        self.files_done.store(0, Ordering::Relaxed);
        self.bytes_total.store(plan.total_bytes, Ordering::Relaxed);
        self.bytes_done.store(0, Ordering::Relaxed);
        self.skipped.store(plan.skipped.len(), Ordering::Relaxed);
        self.elapsed_ms.store(0, Ordering::Relaxed);
        self.active.store(true, Ordering::Release);
    }

    /// Marks the pass finished, cancelled or failed.
    pub fn finish(&self, elapsed: Duration) {
        self.elapsed_ms
            .store(elapsed.as_millis() as u64, Ordering::Relaxed);
        self.active.store(false, Ordering::Release);
    }

    pub fn snapshot(&self) -> ProgressSnapshot {
        ProgressSnapshot {
            files_total: self.files_total.load(Ordering::Relaxed),
            files_done: self.files_done.load(Ordering::Relaxed),
            bytes_total: self.bytes_total.load(Ordering::Relaxed),
            bytes_done: self.bytes_done.load(Ordering::Relaxed),
            skipped: self.skipped.load(Ordering::Relaxed),
        }
    }

    pub fn is_active(&self) -> bool {
        self.active.load(Ordering::Acquire)
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// Asks the running pass to stop after the file in flight.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Clears a previous cancellation so the next pass can run.
    pub fn reset_cancel(&self) {
        self.cancel.store(false, Ordering::Relaxed);
    }

    pub fn elapsed_ms(&self) -> u64 {
        self.elapsed_ms.load(Ordering::Relaxed)
    }
}

/// Assets held in memory, keyed by their absolute path.
///
/// Absolute keys are what the VFS has after it translates `/app0/...`, so a
/// lookup there is a plain hash without a second translation.
#[derive(Debug, Default)]
pub struct AssetCache {
    inner: RwLock<Inner>,
}

#[derive(Debug, Default)]
struct Inner {
    files: HashMap<PathBuf, Arc<[u8]>>,
    bytes: u64,
    budget: Budget,
    hits: u64,
    misses: u64,
}

impl AssetCache {
    pub fn new(budget: Budget) -> Self {
        Self {
            inner: RwLock::new(Inner {
                budget,
                ..Inner::default()
            }),
        }
    }

    pub fn budget(&self) -> Budget {
        self.inner.read().budget
    }

    /// Cached bytes for `path`, if it was preloaded.
    pub fn get(&self, path: &Path) -> Option<Arc<[u8]>> {
        let mut inner = self.inner.write();
        match inner.files.get(path).cloned() {
            Some(data) => {
                inner.hits += 1;
                Some(data)
            }
            None => {
                inner.misses += 1;
                None
            }
        }
    }

    /// Stores `data` unless it would break the budget. Returns whether it fit.
    pub fn insert(&self, path: PathBuf, data: Vec<u8>) -> bool {
        let mut inner = self.inner.write();
        if inner.files.contains_key(&path) {
            return true;
        }
        let size = data.len() as u64;
        if size > inner.budget.max_file_bytes
            || inner.bytes + size > inner.budget.max_bytes
            || inner.files.len() >= inner.budget.max_files
        {
            return false;
        }
        inner.bytes += size;
        inner.files.insert(path, Arc::from(data.into_boxed_slice()));
        true
    }

    pub fn contains(&self, path: &Path) -> bool {
        self.inner.read().files.contains_key(path)
    }

    pub fn len(&self) -> usize {
        self.inner.read().files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn bytes(&self) -> u64 {
        self.inner.read().bytes
    }

    /// Hits and misses since the cache was created.
    pub fn counters(&self) -> (u64, u64) {
        let inner = self.inner.read();
        (inner.hits, inner.misses)
    }

    /// Drops everything. Used when a game is closed.
    pub fn clear(&self) {
        let mut inner = self.inner.write();
        inner.files.clear();
        inner.bytes = 0;
    }
}

/// What a preload pass did.
#[derive(Debug, Clone)]
pub struct Report {
    pub files: usize,
    pub bytes: u64,
    pub skipped: usize,
    pub duration: Duration,
    pub cancelled: bool,
    /// Files that could not be read, with the reason.
    pub failures: Vec<(PathBuf, String)>,
}

impl Report {
    /// Bytes per second, for the log line.
    pub fn throughput_mib(&self) -> f64 {
        let (self_bytes, duration) = (self.bytes, self.duration);
        let seconds = duration.as_secs_f64();
        if seconds <= 0.0 {
            return 0.0;
        }
        (self_bytes as f64 / (1024.0 * 1024.0)) / seconds
    }
}

/// Walks `root` and returns every file as an [`Asset`], relative to `root`.
///
/// Unreadable directories are logged and skipped: a missing asset folder should
/// not stop a game from starting. Symlinks are not followed.
pub fn manifest(root: &Path) -> Vec<Asset> {
    let mut assets = Vec::new();
    walk(root, root, 0, &mut assets);
    assets
}

fn walk(root: &Path, dir: &Path, depth: usize, out: &mut Vec<Asset>) {
    if depth > MAX_DEPTH {
        warn!("preload: {} is nested too deep, not walking further", dir.display());
        return;
    }
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => {
            debug!("preload: skipping {}: {error}", dir.display());
            return;
        }
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let metadata = match entry.metadata() {
            Ok(metadata) => metadata,
            Err(error) => {
                debug!("preload: skipping {}: {error}", path.display());
                continue;
            }
        };

        if metadata.is_dir() {
            walk(root, &path, depth + 1, out);
        } else if metadata.is_file() {
            let relative = match path.strip_prefix(root) {
                Ok(relative) => relative.to_path_buf(),
                Err(_) => continue,
            };
            let name = path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
            out.push(Asset {
                size: metadata.len(),
                kind: AssetKind::classify(&name),
                path: relative,
            });
        }
    }
}

/// Reads every job in the plan into `cache`, in parallel, reporting progress.
///
/// `root` is the directory the manifest was built from. Reads stop early when
/// the progress object is cancelled.
pub fn run(root: &Path, plan: &Plan, cache: &AssetCache, progress: &Progress) -> Report {
    let started = Instant::now();
    progress.begin(plan);

    let mut failures = Vec::new();
    let mut files = 0usize;
    let mut bytes = 0u64;

    // A handful of threads is enough: the work is one read and one copy per
    // file, and NVMe queues fill up quickly.
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, 8);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build();

    let reads = |job: &Asset| -> (usize, u64, Option<(PathBuf, String)>) {
        if progress.is_cancelled() {
            return (0, 0, None);
        }
        let path = root.join(&job.path);
        match fs::read(&path) {
            Ok(data) => {
                let size = data.len() as u64;
                let stored = cache.insert(path.clone(), data);
                progress.files_done.fetch_add(1, Ordering::Relaxed);
                progress.bytes_done.fetch_add(size, Ordering::Relaxed);
                if stored {
                    (1, size, None)
                } else {
                    (0, 0, Some((job.path.clone(), "did not fit the budget".to_string())))
                }
            }
            Err(error) => {
                progress.files_done.fetch_add(1, Ordering::Relaxed);
                (0, 0, Some((job.path.clone(), error.to_string())))
            }
        }
    };

    let mut collect = |results: Reads| {
        for (count, size, failure) in results {
            files += count;
            bytes += size;
            if let Some(failure) = failure {
                failures.push(failure);
            }
        }
    };

    match pool {
        Ok(pool) => collect(
            pool.install(|| {
                use rayon::prelude::*;
                plan.jobs.par_iter().map(reads).collect()
            }),
        ),
        Err(_) => collect(plan.jobs.iter().map(reads).collect()),
    }

    let duration = started.elapsed();
    progress.finish(duration);

    Report {
        files,
        bytes,
        skipped: plan.skipped.len(),
        duration,
        cancelled: progress.is_cancelled(),
        failures,
    }
}

/// Preloads `root` in one call: manifest, plan, run.
pub fn preload(root: &Path, budget: Budget, cache: &AssetCache, progress: &Progress) -> Report {
    let assets = manifest(root);
    let plan = plan(assets, budget);
    debug!(
        "preload: {} files, {} MiB planned of {} available",
        plan.jobs.len(),
        plan.total_bytes / (1024 * 1024),
        plan.budget.max_bytes / (1024 * 1024)
    );
    run(root, &plan, cache, progress)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn asset(path: &str, size: u64) -> Asset {
        Asset {
            path: PathBuf::from(path),
            size,
            kind: AssetKind::classify(path),
        }
    }

    fn scratch_dir() -> PathBuf {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "pc4-preload-test-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_file(dir: &Path, relative: &str, size: usize) -> PathBuf {
        let path = dir.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        let data = vec![0x5Au8; size];
        fs::write(&path, data).unwrap();
        path
    }

    #[test]
    fn kinds_are_classified_by_extension() {
        assert_eq!(AssetKind::classify("eboot.bin"), AssetKind::Data);
        assert_eq!(AssetKind::classify("eboot.ELF"), AssetKind::Executable);
        assert_eq!(AssetKind::classify("textures/player.GNF"), AssetKind::Texture);
        assert_eq!(AssetKind::classify("levels/world01.map"), AssetKind::Map);
        assert_eq!(AssetKind::classify("shaders/main.sb"), AssetKind::Shader);
        assert_eq!(AssetKind::classify("sound/music.at9"), AssetKind::Audio);
        assert_eq!(AssetKind::classify("movies/intro.usm"), AssetKind::Video);
        assert_eq!(AssetKind::classify("models/hero.gpr"), AssetKind::Mesh);
        assert_eq!(AssetKind::classify("save/settings.json"), AssetKind::Data);
        assert_eq!(AssetKind::classify("mystery"), AssetKind::Unknown);
        assert_eq!(AssetKind::classify("no_extension_file"), AssetKind::Unknown);
    }

    #[test]
    fn executables_and_textures_come_before_audio() {
        let assets = vec![
            asset("sound/theme.at9", 100),
            asset("textures/hero.gnf", 100),
            asset("data/tables.json", 100),
            asset("eboot.self", 100),
        ];
        let plan = plan(assets, Budget::from_megabytes(64));

        let kinds: Vec<AssetKind> = plan.jobs.iter().map(|a| a.kind).collect();
        assert_eq!(
            kinds,
            vec![
                AssetKind::Executable,
                AssetKind::Texture,
                AssetKind::Audio,
                AssetKind::Data
            ]
        );
        assert_eq!(plan.total_bytes, 400);
        assert!(plan.skipped.is_empty());
    }

    #[test]
    fn the_plan_is_deterministic() {
        let make = || {
            vec![
                asset("b.gnf", 30),
                asset("a.gnf", 10),
                asset("c.at9", 20),
                asset("a.self", 5),
            ]
        };
        let first = plan(make(), Budget::from_megabytes(64));
        let second = plan(make(), Budget::from_megabytes(64));
        assert_eq!(first.jobs, second.jobs);
    }

    #[test]
    fn a_file_above_the_per_file_limit_waits_for_its_own_use() {
        let budget = Budget {
            max_bytes: 1000,
            max_file_bytes: 100,
            max_files: 100,
        };
        let plan = plan(
            vec![asset("huge.pak", 500), asset("small.gnf", 50)],
            budget,
        );

        assert_eq!(plan.jobs.len(), 1);
        assert_eq!(plan.jobs[0].path, PathBuf::from("small.gnf"));
        assert_eq!(plan.skipped.len(), 1);
        assert_eq!(plan.skipped[0].1, SkipReason::TooLarge);
    }

    #[test]
    fn the_budget_is_never_exceeded_and_smaller_files_still_fit() {
        let budget = Budget {
            max_bytes: 100,
            max_file_bytes: 100,
            max_files: 100,
        };
        let plan = plan(
            vec![
                asset("big.gnf", 80),
                asset("fits.gnf", 20),
                asset("toobig.gnf", 99),
            ],
            budget,
        );

        assert_eq!(plan.total_bytes, 100);
        assert!(plan.total_bytes <= budget.max_bytes);
        let skipped: Vec<PathBuf> = plan.skipped.iter().map(|(a, _)| a.path.clone()).collect();
        assert!(skipped.contains(&PathBuf::from("toobig.gnf")));
    }

    #[test]
    fn the_file_count_is_bounded() {
        let budget = Budget {
            max_bytes: 1_000_000,
            max_file_bytes: 1_000_000,
            max_files: 2,
        };
        let plan = plan(
            vec![asset("a.gnf", 1), asset("b.gnf", 1), asset("c.gnf", 1)],
            budget,
        );
        assert_eq!(plan.jobs.len(), 2);
        assert_eq!(plan.skipped.len(), 1);
        assert_eq!(plan.skipped[0].1, SkipReason::Budget);
    }

    #[test]
    fn an_off_budget_plans_nothing_and_says_why() {
        let plan = plan(vec![asset("a.gnf", 10)], Budget::off());
        assert!(plan.jobs.is_empty());
        assert_eq!(plan.skipped[0].1, SkipReason::Disabled);
    }

    #[test]
    fn a_budget_from_ram_stays_within_bounds() {
        let tiny = Budget::from_ram(512 * 1024 * 1024);
        assert_eq!(tiny.max_bytes, 256 * 1024 * 1024);
        let huge = Budget::from_ram(64 * 1024 * 1024 * 1024);
        assert_eq!(huge.max_bytes, 4 * 1024 * 1024 * 1024);
        assert!(Budget::from_megabytes(1).max_bytes >= 64 * 1024 * 1024);
    }

    #[test]
    fn the_manifest_walks_nested_directories() {
        let dir = scratch_dir();
        write_file(&dir, "eboot.self", 10);
        write_file(&dir, "textures/hero.gnf", 20);
        write_file(&dir, "textures/levels/forest.gnf", 30);

        let assets = manifest(&dir);
        let mut names: Vec<String> = assets
            .iter()
            .map(|a| a.path.to_string_lossy().into_owned())
            .collect();
        names.sort();

        assert_eq!(names.len(), 3);
        assert!(names.contains(&"eboot.self".to_string()));
        assert!(names.contains(&"textures/levels/forest.gnf".to_string()));

        let forest = assets
            .iter()
            .find(|a| a.path.ends_with("forest.gnf"))
            .unwrap();
        assert_eq!(forest.kind, AssetKind::Texture);
        assert_eq!(forest.size, 30);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_manifest_survives_an_empty_directory() {
        let dir = scratch_dir();
        assert!(manifest(&dir).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_run_caches_every_planned_file() {
        let dir = scratch_dir();
        write_file(&dir, "eboot.self", 16);
        write_file(&dir, "textures/hero.gnf", 64);
        write_file(&dir, "sound/theme.at9", 32);

        let cache = AssetCache::new(Budget::from_megabytes(64));
        let progress = Progress::new();
        let report = preload(&dir, Budget::from_megabytes(64), &cache, &progress);

        assert_eq!(report.files, 3);
        assert_eq!(report.bytes, 112);
        assert!(!report.cancelled);
        assert!(report.failures.is_empty());
        assert_eq!(cache.len(), 3);
        assert_eq!(cache.bytes(), 112);

        let data = cache
            .get(&dir.join("textures/hero.gnf"))
            .unwrap();
        assert_eq!(data.len(), 64);
        assert_eq!(data[0], 0x5A);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_progress_reaches_completion() {
        let dir = scratch_dir();
        write_file(&dir, "a.gnf", 8);
        write_file(&dir, "b.gnf", 8);

        let cache = AssetCache::new(Budget::default());
        let progress = Progress::new();
        preload(&dir, Budget::default(), &cache, &progress);

        let snapshot = progress.snapshot();
        assert_eq!(snapshot.files_total, 2);
        assert_eq!(snapshot.files_done, 2);
        assert_eq!(snapshot.bytes_done, 16);
        assert_eq!(snapshot.fraction(), 1.0);
        assert!(!progress.is_active());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_cancelled_run_stops_early() {
        let dir = scratch_dir();
        for index in 0..64 {
            write_file(&dir, &format!("tex/{index}.gnf"), 16);
        }

        let cache = AssetCache::new(Budget::default());
        let progress = Progress::new();
        progress.cancel();
        let report = preload(&dir, Budget::default(), &cache, &progress);

        assert!(report.cancelled);
        assert_eq!(report.files, 0);
        assert!(cache.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_vanished_is_reported_not_fatal() {
        let dir = scratch_dir();
        write_file(&dir, "present.gnf", 16);
        let assets = manifest(&dir);
        let mut missing = assets.clone();
        missing.push(asset("gone.gnf", 16));

        let plan = plan(missing, Budget::default());
        let cache = AssetCache::new(Budget::default());
        let progress = Progress::new();
        let report = run(&dir, &plan, &cache, &progress);

        assert_eq!(report.files, 1);
        assert_eq!(report.failures.len(), 1);
        assert!(report.failures[0].0.ends_with("gone.gnf"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_cache_refuses_what_does_not_fit() {
        let cache = AssetCache::new(Budget {
            max_bytes: 100,
            max_file_bytes: 80,
            max_files: 2,
        });
        assert!(cache.insert(PathBuf::from("a"), vec![0; 60]));
        assert!(!cache.insert(PathBuf::from("b"), vec![0; 60]), "over the byte budget");
        assert!(!cache.insert(PathBuf::from("c"), vec![0; 90]), "over the per-file limit");
        assert!(cache.insert(PathBuf::from("d"), vec![0; 40]));
        assert!(!cache.insert(PathBuf::from("e"), vec![0; 1]), "over the file count");
        assert_eq!(cache.bytes(), 100);
        assert_eq!(cache.len(), 2);
    }

    #[test]
    fn the_cache_counts_hits_and_misses() {
        let cache = AssetCache::new(Budget::default());
        cache.insert(PathBuf::from("hit"), vec![1, 2, 3]);
        assert!(cache.get(Path::new("hit")).is_some());
        assert!(cache.get(Path::new("hit")).is_some());
        assert!(cache.get(Path::new("miss")).is_none());
        assert_eq!(cache.counters(), (2, 1));
        cache.clear();
        assert!(cache.is_empty());
        assert_eq!(cache.bytes(), 0);
    }

    #[test]
    fn the_default_settings_preload_with_an_automatic_budget() {
        let settings = Settings::default();
        assert!(settings.is_enabled());
        assert_eq!(settings.budget_mb, 0);
        assert_eq!(settings.budget(8 * 1024 * 1024 * 1024).max_bytes, 1024 * 1024 * 1024);
        assert_eq!(Settings { enabled: false, ..settings }.budget(8 << 30).max_bytes, 1 << 30);
        assert!(!Settings { enabled: false, budget_mb: 0 }.is_enabled());
        assert_eq!(Settings { enabled: true, budget_mb: 512 }.budget(0).max_bytes, 512 * 1024 * 1024);
    }

    #[test]
    fn the_summary_names_the_kinds_in_priority_order() {
        let plan = plan(
            vec![
                asset("eboot.self", 1),
                asset("a.gnf", 1),
                asset("b.gnf", 1),
                asset("c.at9", 1),
            ],
            Budget::default(),
        );
        assert_eq!(plan.summary(), "1 executable, 2 textures, 1 audio");
    }
}
