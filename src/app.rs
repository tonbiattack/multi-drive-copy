//! Shared entry point for the console (`mdc`) and window (`mdcw`) binaries.

use crate::cli::{self, Cli};
use crate::config::{self, Settings, StartupMode};
use anyhow::{Result, bail};

/// Parse the command line and dispatch to the GUI or the headless pipeline.
pub fn entry(console: bool) -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cli = cli::parse(&args)?;
    if cli.help {
        println!("{}", cli::usage());
        return Ok(());
    }

    let mut settings = Settings::load_default().unwrap_or_else(|error| {
        eprintln!("設定を読み込めません: {error}");
        Settings::default()
    });
    settings.prune_default();

    let startup = config::resolve_startup_mode(
        cli.preset.as_deref(),
        cli.open_settings,
        false,
        cli.sources.len(),
        &settings,
    );

    if console && cli.console {
        return run_cli(&cli, &mut settings, &startup);
    }

    if let StartupMode::Preset(name) = &startup {
        if settings.preset(name).is_none() {
            bail!("プリセットが見つかりません: {name}");
        }
        if cli.sources.is_empty() {
            bail!("コピー元が指定されていません。");
        }
    }

    crate::gui::run(startup, cli.sources, cli.recycle, cli.extract_zip)
        .map_err(|error| anyhow::anyhow!("GUI を起動できません: {error}"))
}

fn run_cli(cli: &Cli, settings: &mut Settings, startup: &StartupMode) -> Result<()> {
    let name = match startup {
        StartupMode::Preset(name) => name.clone(),
        StartupMode::Settings => {
            bail!("--console には -Preset <name> とコピー元の指定が必要です");
        }
    };
    let preset = settings
        .preset(&name)
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("プリセットが見つかりません: {name}"))?;
    if cli.sources.is_empty() {
        bail!("コピー元が指定されていません");
    }
    let sources = cli::resolve_sources(&cli.sources)?;
    let report = cli::run_headless(cli, settings, &preset, sources)?;
    if let Some(log) = &report.log_path {
        println!("検証ログ: {}", log.display());
    }
    if !report.files.is_empty() {
        println!(
            "検証成功: {} 件 / 移動済み: {} 件 / 不一致: {} 件 / 保護: {} 件",
            report.successful(),
            report.moved_files(),
            report.count(crate::verify::Status::Mismatch),
            report.count(crate::verify::Status::Protected)
        );
    }
    Ok(())
}
