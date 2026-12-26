//! Verification of copied data and the optional move to the recycle bin.

use crate::engine::Plan;
use crate::hash::sha256_file;
use crate::pathutil::long;
use anyhow::{Context, Result};
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Status of one verification target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    Verified,
    Mismatch,
    Protected,
    Changed,
    Moved,
    MoveFailed,
    /// The drive was satisfied by a same-named folder or ZIP; the source stays put.
    ExistingSkipped,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Verified => "検証済み",
            Status::Mismatch => "不一致",
            Status::Protected => "保護",
            Status::Changed => "変更",
            Status::Moved => "移動済み",
            Status::MoveFailed => "移動失敗",
            Status::ExistingSkipped => "既存のためスキップ",
        }
    }
}

/// One source file and every destination it was written to.
#[derive(Debug, Clone)]
pub struct FileResult {
    pub source: PathBuf,
    pub size: u64,
    pub source_hash: String,
    pub destinations: Vec<PathBuf>,
    pub destination_hashes: Vec<String>,
    /// (size, mtime seconds) of each destination right after hashing, used to
    /// notice files that changed before the recycle move without re-hashing.
    pub destination_stamps: Vec<(u64, i64)>,
    pub actions: Vec<String>,
    pub status: Status,
    pub reason: String,
}

/// One selected folder.
#[derive(Debug, Clone)]
pub struct FolderResult {
    pub source: PathBuf,
    pub status: Status,
    pub reason: String,
}

/// Everything the result window and the log need.
#[derive(Debug, Default, Clone)]
pub struct VerificationReport {
    pub files: Vec<FileResult>,
    pub folders: Vec<FolderResult>,
    /// Folders that were left out because the destination already had
    /// `<folder>.zip` (from [`crate::engine::Plan::skips`]).
    pub skips: Vec<crate::engine::ExistingSkip>,
    pub log_path: Option<PathBuf>,
    /// Files that verified successfully before any recycle move.
    pub verified_total: usize,
}

impl VerificationReport {
    pub fn verified_files(&self) -> usize {
        self.files
            .iter()
            .filter(|f| f.status == Status::Verified)
            .count()
    }
    pub fn successful(&self) -> usize {
        self.verified_total
            .max(self.verified_files() + self.moved_files())
    }
    pub fn moved_files(&self) -> usize {
        self.files
            .iter()
            .filter(|f| f.status == Status::Moved)
            .count()
    }
    pub fn count(&self, status: Status) -> usize {
        self.files.iter().filter(|f| f.status == status).count()
    }
    pub fn movable_bytes(&self) -> u64 {
        self.files
            .iter()
            .filter(|f| matches!(f.status, Status::Verified | Status::Moved))
            .map(|f| f.size)
            .sum()
    }
    pub fn all_verified(&self) -> bool {
        self.files.iter().all(|f| {
            matches!(
                f.status,
                Status::Verified | Status::Moved | Status::ExistingSkipped
            )
        }) && self.folders.iter().all(|f| {
            matches!(
                f.status,
                Status::Verified | Status::Moved | Status::ExistingSkipped
            )
        })
    }
    /// Files protected because their drive is satisfied by a same-named ZIP.
    pub fn skipped_files(&self) -> usize {
        self.count(Status::ExistingSkipped)
    }
}

fn is_reparse(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if let Ok(meta) = std::fs::symlink_metadata(long(path)) {
            return meta.file_attributes() & 0x400 != 0;
        }
    }
    false
}

fn verify_one(source: &Path, destinations: &[PathBuf]) -> FileResult {
    let mut result = FileResult {
        source: crate::pathutil::display(source),
        size: 0,
        source_hash: String::new(),
        destinations: destinations
            .iter()
            .map(|p| crate::pathutil::display(p))
            .collect(),
        destination_hashes: vec![String::new(); destinations.len()],
        destination_stamps: vec![(0, 0); destinations.len()],
        actions: Vec::new(),
        status: Status::Verified,
        reason: String::new(),
    };

    let source_meta = match std::fs::metadata(long(source)) {
        Ok(meta) => meta,
        Err(error) => {
            result.status = Status::Protected;
            result.reason = format!("コピー元が見つかりません: {error}");
            return result;
        }
    };
    if is_reparse(source) {
        result.status = Status::Protected;
        result.reason = "再解析ポイントのため検証をスキップしました".to_string();
        return result;
    }
    result.size = source_meta.len();
    result.source_hash = match sha256_file(source) {
        Ok(hash) => hash.sha256,
        Err(error) => {
            result.status = Status::Protected;
            result.reason = format!("コピー元を読み取れません: {error}");
            return result;
        }
    };

    // コピー先はそれぞれ別のドライブにあるので、同時に読む方が速い。
    let results: Vec<std::result::Result<(String, u64, i64), (Status, String)>> = destinations
        .par_iter()
        .map(|dest| hash_destination(dest, result.size))
        .collect();
    let mut failure: Option<(Status, String)> = None;
    for (index, outcome) in results.into_iter().enumerate() {
        match outcome {
            Ok((hash, len, mtime)) => {
                result.destination_hashes[index] = hash.clone();
                result.destination_stamps[index] = (len, mtime);
                if hash != result.source_hash {
                    failure = Some((
                        Status::Mismatch,
                        format!(
                            "SHA256 不一致: {} の内容が元データと異なります",
                            destinations[index].display()
                        ),
                    ));
                } else {
                    result
                        .actions
                        .push(format!("検証済み: {}", destinations[index].display()));
                }
            }
            Err((status, reason)) => failure = Some((status, reason)),
        }
    }

    if result.destinations.is_empty() {
        failure = Some((
            Status::Protected,
            "コピー先の数が不足しています (0)".to_string(),
        ));
    }
    if let Some((status, reason)) = failure {
        result.status = status;
        result.reason = reason;
        result.actions.push(format!("失敗: {}", result.reason));
    }
    result
}

/// Reads a destination file and returns its SHA-256, or the reason it cannot
/// be verified. Runs on the caller's thread; verification calls it in parallel.
fn mtime_secs(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
fn hash_destination(
    dest: &Path,
    expected_size: u64,
) -> std::result::Result<(String, u64, i64), (Status, String)> {
    let meta = std::fs::metadata(long(dest)).map_err(|_| {
        (
            Status::Mismatch,
            format!("コピー先が見つかりません: {}", dest.display()),
        )
    })?;
    if !meta.is_file() {
        return Err((
            Status::Mismatch,
            format!("コピー先がファイルではありません: {}", dest.display()),
        ));
    }
    if meta.len() != expected_size {
        return Err((
            Status::Mismatch,
            format!("サイズ不一致 (元/先): {}/{}", expected_size, meta.len()),
        ));
    }
    let mtime = mtime_secs(&meta);
    sha256_file(dest)
        .map(|hash| (hash.sha256, meta.len(), mtime))
        .map_err(|error| {
            (
                Status::Protected,
                format!("コピー先を読み取れません: {} ({error})", dest.display()),
            )
        })
}
fn verify_folder(source: &Path, files: &[FileResult]) -> FolderResult {
    let mut children: Vec<&FileResult> = files
        .iter()
        .filter(|f| f.source.starts_with(source) && f.source != source)
        .collect();
    children.sort_by(|a, b| a.source.cmp(&b.source));
    if children.is_empty() {
        return FolderResult {
            source: source.to_path_buf(),
            status: Status::Verified,
            reason: String::new(),
        };
    }
    let verified = children
        .iter()
        .filter(|f| f.status == Status::Verified)
        .count();
    if verified == children.len() {
        return FolderResult {
            source: source.to_path_buf(),
            status: Status::Verified,
            reason: String::new(),
        };
    }
    let status = if children.iter().any(|f| f.status == Status::Protected) {
        Status::Protected
    } else {
        Status::Mismatch
    };
    FolderResult {
        source: source.to_path_buf(),
        status,
        reason: format!(
            "一部のファイルが一致しません ({verified}/{})",
            children.len()
        ),
    }
}

/// Verify every file that was written. `sources` are the selected entries
/// (used for folder results), `written` maps source to destination.
pub fn verify(sources: &[PathBuf], written: &[(PathBuf, PathBuf)]) -> VerificationReport {
    let mut grouped: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
    for (source, dest) in written {
        grouped
            .entry(source.clone())
            .or_default()
            .push(dest.clone());
    }
    let mut files: Vec<FileResult> = grouped
        .into_iter()
        .collect::<Vec<_>>()
        .par_iter()
        .map(|(source, destinations)| verify_one(source, destinations))
        .collect();
    files.sort_by(|a, b| a.source.cmp(&b.source));
    let folders = sources
        .iter()
        .filter(|source| source.is_dir())
        .map(|source| verify_folder(source, &files))
        .collect();
    let verified_total = files
        .iter()
        .filter(|f| f.status == Status::Verified)
        .count();
    VerificationReport {
        files,
        folders,
        skips: Vec::new(),
        log_path: None,
        verified_total,
    }
}

fn format_timestamp() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

fn format_size(bytes: u64) -> String {
    let mut s = String::new();
    let digits = bytes.to_string();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            s.push(',');
        }
        s.push(ch);
    }
    s.push_str(" バイト");
    s
}

/// Render the log text (mirrors the PowerShell version).
pub fn render_log(report: &VerificationReport) -> String {
    let mut out = String::new();
    out.push('\u{feff}');
    out.push_str("DriveFlow 検証ログ\n");
    let _ = writeln!(out, "生成日時: {}", format_timestamp());
    let _ = writeln!(
        out,
        "対象: {} 件 / 検証成功: {} 件 / 移動済み: {} 件",
        report.files.len(),
        report.successful(),
        report.moved_files()
    );
    let _ = writeln!(
        out,
        "不一致: {} 件 / 保護: {} 件 / 変更: {} 件 / 移動失敗: {} 件",
        report.count(Status::Mismatch),
        report.count(Status::Protected),
        report.count(Status::Changed),
        report.count(Status::MoveFailed)
    );
    let _ = writeln!(
        out,
        "移動可能サイズ: {}",
        format_size(report.movable_bytes())
    );
    if !report.skips.is_empty() {
        let _ = writeln!(
            out,
            "既存のフォルダ／ZIPによるスキップ: {} フォルダ",
            report.skips.len()
        );
        out.push_str("\n===== 既存のフォルダ／ZIPによるスキップ =====\n");
        for skip in &report.skips {
            let _ = writeln!(out, "{}", skip.source.display());
            let _ = writeln!(
                out,
                "  既存: {} {}",
                skip.kind.label(),
                skip.evidence.display()
            );
            let _ = writeln!(out, "  コピー先: {}", skip.dest.display());
        }
    }
    out.push_str("\n===== ファイル =====\n");
    for file in &report.files {
        let _ = writeln!(
            out,
            "[{}] {} ({})",
            file.status.label(),
            file.source.display(),
            format_size(file.size)
        );
        if !file.reason.is_empty() {
            let _ = writeln!(out, "  理由: {}", file.reason);
        }
        for dest in &file.destinations {
            let _ = writeln!(out, "  コピー先: {}", dest.display());
        }
        let _ = writeln!(out, "  元データの SHA256: {}", file.source_hash);
        for hash in &file.destination_hashes {
            let _ = writeln!(
                out,
                "  コピー先の SHA256: {}",
                if hash.is_empty() { "--" } else { hash }
            );
        }
        for action in &file.actions {
            let _ = writeln!(out, "  処理: {action}");
        }
        out.push('\n');
    }
    out.push_str("===== フォルダ =====\n");
    for folder in &report.folders {
        let _ = writeln!(
            out,
            "[{}] {}",
            folder.status.label(),
            folder.source.display()
        );
        if !folder.reason.is_empty() {
            let _ = writeln!(out, "  理由: {}", folder.reason);
        }
    }
    out
}

/// Write the log next to the other application data. Returns its path.
pub fn write_log(report: &VerificationReport) -> Result<PathBuf> {
    let dir = crate::config::log_dir();
    std::fs::create_dir_all(&dir).with_context(|| format!("create {}", dir.display()))?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S-%3f");
    let path = dir.join(format!("verify-{stamp}.log"));
    let text = render_log(report);
    std::fs::write(long(&path), text.as_bytes())
        .with_context(|| format!("write {}", path.display()))?;
    Ok(path)
}

/// How much trust the caller places in same-named ZIP stand-ins.
#[derive(Debug, Clone, Copy, Default)]
pub struct RecycleOptions {
    /// The preset allows moving a source whose drive was satisfied by an existing
    pub allow_skip: bool,
    /// Every drive named by the preset was attached during this run.
    pub all_drives_connected: bool,
}

fn folder_mtime(path: &Path) -> i64 {
    std::fs::metadata(long(path))
        .map(|meta| mtime_secs(&meta))
        .unwrap_or(0)
}

/// Re-check a result right before moving it and then send it to the recycle
/// bin. Destinations that changed since verification are reported as Changed.
///
/// Folders skipped because the destination already had a same-named folder or
/// ZIP are protected unless [`RecycleOptions::allow_skip`] is set; when it is set,
/// the whole folder is moved once, and only if every drive either verified the
/// normal copy or still has its evidence. Nothing is ever deleted permanently.
pub fn recycle(
    report: &mut VerificationReport,
    options: RecycleOptions,
    failed_sources: &[PathBuf],
) {
    let skips = report.skips.clone();
    let mut candidates: Vec<PathBuf> = Vec::new();
    for skip in &skips {
        if !candidates.contains(&skip.source) {
            candidates.push(skip.source.clone());
        }
    }
    candidates.sort_by_key(|path| path.components().count());
    let mut roots: Vec<PathBuf> = Vec::new();
    for candidate in candidates {
        if roots
            .iter()
            .any(|root| candidate != *root && candidate.starts_with(root))
        {
            continue;
        }
        roots.push(candidate);
    }

    let mut protected: Vec<PathBuf> = Vec::new();
    for dir in &roots {
        let mut movable = options.allow_skip;
        let mut reason = String::new();
        if !movable {
            reason = "既存のフォルダ／ZIPによるスキップのため保護しました（ごみ箱移動は無効）"
                .to_string();
        }
        if movable && !options.all_drives_connected {
            movable = false;
            reason = "未接続のドライブがあるため保護しました".to_string();
        }
        if movable && failed_sources.iter().any(|path| path.starts_with(dir)) {
            movable = false;
            reason = "コピーに失敗したファイルがあるため保護しました".to_string();
        }
        if movable {
            for skip in skips.iter().filter(|skip| skip.source == *dir) {
                let present = match skip.kind {
                    crate::engine::SkipKind::Folder => std::fs::metadata(long(&skip.evidence))
                        .map(|meta| meta.is_dir())
                        .unwrap_or(false),
                    crate::engine::SkipKind::Zip => std::fs::metadata(long(&skip.evidence))
                        .map(|meta| meta.is_file())
                        .unwrap_or(false),
                };
                if !present {
                    movable = false;
                    reason = format!(
                        "既存の{}が見つからないため保護しました: {}",
                        skip.kind.label(),
                        skip.evidence.display()
                    );
                }
            }
        }
        // The skip decision is name-only. Before moving anything, prove that the
        // existing folder or ZIP holds exactly the same tree as the source.
        if movable {
            for skip in skips.iter().filter(|skip| skip.source == *dir) {
                match crate::equal::same_content(skip) {
                    Ok(true) => {}
                    Ok(false) => {
                        movable = false;
                        reason = format!(
                            "既存の{}の内容が一致しないため保護しました: {}",
                            skip.kind.label(),
                            skip.evidence.display()
                        );
                        break;
                    }
                    Err(error) => {
                        movable = false;
                        reason = format!(
                            "既存の{}と比較できないため保護しました: {error}",
                            skip.kind.label()
                        );
                        break;
                    }
                }
            }
        }
        if movable {
            let expected = skips
                .iter()
                .find(|skip| skip.source == *dir)
                .map(|skip| skip.source_mtime)
                .unwrap_or(0);
            if folder_mtime(dir) != expected {
                movable = false;
                reason = "コピー元が変更されたため保護しました".to_string();
            }
        }
        if movable
            && report
                .files
                .iter()
                .any(|file| file.source.starts_with(dir) && file.status != Status::Verified)
        {
            movable = false;
            reason = "検証できていないファイルがあるため保護しました".to_string();
        }

        let status = if movable {
            match crate::recycle::move_to_recycle_bin(dir) {
                Ok(()) => {
                    for file in report
                        .files
                        .iter_mut()
                        .filter(|file| file.source.starts_with(dir))
                    {
                        file.status = Status::Moved;
                        file.actions.push("フォルダごとごみ箱へ移動".to_string());
                    }
                    reason = "既存と同一の内容を確認して移動しました".to_string();
                    Status::Moved
                }
                Err(error) => {
                    movable = false;
                    reason = format!("ごみ箱へ移動できません: {error}");
                    Status::MoveFailed
                }
            }
        } else {
            Status::ExistingSkipped
        };

        if movable || status != Status::Moved {
            protected.push(dir.clone());
            for file in report
                .files
                .iter_mut()
                .filter(|file| file.source.starts_with(dir) && file.status == Status::Verified)
            {
                file.status = Status::ExistingSkipped;
                file.reason = reason.clone();
            }
        }

        match report.folders.iter_mut().find(|entry| entry.source == *dir) {
            Some(entry) => {
                entry.status = status;
                entry.reason = reason;
            }
            None => report.folders.push(FolderResult {
                source: dir.clone(),
                status,
                reason,
            }),
        }
    }

    let mut movable: Vec<usize> = Vec::new();
    for (index, result) in report.files.iter_mut().enumerate() {
        if result.status != Status::Verified {
            continue;
        }
        if protected.iter().any(|dir| result.source.starts_with(dir)) {
            continue;
        }
        // Size + modification time were recorded right after hashing, so this
        // stays cheap (the old code re-read every destination file).
        let unchanged = !result.destinations.is_empty()
            && result
                .destinations
                .iter()
                .zip(result.destination_hashes.iter())
                .zip(result.destination_stamps.iter())
                .all(|((dest, expected), (len, mtime))| {
                    if expected.is_empty() {
                        return false;
                    }
                    std::fs::metadata(long(dest))
                        .map(|meta| {
                            meta.is_file() && meta.len() == *len && mtime_secs(&meta) == *mtime
                        })
                        .unwrap_or(false)
                });
        if !unchanged {
            result.status = Status::Changed;
            result.reason = "検証後にコピー先が変更されたため、移動しませんでした".to_string();
            result.actions.push("変更: 再検証で不一致".to_string());
            continue;
        }
        movable.push(index);
    }

    // One shell operation for the whole batch is far faster than one
    // IFileOperation per file. If the batch fails, fall back to per-file moves
    // so a single bad item does not block the rest.
    if !movable.is_empty() {
        let paths: Vec<PathBuf> = movable
            .iter()
            .map(|&index| report.files[index].source.clone())
            .collect();
        match crate::recycle::move_all_to_recycle_bin(&paths) {
            Ok(()) => {
                for &index in &movable {
                    let result = &mut report.files[index];
                    result.status = Status::Moved;
                    result
                        .actions
                        .push(format!("ごみ箱へ移動: {}", result.source.display()));
                }
            }
            Err(_) => {
                for &index in &movable {
                    match crate::recycle::move_to_recycle_bin(&report.files[index].source) {
                        Ok(()) => {
                            let result = &mut report.files[index];
                            result.status = Status::Moved;
                            result
                                .actions
                                .push(format!("ごみ箱へ移動: {}", result.source.display()));
                        }
                        Err(error) => {
                            let result = &mut report.files[index];
                            result.status = Status::MoveFailed;
                            result.reason = format!("ごみ箱へ移動できません: {error}");
                            result.actions.push(format!(
                                "移動失敗: {} ({error})",
                                result.source.display()
                            ));
                        }
                    }
                }
            }
        }
    }
}

/// Move verified files without any ZIP-skip trust (the 2.x behaviour).
pub fn move_verified_to_recycle_bin(report: &mut VerificationReport) {
    recycle(report, RecycleOptions::default(), &[]);
}
/// Keep `Plan` referenced so the module compiles before the GUI links it.
#[allow(dead_code)]
fn _plan_type_hint(_plan: &Plan) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn sandbox(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mdc-verify-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn verifies_matching_copy() {
        let root = sandbox("ok");
        let source = root.join("a.txt");
        std::fs::write(&source, b"payload").unwrap();
        let dest = root.join("copy.txt");
        std::fs::copy(&source, &dest).unwrap();

        let report = verify(&[source.clone()], &[(source.clone(), dest.clone())]);
        assert_eq!(report.files.len(), 1);
        assert_eq!(report.files[0].status, Status::Verified);
        assert_eq!(report.verified_files(), 1);
        assert!(report.all_verified());
        assert!(render_log(&report).contains("検証済み"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn detects_mismatch() {
        let root = sandbox("mismatch");
        let source = root.join("a.txt");
        std::fs::write(&source, b"payload").unwrap();
        let dest = root.join("copy.txt");
        std::fs::write(&dest, b"tampered").unwrap();

        let report = verify(&[source.clone()], &[(source, dest)]);
        assert_eq!(report.files[0].status, Status::Mismatch);
        assert!(report.files[0].reason.contains("サイズ不一致"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_source_is_protected() {
        let root = sandbox("missing");
        let source = root.join("gone.txt");
        let dest = root.join("copy.txt");
        std::fs::write(&dest, b"x").unwrap();
        let report = verify(&[source.clone()], &[(source, dest)]);
        assert_eq!(report.files[0].status, Status::Protected);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn folder_result_rolls_up_children() {
        let root = sandbox("folder");
        let folder = root.join("dir");
        std::fs::create_dir_all(&folder).unwrap();
        let source = folder.join("a.txt");
        std::fs::write(&source, b"payload").unwrap();
        let dest = root.join("out");
        std::fs::create_dir_all(&dest).unwrap();
        let dest_file = dest.join("a.txt");
        std::fs::copy(&source, &dest_file).unwrap();

        let report = verify(&[folder.clone()], &[(source, dest_file)]);
        assert_eq!(report.folders.len(), 1);
        assert_eq!(report.folders[0].status, Status::Verified);
        let _ = std::fs::remove_dir_all(&root);
    }

    fn write_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let file = std::fs::File::create(path).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        let options: zip::write::SimpleFileOptions = Default::default();
        for (name, bytes) in entries {
            writer.start_file(*name, options).unwrap();
            std::io::Write::write_all(&mut writer, bytes).unwrap();
        }
        writer.finish().unwrap();
    }

    /// Build a plan where `ABC/` is skipped because `dest/ABC.zip` exists and
    /// holds the same content as the source folder.
    fn skip_existing_plan(root: &Path) -> (PathBuf, PathBuf, crate::engine::Plan) {
        let folder = root.join("src").join("ABC");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("x.txt"), b"x").unwrap();
        let dest_root = root.join("dest");
        std::fs::create_dir_all(&dest_root).unwrap();
        write_zip(&dest_root.join("ABC.zip"), &[("ABC/x.txt", b"x")]);
        let plan = crate::engine::build_plan_with(
            std::slice::from_ref(&folder),
            std::slice::from_ref(&dest_root),
            crate::engine::PlanOptions {
                skip_if_exists: true,
            },
        )
        .unwrap();
        assert_eq!(plan.skips.len(), 1);
        assert!(plan.files.is_empty());
        (folder, dest_root.join("ABC.zip"), plan)
    }

    /// Same, but the evidence is an existing folder instead of a ZIP.
    fn skip_existing_folder_plan(root: &Path) -> (PathBuf, PathBuf, crate::engine::Plan) {
        let folder = root.join("src").join("ABC");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("x.txt"), b"x").unwrap();
        let dest_root = root.join("dest");
        std::fs::create_dir_all(dest_root.join("ABC")).unwrap();
        std::fs::write(dest_root.join("ABC").join("x.txt"), b"x").unwrap();
        let plan = crate::engine::build_plan_with(
            std::slice::from_ref(&folder),
            std::slice::from_ref(&dest_root),
            crate::engine::PlanOptions {
                skip_if_exists: true,
            },
        )
        .unwrap();
        assert_eq!(plan.skips.len(), 1);
        assert!(plan.files.is_empty());
        (folder, dest_root.join("ABC"), plan)
    }

    #[test]
    fn skip_existing_protects_source_by_default() {
        let root = sandbox("zip-protect");
        let (folder, _, plan) = skip_existing_plan(&root);
        let mut report = VerificationReport {
            skips: plan.skips.clone(),
            ..VerificationReport::default()
        };
        recycle(&mut report, RecycleOptions::default(), &[]);
        assert!(folder.exists(), "既定ではコピー元を保護する");
        assert_eq!(report.folders[0].status, Status::ExistingSkipped);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn skip_existing_moves_source_when_allowed_and_identical() {
        let root = sandbox("zip-move");
        let (folder, _, plan) = skip_existing_plan(&root);
        let mut report = VerificationReport {
            skips: plan.skips.clone(),
            ..VerificationReport::default()
        };
        recycle(
            &mut report,
            RecycleOptions {
                allow_skip: true,
                all_drives_connected: true,
            },
            &[],
        );
        assert!(!folder.exists(), "内容が同一なら許可時に移動する");
        assert_eq!(report.folders[0].status, Status::Moved);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn skip_existing_is_protected_when_content_differs() {
        let root = sandbox("zip-differs");
        let (folder, zip, plan) = skip_existing_plan(&root);
        // The ZIP is replaced by one with different bytes for the same entry.
        write_zip(&zip, &[("ABC/x.txt", b"different")]);
        let mut report = VerificationReport {
            skips: plan.skips.clone(),
            ..VerificationReport::default()
        };
        recycle(
            &mut report,
            RecycleOptions {
                allow_skip: true,
                all_drives_connected: true,
            },
            &[],
        );
        assert!(folder.exists());
        assert_eq!(report.folders[0].status, Status::ExistingSkipped);
        assert!(report.folders[0].reason.contains("内容が一致しない"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn skip_existing_folder_moves_when_identical() {
        let root = sandbox("folder-move");
        let (folder, _, plan) = skip_existing_folder_plan(&root);
        let mut report = VerificationReport {
            skips: plan.skips.clone(),
            ..VerificationReport::default()
        };
        recycle(
            &mut report,
            RecycleOptions {
                allow_skip: true,
                all_drives_connected: true,
            },
            &[],
        );
        assert!(!folder.exists());
        assert_eq!(report.folders[0].status, Status::Moved);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn skip_existing_folder_is_protected_when_content_differs() {
        let root = sandbox("folder-diff");
        let (folder, evidence, plan) = skip_existing_folder_plan(&root);
        std::fs::write(evidence.join("x.txt"), b"changed").unwrap();
        let mut report = VerificationReport {
            skips: plan.skips.clone(),
            ..VerificationReport::default()
        };
        recycle(
            &mut report,
            RecycleOptions {
                allow_skip: true,
                all_drives_connected: true,
            },
            &[],
        );
        assert!(folder.exists());
        assert!(report.folders[0].reason.contains("内容が一致しない"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn skip_existing_is_protected_when_zip_disappeared() {
        let root = sandbox("zip-gone");
        let (folder, zip, plan) = skip_existing_plan(&root);
        std::fs::remove_file(&zip).unwrap();
        let mut report = VerificationReport {
            skips: plan.skips.clone(),
            ..VerificationReport::default()
        };
        recycle(
            &mut report,
            RecycleOptions {
                allow_skip: true,
                all_drives_connected: true,
            },
            &[],
        );
        assert!(folder.exists());
        assert_eq!(report.folders[0].status, Status::ExistingSkipped);
        assert!(report.folders[0].reason.contains("既存のZIPが見つからない"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn skip_existing_is_protected_when_a_drive_was_missing() {
        let root = sandbox("zip-offline");
        let (folder, _, plan) = skip_existing_plan(&root);
        let mut report = VerificationReport {
            skips: plan.skips.clone(),
            ..VerificationReport::default()
        };
        recycle(
            &mut report,
            RecycleOptions {
                allow_skip: true,
                all_drives_connected: false,
            },
            &[],
        );
        assert!(folder.exists());
        assert_eq!(report.folders[0].status, Status::ExistingSkipped);
        assert!(report.folders[0].reason.contains("未接続"));
        let _ = std::fs::remove_dir_all(&root);
    }
    /// Mirrors the Quint model's `moveRequiresNoFailure`: a failed copy anywhere
    /// under the skipped folder blocks the recycle move.
    #[test]
    fn skip_existing_is_protected_when_a_copy_failed() {
        let root = sandbox("zip-copy-failed");
        let (folder, _, plan) = skip_existing_plan(&root);
        let failed = folder.join("partial.txt");
        let mut report = VerificationReport {
            skips: plan.skips.clone(),
            ..VerificationReport::default()
        };
        recycle(
            &mut report,
            RecycleOptions {
                allow_skip: true,
                all_drives_connected: true,
            },
            &[failed],
        );
        assert!(folder.exists());
        assert_eq!(report.folders[0].status, Status::ExistingSkipped);
        assert!(report.folders[0].reason.contains("コピーに失敗"));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Mirrors the Quint model's `moveJustified`: every destination must hold an
    /// identical copy, so one differing drive keeps the whole folder protected.
    #[test]
    fn skip_existing_is_protected_when_one_drive_differs() {
        let root = sandbox("zip-two-drives");
        let folder = root.join("src").join("ABC");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("x.txt"), b"x").unwrap();
        let dest_a = root.join("dest-a");
        let dest_b = root.join("dest-b");
        std::fs::create_dir_all(&dest_a).unwrap();
        std::fs::create_dir_all(&dest_b).unwrap();
        write_zip(&dest_a.join("ABC.zip"), &[("ABC/x.txt", b"x")]);
        write_zip(&dest_b.join("ABC.zip"), &[("ABC/x.txt", b"different")]);
        let plan = crate::engine::build_plan_with(
            std::slice::from_ref(&folder),
            &[dest_a, dest_b],
            crate::engine::PlanOptions {
                skip_if_exists: true,
            },
        )
        .unwrap();
        assert_eq!(plan.skips.len(), 2);
        let mut report = VerificationReport {
            skips: plan.skips.clone(),
            ..VerificationReport::default()
        };
        recycle(
            &mut report,
            RecycleOptions {
                allow_skip: true,
                all_drives_connected: true,
            },
            &[],
        );
        assert!(folder.exists(), "1 ドライブでも内容が違えば移動しない");
        assert_eq!(report.folders[0].status, Status::ExistingSkipped);
        assert!(report.folders[0].reason.contains("内容が一致しない"));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Mirrors the Quint model's `moveRequiresVerifiedNotChanged`: a destination
    /// edited after verification must not be recycled.
    #[test]
    fn verified_file_is_not_moved_when_the_destination_changed() {
        let root = sandbox("changed-after-verify");
        let source = root.join("a.txt");
        std::fs::write(&source, b"payload").unwrap();
        let dest = root.join("a.txt.copy");
        std::fs::copy(&source, &dest).unwrap();
        let mut report = verify(&[source.clone()], &[(source.clone(), dest.clone())]);
        assert_eq!(report.files[0].status, Status::Verified);
        std::fs::write(&dest, b"payload changed").unwrap();
        recycle(&mut report, RecycleOptions::default(), &[]);
        assert!(source.exists());
        assert_eq!(report.files[0].status, Status::Changed);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Mirrors the Quint model's "unreadable evidence" path: a corrupt ZIP is
    /// not treated as an identical copy.
    #[test]
    fn skip_existing_is_protected_when_the_zip_cannot_be_read() {
        let root = sandbox("zip-corrupt");
        let (folder, zip, plan) = skip_existing_plan(&root);
        std::fs::write(&zip, b"not a zip").unwrap();
        let mut report = VerificationReport {
            skips: plan.skips.clone(),
            ..VerificationReport::default()
        };
        recycle(
            &mut report,
            RecycleOptions {
                allow_skip: true,
                all_drives_connected: true,
            },
            &[],
        );
        assert!(folder.exists());
        assert_eq!(report.folders[0].status, Status::ExistingSkipped);
        assert!(report.folders[0].reason.contains("比較できない"));
        let _ = std::fs::remove_dir_all(&root);
    }
}