//! Copy planning and execution.
//!
//! Planning walks every source once and expands it into explicit file and
//! directory jobs for each destination root, so the GUI can show an accurate
//! total before any byte is written. Execution copies the jobs in parallel
//! (rayon) and reports progress through atomics that the UI polls.

use crate::pathutil::{drive_root, long};
use anyhow::{Context, Result};
use rayon::prelude::*;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// What to do when the destination already exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictPolicy {
    Overwrite,
    Skip,
    Rename,
    Cancel,
}

/// One file to copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileJob {
    pub source: PathBuf,
    pub dest: PathBuf,
    pub size: u64,
    /// Destination root the job belongs to (used to group copying by drive).
    pub dest_root: PathBuf,
}

/// One directory to create (kept so empty folders are reproduced).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirJob {
    pub source: PathBuf,
    pub dest: PathBuf,
}

/// A `.zip` source that was expanded into a temporary folder before copying.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedZip {
    /// The archive the user selected.
    pub zip: PathBuf,
    /// Folder under `%TEMP%` that holds the archive contents.
    pub staged_root: PathBuf,
}

/// Everything a run needs to know before copying.
#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub destinations: Vec<PathBuf>,
    pub files: Vec<FileJob>,
    pub dirs: Vec<DirJob>,
    /// Destination paths that already exist (files or directories).
    pub conflicts: Vec<PathBuf>,
    /// Existing same-named ZIP files in the destinations.
    pub zip_conflicts: Vec<PathBuf>,
    /// Destination directories that do not exist yet.
    pub missing_dirs: Vec<PathBuf>,
    pub total_bytes: u64,
    pub source_count: usize,
    /// ZIP sources that were expanded (empty when extraction is off).
    pub extracted: Vec<ExtractedZip>,
    /// Non-fatal problems, such as a password-protected ZIP copied as-is.
    pub warnings: Vec<String>,
    /// Temporary folder that holds the expanded ZIP contents.
    pub staging: Option<PathBuf>,
}

impl Plan {
    pub fn total_files(&self) -> u64 {
        self.files.len() as u64
    }

    /// Remove the temporary folder used for expanded ZIP sources.
    pub fn cleanup(&self) {
        if let Some(dir) = &self.staging {
            let _ = std::fs::remove_dir_all(long(dir));
        }
    }
}

/// Build destination roots for a preset: `<drive>:\<relative path>` for every
/// connected drive letter.
pub fn destination_roots(letters: &[char], relative: &str) -> Result<Vec<PathBuf>> {
    let components = crate::pathutil::relative_components(relative)
        .with_context(|| format!("invalid relative path: {relative}"))?;
    let mut roots = Vec::new();
    for letter in letters {
        let mut root = drive_root(*letter);
        for component in &components {
            root.push(component);
        }
        roots.push(root);
    }
    Ok(roots)
}

/// Check which of the requested drives are actually attached.
pub fn split_available_drives(letters: &[char]) -> (Vec<char>, Vec<char>) {
    let mut available = Vec::new();
    let mut missing = Vec::new();
    for letter in letters {
        if crate::pathutil::drive_available(*letter) {
            available.push(*letter);
        } else {
            missing.push(*letter);
        }
    }
    (available, missing)
}

fn is_zip(path: &Path) -> bool {
    path.extension()
        .map(|ext| ext.eq_ignore_ascii_case("zip"))
        .unwrap_or(false)
}

/// Temporary folder for expanded ZIP sources.
fn staging_dir() -> PathBuf {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("driveflow-extract-{}-{unique}", std::process::id()))
}

fn sanitize_folder_name(name: &str) -> String {
    let mut cleaned: String = name
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    while cleaned.ends_with(['.', ' ']) {
        cleaned.pop();
    }
    if cleaned.is_empty() {
        "zip".to_string()
    } else {
        cleaned
    }
}

/// Expand `zip_path` into `staging/<zip name>` and return that folder.
fn stage_zip(zip_path: &Path, staging: &Path) -> Result<PathBuf> {
    let stem = zip_path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "zip".to_string());
    let name = sanitize_folder_name(&stem);
    let mut root = staging.join(&name);
    let mut index = 1u32;
    while root.exists() {
        root = staging.join(format!("{name} ({index})"));
        index += 1;
    }
    std::fs::create_dir_all(long(&root)).with_context(|| format!("create {}", root.display()))?;
    match extract_zip_into(zip_path, &root) {
        Ok(()) => Ok(root),
        Err(error) => {
            let _ = std::fs::remove_dir_all(long(&root));
            Err(error)
        }
    }
}

fn extract_zip_into(zip_path: &Path, root: &Path) -> Result<()> {
    let file = std::fs::File::open(long(zip_path))
        .with_context(|| format!("open {}", zip_path.display()))?;
    let mut archive = zip::ZipArchive::new(std::io::BufReader::new(file))
        .map_err(|error| anyhow::anyhow!("{error}"))?;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| anyhow::anyhow!("{error}"))?;
        // Entries that would escape the staging folder (.., absolute paths) are
        // skipped rather than rejected; the rest of the archive still copies.
        let Some(relative) = entry.enclosed_name() else {
            continue;
        };
        if entry.is_symlink() {
            continue;
        }
        let name = entry.name().to_string();
        let out = root.join(&relative);
        if entry.is_dir() {
            std::fs::create_dir_all(long(&out))?;
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(long(parent))?;
        }
        let mut writer = std::fs::File::create(long(&out))
            .with_context(|| format!("create {}", out.display()))?;
        std::io::copy(&mut entry, &mut writer).with_context(|| format!("extract {name}"))?;
    }
    Ok(())
}

/// Expand sources into jobs for every destination root.
pub fn build_plan(sources: &[PathBuf], dest_roots: &[PathBuf]) -> Result<Plan> {
    build_plan_with(sources, dest_roots, false)
}

/// Like [`build_plan`], optionally expanding `.zip` sources into a temporary
/// folder first. Each archive is copied as the folder
/// `<temp>\driveflow-extract-…\<zip name>\…`; the archive itself is recorded
/// in [`Plan::extracted`] so it can be recycled once the copy is verified.
pub fn build_plan_with(
    sources: &[PathBuf],
    dest_roots: &[PathBuf],
    extract_zip: bool,
) -> Result<Plan> {
    let mut plan = Plan {
        destinations: dest_roots.to_vec(),
        source_count: sources.len(),
        ..Plan::default()
    };

    let mut effective: Vec<PathBuf> = Vec::new();
    if extract_zip {
        let staging = staging_dir();
        for source in sources {
            if source.is_file() && is_zip(source) {
                match stage_zip(source, &staging) {
                    Ok(root) => {
                        plan.extracted.push(ExtractedZip {
                            zip: source.clone(),
                            staged_root: root.clone(),
                        });
                        effective.push(root);
                    }
                    Err(error) => {
                        plan.warnings.push(format!(
                            "ZIP を展開できなかったため ZIP のままコピーします: {} ({error})",
                            source.display()
                        ));
                        effective.push(source.clone());
                    }
                }
            } else {
                effective.push(source.clone());
            }
        }
        if plan.extracted.is_empty() {
            let _ = std::fs::remove_dir_all(long(&staging));
        } else {
            plan.staging = Some(staging);
        }
    } else {
        effective.extend(sources.iter().cloned());
    }

    for root in dest_roots {
        if let Ok(meta) = std::fs::metadata(long(root)) {
            if !meta.is_dir() {
                anyhow::bail!("コピー先がフォルダではありません: {}", root.display());
            }
        } else {
            // The root (or a parent) is missing; record the deepest missing dir.
            let mut missing = root.clone();
            while !missing.exists() {
                plan.missing_dirs.push(missing.clone());
                match missing.parent() {
                    Some(parent) if parent != missing => missing = parent.to_path_buf(),
                    _ => break,
                }
            }
        }

        for source in &effective {
            let name = source
                .file_name()
                .with_context(|| format!("invalid source: {}", source.display()))?;
            let target = root.join(name);
            if source.is_dir() {
                record_dir(&mut plan, source, &target, root, true)?;
            } else if source.is_file() {
                record_file(&mut plan, source, &target, root)?;
            } else {
                anyhow::bail!("コピー元が見つかりません: {}", source.display());
            }
        }
    }

    plan.conflicts.sort();
    plan.conflicts.dedup();
    plan.zip_conflicts.sort();
    plan.zip_conflicts.dedup();
    plan.missing_dirs.sort();
    plan.missing_dirs.dedup();
    Ok(plan)
}

fn record_file(plan: &mut Plan, source: &Path, dest: &Path, root: &Path) -> Result<()> {
    let meta =
        std::fs::metadata(long(source)).with_context(|| format!("stat {}", source.display()))?;
    if meta.file_type().is_symlink() {
        // Reparse points are not copied: following them can escape the tree.
        return Ok(());
    }
    if dest.exists() {
        plan.conflicts.push(dest.to_path_buf());
        if is_zip(dest) {
            plan.zip_conflicts.push(dest.to_path_buf());
        }
    }
    plan.total_bytes += meta.len();
    plan.files.push(FileJob {
        source: source.to_path_buf(),
        dest: dest.to_path_buf(),
        size: meta.len(),
        dest_root: root.to_path_buf(),
    });
    Ok(())
}

fn record_dir(plan: &mut Plan, source: &Path, dest: &Path, root: &Path, top: bool) -> Result<()> {
    let meta = std::fs::metadata(long(source))?;
    if meta.file_type().is_symlink() || is_reparse_point(&meta) {
        return Ok(());
    }
    if top && dest.is_file() {
        plan.conflicts.push(dest.to_path_buf());
    }
    plan.dirs.push(DirJob {
        source: source.to_path_buf(),
        dest: dest.to_path_buf(),
    });
    let entries = match std::fs::read_dir(long(source)) {
        Ok(entries) => entries,
        Err(error) => {
            anyhow::bail!("フォルダを読めません: {} ({error})", source.display());
        }
    };
    let mut children: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry = entry.with_context(|| format!("read entry in {}", source.display()))?;
        children.push(entry.path());
    }
    children.sort();
    for child in children {
        let name = match child.file_name() {
            Some(name) => name.to_os_string(),
            None => continue,
        };
        let child_dest = dest.join(&name);
        let child_meta = match std::fs::metadata(long(&child)) {
            Ok(meta) => meta,
            Err(_) => continue,
        };
        if child_meta.is_dir() {
            record_dir(plan, &child, &child_dest, root, false)?;
        } else if child_meta.is_file() {
            record_file(plan, &child, &child_dest, root)?;
        }
    }
    Ok(())
}

#[cfg(windows)]
fn is_reparse_point(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes() & 0x400 != 0
}

#[cfg(not(windows))]
fn is_reparse_point(_meta: &std::fs::Metadata) -> bool {
    false
}

/// Return a destination that does not exist yet ("name (1).ext").
pub fn unique_path(path: &Path) -> PathBuf {
    let parent = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let extension = path
        .extension()
        .map(|s| format!(".{}", s.to_string_lossy()))
        .unwrap_or_default();
    let mut index = 1u32;
    loop {
        let candidate = parent.join(format!("{stem} ({index}){extension}"));
        if !candidate.exists() {
            return candidate;
        }
        index += 1;
    }
}

/// Interactive progress shared between the worker thread and the UI.
#[derive(Debug, Default)]
pub struct CopyProgress {
    pub bytes_done: AtomicU64,
    pub bytes_total: AtomicU64,
    pub files_done: AtomicU64,
    pub files_total: AtomicU64,
    pub skipped: AtomicU64,
    pub cancel: AtomicBool,
    pub current: Mutex<String>,
    pub errors: Mutex<Vec<String>>,
}

impl CopyProgress {
    pub fn percent(&self) -> f32 {
        let total = self.bytes_total.load(Ordering::Relaxed).max(1);
        let done = self.bytes_done.load(Ordering::Relaxed);
        (done.min(total) as f64 / total as f64 * 100.0) as f32
    }

    pub fn set_current(&self, text: impl Into<String>) {
        if let Ok(mut slot) = self.current.lock() {
            *slot = text.into();
        }
    }

    pub fn current(&self) -> String {
        self.current.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn push_error(&self, message: String) {
        if let Ok(mut errors) = self.errors.lock() {
            errors.push(message);
        }
    }

    pub fn errors(&self) -> Vec<String> {
        self.errors.lock().map(|e| e.clone()).unwrap_or_default()
    }
}

type CopyResult = Result<(PathBuf, PathBuf, u64, bool), (PathBuf, String)>;

/// Result of a copy run.
#[derive(Debug, Default)]
pub struct CopyOutcome {
    pub copied: u64,
    pub skipped: u64,
    pub failed: Vec<(PathBuf, String)>,
    pub cancelled: bool,
    /// (source, destination) for every file that was written.
    pub written: Vec<(PathBuf, PathBuf)>,
}

fn ensure_parent_cached(dest: &Path, created: &mut HashSet<PathBuf>) -> Result<()> {
    let Some(parent) = dest.parent() else {
        return Ok(());
    };
    if created.contains(parent) {
        return Ok(());
    }
    std::fs::create_dir_all(long(parent))
        .with_context(|| format!("create {}", parent.display()))?;
    created.insert(parent.to_path_buf());
    Ok(())
}

/// Run the plan. `policy` decides what happens to pre-existing destinations.
///
/// Files are grouped by destination root and each group is copied on its own
/// thread, sequentially inside the group. Copying many small files from one
/// thread at a time is much faster on removable/slow media than letting the
/// whole thread pool hammer a single device.
pub fn execute(plan: &Plan, policy: ConflictPolicy, progress: &CopyProgress) -> CopyOutcome {
    let mut outcome = CopyOutcome::default();
    if policy == ConflictPolicy::Cancel {
        outcome.cancelled = true;
        return outcome;
    }

    progress
        .bytes_total
        .store(plan.total_bytes.max(1), Ordering::Relaxed);
    progress
        .files_total
        .store(plan.total_files(), Ordering::Relaxed);

    // Create the destination folder structure first (including empty folders)
    // and remember it so the copy loop does not stat every parent again.
    let mut created: HashSet<PathBuf> = HashSet::new();
    for dir in &plan.dirs {
        if progress.cancel.load(Ordering::Relaxed) {
            outcome.cancelled = true;
            return outcome;
        }
        if let Err(error) = std::fs::create_dir_all(long(&dir.dest)) {
            outcome
                .failed
                .push((dir.dest.clone(), format!("create: {error}")));
        } else {
            created.insert(dir.dest.clone());
        }
    }

    // Only look for an existing destination when the plan found conflicts.
    let check_exists = !plan.conflicts.is_empty();
    let mut groups: std::collections::BTreeMap<&Path, Vec<&FileJob>> =
        std::collections::BTreeMap::new();
    for job in &plan.files {
        groups.entry(job.dest_root.as_path()).or_default().push(job);
    }

    let per_group: Vec<Vec<CopyResult>> = groups
        .into_par_iter()
        .map(|(_, jobs)| {
            let mut created = created.clone();
            let mut results = Vec::with_capacity(jobs.len());
            for (index, job) in jobs.into_iter().enumerate() {
                if progress.cancel.load(Ordering::Relaxed) {
                    results.push(Err((job.source.clone(), "cancelled".to_string())));
                    continue;
                }
                if index % 32 == 0 {
                    progress.set_current(format!("コピー中: {}", job.source.display()));
                }
                let result = copy_one(job, policy, check_exists, &mut created);
                if let Ok((_, _, size, false)) = &result {
                    progress.bytes_done.fetch_add(*size, Ordering::Relaxed);
                    progress.files_done.fetch_add(1, Ordering::Relaxed);
                }
                results.push(result);
            }
            results
        })
        .collect();

    for result in per_group.into_iter().flatten() {
        match result {
            Ok((source, dest, _size, skipped)) => {
                if skipped {
                    outcome.skipped += 1;
                    progress.skipped.fetch_add(1, Ordering::Relaxed);
                } else {
                    outcome.copied += 1;
                    outcome.written.push((source, dest));
                }
            }
            Err((path, error)) => {
                if error != "cancelled" {
                    progress.push_error(format!("{}: {error}", path.display()));
                }
                outcome.failed.push((path, error));
            }
        }
    }
    outcome.cancelled = progress.cancel.load(Ordering::Relaxed);
    outcome
}

fn copy_one(
    job: &FileJob,
    policy: ConflictPolicy,
    check_exists: bool,
    created: &mut HashSet<PathBuf>,
) -> CopyResult {
    let source = job.source.clone();
    let mut dest = job.dest.clone();
    if check_exists && dest.exists() {
        match policy {
            ConflictPolicy::Skip => return Ok((source, dest, 0, true)),
            ConflictPolicy::Rename => dest = unique_path(&dest),
            ConflictPolicy::Overwrite | ConflictPolicy::Cancel => {}
        }
    }
    if let Err(error) = ensure_parent_cached(&dest, created) {
        return Err((source, error.to_string()));
    }
    match std::fs::copy(long(&job.source), long(&dest)) {
        Ok(_) => Ok((source, dest, job.size, false)),
        Err(error) => Err((source, error.to_string())),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn sandbox(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mdc-engine-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn plans_files_and_directories() {
        let root = sandbox("plan");
        let source = root.join("src");
        std::fs::create_dir_all(source.join("sub")).unwrap();
        std::fs::write(source.join("a.txt"), b"hello").unwrap();
        std::fs::write(source.join("sub/b.txt"), b"world!").unwrap();
        let dest = root.join("dest");
        std::fs::create_dir_all(&dest).unwrap();

        let plan = build_plan(&[source.clone()], &[dest.clone()]).unwrap();
        assert_eq!(plan.files.len(), 2);
        assert_eq!(plan.dirs.len(), 2); // src and src\sub
        assert_eq!(plan.total_bytes, 11);
        assert!(plan.conflicts.is_empty());
        assert!(plan.missing_dirs.is_empty());

        let progress = CopyProgress::default();
        let outcome = execute(&plan, ConflictPolicy::Overwrite, &progress);
        assert_eq!(outcome.copied, 2);
        assert_eq!(std::fs::read(dest.join("src/a.txt")).unwrap(), b"hello");
        assert_eq!(
            std::fs::read(dest.join("src/sub/b.txt")).unwrap(),
            b"world!"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn detects_conflicts_and_zip() {
        let root = sandbox("conflict");
        let source = root.join("data.zip");
        std::fs::write(&source, b"new").unwrap();
        let dest = root.join("dest");
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::write(dest.join("data.zip"), b"old").unwrap();

        let plan = build_plan(&[source.clone()], &[dest.clone()]).unwrap();
        assert_eq!(plan.conflicts.len(), 1);
        assert_eq!(plan.zip_conflicts.len(), 1);

        let progress = CopyProgress::default();
        let outcome = execute(&plan, ConflictPolicy::Skip, &progress);
        assert_eq!(outcome.skipped, 1);
        assert_eq!(std::fs::read(dest.join("data.zip")).unwrap(), b"old");

        let outcome = execute(&plan, ConflictPolicy::Rename, &progress);
        assert_eq!(outcome.copied, 1);
        assert_eq!(std::fs::read(dest.join("data (1).zip")).unwrap(), b"new");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn creates_missing_nested_destination() {
        let root = sandbox("missing");
        let source = root.join("one.txt");
        std::fs::write(&source, b"x").unwrap();
        let dest = root.join("dest").join("deep").join("folder");

        let plan = build_plan(&[source.clone()], &[dest.clone()]).unwrap();
        assert!(!plan.missing_dirs.is_empty());
        let progress = CopyProgress::default();
        let outcome = execute(&plan, ConflictPolicy::Overwrite, &progress);
        assert_eq!(outcome.copied, 1);
        assert_eq!(std::fs::read(dest.join("one.txt")).unwrap(), b"x");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn copies_into_multiple_destinations() {
        let root = sandbox("multi");
        let source = root.join("multi.txt");
        let mut f = std::fs::File::create(&source).unwrap();
        f.write_all(b"abc").unwrap();
        drop(f);
        let dests: Vec<PathBuf> = (0..3).map(|i| root.join(format!("d{i}"))).collect();
        for dest in &dests {
            std::fs::create_dir_all(dest).unwrap();
        }
        let plan = build_plan(&[source], &dests).unwrap();
        let progress = CopyProgress::default();
        let outcome = execute(&plan, ConflictPolicy::Overwrite, &progress);
        assert_eq!(outcome.copied, 3);
        for dest in &dests {
            assert_eq!(std::fs::read(dest.join("multi.txt")).unwrap(), b"abc");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn unique_path_avoids_collisions() {
        let root = sandbox("unique");
        std::fs::write(root.join("a.txt"), b"1").unwrap();
        std::fs::write(root.join("a (1).txt"), b"2").unwrap();
        assert_eq!(unique_path(&root.join("a.txt")), root.join("a (2).txt"));
        let _ = std::fs::remove_dir_all(&root);
    }

    fn make_zip(path: &Path, files: &[(&str, &[u8])]) {
        let file = std::fs::File::create(path).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        for (name, payload) in files {
            writer
                .start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(payload).unwrap();
        }
        writer.finish().unwrap();
    }

    #[test]
    fn keeps_zip_when_extraction_is_off() {
        let root = sandbox("zip-off");
        let zip_path = root.join("photos.zip");
        make_zip(&zip_path, &[("a.txt", b"payload")]);
        let dest = root.join("dest");
        std::fs::create_dir_all(&dest).unwrap();

        let plan = build_plan(&[zip_path.clone()], std::slice::from_ref(&dest)).unwrap();
        assert!(plan.extracted.is_empty());
        assert!(plan.staging.is_none());
        assert_eq!(plan.files.len(), 1);
        assert_eq!(plan.files[0].dest, dest.join("photos.zip"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn expands_zip_sources_when_requested() {
        let root = sandbox("zip-on");
        let zip_path = root.join("Photos.zip");
        make_zip(
            &zip_path,
            &[("album/a.txt", b"payload"), ("album/b.txt", b"second")],
        );
        let dest = root.join("dest");
        std::fs::create_dir_all(&dest).unwrap();

        let plan = build_plan_with(
            std::slice::from_ref(&zip_path),
            std::slice::from_ref(&dest),
            true,
        )
        .unwrap();
        assert_eq!(plan.extracted.len(), 1);
        assert_eq!(plan.extracted[0].zip, zip_path);
        let staging = plan.staging.clone().expect("staging folder");
        assert!(staging.exists());
        assert_eq!(plan.files.len(), 2);
        assert!(
            plan.files
                .iter()
                .all(|file| file.dest.starts_with(dest.join("Photos")))
        );

        let progress = CopyProgress::default();
        let outcome = execute(&plan, ConflictPolicy::Overwrite, &progress);
        assert_eq!(outcome.copied, 2);
        assert_eq!(
            std::fs::read(dest.join("Photos/album/a.txt")).unwrap(),
            b"payload"
        );

        plan.cleanup();
        assert!(!staging.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn broken_zip_falls_back_to_copying_the_archive() {
        let root = sandbox("zip-broken");
        let zip_path = root.join("broken.zip");
        std::fs::write(&zip_path, b"not a zip").unwrap();
        let dest = root.join("dest");
        std::fs::create_dir_all(&dest).unwrap();

        let plan = build_plan_with(
            std::slice::from_ref(&zip_path),
            std::slice::from_ref(&dest),
            true,
        )
        .unwrap();
        assert!(plan.extracted.is_empty());
        assert_eq!(plan.warnings.len(), 1);
        assert_eq!(plan.files.len(), 1);
        assert_eq!(plan.files[0].dest, dest.join("broken.zip"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
