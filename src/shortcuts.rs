//! "Send To" shortcut creation through the Windows shell (`IShellLinkW`).

use crate::pathutil::long;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
    CoInitializeEx, IPersistFile,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::core::{Interface, PCWSTR};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Initialise COM for this thread, tolerating an already initialised apartment.
fn init_com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    }
}

/// Create (or overwrite) a `.lnk` file pointing at `target` with `arguments`.
pub fn create_shortcut(
    link_path: &Path,
    target: &Path,
    arguments: &str,
    description: &str,
    icon: Option<&Path>,
) -> Result<()> {
    init_com();
    let link_path = long(link_path);
    if let Some(parent) = link_path.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    // Replace any existing shortcut so stale targets/arguments never survive.
    let _ = std::fs::remove_file(&link_path);

    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
            .context("CoCreateInstance(ShellLink)")?;
        let target_w = wide(&target.to_string_lossy());
        link.SetPath(PCWSTR(target_w.as_ptr()))
            .context("IShellLink::SetPath")?;
        if let Some(parent) = target.parent() {
            let dir_w = wide(&parent.to_string_lossy());
            link.SetWorkingDirectory(PCWSTR(dir_w.as_ptr()))
                .context("IShellLink::SetWorkingDirectory")?;
        }
        let args_w = wide(arguments);
        link.SetArguments(PCWSTR(args_w.as_ptr()))
            .context("IShellLink::SetArguments")?;
        let desc_w = wide(description);
        link.SetDescription(PCWSTR(desc_w.as_ptr()))
            .context("IShellLink::SetDescription")?;
        if let Some(icon) = icon {
            let icon_w = wide(&icon.to_string_lossy());
            link.SetIconLocation(PCWSTR(icon_w.as_ptr()), 0)
                .context("IShellLink::SetIconLocation")?;
        }

        let persist: IPersistFile = link.cast().context("cast IPersistFile")?;
        let path_w = wide(&link_path.to_string_lossy());
        persist
            .Save(PCWSTR(path_w.as_ptr()), true)
            .context("IPersistFile::Save")?;
    }
    Ok(())
}

/// `%APPDATA%\Microsoft\Windows\SendTo`
pub fn send_to_dir() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(appdata).join(r"Microsoft\Windows\SendTo"))
}

/// Path of the running executable (falls back to the process image path).
pub fn current_exe() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("mdc.exe"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_shortcut() {
        let dir = std::env::temp_dir().join("mdc-shortcut-test");
        std::fs::create_dir_all(&dir).unwrap();
        let lnk = dir.join("test.lnk");
        make_shortcut(&lnk).unwrap();
        assert!(lnk.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn make_shortcut(lnk: &Path) -> Result<()> {
        let exe = std::env::current_exe().unwrap();
        create_shortcut(lnk, &exe, "--probe", "probe shortcut", None)
    }
}
