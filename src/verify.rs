//! Verification of copied data and the optional move to the recycle bin.

use crate::engine::{ExtractedZip, Plan};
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
    pub actions: Vec<String>,
    pub status: Status,
    pub reason: String,
    /// ZIP archive this file came from, when extraction was enabled.
    pub origin: Option<PathBuf>,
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
        self.files
            .iter()
            .all(|f| matches!(f.status, Status::Verified | Status::Moved))
            && self.folders.iter().all(|f| f.status == Status::Verified)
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
        actions: Vec::new(),
        status: Status::Verified,
        reason: String::new(),
        origin: None,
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

    let mut failure: Option<(Status, String)> = None;
    for (index, dest) in destinations.iter().enumerate() {
        let dest_meta = match std::fs::metadata(long(dest)) {
            Ok(meta) => meta,
            Err(_) => {
                failure = Some((
                    Status::Mismatch,
                    format!("コピー先が見つかりません: {}", dest.display()),
                ));
                continue;
            }
        };
        if !dest_meta.is_file() {
            failure = Some((
                Status::Mismatch,
                format!("コピー先がファイルではありません: {}", dest.display()),
            ));
            continue;
        }
        if dest_meta.len() != result.size {
            failure = Some((
                Status::Mismatch,
                format!("サイズ不一致 (元/先): {}/{}", result.size, dest_meta.len()),
            ));
            continue;
        }
        match sha256_file(dest) {
            Ok(hash) => {
                result.destination_hashes[index] = hash.sha256.clone();
                if hash.sha256 != result.source_hash {
                    failure = Some((
                        Status::Mismatch,
                        format!(
                            "SHA256 不一致: {} の内容が元データと異なります",
                            dest.display()
                        ),
                    ));
                } else {
                    result.actions.push(format!("検証済み: {}", dest.display()));
                }
            }
            Err(error) => {
                failure = Some((
                    Status::Protected,
                    format!("コピー先を読み取れません: {} ({error})", dest.display()),
                ));
            }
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

/// Roll up the files that came out of one expanded ZIP archive.
fn verify_zip_folder(zip: &Path, files: &[FileResult]) -> FolderResult {
    let children: Vec<&FileResult> = files
        .iter()
        .filter(|file| file.origin.as_deref() == Some(zip))
        .collect();
    if children.is_empty() {
        return FolderResult {
            source: zip.to_path_buf(),
            status: Status::Verified,
            reason: "ZIP 内にコピー対象がありません".to_string(),
        };
    }
    let verified = children
        .iter()
        .filter(|file| file.status == Status::Verified)
        .count();
    let status = if verified == children.len() {
        Status::Verified
    } else if children.iter().any(|file| file.status == Status::Protected) {
        Status::Protected
    } else {
        Status::Mismatch
    };
    FolderResult {
        source: zip.to_path_buf(),
        status,
        reason: if status == Status::Verified {
            format!("ZIP 内のファイル {} 件を検証しました", children.len())
        } else {
            format!(
                "ZIP 内のファイルが一致しません ({verified}/{})",
                children.len()
            )
        },
    }
}

/// Verify every file that was written, without ZIP extraction.
pub fn verify(sources: &[PathBuf], written: &[(PathBuf, PathBuf)]) -> VerificationReport {
    verify_with_extracted(sources, written, &[])
}

/// Like [`verify`], tagging files that came out of expanded ZIP archives.
pub fn verify_with_extracted(
    sources: &[PathBuf],
    written: &[(PathBuf, PathBuf)],
    extracted: &[ExtractedZip],
) -> VerificationReport {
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
    for file in &mut files {
        file.origin = origin_for(&file.source, extracted);
    }
    files.sort_by(|a, b| a.source.cmp(&b.source));
    let folders = sources
        .iter()
        .filter_map(|source| {
            if extracted.iter().any(|entry| entry.zip == *source) {
                Some(verify_zip_folder(source, &files))
            } else if source.is_dir() {
                Some(verify_folder(source, &files))
            } else {
                None
            }
        })
        .collect();
    let verified_total = files
        .iter()
        .filter(|f| f.status == Status::Verified)
        .count();
    VerificationReport {
        files,
        folders,
        log_path: None,
        verified_total,
    }
}

fn origin_for(source: &Path, extracted: &[ExtractedZip]) -> Option<PathBuf> {
    extracted
        .iter()
        .find(|entry| source.starts_with(crate::pathutil::display(&entry.staged_root)))
        .map(|entry| entry.zip.clone())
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
        if let Some(origin) = &file.origin {
            let _ = writeln!(out, "  展開元: {}", origin.display());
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

/// Re-check a result right before moving it and then send it to the recycle
/// bin. Destinations that changed since verification are reported as Changed.
/// Files that came out of expanded ZIP archives are skipped here; the archive
/// itself is moved by [`move_verified_with_extracted`].
pub fn move_verified_to_recycle_bin(report: &mut VerificationReport) {
    move_verified_with_extracted(report, &[]);
}

fn destinations_unchanged(result: &FileResult) -> bool {
    !result.destinations.is_empty()
        && result
            .destinations
            .iter()
            .zip(result.destination_hashes.iter())
            .all(|(dest, expected)| {
                !expected.is_empty()
                    && sha256_file(dest)
                        .map(|hash| hash.sha256 == *expected)
                        .unwrap_or(false)
            })
}

fn mark_changed(result: &mut FileResult) {
    result.status = Status::Changed;
    result.reason = "検証後にコピー先が変更されたため、移動しませんでした".to_string();
    result.actions.push("変更: 再検証で不一致".to_string());
}

fn move_one(result: &mut FileResult) {
    match crate::recycle::move_to_recycle_bin(&result.source) {
        Ok(()) => {
            result.status = Status::Moved;
            result
                .actions
                .push(format!("ごみ箱へ移動: {}", result.source.display()));
        }
        Err(error) => {
            result.status = Status::MoveFailed;
            result.reason = format!("ごみ箱へ移動できません: {error}");
            result
                .actions
                .push(format!("移動失敗: {} ({error})", result.source.display()));
        }
    }
}

/// Move verified sources to the recycle bin, handling expanded ZIP archives:
/// the archive is moved once after every file it contained verified, and its
/// files are reported as moved instead of being trashed one by one.
pub fn move_verified_with_extracted(report: &mut VerificationReport, extracted: &[ExtractedZip]) {
    for staged in extracted {
        let indices: Vec<usize> = report
            .files
            .iter()
            .enumerate()
            .filter(|(_, file)| file.origin.as_ref() == Some(&staged.zip))
            .map(|(index, _)| index)
            .collect();
        if indices.is_empty() {
            continue;
        }
        if !indices
            .iter()
            .all(|index| report.files[*index].status == Status::Verified)
        {
            continue;
        }
        if !indices
            .iter()
            .all(|index| destinations_unchanged(&report.files[*index]))
        {
            for index in indices {
                mark_changed(&mut report.files[index]);
            }
            continue;
        }
        match crate::recycle::move_to_recycle_bin(&staged.zip) {
            Ok(()) => {
                for index in indices {
                    let file = &mut report.files[index];
                    file.status = Status::Moved;
                    file.actions
                        .push(format!("ZIP をごみ箱へ移動: {}", staged.zip.display()));
                }
            }
            Err(error) => {
                for index in indices {
                    let file = &mut report.files[index];
                    file.status = Status::MoveFailed;
                    file.reason = format!("ZIP をごみ箱へ移動できません: {error}");
                    file.actions
                        .push(format!("移動失敗: {} ({error})", staged.zip.display()));
                }
            }
        }
    }

    for result in report.files.iter_mut() {
        if result.origin.is_some() || result.status != Status::Verified {
            continue;
        }
        if !destinations_unchanged(result) {
            mark_changed(result);
            continue;
        }
        move_one(result);
    }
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
}
