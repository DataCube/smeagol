use crate::models::HttpMethod;
use egui::style::ScrollStyle;
use egui::{Color32, CornerRadius, FontFamily, FontId, Margin, Stroke, TextStyle, Vec2, Visuals};

pub const ACCENT_ORANGE: Color32 = Color32::from_rgb(255, 108, 55);
pub const ACCENT_ORANGE_HOVER: Color32 = Color32::from_rgb(255, 130, 82);
pub const COLLECTION_TEAL: Color32 = Color32::from_rgb(78, 196, 206);
pub const SUCCESS_GREEN: Color32 = Color32::from_rgb(73, 204, 144);
pub const DANGER_RED: Color32 = Color32::from_rgb(240, 82, 82);
pub const WARN_AMBER: Color32 = Color32::from_rgb(245, 166, 35);
pub const INFO_BLUE: Color32 = Color32::from_rgb(97, 175, 254);

/// Cohesive semantic color palette for both Dark and Light themes.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub canvas: Color32,
    pub sidebar: Color32,
    pub surface: Color32,
    pub surface_hover: Color32,
    pub code_bg: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub active_tab_bg: Color32,
    pub row_selected_bg: Color32,
    pub accent: Color32,
}

impl Palette {
    pub fn for_mode(dark: bool) -> Self {
        if dark {
            Self {
                dark: true,
                canvas: Color32::from_rgb(20, 22, 26),
                sidebar: Color32::from_rgb(24, 27, 32),
                surface: Color32::from_rgb(31, 35, 42),
                surface_hover: Color32::from_rgb(41, 46, 56),
                code_bg: Color32::from_rgb(16, 18, 22),
                border: Color32::from_rgb(44, 49, 59),
                border_strong: Color32::from_rgb(62, 69, 82),
                text_primary: Color32::from_rgb(232, 236, 244),
                text_secondary: Color32::from_rgb(176, 184, 198),
                text_muted: Color32::from_rgb(122, 130, 146),
                active_tab_bg: Color32::from_rgb(30, 34, 42),
                row_selected_bg: Color32::from_rgba_unmultiplied(255, 108, 55, 24),
                accent: ACCENT_ORANGE,
            }
        } else {
            Self {
                dark: false,
                canvas: Color32::from_rgb(247, 248, 250),
                sidebar: Color32::from_rgb(241, 243, 247),
                surface: Color32::from_rgb(255, 255, 255),
                surface_hover: Color32::from_rgb(235, 238, 244),
                code_bg: Color32::from_rgb(252, 253, 255),
                border: Color32::from_rgb(218, 222, 230),
                border_strong: Color32::from_rgb(188, 195, 208),
                text_primary: Color32::from_rgb(24, 28, 36),
                text_secondary: Color32::from_rgb(72, 80, 94),
                text_muted: Color32::from_rgb(122, 130, 145),
                active_tab_bg: Color32::from_rgb(255, 255, 255),
                row_selected_bg: Color32::from_rgba_unmultiplied(255, 108, 55, 22),
                accent: ACCENT_ORANGE,
            }
        }
    }
}

pub fn method_color(method: &HttpMethod) -> Color32 {
    match method {
        HttpMethod::Get => Color32::from_rgb(73, 204, 144),
        HttpMethod::Post => Color32::from_rgb(245, 166, 35),
        HttpMethod::Put => Color32::from_rgb(97, 175, 254),
        HttpMethod::Patch => Color32::from_rgb(176, 130, 255),
        HttpMethod::Delete => Color32::from_rgb(245, 88, 88),
        HttpMethod::Head => Color32::from_rgb(78, 212, 190),
        HttpMethod::Options => Color32::from_rgb(224, 108, 175),
        HttpMethod::Trace | HttpMethod::Connect => Color32::from_rgb(152, 162, 179),
        HttpMethod::WebSocket => Color32::from_rgb(56, 206, 238),
        HttpMethod::Custom(_) => Color32::from_rgb(236, 196, 86),
    }
}

pub fn status_color(status: u16) -> Color32 {
    match status {
        200..=299 => SUCCESS_GREEN,
        300..=399 => INFO_BLUE,
        400..=499 => WARN_AMBER,
        500..=599 => DANGER_RED,
        _ => Color32::from_rgb(155, 162, 176),
    }
}

pub fn tint_bg(color: Color32, dark: bool) -> Color32 {
    let alpha = if dark { 34 } else { 28 };
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

pub fn apply_theme(ctx: &egui::Context, dark_mode: bool) {
    let p = Palette::for_mode(dark_mode);

    let mut visuals = if dark_mode {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    visuals.override_text_color = Some(p.text_primary);
    visuals.panel_fill = p.canvas;
    visuals.window_fill = p.surface;
    visuals.extreme_bg_color = p.code_bg;
    visuals.faint_bg_color = if dark_mode {
        Color32::from_rgb(26, 29, 36)
    } else {
        Color32::from_rgb(244, 246, 250)
    };

    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.menu_corner_radius = CornerRadius::same(8);
    visuals.window_stroke = Stroke::new(1.0, p.border_strong);

    visuals.selection.bg_fill =
        Color32::from_rgba_unmultiplied(255, 108, 55, if dark_mode { 55 } else { 42 });
    visuals.selection.stroke = Stroke::new(1.0, ACCENT_ORANGE);

    // Non-interactive surfaces (labels, separators, frames)
    visuals.widgets.noninteractive.bg_fill = p.surface;
    visuals.widgets.noninteractive.weak_bg_fill = p.surface;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text_secondary);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);

    // Inactive buttons & inputs
    visuals.widgets.inactive.bg_fill = p.surface;
    visuals.widgets.inactive.weak_bg_fill = p.surface;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text_primary);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);

    // Hovered
    visuals.widgets.hovered.bg_fill = p.surface_hover;
    visuals.widgets.hovered.weak_bg_fill = p.surface_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, p.border_strong);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text_primary);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
    visuals.widgets.hovered.expansion = 0.0;

    // Active / pressed
    visuals.widgets.active.bg_fill = if dark_mode {
        Color32::from_rgb(50, 56, 68)
    } else {
        Color32::from_rgb(225, 229, 238)
    };
    visuals.widgets.active.weak_bg_fill = visuals.widgets.active.bg_fill;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT_ORANGE);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, p.text_primary);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);
    visuals.widgets.active.expansion = 0.0;

    // Open combo / menu
    visuals.widgets.open.bg_fill = p.surface_hover;
    visuals.widgets.open.weak_bg_fill = p.surface_hover;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, ACCENT_ORANGE);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, p.text_primary);
    visuals.widgets.open.corner_radius = CornerRadius::same(6);

    ctx.set_visuals(visuals);

    // Calibrate typography & spacing globally
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (
                TextStyle::Heading,
                FontId::new(16.5, FontFamily::Proportional),
            ),
            (TextStyle::Body, FontId::new(13.0, FontFamily::Proportional)),
            (
                TextStyle::Button,
                FontId::new(12.5, FontFamily::Proportional),
            ),
            (
                TextStyle::Small,
                FontId::new(11.0, FontFamily::Proportional),
            ),
            (
                TextStyle::Monospace,
                FontId::new(12.5, FontFamily::Monospace),
            ),
        ]
        .into();

        style.spacing.item_spacing = Vec2::new(8.0, 6.0);
        style.spacing.button_padding = Vec2::new(10.0, 5.0);
        style.spacing.window_margin = Margin::same(14);
        style.spacing.interact_size = Vec2::new(36.0, 26.0);
        style.spacing.indent = 16.0;
        style.spacing.combo_width = 130.0;
        style.spacing.scroll = ScrollStyle::thin();
    });
}
