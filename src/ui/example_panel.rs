use crate::i18n::{is_pt, tr};
use crate::json_viewer::JsonTreeDoc;
use crate::models::{HttpMethod, KeyValue, SavedExample};
use crate::syntax::try_pretty_json;
use crate::ui::request_panel::BreadcrumbSegment;
use crate::ui::response_panel::{show_foldable_json_body, show_numbered_text_body};
use crate::ui::theme::{DANGER_RED, INFO_BLUE, Palette, method_color, status_color};
use crate::ui::widgets::{
    badge_pill, code_frame, icon_copy_button, icon_save_request_button, segmented_button,
    show_responsive_kv_table, splitter_handle, underline_tab,
};
use egui::{Color32, CornerRadius, Frame, Layout, Margin, Rect, RichText, Stroke, Ui, pos2, vec2};
use std::collections::HashSet;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExampleReqSubTab {
    Params,
    Headers,
    Body,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExampleRespSubTab {
    Body,
    Headers,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExamplePanelAction {
    None,
    Save,
    Delete,
    TryInRequest,
    ClickCollection(Uuid),
    ClickFolder {
        collection_id: Uuid,
        folder_chain: Vec<Uuid>,
    },
    ClickRequest {
        collection_id: Option<Uuid>,
        request_id: Uuid,
    },
    Toast(String),
}

pub struct ExamplePanelViewState {
    pub req_sub_tab: ExampleReqSubTab,
    pub resp_sub_tab: ExampleRespSubTab,
    pub edit_body_mode: bool,
    pub status_code_buf: String,
    pub json_doc: Option<JsonTreeDoc>,
    pub collapsed_lines: HashSet<usize>,
    pub search_query: String,
}

impl ExamplePanelViewState {
    pub fn from_example(ex: &SavedExample) -> Self {
        let status_code_buf = ex.status_code.map(|c| c.to_string()).unwrap_or_default();
        let json_doc = JsonTreeDoc::parse(&ex.response_body);
        Self {
            req_sub_tab: ExampleReqSubTab::Params,
            resp_sub_tab: ExampleRespSubTab::Body,
            edit_body_mode: false,
            status_code_buf,
            json_doc,
            collapsed_lines: HashSet::new(),
            search_query: String::new(),
        }
    }

    pub fn refresh_json_doc(&mut self, body: &str) {
        self.json_doc = JsonTreeDoc::parse(body);
        self.collapsed_lines.clear();
    }
}

#[allow(clippy::too_many_arguments)]
pub fn show_example_panel(
    ui: &mut Ui,
    example: &mut SavedExample,
    parent_request_id: Uuid,
    parent_request_name: &str,
    parent_collection_id: Option<Uuid>,
    breadcrumb: &[BreadcrumbSegment],
    view: &mut ExamplePanelViewState,
    dirty: &mut bool,
    horizontal_split: bool,
    split_fraction: &mut f32,
    palette: Palette,
) -> ExamplePanelAction {
    let mut action = ExamplePanelAction::None;

    // 1. Top Breadcrumb Bar: Collection > Folder 1 > Folder 2 > Parent Request > [Editable Example Name] + Save/Delete
    let row_w = ui.available_width();
    let right_controls_w = 72.0;
    let breadcrumb_w = (row_w - right_controls_w).max(140.0);

    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(breadcrumb_w, 26.0),
            Layout::left_to_right(egui::Align::Center),
            |ui| {
                egui::ScrollArea::horizontal()
                    .id_salt(("ex_breadcrumb_scroll", example.id))
                    .auto_shrink([false, true])
                    .scroll_bar_visibility(
                        egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                    )
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            badge_pill(ui, "e.g.", INFO_BLUE, palette.dark, 30.0);

                            if !breadcrumb.is_empty() {
                                let col_id = breadcrumb[0].id;
                                let mut folder_chain = Vec::new();
                                for seg in breadcrumb {
                                    if seg.is_collection {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(&seg.name)
                                                        .size(11.5)
                                                        .strong()
                                                        .color(palette.text_secondary),
                                                )
                                                .frame(false),
                                            )
                                            .on_hover_text(if is_pt() {
                                                format!("Abrir coleção '{}'", seg.name)
                                            } else {
                                                format!("Open collection '{}'", seg.name)
                                            })
                                            .clicked()
                                        {
                                            action = ExamplePanelAction::ClickCollection(col_id);
                                        }
                                    } else {
                                        folder_chain.push(seg.id);
                                        let chain_snapshot = folder_chain.clone();
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(&seg.name)
                                                        .size(11.5)
                                                        .color(palette.text_secondary),
                                                )
                                                .frame(false),
                                            )
                                            .on_hover_text(if is_pt() {
                                                format!(
                                                    "Localizar pasta '{}' na barra lateral",
                                                    seg.name
                                                )
                                            } else {
                                                format!("Locate folder '{}' in sidebar", seg.name)
                                            })
                                            .clicked()
                                        {
                                            action = ExamplePanelAction::ClickFolder {
                                                collection_id: col_id,
                                                folder_chain: chain_snapshot,
                                            };
                                        }
                                    }
                                    ui.label(
                                        RichText::new(">")
                                            .size(11.0)
                                            .color(palette.text_muted),
                                    );
                                }
                            }

                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(parent_request_name)
                                            .size(11.5)
                                            .color(palette.text_secondary),
                                    )
                                    .frame(false),
                                )
                                .on_hover_text(if is_pt() {
                                    format!("Abrir requisição '{}'", parent_request_name)
                                } else {
                                    format!("Open request '{}'", parent_request_name)
                                })
                                .clicked()
                            {
                                action = ExamplePanelAction::ClickRequest {
                                    collection_id: parent_collection_id,
                                    request_id: parent_request_id,
                                };
                            }

                            ui.label(RichText::new(">").size(11.0).color(palette.text_muted));

                            let name_w = ui.available_width().clamp(110.0, 240.0);
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut example.name)
                                        .hint_text(tr(
                                            "Example name (e.g. result)",
                                            "Nome do exemplo (ex: resultado)",
                                        ))
                                        .desired_width(name_w)
                                        .clip_text(true),
                                )
                                .changed()
                            {
                                *dirty = true;
                            }
                        });
                    });
            },
        );

        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            if ui
                .add_sized(
                    [26.0, 26.0],
                    egui::Button::new(RichText::new("×").size(14.0).strong().color(DANGER_RED)),
                )
                .on_hover_text(tr(
                    "Delete this saved example",
                    "Excluir este exemplo salvo",
                ))
                .clicked()
            {
                action = ExamplePanelAction::Delete;
            }
            let save_tip = if *dirty {
                tr(
                    "Save example * — unsaved changes (Ctrl+S)",
                    "Salvar exemplo * — há alterações não salvas (Ctrl+S)",
                )
            } else {
                tr(
                    "Save example to request (Ctrl+S)",
                    "Salvar exemplo na requisição (Ctrl+S)",
                )
            };
            if icon_save_request_button(ui, *dirty, palette)
                .on_hover_text(save_tip)
                .clicked()
            {
                action = ExamplePanelAction::Save;
            }
        });
    });

    ui.add_space(6.0);

    // 2. Split layout (Request Example on top/left, Mocked Response on bottom/right)
    if horizontal_split {
        let total_rect = ui.available_rect_before_wrap();
        let split_w = 10.0;
        let usable_w = (total_rect.width() - split_w).max(400.0);
        let left_w = (usable_w * *split_fraction).clamp(240.0, (usable_w - 240.0).max(240.0));

        let left_rect = Rect::from_min_size(total_rect.min, vec2(left_w, total_rect.height()));
        let split_rect = Rect::from_min_size(
            pos2(left_rect.right(), total_rect.top()),
            vec2(split_w, total_rect.height()),
        );
        let right_rect = Rect::from_min_max(
            pos2(split_rect.right(), total_rect.top()),
            total_rect.max,
        );

        ui.allocate_rect(total_rect, egui::Sense::hover());

        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(left_rect)
                .layout(Layout::top_down(egui::Align::Min)),
            |ui| {
                ui.set_clip_rect(left_rect);
                let req_act = show_example_request_pane(ui, example, view, dirty, palette);
                if !matches!(req_act, ExamplePanelAction::None) {
                    action = req_act;
                }
            },
        );

        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(split_rect)
                .layout(Layout::top_down(egui::Align::Center)),
            |ui| {
                splitter_handle(
                    ui,
                    "ex_horiz_split",
                    false,
                    usable_w,
                    split_fraction,
                    palette,
                );
            },
        );

        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(right_rect)
                .layout(Layout::top_down(egui::Align::Min)),
            |ui| {
                ui.set_clip_rect(right_rect);
                let resp_act = show_example_response_pane(ui, example, view, dirty, palette);
                if !matches!(resp_act, ExamplePanelAction::None) {
                    action = resp_act;
                }
            },
        );
    } else {
        let avail_h = ui.available_height();
        let top_h = ((avail_h - 14.0) * (*split_fraction).clamp(0.22, 0.72)).max(150.0);

        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), top_h),
            Layout::top_down(egui::Align::Min),
            |ui| {
                let req_act = show_example_request_pane(ui, example, view, dirty, palette);
                if !matches!(req_act, ExamplePanelAction::None) {
                    action = req_act;
                }
            },
        );

        splitter_handle(ui, "ex_vert_split", true, avail_h, split_fraction, palette);

        let resp_act = show_example_response_pane(ui, example, view, dirty, palette);
        if !matches!(resp_act, ExamplePanelAction::None) {
            action = resp_act;
        }
    }

    action
}

fn show_example_request_pane(
    ui: &mut Ui,
    example: &mut SavedExample,
    view: &mut ExamplePanelViewState,
    dirty: &mut bool,
    palette: Palette,
) -> ExamplePanelAction {
    let mut action = ExamplePanelAction::None;

    // Request URL bar with Method + URL + Try button
    Frame::new()
        .fill(palette.surface)
        .stroke(Stroke::new(1.0, palette.border_strong))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(6, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let m_color = method_color(&example.request_method);
                egui::ComboBox::from_id_salt(("ex_method_combo", example.id))
                    .width(92.0)
                    .selected_text(
                        RichText::new(example.request_method.as_str())
                            .color(m_color)
                            .strong()
                            .monospace(),
                    )
                    .show_ui(ui, |ui| {
                        for m in HttpMethod::standard_http_methods() {
                            if m.is_websocket() {
                                continue;
                            }
                            let col = method_color(&m);
                            if ui
                                .selectable_value(
                                    &mut example.request_method,
                                    m.clone(),
                                    RichText::new(m.as_str()).color(col).strong().monospace(),
                                )
                                .changed()
                            {
                                *dirty = true;
                            }
                        }
                    });

                let try_btn_w = 82.0;
                let url_w = (ui.available_width() - try_btn_w - 8.0).max(80.0);
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut example.request_url)
                            .hint_text(tr(
                                "https://api.example.com/endpoint",
                                "https://api.exemplo.com/endpoint",
                            ))
                            .desired_width(url_w)
                            .clip_text(true)
                            .font(egui::TextStyle::Monospace),
                    )
                    .changed()
                {
                    *dirty = true;
                }

                let try_btn = egui::Button::new(
                    RichText::new(tr("Try", "Testar"))
                        .color(Color32::WHITE)
                        .strong()
                        .size(12.5),
                )
                .fill(INFO_BLUE);
                if ui
                    .add_sized([try_btn_w, 26.0], try_btn)
                    .on_hover_text(tr(
                        "Load this example request into the request tab to try it",
                        "Carregar esta requisição de exemplo na aba da consulta para testar",
                    ))
                    .clicked()
                {
                    action = ExamplePanelAction::TryInRequest;
                }
            });
        });

    ui.add_space(6.0);

    // Sub-tabs: Params | Headers | Body
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let q_count = example
            .request_query_params
            .iter()
            .filter(|kv| kv.enabled && !kv.key.is_empty())
            .count();
        let h_count = example
            .request_headers
            .iter()
            .filter(|kv| kv.enabled && !kv.key.is_empty())
            .count();

        if underline_tab(
            ui,
            view.req_sub_tab == ExampleReqSubTab::Params,
            "Params",
            (q_count > 0).then_some(q_count),
            false,
            palette,
        )
        .clicked()
        {
            view.req_sub_tab = ExampleReqSubTab::Params;
        }
        if underline_tab(
            ui,
            view.req_sub_tab == ExampleReqSubTab::Headers,
            "Headers",
            (h_count > 0).then_some(h_count),
            false,
            palette,
        )
        .clicked()
        {
            view.req_sub_tab = ExampleReqSubTab::Headers;
        }
        if underline_tab(
            ui,
            view.req_sub_tab == ExampleReqSubTab::Body,
            "Body",
            None,
            !example.request_body.trim().is_empty(),
            palette,
        )
        .clicked()
        {
            view.req_sub_tab = ExampleReqSubTab::Body;
        }
    });
    ui.separator();
    ui.add_space(4.0);

    match view.req_sub_tab {
        ExampleReqSubTab::Params => {
            egui::ScrollArea::vertical()
                .id_salt(("ex_req_params_scroll", example.id))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if show_responsive_kv_table(
                        ui,
                        &format!("ex_req_params_{}", example.id),
                        &mut example.request_query_params,
                        true,
                        palette,
                    ) {
                        *dirty = true;
                    }
                    ui.add_space(4.0);
                    if ui
                        .small_button(tr("+ Add Parameter", "+ Adicionar Parâmetro"))
                        .clicked()
                    {
                        example.request_query_params.push(KeyValue::empty());
                        *dirty = true;
                    }
                });
        }
        ExampleReqSubTab::Headers => {
            egui::ScrollArea::vertical()
                .id_salt(("ex_req_headers_scroll", example.id))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if show_responsive_kv_table(
                        ui,
                        &format!("ex_req_headers_{}", example.id),
                        &mut example.request_headers,
                        true,
                        palette,
                    ) {
                        *dirty = true;
                    }
                    ui.add_space(4.0);
                    if ui
                        .small_button(tr("+ Add Header", "+ Adicionar Header"))
                        .clicked()
                    {
                        example.request_headers.push(KeyValue::empty());
                        *dirty = true;
                    }
                });
        }
        ExampleReqSubTab::Body => {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tr(
                        "Request Body (Example)",
                        "Body da Requisição (Exemplo)",
                    ))
                    .size(11.5)
                    .color(palette.text_muted),
                );
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button(tr("Format JSON", "Formatar JSON")).clicked() {
                        if let Some(pretty) = try_pretty_json(&example.request_body) {
                            example.request_body = pretty;
                            *dirty = true;
                        }
                    }
                });
            });
            ui.add_space(3.0);
            code_frame(palette).show(ui, |ui| {
                egui::ScrollArea::both()
                    .id_salt(("ex_req_body_edit", example.id))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if ui
                            .add(
                                egui::TextEdit::multiline(&mut example.request_body)
                                    .hint_text(tr(
                                        "Example payload sent with this request...",
                                        "Payload de exemplo enviado nesta requisição...",
                                    ))
                                    .code_editor()
                                    .desired_width(f32::INFINITY)
                                    .frame(Frame::NONE),
                            )
                            .changed()
                        {
                            *dirty = true;
                        }
                    });
            });
        }
    }

    action
}

fn show_example_response_pane(
    ui: &mut Ui,
    example: &mut SavedExample,
    view: &mut ExamplePanelViewState,
    dirty: &mut bool,
    palette: Palette,
) -> ExamplePanelAction {
    let mut action = ExamplePanelAction::None;

    // Header row: Body | Headers (N)   ...   Status Code: [200] [OK]
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if underline_tab(
            ui,
            view.resp_sub_tab == ExampleRespSubTab::Body,
            "Body",
            None,
            false,
            palette,
        )
        .clicked()
        {
            view.resp_sub_tab = ExampleRespSubTab::Body;
        }
        let rh_count = example.response_headers.len();
        if underline_tab(
            ui,
            view.resp_sub_tab == ExampleRespSubTab::Headers,
            "Headers",
            (rh_count > 0).then_some(rh_count),
            false,
            palette,
        )
        .clicked()
        {
            view.resp_sub_tab = ExampleRespSubTab::Headers;
        }

        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            if ui
                .add(
                    egui::TextEdit::singleline(&mut example.status_text)
                        .hint_text("OK")
                        .desired_width(72.0)
                        .font(egui::TextStyle::Monospace),
                )
                .on_hover_text(tr(
                    "HTTP status text (e.g. OK, Not Found)",
                    "Texto do status HTTP (ex: OK, Not Found)",
                ))
                .changed()
            {
                *dirty = true;
            }

            let status_color_val = example
                .status_code
                .map(status_color)
                .unwrap_or(palette.text_secondary);
            if ui
                .add(
                    egui::TextEdit::singleline(&mut view.status_code_buf)
                        .hint_text("200")
                        .desired_width(44.0)
                        .text_color(status_color_val)
                        .font(egui::TextStyle::Monospace),
                )
                .on_hover_text(tr(
                    "HTTP status code (e.g. 200, 201, 400, 404, 500)",
                    "Código HTTP (ex: 200, 201, 400, 404, 500)",
                ))
                .changed()
            {
                let digits: String = view
                    .status_code_buf
                    .chars()
                    .filter(|c| c.is_ascii_digit())
                    .take(3)
                    .collect();
                view.status_code_buf = digits;
                example.status_code = view.status_code_buf.parse::<u16>().ok();
                *dirty = true;
            }

            ui.label(
                RichText::new("Status Code")
                    .size(11.5)
                    .color(palette.text_muted),
            );
        });
    });
    ui.separator();
    ui.add_space(4.0);

    match view.resp_sub_tab {
        ExampleRespSubTab::Body => {
            // Controls row: Preview / Editar | Language | Formatar + Copiar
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
                            if segmented_button(
                                ui,
                                !view.edit_body_mode,
                                tr("Preview", "Visualizar"),
                                74.0,
                                palette,
                            )
                            .clicked()
                            {
                                view.edit_body_mode = false;
                            }
                            if segmented_button(
                                ui,
                                view.edit_body_mode,
                                tr("Edit", "Editar"),
                                60.0,
                                palette,
                            )
                            .clicked()
                            {
                                view.edit_body_mode = true;
                            }
                        });
                    });

                let cur_lang = if example.preview_language.is_empty() {
                    "json".to_string()
                } else {
                    example.preview_language.clone()
                };
                egui::ComboBox::from_id_salt(("ex_resp_lang", example.id))
                    .width(78.0)
                    .selected_text(cur_lang.to_uppercase())
                    .show_ui(ui, |ui| {
                        for (val, lbl) in [
                            ("json", "JSON"),
                            ("xml", "XML"),
                            ("html", "HTML"),
                            ("text", "TEXT"),
                        ] {
                            if ui
                                .selectable_label(cur_lang.eq_ignore_ascii_case(val), lbl)
                                .clicked()
                            {
                                example.preview_language = val.to_string();
                                *dirty = true;
                            }
                        }
                    });

                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    if icon_copy_button(ui, palette)
                        .on_hover_text(tr("Copy example response", "Copiar resposta de exemplo"))
                        .clicked()
                    {
                        let to_copy = try_pretty_json(&example.response_body)
                            .unwrap_or_else(|| example.response_body.clone());
                        ui.ctx().copy_text(to_copy);
                        action = ExamplePanelAction::Toast(if is_pt() {
                            format!("Resposta de exemplo '{}' copiada!", example.name)
                        } else {
                            format!("Example response '{}' copied!", example.name)
                        });
                    }
                    if view.edit_body_mode {
                        if ui
                            .small_button(tr("Format", "Formatar"))
                            .on_hover_text(tr(
                                "Format response JSON",
                                "Formatar JSON da resposta",
                            ))
                            .clicked()
                        {
                            if let Some(pretty) = try_pretty_json(&example.response_body) {
                                example.response_body = pretty;
                                view.refresh_json_doc(&example.response_body);
                                *dirty = true;
                            }
                        }
                    } else {
                        if let Some(doc) = &view.json_doc {
                            if ui
                                .small_button(tr("Collapse", "Recolher"))
                                .on_hover_text(tr(
                                    "Collapse nested JSON nodes",
                                    "Recolher nós aninhados do JSON",
                                ))
                                .clicked()
                            {
                                doc.collapse_nested(&mut view.collapsed_lines);
                            }
                            if ui
                                .small_button(tr("Expand", "Expandir"))
                                .on_hover_text(tr("Expand all JSON", "Expandir todo o JSON"))
                                .clicked()
                            {
                                view.collapsed_lines.clear();
                            }
                        }
                        ui.add(
                            egui::TextEdit::singleline(&mut view.search_query)
                                .hint_text(tr("Filter...", "Filtrar..."))
                                .desired_width(130.0)
                                .clip_text(true),
                        );
                    }
                });
            });

            ui.add_space(5.0);

            if view.edit_body_mode {
                code_frame(palette).show(ui, |ui| {
                    egui::ScrollArea::both()
                        .id_salt(("ex_resp_body_edit", example.id))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if ui
                                .add(
                                    egui::TextEdit::multiline(&mut example.response_body)
                                        .hint_text(tr(
                                            "Paste or edit the mocked response JSON/text...",
                                            "Cole ou edite o JSON/texto mocado da resposta...",
                                        ))
                                        .code_editor()
                                        .desired_width(f32::INFINITY)
                                        .frame(Frame::NONE),
                                )
                                .changed()
                            {
                                view.refresh_json_doc(&example.response_body);
                                *dirty = true;
                            }
                        });
                });
            } else {
                ui.push_id(("ex_resp_view", example.id), |ui| {
                    if let Some(doc) = &view.json_doc {
                        show_foldable_json_body(
                            ui,
                            doc,
                            &mut view.collapsed_lines,
                            &view.search_query,
                            palette,
                        );
                    } else {
                        show_numbered_text_body(
                            ui,
                            &example.response_body,
                            &view.search_query,
                            palette,
                        );
                    }
                });
            }
        }
        ExampleRespSubTab::Headers => {
            egui::ScrollArea::vertical()
                .id_salt(("ex_resp_headers_scroll", example.id))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if show_responsive_kv_table(
                        ui,
                        &format!("ex_resp_headers_{}", example.id),
                        &mut example.response_headers,
                        true,
                        palette,
                    ) {
                        *dirty = true;
                    }
                    ui.add_space(4.0);
                    if ui
                        .small_button(tr("+ Add Header", "+ Adicionar Header"))
                        .clicked()
                    {
                        example.response_headers.push(KeyValue::empty());
                        *dirty = true;
                    }
                });
        }
    }

    action
}
