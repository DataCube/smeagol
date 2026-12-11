use crate::i18n::{is_pt, tr};
use crate::models::{ApiKeyLocation, AuthConfig, Collection, CollectionVariable, Folder, KeyValue};
use crate::ui::request_panel::show_auth_fields;
use crate::ui::theme::{ACCENT_ORANGE, COLLECTION_TEAL, Palette, WARN_AMBER};
use crate::ui::widgets::{
    badge_pill, show_responsive_kv_table, surface_card, underline_tab,
};
use egui::{Align, Color32, CornerRadius, Frame, Layout, Margin, RichText, Sense, Stroke, Ui, vec2};
use std::collections::HashSet;

pub const COLLECTION_BADGE_COLOR: Color32 = COLLECTION_TEAL;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollectionSubTab {
    Overview,
    Auth,
    Headers,
    Variables,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollectionPanelAction {
    None,
    Save,
    NewRequest,
    Export,
    ApplyInheritAuthToAll,
}

pub fn show_collection_panel(
    ui: &mut Ui,
    collection: &mut Collection,
    sub_tab: &mut CollectionSubTab,
    palette: Palette,
) -> (bool, CollectionPanelAction) {
    let mut changed = false;
    let mut action = CollectionPanelAction::None;
    let dup_indices = collection.duplicate_variable_indices();
    let has_dups = !dup_indices.is_empty();

    // Header row: COL badge pill + editable collection name + quick actions
    ui.horizontal(|ui| {
        badge_pill(
            ui,
            tr("COLLECTION", "COLEÇÃO"),
            COLLECTION_BADGE_COLOR,
            palette.dark,
            64.0,
        );
        if ui
            .add(
                egui::TextEdit::singleline(&mut collection.name)
                    .hint_text(tr("Collection name", "Nome da coleção"))
                    .desired_width(260.0),
            )
            .changed()
        {
            changed = true;
        }

        if has_dups {
            badge_pill(
                ui,
                tr("! DUPLICATE VAR", "! VAR DUPLICADA"),
                WARN_AMBER,
                palette.dark,
                110.0,
            )
            .on_hover_text(tr(
                "There are active variables with the same name. Fix or disable the older one to save.",
                "Existem variáveis ativas com o mesmo nome. Corrija ou desative a mais antiga para salvar.",
            ));
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .button(tr(
                    "Export (OpenAPI / YAML / JSON)",
                    "Exportar (OpenAPI / YAML / JSON)",
                ))
                .clicked()
            {
                action = CollectionPanelAction::Export;
            }
            let add_btn = egui::Button::new(
                RichText::new(tr("+ New Request", "+ Nova Requisição"))
                    .color(Color32::WHITE)
                    .strong(),
            )
            .fill(ACCENT_ORANGE);
            if ui.add(add_btn).clicked() {
                action = CollectionPanelAction::NewRequest;
            }
            let save_resp = ui
                .add_enabled(!has_dups, egui::Button::new(tr("Save", "Salvar")))
                .on_disabled_hover_text(tr(
                    "Cannot save while duplicate variables are active",
                    "Não é possível salvar enquanto houver variáveis duplicadas ativas",
                ));
            if save_resp.clicked() {
                action = CollectionPanelAction::Save;
            }
        });
    });

    ui.add_space(8.0);

    // Underline sub-tabs: Overview | Auth | Headers | Variables
    let active_headers = collection
        .headers
        .iter()
        .filter(|h| h.enabled && !h.key.trim().is_empty())
        .count();
    let active_vars = collection
        .variables
        .iter()
        .filter(|v| v.enabled && !v.key.trim().is_empty())
        .count();
    let has_auth = !matches!(collection.auth, AuthConfig::None | AuthConfig::Inherit);

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if underline_tab(
            ui,
            *sub_tab == CollectionSubTab::Overview,
            tr("Overview", "Visão Geral"),
            None,
            false,
            palette,
        )
        .clicked()
        {
            *sub_tab = CollectionSubTab::Overview;
        }
        if underline_tab(
            ui,
            *sub_tab == CollectionSubTab::Auth,
            "Auth",
            None,
            has_auth,
            palette,
        )
        .clicked()
        {
            *sub_tab = CollectionSubTab::Auth;
        }
        if underline_tab(
            ui,
            *sub_tab == CollectionSubTab::Headers,
            "Headers",
            Some(active_headers),
            false,
            palette,
        )
        .clicked()
        {
            *sub_tab = CollectionSubTab::Headers;
        }
        let vars_label = if has_dups {
            tr("! Variables", "! Variáveis")
        } else {
            tr("Variables", "Variáveis")
        };
        if underline_tab(
            ui,
            *sub_tab == CollectionSubTab::Variables,
            vars_label,
            Some(active_vars),
            has_dups,
            palette,
        )
        .clicked()
        {
            *sub_tab = CollectionSubTab::Variables;
        }
    });

    ui.separator();
    ui.add_space(8.0);

    egui::ScrollArea::vertical()
        .id_salt(("col_panel_scroll", collection.id, *sub_tab as u8))
        .auto_shrink([false, false])
        .show(ui, |ui| match sub_tab {
            CollectionSubTab::Overview => {
                if show_overview_tab(ui, collection, palette) {
                    changed = true;
                }
            }
            CollectionSubTab::Auth => {
                let (auth_changed, apply_all) = show_collection_auth_tab(ui, collection, palette);
                if auth_changed {
                    changed = true;
                }
                if apply_all {
                    action = CollectionPanelAction::ApplyInheritAuthToAll;
                }
            }
            CollectionSubTab::Headers => {
                if show_collection_headers_tab(ui, collection, palette) {
                    changed = true;
                }
            }
            CollectionSubTab::Variables => {
                if show_collection_variables_tab(ui, collection, &dup_indices, palette) {
                    changed = true;
                }
            }
        });

    (changed, action)
}

fn show_overview_tab(ui: &mut Ui, collection: &mut Collection, palette: Palette) -> bool {
    let mut changed = false;

    let total_reqs = collection.all_requests().len();
    let total_folders = count_folders(&collection.folders);
    let enabled_headers = collection
        .headers
        .iter()
        .filter(|h| h.enabled && !h.key.trim().is_empty())
        .count();
    let enabled_vars = collection
        .variables
        .iter()
        .filter(|v| v.enabled && !v.key.trim().is_empty())
        .count();

    // Metric summary cards row
    ui.columns(4, |cols| {
        stat_card(
            &mut cols[0],
            tr("REQUESTS", "REQUISIÇÕES"),
            &total_reqs.to_string(),
            palette,
        );
        stat_card(
            &mut cols[1],
            tr("FOLDERS", "PASTAS"),
            &total_folders.to_string(),
            palette,
        );
        stat_card(
            &mut cols[2],
            tr("INHERITED HEADERS", "HEADERS HERDADOS"),
            &enabled_headers.to_string(),
            palette,
        );
        stat_card(
            &mut cols[3],
            tr("VARIABLES", "VARIÁVEIS"),
            &enabled_vars.to_string(),
            palette,
        );
    });

    ui.add_space(12.0);

    surface_card(palette).show(ui, |ui| {
        ui.label(
            RichText::new(tr("Collection Details", "Detalhes da Coleção"))
                .strong()
                .size(13.5)
                .color(palette.text_primary),
        );
        ui.add_space(8.0);

        let field_w = (ui.available_width() - 180.0).clamp(240.0, 520.0);
        egui::Grid::new(("col_overview_grid", collection.id))
            .num_columns(2)
            .spacing([14.0, 10.0])
            .show(ui, |ui| {
                ui.label(
                    RichText::new(tr("Collection Name:", "Nome da Coleção:"))
                        .color(palette.text_secondary),
                );
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut collection.name).desired_width(field_w),
                    )
                    .changed()
                {
                    changed = true;
                }
                ui.end_row();

                ui.label(RichText::new("Base URL ({{baseUrl}}):").color(palette.text_secondary));
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut collection.base_url)
                            .hint_text(tr(
                                "https://api.example.com/v1",
                                "https://api.exemplo.com/v1",
                            ))
                            .desired_width(field_w)
                            .font(egui::TextStyle::Monospace),
                    )
                    .changed()
                {
                    changed = true;
                }
                ui.end_row();

                ui.label(
                    RichText::new(tr("Default Authentication:", "Autenticação Padrão:"))
                        .color(palette.text_secondary),
                );
                ui.label(
                    RichText::new(collection.auth.label())
                        .strong()
                        .color(palette.text_primary),
                );
                ui.end_row();

                ui.label(
                    RichText::new(tr("Description:", "Descrição:")).color(palette.text_secondary),
                );
                if ui
                    .add(
                        egui::TextEdit::multiline(&mut collection.description)
                            .hint_text(tr(
                                "Documentation or notes about this collection...",
                                "Documentação ou notas sobre esta coleção...",
                            ))
                            .desired_width(field_w)
                            .desired_rows(4),
                    )
                    .changed()
                {
                    changed = true;
                }
                ui.end_row();
            });

        ui.add_space(8.0);
        ui.label(
            RichText::new(tr(
                "All changes are automatically saved to disk (100% local, no cloud).",
                "Todas as alterações são salvas automaticamente em disco (100% local, sem nuvem).",
            ))
            .size(11.5)
            .color(palette.text_muted),
        );
    });

    changed
}

fn stat_card(ui: &mut Ui, label: &str, value: &str, palette: Palette) {
    surface_card(palette)
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new(label)
                    .size(10.0)
                    .strong()
                    .color(palette.text_muted),
            );
            ui.add_space(2.0);
            ui.label(
                RichText::new(value)
                    .size(20.0)
                    .strong()
                    .monospace()
                    .color(palette.text_primary),
            );
        });
}

fn show_collection_auth_tab(
    ui: &mut Ui,
    collection: &mut Collection,
    palette: Palette,
) -> (bool, bool) {
    let mut changed = false;
    let mut apply_all = false;

    surface_card(palette).show(ui, |ui| {
        ui.label(
            RichText::new(tr(
                "Collection Default Authentication",
                "Autenticação Padrão da Coleção",
            ))
            .strong()
            .size(13.5),
        );
        ui.label(
            RichText::new(tr(
                "Requests set to 'Inherit from Collection' will automatically use this authentication.",
                "Requisições configuradas com 'Herdar da Coleção' usarão automaticamente esta autenticação.",
            ))
            .size(12.0)
            .color(palette.text_muted),
        );
        ui.add_space(10.0);

        let mut kind_idx = match &collection.auth {
            AuthConfig::None | AuthConfig::Inherit => 0,
            AuthConfig::Bearer { .. } => 1,
            AuthConfig::Basic { .. } => 2,
            AuthConfig::ApiKey { .. } => 3,
            AuthConfig::OAuth2 { .. } => 4,
        };

        let labels = [
            tr("No Auth", "Sem Autenticação"),
            "Bearer Token",
            "Basic Auth",
            "API Key",
            "OAuth 2.0",
        ];

        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Type:", "Tipo:")).color(palette.text_secondary));
            let prev = kind_idx;
            egui::ComboBox::from_id_salt(("col_tab_auth_type", collection.id))
                .width(190.0)
                .selected_text(labels[kind_idx])
                .show_ui(ui, |ui| {
                    for (i, label) in labels.iter().enumerate() {
                        ui.selectable_value(&mut kind_idx, i, *label);
                    }
                });
            if kind_idx != prev {
                collection.auth = match kind_idx {
                    1 => AuthConfig::Bearer {
                        token: String::new(),
                    },
                    2 => AuthConfig::Basic {
                        username: String::new(),
                        password: String::new(),
                    },
                    3 => AuthConfig::ApiKey {
                        key: "X-API-Key".to_string(),
                        value: String::new(),
                        location: ApiKeyLocation::Header,
                    },
                    4 => AuthConfig::OAuth2 {
                        token: String::new(),
                        header_prefix: "Bearer".to_string(),
                    },
                    _ => AuthConfig::None,
                };
                changed = true;
            }
        });

        ui.add_space(10.0);
        show_auth_fields(ui, &mut collection.auth, &mut changed, palette);

        ui.add_space(14.0);
        ui.separator();
        ui.add_space(8.0);
        if ui
            .button(tr(
                "Apply 'Inherit from Collection' to all requests",
                "Aplicar 'Herdar da Coleção' em todas as requisições",
            ))
            .on_hover_text(tr(
                "Sets Auth = 'Inherit from Collection' on all requests in this collection",
                "Define Auth = 'Herdar da Coleção' em todas as requisições desta coleção",
            ))
            .clicked()
        {
            apply_all = true;
        }
    });

    (changed, apply_all)
}

fn show_collection_headers_tab(
    ui: &mut Ui,
    collection: &mut Collection,
    palette: Palette,
) -> bool {
    let mut changed = false;

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(tr(
                "Collection Default Headers",
                "Headers Padrão da Coleção",
            ))
            .strong()
            .color(palette.text_secondary),
        );
        if ui
            .small_button(tr("+ Add Header", "+ Adicionar Header"))
            .clicked()
        {
            collection.headers.push(KeyValue::empty());
            changed = true;
        }
        ui.menu_button("Presets", |ui| {
            let presets = [
                ("Content-Type", "application/json"),
                ("Accept", "application/json"),
                ("X-API-Version", "1"),
                ("Cache-Control", "no-cache"),
                ("Accept-Language", tr("en-US,en;q=0.9", "pt-BR,pt;q=0.9")),
            ];
            for (k, v) in presets {
                if ui.button(format!("{k}: {v}")).clicked() {
                    collection.headers.push(KeyValue::new(k, v));
                    changed = true;
                    ui.close();
                }
            }
        });
    });

    ui.label(
        RichText::new(tr(
            "These headers are automatically sent with all requests in this collection (supports {{variables}}). If a request defines the same header, the request value takes precedence.",
            "Estes headers são enviados automaticamente em todas as requisições desta coleção (suportam {{variaveis}}). Se uma requisição definir o mesmo header, o valor da requisição prevalece.",
        ))
        .size(11.5)
        .color(palette.text_muted),
    );
    ui.add_space(6.0);

    let id = format!("col_headers_{}", collection.id);
    if show_responsive_kv_table(ui, &id, &mut collection.headers, true, palette) {
        changed = true;
    }

    changed
}

fn show_collection_variables_tab(
    ui: &mut Ui,
    collection: &mut Collection,
    dup_indices: &HashSet<usize>,
    palette: Palette,
) -> bool {
    let mut changed = false;

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(tr("Collection Variables", "Variáveis da Coleção"))
                .strong()
                .color(palette.text_secondary),
        );
        if ui
            .small_button(tr("+ Add Variable", "+ Adicionar Variável"))
            .clicked()
        {
            collection.variables.push(CollectionVariable::empty());
            changed = true;
        }
        if !collection.variables.is_empty() {
            if ui
                .small_button(tr("Reset Current", "Resetar Correntes"))
                .on_hover_text(tr(
                    "Copies 'Value' to 'Current Value' for all variables",
                    "Copia 'Valor' para 'Valor Corrente' em todas as variáveis",
                ))
                .clicked()
            {
                for v in &mut collection.variables {
                    v.current_value = v.value.clone();
                }
                changed = true;
            }
            if ui
                .small_button(tr("Persist to Value", "Persistir p/ Valor"))
                .on_hover_text(tr(
                    "Copies 'Current Value' to 'Value' (including it in exports)",
                    "Copia 'Valor Corrente' para 'Valor' (passando a incluí-lo nas exportações)",
                ))
                .clicked()
            {
                for v in &mut collection.variables {
                    if !v.current_value.is_empty() {
                        v.value = v.current_value.clone();
                    }
                }
                changed = true;
            }
        }
    });

    ui.label(
        RichText::new(tr(
            "Use {{key}} in requests within this collection. 'Current Value' is used locally when running requests and is NOT exported; when exporting the collection, only the 'Value' column is included.",
            "Use {{chave}} nas requisições desta coleção. O 'Valor Corrente' é usado localmente nas execuções e NÃO é exportado; ao exportar a coleção, apenas a coluna 'Valor' é incluída.",
        ))
        .size(11.5)
        .color(palette.text_muted),
    );

    if !dup_indices.is_empty() {
        ui.add_space(6.0);
        Frame::new()
            .fill(Color32::from_rgba_unmultiplied(245, 166, 35, if palette.dark { 30 } else { 38 }))
            .stroke(Stroke::new(1.0, WARN_AMBER))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(10, 7))
            .show(ui, |ui| {
                ui.set_min_width((ui.available_width() - 22.0).max(200.0));
                ui.horizontal(|ui| {
                    badge_pill(ui, "!", WARN_AMBER, palette.dark, 22.0);
                    ui.label(
                        RichText::new(tr(
                            "Active duplicate variable! Disable the older variable or rename the duplicate (highlighted in yellow) to save.",
                            "Variável duplicada ativa! Desative a variável mais antiga ou renomeie a duplicada (destacada em amarelo) para poder salvar.",
                        ))
                        .size(12.0)
                        .color(WARN_AMBER)
                        .strong(),
                    );
                });
            });
    }

    ui.add_space(6.0);

    let id = format!("col_vars_{}", collection.id);
    if show_collection_vars_table(ui, &id, &mut collection.variables, dup_indices, palette) {
        changed = true;
    }

    changed
}

fn show_collection_vars_table(
    ui: &mut Ui,
    id_prefix: &str,
    items: &mut Vec<CollectionVariable>,
    dup_indices: &HashSet<usize>,
    palette: Palette,
) -> bool {
    let mut changed = false;
    let mut remove_idx: Option<usize> = None;

    let outer_w = ui.available_width().max(440.0);
    let inner_w = (outer_w - 18.0).max(420.0);
    let spacing_x = 6.0;
    let check_w = 22.0;
    let warn_w = 22.0;
    let del_w = 24.0;
    // Columns: [check] [warn] [key] [val] [cur] [desc] [del] -> 6 gaps between 7 columns
    let flex = (inner_w - check_w - warn_w - del_w - spacing_x * 6.0).max(300.0);
    let key_w = (flex * 0.21).floor().max(75.0);
    let val_w = (flex * 0.28).floor().max(90.0);
    let cur_w = (flex * 0.30).floor().max(95.0);
    let desc_w = (flex - key_w - val_w - cur_w).floor().max(60.0);

    Frame::new()
        .fill(palette.code_bg)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::ZERO)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;

            // Header strip (100% flush with body strip)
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
                        ui.add_space(check_w + warn_w + spacing_x);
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
                                RichText::new(tr("VALUE (EXPORTED)", "VALOR (EXPORTADO)"))
                                    .size(10.5)
                                    .strong()
                                    .color(palette.text_muted),
                            ),
                        );
                        ui.add_sized(
                            [cur_w, 16.0],
                            egui::Label::new(
                                RichText::new(tr(
                                    "CURRENT VALUE (LOCAL)",
                                    "VALOR CORRENTE (LOCAL)",
                                ))
                                .size(10.5)
                                .strong()
                                .color(palette.accent),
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
                        ui.add_space(del_w);
                    });
                });

            // 1px horizontal divider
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
                    ui.spacing_mut().item_spacing.y = 5.0;

                    if items.is_empty() {
                        ui.label(
                            RichText::new(tr(
                                "No variables defined. Click '+ Add Variable' above.",
                                "Nenhuma variável cadastrada. Clique em '+ Adicionar Variável' acima.",
                            ))
                            .size(12.0)
                            .color(palette.text_muted),
                        );
                        return;
                    }

                    ui.push_id(id_prefix, |ui| {
                        for (idx, item) in items.iter_mut().enumerate() {
                            let is_dup = dup_indices.contains(&idx);
                            let row_frame = if is_dup {
                                Frame::new()
                                    .fill(Color32::from_rgba_unmultiplied(
                                        245,
                                        166,
                                        35,
                                        if palette.dark { 36 } else { 44 },
                                    ))
                                    .stroke(Stroke::new(1.0, WARN_AMBER))
                                    .corner_radius(CornerRadius::same(5))
                                    .inner_margin(Margin::symmetric(0, 3))
                            } else {
                                Frame::NONE
                            };

                            row_frame.show(ui, |ui| {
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

                                        if is_dup {
                                            let dup_hint = if is_pt() {
                                                format!(
                                                    "Variável duplicada '{}': já existe uma variável ativa com este nome. Desative a mais antiga ou altere o nome para salvar.",
                                                    item.key.trim()
                                                )
                                            } else {
                                                format!(
                                                    "Duplicate variable '{}': an active variable with this name already exists. Disable the older one or rename it to save.",
                                                    item.key.trim()
                                                )
                                            };
                                            badge_pill(ui, "!", WARN_AMBER, palette.dark, warn_w)
                                                .on_hover_text(dup_hint);
                                        } else {
                                            ui.add_space(warn_w);
                                        }

                                        let mut key_edit = egui::TextEdit::singleline(&mut item.key)
                                            .hint_text(tr("key", "chave"))
                                            .clip_text(true)
                                            .font(egui::TextStyle::Monospace);
                                        if is_dup {
                                            key_edit = key_edit.text_color(WARN_AMBER);
                                        }
                                        if ui.add_sized([key_w, 24.0], key_edit).changed() {
                                            changed = true;
                                        }

                                        if ui
                                            .add_sized(
                                                [val_w, 24.0],
                                                egui::TextEdit::singleline(&mut item.value)
                                                    .hint_text(tr(
                                                        "initial value (exported)",
                                                        "valor inicial (exportado)",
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
                                                [cur_w, 24.0],
                                                egui::TextEdit::singleline(&mut item.current_value)
                                                    .hint_text(tr(
                                                        "current value (used in reqs)",
                                                        "valor corrente (usado nas reqs)",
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

                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if ui
                                                .add_sized(
                                                    [del_w, 24.0],
                                                    egui::Button::new(
                                                        RichText::new("×")
                                                            .size(14.0)
                                                            .color(if is_dup {
                                                                WARN_AMBER
                                                            } else {
                                                                palette.text_muted
                                                            }),
                                                    )
                                                    .frame(false),
                                                )
                                                .on_hover_text(tr(
                                                    "Remove variable",
                                                    "Remover variável",
                                                ))
                                                .clicked()
                                            {
                                                remove_idx = Some(idx);
                                            }
                                        });
                                    });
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

fn count_folders(folders: &[Folder]) -> usize {
    folders.iter().map(|f| 1 + count_folders(&f.folders)).sum()
}

/// Sets `AuthConfig::Inherit` on every request inside the collection.
pub fn set_inherit_auth_on_all_requests(collection: &mut Collection) {
    for req in &mut collection.requests {
        req.auth = AuthConfig::Inherit;
    }
    fn recurse(folder: &mut Folder) {
        for req in &mut folder.requests {
            req.auth = AuthConfig::Inherit;
        }
        for sub in &mut folder.folders {
            recurse(sub);
        }
    }
    for folder in &mut collection.folders {
        recurse(folder);
    }
}
