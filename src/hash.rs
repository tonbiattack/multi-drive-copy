//! SHA-256 hashing used for copy verification.

use crate::pathutil::long;
use anyhow::{Context, Result};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

/// Result of hashing one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileHash {
    pub sha256: String,
    pub bytes: u64,
}

const BUFFER: usize = 1 << 20;

/// Hash a file in 1 MiB chunks. Reads through the extended-length path so that
/// deeply nested files can be verified too.
pub fn sha256_file(path: &Path) -> Result<FileHash> {
    let p = long(path);
    let file = File::open(&p).with_context(|| format!("open {}", p.display()))?;
    sha256_reader(BufReader::with_capacity(BUFFER, file))
}

/// Hash anything readable with the same buffer size as [`sha256_file`]. Used
/// when comparing a folder with the entries of a ZIP file.
pub fn sha256_reader<R: Read>(mut reader: R) -> Result<FileHash> {
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; BUFFER];
    let mut total: u64 = 0;
    loop {
        let n = reader.read(&mut buf).context("read while hashing")?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total += n as u64;
    }
    let digest = hasher.finalize();
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    Ok(FileHash {
        sha256: hex,
        bytes: total,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn hashes_empty_file() {
        let dir = std::env::temp_dir().join("mdc-hash-test");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("empty.txt");
        File::create(&file).unwrap();
        let h = sha256_file(&file).unwrap();
        assert_eq!(
            h.sha256,
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(h.bytes, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hashes_known_content() {
        let dir = std::env::temp_dir().join("mdc-hash-test2");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("abc.txt");
        let mut f = File::create(&file).unwrap();
        f.write_all(b"abc").unwrap();
        drop(f);
        let h = sha256_file(&file).unwrap();
        assert_eq!(
            h.sha256,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(h.bytes, 3);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
