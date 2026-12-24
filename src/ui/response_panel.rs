use crate::i18n::{is_pt, tr};
use crate::json_viewer::{JsonLine, JsonLineKind, JsonScalarKind, JsonTreeDoc};
use crate::models::{ApiResponse, SavedExample};
use crate::syntax::format_bytes;
use crate::ui::theme::{DANGER_RED, INFO_BLUE, Palette, SUCCESS_GREEN, status_color, tint_bg};
use crate::ui::widgets::{
    badge_pill, code_frame, empty_state, icon_copy_compact_button, icon_save_compact_button,
    metric_chip, segmented_button, surface_card, underline_tab,
};
use egui::text::LayoutJob;
use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, RichText, Sense, Stroke,
    TextFormat, Ui, pos2, vec2,
};
use std::collections::HashSet;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResponseSubTab {
    Body,
    Headers,
    Cookies,
    Tests,
}

pub enum ResponsePanelAction {
    None,
    Toast(String),
    SelectExample(Uuid),
    CloseExamplePreview,
    SaveAsExample,
}

#[allow(clippy::too_many_arguments)]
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
    saved_examples: &[SavedExample],
    viewing_example: Option<(Uuid, &str)>,
    palette: Palette,
) -> ResponsePanelAction {
    let mut action = ResponsePanelAction::None;

    if is_loading {
        let avail = ui.available_size();
        let content_h = 54.0;
        ui.allocate_ui_with_layout(avail, Layout::top_down(Align::Center), |ui| {
            ui.add_space(((avail.y - content_h) * 0.5).max(8.0));
            ui.add(egui::Spinner::new().size(24.0));
            ui.add_space(10.0);
            ui.label(
                RichText::new(tr("Sending request...", "Enviando requisição..."))
                    .strong()
                    .size(13.5)
                    .color(palette.text_secondary),
            );
        });
        return ResponsePanelAction::None;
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
                    RichText::new(tr("Request Error", "Erro na Requisição"))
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
        return ResponsePanelAction::None;
    }

    let Some(resp) = response else {
        if saved_examples.is_empty() {
            empty_state(
                ui,
                palette,
                tr("Ready to send", "Pronto para enviar"),
                tr(
                    "Click 'Send' or press Ctrl+Enter to execute the request.",
                    "Clique em 'Enviar' ou pressione Ctrl+Enter para executar a requisição.",
                ),
            );
            return ResponsePanelAction::None;
        }

        ui.add_space(8.0);
        surface_card(palette).show(ui, |ui| {
            ui.label(
                RichText::new(tr("Ready to send", "Pronto para enviar"))
                    .strong()
                    .size(13.0)
                    .color(palette.text_primary),
            );
            ui.label(
                RichText::new(tr(
                    "Click 'Send' (Ctrl+Enter) or select a saved example below to preview its output:",
                    "Clique em 'Enviar' (Ctrl+Enter) ou selecione um exemplo salvo abaixo para visualizar o output:",
                ))
                .size(11.5)
                .color(palette.text_muted),
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new(format!(
                    "{} ({})",
                    tr("Saved examples", "Exemplos salvos"),
                    saved_examples.len()
                ))
                .strong()
                .size(12.0)
                .color(palette.text_secondary),
            );
            ui.add_space(4.0);
            egui::ScrollArea::vertical()
                .id_salt("empty_state_examples_scroll")
                .max_height((ui.available_height() - 12.0).max(120.0))
                .show(ui, |ui| {
                    for ex in saved_examples {
                        Frame::new()
                            .fill(palette.code_bg)
                            .stroke(Stroke::new(1.0, palette.border))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let (badge_txt, badge_col) = match ex.status_code {
                                        Some(code) => (code.to_string(), status_color(code)),
                                        None => ("EX".to_string(), INFO_BLUE),
                                    };
                                    badge_pill(ui, &badge_txt, badge_col, palette.dark, 36.0);
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(&ex.name)
                                                    .size(12.0)
                                                    .color(palette.text_primary),
                                            )
                                            .frame(false),
                                        )
                                        .on_hover_text(tr(
                                            "Preview this example response",
                                            "Visualizar esta resposta de exemplo",
                                        ))
                                        .clicked()
                                    {
                                        action = ResponsePanelAction::SelectExample(ex.id);
                                    }
                                });
                            });
                        ui.add_space(4.0);
                    }
                });
        });
        return action;
    };

    // Banner when previewing a saved example response from the collection
    if let Some((active_ex_id, ex_name)) = viewing_example {
        Frame::new()
            .fill(tint_bg(INFO_BLUE, palette.dark))
            .stroke(Stroke::new(
                1.0,
                Color32::from_rgba_unmultiplied(INFO_BLUE.r(), INFO_BLUE.g(), INFO_BLUE.b(), 100),
            ))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(8, 5))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    badge_pill(ui, tr("EXAMPLE", "EXEMPLO"), INFO_BLUE, palette.dark, 56.0);
                    if saved_examples.len() > 1 {
                        let mut picked = active_ex_id;
                        egui::ComboBox::from_id_salt("resp_panel_example_switch")
                            .width((ui.available_width() - 95.0).clamp(120.0, 320.0))
                            .selected_text(ex_name)
                            .show_ui(ui, |ui| {
                                for ex in saved_examples {
                                    let label = match ex.status_code {
                                        Some(c) => format!("[{c}] {}", ex.name),
                                        None => ex.name.clone(),
                                    };
                                    if ui.selectable_value(&mut picked, ex.id, label).changed() {
                                        action = ResponsePanelAction::SelectExample(ex.id);
                                    }
                                }
                            });
                    } else {
                        ui.label(
                            RichText::new(ex_name)
                                .strong()
                                .size(12.0)
                                .color(palette.text_primary),
                        );
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .small_button(tr("Close", "Fechar"))
                            .on_hover_text(tr(
                                "Close saved example preview",
                                "Fechar pré-visualização do exemplo salvo",
                            ))
                            .clicked()
                        {
                            action = ResponsePanelAction::CloseExamplePreview;
                        }
                    });
                });
            });
        ui.add_space(6.0);
    }

    // Slim single-row telemetry bar: compact inline Status + Tempo + Tam. + Proto + compact actions
    let panel_w = ui.available_width();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.spacing_mut().interact_size.y = 20.0;

        let status_label = if resp.status_text.is_empty() {
            resp.status.to_string()
        } else {
            format!("{} {}", resp.status, resp.status_text)
        };
        if resp.status > 0 {
            let s_col = status_color(resp.status);
            let (dot_rect, _) = ui.allocate_exact_size(vec2(7.0, 14.0), Sense::hover());
            if ui.is_rect_visible(dot_rect) {
                ui.painter().circle_filled(dot_rect.center(), 3.0, s_col);
            }
            ui.label(
                RichText::new(&status_label)
                    .size(11.5)
                    .strong()
                    .monospace()
                    .color(s_col),
            );
            ui.label(RichText::new("·").size(11.0).color(palette.text_muted));
        }
        if viewing_example.is_none() {
            metric_chip(
                ui,
                tr("Time", "Tempo"),
                &format!("{} ms", resp.duration_ms),
                palette,
            );
            ui.label(RichText::new("·").size(11.0).color(palette.text_muted));
        }
        metric_chip(
            ui,
            tr("Size", "Tam."),
            &format_bytes(resp.size_bytes),
            palette,
        );
        if viewing_example.is_none() && panel_w > 460.0 {
            ui.label(RichText::new("·").size(11.0).color(palette.text_muted));
            metric_chip(ui, "Proto", &resp.http_version, palette);
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if icon_save_compact_button(ui, palette)
                .on_hover_text(tr(
                    "Save response body to file",
                    "Salvar corpo da resposta em arquivo",
                ))
                .clicked()
            {
                if let Some(path) = rfd::FileDialog::new()
                    .set_file_name(tr("response.json", "resposta.json"))
                    .save_file()
                {
                    match std::fs::write(&path, &resp.body_bytes) {
                        Ok(_) => {
                            action = ResponsePanelAction::Toast(if is_pt() {
                                format!("Resposta salva em {}", path.display())
                            } else {
                                format!("Response saved to {}", path.display())
                            });
                        }
                        Err(e) => {
                            action = ResponsePanelAction::Toast(if is_pt() {
                                format!("Erro ao salvar resposta: {e}")
                            } else {
                                format!("Error saving response: {e}")
                            });
                        }
                    }
                }
            }
            if icon_copy_compact_button(ui, palette)
                .on_hover_text(tr("Copy response body", "Copiar corpo da resposta"))
                .clicked()
            {
                let text_to_copy = if *pretty_mode {
                    crate::syntax::try_pretty_json(&resp.body_text)
                        .unwrap_or_else(|| resp.body_text.clone())
                } else {
                    resp.body_text.clone()
                };
                ui.ctx().copy_text(text_to_copy);
                action = ResponsePanelAction::Toast(
                    tr("Response body copied!", "Corpo da resposta copiado!").to_string(),
                );
            }
            if viewing_example.is_none()
                && ui
                    .small_button(
                        RichText::new(tr("+ Save Example", "+ Salvar Exemplo"))
                            .size(11.0)
                            .strong(),
                    )
                    .on_hover_text(tr(
                        "Add Response — save this response as an example (e.g.) under the request in the collection",
                        "Add Response — salvar esta resposta como exemplo (e.g.) abaixo da requisição na coleção",
                    ))
                    .clicked()
            {
                action = ResponsePanelAction::SaveAsExample;
            }
        });
    });

    ui.add_space(1.0);

    // Sub-tabs row (strictly single-row; never puts right_to_left inside horizontal_wrapped!)
    let passed = resp.assertion_results.iter().filter(|r| r.passed).count();
    let total_tests = resp.assertion_results.len();
    let inline_body_controls = *sub_tab == ResponseSubTab::Body && panel_w >= 680.0;

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if underline_tab(
            ui,
            *sub_tab == ResponseSubTab::Body,
            tr("Body", "Corpo"),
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
            format!("{} {passed}/{total_tests}", tr("Tests", "Testes"))
        } else {
            tr("Tests", "Testes").to_string()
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
                        .small_button(tr("Expand", "Expandir"))
                        .on_hover_text(tr("Expand all JSON", "Expandir todo o JSON"))
                        .clicked()
                    {
                        collapsed_lines.clear();
                    }
                    if ui
                        .small_button(tr("Collapse", "Recolher"))
                        .on_hover_text(tr(
                            "Collapse JSON objects and arrays",
                            "Recolher objetos e arrays JSON",
                        ))
                        .clicked()
                    {
                        doc.collapse_nested(collapsed_lines);
                    }
                }
            }

            let filter_w = ui.available_width().clamp(80.0, 180.0);
            ui.add(
                egui::TextEdit::singleline(search_query)
                    .hint_text(tr("Filter lines...", "Filtrar linhas..."))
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

    action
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
            .hint_text(tr("Filter lines...", "Filtrar linhas..."))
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
                .small_button(tr("Collapse", "Recolher"))
                .on_hover_text(tr(
                    "Collapse JSON objects and arrays",
                    "Recolher objetos e arrays JSON",
                ))
                .clicked()
            {
                doc.collapse_nested(collapsed_lines);
            }
            if ui
                .small_button(tr("Expand", "Expandir"))
                .on_hover_text(tr("Expand all JSON", "Expandir todo o JSON"))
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
pub(crate) fn show_foldable_json_body(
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

    let zone = code_frame(palette).show(ui, |ui| {
        if visible.is_empty() {
            ui.label(
                RichText::new(tr("(No matching lines)", "(Nenhuma linha encontrada)"))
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
                                        tr(" 1 key ", " 1 chave ").to_string()
                                    } else if is_pt() {
                                        format!(" {child_count} chaves ")
                                    } else {
                                        format!(" {child_count} keys ")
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
                                    } else if is_pt() {
                                        format!(" {child_count} itens ")
                                    } else {
                                        format!(" {child_count} items ")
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
                                let qk =
                                    serde_json::to_string(k).unwrap_or_else(|_| format!("\"{k}\""));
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
                                .on_hover_text(tr("Click to expand", "Clique para expandir"))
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
    crate::ui::text_context_menu::register_selectable_zone(ui, zone.response.rect);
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
                job.append(
                    "null",
                    0.0,
                    TextFormat::simple(font.clone(), colors.boolean),
                );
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
pub(crate) fn show_numbered_text_body(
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

    let zone = code_frame(palette).show(ui, |ui| {
        if numbered_lines.is_empty() {
            ui.label(
                RichText::new(if body_text.is_empty() {
                    tr("(Empty body)", "(Corpo vazio)")
                } else {
                    tr("(No matching lines)", "(Nenhuma linha encontrada)")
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
    crate::ui::text_context_menu::register_selectable_zone(ui, zone.response.rect);
}

fn show_response_headers(ui: &mut Ui, resp: &ApiResponse, palette: Palette) {
    let zone = code_frame(palette).show(ui, |ui| {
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
                            RichText::new(tr("VALUE", "VALOR"))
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
                                    RichText::new(v).monospace().color(palette.text_secondary),
                                )
                                .selectable(true)
                                .wrap(),
                            );
                            ui.end_row();
                        }
                    });
            });
    });
    crate::ui::text_context_menu::register_selectable_zone(ui, zone.response.rect);
}

fn show_response_cookies(ui: &mut Ui, resp: &ApiResponse, palette: Palette) {
    if resp.cookies.is_empty() {
        empty_state(
            ui,
            palette,
            tr("No cookies", "Sem cookies"),
            tr(
                "No Set-Cookie header was returned in this response.",
                "Nenhum header Set-Cookie foi retornado nesta resposta.",
            ),
        );
        return;
    }
    let zone = code_frame(palette).show(ui, |ui| {
        egui::ScrollArea::vertical()
            .id_salt("resp_cookies_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Grid::new("resp_cookies_grid")
                    .num_columns(5)
                    .spacing([12.0, 5.0])
                    .show(ui, |ui| {
                        for h in [
                            tr("NAME", "NOME"),
                            tr("VALUE", "VALOR"),
                            tr("DOMAIN", "DOMÍNIO"),
                            "PATH",
                            "FLAGS",
                        ] {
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
    crate::ui::text_context_menu::register_selectable_zone(ui, zone.response.rect);
}

fn show_response_tests(ui: &mut Ui, resp: &ApiResponse, palette: Palette) {
    if resp.assertion_results.is_empty() {
        empty_state(
            ui,
            palette,
            tr("No assertions executed", "Nenhuma asserção executada"),
            tr(
                "Add rules in the request 'Tests' tab to validate them automatically.",
                "Adicione regras na aba 'Testes' da requisição para validá-las automaticamente.",
            ),
        );
        return;
    }

    egui::ScrollArea::vertical()
        .id_salt("resp_tests_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for res in &resp.assertion_results {
                let (badge, col) = if res.passed {
                    (tr("PASSED", "PASSOU"), SUCCESS_GREEN)
                } else {
                    (tr("FAILED", "FALHOU"), DANGER_RED)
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
