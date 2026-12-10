//! `presets.json` compatibility: the Rust build reads and writes exactly the
//! same file as the PowerShell 1.x app so existing presets keep working.
//!
//! Shape (written by `Save-PresetSettings` in MultiDriveCopy.Core.ps1):
//!
//! ```json
//! {
//!   "presets": [
//!     { "name": "AV", "path": "Main\\AV", "drives": ["E", "F", "G"], "recycle": true }
//!   ],
//!   "lastSelectedPreset": "AV",
//!   "defaultPreset": "AV"
//! }
//! ```

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Drive letters used when a preset does not record its own selection.
pub const DEFAULT_DRIVES: [char; 3] = ['E', 'F', 'G'];

/// One saved destination pattern.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    /// Folder appended to each drive root. May be empty (drive root itself).
    #[serde(default)]
    pub path: String,
    /// Drive letters (single uppercase characters). Missing means E/F/G.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drives: Vec<String>,
    /// Move verified sources to the Recycle Bin after a successful copy.
    #[serde(default, skip_serializing_if = "is_false")]
    pub recycle: bool,
    /// Skip a folder on a drive when the destination already has a same-named
    /// folder or ZIP file.
    #[serde(
        default,
        skip_serializing_if = "is_false",
        rename = "skipIfExists",
        alias = "skipIfZip"
    )]
    pub skip_if_exists: bool,
    /// Move the source to the Recycle Bin even when a drive was satisfied by an
    /// existing folder or ZIP. Requires [`Preset::skip_if_exists`].
    #[serde(
        default,
        skip_serializing_if = "is_false",
        rename = "recycleOnSkip",
        alias = "recycleOnZipSkip"
    )]
    pub recycle_on_skip: bool,
}

impl Default for Preset {
    fn default() -> Self {
        Preset {
            name: String::new(),
            path: String::new(),
            drives: Vec::new(),
            recycle: false,
            skip_if_exists: false,
            recycle_on_skip: false,
        }
    }
}

fn is_false(value: &bool) -> bool {
    !*value
}

impl Preset {
    /// Effective drive letters for this preset.
    pub fn drive_letters(&self) -> Vec<char> {
        let mut letters: Vec<char> = self
            .drives
            .iter()
            .filter_map(|entry| entry.trim().chars().next())
            .filter(|c| c.is_ascii_alphabetic())
            .map(|c| c.to_ascii_uppercase())
            .collect();
        letters.sort_unstable();
        letters.dedup();
        if letters.is_empty() {
            DEFAULT_DRIVES.to_vec()
        } else {
            letters
        }
    }

    /// Human readable relative folder ("Main\AV" or "(drive root)").
    pub fn relative_display(&self) -> String {
        let trimmed = self.path.trim_matches(['\\', '/']);
        if trimmed.is_empty() {
            "(ドライブ直下)".to_string()
        } else {
            trimmed.replace('/', "\\")
        }
    }
}

/// Contents of `%APPDATA%\MultiDriveCopy\presets.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub presets: Vec<Preset>,
    #[serde(default, rename = "lastSelectedPreset")]
    pub last_selected_preset: String,
    /// Default preset: a plain "Send To" run uses it without opening the form.
    #[serde(
        default,
        skip_serializing_if = "String::is_empty",
        rename = "defaultPreset"
    )]
    pub default_preset: String,
    /// UI color scheme. `None` follows the Windows theme.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dark_mode: Option<bool>,
}

impl Settings {
    pub fn preset(&self, name: &str) -> Option<&Preset> {
        self.presets.iter().find(|preset| preset.name == name)
    }

    pub fn contains(&self, name: &str) -> bool {
        self.preset(name).is_some()
    }

    /// Drop a stale default (the preset was deleted outside the app).
    pub fn prune_default(&mut self) -> bool {
        if !self.default_preset.is_empty() && !self.contains(&self.default_preset) {
            self.default_preset.clear();
            return true;
        }
        false
    }

    pub fn upsert(&mut self, preset: Preset) {
        match self
            .presets
            .iter_mut()
            .find(|existing| existing.name == preset.name)
        {
            Some(existing) => *existing = preset,
            None => self.presets.push(preset),
        }
    }

    pub fn remove(&mut self, name: &str) -> bool {
        let before = self.presets.len();
        self.presets.retain(|preset| preset.name != name);
        let removed = self.presets.len() != before;
        if removed && self.default_preset == name {
            self.default_preset.clear();
        }
        if removed && self.last_selected_preset == name {
            self.last_selected_preset.clear();
        }
        removed
    }

    /// Load from `%APPDATA%\MultiDriveCopy\presets.json`.
    pub fn load_default() -> Result<Settings> {
        load(&settings_path())
    }

    /// Save to `%APPDATA%\MultiDriveCopy\presets.json`.
    pub fn save_default(&self) -> Result<()> {
        save(&settings_path(), self)
    }
}

/// `%APPDATA%\MultiDriveCopy`
pub fn app_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("MultiDriveCopy")
}

/// `%APPDATA%\MultiDriveCopy\presets.json`
pub fn settings_path() -> PathBuf {
    app_dir().join("presets.json")
}

/// Human-friendly form of [`settings_path`] for the settings screen. The
/// absolute path is long and contains the account name, so show it relative to
/// `%APPDATA%` when possible.
pub fn settings_display() -> String {
    display_path(&settings_path(), std::env::var_os("APPDATA"))
}

fn display_path(path: &Path, appdata: Option<std::ffi::OsString>) -> String {
    let Some(appdata) = appdata else {
        return path.display().to_string();
    };
    match path.strip_prefix(Path::new(&appdata)) {
        Ok(relative) => format!("%APPDATA%\\{}", relative.display()),
        Err(_) => path.display().to_string(),
    }
}

/// `%APPDATA%\MultiDriveCopy\logs`
pub fn log_dir() -> PathBuf {
    app_dir().join("logs")
}

/// Read the settings file. A missing file yields empty settings; malformed JSON
/// is an error so the user is not silently left without their presets.
pub fn load(path: &Path) -> Result<Settings> {
    if !path.exists() {
        return Ok(Settings::default());
    }
    let text = std::fs::read(path).with_context(|| format!("read {}", path.display()))?;
    // Tolerate a UTF-8 BOM (older editors and PowerShell 5.1 like to add one).
    let text = text.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&text);
    let settings: Settings =
        serde_json::from_slice(text).with_context(|| format!("parse {}", path.display()))?;
    Ok(settings)
}

/// Write the settings file atomically as UTF-8 without BOM, matching 1.x.
pub fn save(path: &Path, settings: &Settings) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    let mut json = serde_json::to_string_pretty(settings)?;
    json.push('\n');
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, json.as_bytes()).with_context(|| format!("write {}", temp.display()))?;
    std::fs::rename(&temp, path).with_context(|| format!("rename {}", temp.display()))?;
    Ok(())
}

/// Which screen a launch should show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupMode {
    /// Run this preset immediately.
    Preset(String),
    /// Open the settings window.
    Settings,
}

/// Same priority order as `Resolve-StartupMode` in MultiDriveCopy.Core.ps1:
/// explicit `--preset` > settings switches > default preset (with sources) >
/// settings.
pub fn resolve_startup_mode(
    explicit_preset: Option<&str>,
    open_settings: bool,
    source_list: bool,
    source_count: usize,
    settings: &Settings,
) -> StartupMode {
    if let Some(name) = explicit_preset.filter(|name| !name.trim().is_empty()) {
        return StartupMode::Preset(name.trim().to_string());
    }
    if open_settings || source_list {
        return StartupMode::Settings;
    }
    if source_count > 0
        && !settings.default_preset.is_empty()
        && settings.contains(&settings.default_preset)
    {
        return StartupMode::Preset(settings.default_preset.clone());
    }
    StartupMode::Settings
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("mdc-config-{name}-{}.json", std::process::id()))
    }

    #[test]
    fn round_trips_settings_like_powershell() {
        let path = temp_path("roundtrip");
        let mut settings = Settings::default();
        settings.presets.push(Preset {
            name: "AV".into(),
            path: r"Main\AV".into(),
            drives: vec!["E".into(), "F".into(), "G".into()],
            recycle: true,
            ..Preset::default()
        });
        settings.presets.push(Preset {
            name: "既定 (Backup)".into(),
            path: "Backup".into(),
            drives: vec![],
            recycle: false,
            ..Preset::default()
        });
        settings.last_selected_preset = "AV".into();
        settings.default_preset = "AV".into();
        save(&path, &settings).unwrap();

        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"lastSelectedPreset\""));
        assert!(text.contains("\"defaultPreset\""));
        assert!(
            !text.contains("\"recycle\": false"),
            "recycle=false must be omitted"
        );
        assert!(text.contains("\"recycle\": true"));
        assert!(
            !text.contains("\"drives\": []"),
            "empty drives must be omitted"
        );
        assert!(!text.starts_with('\u{feff}'));

        let loaded = load(&path).unwrap();
        assert_eq!(loaded, settings);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn missing_file_yields_empty_settings() {
        let path = temp_path("missing");
        let _ = std::fs::remove_file(&path);
        assert_eq!(load(&path).unwrap(), Settings::default());
    }

    #[test]
    fn reads_file_written_by_powershell() {
        let path = temp_path("ps1");
        let json = r#"{
  "presets": [
    {
      "name": "AV",
      "path": "Main\\AV",
      "drives": ["E", "F", "G"],
      "recycle": true
    }
  ],
  "lastSelectedPreset": "AV",
  "defaultPreset": "AV"
}"#;
        std::fs::write(&path, json).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded.presets.len(), 1);
        assert_eq!(loaded.default_preset, "AV");
        assert_eq!(loaded.presets[0].drive_letters(), vec!['E', 'F', 'G']);
        assert!(loaded.presets[0].recycle);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn default_drives_apply_when_missing() {
        let preset = Preset {
            name: "x".into(),
            path: String::new(),
            drives: vec![],
            recycle: false,
            ..Preset::default()
        };
        assert_eq!(preset.drive_letters(), vec!['E', 'F', 'G']);
        assert_eq!(preset.relative_display(), "(ドライブ直下)");
    }

    #[test]
    fn settings_display_uses_appdata_placeholder() {
        let path = Path::new(r"C:\Users\someone\AppData\Roaming\MultiDriveCopy\presets.json");
        let appdata = Some(r"C:\Users\someone\AppData\Roaming".into());
        assert_eq!(
            display_path(path, appdata),
            r"%APPDATA%\MultiDriveCopy\presets.json"
        );
        assert_eq!(
            display_path(Path::new(r"D:\other\presets.json"), None),
            r"D:\other\presets.json"
        );
    }

    #[test]
    fn prune_default_clears_unknown_preset() {
        let mut settings = Settings::default();
        settings.default_preset = "gone".into();
        assert!(settings.prune_default());
        assert!(settings.default_preset.is_empty());
    }

    #[test]
    fn dark_mode_is_optional_in_the_file() {
        let text = serde_json::to_string(&Settings::default()).unwrap();
        assert!(!text.contains("dark_mode"));

        let mut settings = Settings::default();
        settings.dark_mode = Some(true);
        let text = serde_json::to_string(&settings).unwrap();
        assert!(text.contains("\"dark_mode\":true"));
        let loaded: Settings = serde_json::from_str(&text).unwrap();
        assert_eq!(loaded.dark_mode, Some(true));
    }
    #[test]
    fn startup_mode_priority() {
        let mut settings = Settings::default();
        settings.default_preset = "D".into();
        settings.presets.push(Preset {
            name: "D".into(),
            path: String::new(),
            drives: vec![],
            recycle: false,
            ..Preset::default()
        });
        assert_eq!(
            resolve_startup_mode(Some("X"), false, false, 2, &settings),
            StartupMode::Preset("X".into())
        );
        assert_eq!(
            resolve_startup_mode(None, true, false, 2, &settings),
            StartupMode::Settings
        );
        assert_eq!(
            resolve_startup_mode(None, false, true, 2, &settings),
            StartupMode::Settings
        );
        assert_eq!(
            resolve_startup_mode(None, false, false, 2, &settings),
            StartupMode::Preset("D".into())
        );
        assert_eq!(
            resolve_startup_mode(None, false, false, 0, &settings),
            StartupMode::Settings
        );
    }
}
