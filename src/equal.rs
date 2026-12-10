//! Content comparison for folders that were left out of a drive because the
//! destination already had a same-named folder or ZIP file.
//!
//! The skip decision itself is name-only. Before such a source is moved to the
//! Recycle Bin, the caller proves that the destination already holds the same
//! data: every relative file path, every size and every SHA-256 must match.
//! Empty directories are not compared; a ZIP cannot represent them reliably.

use crate::engine::{ExistingSkip, SkipKind};
use crate::hash::{sha256_file, sha256_reader};
use crate::pathutil::long;
use anyhow::{Context, Result};
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::fs::File;
use std::path::{Component, Path, PathBuf};

/// relative path (lowercase, `\`) -> (size, sha256)
type Files = BTreeMap<String, (u64, String)>;

/// True when the skipped source folder and the evidence at the destination
/// (folder or ZIP) hold exactly the same files.
pub fn same_content(skip: &ExistingSkip) -> Result<bool> {
    match skip.kind {
        SkipKind::Folder => same_as_folder(&skip.source, &skip.evidence),
        SkipKind::Zip => same_as_zip(&skip.source, &skip.evidence),
    }
}

fn same_as_folder(source: &Path, dest: &Path) -> Result<bool> {
    Ok(files_of(source)? == files_of(dest)?)
}

/// All regular files under `root`, hashed in parallel.
fn files_of(root: &Path) -> Result<Files> {
    let mut paths: Vec<(String, PathBuf)> = Vec::new();
    collect(root, "", &mut paths)?;

    let hashed: Vec<Result<(String, (u64, String))>> = paths
        .par_iter()
        .map(|(rel, path)| {
            let hash = sha256_file(path).with_context(|| format!("hash {}", path.display()))?;
            Ok((rel.clone(), (hash.bytes, hash.sha256)))
        })
        .collect();

    let mut files = Files::new();
    for item in hashed {
        let (rel, value) = item?;
        files.insert(rel, value);
    }
    Ok(files)
}

fn collect(dir: &Path, prefix: &str, out: &mut Vec<(String, PathBuf)>) -> Result<()> {
    let read =
        std::fs::read_dir(long(dir)).with_context(|| format!("read folder {}", dir.display()))?;
    for entry in read {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let key = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}\\{name}")
        };
        let meta = std::fs::symlink_metadata(long(&path))?;
        if meta.file_type().is_symlink() || crate::engine::is_reparse_point(&meta) {
            // The copy engine does not follow these either, so they are not
            // part of the comparison.
            continue;
        }
        if meta.is_dir() {
            collect(&path, &key, out)?;
        } else if meta.is_file() {
            out.push((key.to_lowercase(), path));
        }
    }
    Ok(())
}

fn same_as_zip(source: &Path, zip_path: &Path) -> Result<bool> {
    let file =
        File::open(long(zip_path)).with_context(|| format!("open {}", zip_path.display()))?;
    let mut archive =
        zip::ZipArchive::new(file).with_context(|| format!("read zip {}", zip_path.display()))?;

    let left = files_of(source)?;

    // A ZIP made from this folder usually contains a top-level `ABC/` entry.
    // Only strip it when every entry agrees and the name matches the source.
    let strip = common_top_folder(&mut archive, source);

    // relative path -> (size, index)
    let mut archived: BTreeMap<String, (u64, usize)> = BTreeMap::new();
    for index in 0..archive.len() {
        let entry = archive.by_index(index)?;
        if entry.is_dir() {
            continue;
        }
        let Some(path) = entry.enclosed_name() else {
            continue;
        };
        let key = strip_top(&path, strip.as_deref());
        if key.is_empty() {
            continue;
        }
        archived.insert(key, (entry.size(), index));
    }

    if archived.len() != left.len() {
        return Ok(false);
    }

    for (key, (want_size, want_hash)) in &left {
        let Some(&(size, index)) = archived.get(key) else {
            return Ok(false);
        };
        if size != *want_size {
            return Ok(false);
        }
        let mut entry = archive.by_index(index)?;
        let hash = sha256_reader(&mut entry).with_context(|| format!("hash zip entry {key}"))?;
        if hash.sha256 != *want_hash {
            return Ok(false);
        }
    }
    Ok(true)
}

fn common_top_folder(archive: &mut zip::ZipArchive<File>, source: &Path) -> Option<String> {
    let expected = source.file_name()?.to_string_lossy().to_lowercase();
    let mut found: Option<String> = None;
    for index in 0..archive.len() {
        let entry = match archive.by_index(index) {
            Ok(entry) => entry,
            Err(_) => return None,
        };
        let Some(path) = entry.enclosed_name() else {
            return None;
        };
        let first = path.components().find_map(|component| match component {
            Component::Normal(name) => Some(name.to_string_lossy().to_lowercase()),
            _ => None,
        })?;
        match &found {
            None => found = Some(first),
            Some(current) if *current == first => {}
            Some(_) => return None,
        }
    }
    found.filter(|name| *name == expected)
}

fn strip_top(path: &Path, strip: Option<&str>) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut skip_first = strip.is_some();
    for component in path.components() {
        let Component::Normal(name) = component else {
            continue;
        };
        if skip_first {
            skip_first = false;
            continue;
        }
        parts.push(name.to_string_lossy().to_string());
    }
    parts.join("\\").to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{ExistingSkip, SkipKind};
    use std::io::Write;

    fn sandbox(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("df-equal-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn skip(kind: SkipKind, source: PathBuf, evidence: PathBuf) -> ExistingSkip {
        ExistingSkip {
            source,
            dest: evidence.clone(),
            root: evidence.parent().unwrap().to_path_buf(),
            kind,
            evidence,
            evidence_stamp: (0, 0),
            source_mtime: 0,
        }
    }

    fn folder_pair(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let root = sandbox(name);
        let source = root.join("ABC");
        std::fs::create_dir_all(source.join("Sub")).unwrap();
        std::fs::write(source.join("a.txt"), b"hello").unwrap();
        std::fs::write(source.join("Sub").join("b.bin"), b"world").unwrap();
        let dest = root.join("dest");
        (root, source, dest)
    }

    #[test]
    fn identical_folder_matches() {
        let (root, source, dest) = folder_pair("same");
        std::fs::create_dir_all(dest.join("ABC").join("Sub")).unwrap();
        std::fs::write(dest.join("ABC").join("a.txt"), b"hello").unwrap();
        std::fs::write(dest.join("ABC").join("Sub").join("b.bin"), b"world").unwrap();
        let s = skip(SkipKind::Folder, source, dest.join("ABC"));
        assert!(same_content(&s).unwrap());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn different_bytes_or_extra_files_do_not_match() {
        let (root, source, dest) = folder_pair("diff");
        std::fs::create_dir_all(dest.join("ABC").join("Sub")).unwrap();
        std::fs::write(dest.join("ABC").join("a.txt"), b"HELLO").unwrap();
        std::fs::write(dest.join("ABC").join("Sub").join("b.bin"), b"world").unwrap();
        let s = skip(SkipKind::Folder, source.clone(), dest.join("ABC"));
        assert!(!same_content(&s).unwrap());

        std::fs::write(dest.join("ABC").join("a.txt"), b"hello").unwrap();
        std::fs::write(dest.join("ABC").join("extra.txt"), b"x").unwrap();
        assert!(!same_content(&s).unwrap());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn zip_with_matching_entries_matches_and_case_is_ignored() {
        let (root, source, dest) = folder_pair("zip");
        let zip_path = dest.join("ABC.zip");
        std::fs::create_dir_all(&dest).unwrap();
        let file = File::create(&zip_path).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        let options: zip::write::SimpleFileOptions = Default::default();
        writer.start_file("ABC/a.txt", options).unwrap();
        writer.write_all(b"hello").unwrap();
        writer.start_file("ABC/SUB/B.BIN", options).unwrap();
        writer.write_all(b"world").unwrap();
        writer.finish().unwrap();

        let s = skip(SkipKind::Zip, source, zip_path.clone());
        assert!(same_content(&s).unwrap());

        // Truncated content must not match.
        std::fs::remove_file(&zip_path).unwrap();
        let file = File::create(&zip_path).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        writer.start_file("ABC/a.txt", options).unwrap();
        writer.write_all(b"hell").unwrap();
        writer.start_file("ABC/Sub/b.bin", options).unwrap();
        writer.write_all(b"world").unwrap();
        writer.finish().unwrap();
        assert!(!same_content(&s).unwrap());
        let _ = std::fs::remove_dir_all(&root);
    }
}
