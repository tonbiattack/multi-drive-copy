//! Times the verification phase alone against files that already exist in the
//! destinations. Used for performance measurements; not part of the app.
use std::time::Instant;

use anyhow::{Result, anyhow};
use multi_drive_copy::{config, engine, verify};

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let preset_name = args
        .next()
        .ok_or_else(|| anyhow!("usage: verifybench <preset> <sources...>"))?;
    let sources: Vec<std::path::PathBuf> = args.map(std::path::PathBuf::from).collect();
    let settings = config::Settings::load_default()?;
    let preset = settings
        .presets
        .iter()
        .find(|p| p.name == preset_name)
        .ok_or_else(|| anyhow!("preset not found: {preset_name}"))?
        .clone();
    let (available, _missing) = engine::split_available_drives(&preset.drive_letters());
    let roots = engine::destination_roots(&available, &preset.path)?;
    let plan = engine::build_plan(&sources, &roots)?;
    let written: Vec<(std::path::PathBuf, std::path::PathBuf)> = plan
        .files
        .iter()
        .map(|j| (j.source.clone(), j.dest.clone()))
        .collect();
    println!("files: {}", written.len());
    let started = Instant::now();
    let report = verify::verify(&sources, &written);
    println!(
        "verify: {:.1}s verified={} mismatch={}",
        started.elapsed().as_secs_f64(),
        report.count(verify::Status::Verified),
        report.count(verify::Status::Mismatch)
    );
    Ok(())
}
