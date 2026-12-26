//! The egui front end: preset settings, run confirmation, progress and the
//! verification result window.

use crate::cli;
use crate::config::{self, Preset, Settings, StartupMode};
use crate::engine::{self, ConflictPolicy, CopyProgress, Plan};
use crate::theme;
use crate::verify::{self, VerificationReport};
use eframe::egui;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

pub struct WorkerResult {
    pub outcome: engine::CopyOutcome,
    pub report: Option<VerificationReport>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    Settings,
    Run,
    Progress,
    Result,
}

struct Pending {
    plan: Plan,
    missing: String,
}

pub struct App {
    settings: Settings,
    view: View,
    // Settings editor.
    selected: Option<usize>,
    name: String,
    relative: String,
    /// Drives ticked in the editor (uppercase letters).
    drives: Vec<char>,
    /// Drives Windows reported when the window opened (refreshed on demand).
    available: Vec<char>,
    dark: bool,
    recycle: bool,
    /// Skip folders whose drive already has a same-named folder or ZIP (preset option).
    skip_if_exists: bool,
    /// Move such a source folder to the recycle bin instead of protecting it.
    recycle_on_skip: bool,
    is_default: bool,
    status: String,
    // Run state.
    sources: Vec<PathBuf>,
    pending: Option<Pending>,
    confirm_open: bool,
    policy: ConflictPolicy,
    recycle_flag: bool,
    /// Folders skipped because of a same-named folder or ZIP, for the result screen.
    skips: Vec<engine::ExistingSkip>,
    progress: Arc<CopyProgress>,
    worker: Option<std::thread::JoinHandle<WorkerResult>>,
    worker_result: Arc<Mutex<Option<WorkerResult>>>,
    report: Option<VerificationReport>,
    error: Option<String>,
    started: bool,
    finished: bool,
    copied: u64,
    skipped: u64,
    failed: u64,
}

pub fn run(startup: StartupMode, sources: Vec<PathBuf>, recycle_flag: bool) -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1080.0, 720.0])
        .with_min_inner_size([840.0, 560.0])
        .with_title("DriveFlow")
        // Explorer の「送る」は 32,767 文字の上限がある。ドロップはその制限を受けない。
        .with_drag_and_drop(true);
    if let Some(icon) = app_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let dark = config::Settings::load_default()
        .ok()
        .and_then(|s| s.dark_mode)
        .unwrap_or_else(system_dark);
    theme::set_dark(dark);
    eframe::run_native(
        "DriveFlow",
        options,
        Box::new(move |cc| {
            install_fonts(&cc.egui_ctx);
            theme::install(&cc.egui_ctx);
            Ok(Box::new(App::new(startup, sources, recycle_flag)))
        }),
    )
}

/// Windows 10/11 light/dark preference, read from the registry.
fn system_dark() -> bool {
    let output = std::process::Command::new("reg")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "/v",
            "AppsUseLightTheme",
        ])
        .output();
    match output {
        Ok(out) => String::from_utf8_lossy(&out.stdout).contains("0x0"),
        Err(_) => false,
    }
}
/// Window and taskbar icon, decoded from the bundled PNG.
fn app_icon() -> Option<egui::IconData> {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-64.png")).ok()
}

fn install_fonts(ctx: &egui::Context) {
    let candidates = [
        r"C:\Windows\Fonts\YuGothM.ttc",
        r"C:\Windows\Fonts\meiryo.ttc",
        r"C:\Windows\Fonts\msgothic.ttc",
        r"C:\Windows\Fonts\segoeui.ttf",
    ];
    let mut fonts = egui::FontDefinitions::default();
    // Latin first: the Japanese fonts draw U+005C as "¥", so Windows paths
    // would look wrong. egui falls back per glyph, so ASCII comes from Segoe UI
    // while kana and kanji still come from the system Japanese font.
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts
            .font_data
            .insert("latin".to_string(), egui::FontData::from_owned(bytes));
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .insert(0, "latin".to_string());
    }
    for candidate in candidates {
        if let Ok(bytes) = std::fs::read(candidate) {
            fonts
                .font_data
                .insert("system".to_string(), egui::FontData::from_owned(bytes));
            let families = fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default();
            let at = if fonts.font_data.contains_key("latin") {
                1
            } else {
                0
            };
            families.insert(at, "system".to_string());
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .push("system".to_string());
            break;
        }
    }
    ctx.set_fonts(fonts);
}

impl App {
    fn new(startup: StartupMode, sources: Vec<PathBuf>, recycle_flag: bool) -> Self {
        let mut settings = Settings::load_default().unwrap_or_default();
        settings.prune_default();
        let available = crate::drives::available();
        let (view, preset) = match &startup {
            StartupMode::Preset(name) => (View::Run, Some(name.clone())),
            StartupMode::Settings => (View::Settings, None),
        };
        let mut app = App {
            settings,
            view,
            selected: None,
            name: String::new(),
            relative: String::new(),
            drives: Vec::new(),
            available,
            dark: theme::is_dark(),
            recycle: false,
            skip_if_exists: false,
            recycle_on_skip: false,
            is_default: false,
            status: String::new(),
            sources,
            pending: None,
            confirm_open: false,
            policy: ConflictPolicy::Skip,
            recycle_flag,
            skips: Vec::new(),
            progress: Arc::new(CopyProgress::default()),
            worker: None,
            worker_result: Arc::new(Mutex::new(None)),
            report: None,
            error: None,
            started: false,
            finished: false,
            copied: 0,
            skipped: 0,
            failed: 0,
        };
        if let Some(name) = preset {
            if let Some(preset) = app.settings.preset(&name).cloned() {
                app.begin_run(&preset);
            } else {
                app.error = Some(format!("プリセットが見つかりません: {name}"));
                app.view = View::Settings;
            }
        }
        if let Some(index) = app
            .settings
            .presets
            .iter()
            .position(|p| p.name == app.settings.last_selected_preset)
        {
            app.selected = Some(index);
        }
        app.sync_editor_from_selection();
        // Keep the "Send To" entries present and pointing at a stable launcher.
        // Packaged (MSIX) builds have no installer script, so this is the only
        // place that creates them; failures here must not stop the window.
        let _ = sync_send_to(&app.settings);
        app
    }

    fn begin_run(&mut self, preset: &Preset) {
        let sources = cli::resolve_sources(&self.sources).unwrap_or_else(|_| self.sources.clone());
        match cli::build_run(preset, &sources) {
            Ok((plan, missing)) => {
                // 内容が同一であることを確認してから移動するため、スキップの
                // 移動では確認ダイアログを出さない。
                let needs_confirm = !plan.conflicts.is_empty()
                    || !plan.zip_conflicts.is_empty()
                    || !missing.is_empty();
                self.skips = plan.skips.clone();
                self.recycle_flag = self.recycle_flag || preset.recycle;
                self.pending = Some(Pending { plan, missing });
                self.view = View::Run;
                if needs_confirm {
                    self.confirm_open = true;
                } else {
                    self.start_copy();
                }
            }
            Err(error) => {
                self.error = Some(error.to_string());
                self.view = View::Run;
            }
        }
    }

    fn toggle_dark(&mut self, ctx: &egui::Context) {
        self.dark = !self.dark;
        theme::set_dark(self.dark);
        theme::install(ctx);
        if let Ok(mut settings) = Settings::load_default() {
            settings.dark_mode = Some(self.dark);
            let _ = settings.save_default();
        }
    }
    fn start_copy(&mut self) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        self.confirm_open = false;
        self.view = View::Progress;
        self.started = true;
        self.finished = false;
        self.progress = Arc::new(CopyProgress::default());
        let progress = self.progress.clone();
        let policy = self.policy;
        let recycle = self.recycle_flag;
        let sources = self.sources.clone();
        let result_slot = self.worker_result.clone();
        let skips = pending.plan.skips.clone();
        let allow_skip = self.skip_if_exists && self.recycle_on_skip;
        let all_drives_connected = pending.missing.is_empty();
        self.skips = skips.clone();
        *result_slot.lock().unwrap() = None;
        self.worker = Some(std::thread::spawn(move || {
            let outcome = engine::execute(&pending.plan, policy, &progress);
            let mut report = None;
            if recycle
                && !outcome.cancelled
                && outcome.failed.is_empty()
                && !outcome.written.is_empty()
            {
                let mut verified = verify::verify(&sources, &outcome.written);
                verified.skips = skips;
                // 1 クリックで終わらせるため、全件一致していればそのままごみ箱へ移す。
                // スキップは名前だけの判断なので、内容の一致まで確認できたときだけ動かす。
                if verified.all_verified() {
                    verify::recycle(
                        &mut verified,
                        verify::RecycleOptions {
                            allow_skip,
                            all_drives_connected,
                        },
                        &[],
                    );
                }
                verified.log_path = verify::write_log(&verified).ok();
                report = Some(verified);
            }
            *result_slot.lock().unwrap() = Some(WorkerResult { outcome, report });
            WorkerResult {
                outcome: engine::CopyOutcome::default(),
                report: None,
            }
        }));
    }

    fn poll_worker(&mut self) {
        let done = self
            .worker
            .as_ref()
            .map(|handle| handle.is_finished())
            .unwrap_or(false);
        if !done {
            return;
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
        if let Some(result) = self.worker_result.lock().unwrap().take() {
            self.finished = true;
            self.copied = result.outcome.copied;
            self.skipped = result.outcome.skipped;
            self.failed = result.outcome.failed.len() as u64;
            self.report = result.report;
            self.view = View::Result;
        }
    }

    /// Accept files and folders dropped on the window.
    ///
    /// Explorer's "Send To" passes every path on one command line and stops at
    /// the 32,767 character Windows limit; a drop has no such limit, so it is
    /// the fallback for batches that are too large to send.
    fn handle_file_drop(&mut self, ctx: &egui::Context) {
        let busy = self.view == View::Progress || self.worker.is_some();
        let hovered = ctx.input(|input| !input.raw.hovered_files.is_empty());
        if hovered && !busy {
            ctx.set_cursor_icon(egui::CursorIcon::Copy);
            egui::Area::new(egui::Id::new("drop_hint"))
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .order(egui::Order::Tooltip)
                .show(ctx, |ui| {
                    egui::Frame::none()
                        .fill(egui::Color32::from_rgb(255, 255, 255))
                        .stroke(egui::Stroke::new(
                            2.0_f32,
                            egui::Color32::from_rgb(30, 120, 220),
                        ))
                        .inner_margin(egui::Margin::symmetric(24.0, 16.0))
                        .show(ui, |ui| {
                            ui.heading("ここにドロップしてコピー");
                            ui.label("「送る」の文字数制限はありません。");
                        });
                });
        }
        if busy {
            return;
        }
        let dropped: Vec<PathBuf> = ctx.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .filter_map(|file| file.path.clone())
                .collect()
        });
        if dropped.is_empty() {
            return;
        }
        self.begin_drop(dropped);
    }

    fn begin_drop(&mut self, paths: Vec<PathBuf>) {
        let mut seen = std::collections::HashSet::new();
        let sources: Vec<PathBuf> = paths
            .into_iter()
            .filter(|path| seen.insert(path.clone()))
            .collect();
        let preset = self
            .selection()
            .cloned()
            .or_else(|| self.settings.preset(&self.settings.default_preset).cloned())
            .or_else(|| self.settings.presets.first().cloned());
        let Some(preset) = preset else {
            self.sources = sources;
            self.error = Some(
                "プリセットがありません。先に設定画面でコピー先を作成してください。".to_string(),
            );
            self.view = View::Settings;
            return;
        };
        self.sources = sources;
        self.pending = None;
        self.confirm_open = false;
        self.report = None;
        self.skips.clear();
        self.error = None;
        self.started = false;
        self.finished = false;
        self.begin_run(&preset);
    }

    fn selection(&self) -> Option<&Preset> {
        self.selected
            .and_then(|index| self.settings.presets.get(index))
    }

    fn sync_editor_from_selection(&mut self) {
        self.available = crate::drives::available();
        if let Some(preset) = self.selection().cloned() {
            self.name = preset.name.clone();
            self.relative = preset.relative_display();
            self.drives = preset.drive_letters();
            self.recycle = preset.recycle;
            self.skip_if_exists = preset.skip_if_exists;
            self.recycle_on_skip = preset.recycle_on_skip;
            self.is_default = self.settings.default_preset == preset.name;
        } else {
            self.name.clear();
            self.relative.clear();
            self.drives = config::DEFAULT_DRIVES.to_vec();
            self.recycle = false;
            self.skip_if_exists = false;
            self.recycle_on_skip = false;
            self.is_default = !self.settings.default_preset.is_empty();
        }
    }

    fn editor_preset(&self) -> Preset {
        let mut letters: Vec<char> = self.drives.clone();
        letters.sort_unstable();
        letters.dedup();
        Preset {
            name: self.name.trim().to_string(),
            path: self.relative.trim().to_string(),
            drives: if letters == config::DEFAULT_DRIVES {
                Vec::new()
            } else {
                letters.iter().map(|c| c.to_string()).collect()
            },
            recycle: self.recycle,
            skip_if_exists: self.skip_if_exists,
            recycle_on_skip: self.recycle_on_skip,
        }
    }

    fn save_editor(&mut self) {
        let preset = self.editor_preset();
        if preset.name.is_empty() {
            self.status = "プリセット名を入力してください。".to_string();
            return;
        }
        if preset
            .path
            .split(['/', '\\'])
            .any(|part| part == ".." || part.is_empty())
        {
            self.status = "相対パスに '..' や空の要素は使えません。".to_string();
            return;
        }
        if self.is_default {
            self.settings.default_preset = preset.name.clone();
        } else if self.settings.default_preset == preset.name {
            self.settings.default_preset.clear();
        }
        self.settings.upsert(preset.clone());
        self.settings.last_selected_preset = preset.name.clone();
        match self.settings.save_default() {
            Ok(()) => {
                self.selected = self
                    .settings
                    .presets
                    .iter()
                    .position(|p| p.name == preset.name);
                match sync_send_to(&self.settings) {
                    Ok(()) => self.status = format!("保存しました: {}", preset.name),
                    Err(error) => {
                        self.status = format!(
                            "保存しましたが「送る」を更新できませんでした: {error}"
                        )
                    }
                }
            }
            Err(error) => self.status = format!("保存できませんでした: {error}"),
        }
    }

    fn delete_selected(&mut self) {
        let Some(preset) = self.selection().cloned() else {
            self.status = "削除するプリセットを選んでください。".to_string();
            return;
        };
        if self.settings.default_preset == preset.name {
            self.settings.default_preset.clear();
        }
        self.settings.remove(&preset.name);
        if self.settings.last_selected_preset == preset.name {
            self.settings.last_selected_preset.clear();
        }
        self.selected = None;
        match self.settings.save_default() {
            Ok(()) => {
                self.status = format!("削除しました: {}", preset.name);
                self.sync_editor_from_selection();
                let _ = sync_send_to(&self.settings);
            }
            Err(error) => self.status = format!("削除できませんでした: {error}"),
        }
    }

    fn draw_confirm(&mut self, ctx: &egui::Context) {
        let (files, destinations, conflicts, zip_conflicts, skips, missing, total_bytes) = {
            let Some(pending) = self.pending.as_ref() else {
                return;
            };
            let plan = &pending.plan;
            (
                plan.files.len(),
                plan.destinations.clone(),
                plan.conflicts.clone(),
                plan.zip_conflicts.clone(),
                plan.skips.clone(),
                pending.missing.clone(),
                plan.total_bytes,
            )
        };
        let mut policy = self.policy;
        let mut run = false;
        let mut cancel = false;
        egui::Window::new("DriveFlow")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(theme::surface())
                    .stroke(egui::Stroke::new(1.0, theme::border()))
                    .rounding(egui::Rounding::same(theme::RADIUS_LG))
                    .inner_margin(egui::Margin::same(24.0)),
            )
            .show(ctx, |ui| {
                ui.set_width(500.0);
                theme::heading(ui, "この内容でコピーします");
                ui.add_space(2.0);
                theme::muted(
                    ui,
                    format!(
                        "{} 件のファイル（{}）を {} か所のドライブへ",
                        files,
                        human_size(total_bytes),
                        destinations.len()
                    ),
                );
                ui.add_space(12.0);
                egui::Frame::none()
                    .fill(theme::bg())
                    .stroke(egui::Stroke::new(1.0, theme::border()))
                    .rounding(egui::Rounding::same(theme::RADIUS))
                    .inner_margin(egui::Margin::same(12.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                [64.0, 18.0],
                                egui::Label::new(
                                    egui::RichText::new("送信元")
                                        .font(theme::body(11.5))
                                        .color(theme::muted_fg()),
                                ),
                            );
                            ui.label(
                                egui::RichText::new(format!("{} 件", self.sources.len()))
                                    .font(theme::body(12.5))
                                    .color(theme::text()),
                            );
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.add_sized(
                                [64.0, 18.0],
                                egui::Label::new(
                                    egui::RichText::new("コピー先")
                                        .font(theme::body(11.5))
                                        .color(theme::muted_fg()),
                                ),
                            );
                            for (index, dest) in destinations.iter().enumerate() {
                                if index > 0 {
                                    ui.label(
                                        egui::RichText::new("・")
                                            .font(theme::body(11.0))
                                            .color(theme::faint()),
                                    );
                                }
                                ui.label(
                                    egui::RichText::new(dest.display().to_string())
                                        .font(theme::mono(11.0))
                                        .color(theme::text()),
                                );
                            }
                        });
                    });
                ui.add_space(12.0);
                if !conflicts.is_empty() || !zip_conflicts.is_empty() {
                    egui::Frame::none()
                        .fill(theme::warn_tint())
                        .stroke(egui::Stroke::new(
                            1.0,
                            egui::Color32::from_rgb(0xF0, 0xDA, 0xB5),
                        ))
                        .rounding(egui::Rounding::same(theme::RADIUS))
                        .inner_margin(egui::Margin::same(12.0))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            ui.label(
                                egui::RichText::new(format!(
                                    "コピー先に同名のファイルが {} 件あります",
                                    conflicts.len() + zip_conflicts.len()
                                ))
                                .font(theme::body(12.5))
                                .color(theme::warn())
                                .strong(),
                            );
                            for path in conflicts.iter().take(4) {
                                ui.label(
                                    egui::RichText::new(path.display().to_string())
                                        .font(theme::mono(10.5))
                                        .color(theme::warn()),
                                );
                            }
                            if conflicts.len() + zip_conflicts.len() > 4 {
                                theme::muted(ui, "ほかにもあります");
                            }
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.radio_value(&mut policy, ConflictPolicy::Skip, "既存を残す");
                                ui.radio_value(
                                    &mut policy,
                                    ConflictPolicy::Overwrite,
                                    "上書きする",
                                );
                            });
                        });
                    ui.add_space(10.0);
                }
                if !skips.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(format!(
                            "既存のフォルダ／ZIPがあるため {} フォルダをコピーしません",
                            skips.len()
                        ))
                        .font(theme::body(11.0))
                        .color(theme::warn()),
                    );
                    for skip in skips.iter().take(4) {
                        ui.label(
                            egui::RichText::new(format!(
                                "    {}（{}）",
                                shorten(&skip.source.display().to_string(), 60),
                                skip.evidence
                                    .file_name()
                                    .map(|name| name.to_string_lossy().to_string())
                                    .unwrap_or_default()
                            ))
                            .font(theme::mono(10.5))
                            .color(theme::muted_fg()),
                        );
                    }
                    if skips.len() > 4 {
                        theme::muted(ui, format!("ほか {} 件", skips.len() - 4));
                    }
                    if self.recycle_on_skip && self.recycle_flag {
                        theme::muted(
                            ui,
                            "この設定では、コピーが成立したフォルダと、既存の中身が同一だと確認できたスキップ分をまとめてコピー元のごみ箱へ移動します。",
                        );
                    } else {
                        theme::muted(ui, "スキップしたフォルダの元データは内容を問わず保護されます。");
                    }
                    ui.add_space(8.0);
                }
                if !missing.is_empty() {
                    theme::muted(ui, format!("未接続のため作成しないドライブ: {missing}"));
                    ui.add_space(8.0);
                }
                ui.checkbox(
                    &mut self.recycle_flag,
                    "コピー後、検証してからコピー元をごみ箱へ移動",
                );
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    if theme::primary(ui, "コピー実行").clicked() {
                        run = true;
                    }
                    if theme::ghost(ui, "中止").clicked() {
                        cancel = true;
                    }
                });
            });
        if run {
            self.policy = policy;
            self.confirm_open = false;
            self.finished = true;
            self.start_copy();
        } else if cancel {
            self.confirm_open = false;
            self.pending = None;
            self.view = View::Settings;
        }
    }

    fn draw_settings(&mut self, ctx: &egui::Context) {
        let mut request_new = false;
        let mut request_delete = false;
        egui::SidePanel::left("presets")
            .resizable(false)
            .exact_width(270.0)
            .frame(
                egui::Frame::none()
                    .fill(theme::bg())
                    .inner_margin(egui::Margin::symmetric(16.0, 18.0)),
            )
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("DriveFlow")
                        .font(theme::body(20.0))
                        .color(theme::text())
                        .strong(),
                );
                ui.add_space(1.0);
                theme::subheading(ui, "コピー先のプリセット");
                ui.add_space(14.0);

                let list_height = (ui.available_height() - 132.0).max(120.0);
                let mut pick: Option<usize> = None;
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height(list_height)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        for (index, preset) in self.settings.presets.iter().enumerate() {
                            let detail = format!(
                                "{} ・ {}",
                                preset.relative_display(),
                                crate::drives::list_label(&preset.drive_letters())
                            );
                            let is_default = self.settings.default_preset == preset.name;
                            let row = theme::preset_row(
                                ui,
                                &preset.name,
                                &detail,
                                self.selected == Some(index),
                                is_default,
                            );
                            if row.clicked() {
                                pick = Some(index);
                            }
                        }
                    });
                if let Some(index) = pick {
                    self.selected = Some(index);
                    self.sync_editor_from_selection();
                }

                ui.add_space(12.0);
                theme::hairline(ui);
                ui.horizontal(|ui| {
                    if theme::ghost(ui, "新規").clicked() {
                        request_new = true;
                    }
                    if self.selection().is_some() && theme::danger_text(ui, "削除").clicked() {
                        request_delete = true;
                    }
                });
                ui.add_space(14.0);
                theme::muted(
                    ui,
                    "右クリック →「送る」で 1 回実行。大量のファイルはこの画面へドロップ。",
                );
            });

        if request_new {
            self.selected = None;
            self.name.clear();
            self.relative.clear();
            self.drives = self.available.clone();
            self.recycle = false;
            self.is_default = false;
            self.status.clear();
        }
        if request_delete {
            self.delete_selected();
        }

        let title = if self.selected.is_some() {
            self.name.trim().to_string()
        } else {
            String::new()
        };
        let heading = if title.is_empty() {
            "新しいプリセット".to_string()
        } else {
            title
        };

        egui::SidePanel::right("hints")
            .resizable(false)
            .exact_width(250.0)
            .frame(
                egui::Frame::none()
                    .fill(theme::bg())
                    .inner_margin(egui::Margin::symmetric(18.0, 18.0)),
            )
            .show_animated(ctx, ctx.screen_rect().width() >= 1000.0, |ui| {
                theme::section(ui, "使い方");
                ui.add_space(2.0);
                for (index, text) in [
                    "プリセットを作る",
                    "保存先の相対パスを決める",
                    "コピー先ドライブを選ぶ",
                    "「保存」を押す",
                    "「送る」から 1 回で実行",
                ]
                .iter()
                .enumerate()
                {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!("{}", index + 1))
                                .font(theme::body(11.0))
                                .color(theme::accent())
                                .strong(),
                        );
                        ui.label(
                            egui::RichText::new(*text)
                                .font(theme::body(12.0))
                                .color(theme::text()),
                        );
                    });
                }
                ui.add_space(16.0);
                theme::hairline(ui);
                ui.add_space(8.0);
                for note in [
                    "初回だけ実行の確認が出ます",
                    "検証が通った分だけごみ箱へ",
                    "長いパス（260 文字超）も可",
                    "ドロップは文字数上限なし",
                    "未接続のドライブは飛ばす",
                ] {
                    ui.horizontal(|ui| {
                        theme::dot(ui, theme::faint());
                        ui.label(
                            egui::RichText::new(note)
                                .font(theme::body(11.5))
                                .color(theme::muted_fg()),
                        );
                    });
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    theme::mono_label(ui, format!("DriveFlow {}", env!("CARGO_PKG_VERSION")));
                    let label = if self.dark {
                        "ライト表示に切り替える"
                    } else {
                        "ダーク表示に切り替える"
                    };
                    if theme::ghost(ui, label).clicked() {
                        self.toggle_dark(ui.ctx());
                    }
                });
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(theme::bg())
                    .inner_margin(egui::Margin::same(14.0)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        theme::card(ui, |ui| {
                            theme::heading(ui, heading);
                            ui.add_space(1.0);
                            theme::subheading(ui, "保存先とコピー先ドライブを決めて保存します。");
                            ui.add_space(16.0);

                            theme::field_label(ui, "プリセット名");
                            ui.add_space(4.0);
                            theme::field(ui, &mut self.name);
                            ui.add_space(12.0);
                            theme::field_label(ui, "保存先の相対パス（ドライブ直下からのパス）");
                            ui.add_space(4.0);
                            theme::field(ui, &mut self.relative);

                            theme::hairline(ui);
                            theme::section(ui, "コピー先ドライブ");
                            ui.add_space(6.0);
                            let mut refresh = false;
                            let mut letters: Vec<char> = self.available.clone();
                            for letter in &self.drives {
                                if !letters.contains(letter) {
                                    letters.push(*letter);
                                }
                            }
                            letters.sort_unstable();
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                                for letter in letters {
                                    let is_available = self.available.contains(&letter);
                                    let is_on = self.drives.contains(&letter);
                                    let label = if is_available {
                                        crate::drives::volume_label(letter)
                                            .map(|value| shorten(&value, 9))
                                    } else {
                                        None
                                    };
                                    let chip =
                                        theme::drive_chip(ui, letter, label, is_on, !is_available);
                                    if chip.clicked() {
                                        if is_on {
                                            self.drives.retain(|c| *c != letter);
                                        } else {
                                            self.drives.push(letter);
                                        }
                                    }
                                }
                                if theme::ghost(ui, "再検出").clicked() {
                                    refresh = true;
                                }
                            });
                            if refresh {
                                self.available = crate::drives::available();
                            }
                            ui.add_space(6.0);
                            let offline: Vec<char> = self
                                .drives
                                .iter()
                                .copied()
                                .filter(|letter| !self.available.contains(letter))
                                .collect();
                            if !offline.is_empty() {
                                theme::muted(
                                    ui,
                                    format!(
                                        "未接続: {}（設定には保存されます）",
                                        crate::drives::list_label(&offline)
                                    ),
                                );
                            }
                            theme::muted(ui, "未指定なら E: F: G: を使います");

                            theme::hairline(ui);
                            theme::section(ui, "オプション");
                            ui.add_space(6.0);
                            ui.checkbox(
                                &mut self.recycle,
                                "コピー後、検証してからコピー元をごみ箱へ移動",
                            );
                            theme::muted(ui, "検証が全件一致したときだけ移動します。");
                            ui.add_space(8.0);
                            ui.checkbox(
                                &mut self.skip_if_exists,
                                "同名のフォルダまたはZIPがあればフォルダをスキップ",
                            );
                            theme::muted(
                                ui,
                                "コピー先の同じ場所に ABC フォルダまたは ABC.zip（通常ファイル）があると、ABC フォルダをコピーしません。中身が一致するかは確認しません。",
                            );
                            let mut move_on_skip =
                                self.recycle_on_skip && self.skip_if_exists && self.recycle;
                            ui.add_enabled_ui(self.skip_if_exists && self.recycle, |ui| {
                                ui.checkbox(
                                    &mut move_on_skip,
                                    "既存と内容が同一ならスキップした分もコピー元をごみ箱へ移動",
                                );
                            });
                            self.recycle_on_skip = move_on_skip;
                            theme::muted(
                                ui,
                                "名前だけで判断するため、中身が同一と確認できた分だけ移動します。確認できない場合は保護します。",
                            );
                            ui.add_space(8.0);
                            ui.checkbox(&mut self.is_default, "このパターンを既定にする");
                            theme::muted(ui, "「送る」→ ドライブに一括コピー だけで実行できます。");

                            ui.add_space(18.0);
                            ui.horizontal(|ui| {
                                if theme::primary(ui, "保存").clicked() {
                                    self.save_editor();
                                }
                                ui.label(
                                    egui::RichText::new("保存すると「送る」の項目も更新されます")
                                        .font(theme::body(11.5))
                                        .color(theme::muted_fg()),
                                );
                            });
                            ui.add_space(6.0);
                            if theme::danger_text(ui, "「送る」項目を削除").clicked() {
                                match remove_send_to() {
                                    Ok(count) => {
                                        self.status =
                                            format!("「送る」項目を {count} 件削除しました。")
                                    }
                                    Err(error) => {
                                        self.status = format!("削除できませんでした: {error}")
                                    }
                                }
                            }

                            ui.add_space(12.0);
                            if !self.status.is_empty() {
                                let color = if self.status.contains("できません")
                                    || self.status.contains("入力して")
                                {
                                    theme::danger()
                                } else if self.status.contains("しました") {
                                    theme::success()
                                } else {
                                    theme::muted_fg()
                                };
                                ui.horizontal(|ui| {
                                    theme::dot(ui, color);
                                    ui.label(
                                        egui::RichText::new(&self.status)
                                            .font(theme::body(12.0))
                                            .color(color),
                                    );
                                });
                            } else {
                                ui.add_space(18.0);
                            }

                            ui.add_space(6.0);
                            theme::mono_label(
                                ui,
                                format!("設定ファイル: {}", config::settings_display()),
                            );
                            if let Some(preset) = self.selection().cloned() {
                                theme::mono_label(
                                    ui,
                                    format!(
                                        "コピー先: {}（{}）",
                                        preset.relative_display(),
                                        crate::drives::list_label(&preset.drive_letters())
                                    ),
                                );
                            }
                        });
                    });
            });

        if self.sources.is_empty() || self.started {
            return;
        }
        egui::TopBottomPanel::bottom("run_bar")
            .frame(
                egui::Frame::none()
                    .fill(theme::surface())
                    .stroke(egui::Stroke::new(1.0, theme::border()))
                    .inner_margin(egui::Margin::symmetric(20.0, 12.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("{} 件を選択中", self.sources.len()))
                            .font(theme::body(12.5))
                            .color(theme::text()),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::primary(ui, "この設定でコピー").clicked() {
                            if let Some(preset) = self.selection().cloned() {
                                self.begin_run(&preset);
                            }
                        }
                    });
                });
            });
    }

    fn draw_progress(&mut self, ctx: &egui::Context) {
        let percent = self.progress.percent();
        let current = self.progress.current();
        let files_done = self.progress.files_done.load(Ordering::Relaxed);
        let files_total = self.progress.files_total.load(Ordering::Relaxed);
        let bytes_done = self.progress.bytes_done.load(Ordering::Relaxed);
        let bytes_total = self.progress.bytes_total.load(Ordering::Relaxed);
        egui::Window::new("DriveFlow")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(theme::surface())
                    .stroke(egui::Stroke::new(1.0, theme::border()))
                    .rounding(egui::Rounding::same(theme::RADIUS_LG))
                    .inner_margin(egui::Margin::same(28.0)),
            )
            .show(ctx, |ui| {
                ui.set_width(440.0);
                ui.vertical_centered(|ui| {
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new("コピーしています")
                            .font(theme::body(13.0))
                            .color(theme::muted_fg()),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        egui::RichText::new(format!("{percent:.0} %"))
                            .font(theme::body(40.0))
                            .color(theme::text())
                            .strong(),
                    );
                    ui.add_space(10.0);
                    ui.style_mut().spacing.interact_size.y = 10.0;
                    ui.style_mut().visuals.extreme_bg_color = theme::border();
                    ui.add(
                        egui::ProgressBar::new(percent / 100.0)
                            .desired_width(380.0)
                            .fill(theme::accent())
                            .rounding(egui::Rounding::same(999.0)),
                    );
                    ui.add_space(10.0);
                    ui.label(
                        egui::RichText::new(format!(
                            "{} / {} 件 ・ {} / {}",
                            files_done,
                            files_total,
                            human_size(bytes_done),
                            human_size(bytes_total)
                        ))
                        .font(theme::body(12.0))
                        .color(theme::muted_fg()),
                    );
                    ui.add_space(16.0);
                    let shown = current.to_string();
                    let shown = shown.replace(r"\\?\", "");
                    theme::mono_label(ui, shorten(&shown, 64));
                    ui.add_space(18.0);
                    if theme::ghost(ui, "キャンセル").clicked() {
                        self.progress.cancel.store(true, Ordering::Relaxed);
                    }
                    ui.add_space(2.0);
                });
            });
    }
    fn draw_result(&mut self, ctx: &egui::Context) {
        let report = self.report.clone();
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(theme::bg())
                    .inner_margin(egui::Margin::same(20.0)),
            )
            .show(ctx, |ui| {
                theme::card(ui, |ui| {
                    ui.horizontal(|ui| {
                        theme::heading(ui, "コピー結果");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if let Some(path) = report.as_ref().and_then(|r| r.log_path.as_ref()) {
                                if theme::ghost(ui, "ログを開く").clicked() {
                                    let _ = open_with_default(path);
                                }
                            }
                        });
                    });
                    ui.add_space(12.0);
                    ui.label(
                        egui::RichText::new(format!(
                            "コピー {} 件 ・ スキップ {} 件 ・ 失敗 {} 件",
                            self.copied, self.skipped, self.failed
                        ))
                        .font(theme::body(11.5))
                        .color(theme::muted_fg()),
                    );
                    if !self.skips.is_empty() {
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "既存のフォルダ／ZIPのためスキップ: {} フォルダ（コピーしていません）",
                                self.skips.len()
                            ))
                            .font(theme::body(11.0))
                            .color(theme::warn()),
                        );
                        for skip in self.skips.iter().take(4) {
                            ui.label(
                                egui::RichText::new(format!(
                                    "    {} → {}",
                                    shorten(&skip.source.display().to_string(), 50),
                                    format!(
                                    "{}: {}",
                                    skip.kind.label(),
                                    shorten(&skip.evidence.display().to_string(), 46)
                                )
                                ))
                                .font(theme::mono(10.5))
                                .color(theme::muted_fg()),
                            );
                        }
                        if self.skips.len() > 4 {
                            theme::muted(ui, format!("ほか {} 件", self.skips.len() - 4));
                        }
                    }
                    if report.is_none() {
                        ui.add_space(6.0);
                        theme::muted(
                            ui,
                            "検証レポートは「コピー後、検証してからコピー元をごみ箱へ移動」を有効にしたときに表示されます。",
                        );
                    }
                    ui.add_space(10.0);
                    if let Some(report) = &report {
                        let issues = report.count(verify::Status::Mismatch)
                            + report.count(verify::Status::Protected)
                            + report.count(verify::Status::Changed)
                            + report.count(verify::Status::MoveFailed);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 36.0;
                            theme::stat(ui, &report.files.len().to_string(), "対象", theme::text());
                            theme::stat(
                                ui,
                                &report.successful().to_string(),
                                "検証成功",
                                theme::success(),
                            );
                            theme::stat(
                                ui,
                                &report.moved_files().to_string(),
                                "ごみ箱へ",
                                theme::accent(),
                            );
                            theme::stat(
                                ui,
                                &issues.to_string(),
                                "要確認",
                                if issues > 0 {
                                    theme::danger()
                                } else {
                                    theme::faint()
                                },
                            );
                        });
                        ui.add_space(4.0);
                        theme::muted(
                            ui,
                            format!(
                                "移動可能 {} / 不一致 {} ・ 保護 {} ・ 変更 {} ・ 移動失敗 {}",
                                human_size(report.movable_bytes()),
                                report.count(verify::Status::Mismatch),
                                report.count(verify::Status::Protected),
                                report.count(verify::Status::Changed),
                                report.count(verify::Status::MoveFailed)
                            ),
                        );
                        let can_move = report.verified_files() > 0
                            && report.files.iter().all(|f| {
                                matches!(f.status, verify::Status::Verified | verify::Status::Moved)
                            });
                        if can_move && self.recycle_flag {
                            ui.add_space(10.0);
                            if theme::ghost(ui, "検証済みの元データをごみ箱へ移動").clicked()
                            {
                                if let Some(current) = self.report.as_mut() {
                                    verify::move_verified_to_recycle_bin(current);
                                    if let Err(error) = verify::write_log(current) {
                                        eprintln!("ログを書けませんでした: {error}");
                                    }
                                }
                            }
                        }
                        ui.add_space(8.0);
                        theme::hairline(ui);
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .max_height((ui.available_height() - 56.0).max(120.0))
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 4.0;
                                for file in &report.files {
                                    let color = status_color(file.status);
                                    ui.horizontal(|ui| {
                                        theme::dot(ui, color);
                                        ui.label(
                                            egui::RichText::new(shorten(
                                                &file.source.display().to_string(),
                                                62,
                                            ))
                                            .font(theme::mono(11.5))
                                            .color(theme::text()),
                                        );
                                        ui.label(
                                            egui::RichText::new(file.status.label())
                                                .font(theme::body(11.0))
                                                .color(color),
                                        );
                                    });
                                    let detail = if file.reason.is_empty() {
                                        file.actions.join(" ・ ")
                                    } else {
                                        format!("{} ・ {}", file.reason, file.actions.join(" ・ "))
                                    };
                                    if !detail.is_empty() {
                                        ui.label(
                                            egui::RichText::new(shorten(
                                                &format!("    {detail}"),
                                                150,
                                            ))
                                            .font(theme::body(10.0))
                                            .color(theme::muted_fg()),
                                        );
                                    }
                                }
                                for folder in &report.folders {
                                    ui.horizontal(|ui| {
                                        theme::dot(ui, status_color(folder.status));
                                        ui.label(
                                            egui::RichText::new(shorten(
                                                &format!("フォルダ: {}", folder.source.display()),
                                                62,
                                            ))
                                            .font(theme::mono(11.5))
                                            .color(theme::text()),
                                        );
                                        ui.label(
                                            egui::RichText::new(folder.status.label())
                                                .font(theme::body(11.0))
                                                .color(status_color(folder.status)),
                                        );
                                    });
                                    if !folder.reason.is_empty() {
                                        ui.label(
                                            egui::RichText::new(format!("    {}", folder.reason))
                                                .font(theme::body(11.0))
                                                .color(theme::muted_fg()),
                                        );
                                    }
                                }
                            });
                    } else if let Some(errors) = self.progress.errors().into_iter().next() {
                        ui.label(
                            egui::RichText::new("コピーに失敗しました")
                                .font(theme::body(13.0))
                                .color(theme::danger())
                                .strong(),
                        );
                        ui.add_space(6.0);
                        theme::mono_label(ui, errors);
                    } else if self.failed > 0 {
                        ui.label(
                            egui::RichText::new(format!(
                                "{} 件のコピーに失敗しました",
                                self.failed
                            ))
                            .font(theme::body(13.0))
                            .color(theme::danger())
                            .strong(),
                        );
                        ui.add_space(6.0);
                        for error in self.progress.errors() {
                            theme::mono_label(ui, error);
                        }
                    } else {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 36.0;
                            theme::stat(ui, &self.copied.to_string(), "コピー", theme::text());
                            theme::stat(
                                ui,
                                &self.skipped.to_string(),
                                "スキップ",
                                theme::muted_fg(),
                            );
                            theme::stat(
                                ui,
                                &self.failed.to_string(),
                                "失敗",
                                if self.failed > 0 {
                                    theme::danger()
                                } else {
                                    theme::faint()
                                },
                            );
                        });
                        if self.copied == 0 && self.skipped > 0 {
                            ui.add_space(8.0);
                            theme::muted(
                                ui,
                                "コピー先に同名のファイルがあったため、すべてスキップしました。",
                            );
                        }
                    }
                    ui.add_space((ui.available_height() - 34.0).max(8.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::primary(ui, "閉じる").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });
                });
            });
    }

    fn draw_error(&mut self, ctx: &egui::Context) {
        let message = self.error.clone().unwrap_or_default();
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(theme::bg())
                    .inner_margin(egui::Margin::same(20.0)),
            )
            .show(ctx, |ui| {
                theme::card(ui, |ui| {
                    theme::heading(ui, "実行できません");
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(message)
                            .font(theme::body(12.5))
                            .color(theme::muted_fg()),
                    );
                    ui.add_space(14.0);
                    if theme::primary(ui, "設定を開く").clicked() {
                        self.error = None;
                        self.view = View::Settings;
                    }
                });
            });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_worker();
        self.handle_file_drop(ctx);
        // Repaint the whole canvas each frame so switching views never leaves
        // remnants of the previous screen around the panels.
        ctx.layer_painter(egui::LayerId::background()).rect_filled(
            ctx.screen_rect(),
            0.0,
            theme::bg(),
        );
        match self.view {
            View::Settings => self.draw_settings(ctx),
            View::Run => {
                if self.error.is_some() {
                    self.draw_error(ctx);
                } else {
                    egui::CentralPanel::default()
                        .frame(
                            egui::Frame::none()
                                .fill(theme::bg())
                                .inner_margin(egui::Margin::same(20.0)),
                        )
                        .show(ctx, |ui| {
                            ui.vertical_centered(|ui| {
                                ui.add_space(80.0);
                            });
                        });
                    self.draw_confirm(ctx);
                    if self.pending.is_none() && !self.started {
                        self.draw_error(ctx);
                    }
                }
            }
            View::Progress => self.draw_progress(ctx),
            View::Result => self.draw_result(ctx),
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(120));
    }
}

/// Keep one-line labels readable without letting them wrap the layout.
fn shorten(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn human_size(bytes: u64) -> String {
    let mut value = bytes as f64;
    let mut unit = "B";
    for candidate in ["KB", "MB", "GB", "TB"] {
        if value < 1024.0 {
            break;
        }
        value /= 1024.0;
        unit = candidate;
    }
    if unit == "B" {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {unit}")
    }
}

fn status_color(status: verify::Status) -> egui::Color32 {
    match status {
        verify::Status::Verified | verify::Status::Moved => theme::success(),
        verify::Status::Mismatch | verify::Status::MoveFailed => {
            egui::Color32::from_rgb(190, 40, 40)
        }
        verify::Status::Protected | verify::Status::Changed => egui::Color32::from_rgb(180, 110, 0),
        verify::Status::ExistingSkipped => theme::warn(),
    }
}

fn open_with_default(path: &std::path::Path) -> std::io::Result<()> {
    std::process::Command::new("cmd")
        .args(["/c", "start", "", &path.to_string_lossy()])
        .spawn()
        .map(|_| ())
}

/// Remove every "Send To" entry this app owns (used before uninstalling).
pub fn remove_send_to() -> anyhow::Result<usize> {
    let send_to = crate::shortcuts::send_to_dir()
        .ok_or_else(|| anyhow::anyhow!("send to が見つかりません"))?;
    let mut removed = 0usize;
    if let Ok(entries) = std::fs::read_dir(&send_to) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let owned = name == "ドライブに一括コピー.lnk"
                || name == "ドライブに一括コピー（設定）.lnk"
                || name.starts_with("ドライブに一括コピー - ")
                || name == "E F G に一括コピー.lnk"
                || name == "E F G に一括コピー（設定）.lnk"
                || name.starts_with("E F G に一括コピー - ");
            if name.ends_with(".lnk") && owned && std::fs::remove_file(entry.path()).is_ok() {
                removed += 1;
            }
        }
    }
    Ok(removed)
}

/// Recreate the two "send to" entries plus one entry per preset.
///
/// The names are drive agnostic: which drives receive the copy is decided by
/// the preset, not by the shortcut name.
pub fn sync_send_to(settings: &Settings) -> anyhow::Result<()> {
    let send_to = crate::shortcuts::send_to_dir()
        .ok_or_else(|| anyhow::anyhow!("send to が見つかりません"))?;
    let target = crate::shortcuts::launcher_target();
    let generic_preset_prefix = "ドライブに一括コピー - ";

    // Remove the old E/F/G names and shortcuts of deleted presets so the menu
    // never keeps two copies of the same action.
    let mut removed = 0usize;
    if let Ok(entries) = std::fs::read_dir(&send_to) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let legacy = name == "E F G に一括コピー.lnk"
                || name == "E F G に一括コピー（設定）.lnk"
                || name.starts_with("E F G に一括コピー - ");
            let stale_preset = name.starts_with(generic_preset_prefix)
                && name.ends_with(".lnk")
                && !settings
                    .presets
                    .iter()
                    .any(|preset| name == format!("{generic_preset_prefix}{}.lnk", preset.name));
            if name.ends_with(".lnk") && (legacy || stale_preset) {
                if std::fs::remove_file(entry.path()).is_ok() {
                    removed += 1;
                }
            }
        }
    }
    let _ = removed;

    crate::shortcuts::create_shortcut(
        &send_to.join("ドライブに一括コピー.lnk"),
        &target,
        "",
        "既定パターンを1回で実行",
        None,
    )?;
    crate::shortcuts::create_shortcut(
        &send_to.join("ドライブに一括コピー（設定）.lnk"),
        &target,
        "-OpenSettings",
        "設定画面を開く",
        None,
    )?;
    for preset in &settings.presets {
        let name = format!("{generic_preset_prefix}{}.lnk", preset.name);
        let arguments = format!("-Preset \"{}\"", preset.name);
        crate::shortcuts::create_shortcut(
            &send_to.join(name),
            &target,
            &arguments,
            "プリセットへコピー",
            None,
        )?;
    }
    Ok(())
}
