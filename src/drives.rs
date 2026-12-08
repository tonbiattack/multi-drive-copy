//! Drive discovery for the destination picker.
//!
//! Presets keep storing plain letters, so the set of destinations is decided in
//! the settings window: the UI reads the drives Windows reports right now and
//! lets the user tick any of them (A: through Z:).

use windows::core::HSTRING;
use windows::Win32::Storage::FileSystem::{GetLogicalDrives, GetVolumeInformationW};

/// Drive letters currently present on this machine, ordered A..Z.
pub fn available() -> Vec<char> {
    // Bit 0 is A:, bit 25 is Z:. The API returns zero when it fails.
    let mask = unsafe { GetLogicalDrives() };
    (b'A'..=b'Z')
        .filter(|letter| mask & (1u32 << (letter - b'A')) != 0)
        .map(char::from)
        .collect()
}

/// True when `letter` is present right now.
pub fn exists(letter: char) -> bool {
    available()
        .iter()
        .any(|present| present.eq_ignore_ascii_case(&letter))
}

/// `"E:"` style label for one letter.
pub fn label(letter: char) -> String {
    format!("{}:", letter.to_ascii_uppercase())
}

/// Volume label of a present drive, trimmed. `None` when Windows has none.
pub fn volume_label(letter: char) -> Option<String> {
    let root = HSTRING::from(format!("{}:\\", letter.to_ascii_uppercase()));
    let mut buffer = [0u16; 32];
    let mut serial = 0u32;
    let mut max_len = 0u32;
    let mut flags = 0u32;
    let mut fs = [0u16; 8];
    let ok = unsafe {
        GetVolumeInformationW(
            &root,
            Some(&mut buffer),
            Some(&mut serial),
            Some(&mut max_len),
            Some(&mut flags),
            Some(&mut fs),
        )
    };
    if ok.is_err() {
        return None;
    }
    let len = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
    let name = String::from_utf16_lossy(&buffer[..len]);
    let name = name.trim().to_string();
    if name.is_empty() || name.eq_ignore_ascii_case(&label(letter)) {
        None
    } else {
        Some(name)
    }
}

/// `"E: F: G:"` style label for a selection.
pub fn list_label(letters: &[char]) -> String {
    letters
        .iter()
        .map(|letter| label(*letter))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_the_system_drive() {
        let found = available();
        assert!(!found.is_empty(), "at least C: must be present");
        assert!(found.contains(&'C'));
    }

    #[test]
    fn labels_are_readable() {
        assert_eq!(label('e'), "E:");
        assert_eq!(list_label(&['E', 'F']), "E: F:");
        assert_eq!(list_label(&[]), "");
    }

    #[test]
    fn exists_agrees_with_available() {
        for letter in available() {
            assert!(exists(letter));
        }
    }
}
