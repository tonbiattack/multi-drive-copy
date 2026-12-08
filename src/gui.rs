//! The egui front end: preset settings, run confirmation, progress and the
//! verification result window.

use crate::cli;
use crate::config::{self, Preset, Settings, StartupMode};
use crate::engine::{self, ConflictPolicy, CopyProgress, Plan};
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
    recycle: bool,
    is_default: bool,
    status: String,
    // Run state.
    sources: Vec<PathBuf>,
    pending: Option<Pending>,
    confirm_open: bool,
    policy: ConflictPolicy,
    recycle_flag: bool,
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
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([860.0, 660.0])
            .with_min_inner_size([640.0, 480.0])
            .with_title("DriveFlow")
        // Explorer の「送る」は 32,767 文字の上限がある。ドロップはその制限を受けない。
        .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native(
        "DriveFlow",
        options,
        Box::new(move |cc| {
            install_fonts(&cc.egui_ctx);
            Ok(Box::new(App::new(startup, sources, recycle_flag)))
        }),
    )
}

fn install_fonts(ctx: &egui::Context) {
    let candidates = [
        r"C:\Windows\Fonts\YuGothM.ttc",
        r"C:\Windows\Fonts\meiryo.ttc",
        r"C:\Windows\Fonts\msgothic.ttc",
        r"C:\Windows\Fonts\segoeui.ttf",
    ];
    let mut fonts = egui::FontDefinitions::default();
    for candidate in candidates {
        if let Ok(bytes) = std::fs::read(candidate) {
            fonts
                .font_data
                .insert("system".to_string(), egui::FontData::from_owned(bytes));
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "system".to_string());
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .push("system".to_string());
            break;
        }
    }
    ctx.set_fonts(fonts);
    ctx.set_visuals(egui::Visuals::light());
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
            recycle: false,
            is_default: false,
            status: String::new(),
            sources,
            pending: None,
            confirm_open: false,
            policy: ConflictPolicy::Skip,
            recycle_flag,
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
                let needs_confirm = !plan.conflicts.is_empty()
                    || !plan.zip_conflicts.is_empty()
                    || !missing.is_empty();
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
        *result_slot.lock().unwrap() = None;
        self.worker = Some(std::thread::spawn(move || {
            let outcome = engine::execute(&pending.plan, policy, &progress);
            let mut report = None;
            if recycle && !outcome.cancelled && outcome.failed.is_empty() {
                let mut verified = verify::verify(&sources, &outcome.written);
                // 1 クリックで終わらせるため、全件一致していればそのままごみ箱へ移す。
                if verified.all_verified() {
                    verify::move_verified_to_recycle_bin(&mut verified);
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
                        .stroke(egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(30, 120, 220)))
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
            self.is_default = self.settings.default_preset == preset.name;
        } else {
            self.name.clear();
            self.relative.clear();
            self.drives = config::DEFAULT_DRIVES.to_vec();
            self.recycle = false;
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
                self.status = format!("保存しました: {}", preset.name);
                let _ = sync_send_to(&self.settings);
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
        if !self.confirm_open {
            return;
        }
        let mut open = self.confirm_open;
        let mut start = false;
        let mut cancel = false;
        egui::Window::new("実行確認")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                if let Some(pending) = &self.pending {
                    if !pending.missing.is_empty() {
                        ui.label(format!(
                            "未接続のドライブをスキップします: {}",
                            pending.missing
                        ));
                    }
                    if !pending.plan.conflicts.is_empty() {
                        ui.label(format!(
                            "コピー先に {} 件の既存ファイルがあります。",
                            pending.plan.conflicts.len()
                        ));
                        egui::ScrollArea::vertical()
                            .max_height(120.0)
                            .show(ui, |ui| {
                                for path in pending.plan.conflicts.iter().take(50) {
                                    ui.small(path.display().to_string());
                                }
                            });
                        ui.separator();
                        ui.label("既存ファイルの扱い:");
                        ui.radio_value(&mut self.policy, ConflictPolicy::Overwrite, "上書き");
                        ui.radio_value(&mut self.policy, ConflictPolicy::Skip, "スキップ");
                        ui.radio_value(&mut self.policy, ConflictPolicy::Rename, "別名で保存");
                    }
                    if !pending.plan.zip_conflicts.is_empty() {
                        ui.colored_label(
                            egui::Color32::from_rgb(180, 120, 0),
                            format!(
                                "同名の ZIP が {} 件あります。",
                                pending.plan.zip_conflicts.len()
                            ),
                        );
                    }
                    ui.separator();
                    ui.label(format!(
                        "{} 件のファイル / {} をコピーします。",
                        pending.plan.files.len(),
                        human_size(pending.plan.total_bytes)
                    ));
                    if self.recycle_flag {
                        ui.label("コピー後に検証し、コピー元をごみ箱へ移動します。");
                    }
                    ui.horizontal(|ui| {
                        if ui.button("実行").clicked() {
                            start = true;
                        }
                        if ui.button("中止").clicked() {
                            cancel = true;
                        }
                    });
                }
            });
        if start {
            self.start_copy();
        } else if cancel || !open {
            self.pending = None;
            self.confirm_open = false;
        }
    }

    fn draw_settings(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("presets")
            .resizable(true)
            .default_width(250.0)
            .min_width(190.0)
            .show(ctx, |ui| {
                ui.heading("DriveFlow");
                ui.small("コピー先のプリセット");
                let names: Vec<(usize, String, bool)> = self
                    .settings
                    .presets
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        let marker = if self.settings.default_preset == p.name {
                            "★ "
                        } else {
                            ""
                        };
                        (i, format!("{marker}{}", p.name), self.selected == Some(i))
                    })
                    .collect();
                for (index, label, selected) in names {
                    if ui.selectable_label(selected, label).clicked() {
                        self.selected = Some(index);
                        self.sync_editor_from_selection();
                    }
                }
                ui.separator();
                if ui.button("新規").clicked() {
                    self.selected = None;
                    self.sync_editor_from_selection();
                    self.status.clear();
                }
                if ui.button("削除").clicked() {
                    self.delete_selected();
                }
                ui.separator();
                ui.small(
                    "右クリックの「送る」から実行すると、\n文字どおり1回でコピーまで終わります。",
                );
            });

        if ctx.input(|i| i.screen_rect.width()) >= 1050.0 {
            egui::SidePanel::right("hints")
                .resizable(false)
                .default_width(270.0)
                .show(ctx, |ui| {
                    ui.add_space(6.0);
                    ui.heading("使い方");
                    ui.add_space(6.0);
                    ui.label("1. プリセットを作る");
                    ui.add_space(4.0);
                    ui.label("2. 保存先とドライブを選ぶ");
                    ui.add_space(4.0);
                    ui.label("3. 「既定にする」を有効にして保存");
                    ui.add_space(4.0);
                    ui.label("4. 「送る」から 1 回で実行");
                    ui.add_space(4.0);
                    ui.label("5. 大量のファイルはこの画面にドロップ");
                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(4.0);
                    ui.small("・初回だけ実行確認があります");
                    ui.small("・検証成功分だけごみ箱へ");
                    ui.small("・260 文字超の長いパスに対応");
                    ui.small("・未接続は接続済みだけに");
                    ui.small("・ドロップは文字数上限なし");
                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(4.0);
                    ui.small(format!("DriveFlow {}", env!("CARGO_PKG_VERSION")));
                });
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading(if self.selected.is_some() {
                "プリセットの編集"
            } else {
                "新しいプリセット"
            });
            egui::Grid::new("editor")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    ui.label("名前");
                    ui.text_edit_singleline(&mut self.name);
                    ui.end_row();
                    ui.label("保存先の相対パス");
                    ui.text_edit_singleline(&mut self.relative);
                    ui.end_row();
                    ui.label("コピー先ドライブ");
                    ui.vertical(|ui| {
                        let mut refresh = false;
                        ui.horizontal_wrapped(|ui| {
                            for letter in self.available.clone() {
                                let mut checked = self.drives.contains(&letter);
                                if ui
                                    .toggle_value(&mut checked, crate::drives::label(letter))
                                    .changed()
                                {
                                    if checked {
                                        self.drives.push(letter);
                                    } else {
                                        self.drives.retain(|current| *current != letter);
                                    }
                                }
                            }
                            if self.available.is_empty() {
                                ui.label("ドライブが見つかりません");
                            }
                            if ui.small_button("再検出").clicked() {
                                refresh = true;
                            }
                        });
                        if refresh {
                            self.available = crate::drives::available();
                        }
                        // Remembered letters that are offline right now stay visible.
                        let offline: Vec<char> = self
                            .drives
                            .iter()
                            .copied()
                            .filter(|letter| !self.available.contains(letter))
                            .collect();
                        if !offline.is_empty() {
                            ui.small(format!(
                                "未接続: {}（設定には保存されます）",
                                crate::drives::list_label(&offline)
                            ));
                        }
                        ui.small("未指定なら E: F: G: を使います");
                    });
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(
                        &mut self.recycle,
                        "コピー後、検証してからコピー元をごみ箱へ移動",
                    );
                    ui.end_row();
                    ui.label("");
                    ui.vertical(|ui| {
                        ui.checkbox(&mut self.is_default, "このパターンを既定にする");
                        ui.small("「送る」→ ドライブに一括コピー だけで実行できる");
                    });
                    ui.end_row();
                });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("保存").clicked() {
                    self.save_editor();
                }
                if ui.button("保存して送るを更新").clicked() {
                    self.save_editor();
                    self.status = "「送る」を更新しました。".to_string();
                }
            });
            ui.horizontal(|ui| {
                if ui.button("「送る」項目を削除").clicked() {
                    match remove_send_to() {
                        Ok(count) => {
                            self.status = format!("「送る」項目を {count} 件削除しました。")
                        }
                        Err(error) => self.status = format!("削除できませんでした: {error}"),
                    }
                }
            });
            ui.separator();
            ui.label(&self.status);
            ui.add_space(6.0);
            ui.small(format!(
                "設定ファイル: {}　（バージョン {}）",
                config::settings_display(),
                env!("CARGO_PKG_VERSION")
            ));
            if let Some(preset) = self.selection().cloned() {
                ui.small(format!(
                    "コピー先: {} （{}）",
                    preset.relative_display(),
                    crate::drives::list_label(&preset.drive_letters())
                ));
            }
        });
    }

    fn draw_progress(&mut self, ctx: &egui::Context) {
        let percent = self.progress.percent();
        let current = self.progress.current();
        let files_done = self.progress.files_done.load(Ordering::Relaxed);
        let files_total = self.progress.files_total.load(Ordering::Relaxed);
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("コピーしています");
            ui.add(
                egui::ProgressBar::new(percent / 100.0)
                    .show_percentage()
                    .desired_width(f32::INFINITY),
            );
            ui.label(format!(
                "{} / {} 件 ・ {} / {}",
                files_done,
                files_total,
                human_size(self.progress.bytes_done.load(Ordering::Relaxed)),
                human_size(self.progress.bytes_total.load(Ordering::Relaxed))
            ));
            ui.separator();
            ui.label(current);
            ui.separator();
            if ui.button("キャンセル").clicked() {
                self.progress.cancel.store(true, Ordering::Relaxed);
            }
        });
    }

    fn draw_result(&mut self, ctx: &egui::Context) {
        let report = self.report.clone();
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("コピー結果と検証");
                if let Some(path) = report.as_ref().and_then(|r| r.log_path.as_ref()) {
                    if ui.button("ログを開く").clicked() {
                        let _ = open_with_default(path);
                    }
                }
            });
            ui.separator();
            if let Some(report) = &report {
                ui.label(format!(
                    "対象: {} 件 / 検証成功: {} 件 / 移動済み: {} 件",
                    report.files.len(),
                    report.successful(),
                    report.moved_files()
                ));
                ui.label(format!(
                    "不一致: {} 件 / 保護: {} 件 / 変更: {} 件 / 移動失敗: {} 件",
                    report.count(verify::Status::Mismatch),
                    report.count(verify::Status::Protected),
                    report.count(verify::Status::Changed),
                    report.count(verify::Status::MoveFailed)
                ));
                ui.label(format!(
                    "移動可能サイズ: {}",
                    human_size(report.movable_bytes())
                ));
                let can_move = report.verified_files() > 0
                    && report.files.iter().all(|f| {
                        matches!(f.status, verify::Status::Verified | verify::Status::Moved)
                    });
                if can_move && self.recycle_flag {
                    if ui.button("検証済みの元データをごみ箱へ移動").clicked() {
                        if let Some(current) = self.report.as_mut() {
                            verify::move_verified_to_recycle_bin(current);
                            if let Err(error) = verify::write_log(current) {
                                eprintln!("ログを書けませんでした: {error}");
                            }
                        }
                    }
                }
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for file in &report.files {
                        let color = status_color(file.status);
                        ui.horizontal(|ui| {
                            ui.colored_label(color, format!("[{}]", file.status.label()));
                            ui.label(file.source.display().to_string());
                        });
                        if !file.reason.is_empty() {
                            ui.small(format!("  {}", file.reason));
                        }
                        for action in &file.actions {
                            ui.small(format!("  {action}"));
                        }
                        ui.separator();
                    }
                    for folder in &report.folders {
                        ui.horizontal(|ui| {
                            ui.colored_label(
                                status_color(folder.status),
                                format!("[{}]", folder.status.label()),
                            );
                            ui.label(format!("フォルダ: {}", folder.source.display()));
                        });
                        if !folder.reason.is_empty() {
                            ui.small(format!("  {}", folder.reason));
                        }
                    }
                });
            } else if let Some(errors) = self.progress.errors().into_iter().next() {
                ui.colored_label(egui::Color32::RED, "コピーに失敗しました");
                ui.label(errors);
            } else {
                if self.failed > 0 {
                    ui.colored_label(
                        egui::Color32::RED,
                        format!("{} 件のコピーに失敗しました", self.failed),
                    );
                    for error in self.progress.errors() {
                        ui.small(error);
                    }
                } else {
                    ui.label(format!(
                        "コピーしました: {} 件（スキップ {} 件）",
                        self.copied, self.skipped
                    ));
                }
            }
            ui.separator();
            if ui.button("閉じる").clicked() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
    }

    fn draw_error(&mut self, ctx: &egui::Context) {
        let message = self.error.clone().unwrap_or_default();
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("実行できません");
            ui.label(message);
            ui.separator();
            if ui.button("設定を開く").clicked() {
                self.error = None;
                self.view = View::Settings;
            }
        });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_worker();
        self.handle_file_drop(ctx);
        match self.view {
            View::Settings => {
                self.draw_settings(ctx);
                if self.sources.is_empty() {
                    return;
                }
                if !self.started {
                    egui::TopBottomPanel::bottom("run_bar").show(ctx, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(format!("{} 件を選択中", self.sources.len()));
                            if ui.button("この設定でコピー").clicked() {
                                if let Some(preset) = self.selection().cloned() {
                                    self.begin_run(&preset);
                                }
                            }
                        });
                    });
                }
            }
            View::Run => {
                if self.error.is_some() {
                    self.draw_error(ctx);
                } else {
                    // Keep a light backdrop behind the confirm dialog.
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(60.0);
                            ui.heading("実行の準備");
                            ui.label("内容を確認してから実行してください。");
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
        verify::Status::Verified | verify::Status::Moved => egui::Color32::from_rgb(20, 140, 60),
        verify::Status::Mismatch | verify::Status::MoveFailed => {
            egui::Color32::from_rgb(190, 40, 40)
        }
        verify::Status::Protected | verify::Status::Changed => egui::Color32::from_rgb(180, 110, 0),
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


