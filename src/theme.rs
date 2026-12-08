//! Shared visual language for the DriveFlow windows.
//!
//! The app is a small utility that should feel at home next to Explorer and
//! Windows Settings: cool neutral canvas, white working surface, one accent
//! colour, and quiet typography. Everything here is a token so the screens
//! stay consistent instead of hand-tuning each widget.

use eframe::egui;

pub const BG: egui::Color32 = egui::Color32::from_rgb(0xF5, 0xF6, 0xF8);
pub const SURFACE: egui::Color32 = egui::Color32::from_rgb(0xFF, 0xFF, 0xFF);
pub const BORDER: egui::Color32 = egui::Color32::from_rgb(0xE1, 0xE5, 0xEB);
pub const BORDER_STRONG: egui::Color32 = egui::Color32::from_rgb(0xCF, 0xD5, 0xDE);
pub const TEXT: egui::Color32 = egui::Color32::from_rgb(0x1B, 0x21, 0x2C);
pub const MUTED: egui::Color32 = egui::Color32::from_rgb(0x66, 0x70, 0x80);
pub const FAINT: egui::Color32 = egui::Color32::from_rgb(0x93, 0x9C, 0xAA);
pub const ACCENT: egui::Color32 = egui::Color32::from_rgb(0x25, 0x63, 0xEB);
pub const ACCENT_HOVER: egui::Color32 = egui::Color32::from_rgb(0x1D, 0x4E, 0xD8);
pub const ACCENT_TINT: egui::Color32 = egui::Color32::from_rgb(0xEA, 0xF0, 0xFE);
pub const ACCENT_BORDER: egui::Color32 = egui::Color32::from_rgb(0xB9, 0xCD, 0xFB);
pub const SUCCESS: egui::Color32 = egui::Color32::from_rgb(0x0F, 0x8A, 0x4B);
pub const SUCCESS_TINT: egui::Color32 = egui::Color32::from_rgb(0xE8, 0xF7, 0xEE);
pub const WARN: egui::Color32 = egui::Color32::from_rgb(0x9A, 0x5B, 0x08);
pub const WARN_TINT: egui::Color32 = egui::Color32::from_rgb(0xFD, 0xF3, 0xE2);
pub const DANGER: egui::Color32 = egui::Color32::from_rgb(0xC0, 0x36, 0x36);
pub const DANGER_TINT: egui::Color32 = egui::Color32::from_rgb(0xFC, 0xEB, 0xEB);

pub const RADIUS: f32 = 6.0;
pub const RADIUS_LG: f32 = 8.0;

pub fn body(size: f32) -> egui::FontId {
    egui::FontId::proportional(size)
}

pub fn mono(size: f32) -> egui::FontId {
    egui::FontId::monospace(size)
}

/// Install spacing, type scale and widget visuals once per window.
pub fn install(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.text_styles = [
        (egui::TextStyle::Heading, body(19.0)),
        (egui::TextStyle::Body, body(13.5)),
        (egui::TextStyle::Button, body(13.5)),
        (egui::TextStyle::Small, body(11.5)),
        (egui::TextStyle::Monospace, mono(12.0)),
    ]
    .into();
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.interact_size.y = 30.0;
    style.spacing.menu_margin = egui::Margin::same(6.0);

    let mut visuals = egui::Visuals::light();
    visuals.panel_fill = BG;
    visuals.window_fill = SURFACE;
    visuals.extreme_bg_color = SURFACE;
    visuals.faint_bg_color = BG;
    visuals.window_rounding = egui::Rounding::same(RADIUS_LG);
    visuals.menu_rounding = egui::Rounding::same(RADIUS);
    visuals.selection.bg_fill = ACCENT_TINT;
    visuals.selection.stroke = egui::Stroke::new(1.0, ACCENT);
    visuals.hyperlink_color = ACCENT;
    visuals.window_stroke = egui::Stroke::new(1.0, BORDER);

    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_fill = SURFACE;
    widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, BORDER);
    widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, MUTED);
    widgets.noninteractive.rounding = egui::Rounding::same(RADIUS);
    widgets.inactive.bg_fill = SURFACE;
    widgets.inactive.weak_bg_fill = SURFACE;
    widgets.inactive.bg_stroke = egui::Stroke::new(1.0, BORDER_STRONG);
    widgets.inactive.fg_stroke = egui::Stroke::new(1.0, TEXT);
    widgets.inactive.rounding = egui::Rounding::same(RADIUS);
    widgets.hovered.bg_fill = SURFACE;
    widgets.hovered.weak_bg_fill = egui::Color32::from_rgb(0xF0, 0xF3, 0xF8);
    widgets.hovered.bg_stroke = egui::Stroke::new(1.0, ACCENT_BORDER);
    widgets.hovered.fg_stroke = egui::Stroke::new(1.0, TEXT);
    widgets.hovered.rounding = egui::Rounding::same(RADIUS);
    widgets.active.bg_fill = ACCENT_TINT;
    widgets.active.weak_bg_fill = ACCENT_TINT;
    widgets.active.bg_stroke = egui::Stroke::new(1.0, ACCENT);
    widgets.active.fg_stroke = egui::Stroke::new(1.0, ACCENT);
    widgets.active.rounding = egui::Rounding::same(RADIUS);
    widgets.open.bg_fill = SURFACE;
    widgets.open.bg_stroke = egui::Stroke::new(1.0, BORDER_STRONG);
    widgets.open.rounding = egui::Rounding::same(RADIUS);

    style.visuals = visuals;
    ctx.set_style(style);
}

pub fn heading(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.label(
        egui::RichText::new(text.into())
            .font(body(19.0))
            .color(TEXT)
            .strong(),
    );
}

pub fn subheading(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.label(egui::RichText::new(text.into()).font(body(12.0)).color(MUTED));
}

pub fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(6.0);
    ui.label(
        egui::RichText::new(title)
            .font(body(13.0))
            .color(TEXT)
            .strong(),
    );
    ui.add_space(2.0);
}

pub fn field_label(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).font(body(11.5)).color(MUTED));
}

pub fn muted(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.label(egui::RichText::new(text.into()).font(body(11.5)).color(MUTED));
}

pub fn mono_label(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.label(
        egui::RichText::new(text.into())
            .font(mono(11.5))
            .color(FAINT),
    );
}

pub fn hairline(ui: &mut egui::Ui) {
    ui.add_space(4.0);
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, BORDER);
    ui.add_space(4.0);
}

pub fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::none()
        .fill(SURFACE)
        .stroke(egui::Stroke::new(1.0, BORDER))
        .rounding(egui::Rounding::same(RADIUS_LG))
        .inner_margin(egui::Margin::same(22.0))
        .show(ui, add);
}

pub fn field(ui: &mut egui::Ui, text: &mut String) -> egui::Response {
    let width = ui.available_width();
    ui.add_sized(
        [width, 32.0],
        egui::TextEdit::singleline(text)
            .font(body(13.5))
            .margin(egui::Margin::symmetric(9.0, 6.0))
            .desired_width(f32::INFINITY),
    )
}

/// Filled accent button: one primary action per screen.
pub fn primary(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let button = egui::Button::new(
        egui::RichText::new(text)
            .font(body(13.5))
            .color(egui::Color32::WHITE)
            .strong(),
    )
    .fill(ACCENT)
    .rounding(egui::Rounding::same(RADIUS))
    .min_size(egui::vec2(0.0, 32.0));
    ui.add(button)
}

/// Outlined button for a secondary action.
pub fn ghost(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let button = egui::Button::new(egui::RichText::new(text).font(body(13.0)).color(TEXT))
        .fill(SURFACE)
        .stroke(egui::Stroke::new(1.0, BORDER_STRONG))
        .rounding(egui::Rounding::same(RADIUS))
        .min_size(egui::vec2(0.0, 32.0));
    ui.add(button)
}

/// Quiet destructive action; the caller keeps the wording explicit.
pub fn danger_text(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(egui::RichText::new(text).font(body(12.5)).color(DANGER))
            .fill(egui::Color32::TRANSPARENT)
            .stroke(egui::Stroke::NONE)
            .rounding(egui::Rounding::same(RADIUS)),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn dot(ui: &mut egui::Ui, color: egui::Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
    ui.painter()
        .circle_filled(rect.center(), 3.5, color);
}

/// One row of the preset rail: name over path · drives.
pub fn preset_row(
    ui: &mut egui::Ui,
    name: &str,
    detail: &str,
    selected: bool,
    is_default: bool,
) -> egui::Response {
    let width = ui.available_width();
    let height = 46.0;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
    let painter = ui.painter().with_clip_rect(rect.shrink(6.0));
    response.clone().on_hover_cursor(egui::CursorIcon::PointingHand);
    let rounding = egui::Rounding::same(RADIUS);
    if selected {
        painter.rect_filled(rect, rounding, ACCENT_TINT);
        painter.rect_stroke(rect, rounding, egui::Stroke::new(1.0, ACCENT_BORDER));
    } else if response.hovered() {
        painter.rect_filled(rect, rounding, egui::Color32::from_rgb(0xF0, 0xF3, 0xF8));
    }
    let name_color = if selected { ACCENT } else { TEXT };
    painter.text(
        rect.left_top() + egui::vec2(12.0, 9.0),
        egui::Align2::LEFT_TOP,
        name,
        body(13.5),
        name_color,
    );
    painter.text(
        rect.left_top() + egui::vec2(12.0, 27.0),
        egui::Align2::LEFT_TOP,
        detail,
        body(11.0),
        MUTED,
    );
    if is_default {
        painter.text(
            rect.right_top() + egui::vec2(-12.0, 9.0),
            egui::Align2::RIGHT_TOP,
            "既定",
            body(10.5),
            FAINT,
        );
    }
    response
}

/// Drive chip: a letter plus the volume label, toggled on click.
pub fn drive_chip(
    ui: &mut egui::Ui,
    letter: char,
    label: Option<String>,
    checked: bool,
    offline: bool,
) -> egui::Response {
    let width = 56.0;
    let height = 44.0;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
    response.clone().on_hover_cursor(egui::CursorIcon::PointingHand);
    let painter = ui.painter().with_clip_rect(rect.shrink(4.0));
    let rounding = egui::Rounding::same(RADIUS);
    let (fill, stroke, letter_color) = if checked {
        (ACCENT_TINT, egui::Stroke::new(1.0, ACCENT), ACCENT)
    } else if offline {
        (BG, egui::Stroke::new(1.0, BORDER), FAINT)
    } else {
        (SURFACE, egui::Stroke::new(1.0, BORDER_STRONG), TEXT)
    };
    painter.rect_filled(rect, rounding, fill);
    painter.rect_stroke(rect, rounding, stroke);
    painter.text(
        rect.center_top() + egui::vec2(0.0, 6.0),
        egui::Align2::CENTER_TOP,
        format!("{letter}:"),
        body(14.5),
        letter_color,
    );
    if let Some(label) = label {
        painter.text(
            rect.center_bottom() + egui::vec2(0.0, -6.0),
            egui::Align2::CENTER_BOTTOM,
            label,
            body(10.0),
            MUTED,
        );
    }
    response
}

pub fn stat(ui: &mut egui::Ui, value: &str, label: &str, color: egui::Color32) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(
            egui::RichText::new(value)
                .font(body(20.0))
                .color(color)
                .strong(),
        );
        ui.label(egui::RichText::new(label).font(body(11.0)).color(MUTED));
    });
}
