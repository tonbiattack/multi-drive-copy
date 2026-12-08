//! Shared visual language for the DriveFlow windows.
//!
//! The app is a small utility that should feel at home next to Explorer and
//! Windows Settings: cool neutral canvas, white working surface, one accent
//! colour, and quiet typography. Everything here is a token so the screens
//! stay consistent instead of hand-tuning each widget.

use eframe::egui;

const LIGHT_BG: egui::Color32 = egui::Color32::from_rgb(0xF5, 0xF6, 0xF8);
const LIGHT_SURFACE: egui::Color32 = egui::Color32::from_rgb(0xFF, 0xFF, 0xFF);
const LIGHT_BORDER: egui::Color32 = egui::Color32::from_rgb(0xE1, 0xE5, 0xEB);
const LIGHT_BORDER_STRONG: egui::Color32 = egui::Color32::from_rgb(0xCF, 0xD5, 0xDE);
const LIGHT_TEXT: egui::Color32 = egui::Color32::from_rgb(0x1B, 0x21, 0x2C);
const LIGHT_MUTED: egui::Color32 = egui::Color32::from_rgb(0x66, 0x70, 0x80);
const LIGHT_FAINT: egui::Color32 = egui::Color32::from_rgb(0x93, 0x9C, 0xAA);
const LIGHT_ACCENT: egui::Color32 = egui::Color32::from_rgb(0x25, 0x63, 0xEB);
const LIGHT_ACCENT_HOVER: egui::Color32 = egui::Color32::from_rgb(0x1D, 0x4E, 0xD8);
const LIGHT_ACCENT_TINT: egui::Color32 = egui::Color32::from_rgb(0xEA, 0xF0, 0xFE);
const LIGHT_ACCENT_BORDER: egui::Color32 = egui::Color32::from_rgb(0xB9, 0xCD, 0xFB);
const LIGHT_SUCCESS: egui::Color32 = egui::Color32::from_rgb(0x0F, 0x8A, 0x4B);
const LIGHT_SUCCESS_TINT: egui::Color32 = egui::Color32::from_rgb(0xE8, 0xF7, 0xEE);
const LIGHT_WARN: egui::Color32 = egui::Color32::from_rgb(0x9A, 0x5B, 0x08);
const LIGHT_WARN_TINT: egui::Color32 = egui::Color32::from_rgb(0xFD, 0xF3, 0xE2);
const LIGHT_DANGER: egui::Color32 = egui::Color32::from_rgb(0xC0, 0x36, 0x36);
const LIGHT_DANGER_TINT: egui::Color32 = egui::Color32::from_rgb(0xFC, 0xEB, 0xEB);

const DARK_BG: egui::Color32 = egui::Color32::from_rgb(0x12, 0x15, 0x1B);
const DARK_SURFACE: egui::Color32 = egui::Color32::from_rgb(0x1A, 0x1E, 0x26);
const DARK_BORDER_STRONG: egui::Color32 = egui::Color32::from_rgb(0x3B, 0x43, 0x51);
const DARK_BORDER: egui::Color32 = egui::Color32::from_rgb(0x2B, 0x31, 0x3C);
const DARK_TEXT: egui::Color32 = egui::Color32::from_rgb(0xE7, 0xEA, 0xF0);
const DARK_MUTED: egui::Color32 = egui::Color32::from_rgb(0xA4, 0xAD, 0xBA);
const DARK_FAINT: egui::Color32 = egui::Color32::from_rgb(0x74, 0x7E, 0x8C);
const DARK_ACCENT_HOVER: egui::Color32 = egui::Color32::from_rgb(0x6A, 0xA3, 0xF8);
const DARK_ACCENT_TINT: egui::Color32 = egui::Color32::from_rgb(0x1B, 0x26, 0x38);
const DARK_ACCENT_BORDER: egui::Color32 = egui::Color32::from_rgb(0x2F, 0x4C, 0x79);
const DARK_ACCENT: egui::Color32 = egui::Color32::from_rgb(0x4C, 0x8D, 0xF6);
const DARK_SUCCESS_TINT: egui::Color32 = egui::Color32::from_rgb(0x18, 0x2A, 0x21);
const DARK_SUCCESS: egui::Color32 = egui::Color32::from_rgb(0x4A, 0xC4, 0x86);
const DARK_WARN_TINT: egui::Color32 = egui::Color32::from_rgb(0x2C, 0x25, 0x16);
const DARK_WARN: egui::Color32 = egui::Color32::from_rgb(0xE0, 0xA8, 0x50);
const DARK_DANGER_TINT: egui::Color32 = egui::Color32::from_rgb(0x33, 0x1B, 0x1C);
const DARK_DANGER: egui::Color32 = egui::Color32::from_rgb(0xEC, 0x70, 0x66);

static DARK_MODE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_dark(dark: bool) {
    DARK_MODE.store(dark, std::sync::atomic::Ordering::Relaxed);
}
pub fn is_dark() -> bool {
    DARK_MODE.load(std::sync::atomic::Ordering::Relaxed)
}
fn pick(light: egui::Color32, dark: egui::Color32) -> egui::Color32 {
    if is_dark() { dark } else { light }
}

pub fn bg() -> egui::Color32 {
    pick(LIGHT_BG, DARK_BG)
}
pub fn surface() -> egui::Color32 {
    pick(LIGHT_SURFACE, DARK_SURFACE)
}
pub fn border() -> egui::Color32 {
    pick(LIGHT_BORDER, DARK_BORDER)
}
pub fn border_strong() -> egui::Color32 {
    pick(LIGHT_BORDER_STRONG, DARK_BORDER_STRONG)
}
pub fn text() -> egui::Color32 {
    pick(LIGHT_TEXT, DARK_TEXT)
}
pub fn muted_fg() -> egui::Color32 {
    pick(LIGHT_MUTED, DARK_MUTED)
}
pub fn faint() -> egui::Color32 {
    pick(LIGHT_FAINT, DARK_FAINT)
}
pub fn accent() -> egui::Color32 {
    pick(LIGHT_ACCENT, DARK_ACCENT)
}
pub fn accent_hover() -> egui::Color32 {
    pick(LIGHT_ACCENT_HOVER, DARK_ACCENT_HOVER)
}
pub fn accent_tint() -> egui::Color32 {
    pick(LIGHT_ACCENT_TINT, DARK_ACCENT_TINT)
}
pub fn accent_border() -> egui::Color32 {
    pick(LIGHT_ACCENT_BORDER, DARK_ACCENT_BORDER)
}
pub fn success() -> egui::Color32 {
    pick(LIGHT_SUCCESS, DARK_SUCCESS)
}
pub fn success_tint() -> egui::Color32 {
    pick(LIGHT_SUCCESS_TINT, DARK_SUCCESS_TINT)
}
pub fn warn() -> egui::Color32 {
    pick(LIGHT_WARN, DARK_WARN)
}
pub fn warn_tint() -> egui::Color32 {
    pick(LIGHT_WARN_TINT, DARK_WARN_TINT)
}
pub fn danger() -> egui::Color32 {
    pick(LIGHT_DANGER, DARK_DANGER)
}
pub fn danger_tint() -> egui::Color32 {
    pick(LIGHT_DANGER_TINT, DARK_DANGER_TINT)
}
/// Neutral hover wash behind rows.
pub fn hover_fill() -> egui::Color32 {
    pick(
        egui::Color32::from_rgb(0xF0, 0xF3, 0xF8),
        egui::Color32::from_rgb(0x24, 0x2A, 0x35),
    )
}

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

    let mut visuals = if is_dark() {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.panel_fill = self::bg();
    visuals.window_fill = self::surface();
    visuals.extreme_bg_color = self::surface();
    visuals.faint_bg_color = self::bg();
    visuals.window_rounding = egui::Rounding::same(RADIUS_LG);
    visuals.menu_rounding = egui::Rounding::same(RADIUS);
    visuals.selection.bg_fill = self::accent_tint();
    visuals.selection.stroke = egui::Stroke::new(1.0, self::accent());
    visuals.hyperlink_color = self::accent();
    visuals.window_stroke = egui::Stroke::new(1.0, self::border());

    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_fill = self::surface();
    widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, self::border());
    widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, self::muted_fg());
    widgets.noninteractive.rounding = egui::Rounding::same(RADIUS);
    widgets.inactive.bg_fill = self::surface();
    widgets.inactive.weak_bg_fill = self::surface();
    widgets.inactive.bg_stroke = egui::Stroke::new(1.0, self::border_strong());
    widgets.inactive.fg_stroke = egui::Stroke::new(1.0, self::text());
    widgets.inactive.rounding = egui::Rounding::same(RADIUS);
    widgets.hovered.bg_fill = self::surface();
    widgets.hovered.weak_bg_fill = self::hover_fill();
    widgets.hovered.bg_stroke = egui::Stroke::new(1.0, self::accent_border());
    widgets.hovered.fg_stroke = egui::Stroke::new(1.0, self::text());
    widgets.hovered.rounding = egui::Rounding::same(RADIUS);
    widgets.active.bg_fill = self::accent_tint();
    widgets.active.weak_bg_fill = self::accent_tint();
    widgets.active.bg_stroke = egui::Stroke::new(1.0, self::accent());
    widgets.active.fg_stroke = egui::Stroke::new(1.0, self::accent());
    widgets.active.rounding = egui::Rounding::same(RADIUS);
    widgets.open.bg_fill = self::surface();
    widgets.open.bg_stroke = egui::Stroke::new(1.0, self::border_strong());
    widgets.open.rounding = egui::Rounding::same(RADIUS);

    style.visuals = visuals;
    ctx.set_style(style);
}

pub fn heading(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.label(
        egui::RichText::new(text.into())
            .font(body(19.0))
            .color(self::text())
            .strong(),
    );
}

pub fn subheading(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.label(
        egui::RichText::new(text.into())
            .font(body(12.0))
            .color(self::muted_fg()),
    );
}

pub fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(6.0);
    ui.label(
        egui::RichText::new(title)
            .font(body(13.0))
            .color(self::text())
            .strong(),
    );
    ui.add_space(2.0);
}

pub fn field_label(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .font(body(11.5))
            .color(self::muted_fg()),
    );
}

pub fn muted(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.label(
        egui::RichText::new(text.into())
            .font(body(11.5))
            .color(self::muted_fg()),
    );
}

pub fn mono_label(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.label(
        egui::RichText::new(text.into())
            .font(mono(11.5))
            .color(self::faint()),
    );
}

pub fn hairline(ui: &mut egui::Ui) {
    ui.add_space(4.0);
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, self::border());
    ui.add_space(4.0);
}

pub fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::none()
        .fill(self::surface())
        .stroke(egui::Stroke::new(1.0, self::border()))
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
    .fill(self::accent())
    .rounding(egui::Rounding::same(RADIUS))
    .min_size(egui::vec2(0.0, 32.0));
    ui.add(button)
}

/// Outlined button for a secondary action.
pub fn ghost(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let button = egui::Button::new(
        egui::RichText::new(text)
            .font(body(13.0))
            .color(self::text()),
    )
    .fill(self::surface())
    .stroke(egui::Stroke::new(1.0, self::border_strong()))
    .rounding(egui::Rounding::same(RADIUS))
    .min_size(egui::vec2(0.0, 32.0));
    ui.add(button)
}

/// Quiet destructive action; the caller keeps the wording explicit.
pub fn danger_text(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(
            egui::RichText::new(text)
                .font(body(12.5))
                .color(self::danger()),
        )
        .fill(egui::Color32::TRANSPARENT)
        .stroke(egui::Stroke::NONE)
        .rounding(egui::Rounding::same(RADIUS)),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn dot(ui: &mut egui::Ui, color: egui::Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 3.5, color);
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
    response
        .clone()
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let rounding = egui::Rounding::same(RADIUS);
    if selected {
        painter.rect_filled(rect, rounding, self::accent_tint());
        painter.rect_stroke(
            rect,
            rounding,
            egui::Stroke::new(1.0, self::accent_border()),
        );
    } else if response.hovered() {
        painter.rect_filled(rect, rounding, self::hover_fill());
    }
    let name_color = if selected {
        self::accent()
    } else {
        self::text()
    };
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
        self::muted_fg(),
    );
    if is_default {
        painter.text(
            rect.right_top() + egui::vec2(-12.0, 9.0),
            egui::Align2::RIGHT_TOP,
            "既定",
            body(10.5),
            self::faint(),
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
    response
        .clone()
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let painter = ui.painter().with_clip_rect(rect.shrink(4.0));
    let rounding = egui::Rounding::same(RADIUS);
    let (fill, stroke, letter_color) = if checked {
        (
            self::accent_tint(),
            egui::Stroke::new(1.0, self::accent()),
            self::accent(),
        )
    } else if offline {
        (
            self::bg(),
            egui::Stroke::new(1.0, self::border()),
            self::faint(),
        )
    } else {
        (
            self::surface(),
            egui::Stroke::new(1.0, self::border_strong()),
            self::text(),
        )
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
            self::muted_fg(),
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
        ui.label(
            egui::RichText::new(label)
                .font(body(11.0))
                .color(self::muted_fg()),
        );
    });
}
