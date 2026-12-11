use crate::json_viewer::{JsonLine, JsonLineKind, JsonScalarKind, JsonTreeDoc};
use crate::models::ApiResponse;
use crate::syntax::format_bytes;
use crate::ui::theme::{DANGER_RED, Palette, SUCCESS_GREEN, status_color};
use crate::ui::widgets::{
    badge_pill, code_frame, empty_state, icon_copy_button, icon_save_button, metric_chip,
    segmented_button, surface_card, underline_tab,
};
use egui::text::LayoutJob;
use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, RichText, Sense, Stroke,
    TextFormat, Ui, pos2, vec2,
};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResponseSubTab {
    Body,
    Headers,
    Cookies,
    Tests,
}

pub fn show_response_panel(
    ui: &mut Ui,
    response: Option<&ApiResponse>,
    json_doc: Option<&JsonTreeDoc>,
    collapsed_lines: &mut HashSet<usize>,
    last_error: Option<&str>,
    is_loading: bool,
    sub_tab: &mut ResponseSubTab,
    pretty_mode: &mut bool,
    search_query: &mut String,
    palette: Palette,
) -> Option<String> {
    let mut toast: Option<String> = None;

    if is_loading {
        let avail = ui.available_size();
        let content_h = 54.0;
        ui.allocate_ui_with_layout(avail, Layout::top_down(Align::Center), |ui| {
            ui.add_space(((avail.y - content_h) * 0.5).max(8.0));
            ui.add(egui::Spinner::new().size(24.0));
            ui.add_space(10.0);
            ui.label(
                RichText::new("Enviando requisição...")
                    .strong()
                    .size(13.5)
                    .color(palette.text_secondary),
            );
        });
        return None;
    }

    if let Some(err) = last_error {
        Frame::new()
            .fill(Color32::from_rgba_unmultiplied(240, 82, 82, 24))
            .stroke(Stroke::new(
                1.0,
                Color32::from_rgba_unmultiplied(240, 82, 82, 110),
            ))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.label(
                    RichText::new("Erro na Requisição")
                        .color(DANGER_RED)
                        .strong()
                        .size(14.0),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new(err)
                        .monospace()
                        .size(12.0)
                        .color(palette.text_primary),
                );
            });
        return None;
    }

    let Some(resp) = response else {
        empty_state(
            ui,
            palette,
            "Pronto para enviar",
            "Clique em 'Enviar' ou pressione Ctrl+Enter para executar a requisição.",
        );
        return None;
    };

    // Telemetry header bar: Status pill | Metric chips | Icon actions (strictly single-row)
    let panel_w = ui.available_width();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let status_label = if resp.status_text.is_empty() {
            resp.status.to_string()
        } else {
            format!("{} {}", resp.status, resp.status_text)
        };
        badge_pill(
            ui,
            &status_label,
            status_color(resp.status),
            palette.dark,
            52.0,
        );
        metric_chip(ui, "Tempo", &format!("{} ms", resp.duration_ms), palette);
        metric_chip(ui, "Tam.", &format_bytes(resp.size_bytes), palette);
        if panel_w > 460.0 {
            metric_chip(ui, "Proto", &resp.http_version, palette);
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if icon_save_button(ui, palette)
                .on_hover_text("Salvar corpo da resposta em arquivo")
                .clicked()
            {
                if let Some(path) = rfd::FileDialog::new()
                    .set_file_name("resposta.json")
                    .save_file()
                {
                    match std::fs::write(&path, &resp.body_bytes) {
                        Ok(_) => {
                            toast = Some(format!("Resposta salva em {}", path.display()));
                        }
                        Err(e) => {
                            toast = Some(format!("Erro ao salvar resposta: {e}"));
                        }
                    }
                }
            }
            if icon_copy_button(ui, palette)
                .on_hover_text("Copiar corpo da resposta")
                .clicked()
            {
                let text_to_copy = if *pretty_mode {
                    crate::syntax::try_pretty_json(&resp.body_text)
                        .unwrap_or_else(|| resp.body_text.clone())
                } else {
                    resp.body_text.clone()
                };
                ui.ctx().copy_text(text_to_copy);
                toast = Some("Corpo da resposta copiado!".to_string());
            }
        });
    });

    ui.add_space(4.0);

    // Sub-tabs row (strictly single-row; never puts right_to_left inside horizontal_wrapped!)
    let passed = resp.assertion_results.iter().filter(|r| r.passed).count();
    let total_tests = resp.assertion_results.len();
    let inline_body_controls = *sub_tab == ResponseSubTab::Body && panel_w >= 680.0;

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if underline_tab(
            ui,
            *sub_tab == ResponseSubTab::Body,
            "Corpo",
            None,
            false,
            palette,
        )
        .clicked()
        {
            *sub_tab = ResponseSubTab::Body;
        }
        if underline_tab(
            ui,
            *sub_tab == ResponseSubTab::Headers,
            "Headers",
            Some(resp.headers.len()),
            false,
            palette,
        )
        .clicked()
        {
            *sub_tab = ResponseSubTab::Headers;
        }
        if underline_tab(
            ui,
            *sub_tab == ResponseSubTab::Cookies,
            "Cookies",
            Some(resp.cookies.len()),
            false,
            palette,
        )
        .clicked()
        {
            *sub_tab = ResponseSubTab::Cookies;
        }
        let test_label = if total_tests > 0 {
            format!("Testes {passed}/{total_tests}")
        } else {
            "Testes".to_string()
        };
        if underline_tab(
            ui,
            *sub_tab == ResponseSubTab::Tests,
            &test_label,
            None,
            total_tests > 0 && passed < total_tests,
            palette,
        )
        .clicked()
        {
            *sub_tab = ResponseSubTab::Tests;
        }

        if inline_body_controls {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                show_body_toolbar_controls(
                    ui,
                    json_doc,
                    collapsed_lines,
                    pretty_mode,
                    search_query,
                    palette,
                );
            });
        }
    });

    ui.separator();

    // When narrow (e.g. Side-by-Side split), show Body toolbar cleanly on its own compact 26px row
    if *sub_tab == ResponseSubTab::Body && !inline_body_controls {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            Frame::new()
                .fill(palette.code_bg)
                .stroke(Stroke::new(1.0, palette.border))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(2))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        if segmented_button(ui, *pretty_mode, "Pretty", 50.0, palette).clicked() {
                            *pretty_mode = true;
                        }
                        if segmented_button(ui, !*pretty_mode, "Raw", 42.0, palette).clicked() {
                            *pretty_mode = false;
                        }
                    });
                });

            if *pretty_mode {
                if let Some(doc) = json_doc {
                    if ui
                        .small_button("Expandir")
                        .on_hover_text("Expandir todo o JSON")
                        .clicked()
                    {
                        collapsed_lines.clear();
                    }
                    if ui
                        .small_button("Recolher")
                        .on_hover_text("Recolher objetos e arrays JSON")
                        .clicked()
                    {
                        doc.collapse_nested(collapsed_lines);
                    }
                }
            }

            let filter_w = ui.available_width().clamp(80.0, 180.0);
            ui.add(
                egui::TextEdit::singleline(search_query)
                    .hint_text("Filtrar linhas...")
                    .desired_width(filter_w)
                    .clip_text(true),
            );
        });
    }

    ui.add_space(4.0);

    match sub_tab {
        ResponseSubTab::Body => {
            if *pretty_mode {
                if let Some(doc) = json_doc {
                    show_foldable_json_body(ui, doc, collapsed_lines, search_query, palette);
                } else {
                    show_numbered_text_body(ui, &resp.body_text, search_query, palette);
                }
            } else {
                show_numbered_text_body(ui, &resp.body_text, search_query, palette);
            }
        }
        ResponseSubTab::Headers => {
            show_response_headers(ui, resp, palette);
        }
        ResponseSubTab::Cookies => {
            show_response_cookies(ui, resp, palette);
        }
        ResponseSubTab::Tests => {
            show_response_tests(ui, resp, palette);
        }
    }

    toast
}

fn show_body_toolbar_controls(
    ui: &mut Ui,
    json_doc: Option<&JsonTreeDoc>,
    collapsed_lines: &mut HashSet<usize>,
    pretty_mode: &mut bool,
    search_query: &mut String,
    palette: Palette,
) {
    ui.add(
        egui::TextEdit::singleline(search_query)
            .hint_text("Filtrar linhas...")
            .desired_width(140.0)
            .clip_text(true),
    );

    Frame::new()
        .fill(palette.code_bg)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if segmented_button(ui, *pretty_mode, "Pretty", 52.0, palette).clicked() {
                    *pretty_mode = true;
                }
                if segmented_button(ui, !*pretty_mode, "Raw", 44.0, palette).clicked() {
                    *pretty_mode = false;
                }
            });
        });

    if *pretty_mode {
        if let Some(doc) = json_doc {
            if ui
                .small_button("Recolher")
                .on_hover_text("Recolher objetos e arrays JSON")
                .clicked()
            {
                doc.collapse_nested(collapsed_lines);
            }
            if ui
                .small_button("Expandir")
                .on_hover_text("Expandir todo o JSON")
                .clicked()
            {
                collapsed_lines.clear();
            }
        }
    }
}

struct JsonColors {
    key: Color32,
    string: Color32,
    number: Color32,
    boolean: Color32,
    punct: Color32,
}

impl JsonColors {
    fn for_mode(dark: bool) -> Self {
        if dark {
            Self {
                key: Color32::from_rgb(130, 195, 255),
                string: Color32::from_rgb(168, 224, 144),
                number: Color32::from_rgb(245, 185, 115),
                boolean: Color32::from_rgb(212, 150, 255),
                punct: Color32::from_rgb(176, 184, 198),
            }
        } else {
            Self {
                key: Color32::from_rgb(15, 85, 175),
                string: Color32::from_rgb(28, 125, 45),
                number: Color32::from_rgb(180, 95, 10),
                boolean: Color32::from_rgb(135, 40, 175),
                punct: Color32::from_rgb(76, 84, 98),
            }
        }
    }
}

/// Interactive foldable JSON viewer with true line numbers and virtualized row rendering.
fn show_foldable_json_body(
    ui: &mut Ui,
    doc: &JsonTreeDoc,
    collapsed_lines: &mut HashSet<usize>,
    search_query: &str,
    palette: Palette,
) {
    let visible = doc.visible_line_indices(collapsed_lines, search_query);
    let searching = !search_query.trim().is_empty();
    let colors = JsonColors::for_mode(palette.dark);
    let font_size = 12.5;
    let row_height = 17.0;

    let digits = doc.total_lines().max(1).to_string().len();
    let gutter_w = ((digits as f32) * 8.0 + 14.0).max(34.0);

    code_frame(palette).show(ui, |ui| {
        if visible.is_empty() {
            ui.label(
                RichText::new("(Nenhuma linha encontrada)")
                    .monospace()
                    .color(palette.text_muted),
            );
            return;
        }

        // CRITICAL: set item_spacing.y = 0.0 BEFORE calling `show_rows`, because
        // `ScrollArea::show_rows` reads `ui.spacing().item_spacing.y` before running the closure!
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.spacing_mut().interact_size.y = row_height;
        ui.spacing_mut().button_padding = vec2(4.0, 0.0);

        let mut toggle_idx: Option<usize> = None;

        egui::ScrollArea::both()
            .id_salt("response_json_fold_scroll")
            .auto_shrink([false, false])
            .show_rows(ui, row_height, visible.len(), |ui, row_range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.spacing_mut().interact_size.y = row_height;
                ui.spacing_mut().button_padding = vec2(4.0, 0.0);

                for vis_pos in row_range {
                    let line_idx = visible[vis_pos];
                    let line = &doc.lines[line_idx];
                    let is_collapsed = !searching && collapsed_lines.contains(&line_idx);

                    ui.horizontal(|ui| {
                        ui.set_height(row_height);
                        ui.spacing_mut().item_spacing.x = 0.0;

                        // 1. Right-aligned line number gutter
                        let (num_rect, _) =
                            ui.allocate_exact_size(vec2(gutter_w, row_height), Sense::hover());
                        if ui.is_rect_visible(num_rect) {
                            ui.painter().text(
                                pos2(num_rect.right() - 8.0, num_rect.center().y),
                                Align2::RIGHT_CENTER,
                                line.line_number.to_string(),
                                FontId::monospace(11.0),
                                palette.text_muted,
                            );
                            // Subtle vertical hairline
                            ui.painter().line_segment(
                                [
                                    pos2(num_rect.right() - 1.0, num_rect.top()),
                                    pos2(num_rect.right() - 1.0, num_rect.bottom()),
                                ],
                                Stroke::new(1.0, palette.border),
                            );
                        }

                        // 2. Fold chevron column (18px)
                        let (fold_rect, fold_resp) =
                            ui.allocate_exact_size(vec2(18.0, row_height), Sense::click());
                        if line.is_foldable() && !searching {
                            if fold_resp.hovered() {
                                ui.painter().rect_filled(
                                    fold_rect.shrink(1.0),
                                    CornerRadius::same(3),
                                    palette.surface_hover,
                                );
                            }
                            let chevron = if is_collapsed { "▸" } else { "▾" };
                            ui.painter().text(
                                fold_rect.center(),
                                Align2::CENTER_CENTER,
                                chevron,
                                FontId::monospace(12.0),
                                if fold_resp.hovered() {
                                    palette.accent
                                } else {
                                    palette.text_muted
                                },
                            );
                            if fold_resp.clicked() {
                                toggle_idx = Some(line_idx);
                            }
                        }

                        ui.add_space(4.0);

                        // 3. Indentation + Syntax-highlighted JSON content
                        if is_collapsed {
                            let (open_ch, close_ch, summary_txt, end_comma) = match line.kind {
                                JsonLineKind::OpenObject {
                                    end_idx,
                                    child_count,
                                } => (
                                    "{",
                                    "}",
                                    if child_count == 1 {
                                        " 1 chave ".to_string()
                                    } else {
                                        format!(" {child_count} chaves ")
                                    },
                                    doc.lines
                                        .get(end_idx)
                                        .map(|l| l.trailing_comma)
                                        .unwrap_or(false),
                                ),
                                JsonLineKind::OpenArray {
                                    end_idx,
                                    child_count,
                                } => (
                                    "[",
                                    "]",
                                    if child_count == 1 {
                                        " 1 item ".to_string()
                                    } else {
                                        format!(" {child_count} itens ")
                                    },
                                    doc.lines
                                        .get(end_idx)
                                        .map(|l| l.trailing_comma)
                                        .unwrap_or(false),
                                ),
                                _ => ("", "", String::new(), false),
                            };

                            // Prefix (indent + optional key + open bracket)
                            let mut prefix_job = LayoutJob::default();
                            let font = FontId::monospace(font_size);
                            if line.indent > 0 {
                                prefix_job.append(
                                    &"  ".repeat(line.indent),
                                    0.0,
                                    TextFormat::simple(font.clone(), colors.punct),
                                );
                            }
                            if let Some(k) = &line.key {
                                let qk = serde_json::to_string(k)
                                    .unwrap_or_else(|_| format!("\"{k}\""));
                                prefix_job.append(
                                    &qk,
                                    0.0,
                                    TextFormat::simple(font.clone(), colors.key),
                                );
                                prefix_job.append(
                                    ": ",
                                    0.0,
                                    TextFormat::simple(font.clone(), colors.punct),
                                );
                            }
                            prefix_job.append(
                                open_ch,
                                0.0,
                                TextFormat::simple(font.clone(), colors.punct),
                            );
                            ui.add(egui::Label::new(prefix_job).extend());

                            // Clickable collapsed summary pill
                            let summary_btn = egui::Button::new(
                                RichText::new(format!("…{summary_txt}…"))
                                    .monospace()
                                    .size(11.0)
                                    .color(palette.text_secondary),
                            )
                            .fill(palette.surface)
                            .stroke(Stroke::new(0.75, palette.border_strong))
                            .corner_radius(CornerRadius::same(4));
                            if ui
                                .add(summary_btn)
                                .on_hover_text("Clique para expandir")
                                .clicked()
                            {
                                toggle_idx = Some(line_idx);
                            }

                            let suffix = if end_comma {
                                format!("{close_ch},")
                            } else {
                                close_ch.to_string()
                            };
                            ui.add(
                                egui::Label::new(
                                    RichText::new(suffix)
                                        .monospace()
                                        .size(font_size)
                                        .color(colors.punct),
                                )
                                .extend(),
                            );
                        } else {
                            let job = build_expanded_line_job(line, &colors, font_size);
                            ui.add(egui::Label::new(job).selectable(true).extend());
                        }
                    });
                }
            });

        if let Some(idx) = toggle_idx {
            if !collapsed_lines.remove(&idx) {
                collapsed_lines.insert(idx);
            }
        }
    });
}

fn build_expanded_line_job(line: &JsonLine, colors: &JsonColors, font_size: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    let font = FontId::monospace(font_size);

    if line.indent > 0 {
        job.append(
            &"  ".repeat(line.indent),
            0.0,
            TextFormat::simple(font.clone(), colors.punct),
        );
    }

    if let Some(k) = &line.key {
        let qk = serde_json::to_string(k).unwrap_or_else(|_| format!("\"{k}\""));
        job.append(&qk, 0.0, TextFormat::simple(font.clone(), colors.key));
        job.append(": ", 0.0, TextFormat::simple(font.clone(), colors.punct));
    }

    match &line.kind {
        JsonLineKind::OpenObject { .. } => {
            job.append("{", 0.0, TextFormat::simple(font.clone(), colors.punct));
        }
        JsonLineKind::OpenArray { .. } => {
            job.append("[", 0.0, TextFormat::simple(font.clone(), colors.punct));
        }
        JsonLineKind::CloseBrace => {
            job.append("}", 0.0, TextFormat::simple(font.clone(), colors.punct));
        }
        JsonLineKind::CloseBracket => {
            job.append("]", 0.0, TextFormat::simple(font.clone(), colors.punct));
        }
        JsonLineKind::Scalar(scalar) => match scalar {
            JsonScalarKind::String(s) => {
                job.append(s, 0.0, TextFormat::simple(font.clone(), colors.string));
            }
            JsonScalarKind::Number(n) => {
                job.append(n, 0.0, TextFormat::simple(font.clone(), colors.number));
            }
            JsonScalarKind::Bool(b) => {
                job.append(
                    if *b { "true" } else { "false" },
                    0.0,
                    TextFormat::simple(font.clone(), colors.boolean),
                );
            }
            JsonScalarKind::Null => {
                job.append("null", 0.0, TextFormat::simple(font.clone(), colors.boolean));
            }
            JsonScalarKind::EmptyObject => {
                job.append("{}", 0.0, TextFormat::simple(font.clone(), colors.punct));
            }
            JsonScalarKind::EmptyArray => {
                job.append("[]", 0.0, TextFormat::simple(font.clone(), colors.punct));
            }
        },
    }

    if line.trailing_comma {
        job.append(",", 0.0, TextFormat::simple(font, colors.punct));
    }

    job
}

/// Line-numbered viewer for Raw mode or non-JSON responses (XML, HTML, plain text).
fn show_numbered_text_body(
    ui: &mut Ui,
    body_text: &str,
    search_query: &str,
    palette: Palette,
) {
    let q = search_query.trim().to_lowercase();
    let numbered_lines: Vec<(usize, &str)> = body_text
        .lines()
        .enumerate()
        .map(|(i, l)| (i + 1, l))
        .filter(|(_, l)| q.is_empty() || l.to_lowercase().contains(&q))
        .collect();

    let total_lines = body_text.lines().count().max(1);
    let digits = total_lines.to_string().len();
    let gutter_w = ((digits as f32) * 8.0 + 14.0).max(34.0);
    let row_height = 17.0;

    code_frame(palette).show(ui, |ui| {
        if numbered_lines.is_empty() {
            ui.label(
                RichText::new(if body_text.is_empty() {
                    "(Corpo vazio)"
                } else {
                    "(Nenhuma linha encontrada)"
                })
                .monospace()
                .color(palette.text_muted),
            );
            return;
        }

        // CRITICAL: set item_spacing.y = 0.0 BEFORE calling `show_rows`
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.spacing_mut().interact_size.y = row_height;

        egui::ScrollArea::both()
            .id_salt("response_raw_numbered_scroll")
            .auto_shrink([false, false])
            .show_rows(ui, row_height, numbered_lines.len(), |ui, row_range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.spacing_mut().interact_size.y = row_height;
                for idx in row_range {
                    let (line_no, text) = numbered_lines[idx];
                    ui.horizontal(|ui| {
                        ui.set_height(row_height);
                        ui.spacing_mut().item_spacing.x = 0.0;

                        let (num_rect, _) =
                            ui.allocate_exact_size(vec2(gutter_w, row_height), Sense::hover());
                        if ui.is_rect_visible(num_rect) {
                            ui.painter().text(
                                pos2(num_rect.right() - 8.0, num_rect.center().y),
                                Align2::RIGHT_CENTER,
                                line_no.to_string(),
                                FontId::monospace(11.0),
                                palette.text_muted,
                            );
                            ui.painter().line_segment(
                                [
                                    pos2(num_rect.right() - 1.0, num_rect.top()),
                                    pos2(num_rect.right() - 1.0, num_rect.bottom()),
                                ],
                                Stroke::new(1.0, palette.border),
                            );
                        }

                        ui.add_space(10.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(text)
                                    .monospace()
                                    .size(12.5)
                                    .color(palette.text_primary),
                            )
                            .selectable(true)
                            .extend(),
                        );
                    });
                }
            });
    });
}

fn show_response_headers(ui: &mut Ui, resp: &ApiResponse, palette: Palette) {
    code_frame(palette).show(ui, |ui| {
        egui::ScrollArea::vertical()
            .id_salt("resp_headers_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Grid::new("resp_headers_grid")
                    .num_columns(2)
                    .spacing([16.0, 5.0])
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("HEADER")
                                .size(10.5)
                                .strong()
                                .color(palette.text_muted),
                        );
                        ui.label(
                            RichText::new("VALOR")
                                .size(10.5)
                                .strong()
                                .color(palette.text_muted),
                        );
                        ui.end_row();

                        for (k, v) in &resp.headers {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(k)
                                        .monospace()
                                        .strong()
                                        .color(palette.text_primary),
                                )
                                .selectable(true),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(v)
                                        .monospace()
                                        .color(palette.text_secondary),
                                )
                                .selectable(true)
                                .wrap(),
                            );
                            ui.end_row();
                        }
                    });
            });
    });
}

fn show_response_cookies(ui: &mut Ui, resp: &ApiResponse, palette: Palette) {
    if resp.cookies.is_empty() {
        empty_state(
            ui,
            palette,
            "Sem cookies",
            "Nenhum header Set-Cookie foi retornado nesta resposta.",
        );
        return;
    }
    code_frame(palette).show(ui, |ui| {
        egui::ScrollArea::vertical()
            .id_salt("resp_cookies_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Grid::new("resp_cookies_grid")
                    .num_columns(5)
                    .spacing([12.0, 5.0])
                    .show(ui, |ui| {
                        for h in ["NOME", "VALOR", "DOMÍNIO", "PATH", "FLAGS"] {
                            ui.label(
                                RichText::new(h)
                                    .size(10.5)
                                    .strong()
                                    .color(palette.text_muted),
                            );
                        }
                        ui.end_row();

                        for c in &resp.cookies {
                            ui.label(RichText::new(&c.name).monospace().strong());
                            ui.label(
                                RichText::new(&c.value)
                                    .monospace()
                                    .color(palette.text_secondary),
                            );
                            ui.label(&c.domain);
                            ui.label(&c.path);
                            let mut flags = Vec::new();
                            if c.http_only {
                                flags.push("HttpOnly");
                            }
                            if c.secure {
                                flags.push("Secure");
                            }
                            if let Some(exp) = &c.expires {
                                flags.push(exp.as_str());
                            }
                            ui.label(RichText::new(flags.join(", ")).color(palette.text_muted));
                            ui.end_row();
                        }
                    });
            });
    });
}

fn show_response_tests(ui: &mut Ui, resp: &ApiResponse, palette: Palette) {
    if resp.assertion_results.is_empty() {
        empty_state(
            ui,
            palette,
            "Nenhuma asserção executada",
            "Adicione regras na aba 'Testes' da requisição para validá-las automaticamente.",
        );
        return;
    }

    egui::ScrollArea::vertical()
        .id_salt("resp_tests_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for res in &resp.assertion_results {
                let (badge, col) = if res.passed {
                    ("PASSOU", SUCCESS_GREEN)
                } else {
                    ("FALHOU", DANGER_RED)
                };
                surface_card(palette)
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            badge_pill(ui, badge, col, palette.dark, 56.0);
                            ui.strong(&res.label);
                        });
                        ui.add_space(3.0);
                        ui.label(
                            RichText::new(&res.detail)
                                .size(12.0)
                                .color(palette.text_muted),
                        );
                    });
                ui.add_space(5.0);
            }
        });
}
