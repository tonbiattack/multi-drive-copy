//! Recycle Bin support (Windows shell `IFileOperation` through the `trash` crate).

use std::path::Path;

/// Move one path to the Recycle Bin so the user can still restore it.
pub fn move_to_recycle_bin(path: &Path) -> anyhow::Result<()> {
    let p = crate::pathutil::long(path);
    trash::delete(&p).map_err(|e| anyhow::anyhow!("{e}"))
}

/// Move several paths in one shell operation.
pub fn move_all_to_recycle_bin(paths: &[std::path::PathBuf]) -> anyhow::Result<()> {
    if paths.is_empty() {
        return Ok(());
    }
    let long_paths: Vec<_> = paths.iter().map(|p| crate::pathutil::long(p)).collect();
    trash::delete_all(&long_paths).map_err(|e| anyhow::anyhow!("{e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn moves_file_to_recycle_bin() {
        let dir = std::env::temp_dir().join("mdc-recycle-test");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("recycled.txt");
        let mut f = std::fs::File::create(&file).unwrap();
        f.write_all(b"bye").unwrap();
        drop(f);
        move_to_recycle_bin(&file).unwrap();
        assert!(!file.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
