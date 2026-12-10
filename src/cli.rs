//! Command line entry points, used by the `send to` shortcuts and for
//! scripted runs.

use crate::config::{self, Preset, Settings, StartupMode};
use crate::engine::{self, ConflictPolicy};
use crate::verify;
use anyhow::{Result, bail};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Default, Clone)]
pub struct Cli {
    pub preset: Option<String>,
    pub open_settings: bool,
    pub recycle: bool,
    pub conflict: Option<ConflictPolicy>,
    pub sources: Vec<PathBuf>,
    pub help: bool,
    pub console: bool,
}

pub fn parse(args: &[String]) -> Result<Cli> {
    let mut cli = Cli::default();
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        let lower = arg.to_ascii_lowercase();
        match lower.as_str() {
            "-preset" | "--preset" => {
                index += 1;
                let value = args
                    .get(index)
                    .ok_or_else(|| anyhow::anyhow!("-Preset にはプリセット名が必要です"))?;
                cli.preset = Some(value.clone());
            }
            "-opensettings" | "--open-settings" | "--settings" => cli.open_settings = true,
            "-recycle" | "--recycle" => cli.recycle = true,
            "-console" | "--console" => cli.console = true,
            "-conflict" | "--conflict" => {
                index += 1;
                let value = args
                    .get(index)
                    .ok_or_else(|| anyhow::anyhow!("-Conflict には方針が必要です"))?;
                cli.conflict = Some(match value.to_ascii_lowercase().as_str() {
                    "overwrite" | "上書き" => ConflictPolicy::Overwrite,
                    "skip" | "スキップ" => ConflictPolicy::Skip,
                    "rename" | "別名" => ConflictPolicy::Rename,
                    other => bail!("不明な競合方針です: {other}"),
                });
            }
            "-h" | "-help" | "--help" => cli.help = true,
            // PowerShell-era switches people carry over from the 1.x
            // shortcuts ("-WindowStyle Hidden", "-ExecutionPolicy Bypass"),
            // plus "-File <exe>". Their values are not sources.
            "-windowstyle" | "-executionpolicy" | "-file" => {
                index += 1;
            }
            "-noprofile" | "-sta" | "-nologo" | "-mta" => {}
            _ if arg.starts_with('-') => {
                // Unknown switches are ignored so Explorer passing extra
                // arguments never breaks the app.
            }
            _ => cli.sources.push(PathBuf::from(arg)),
        }
        index += 1;
    }
    Ok(cli)
}

pub fn usage() -> &'static str {
    "使い方:\n  mdc [-Preset <name>] [-Recycle] [-Conflict skip|overwrite|rename] <コピー元...>\n  mdc -OpenSettings\n\n引数なしで起動すると設定画面を開きます。"
}

pub fn resolve_sources(paths: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut resolved = Vec::new();
    for path in paths {
        if !path.exists() {
            bail!("コピー元が見つかりません: {}", path.display());
        }
        resolved.push(canon::canonicalize(path));
    }
    Ok(resolved)
}

mod canon {
    use std::path::{Path, PathBuf};

    /// Canonicalize without the `\\?\` prefix so paths stay readable.
    pub fn canonicalize(path: &Path) -> PathBuf {
        match std::fs::canonicalize(path) {
            Ok(canonical) => {
                let text = canonical.to_string_lossy().to_string();
                if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
                    PathBuf::from(format!(r"\\{rest}"))
                } else if let Some(rest) = text.strip_prefix(r"\\?\") {
                    PathBuf::from(rest)
                } else {
                    canonical
                }
            }
            Err(_) => path.to_path_buf(),
        }
    }
}

/// Headless copy used by the shortcuts: no window, progress on the console.
pub fn run_headless(
    cli: &Cli,
    _settings: &mut Settings,
    preset: &Preset,
    sources: Vec<PathBuf>,
) -> Result<verify::VerificationReport> {
    let profile = std::env::var_os("DRIVEFLOW_PROFILE").is_some();
    let started = std::time::Instant::now();
    let (available, missing) = engine::split_available_drives(&preset.drive_letters());
    if available.is_empty() {
        bail!(
            "コピー先ドライブが見つかりません（{}）",
            preset.relative_display()
        );
    }
    if !missing.is_empty() {
        eprintln!(
            "未接続のドライブをスキップします（{}）",
            missing.iter().collect::<String>()
        );
    }
    let roots = engine::destination_roots(&available, &preset.path)?;
    let plan = engine::build_plan_with(
        &sources,
        &roots,
        engine::PlanOptions {
            skip_if_zip: preset.skip_if_zip,
        },
    )?;
    if !plan.zip_skips.is_empty() {
        eprintln!(
            "同名ZIPがあるためスキップ: {} フォルダ",
            plan.zip_skips.len()
        );
    }
    let policy = cli.conflict.unwrap_or(ConflictPolicy::Skip);
    if !plan.conflicts.is_empty() && policy == ConflictPolicy::Cancel {
        bail!("コピー先に既存のファイルがあります");
    }
    if !plan.conflicts.is_empty() && cli.conflict.is_none() {
        eprintln!(
            "{} 件の競合があります（既定: スキップ）",
            plan.conflicts.len()
        );
    }
    if profile {
        eprintln!("[profile] plan {:?}", started.elapsed());
    }
    let progress = Arc::new(engine::CopyProgress::default());
    let copy_started = std::time::Instant::now();
    let outcome = engine::execute(&plan, policy, &progress);
    if profile {
        eprintln!("[profile] copy {:?}", copy_started.elapsed());
    }
    if outcome.cancelled {
        bail!("コピーを中止しました");
    }
    if !outcome.failed.is_empty() {
        for (path, error) in &outcome.failed {
            eprintln!("コピー失敗: {} ({error})", path.display());
        }
        bail!("{} 件のコピーに失敗しました", outcome.failed.len());
    }
    eprintln!(
        "コピー完了: {} 件（スキップ {} 件）",
        outcome.copied, outcome.skipped
    );

    let recycle = preset.recycle || cli.recycle;
    if !recycle {
        return Ok(verify::VerificationReport::default());
    }
    let verify_started = std::time::Instant::now();
    let mut report = verify::verify(&sources, &outcome.written);
    report.zip_skips = plan.zip_skips.clone();
    if profile {
        eprintln!("[profile] verify {:?}", verify_started.elapsed());
    }
    report.log_path = verify::write_log(&report).ok();
    if !report.all_verified() {
        bail!(
            "検証に失敗したため、コピー元はごみ箱へ移動していません（不一致 {} / 保護 {}）",
            report.count(verify::Status::Mismatch),
            report.count(verify::Status::Protected)
        );
    }
    let recycle_started = std::time::Instant::now();
    verify::recycle(
        &mut report,
        verify::RecycleOptions {
            allow_zip_skip: preset.skip_if_zip && preset.recycle_on_zip_skip,
            all_drives_connected: missing.is_empty(),
        },
        &outcome
            .failed
            .iter()
            .map(|(path, _)| path.clone())
            .collect::<Vec<_>>(),
    );
    if profile {
        eprintln!("[profile] recycle {:?}", recycle_started.elapsed());
    }
    report.log_path = verify::write_log(&report).ok();
    if report.count(verify::Status::MoveFailed) > 0 {
        bail!("一部のコピー元をごみ箱へ移動できませんでした");
    }
    Ok(report)
}

/// Which view the GUI should open first.
pub fn startup_view(cli: &Cli, settings: &Settings, source_count: usize) -> StartupMode {
    match config::resolve_startup_mode(
        cli.preset.as_deref(),
        cli.open_settings,
        false,
        source_count,
        settings,
    ) {
        StartupMode::Preset(name) => StartupMode::Preset(name),
        StartupMode::Settings => StartupMode::Settings,
    }
}

/// Full preset pipeline for the GUI worker thread. Returns the plan and the
/// letters of drives that were not connected (they are skipped).
pub fn build_run(preset: &Preset, sources: &[PathBuf]) -> Result<(engine::Plan, String)> {
    let (available, missing) = engine::split_available_drives(&preset.drive_letters());
    if available.is_empty() {
        bail!(
            "コピー先ドライブが見つかりません: {}",
            preset.relative_display()
        );
    }
    let roots = engine::destination_roots(&available, &preset.path)?;
    let plan = engine::build_plan_with(
        sources,
        &roots,
        engine::PlanOptions {
            skip_if_zip: preset.skip_if_zip,
        },
    )?;
    Ok((plan, missing.iter().collect()))
}

#[allow(dead_code)]
fn _unused(_: &str) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_preset_and_sources() {
        let cli = parse(&args(&["-Preset", "二次元エロ画像", "C:\\a.txt"])).unwrap();
        assert_eq!(cli.preset.as_deref(), Some("二次元エロ画像"));
        assert_eq!(cli.sources.len(), 1);
    }

    #[test]
    fn parses_conflict_policy() {
        let cli = parse(&args(&["-Conflict", "rename"])).unwrap();
        assert_eq!(cli.conflict, Some(ConflictPolicy::Rename));
        let cli = parse(&args(&["--conflict", "overwrite"])).unwrap();
        assert_eq!(cli.conflict, Some(ConflictPolicy::Overwrite));
        assert!(parse(&args(&["-Conflict", "bogus"])).is_err());
    }

    #[test]
    fn ignores_unknown_switches() {
        let cli = parse(&args(&["-WindowStyle", "Hidden", "x.txt"])).unwrap();
        assert!(!cli.preset.is_some());
        assert_eq!(cli.sources.len(), 1);
    }
}
