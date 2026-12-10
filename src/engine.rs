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

/// Options that change what the plan contains.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlanOptions {
    /// Leave out a folder when a same-named folder or `<folder>.zip` already
    /// exists in that destination. The existing entry is treated as an acceptable
    /// stand-in; its content is never verified, so the skipped source stays
    /// protected.
    pub skip_if_exists: bool,
}

/// What kind of existing entry let a folder be skipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipKind {
    /// A same-named folder already exists in the destination.
    Folder,
    /// A same-named `<folder>.zip` file already exists in the destination.
    Zip,
}

impl SkipKind {
    pub fn label(self) -> &'static str {
        match self {
            SkipKind::Folder => "フォルダ",
            SkipKind::Zip => "ZIP",
        }
    }
}

/// One folder that was left out of a destination because a same-named folder or
/// ZIP file already exists there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExistingSkip {
    /// Source folder that was not copied to this destination.
    pub source: PathBuf,
    /// Destination folder that would have been created.
    pub dest: PathBuf,
    /// Destination root the decision belongs to.
    pub root: PathBuf,
    /// Whether the evidence is a folder or a ZIP file.
    pub kind: SkipKind,
    /// Existing folder or ZIP file that caused the skip.
    pub evidence: PathBuf,
    /// (size, mtime seconds) of the evidence when the plan was built.
    pub evidence_stamp: (u64, i64),
    /// mtime of the source folder when the plan was built, used to notice that
    /// the data changed before it is moved to the Recycle Bin.
    pub source_mtime: i64,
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
    /// Folders left out because a same-named folder or ZIP exists in that destination.
    pub skips: Vec<ExistingSkip>,
    /// Destination directories that do not exist yet.
    pub missing_dirs: Vec<PathBuf>,
    pub total_bytes: u64,
    pub source_count: usize,
}

impl Plan {
    pub fn total_files(&self) -> u64 {
        self.files.len() as u64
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

/// `<dest>.zip` in the same parent, when it is a regular file. Windows compares
/// names case-insensitively, so `abc.zip` matches a folder named `ABC`.
pub fn matching_zip(dest: &Path) -> Option<PathBuf> {
    let name = dest.file_name()?;
    let mut zip_name = name.to_os_string();
    zip_name.push(".zip");
    let candidate = dest.parent()?.join(zip_name);
    match std::fs::metadata(long(&candidate)) {
        Ok(meta) if meta.is_file() => Some(candidate),
        _ => None,
    }
}

/// Evidence that a folder already exists at this destination: either a
/// same-named `<folder>.zip` file or the destination folder itself.
pub fn existing_evidence(dest: &Path) -> Option<(SkipKind, PathBuf)> {
    if let Some(zip) = matching_zip(dest) {
        return Some((SkipKind::Zip, zip));
    }
    match std::fs::metadata(long(dest)) {
        Ok(meta) if meta.is_dir() => Some((SkipKind::Folder, dest.to_path_buf())),
        _ => None,
    }
}

fn mtime_secs(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Expand sources into jobs for every destination root.
pub fn build_plan(sources: &[PathBuf], dest_roots: &[PathBuf]) -> Result<Plan> {
    build_plan_with(sources, dest_roots, PlanOptions::default())
}

/// Expand sources into jobs, applying [`PlanOptions`].
pub fn build_plan_with(
    sources: &[PathBuf],
    dest_roots: &[PathBuf],
    options: PlanOptions,
) -> Result<Plan> {
    let mut plan = Plan {
        destinations: dest_roots.to_vec(),
        source_count: sources.len(),
        ..Plan::default()
    };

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

        for source in sources {
            let name = source
                .file_name()
                .with_context(|| format!("invalid source: {}", source.display()))?;
            let target = root.join(name);
            if source.is_dir() {
                record_dir(&mut plan, source, &target, root, true, options)?;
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
    plan.skips
        .sort_by(|a, b| (&a.dest, &a.source).cmp(&(&b.dest, &b.source)));
    plan.skips
        .dedup_by(|a, b| a.dest == b.dest && a.source == b.source);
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

fn record_dir(
    plan: &mut Plan,
    source: &Path,
    dest: &Path,
    root: &Path,
    top: bool,
    options: PlanOptions,
) -> Result<()> {
    let meta = std::fs::metadata(long(source))?;
    if meta.file_type().is_symlink() || is_reparse_point(&meta) {
        return Ok(());
    }
    // Decide before walking the folder: if the drive already has a same-named
    // folder or `<folder>.zip`, treat the folder as satisfied there and skip the
    // whole subtree. Content is never compared.
    if options.skip_if_exists {
        if let Some((kind, evidence)) = existing_evidence(dest) {
            let evidence_meta = std::fs::metadata(long(&evidence)).ok();
            plan.skips.push(ExistingSkip {
                // Keep the paths readable in the GUI/log (no `\\?\` prefix).
                source: crate::pathutil::display(source),
                dest: crate::pathutil::display(dest),
                root: crate::pathutil::display(root),
                kind,
                evidence: crate::pathutil::display(&evidence),
                evidence_stamp: evidence_meta
                    .as_ref()
                    .map(|m| (m.len(), mtime_secs(m)))
                    .unwrap_or((0, 0)),
                source_mtime: mtime_secs(&meta),
            });
            return Ok(());
        }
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
            record_dir(plan, &child, &child_dest, root, false, options)?;
        } else if child_meta.is_file() {
            record_file(plan, &child, &child_dest, root)?;
        }
    }
    Ok(())
}

#[cfg(windows)]
pub(crate) fn is_reparse_point(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes() & 0x400 != 0
}

#[cfg(not(windows))]
pub(crate) fn is_reparse_point(_meta: &std::fs::Metadata) -> bool {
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

    // One worker per destination: files of the same drive stay in order, so
    // the head does not jump between folders. Measured on USB hard disks,
    // adding workers or serialising drives made small-file copies slower
    // (SMR drives degrade as their write buffer fills), so keep it simple.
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
                    let shown = job.source.display().to_string();
                    progress
                        .set_current(format!("コピー中: {}", shown.trim_start_matches(r"\\?\")));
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

    #[test]
    fn skips_folder_when_zip_exists_only_when_enabled() {
        let root = sandbox("zipskip");
        let source = root.join("ABC");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(source.join("a.txt"), b"hello").unwrap();
        let dest = root.join("dest");
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::write(dest.join("ABC.zip"), b"old").unwrap();

        let plan = build_plan_with(
            &[source.clone()],
            &[dest.clone()],
            PlanOptions {
                skip_if_exists: true,
            },
        )
        .unwrap();
        assert!(plan.files.is_empty());
        assert!(plan.dirs.is_empty());
        assert_eq!(plan.skips.len(), 1);
        assert_eq!(plan.skips[0].source, source);
        assert_eq!(plan.skips[0].kind, SkipKind::Zip);
        assert_eq!(plan.skips[0].evidence, dest.join("ABC.zip"));
        assert_eq!(plan.total_bytes, 0);

        let plan = build_plan(&[source.clone()], &[dest.clone()]).unwrap();
        assert_eq!(plan.files.len(), 1);
        assert!(plan.skips.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn skips_folder_when_same_named_folder_exists() {
        let root = sandbox("folderskip");
        let source = root.join("ABC");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(source.join("a.txt"), b"hello").unwrap();
        let dest = root.join("dest");
        std::fs::create_dir_all(dest.join("ABC")).unwrap();

        let plan = build_plan_with(
            &[source.clone()],
            &[dest.clone()],
            PlanOptions {
                skip_if_exists: true,
            },
        )
        .unwrap();
        assert!(plan.files.is_empty());
        assert!(plan.dirs.is_empty());
        assert_eq!(plan.skips.len(), 1);
        assert_eq!(plan.skips[0].kind, SkipKind::Folder);
        assert_eq!(plan.skips[0].evidence, dest.join("ABC"));

        // Off by default: the existing folder is walked and its file planned.
        let plan = build_plan(&[source.clone()], &[dest.clone()]).unwrap();
        assert_eq!(plan.files.len(), 1);
        assert!(plan.skips.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn skip_existing_zip_requires_a_regular_file() {
        let root = sandbox("zipdir");
        let source = root.join("ABC");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(source.join("a.txt"), b"x").unwrap();
        let dest = root.join("dest");
        // A directory named ABC.zip is not a ZIP stand-in, and `dest\ABC` is
        // missing, so nothing justifies a skip.
        std::fs::create_dir_all(dest.join("ABC.zip")).unwrap();

        let plan = build_plan_with(
            &[source],
            &[dest],
            PlanOptions {
                skip_if_exists: true,
            },
        )
        .unwrap();
        assert!(plan.skips.is_empty());
        assert_eq!(plan.files.len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn skip_existing_is_decided_per_drive() {
        let root = sandbox("zipperdrive");
        let source = root.join("ABC");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(source.join("a.txt"), b"x").unwrap();
        let with_zip = root.join("d1");
        let without_zip = root.join("d2");
        std::fs::create_dir_all(&with_zip).unwrap();
        std::fs::create_dir_all(&without_zip).unwrap();
        std::fs::write(with_zip.join("ABC.zip"), b"z").unwrap();

        let plan = build_plan_with(
            &[source],
            &[with_zip, without_zip.clone()],
            PlanOptions {
                skip_if_exists: true,
            },
        )
        .unwrap();
        assert_eq!(plan.skips.len(), 1);
        assert_eq!(plan.skips[0].kind, SkipKind::Zip);
        assert_eq!(plan.files.len(), 1);
        assert_eq!(plan.files[0].dest, without_zip.join("ABC").join("a.txt"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn skip_existing_stops_at_the_outermost_existing_folder() {
        let root = sandbox("nestedskip");
        let source = root.join("Root");
        std::fs::create_dir_all(source.join("Sub")).unwrap();
        std::fs::write(source.join("keep.txt"), b"k").unwrap();
        std::fs::write(source.join("Sub").join("drop.txt"), b"d").unwrap();
        let dest = root.join("dest");
        // A previous, partial copy left `dest\Root` behind.
        std::fs::create_dir_all(dest.join("Root").join("Sub")).unwrap();
        std::fs::write(dest.join("Root").join("old.txt"), b"o").unwrap();

        let plan = build_plan_with(
            &[source.clone()],
            &[dest.clone()],
            PlanOptions {
                skip_if_exists: true,
            },
        )
        .unwrap();
        // The outer folder satisfies the whole tree; children are not walked.
        assert_eq!(plan.skips.len(), 1);
        assert_eq!(plan.skips[0].source, source);
        assert_eq!(plan.skips[0].kind, SkipKind::Folder);
        assert!(plan.files.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }
}
