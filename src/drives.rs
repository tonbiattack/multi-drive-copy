//! Drive discovery for the destination picker.
//!
//! Presets keep storing plain letters, so the set of destinations is decided in
//! the settings window: the UI reads the drives Windows reports right now and
//! lets the user tick any of them (A: through Z:).

use windows::Win32::Storage::FileSystem::GetLogicalDrives;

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
