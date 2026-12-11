use crate::codegen::{CodeLanguage, generate_code_snippet};
use crate::i18n::{is_pt, tr};
use crate::models::{ApiRequest, ApiResponse, AuthConfig, KeyValue, SavedExample};
use crate::syntax::{highlight_json, try_pretty_json};
use crate::ui::theme::{ACCENT_ORANGE, DANGER_RED, Palette, method_color, status_color};
use crate::ui::widgets::{
    badge_pill, code_frame, icon_code_rail_button, icon_copy_button, icon_docs_rail_button,
    surface_card, underline_tab,
};
use egui::{Color32, CornerRadius, Frame, Margin, RichText, Stroke, Ui};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RightDrawerTab {
    Docs,
    Code,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExampleViewTab {
    Response,
    Request,
}

pub struct RightPanelState {
    pub active_tab: Option<RightDrawerTab>,
    pub language: CodeLanguage,
    pub resolve_vars: bool,
    pub editing_description: bool,
    pub expanded_examples: HashSet<Uuid>,
    example_sub_tabs: HashMap<Uuid, ExampleViewTab>,
    pub last_request_id: Option<Uuid>,
}

impl Default for RightPanelState {
    fn default() -> Self {
        Self {
            active_tab: None,
            language: CodeLanguage::Curl,
            resolve_vars: true,
            editing_description: false,
            expanded_examples: HashSet::new(),
            example_sub_tabs: HashMap::new(),
            last_request_id: None,
        }
    }
}

impl RightPanelState {
    pub fn toggle(&mut self, tab: RightDrawerTab) {
        if self.active_tab == Some(tab) {
            self.active_tab = None;
        } else {
            self.active_tab = Some(tab);
        }
    }

    pub fn open(&mut self, tab: RightDrawerTab) {
        self.active_tab = Some(tab);
    }

    /// Sync per-request UI state when user switches to a different request tab.
    pub fn sync_for_request(&mut self, req: &ApiRequest) {
        if self.last_request_id != Some(req.id) {
            self.last_request_id = Some(req.id);
            self.editing_description = false;
            self.expanded_examples.clear();
            if let Some(first) = req.examples.first() {
                self.expanded_examples.insert(first.id);
            }
        }
    }
}

pub enum RightPanelAction {
    None,
    Toast(String),
    LoadExampleIntoRequest(SavedExample),
}

pub fn show_right_rail(
    ui: &mut Ui,
    state: &mut RightPanelState,
    req: &ApiRequest,
    palette: Palette,
) {
    ui.vertical_centered(|ui| {
        ui.add_space(6.0);

        let has_doc = !req.description.trim().is_empty();
        let ex_count = req.examples.len();
        let docs_tip = if ex_count > 0 {
            format!(
                "{} ({ex_count})",
                tr(
                    "Documentation and saved examples",
                    "Documentação e exemplos salvos",
                )
            )
        } else if has_doc {
            tr("Request documentation", "Documentação da requisição").to_string()
        } else {
            tr(
                "Documentation and saved examples",
                "Documentação e exemplos salvos",
            )
            .to_string()
        };

        if icon_docs_rail_button(
            ui,
            state.active_tab == Some(RightDrawerTab::Docs),
            ex_count,
            has_doc,
            palette,
        )
        .on_hover_text(docs_tip)
        .clicked()
        {
            state.toggle(RightDrawerTab::Docs);
        }

        if ex_count > 0 {
            ui.label(
                RichText::new(format!("{ex_count}"))
                    .size(9.5)
                    .strong()
                    .color(if state.active_tab == Some(RightDrawerTab::Docs) {
                        ACCENT_ORANGE
                    } else {
                        palette.text_muted
                    }),
            );
        }

        ui.add_space(6.0);

        if icon_code_rail_button(ui, state.active_tab == Some(RightDrawerTab::Code), palette)
            .on_hover_text(tr(
                "Generate code (cURL, Python, Bash, Go, PHP and other languages)",
                "Gerar código (cURL, Python, Bash, Go, PHP e outras linguagens)",
            ))
            .clicked()
        {
            state.toggle(RightDrawerTab::Code);
        }
    });
}

#[allow(clippy::too_many_arguments)]
pub fn show_right_drawer(
    ui: &mut Ui,
    state: &mut RightPanelState,
    req: &mut ApiRequest,
    live_response: Option<&ApiResponse>,
    dirty: &mut bool,
    vars: &HashMap<String, String>,
    inherited_auth: &AuthConfig,
    inherited_headers: &[KeyValue],
    palette: Palette,
) -> RightPanelAction {
    state.sync_for_request(req);

    let Some(active_tab) = state.active_tab else {
        return RightPanelAction::None;
    };

    let mut close_drawer = false;

    // Header bar with tab switcher + close button
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let docs_count = if req.examples.is_empty() {
            None
        } else {
            Some(req.examples.len())
        };
        if underline_tab(
            ui,
            active_tab == RightDrawerTab::Docs,
            tr("Documentation", "Documentação"),
            docs_count,
            !req.description.trim().is_empty(),
            palette,
        )
        .clicked()
        {
            state.active_tab = Some(RightDrawerTab::Docs);
        }
        if underline_tab(
            ui,
            active_tab == RightDrawerTab::Code,
            tr("Code", "Código"),
            None,
            false,
            palette,
        )
        .clicked()
        {
            state.active_tab = Some(RightDrawerTab::Code);
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("×")
                            .size(15.0)
                            .strong()
                            .color(palette.text_muted),
                    )
                    .frame(false),
                )
                .on_hover_text(tr("Close side panel", "Fechar painel lateral"))
                .clicked()
            {
                close_drawer = true;
            }
        });
    });
    ui.separator();
    ui.add_space(6.0);

    let action = match active_tab {
        RightDrawerTab::Docs => {
            show_docs_tab(ui, state, req, live_response, dirty, palette)
        }
        RightDrawerTab::Code => {
            show_code_tab(
                ui,
                state,
                req,
                vars,
                inherited_auth,
                inherited_headers,
                palette,
            )
        }
    };

    if close_drawer {
        state.active_tab = None;
    }

    action
}

fn show_code_tab(
    ui: &mut Ui,
    state: &mut RightPanelState,
    req: &ApiRequest,
    vars: &HashMap<String, String>,
    inherited_auth: &AuthConfig,
    inherited_headers: &[KeyValue],
    palette: Palette,
) -> RightPanelAction {
    let mut action = RightPanelAction::None;

    let snippet = generate_code_snippet(
        state.language,
        req,
        vars,
        inherited_auth,
        inherited_headers,
        state.resolve_vars,
    );

    surface_card(palette).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr("Language:", "Linguagem:"))
                    .size(12.0)
                    .color(palette.text_secondary),
            );
            let combo_w = (ui.available_width() - 8.0).clamp(150.0, 260.0);
            egui::ComboBox::from_id_salt("right_drawer_code_lang")
                .width(combo_w)
                .selected_text(state.language.label())
                .show_ui(ui, |ui| {
                    for lang in CodeLanguage::all() {
                        ui.selectable_value(&mut state.language, lang, lang.label());
                    }
                });
        });

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.checkbox(
                &mut state.resolve_vars,
                tr("Resolve {{variables}}", "Resolver {{variáveis}}"),
            )
            .on_hover_text(tr(
                "Replaces environment/collection variables with their current values",
                "Substitui variáveis do ambiente/coleção pelos valores atuais",
            ));

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let copy_btn = egui::Button::new(
                    RichText::new(tr("Copy Code", "Copiar Código"))
                        .color(Color32::WHITE)
                        .strong()
                        .size(12.0),
                )
                .fill(ACCENT_ORANGE);
                if ui
                    .add(copy_btn)
                    .on_hover_text(tr(
                        "Copy ready-to-paste snippet for your console or editor",
                        "Copiar snippet pronto para colar no console ou editor",
                    ))
                    .clicked()
                {
                    ui.ctx().copy_text(snippet.clone());
                    action = RightPanelAction::Toast(if is_pt() {
                        format!(
                            "Código ({}) copiado para a área de transferência!",
                            state.language.label()
                        )
                    } else {
                        format!("Code ({}) copied to clipboard!", state.language.label())
                    });
                }
            });
        });
    });

    ui.add_space(8.0);

    let avail_h = ui.available_height().max(160.0);
    code_frame(palette).show(ui, |ui| {
        egui::ScrollArea::both()
            .id_salt(("right_drawer_code_scroll", req.id, state.language))
            .max_height(avail_h - 12.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut readonly = snippet.as_str();
                ui.add(
                    egui::TextEdit::multiline(&mut readonly)
                        .code_editor()
                        .desired_width(f32::INFINITY)
                        .frame(Frame::NONE),
                );
            });
    });

    action
}

fn show_docs_tab(
    ui: &mut Ui,
    state: &mut RightPanelState,
    req: &mut ApiRequest,
    live_response: Option<&ApiResponse>,
    dirty: &mut bool,
    palette: Palette,
) -> RightPanelAction {
    let mut action = RightPanelAction::None;
    let mut delete_example_idx: Option<usize> = None;

    egui::ScrollArea::vertical()
        .id_salt(("right_drawer_docs_scroll", req.id))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // Request title + method summary
            ui.horizontal_wrapped(|ui| {
                badge_pill(
                    ui,
                    req.method.as_str(),
                    method_color(&req.method),
                    palette.dark,
                    44.0,
                );
                ui.label(
                    RichText::new(&req.name)
                        .strong()
                        .size(13.5)
                        .color(palette.text_primary),
                );
            });
            if !req.url.trim().is_empty() {
                ui.add_space(2.0);
                ui.label(
                    RichText::new(req.url.trim())
                        .monospace()
                        .size(11.0)
                        .color(palette.text_muted),
                );
            }

            ui.add_space(8.0);

            // Description Section
            surface_card(palette).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(tr("Description", "Descrição"))
                            .strong()
                            .size(12.5)
                            .color(palette.text_primary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let btn_label = if state.editing_description {
                            tr("Done", "Concluir")
                        } else {
                            tr("Edit", "Editar")
                        };
                        if ui.small_button(btn_label).clicked() {
                            state.editing_description = !state.editing_description;
                        }
                    });
                });
                ui.add_space(4.0);

                if state.editing_description {
                    code_frame(palette).show(ui, |ui| {
                        let resp = ui.add(
                            egui::TextEdit::multiline(&mut req.description)
                                .hint_text(tr(
                                    "Add plain text or Markdown documentation for this request...",
                                    "Adicione documentação em texto ou Markdown para esta consulta...",
                                ))
                                .desired_width(f32::INFINITY)
                                .desired_rows(6)
                                .frame(Frame::NONE),
                        );
                        if resp.changed() {
                            *dirty = true;
                        }
                    });
                } else if req.description.trim().is_empty() {
                    ui.label(
                        RichText::new(tr(
                            "No description added for this request. Click Edit to add one.",
                            "Nenhuma descrição cadastrada para esta requisição. Clique em Editar para adicionar.",
                        ))
                        .size(11.5)
                        .italics()
                        .color(palette.text_muted),
                    );
                } else {
                    render_markdown_lite(ui, &req.description, palette);
                }
            });

            // Documented Parameters & Headers (only when at least one has a description)
            let documented_params: Vec<(&str, &KeyValue)> = req
                .path_params
                .iter()
                .filter(|p| !p.description.trim().is_empty())
                .map(|p| ("Path", p))
                .chain(
                    req.query_params
                        .iter()
                        .filter(|p| !p.description.trim().is_empty())
                        .map(|p| ("Query", p)),
                )
                .chain(
                    req.headers
                        .iter()
                        .filter(|p| !p.description.trim().is_empty())
                        .map(|p| ("Header", p)),
                )
                .collect();

            if !documented_params.is_empty() {
                ui.add_space(8.0);
                surface_card(palette).show(ui, |ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} ({})",
                            tr("Documented Parameters", "Parâmetros Documentados"),
                            documented_params.len()
                        ))
                        .strong()
                        .size(12.0)
                        .color(palette.text_primary),
                    );
                    ui.add_space(4.0);
                    for (kind, kv) in documented_params {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(format!("[{kind}]"))
                                    .monospace()
                                    .size(10.5)
                                    .color(palette.text_muted),
                            );
                            ui.label(
                                RichText::new(&kv.key)
                                    .monospace()
                                    .strong()
                                    .size(11.5)
                                    .color(palette.text_primary),
                            );
                            ui.label(
                                RichText::new(format!("— {}", kv.description.trim()))
                                    .size(11.5)
                                    .color(palette.text_secondary),
                            );
                        });
                    }
                });
            }

            ui.add_space(10.0);

            // Saved Examples / Mocked Consultations Section
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{} ({})",
                        tr("Saved Examples", "Exemplos Salvos"),
                        req.examples.len()
                    ))
                    .strong()
                    .size(12.5)
                    .color(palette.text_primary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(resp) = live_response {
                        if ui
                            .small_button(tr("+ Save Response", "+ Salvar Resposta"))
                            .on_hover_text(tr(
                                "Save the current response as a documented example for this request",
                                "Salvar a resposta atual como exemplo documentado desta requisição",
                            ))
                            .clicked()
                        {
                            let ex = SavedExample::from_live_response(req, resp);
                            let ex_id = ex.id;
                            req.examples.push(ex);
                            state.expanded_examples.insert(ex_id);
                            *dirty = true;
                            action = RightPanelAction::Toast(
                                tr(
                                    "Current response saved as example!",
                                    "Resposta atual salva como exemplo!",
                                )
                                .to_string(),
                            );
                        }
                    }
                });
            });
            ui.add_space(6.0);

            if req.examples.is_empty() {
                surface_card(palette).show(ui, |ui| {
                    ui.label(
                        RichText::new(tr(
                            "No saved examples for this request. Mocked examples imported from Collection v2.1 or OpenAPI specs appear here.",
                            "Nenhum exemplo salvo nesta requisição. Exemplos mocados importados de coleções v2.1 ou especificações OpenAPI aparecem aqui.",
                        ))
                        .size(11.5)
                        .color(palette.text_muted),
                    );
                });
            } else {
                for idx in 0..req.examples.len() {
                    let ex = &req.examples[idx];
                    let ex_id = ex.id;
                    let is_expanded = state.expanded_examples.contains(&ex_id);

                    let card_frame = Frame::new()
                        .fill(palette.surface)
                        .stroke(Stroke::new(
                            1.0,
                            if is_expanded {
                                palette.border_strong
                            } else {
                                palette.border
                            },
                        ))
                        .corner_radius(CornerRadius::same(7))
                        .inner_margin(Margin::same(8));

                    card_frame.show(ui, |ui| {
                        // Collapsible Example Header
                        ui.horizontal(|ui| {
                            let chevron = if is_expanded { "v" } else { ">" };
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(chevron)
                                            .monospace()
                                            .size(11.0)
                                            .color(palette.text_muted),
                                    )
                                    .frame(false),
                                )
                                .clicked()
                            {
                                if is_expanded {
                                    state.expanded_examples.remove(&ex_id);
                                } else {
                                    state.expanded_examples.insert(ex_id);
                                }
                            }

                            if let Some(code) = ex.status_code {
                                let label = if ex.status_text.is_empty() {
                                    code.to_string()
                                } else {
                                    format!("{code} {}", ex.status_text)
                                };
                                badge_pill(ui, &label, status_color(code), palette.dark, 38.0);
                            }

                            let title_resp = ui.add(
                                egui::Button::new(
                                    RichText::new(&ex.name)
                                        .strong()
                                        .size(12.0)
                                        .color(palette.text_primary),
                                )
                                .frame(false),
                            );
                            if title_resp.clicked() {
                                if is_expanded {
                                    state.expanded_examples.remove(&ex_id);
                                } else {
                                    state.expanded_examples.insert(ex_id);
                                }
                            }

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("×")
                                                    .size(13.0)
                                                    .color(DANGER_RED),
                                            )
                                            .frame(false),
                                        )
                                        .on_hover_text(tr("Remove example", "Remover exemplo"))
                                        .clicked()
                                    {
                                        delete_example_idx = Some(idx);
                                    }
                                },
                            );
                        });

                        if is_expanded {
                            ui.add_space(6.0);
                            let sub_tab = state
                                .example_sub_tabs
                                .entry(ex_id)
                                .or_insert(ExampleViewTab::Response);

                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                if underline_tab(
                                    ui,
                                    *sub_tab == ExampleViewTab::Response,
                                    tr("Response (Mock)", "Resposta (Mock)"),
                                    None,
                                    false,
                                    palette,
                                )
                                .clicked()
                                {
                                    *sub_tab = ExampleViewTab::Response;
                                }
                                if underline_tab(
                                    ui,
                                    *sub_tab == ExampleViewTab::Request,
                                    tr("Request", "Requisição"),
                                    None,
                                    false,
                                    palette,
                                )
                                .clicked()
                                {
                                    *sub_tab = ExampleViewTab::Request;
                                }
                            });
                            ui.separator();
                            ui.add_space(4.0);

                            match *sub_tab {
                                ExampleViewTab::Response => {
                                    if !ex.response_headers.is_empty() {
                                        egui::CollapsingHeader::new(
                                            RichText::new(format!(
                                                "{} ({})",
                                                tr("Response headers", "Headers da resposta"),
                                                ex.response_headers.len()
                                            ))
                                            .size(11.5)
                                            .color(palette.text_secondary),
                                        )
                                        .id_salt(("ex_resp_headers", ex_id))
                                        .show(ui, |ui| {
                                            for h in &ex.response_headers {
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.label(
                                                        RichText::new(format!("{}:", h.key))
                                                            .monospace()
                                                            .strong()
                                                            .size(11.0)
                                                            .color(palette.text_primary),
                                                    );
                                                    ui.label(
                                                        RichText::new(&h.value)
                                                            .monospace()
                                                            .size(11.0)
                                                            .color(palette.text_secondary),
                                                    );
                                                });
                                            }
                                        });
                                        ui.add_space(4.0);
                                    }

                                    if ex.response_body.trim().is_empty() {
                                        ui.label(
                                            RichText::new(tr(
                                                "(Empty response body)",
                                                "(Corpo da resposta vazio)",
                                            ))
                                            .size(11.0)
                                            .italics()
                                            .color(palette.text_muted),
                                        );
                                    } else {
                                        let pretty = try_pretty_json(&ex.response_body);
                                        let is_json = pretty.is_some();
                                        let display_body =
                                            pretty.unwrap_or_else(|| ex.response_body.clone());

                                        ui.horizontal(|ui| {
                                            let lang_label = if !ex.preview_language.is_empty() {
                                                ex.preview_language.to_uppercase()
                                            } else if is_json {
                                                "JSON".to_string()
                                            } else {
                                                "TEXT".to_string()
                                            };
                                            ui.label(
                                                RichText::new(format!("Body ({lang_label})"))
                                                    .size(11.0)
                                                    .color(palette.text_muted),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if icon_copy_button(ui, palette)
                                                        .on_hover_text(tr(
                                                            "Copy mocked response",
                                                            "Copiar resposta mocada",
                                                        ))
                                                        .clicked()
                                                    {
                                                        ui.ctx().copy_text(display_body.clone());
                                                        action = RightPanelAction::Toast(
                                                            if is_pt() {
                                                                format!(
                                                                    "Exemplo '{}' copiado!",
                                                                    ex.name
                                                                )
                                                            } else {
                                                                format!(
                                                                    "Example '{}' copied!",
                                                                    ex.name
                                                                )
                                                            },
                                                        );
                                                    }
                                                },
                                            );
                                        });
                                        ui.add_space(3.0);

                                        code_frame(palette).show(ui, |ui| {
                                            egui::ScrollArea::both()
                                                .id_salt(("ex_resp_body", ex_id))
                                                .max_height(240.0)
                                                .auto_shrink([false, true])
                                                .show(ui, |ui| {
                                                    if is_json {
                                                        let job = highlight_json(
                                                            &display_body,
                                                            palette.dark,
                                                            11.5,
                                                        );
                                                        ui.add(
                                                            egui::Label::new(job)
                                                                .selectable(true)
                                                                .wrap_mode(
                                                                    egui::TextWrapMode::Extend,
                                                                ),
                                                        );
                                                    } else {
                                                        let mut txt = display_body.as_str();
                                                        ui.add(
                                                            egui::TextEdit::multiline(&mut txt)
                                                                .code_editor()
                                                                .desired_width(f32::INFINITY)
                                                                .frame(Frame::NONE),
                                                        );
                                                    }
                                                });
                                        });
                                    }
                                }
                                ExampleViewTab::Request => {
                                    ui.horizontal_wrapped(|ui| {
                                        badge_pill(
                                            ui,
                                            ex.request_method.as_str(),
                                            method_color(&ex.request_method),
                                            palette.dark,
                                            42.0,
                                        );
                                        ui.label(
                                            RichText::new(&ex.request_url)
                                                .monospace()
                                                .size(11.0)
                                                .color(palette.text_primary),
                                        );
                                    });

                                    ui.add_space(4.0);
                                    if ui
                                        .small_button(tr(
                                            "Load into Request",
                                            "Carregar na Requisição",
                                        ))
                                        .on_hover_text(tr(
                                            "Loads this example's method, URL, headers and body into the current tab",
                                            "Carrega método, URL, headers e body deste exemplo na aba atual",
                                        ))
                                        .clicked()
                                    {
                                        action =
                                            RightPanelAction::LoadExampleIntoRequest(ex.clone());
                                    }

                                    if !ex.request_headers.is_empty() {
                                        ui.add_space(4.0);
                                        egui::CollapsingHeader::new(
                                            RichText::new(format!(
                                                "{} ({})",
                                                tr("Request headers", "Headers da requisição"),
                                                ex.request_headers.len()
                                            ))
                                            .size(11.5)
                                            .color(palette.text_secondary),
                                        )
                                        .id_salt(("ex_req_headers", ex_id))
                                        .show(ui, |ui| {
                                            for h in &ex.request_headers {
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.label(
                                                        RichText::new(format!("{}:", h.key))
                                                            .monospace()
                                                            .strong()
                                                            .size(11.0)
                                                            .color(palette.text_primary),
                                                    );
                                                    ui.label(
                                                        RichText::new(&h.value)
                                                            .monospace()
                                                            .size(11.0)
                                                            .color(palette.text_secondary),
                                                    );
                                                });
                                            }
                                        });
                                    }

                                    if !ex.request_body.trim().is_empty() {
                                        ui.add_space(4.0);
                                        let pretty = try_pretty_json(&ex.request_body);
                                        let is_json = pretty.is_some();
                                        let display_body =
                                            pretty.unwrap_or_else(|| ex.request_body.clone());

                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(tr(
                                                    "Request Body",
                                                    "Body da Requisição",
                                                ))
                                                .size(11.0)
                                                .color(palette.text_muted),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if icon_copy_button(ui, palette)
                                                        .on_hover_text(tr(
                                                            "Copy example body",
                                                            "Copiar body do exemplo",
                                                        ))
                                                        .clicked()
                                                    {
                                                        ui.ctx().copy_text(display_body.clone());
                                                        action = RightPanelAction::Toast(
                                                            tr(
                                                                "Example request body copied!",
                                                                "Body da requisição de exemplo copiado!",
                                                            )
                                                            .to_string(),
                                                        );
                                                    }
                                                },
                                            );
                                        });
                                        ui.add_space(3.0);

                                        code_frame(palette).show(ui, |ui| {
                                            egui::ScrollArea::both()
                                                .id_salt(("ex_req_body", ex_id))
                                                .max_height(180.0)
                                                .auto_shrink([false, true])
                                                .show(ui, |ui| {
                                                    if is_json {
                                                        let job = highlight_json(
                                                            &display_body,
                                                            palette.dark,
                                                            11.5,
                                                        );
                                                        ui.add(
                                                            egui::Label::new(job)
                                                                .selectable(true)
                                                                .wrap_mode(
                                                                    egui::TextWrapMode::Extend,
                                                                ),
                                                        );
                                                    } else {
                                                        let mut txt = display_body.as_str();
                                                        ui.add(
                                                            egui::TextEdit::multiline(&mut txt)
                                                                .code_editor()
                                                                .desired_width(f32::INFINITY)
                                                                .frame(Frame::NONE),
                                                        );
                                                    }
                                                });
                                        });
                                    }
                                }
                            }
                        }
                    });
                    ui.add_space(6.0);
                }
            }
        });

    if let Some(idx) = delete_example_idx {
        if idx < req.examples.len() {
            let removed = req.examples.remove(idx);
            state.expanded_examples.remove(&removed.id);
            state.example_sub_tabs.remove(&removed.id);
            *dirty = true;
            action = RightPanelAction::Toast(if is_pt() {
                format!("Exemplo '{}' removido.", removed.name)
            } else {
                format!("Example '{}' removed.", removed.name)
            });
        }
    }

    action
}

/// Lightweight Markdown renderer for OpenAPI/Collection documentation blocks
/// (headings, bullet lists, fenced code blocks, and paragraphs).
fn render_markdown_lite(ui: &mut Ui, text: &str, palette: Palette) {
    let mut in_code_block = false;
    let mut code_buf = String::new();

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            if in_code_block {
                let code = std::mem::take(&mut code_buf);
                code_frame(palette).show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(code.trim_end())
                                .monospace()
                                .size(11.5)
                                .color(palette.text_primary),
                        )
                        .selectable(true),
                    );
                });
                ui.add_space(4.0);
                in_code_block = false;
            } else {
                in_code_block = true;
            }
            continue;
        }

        if in_code_block {
            code_buf.push_str(line);
            code_buf.push('\n');
            continue;
        }

        if trimmed.is_empty() {
            ui.add_space(4.0);
        } else if let Some(h) = trimmed.strip_prefix("### ") {
            ui.add_space(3.0);
            ui.label(
                RichText::new(h)
                    .strong()
                    .size(12.5)
                    .color(palette.text_primary),
            );
        } else if let Some(h) = trimmed.strip_prefix("## ") {
            ui.add_space(4.0);
            ui.label(
                RichText::new(h)
                    .strong()
                    .size(13.5)
                    .color(palette.text_primary),
            );
        } else if let Some(h) = trimmed.strip_prefix("# ") {
            ui.add_space(4.0);
            ui.label(
                RichText::new(h)
                    .strong()
                    .size(14.5)
                    .color(palette.text_primary),
            );
        } else if let Some(item) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("•").color(ACCENT_ORANGE));
                ui.add(
                    egui::Label::new(
                        RichText::new(item)
                            .size(12.0)
                            .color(palette.text_secondary),
                    )
                    .selectable(true),
                );
            });
        } else {
            ui.add(
                egui::Label::new(
                    RichText::new(trimmed)
                        .size(12.0)
                        .color(palette.text_secondary),
                )
                .selectable(true),
            );
        }
    }

    if in_code_block && !code_buf.trim().is_empty() {
        code_frame(palette).show(ui, |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(code_buf.trim_end())
                        .monospace()
                        .size(11.5)
                        .color(palette.text_primary),
                )
                .selectable(true),
            );
        });
    }
}
