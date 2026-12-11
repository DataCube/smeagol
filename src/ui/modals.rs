use crate::exporters::{ExportFormat, export_collection_to_file, export_collection_to_string};
use crate::importers::{import_collection_from_file, import_collection_from_str, import_curl_command};
use crate::models::{ApiRequest, Collection, EnvVariable, Environment};
use crate::storage::workspace_file_path;
use crate::ui::theme::{ACCENT_ORANGE, COLLECTION_TEAL, DANGER_RED, Palette, SUCCESS_GREEN};
use crate::ui::widgets::{badge_pill, code_frame, paint_brand_mark, surface_card, underline_tab};
use egui::{Color32, Context, RichText};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportMode {
    SpecOrCollection,
    Curl,
}

pub struct ImportModalState {
    pub open: bool,
    pub mode: ImportMode,
    pub pasted_text: String,
    pub status_msg: Option<(bool, String)>,
}

impl Default for ImportModalState {
    fn default() -> Self {
        Self {
            open: false,
            mode: ImportMode::SpecOrCollection,
            pasted_text: String::new(),
            status_msg: None,
        }
    }
}

pub struct ExportModalState {
    pub open: bool,
    pub collection_id: Option<Uuid>,
    pub format: ExportFormat,
    pub status_msg: Option<(bool, String)>,
}

impl Default for ExportModalState {
    fn default() -> Self {
        Self {
            open: false,
            collection_id: None,
            format: ExportFormat::OpenApiYaml,
            status_msg: None,
        }
    }
}

pub struct EnvModalState {
    pub open: bool,
    pub selected_env_id: Option<Uuid>,
    pub editing_globals: bool,
    pub new_env_name: String,
    pub var_filter: String,
}

impl Default for EnvModalState {
    fn default() -> Self {
        Self {
            open: false,
            selected_env_id: None,
            editing_globals: false,
            new_env_name: String::new(),
            var_filter: String::new(),
        }
    }
}

pub struct CurlModalState {
    pub open: bool,
    pub command: String,
}

impl Default for CurlModalState {
    fn default() -> Self {
        Self {
            open: false,
            command: String::new(),
        }
    }
}

pub struct SaveToCollectionModalState {
    pub open: bool,
    pub target_collection_id: Option<Uuid>,
    pub new_collection_name: String,
}

impl Default for SaveToCollectionModalState {
    fn default() -> Self {
        Self {
            open: false,
            target_collection_id: None,
            new_collection_name: String::new(),
        }
    }
}

pub enum ImportModalResult {
    None,
    ImportedCollection(Collection, String),
    ImportedCurl(ApiRequest),
}

pub fn show_import_modal(
    ctx: &Context,
    state: &mut ImportModalState,
    palette: Palette,
) -> ImportModalResult {
    if !state.open {
        return ImportModalResult::None;
    }

    let mut result = ImportModalResult::None;
    let mut is_open = state.open;

    egui::Window::new("Importar API ou Coleção")
        .open(&mut is_open)
        .default_size([640.0, 460.0])
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                if underline_tab(
                    ui,
                    state.mode == ImportMode::SpecOrCollection,
                    "OpenAPI (YAML/JSON) / Swagger / Postman / Smeagol",
                    None,
                    false,
                    palette,
                )
                .clicked()
                {
                    state.mode = ImportMode::SpecOrCollection;
                }
                if underline_tab(
                    ui,
                    state.mode == ImportMode::Curl,
                    "Comando cURL",
                    None,
                    false,
                    palette,
                )
                .clicked()
                {
                    state.mode = ImportMode::Curl;
                }
            });
            ui.separator();
            ui.add_space(6.0);

            match state.mode {
                ImportMode::SpecOrCollection => {
                    ui.label(
                        RichText::new(
                            "Selecione um arquivo OpenAPI 3.0/3.1 (.yaml, .yml, .json), Swagger 2.0, Postman Collection v2.1 ou Smeagol Nativo.",
                        )
                        .color(palette.text_secondary),
                    );
                    ui.add_space(8.0);

                    ui.horizontal(|ui| {
                        let pick_btn = egui::Button::new(
                            RichText::new("Escolher Arquivo (.yaml / .yml / .json)")
                                .color(Color32::WHITE)
                                .strong(),
                        )
                        .fill(ACCENT_ORANGE);
                        if ui.add(pick_btn).clicked() {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("OpenAPI / JSON / YAML", &["yaml", "yml", "json"])
                                .pick_file()
                            {
                                match import_collection_from_file(&path) {
                                    Ok((col, fmt)) => {
                                        let msg = format!(
                                            "Coleção '{}' importada com sucesso ({})!",
                                            col.name,
                                            fmt.label()
                                        );
                                        state.status_msg = Some((true, msg.clone()));
                                        result = ImportModalResult::ImportedCollection(col, msg);
                                    }
                                    Err(e) => {
                                        state.status_msg = Some((false, e));
                                    }
                                }
                            }
                        }
                    });

                    ui.add_space(10.0);
                    ui.label(
                        RichText::new("Ou cole o conteúdo YAML / JSON abaixo:")
                            .strong()
                            .color(palette.text_secondary),
                    );
                    ui.add_space(4.0);
                    code_frame(palette).show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("import_paste_scroll")
                            .max_height(220.0)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::TextEdit::multiline(&mut state.pasted_text)
                                        .hint_text("openapi: 3.0.3\ninfo:\n  title: Minha API\npaths: ...")
                                        .desired_width(f32::INFINITY)
                                        .desired_rows(11)
                                        .frame(egui::Frame::NONE)
                                        .code_editor(),
                                );
                            });
                    });

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Importar Texto Colado").clicked() {
                            match import_collection_from_str(&state.pasted_text) {
                                Ok((col, fmt)) => {
                                    let msg = format!(
                                        "Coleção '{}' importada com sucesso ({})!",
                                        col.name,
                                        fmt.label()
                                    );
                                    state.status_msg = Some((true, msg.clone()));
                                    state.pasted_text.clear();
                                    result = ImportModalResult::ImportedCollection(col, msg);
                                }
                                Err(e) => {
                                    state.status_msg = Some((false, e));
                                }
                            }
                        }
                        if ui.button("Limpar").clicked() {
                            state.pasted_text.clear();
                            state.status_msg = None;
                        }
                    });
                }
                ImportMode::Curl => {
                    ui.label(
                        RichText::new(
                            "Cole um comando cURL para criar uma nova aba de requisição pronta para executar:",
                        )
                        .color(palette.text_secondary),
                    );
                    ui.add_space(8.0);
                    code_frame(palette).show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut state.pasted_text)
                                .hint_text("curl -X POST 'https://api.exemplo.com/users' -H 'Content-Type: application/json' -d '{\"nome\":\"Ana\"}'")
                                .desired_width(f32::INFINITY)
                                .desired_rows(11)
                                .frame(egui::Frame::NONE)
                                .code_editor(),
                        );
                    });
                    ui.add_space(8.0);
                    let btn = egui::Button::new(
                        RichText::new("Importar cURL")
                            .color(Color32::WHITE)
                            .strong(),
                    )
                    .fill(ACCENT_ORANGE);
                    if ui.add(btn).clicked() {
                        match import_curl_command(&state.pasted_text) {
                            Ok(req) => {
                                state.status_msg =
                                    Some((true, "cURL importado com sucesso!".to_string()));
                                state.pasted_text.clear();
                                result = ImportModalResult::ImportedCurl(req);
                            }
                            Err(e) => {
                                state.status_msg = Some((false, e));
                            }
                        }
                    }
                }
            }

            if let Some((ok, msg)) = &state.status_msg {
                ui.add_space(8.0);
                let col = if *ok { SUCCESS_GREEN } else { DANGER_RED };
                ui.colored_label(col, msg);
            }
        });

    state.open = is_open && matches!(result, ImportModalResult::None);
    result
}

pub fn show_export_modal(
    ctx: &Context,
    state: &mut ExportModalState,
    collections: &[Collection],
    palette: Palette,
) -> Option<String> {
    if !state.open {
        return None;
    }

    let mut toast = None;
    let mut is_open = state.open;

    if state.collection_id.is_none()
        || !collections.iter().any(|c| Some(c.id) == state.collection_id)
    {
        state.collection_id = collections.first().map(|c| c.id);
    }

    egui::Window::new("Exportar Coleção")
        .open(&mut is_open)
        .default_size([480.0, 210.0])
        .resizable(false)
        .collapsible(false)
        .show(ctx, |ui| {
            if collections.is_empty() {
                ui.label(
                    RichText::new("Nenhuma coleção disponível para exportar.")
                        .color(palette.text_muted),
                );
                return;
            }

            surface_card(palette).show(ui, |ui| {
                egui::Grid::new("export_form_grid")
                    .num_columns(2)
                    .spacing([12.0, 10.0])
                    .show(ui, |ui| {
                        ui.label(RichText::new("Coleção:").color(palette.text_secondary));
                        let current_name = collections
                            .iter()
                            .find(|c| Some(c.id) == state.collection_id)
                            .map(|c| c.name.as_str())
                            .unwrap_or("-");
                        egui::ComboBox::from_id_salt("export_col_select")
                            .width(300.0)
                            .selected_text(current_name)
                            .show_ui(ui, |ui| {
                                for col in collections {
                                    if ui
                                        .selectable_value(
                                            &mut state.collection_id,
                                            Some(col.id),
                                            &col.name,
                                        )
                                        .changed()
                                    {
                                        state.status_msg = None;
                                    }
                                }
                            });
                        ui.end_row();

                        ui.label(RichText::new("Formato:").color(palette.text_secondary));
                        egui::ComboBox::from_id_salt("export_fmt_select")
                            .width(300.0)
                            .selected_text(state.format.label())
                            .show_ui(ui, |ui| {
                                for fmt in ExportFormat::all() {
                                    if ui
                                        .selectable_value(&mut state.format, fmt, fmt.label())
                                        .changed()
                                    {
                                        state.status_msg = None;
                                    }
                                }
                            });
                        ui.end_row();
                    });

                if let Some(col) = collections
                    .iter()
                    .find(|c| Some(c.id) == state.collection_id)
                {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!(
                            "{} endpoints · {} pastas · Valores Correntes locais não são exportados",
                            col.all_requests().len(),
                            col.folders.len()
                        ))
                        .size(11.5)
                        .color(palette.text_muted),
                    );
                }
            });

            let selected_col = collections
                .iter()
                .find(|c| Some(c.id) == state.collection_id);

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let save_btn = egui::Button::new(
                    RichText::new("Salvar Arquivo...")
                        .color(Color32::WHITE)
                        .strong(),
                )
                .fill(ACCENT_ORANGE);
                if ui.add(save_btn).clicked() {
                    if let Some(col) = selected_col {
                        let safe_name: String = col
                            .name
                            .chars()
                            .map(|c| {
                                if c.is_alphanumeric() || c == '-' || c == '_' {
                                    c
                                } else {
                                    '_'
                                }
                            })
                            .collect();
                        let default_filename =
                            format!("{}.{}", safe_name.to_lowercase(), state.format.extension());
                        if let Some(path) = rfd::FileDialog::new()
                            .set_file_name(&default_filename)
                            .add_filter(state.format.label(), &[state.format.extension()])
                            .save_file()
                        {
                            match export_collection_to_file(col, state.format, &path) {
                                Ok(_) => {
                                    let msg = format!("Exportado para {}", path.display());
                                    state.status_msg = Some((true, msg.clone()));
                                    toast = Some(msg);
                                }
                                Err(e) => {
                                    state.status_msg = Some((false, e));
                                }
                            }
                        }
                    }
                }
                if ui.button("Copiar Conteúdo").clicked() {
                    if let Some(col) = selected_col {
                        match export_collection_to_string(col, state.format) {
                            Ok(txt) => {
                                ui.ctx().copy_text(txt);
                                let msg =
                                    "Conteúdo exportado copiado para a área de transferência!"
                                        .to_string();
                                state.status_msg = Some((true, msg.clone()));
                                toast = Some(msg);
                            }
                            Err(e) => {
                                state.status_msg = Some((false, e));
                            }
                        }
                    }
                }
            });

            if let Some((ok, msg)) = &state.status_msg {
                ui.add_space(6.0);
                ui.colored_label(if *ok { SUCCESS_GREEN } else { DANGER_RED }, msg);
            }
        });

    state.open = is_open;
    toast
}

pub fn show_environments_modal(
    ctx: &Context,
    state: &mut EnvModalState,
    environments: &mut Vec<Environment>,
    active_env_id: &mut Option<Uuid>,
    globals: &mut Vec<EnvVariable>,
    palette: Palette,
) -> bool {
    if !state.open {
        return false;
    }

    let mut changed = false;
    let mut is_open = state.open;

    if !state.editing_globals
        && (state.selected_env_id.is_none()
            || !environments.iter().any(|e| Some(e.id) == state.selected_env_id))
    {
        state.selected_env_id = (*active_env_id).or_else(|| environments.first().map(|e| e.id));
    }

    egui::Window::new("Ambientes e Variáveis Globais")
        .open(&mut is_open)
        .default_size([840.0, 520.0])
        .min_size([660.0, 380.0])
        .resizable(true)
        .collapsible(false)
        .show(ctx, |ui| {
            let total_rect = ui.available_rect_before_wrap();
            let left_w = 240.0_f32.min(total_rect.width() * 0.34);
            let gap = 12.0;
            let left_rect = egui::Rect::from_min_size(
                total_rect.min,
                egui::vec2(left_w, total_rect.height()),
            );
            let right_rect = egui::Rect::from_min_max(
                egui::pos2(left_rect.right() + gap, total_rect.top()),
                total_rect.max,
            );
            ui.allocate_rect(total_rect, egui::Sense::hover());

            let mut delete_env_id: Option<Uuid> = None;
            let mut duplicate_env_id: Option<Uuid> = None;

            // ================================================================
            // Left Master Sidebar (Scopes & Environments list)
            // ================================================================
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(left_rect)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
                |ui| {
                    ui.set_clip_rect(left_rect);
                    egui::Frame::new()
                        .fill(palette.sidebar)
                        .stroke(egui::Stroke::new(1.0, palette.border))
                        .corner_radius(egui::CornerRadius::same(8))
                        .inner_margin(egui::Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_min_size(egui::vec2(
                                (left_rect.width() - 22.0).max(120.0),
                                (left_rect.height() - 22.0).max(200.0),
                            ));

                            // Global Scope section
                            ui.label(
                                RichText::new("ESCOPO GLOBAL")
                                    .size(10.0)
                                    .strong()
                                    .color(palette.text_muted),
                            );
                            ui.add_space(4.0);

                            let global_frame = egui::Frame::new()
                                .fill(if state.editing_globals {
                                    palette.row_selected_bg
                                } else {
                                    palette.surface
                                })
                                .stroke(egui::Stroke::new(
                                    1.0,
                                    if state.editing_globals {
                                        ACCENT_ORANGE
                                    } else {
                                        palette.border
                                    },
                                ))
                                .corner_radius(egui::CornerRadius::same(6))
                                .inner_margin(egui::Margin::symmetric(8, 6));

                            let g_resp = global_frame.show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Variáveis Globais")
                                            .strong()
                                            .size(12.5)
                                            .color(if state.editing_globals {
                                                palette.text_primary
                                            } else {
                                                palette.text_secondary
                                            }),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                RichText::new(globals.len().to_string())
                                                    .size(10.5)
                                                    .monospace()
                                                    .color(palette.text_muted),
                                            );
                                        },
                                    );
                                });
                            });
                            if g_resp.response.interact(egui::Sense::click()).clicked() {
                                state.editing_globals = true;
                            }

                            ui.add_space(12.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("AMBIENTES")
                                        .size(10.0)
                                        .strong()
                                        .color(palette.text_muted),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new(environments.len().to_string())
                                                .size(10.0)
                                                .monospace()
                                                .color(palette.text_muted),
                                        );
                                    },
                                );
                            });
                            ui.add_space(4.0);

                            // Create new environment bar
                            let create_w = ui.available_width();
                            ui.allocate_ui_with_layout(
                                egui::vec2(create_w, 28.0),
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let add_btn = egui::Button::new(
                                        RichText::new("+").color(Color32::WHITE).strong(),
                                    )
                                    .fill(ACCENT_ORANGE);
                                    let clicked = ui
                                        .add_sized([28.0, 26.0], add_btn)
                                        .on_hover_text("Criar ambiente")
                                        .clicked();

                                    let input_w = ui.available_width().max(60.0);
                                    let resp = ui.add_sized(
                                        [input_w, 26.0],
                                        egui::TextEdit::singleline(&mut state.new_env_name)
                                            .hint_text("Novo ambiente...")
                                            .clip_text(true),
                                    );
                                    let enter = resp.lost_focus()
                                        && ui.input(|i| i.key_pressed(egui::Key::Enter));

                                    if (clicked || enter)
                                        && !state.new_env_name.trim().is_empty()
                                    {
                                        let env = Environment::new(state.new_env_name.trim());
                                        let id = env.id;
                                        environments.push(env);
                                        state.selected_env_id = Some(id);
                                        state.editing_globals = false;
                                        state.new_env_name.clear();
                                        changed = true;
                                    }
                                },
                            );

                            ui.add_space(6.0);

                            // Environments list
                            let list_h = (ui.available_height()
                                - if active_env_id.is_some() { 34.0 } else { 4.0 })
                            .max(80.0);
                            egui::ScrollArea::vertical()
                                .id_salt("env_list_scroll")
                                .max_height(list_h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);

                                    if environments.is_empty() {
                                        ui.add_space(10.0);
                                        egui::Frame::new()
                                            .fill(palette.code_bg)
                                            .stroke(egui::Stroke::new(1.0, palette.border))
                                            .corner_radius(egui::CornerRadius::same(6))
                                            .inner_margin(egui::Margin::same(10))
                                            .show(ui, |ui| {
                                                ui.style_mut().wrap_mode =
                                                    Some(egui::TextWrapMode::Wrap);
                                                ui.label(
                                                    RichText::new("Sem ambientes cadastrados")
                                                        .strong()
                                                        .size(12.0)
                                                        .color(palette.text_secondary),
                                                );
                                                ui.add_space(4.0);
                                                ui.label(
                                                    RichText::new(
                                                        "Crie ambientes acima (ex: Local, HML, Produção) para alternar {{baseUrl}} e tokens com 1 clique.",
                                                    )
                                                    .size(11.0)
                                                    .color(palette.text_muted),
                                                );
                                            });
                                        return;
                                    }

                                    for env in environments.iter() {
                                        let is_selected = !state.editing_globals
                                            && state.selected_env_id == Some(env.id);
                                        let is_active = *active_env_id == Some(env.id);

                                        let row_frame = egui::Frame::new()
                                            .fill(if is_selected {
                                                palette.row_selected_bg
                                            } else {
                                                palette.surface
                                            })
                                            .stroke(egui::Stroke::new(
                                                1.0,
                                                if is_selected {
                                                    ACCENT_ORANGE
                                                } else if is_active {
                                                    Color32::from_rgba_unmultiplied(
                                                        73, 204, 144, 110,
                                                    )
                                                } else {
                                                    palette.border
                                                },
                                            ))
                                            .corner_radius(egui::CornerRadius::same(6))
                                            .inner_margin(egui::Margin::symmetric(8, 6));

                                        let row = row_frame.show(ui, |ui| {
                                            ui.set_min_width(ui.available_width());
                                            ui.horizontal(|ui| {
                                                if is_active {
                                                    ui.label(
                                                        RichText::new("●")
                                                            .color(SUCCESS_GREEN)
                                                            .size(11.0),
                                                    );
                                                }
                                                ui.label(
                                                    RichText::new(&env.name)
                                                        .size(12.5)
                                                        .strong()
                                                        .color(if is_selected || is_active {
                                                            palette.text_primary
                                                        } else {
                                                            palette.text_secondary
                                                        }),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        ui.label(
                                                            RichText::new(
                                                                env.variables.len().to_string(),
                                                            )
                                                            .size(10.5)
                                                            .monospace()
                                                            .color(palette.text_muted),
                                                        );
                                                    },
                                                );
                                            });
                                        });

                                        let click_resp = row
                                            .response
                                            .interact(egui::Sense::click())
                                            .on_hover_text(
                                                "Clique para editar · Botão direito para opções",
                                            );
                                        if click_resp.clicked() {
                                            state.editing_globals = false;
                                            state.selected_env_id = Some(env.id);
                                        }
                                        click_resp.context_menu(|ui| {
                                            if is_active {
                                                if ui.button("Desativar ambiente").clicked() {
                                                    *active_env_id = None;
                                                    changed = true;
                                                    ui.close();
                                                }
                                            } else if ui.button("Ativar ambiente").clicked() {
                                                *active_env_id = Some(env.id);
                                                changed = true;
                                                ui.close();
                                            }
                                            if ui.button("Duplicar ambiente").clicked() {
                                                duplicate_env_id = Some(env.id);
                                                ui.close();
                                            }
                                            ui.separator();
                                            if ui
                                                .button(
                                                    RichText::new("Excluir ambiente")
                                                        .color(DANGER_RED),
                                                )
                                                .clicked()
                                            {
                                                delete_env_id = Some(env.id);
                                                ui.close();
                                            }
                                        });

                                        ui.add_space(4.0);
                                    }
                                });

                            // Quick deactivate button at bottom if an environment is active
                            if active_env_id.is_some() {
                                ui.add_space(4.0);
                                if ui
                                    .add_sized(
                                        [ui.available_width(), 24.0],
                                        egui::Button::new(
                                            RichText::new("Voltar para Sem Ambiente")
                                                .size(11.5)
                                                .color(palette.text_secondary),
                                        ),
                                    )
                                    .clicked()
                                {
                                    *active_env_id = None;
                                    changed = true;
                                }
                            }
                        });
                },
            );

            // ================================================================
            // Right Detail Editor (Globals or Selected Environment)
            // ================================================================
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(right_rect)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
                |ui| {
                    ui.set_clip_rect(right_rect);

                    if state.editing_globals {
                        // Globals header
                        ui.horizontal(|ui| {
                            badge_pill(ui, "GLOBAL", COLLECTION_TEAL, palette.dark, 56.0);
                            ui.label(
                                RichText::new("Variáveis Globais")
                                    .strong()
                                    .size(15.0)
                                    .color(palette.text_primary),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let add_btn = egui::Button::new(
                                        RichText::new("+ Variável")
                                            .color(Color32::WHITE)
                                            .strong(),
                                    )
                                    .fill(ACCENT_ORANGE);
                                    if ui.add(add_btn).clicked() {
                                        globals.push(EnvVariable::new("", ""));
                                        changed = true;
                                    }
                                },
                            );
                        });
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "Disponíveis em todas as coleções via {{chave}}. Precedência: Globais < Coleção < Ambiente ativo. Dinâmicas: {{$uuid}}, {{$timestamp}}, {{$isoTimestamp}}, {{$randomInt}}.",
                            )
                            .size(11.5)
                            .color(palette.text_muted),
                        );
                        ui.add_space(8.0);

                        if !globals.is_empty() {
                            ui.add(
                                egui::TextEdit::singleline(&mut state.var_filter)
                                    .hint_text("Filtrar variáveis globais...")
                                    .desired_width(220.0)
                                    .clip_text(true),
                            );
                            ui.add_space(6.0);
                        }

                        if show_env_vars_table(
                            ui,
                            "globals_table",
                            globals,
                            &state.var_filter,
                            palette,
                        ) {
                            changed = true;
                        }
                    } else if let Some(env) = environments
                        .iter_mut()
                        .find(|e| Some(e.id) == state.selected_env_id)
                    {
                        let env_id = env.id;
                        let is_active = *active_env_id == Some(env_id);

                        // Environment Header Row
                        ui.horizontal(|ui| {
                            if is_active {
                                badge_pill(ui, "ATIVO", SUCCESS_GREEN, palette.dark, 52.0);
                            } else {
                                badge_pill(ui, "INATIVO", palette.text_muted, palette.dark, 56.0);
                            }

                            let name_w = (ui.available_width() - 310.0).clamp(110.0, 220.0);
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut env.name)
                                        .desired_width(name_w)
                                        .clip_text(true),
                                )
                                .changed()
                            {
                                changed = true;
                            }

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let add_btn = egui::Button::new(
                                        RichText::new("+ Variável")
                                            .color(Color32::WHITE)
                                            .strong(),
                                    )
                                    .fill(ACCENT_ORANGE);
                                    if ui.add(add_btn).clicked() {
                                        env.variables.push(EnvVariable::new("", ""));
                                        changed = true;
                                    }

                                    if ui
                                        .button(RichText::new("Excluir").color(DANGER_RED))
                                        .clicked()
                                    {
                                        delete_env_id = Some(env_id);
                                    }

                                    if ui
                                        .button("Duplicar")
                                        .on_hover_text("Criar cópia deste ambiente")
                                        .clicked()
                                    {
                                        duplicate_env_id = Some(env_id);
                                    }

                                    if is_active {
                                        if ui.button("Desativar").clicked() {
                                            *active_env_id = None;
                                            changed = true;
                                        }
                                    } else {
                                        let act_btn = egui::Button::new(
                                            RichText::new("Ativar")
                                                .color(Color32::WHITE)
                                                .strong(),
                                        )
                                        .fill(SUCCESS_GREEN);
                                        if ui.add(act_btn).clicked() {
                                            *active_env_id = Some(env_id);
                                            changed = true;
                                        }
                                    }
                                },
                            );
                        });

                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "Quando este ambiente estiver ativo, suas variáveis sobrescrevem as variáveis da Coleção e Globais automaticamente (100% local).",
                            )
                            .size(11.5)
                            .color(palette.text_muted),
                        );
                        ui.add_space(8.0);

                        if !env.variables.is_empty() {
                            ui.add(
                                egui::TextEdit::singleline(&mut state.var_filter)
                                    .hint_text("Filtrar variáveis...")
                                    .desired_width(220.0)
                                    .clip_text(true),
                            );
                            ui.add_space(6.0);
                        }

                        if show_env_vars_table(
                            ui,
                            "env_vars_table",
                            &mut env.variables,
                            &state.var_filter,
                            palette,
                        ) {
                            changed = true;
                        }
                    } else {
                        // Clean Empty State when no environments exist yet
                        surface_card(palette).show(ui, |ui| {
                            let inner_size = egui::vec2(
                                (right_rect.width() - 26.0).max(200.0),
                                (right_rect.height() - 26.0).max(200.0),
                            );
                            let content_h = 104.0;
                            ui.allocate_ui_with_layout(
                                inner_size,
                                egui::Layout::top_down(egui::Align::Center),
                                |ui| {
                                    ui.add_space(((inner_size.y - content_h) * 0.5).max(12.0));
                                    ui.label(
                                        RichText::new("Nenhum ambiente selecionado")
                                            .size(15.0)
                                            .strong()
                                            .color(palette.text_primary),
                                    );
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new(
                                            "Crie seu primeiro ambiente na barra à esquerda (ex: Local, Homologação, Produção)\nou selecione Variáveis Globais para definir valores compartilhados.",
                                        )
                                        .size(12.0)
                                        .color(palette.text_muted),
                                    );
                                    ui.add_space(12.0);
                                    ui.horizontal(|ui| {
                                        let quick_presets = ["Local", "Homologação", "Produção"];
                                        for preset in quick_presets {
                                            if ui.button(format!("+ Criar '{preset}'")).clicked() {
                                                let mut env = Environment::new(preset);
                                                env.variables.push(EnvVariable::new(
                                                    "baseUrl",
                                                    if preset == "Local" {
                                                        "http://localhost:8080"
                                                    } else {
                                                        ""
                                                    },
                                                ));
                                                let id = env.id;
                                                environments.push(env);
                                                state.selected_env_id = Some(id);
                                                state.editing_globals = false;
                                                changed = true;
                                            }
                                        }
                                    });
                                },
                            );
                        });
                    }
                },
            );

            // Process deferred duplicate / delete actions cleanly
            if let Some(dup_id) = duplicate_env_id {
                if let Some(orig) = environments.iter().find(|e| e.id == dup_id).cloned() {
                    let mut copy = orig;
                    copy.id = Uuid::new_v4();
                    copy.name = format!("{} (Cópia)", copy.name);
                    let new_id = copy.id;
                    environments.push(copy);
                    state.selected_env_id = Some(new_id);
                    state.editing_globals = false;
                    changed = true;
                }
            }

            if let Some(del_id) = delete_env_id {
                environments.retain(|e| e.id != del_id);
                if *active_env_id == Some(del_id) {
                    *active_env_id = None;
                }
                if state.selected_env_id == Some(del_id) {
                    state.selected_env_id = environments.first().map(|e| e.id);
                }
                changed = true;
            }
        });

    state.open = is_open;
    changed
}

fn show_env_vars_table(
    ui: &mut egui::Ui,
    id: &str,
    vars: &mut Vec<EnvVariable>,
    filter: &str,
    palette: Palette,
) -> bool {
    let mut changed = false;
    let mut remove_idx = None;
    let q = filter.trim().to_lowercase();

    let outer_w = ui.available_width().max(320.0);
    let inner_w = (outer_w - 18.0).max(300.0);
    let spacing_x = 6.0;
    let check_w = 22.0;
    let secret_w = 54.0;
    let del_w = 24.0;
    // Columns: [check] [key] [val] [secret] [del] -> 4 gaps
    let flex = (inner_w - check_w - secret_w - del_w - spacing_x * 4.0).max(160.0);
    let key_w = (flex * 0.36).floor().max(80.0);
    let val_w = (flex - key_w).floor().max(80.0);

    egui::Frame::new()
        .fill(palette.code_bg)
        .stroke(egui::Stroke::new(1.0, palette.border))
        .corner_radius(egui::CornerRadius::same(6))
        .inner_margin(egui::Margin::ZERO)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;

            // Header strip (100% flush with body)
            egui::Frame::new()
                .fill(palette.surface)
                .corner_radius(egui::CornerRadius {
                    nw: 6,
                    ne: 6,
                    sw: 0,
                    se: 0,
                })
                .inner_margin(egui::Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_width(inner_w);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = spacing_x;
                        ui.add_space(check_w);
                        ui.add_sized(
                            [key_w, 16.0],
                            egui::Label::new(
                                RichText::new("CHAVE")
                                    .size(10.5)
                                    .strong()
                                    .color(palette.text_muted),
                            ),
                        );
                        ui.add_sized(
                            [val_w, 16.0],
                            egui::Label::new(
                                RichText::new("VALOR")
                                    .size(10.5)
                                    .strong()
                                    .color(palette.text_muted),
                            ),
                        );
                        ui.add_sized(
                            [secret_w, 16.0],
                            egui::Label::new(
                                RichText::new("OCULTA")
                                    .size(10.5)
                                    .strong()
                                    .color(palette.text_muted),
                            ),
                        );
                        ui.add_space(del_w);
                    });
                });

            let (div_rect, _) =
                ui.allocate_exact_size(egui::vec2(inner_w + 16.0, 1.0), egui::Sense::hover());
            ui.painter()
                .rect_filled(div_rect, egui::CornerRadius::ZERO, palette.border);

            // Scrollable body
            let body_max_h = (ui.available_height() - 14.0).max(120.0);
            egui::Frame::new()
                .fill(palette.code_bg)
                .corner_radius(egui::CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: 6,
                    se: 6,
                })
                .inner_margin(egui::Margin::symmetric(8, 7))
                .show(ui, |ui| {
                    ui.set_width(inner_w);

                    if vars.is_empty() {
                        ui.vertical_centered(|ui| {
                            ui.add_space(14.0);
                            ui.label(
                                RichText::new("Nenhuma variável neste escopo.")
                                    .size(12.0)
                                    .color(palette.text_muted),
                            );
                            ui.add_space(6.0);
                            if ui.small_button("+ Adicionar primeira variável").clicked() {
                                vars.push(EnvVariable::new("", ""));
                                changed = true;
                            }
                            ui.add_space(10.0);
                        });
                        return;
                    }

                    egui::ScrollArea::vertical()
                        .id_salt(id)
                        .max_height(body_max_h)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 5.0;
                            ui.push_id(id, |ui| {
                                for (idx, v) in vars.iter_mut().enumerate() {
                                    if !q.is_empty()
                                        && !v.key.to_lowercase().contains(&q)
                                        && !v.value.to_lowercase().contains(&q)
                                    {
                                        continue;
                                    }
                                    ui.push_id(idx, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = spacing_x;
                                            if ui
                                                .add_sized(
                                                    [check_w, 24.0],
                                                    egui::Checkbox::without_text(&mut v.enabled),
                                                )
                                                .changed()
                                            {
                                                changed = true;
                                            }
                                            if ui
                                                .add_sized(
                                                    [key_w, 24.0],
                                                    egui::TextEdit::singleline(&mut v.key)
                                                        .hint_text("ex: baseUrl")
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
                                                    egui::TextEdit::singleline(&mut v.value)
                                                        .password(v.is_secret)
                                                        .hint_text("valor")
                                                        .clip_text(true)
                                                        .font(egui::TextStyle::Monospace),
                                                )
                                                .changed()
                                            {
                                                changed = true;
                                            }
                                            ui.allocate_ui_with_layout(
                                                egui::vec2(secret_w, 24.0),
                                                egui::Layout::centered_and_justified(
                                                    egui::Direction::LeftToRight,
                                                ),
                                                |ui| {
                                                    if ui
                                                        .checkbox(&mut v.is_secret, "")
                                                        .on_hover_text(
                                                            "Mascarar valor como senha/segredo",
                                                        )
                                                        .changed()
                                                    {
                                                        changed = true;
                                                    }
                                                },
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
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
                                                        .on_hover_text("Remover variável")
                                                        .clicked()
                                                    {
                                                        remove_idx = Some(idx);
                                                    }
                                                },
                                            );
                                        });
                                    });
                                }
                            });
                        });
                });
        });

    if let Some(i) = remove_idx {
        vars.remove(i);
        changed = true;
    }
    changed
}

pub fn show_curl_modal(
    ctx: &Context,
    state: &mut CurlModalState,
    palette: Palette,
) -> Option<String> {
    if !state.open {
        return None;
    }
    let mut toast = None;
    let mut is_open = state.open;

    egui::Window::new("Comando cURL Gerado")
        .open(&mut is_open)
        .default_size([580.0, 270.0])
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let copy_btn = egui::Button::new(
                    RichText::new("Copiar cURL")
                        .color(Color32::WHITE)
                        .strong(),
                )
                .fill(ACCENT_ORANGE);
                if ui.add(copy_btn).clicked() {
                    ui.ctx().copy_text(state.command.clone());
                    toast = Some("Comando cURL copiado!".to_string());
                }
            });
            ui.add_space(6.0);
            code_frame(palette).show(ui, |ui| {
                egui::ScrollArea::both().show(ui, |ui| {
                    let mut view = state.command.as_str();
                    ui.add(
                        egui::TextEdit::multiline(&mut view)
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY)
                            .desired_rows(9)
                            .frame(egui::Frame::NONE),
                    );
                });
            });
        });

    state.open = is_open;
    toast
}

pub enum SaveTargetAction {
    None,
    SaveToExisting(Uuid),
    CreateAndSave(String),
}

pub fn show_save_to_collection_modal(
    ctx: &Context,
    state: &mut SaveToCollectionModalState,
    collections: &[Collection],
    palette: Palette,
) -> SaveTargetAction {
    if !state.open {
        return SaveTargetAction::None;
    }
    let mut action = SaveTargetAction::None;
    let mut is_open = state.open;

    if state.target_collection_id.is_none() {
        state.target_collection_id = collections.first().map(|c| c.id);
    }

    egui::Window::new("Salvar Requisição em Coleção")
        .open(&mut is_open)
        .default_size([420.0, 220.0])
        .show(ctx, |ui| {
            if !collections.is_empty() {
                ui.label(
                    RichText::new("Escolha uma coleção existente:")
                        .strong()
                        .color(palette.text_secondary),
                );
                ui.add_space(4.0);
                let sel_name = collections
                    .iter()
                    .find(|c| Some(c.id) == state.target_collection_id)
                    .map(|c| c.name.as_str())
                    .unwrap_or("-");
                egui::ComboBox::from_id_salt("save_target_col")
                    .width(260.0)
                    .selected_text(sel_name)
                    .show_ui(ui, |ui| {
                        for col in collections {
                            ui.selectable_value(
                                &mut state.target_collection_id,
                                Some(col.id),
                                &col.name,
                            );
                        }
                    });
                ui.add_space(6.0);
                let save_btn = egui::Button::new(
                    RichText::new("Salvar na Coleção Selecionada")
                        .color(Color32::WHITE)
                        .strong(),
                )
                .fill(ACCENT_ORANGE);
                if ui.add(save_btn).clicked() {
                    if let Some(id) = state.target_collection_id {
                        action = SaveTargetAction::SaveToExisting(id);
                    }
                }
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);
            }

            ui.label(
                RichText::new("Ou criar uma nova coleção:")
                    .strong()
                    .color(palette.text_secondary),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut state.new_collection_name)
                        .hint_text("Nome da nova coleção")
                        .desired_width(220.0),
                );
                if ui.button("Criar e Salvar").clicked()
                    && !state.new_collection_name.trim().is_empty()
                {
                    action = SaveTargetAction::CreateAndSave(
                        state.new_collection_name.trim().to_string(),
                    );
                    state.new_collection_name.clear();
                }
            });
        });

    state.open = is_open && matches!(action, SaveTargetAction::None);
    action
}

pub fn show_about_modal(ctx: &Context, open: &mut bool, palette: Palette) {
    if !*open {
        return;
    }

    let mut is_open = *open;
    egui::Window::new("Sobre o Smeagol")
        .open(&mut is_open)
        .default_size([500.0, 410.0])
        .resizable(false)
        .collapsible(false)
        .show(ctx, |ui| {
            // Header brand banner
            ui.horizontal(|ui| {
                paint_brand_mark(ui, 42.0);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("SMEAGOL")
                                .size(20.0)
                                .strong()
                                .color(palette.text_primary),
                        );
                        badge_pill(
                            ui,
                            concat!("v", env!("CARGO_PKG_VERSION")),
                            COLLECTION_TEAL,
                            palette.dark,
                            48.0,
                        );
                        badge_pill(ui, "100% LOCAL", SUCCESS_GREEN, palette.dark, 78.0);
                    });
                    ui.label(
                        RichText::new("Cliente de APIs offline em Rust + egui (sem conta e sem nuvem)")
                            .size(12.0)
                            .color(palette.text_secondary),
                    );
                });
            });

            ui.add_space(10.0);

            surface_card(palette).show(ui, |ui| {
                ui.label(
                    RichText::new("RECURSOS PRINCIPAIS")
                        .size(10.5)
                        .strong()
                        .color(palette.text_muted),
                );
                ui.add_space(4.0);
                for item in [
                    "• HTTP (GET, POST, PUT, PATCH, DELETE, HEAD, OPTIONS, TRACE e métodos customizados)",
                    "• GraphQL (Query + Variáveis JSON) e WebSocket (ws:// / wss://) em tempo real",
                    "• Importação e Exportação: OpenAPI 3.0/3.1 (YAML/JSON), Swagger 2.0, Postman v2.1 e cURL",
                    "• Coleções com Auth, Headers herdados e Variáveis com Valor Inicial + Valor Corrente",
                    "• Visualizador JSON dobrável com numeração de linhas, asserções offline e Cookie Jar",
                    "• Teste de Carga / Performance integrado (req/s, p50/p95/p99 e histograma de latência)",
                ] {
                    ui.label(RichText::new(item).size(12.0).color(palette.text_secondary));
                }
            });

            ui.add_space(8.0);

            surface_card(palette).show(ui, |ui| {
                ui.label(
                    RichText::new("ATALHOS DE TECLADO")
                        .size(10.5)
                        .strong()
                        .color(palette.text_muted),
                );
                ui.add_space(4.0);
                egui::Grid::new("about_shortcuts_grid")
                    .num_columns(2)
                    .spacing([18.0, 4.0])
                    .show(ui, |ui| {
                        for (keys, desc) in [
                            ("Ctrl + Enter", "Enviar requisição / conectar WebSocket"),
                            ("Ctrl + S", "Salvar requisição ou coleção"),
                            ("Ctrl + T", "Abrir nova aba"),
                            ("Ctrl + W", "Fechar aba ativa"),
                            ("Ctrl + Shift + T", "Reabrir última aba fechada"),
                        ] {
                            ui.label(
                                RichText::new(keys)
                                    .monospace()
                                    .strong()
                                    .size(11.5)
                                    .color(ACCENT_ORANGE),
                            );
                            ui.label(RichText::new(desc).size(12.0).color(palette.text_secondary));
                            ui.end_row();
                        }
                    });
            });

            ui.add_space(8.0);
            ui.label(
                RichText::new(format!(
                    "Armazenamento local: {}",
                    workspace_file_path().display()
                ))
                .size(11.0)
                .monospace()
                .color(palette.text_muted),
            );
            ui.label(
                RichText::new("Construído em Rust com egui/eframe, reqwest, tokio e tokio-tungstenite.")
                    .size(11.0)
                    .color(palette.text_muted),
            );
        });

    *open = is_open;
}
