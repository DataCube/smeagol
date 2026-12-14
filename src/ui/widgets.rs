use crate::i18n::tr;
use crate::models::{HttpMethod, KeyValue};
use crate::ui::theme::{ACCENT_ORANGE, Palette, method_color, tint_bg};
use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Rect, Response, RichText,
    Sense, Stroke, Ui, pos2, vec2,
};

/// Draws a crisp geometric Smeagol ring emblem using egui's Painter (zero emoji dependencies).
pub fn paint_brand_mark(ui: &mut Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let painter = ui.painter();
    let center = rect.center();
    let r = size * 0.44;
    painter.circle_filled(center, r, Color32::from_rgba_unmultiplied(255, 108, 55, 36));
    painter.circle_stroke(center, r * 0.72, Stroke::new(2.2, ACCENT_ORANGE));
    painter.circle_filled(
        pos2(center.x + r * 0.42, center.y - r * 0.42),
        2.3,
        ACCENT_ORANGE,
    );
}

/// Crisp vector Copy icon button (standard overlapping-documents glyph).
pub fn icon_copy_button(ui: &mut Ui, palette: Palette) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let bg = if resp.is_pointer_button_down_on() {
            palette.border
        } else if resp.hovered() {
            palette.surface_hover
        } else {
            palette.surface
        };
        let border = if resp.hovered() {
            palette.border_strong
        } else {
            palette.border
        };
        let fg = if resp.hovered() {
            palette.text_primary
        } else {
            palette.text_secondary
        };

        p.rect_filled(rect, CornerRadius::same(5), bg);
        p.rect_stroke(
            rect,
            CornerRadius::same(5),
            Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );

        let c = rect.center();
        let stroke = Stroke::new(1.35, fg);
        // Front rectangle (bottom-right)
        let front = Rect::from_min_size(pos2(c.x - 2.5, c.y - 2.5), vec2(8.0, 9.5));
        p.rect_stroke(
            front,
            CornerRadius::same(1),
            stroke,
            egui::StrokeKind::Inside,
        );
        // Back rectangle L-shape (top-left)
        let bx0 = c.x - 5.5;
        let by0 = c.y - 5.5;
        let bx1 = bx0 + 8.0;
        let by1 = by0 + 9.5;
        p.line_segment([pos2(bx0, by1 - 2.0), pos2(bx0, by0)], stroke);
        p.line_segment([pos2(bx0, by0), pos2(bx1 - 2.0, by0)], stroke);
    }
    resp
}

/// Crisp vector Save icon button (standard floppy-disk glyph).
pub fn icon_save_button(ui: &mut Ui, palette: Palette) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let bg = if resp.is_pointer_button_down_on() {
            palette.border
        } else if resp.hovered() {
            palette.surface_hover
        } else {
            palette.surface
        };
        let border = if resp.hovered() {
            palette.border_strong
        } else {
            palette.border
        };
        let fg = if resp.hovered() {
            palette.text_primary
        } else {
            palette.text_secondary
        };

        p.rect_filled(rect, CornerRadius::same(5), bg);
        p.rect_stroke(
            rect,
            CornerRadius::same(5),
            Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );

        let c = rect.center();
        let stroke = Stroke::new(1.35, fg);
        let x0 = c.x - 6.0;
        let y0 = c.y - 6.0;
        let x1 = c.x + 6.0;
        let y1 = c.y + 6.0;
        let cut = 3.0;

        // Outer floppy outline with top-right chamfered corner
        let outline = vec![
            pos2(x0, y0),
            pos2(x1 - cut, y0),
            pos2(x1, y0 + cut),
            pos2(x1, y1),
            pos2(x0, y1),
        ];
        p.add(egui::Shape::closed_line(outline, stroke));

        // Top shutter slot
        let top_slot = Rect::from_min_max(pos2(x0 + 2.5, y0), pos2(x1 - 4.0, y0 + 4.0));
        p.rect_stroke(
            top_slot,
            CornerRadius::ZERO,
            Stroke::new(1.15, fg),
            egui::StrokeKind::Inside,
        );

        // Bottom label area
        let bot_label = Rect::from_min_max(pos2(x0 + 2.5, y1 - 4.5), pos2(x1 - 2.5, y1));
        p.rect_stroke(
            bot_label,
            CornerRadius::ZERO,
            Stroke::new(1.15, fg),
            egui::StrokeKind::Inside,
        );
    }
    resp
}

fn allocate_icon_button(ui: &mut Ui, palette: Palette) -> (Rect, Response, Color32) {
    let (rect, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
    let fg = if resp.hovered() {
        palette.text_primary
    } else {
        palette.text_secondary
    };
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let bg = if resp.is_pointer_button_down_on() {
            palette.border
        } else if resp.hovered() {
            palette.surface_hover
        } else {
            palette.surface
        };
        let border = if resp.hovered() {
            palette.border_strong
        } else {
            palette.border
        };
        p.rect_filled(rect, CornerRadius::same(5), bg);
        p.rect_stroke(
            rect,
            CornerRadius::same(5),
            Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );
    }
    (rect, resp, fg)
}

/// Crisp vector Save Request icon button (floppy disk with orange highlight & dot when dirty).
pub fn icon_save_request_button(ui: &mut Ui, dirty: bool, palette: Palette) -> Response {
    let (rect, resp, base_fg) = allocate_icon_button(ui, palette);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let fg = if dirty { ACCENT_ORANGE } else { base_fg };
        let c = rect.center();
        let stroke = Stroke::new(1.35, fg);
        let x0 = c.x - 5.8;
        let y0 = c.y - 5.8;
        let x1 = c.x + 5.8;
        let y1 = c.y + 5.8;
        let cut = 2.8;

        let outline = vec![
            pos2(x0, y0),
            pos2(x1 - cut, y0),
            pos2(x1, y0 + cut),
            pos2(x1, y1),
            pos2(x0, y1),
        ];
        p.add(egui::Shape::closed_line(outline, stroke));

        let top_slot = Rect::from_min_max(pos2(x0 + 2.4, y0), pos2(x1 - 3.8, y0 + 3.8));
        p.rect_stroke(
            top_slot,
            CornerRadius::ZERO,
            Stroke::new(1.15, fg),
            egui::StrokeKind::Inside,
        );

        let bot_label = Rect::from_min_max(pos2(x0 + 2.4, y1 - 4.3), pos2(x1 - 2.4, y1));
        p.rect_stroke(
            bot_label,
            CornerRadius::ZERO,
            Stroke::new(1.15, fg),
            egui::StrokeKind::Inside,
        );

        if dirty {
            p.circle_filled(
                pos2(rect.right() - 4.2, rect.top() + 4.2),
                2.6,
                ACCENT_ORANGE,
            );
        }
    }
    resp
}

/// Crisp vector Documentation icon button (page with lines + optional badge dot).
pub fn icon_docs_button(ui: &mut Ui, has_badge: bool, palette: Palette) -> Response {
    let (rect, resp, fg) = allocate_icon_button(ui, palette);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let c = rect.center();
        let stroke = Stroke::new(1.3, fg);
        let doc = Rect::from_center_size(c, vec2(10.5, 13.0));
        p.rect_stroke(doc, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
        for dy in [-3.0, 0.0, 3.0] {
            let right = if dy > 2.0 { c.x + 1.2 } else { c.x + 2.8 };
            p.line_segment([pos2(c.x - 2.8, c.y + dy), pos2(right, c.y + dy)], stroke);
        }
        if has_badge {
            p.circle_filled(
                pos2(rect.right() - 4.2, rect.top() + 4.2),
                2.6,
                ACCENT_ORANGE,
            );
        }
    }
    resp
}

/// Crisp vector Code (`</>`) icon button for generating request code snippets.
pub fn icon_code_button(ui: &mut Ui, palette: Palette) -> Response {
    let (rect, resp, fg) = allocate_icon_button(ui, palette);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let c = rect.center();
        let stroke = Stroke::new(1.35, fg);
        // Left `<`
        p.line_segment([pos2(c.x - 3.3, c.y - 3.2), pos2(c.x - 6.3, c.y)], stroke);
        p.line_segment([pos2(c.x - 6.3, c.y), pos2(c.x - 3.3, c.y + 3.2)], stroke);
        // Center `/`
        p.line_segment(
            [pos2(c.x + 1.2, c.y - 4.0), pos2(c.x - 1.2, c.y + 4.0)],
            stroke,
        );
        // Right `>`
        p.line_segment([pos2(c.x + 3.3, c.y - 3.2), pos2(c.x + 6.3, c.y)], stroke);
        p.line_segment([pos2(c.x + 6.3, c.y), pos2(c.x + 3.3, c.y + 3.2)], stroke);
    }
    resp
}

/// Crisp vector Load Test / Performance icon button (lightning bolt glyph).
pub fn icon_load_test_button(ui: &mut Ui, palette: Palette) -> Response {
    let (rect, resp, fg) = allocate_icon_button(ui, palette);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let c = rect.center();
        let stroke = Stroke::new(1.35, fg);
        let bolt = vec![
            pos2(c.x + 0.8, c.y - 6.2),
            pos2(c.x - 4.4, c.y + 0.6),
            pos2(c.x - 0.2, c.y + 0.6),
            pos2(c.x - 1.2, c.y + 6.2),
            pos2(c.x + 4.4, c.y - 0.8),
            pos2(c.x + 0.2, c.y - 0.8),
        ];
        p.add(egui::Shape::closed_line(bolt, stroke));
    }
    resp
}

/// Crisp vector Settings icon button (cog/gear glyph).
pub fn icon_settings_button(ui: &mut Ui, palette: Palette) -> Response {
    let (rect, resp, fg) = allocate_icon_button(ui, palette);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let c = rect.center();
        let stroke = Stroke::new(1.35, fg);
        // Inner hole + main ring
        p.circle_stroke(c, 2.3, stroke);
        p.circle_stroke(c, 4.9, stroke);
        // 8 gear teeth around the perimeter
        for i in 0..8 {
            let angle = (i as f32) * std::f32::consts::FRAC_PI_4;
            let dir = vec2(angle.cos(), angle.sin());
            p.line_segment([c + dir * 4.9, c + dir * 6.9], Stroke::new(1.7, fg));
        }
    }
    resp
}

/// Crisp vector Info / About icon button (circled 'i').
pub fn icon_info_button(ui: &mut Ui, palette: Palette) -> Response {
    let (rect, resp, fg) = allocate_icon_button(ui, palette);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let c = rect.center();
        p.circle_stroke(c, 6.2, Stroke::new(1.35, fg));
        p.circle_filled(pos2(c.x, c.y - 2.6), 1.0, fg);
        p.line_segment(
            [pos2(c.x, c.y - 0.3), pos2(c.x, c.y + 3.4)],
            Stroke::new(1.45, fg),
        );
    }
    resp
}

/// Crisp vector Theme icon button (Sun when dark mode -> switch to light; Crescent Moon when light mode -> switch to dark).
pub fn icon_theme_button(ui: &mut Ui, dark_mode: bool, palette: Palette) -> Response {
    let (rect, resp, fg) = allocate_icon_button(ui, palette);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let c = rect.center();
        if dark_mode {
            // Sun icon
            p.circle_stroke(c, 3.1, Stroke::new(1.35, fg));
            for i in 0..8 {
                let angle = (i as f32) * std::f32::consts::FRAC_PI_4;
                let dir = vec2(angle.cos(), angle.sin());
                p.line_segment([c + dir * 4.7, c + dir * 6.5], Stroke::new(1.3, fg));
            }
        } else {
            // Crescent Moon icon (drawn via outer circle + masked inner circle)
            let bg = if resp.is_pointer_button_down_on() {
                palette.border
            } else if resp.hovered() {
                palette.surface_hover
            } else {
                palette.surface
            };
            p.circle_filled(c, 5.6, fg);
            p.circle_filled(pos2(c.x + 2.6, c.y - 2.0), 4.6, bg);
        }
    }
    resp
}

/// Crisp vector Split-Layout icon button (horizontal or vertical split-pane glyph).
pub fn icon_split_button(ui: &mut Ui, horizontal_split: bool, palette: Palette) -> Response {
    let (rect, resp, fg) = allocate_icon_button(ui, palette);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let c = rect.center();
        let box_rect = Rect::from_center_size(c, vec2(12.5, 11.5));
        let stroke = Stroke::new(1.35, fg);
        p.rect_stroke(
            box_rect,
            CornerRadius::same(2),
            stroke,
            egui::StrokeKind::Inside,
        );
        if horizontal_split {
            // Clicking will switch to Stacked (horizontal divider)
            p.line_segment(
                [
                    pos2(box_rect.left() + 1.0, c.y),
                    pos2(box_rect.right() - 1.0, c.y),
                ],
                stroke,
            );
        } else {
            // Clicking will switch to Side-by-Side (vertical divider)
            p.line_segment(
                [
                    pos2(c.x, box_rect.top() + 1.0),
                    pos2(c.x, box_rect.bottom() - 1.0),
                ],
                stroke,
            );
        }
    }
    resp
}

/// Crisp vector Environments / Variables settings icon button (3 horizontal sliders).
pub fn icon_env_button(ui: &mut Ui, palette: Palette) -> Response {
    let (rect, resp, fg) = allocate_icon_button(ui, palette);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let c = rect.center();
        let stroke = Stroke::new(1.3, fg);
        for (dy, knob_dx) in [(-4.0, -2.5), (0.0, 2.5), (4.0, -1.0)] {
            let y = c.y + dy;
            p.line_segment([pos2(c.x - 5.5, y), pos2(c.x + 5.5, y)], stroke);
            p.circle_filled(pos2(c.x + knob_dx, y), 1.8, fg);
        }
    }
    resp
}

fn allocate_rail_button(ui: &mut Ui, active: bool, palette: Palette) -> (Rect, Response, Color32) {
    let (rect, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
    let bg = if active {
        tint_bg(ACCENT_ORANGE, palette.dark)
    } else if resp.is_pointer_button_down_on() {
        palette.border
    } else if resp.hovered() {
        palette.surface_hover
    } else {
        Color32::TRANSPARENT
    };
    let border = if active {
        ACCENT_ORANGE
    } else if resp.hovered() {
        palette.border_strong
    } else {
        Color32::TRANSPARENT
    };
    let fg = if active {
        ACCENT_ORANGE
    } else if resp.hovered() {
        palette.text_primary
    } else {
        palette.text_secondary
    };
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(6), bg);
        if border != Color32::TRANSPARENT {
            p.rect_stroke(
                rect,
                CornerRadius::same(6),
                Stroke::new(1.0, border),
                egui::StrokeKind::Inside,
            );
        }
    }
    (rect, resp, fg)
}

/// Crisp vector Documentation icon button for the right utility rail.
pub fn icon_docs_rail_button(
    ui: &mut Ui,
    active: bool,
    example_count: usize,
    has_doc: bool,
    palette: Palette,
) -> Response {
    let (rect, resp, fg) = allocate_rail_button(ui, active, palette);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let c = rect.center();
        let stroke = Stroke::new(1.35, fg);
        let doc = Rect::from_center_size(c, vec2(11.0, 14.0));
        p.rect_stroke(doc, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
        // 3 horizontal lines inside the page
        for dy in [-3.2, 0.0, 3.2] {
            let right = if dy > 2.0 { c.x + 1.5 } else { c.x + 3.0 };
            p.line_segment([pos2(c.x - 3.0, c.y + dy), pos2(right, c.y + dy)], stroke);
        }
        // Indicator dot or tiny count badge when docs/examples are present
        if example_count > 0 || has_doc {
            let dot_center = pos2(rect.right() - 5.0, rect.top() + 5.0);
            p.circle_filled(dot_center, 3.2, ACCENT_ORANGE);
        }
    }
    resp
}

/// Crisp vector Code (`</>`) icon button for the right utility rail.
pub fn icon_code_rail_button(ui: &mut Ui, active: bool, palette: Palette) -> Response {
    let (rect, resp, fg) = allocate_rail_button(ui, active, palette);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let c = rect.center();
        let stroke = Stroke::new(1.45, fg);
        // Left chevron `<`
        p.line_segment([pos2(c.x - 3.6, c.y - 3.6), pos2(c.x - 7.0, c.y)], stroke);
        p.line_segment([pos2(c.x - 7.0, c.y), pos2(c.x - 3.6, c.y + 3.6)], stroke);
        // Slash `/`
        p.line_segment(
            [pos2(c.x + 1.4, c.y - 4.4), pos2(c.x - 1.4, c.y + 4.4)],
            stroke,
        );
        // Right chevron `>`
        p.line_segment([pos2(c.x + 3.6, c.y - 3.6), pos2(c.x + 7.0, c.y)], stroke);
        p.line_segment([pos2(c.x + 7.0, c.y), pos2(c.x + 3.6, c.y + 3.6)], stroke);
    }
    resp
}

/// Renders a uniform-width tinted pill badge (used for HTTP methods, COL, status codes, etc.).
pub fn badge_pill(ui: &mut Ui, text: &str, color: Color32, dark: bool, min_width: f32) -> Response {
    let font = FontId::monospace(10.5);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, color);
    let desired = vec2((galley.size().x + 12.0).max(min_width), 19.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::hover());

    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(4), tint_bg(color, dark));
        p.rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(
                0.75,
                Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 80),
            ),
            egui::StrokeKind::Inside,
        );
        p.galley(
            pos2(
                rect.center().x - galley.size().x * 0.5,
                rect.center().y - galley.size().y * 0.5,
            ),
            galley,
            color,
        );
    }
    resp
}

pub fn method_pill(ui: &mut Ui, method: &HttpMethod, dark: bool) -> Response {
    badge_pill(ui, method.short_label(), method_color(method), dark, 40.0)
}

/// Underline tab with 2px orange bottom bar and optional count badge or activity dot.
pub fn underline_tab(
    ui: &mut Ui,
    selected: bool,
    label: &str,
    count: Option<usize>,
    show_dot: bool,
    palette: Palette,
) -> Response {
    let text_color = if selected {
        palette.text_primary
    } else {
        palette.text_muted
    };

    let full_text = match count {
        Some(n) if n > 0 => format!("{label}  {n}"),
        _ => label.to_string(),
    };

    let font = FontId::proportional(12.5);
    let galley = ui.painter().layout_no_wrap(full_text, font, text_color);
    let dot_extra = if show_dot { 10.0 } else { 0.0 };
    let desired = vec2(galley.size().x + 16.0 + dot_extra, 28.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());

    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if resp.hovered() && !selected {
            p.rect_filled(
                rect.shrink2(vec2(1.0, 2.0)),
                CornerRadius::same(5),
                palette.surface_hover,
            );
        }

        let draw_color = if selected || resp.hovered() {
            palette.text_primary
        } else {
            palette.text_muted
        };
        let galley = ui.painter().layout_no_wrap(
            match count {
                Some(n) if n > 0 => format!("{label}"),
                _ => label.to_string(),
            },
            FontId::proportional(12.5),
            draw_color,
        );

        let mut cursor_x = rect.left() + 8.0;
        let text_y = rect.center().y - galley.size().y * 0.5 - 1.0;
        let text_w = galley.size().x;
        p.galley(pos2(cursor_x, text_y), galley, draw_color);
        cursor_x += text_w;

        if let Some(n) = count.filter(|&n| n > 0) {
            let num_str = n.to_string();
            let num_galley = ui.painter().layout_no_wrap(
                num_str,
                FontId::monospace(10.0),
                if selected {
                    ACCENT_ORANGE
                } else {
                    palette.text_secondary
                },
            );
            let pill_rect = Rect::from_min_size(
                pos2(cursor_x + 5.0, rect.center().y - 8.5),
                vec2((num_galley.size().x + 8.0).max(16.0), 15.0),
            );
            p.rect_filled(
                pill_rect,
                CornerRadius::same(8),
                if selected {
                    tint_bg(ACCENT_ORANGE, palette.dark)
                } else {
                    palette.surface
                },
            );
            p.galley(
                pos2(
                    pill_rect.center().x - num_galley.size().x * 0.5,
                    pill_rect.center().y - num_galley.size().y * 0.5,
                ),
                num_galley,
                if selected {
                    ACCENT_ORANGE
                } else {
                    palette.text_secondary
                },
            );
        } else if show_dot {
            p.circle_filled(
                pos2(cursor_x + 7.0, rect.center().y - 1.0),
                3.0,
                ACCENT_ORANGE,
            );
        }

        if selected {
            let line_rect = Rect::from_min_max(
                pos2(rect.left() + 4.0, rect.bottom() - 2.2),
                pos2(rect.right() - 4.0, rect.bottom()),
            );
            p.rect_filled(line_rect, CornerRadius::same(1), ACCENT_ORANGE);
        }
    }

    resp
}

/// Clean segmented pill button (used for sidebar switcher and Pretty/Raw toggle).
pub fn segmented_button(
    ui: &mut Ui,
    selected: bool,
    label: &str,
    width: f32,
    palette: Palette,
) -> Response {
    let desired = vec2(width, 26.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());

    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let bg = if selected {
            palette.surface
        } else if resp.hovered() {
            palette.surface_hover
        } else {
            Color32::TRANSPARENT
        };
        if bg != Color32::TRANSPARENT {
            p.rect_filled(rect, CornerRadius::same(5), bg);
        }
        if selected {
            p.rect_stroke(
                rect,
                CornerRadius::same(5),
                Stroke::new(1.0, palette.border_strong),
                egui::StrokeKind::Inside,
            );
        }
        let color = if selected {
            palette.text_primary
        } else {
            palette.text_muted
        };
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(12.0),
            color,
        );
    }

    resp
}

/// Elevated surface card with subtle 1px hairline border.
pub fn surface_card(palette: Palette) -> Frame {
    Frame::new()
        .fill(palette.surface)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
}

/// Recessed code editor / response container with crisp hairline border.
pub fn code_frame(palette: Palette) -> Frame {
    Frame::new()
        .fill(palette.code_bg)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(8))
}

/// Calm, truly horizontally & vertically centered empty state.
pub fn empty_state(ui: &mut Ui, palette: Palette, title: &str, subtitle: &str) {
    let avail = ui.available_size();
    let content_h = 44.0;
    ui.allocate_ui_with_layout(avail, Layout::top_down(Align::Center), |ui| {
        ui.add_space(((avail.y - content_h) * 0.5).max(8.0));
        ui.label(
            RichText::new(title)
                .size(14.5)
                .strong()
                .color(palette.text_secondary),
        );
        ui.add_space(4.0);
        ui.label(RichText::new(subtitle).size(12.0).color(palette.text_muted));
    });
}

/// Small metric chip for response time, size, HTTP version, etc.
/// Compact inline metric label (zero-box borderless highlight for maximum vertical space).
pub fn metric_chip(ui: &mut Ui, label: &str, value: &str, palette: Palette) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        ui.label(RichText::new(label).size(11.0).color(palette.text_muted));
        ui.label(
            RichText::new(value)
                .size(11.5)
                .strong()
                .monospace()
                .color(palette.text_primary),
        );
    });
}

fn allocate_compact_icon_button(ui: &mut Ui, palette: Palette) -> (Rect, Response, Color32) {
    let (rect, resp) = ui.allocate_exact_size(vec2(21.0, 21.0), Sense::click());
    let fg = if resp.hovered() {
        palette.text_primary
    } else {
        palette.text_secondary
    };
    if ui.is_rect_visible(rect) && (resp.hovered() || resp.is_pointer_button_down_on()) {
        let bg = if resp.is_pointer_button_down_on() {
            palette.border
        } else {
            palette.surface_hover
        };
        ui.painter().rect_filled(rect, CornerRadius::same(4), bg);
    }
    (rect, resp, fg)
}

/// Compact 21x21 borderless-until-hover Copy icon button for slim telemetry bars.
pub fn icon_copy_compact_button(ui: &mut Ui, palette: Palette) -> Response {
    let (rect, resp, fg) = allocate_compact_icon_button(ui, palette);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let c = rect.center();
        let stroke = Stroke::new(1.25, fg);
        let front = Rect::from_min_size(pos2(c.x - 2.0, c.y - 2.0), vec2(7.0, 8.2));
        p.rect_stroke(
            front,
            CornerRadius::same(1),
            stroke,
            egui::StrokeKind::Inside,
        );
        let bx0 = c.x - 4.8;
        let by0 = c.y - 4.8;
        let bx1 = bx0 + 7.0;
        let by1 = by0 + 8.2;
        p.line_segment([pos2(bx0, by1 - 1.8), pos2(bx0, by0)], stroke);
        p.line_segment([pos2(bx0, by0), pos2(bx1 - 1.8, by0)], stroke);
    }
    resp
}

/// Compact 21x21 borderless-until-hover Save icon button for slim telemetry bars.
pub fn icon_save_compact_button(ui: &mut Ui, palette: Palette) -> Response {
    let (rect, resp, fg) = allocate_compact_icon_button(ui, palette);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let c = rect.center();
        let stroke = Stroke::new(1.25, fg);
        let x0 = c.x - 5.0;
        let y0 = c.y - 5.0;
        let x1 = c.x + 5.0;
        let y1 = c.y + 5.0;
        let cut = 2.5;
        let outline = vec![
            pos2(x0, y0),
            pos2(x1 - cut, y0),
            pos2(x1, y0 + cut),
            pos2(x1, y1),
            pos2(x0, y1),
        ];
        p.add(egui::Shape::closed_line(outline, stroke));
        let top_slot = Rect::from_min_max(pos2(x0 + 2.0, y0), pos2(x1 - 3.2, y0 + 3.2));
        p.rect_stroke(
            top_slot,
            CornerRadius::ZERO,
            Stroke::new(1.05, fg),
            egui::StrokeKind::Inside,
        );
        let bot_label = Rect::from_min_max(pos2(x0 + 2.0, y1 - 3.8), pos2(x1 - 2.0, y1));
        p.rect_stroke(
            bot_label,
            CornerRadius::ZERO,
            Stroke::new(1.05, fg),
            egui::StrokeKind::Inside,
        );
    }
    resp
}

/// Responsive edge-to-edge Key/Value/Description table that adapts to any pane width.
pub fn show_responsive_kv_table(
    ui: &mut Ui,
    id_prefix: &str,
    items: &mut Vec<KeyValue>,
    allow_delete: bool,
    palette: Palette,
) -> bool {
    let mut changed = false;
    let mut remove_idx: Option<usize> = None;

    let outer_w = ui.available_width().max(320.0);
    let inner_w = (outer_w - 18.0).max(300.0);
    let spacing_x = 6.0;
    let check_w = 22.0;
    let del_w = if allow_delete { 24.0 } else { 0.0 };
    let num_gaps = if allow_delete { 4.0 } else { 3.0 };
    let flex = (inner_w - check_w - del_w - spacing_x * num_gaps).max(210.0);
    let key_w = (flex * 0.28).floor().max(80.0);
    let val_w = (flex * 0.44).floor().max(100.0);
    let desc_w = (flex - key_w - val_w).floor().max(60.0);

    Frame::new()
        .fill(palette.code_bg)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::ZERO)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;

            // Header strip (flush edge-to-edge with body)
            Frame::new()
                .fill(palette.surface)
                .corner_radius(CornerRadius {
                    nw: 6,
                    ne: 6,
                    sw: 0,
                    se: 0,
                })
                .inner_margin(Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_width(inner_w);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = spacing_x;
                        ui.add_space(check_w);
                        ui.add_sized(
                            [key_w, 16.0],
                            egui::Label::new(
                                RichText::new(tr("KEY", "CHAVE"))
                                    .size(10.5)
                                    .strong()
                                    .color(palette.text_muted),
                            ),
                        );
                        ui.add_sized(
                            [val_w, 16.0],
                            egui::Label::new(
                                RichText::new(tr("VALUE", "VALOR"))
                                    .size(10.5)
                                    .strong()
                                    .color(palette.text_muted),
                            ),
                        );
                        ui.add_sized(
                            [desc_w, 16.0],
                            egui::Label::new(
                                RichText::new(tr("DESCRIPTION", "DESCRIÇÃO"))
                                    .size(10.5)
                                    .strong()
                                    .color(palette.text_muted),
                            ),
                        );
                        if allow_delete {
                            ui.add_space(del_w);
                        }
                    });
                });

            // Crisp 1px divider between header and body
            let (div_rect, _) = ui.allocate_exact_size(vec2(inner_w + 16.0, 1.0), Sense::hover());
            ui.painter()
                .rect_filled(div_rect, CornerRadius::ZERO, palette.border);

            // Body strip
            Frame::new()
                .fill(palette.code_bg)
                .corner_radius(CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: 6,
                    se: 6,
                })
                .inner_margin(Margin::symmetric(8, 7))
                .show(ui, |ui| {
                    ui.set_width(inner_w);
                    ui.spacing_mut().item_spacing.y = 6.0;

                    if items.is_empty() {
                        ui.label(
                            RichText::new(tr(
                                "No items added yet. Click '+ Add' above.",
                                "Nenhum item adicionado ainda. Clique em '+ Adicionar' acima.",
                            ))
                            .size(12.0)
                            .color(palette.text_muted),
                        );
                        return;
                    }

                    ui.push_id(id_prefix, |ui| {
                        for (idx, item) in items.iter_mut().enumerate() {
                            ui.push_id(idx, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = spacing_x;
                                    if ui
                                        .add_sized(
                                            [check_w, 24.0],
                                            egui::Checkbox::without_text(&mut item.enabled),
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }
                                    if ui
                                        .add_sized(
                                            [key_w, 24.0],
                                            egui::TextEdit::singleline(&mut item.key)
                                                .hint_text(tr("key", "chave"))
                                                .clip_text(true)
                                                .font(egui::TextStyle::Monospace),
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }
                                    if ui
                                        .add_sized(
                                            [val_w, 24.0],
                                            egui::TextEdit::singleline(&mut item.value)
                                                .hint_text(tr(
                                                    "value (supports {{var}})",
                                                    "valor (suporta {{var}})",
                                                ))
                                                .clip_text(true)
                                                .font(egui::TextStyle::Monospace),
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }
                                    if ui
                                        .add_sized(
                                            [desc_w, 24.0],
                                            egui::TextEdit::singleline(&mut item.description)
                                                .hint_text(tr("description", "descrição"))
                                                .clip_text(true),
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }
                                    if allow_delete {
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if ui
                                                    .add_sized(
                                                        [del_w, 24.0],
                                                        egui::Button::new(
                                                            RichText::new("×")
                                                                .size(14.0)
                                                                .color(palette.text_muted),
                                                        )
                                                        .frame(false),
                                                    )
                                                    .on_hover_text(tr(
                                                        "Remove row",
                                                        "Remover linha",
                                                    ))
                                                    .clicked()
                                                {
                                                    remove_idx = Some(idx);
                                                }
                                            },
                                        );
                                    }
                                });
                            });
                        }
                    });
                });
        });

    if let Some(idx) = remove_idx {
        items.remove(idx);
        changed = true;
    }

    changed
}

/// Draggable splitter handle between two panes (vertical or horizontal).
/// Returns updated split fraction clamped to `[min_frac, max_frac]`.
pub fn splitter_handle(
    ui: &mut Ui,
    id_salt: &str,
    vertical_layout: bool,
    total_extent: f32,
    fraction: &mut f32,
    palette: Palette,
) {
    let thickness = 7.0;
    let size = if vertical_layout {
        vec2(ui.available_width(), thickness)
    } else {
        vec2(thickness, ui.available_height())
    };
    let (rect, resp) = ui.allocate_exact_size(size, Sense::drag());
    let resp = resp.on_hover_cursor(if vertical_layout {
        egui::CursorIcon::ResizeVertical
    } else {
        egui::CursorIcon::ResizeHorizontal
    });

    if resp.dragged() && total_extent > 100.0 {
        let delta = if vertical_layout {
            resp.drag_delta().y
        } else {
            resp.drag_delta().x
        };
        *fraction = (*fraction + delta / total_extent).clamp(0.22, 0.78);
    }

    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let line_color = if resp.dragged() || resp.hovered() {
            ACCENT_ORANGE
        } else {
            palette.border
        };

        if vertical_layout {
            let y = rect.center().y;
            p.line_segment(
                [pos2(rect.left(), y), pos2(rect.right(), y)],
                Stroke::new(
                    if resp.hovered() || resp.dragged() {
                        2.0
                    } else {
                        1.0
                    },
                    line_color,
                ),
            );
            // Center grip pill
            let grip = Rect::from_center_size(rect.center(), vec2(36.0, 3.0));
            p.rect_filled(grip, CornerRadius::same(2), line_color);
        } else {
            let x = rect.center().x;
            p.line_segment(
                [pos2(x, rect.top()), pos2(x, rect.bottom())],
                Stroke::new(
                    if resp.hovered() || resp.dragged() {
                        2.0
                    } else {
                        1.0
                    },
                    line_color,
                ),
            );
            let grip = Rect::from_center_size(rect.center(), vec2(3.0, 36.0));
            p.rect_filled(grip, CornerRadius::same(2), line_color);
        }
    }
    let _ = id_salt;
}
