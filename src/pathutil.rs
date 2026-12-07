//! Windows path helpers: extended-length path normalisation.
//!
//! Windows limits MAX_PATH (260 chars) for most Win32 file APIs unless the path
//! is prefixed with `\\?\`. Rust's `std::fs` passes paths through unmodified, so
//! every file operation in this crate goes through [`long`] to make sure deep
//! directory trees work.

use std::path::{Path, PathBuf};

/// Return an absolute path in extended-length (`\\?\`) form.
pub fn long(path: &Path) -> PathBuf {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        match std::env::current_dir() {
            Ok(cwd) => cwd.join(path),
            Err(_) => path.to_path_buf(),
        }
    };

    let text = abs.to_string_lossy();
    if text.starts_with(r"\\?\") {
        return abs;
    }
    if let Some(rest) = text.strip_prefix(r"\\") {
        return PathBuf::from(format!(r"\\?\UNC\{rest}"));
    }
    PathBuf::from(format!(r"\\?\{text}"))
}

/// Convert an extended-length path back to the user-facing form.
pub fn display(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        return PathBuf::from(rest);
    }
    path.to_path_buf()
}

/// Normalise a user supplied relative folder path ("Main\AV", "\Main\AV", ...).
///
/// Returns the components that should be appended to a drive root. Empty
/// components and `.` are dropped; `..` is rejected (None) so a preset can never
/// escape its drive root.
pub fn relative_components(raw: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for part in raw.split(['\\', '/']) {
        let part = part.trim();
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return None;
        }
        if part.contains(':') {
            return None;
        }
        // Reject characters that are invalid in Windows file names.
        if part
            .chars()
            .any(|c| matches!(c, '<' | '>' | '"' | '|' | '?' | '*'))
        {
            return None;
        }
        out.push(part.to_string());
    }
    Some(out)
}

/// Join a drive root ("E:") and a relative folder path into a single path.
pub fn drive_root(letter: char) -> PathBuf {
    PathBuf::from(format!("{}:\\", letter.to_ascii_uppercase()))
}

/// True when a drive letter is currently attached and usable.
pub fn drive_available(letter: char) -> bool {
    let root = drive_root(letter);
    let root = long(&root);
    std::fs::metadata(&root).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_prefixes_absolute_paths() {
        let p = long(Path::new(r"C:\Windows"));
        assert_eq!(p.to_string_lossy(), r"\\?\C:\Windows");
    }

    #[test]
    fn long_is_idempotent() {
        let once = long(Path::new(r"C:\Windows"));
        let twice = long(&once);
        assert_eq!(once, twice);
    }

    #[test]
    fn long_handles_unc() {
        let p = long(Path::new(r"\\server\share\dir"));
        assert_eq!(p.to_string_lossy(), r"\\?\UNC\server\share\dir");
    }

    #[test]
    fn display_strips_prefix() {
        let p = PathBuf::from(r"\\?\C:\Windows");
        assert_eq!(display(&p).to_string_lossy(), r"C:\Windows");
    }

    #[test]
    fn relative_components_normalises() {
        assert_eq!(
            relative_components(r"\Main\AV\"),
            Some(vec!["Main".to_string(), "AV".to_string()])
        );
        assert_eq!(relative_components(""), Some(vec![]));
        assert_eq!(
            relative_components("Main/AV"),
            Some(vec!["Main".to_string(), "AV".to_string()])
        );
    }

    #[test]
    fn relative_components_rejects_escape() {
        assert_eq!(relative_components(r"..\..\Windows"), None);
        assert_eq!(relative_components(r"C:\Windows"), None);
        assert_eq!(relative_components("a*b"), None);
    }
}
