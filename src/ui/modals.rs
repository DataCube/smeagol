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
    pub preview: String,
    pub status_msg: Option<(bool, String)>,
}

impl Default for ExportModalState {
    fn default() -> Self {
        Self {
            open: false,
            collection_id: None,
            format: ExportFormat::OpenApiYaml,
            preview: String::new(),
            status_msg: None,
        }
    }
}

pub struct EnvModalState {
    pub open: bool,
    pub selected_env_id: Option<Uuid>,
    pub editing_globals: bool,
    pub new_env_name: String,
}

impl Default for EnvModalState {
    fn default() -> Self {
        Self {
            open: false,
            selected_env_id: None,
            editing_globals: false,
            new_env_name: String::new(),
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

    egui::Window::new("Exportar Coleção (OpenAPI YAML / JSON / Postman)")
        .open(&mut is_open)
        .default_size([700.0, 520.0])
        .resizable(true)
        .show(ctx, |ui| {
            if collections.is_empty() {
                ui.label(
                    RichText::new("Nenhuma coleção disponível para exportar.")
                        .color(palette.text_muted),
                );
                return;
            }

            let mut need_refresh = state.preview.is_empty();

            surface_card(palette).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Coleção:").color(palette.text_secondary));
                    let current_name = collections
                        .iter()
                        .find(|c| Some(c.id) == state.collection_id)
                        .map(|c| c.name.as_str())
                        .unwrap_or("-");
                    egui::ComboBox::from_id_salt("export_col_select")
                        .width(200.0)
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
                                    need_refresh = true;
                                }
                            }
                        });

                    ui.separator();
                    ui.label(RichText::new("Formato:").color(palette.text_secondary));
                    egui::ComboBox::from_id_salt("export_fmt_select")
                        .width(210.0)
                        .selected_text(state.format.label())
                        .show_ui(ui, |ui| {
                            for fmt in ExportFormat::all() {
                                if ui
                                    .selectable_value(&mut state.format, fmt, fmt.label())
                                    .changed()
                                {
                                    need_refresh = true;
                                }
                            }
                        });
                });
            });

            let selected_col = collections
                .iter()
                .find(|c| Some(c.id) == state.collection_id);

            if need_refresh {
                if let Some(col) = selected_col {
                    match export_collection_to_string(col, state.format) {
                        Ok(txt) => {
                            state.preview = txt;
                            state.status_msg = None;
                        }
                        Err(e) => {
                            state.preview.clear();
                            state.status_msg = Some((false, e));
                        }
                    }
                }
            }

            ui.add_space(8.0);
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
                    ui.ctx().copy_text(state.preview.clone());
                    toast = Some(
                        "Conteúdo exportado copiado para a área de transferência!".to_string(),
                    );
                }
                if ui.button("Atualizar Prévia").clicked() {
                    if let Some(col) = selected_col {
                        if let Ok(txt) = export_collection_to_string(col, state.format) {
                            state.preview = txt;
                        }
                    }
                }
            });

            if let Some((ok, msg)) = &state.status_msg {
                ui.add_space(4.0);
                ui.colored_label(if *ok { SUCCESS_GREEN } else { DANGER_RED }, msg);
            }

            ui.add_space(6.0);
            ui.label(
                RichText::new("PRÉ-VISUALIZAÇÃO")
                    .size(10.5)
                    .strong()
                    .color(palette.text_muted),
            );
            ui.add_space(2.0);
            code_frame(palette).show(ui, |ui| {
                egui::ScrollArea::both()
                    .id_salt("export_preview_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let mut view = state.preview.as_str();
                        ui.add(
                            egui::TextEdit::multiline(&mut view)
                                .font(egui::TextStyle::Monospace)
                                .desired_width(f32::INFINITY)
                                .desired_rows(19)
                                .frame(egui::Frame::NONE),
                        );
                    });
            });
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

    egui::Window::new("Ambientes e Variáveis Globais (100% Local)")
        .open(&mut is_open)
        .default_size([760.0, 460.0])
        .resizable(true)
        .show(ctx, |ui| {
            ui.columns(2, |cols| {
                cols[0].label(
                    RichText::new("ESCOPOS")
                        .size(10.5)
                        .strong()
                        .color(palette.text_muted),
                );
                cols[0].add_space(4.0);

                if cols[0]
                    .selectable_label(
                        state.editing_globals,
                        RichText::new("Variáveis Globais").strong(),
                    )
                    .clicked()
                {
                    state.editing_globals = true;
                }
                cols[0].separator();

                let mut delete_env_id: Option<Uuid> = None;
                for env in environments.iter() {
                    let is_selected =
                        !state.editing_globals && state.selected_env_id == Some(env.id);
                    let is_active = *active_env_id == Some(env.id);
                    cols[0].horizontal(|ui| {
                        let label = if is_active {
                            RichText::new(format!("● {} (Ativo)", env.name))
                                .color(SUCCESS_GREEN)
                                .strong()
                        } else {
                            RichText::new(&env.name)
                        };
                        if ui.selectable_label(is_selected, label).clicked() {
                            state.editing_globals = false;
                            state.selected_env_id = Some(env.id);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("×").color(palette.text_muted))
                                        .frame(false),
                                )
                                .clicked()
                            {
                                delete_env_id = Some(env.id);
                            }
                            if !is_active && ui.small_button("Ativar").clicked() {
                                *active_env_id = Some(env.id);
                                changed = true;
                            }
                        });
                    });
                }

                if let Some(del_id) = delete_env_id {
                    environments.retain(|e| e.id != del_id);
                    if *active_env_id == Some(del_id) {
                        *active_env_id = environments.first().map(|e| e.id);
                    }
                    if state.selected_env_id == Some(del_id) {
                        state.selected_env_id = environments.first().map(|e| e.id);
                    }
                    changed = true;
                }

                cols[0].add_space(10.0);
                cols[0].horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut state.new_env_name)
                            .hint_text("Novo ambiente...")
                            .desired_width(160.0),
                    );
                    if ui.button("+ Criar").clicked() && !state.new_env_name.trim().is_empty() {
                        let env = Environment::new(state.new_env_name.trim());
                        let id = env.id;
                        environments.push(env);
                        state.selected_env_id = Some(id);
                        state.editing_globals = false;
                        state.new_env_name.clear();
                        changed = true;
                    }
                });

                // Right column: variables editor
                if state.editing_globals {
                    cols[1].horizontal(|ui| {
                        ui.strong("Variáveis Globais");
                        if ui.small_button("+ Variável").clicked() {
                            globals.push(EnvVariable::new("", ""));
                            changed = true;
                        }
                    });
                    cols[1].label(
                        RichText::new(
                            "Use {{chave}} em URLs, headers, auth ou body. Dinâmicas: {{$uuid}}, {{$timestamp}}, {{$isoTimestamp}}, {{$randomInt}}.",
                        )
                        .size(11.5)
                        .color(palette.text_muted),
                    );
                    cols[1].add_space(6.0);
                    if show_env_vars_table(&mut cols[1], "globals_table", globals, palette) {
                        changed = true;
                    }
                } else if let Some(env) = environments
                    .iter_mut()
                    .find(|e| Some(e.id) == state.selected_env_id)
                {
                    cols[1].horizontal(|ui| {
                        ui.label("Nome:");
                        if ui
                            .add(egui::TextEdit::singleline(&mut env.name).desired_width(170.0))
                            .changed()
                        {
                            changed = true;
                        }
                        if ui.small_button("+ Variável").clicked() {
                            env.variables.push(EnvVariable::new("", ""));
                            changed = true;
                        }
                    });
                    cols[1].add_space(6.0);
                    if show_env_vars_table(
                        &mut cols[1],
                        "env_vars_table",
                        &mut env.variables,
                        palette,
                    ) {
                        changed = true;
                    }
                } else {
                    cols[1].label(
                        RichText::new("Selecione ou crie um ambiente.")
                            .color(palette.text_muted),
                    );
                }
            });
        });

    state.open = is_open;
    changed
}

fn show_env_vars_table(
    ui: &mut egui::Ui,
    id: &str,
    vars: &mut Vec<EnvVariable>,
    palette: Palette,
) -> bool {
    let mut changed = false;
    let mut remove_idx = None;

    code_frame(palette).show(ui, |ui| {
        egui::ScrollArea::vertical()
            .id_salt(id)
            .max_height(310.0)
            .show(ui, |ui| {
                egui::Grid::new(format!("{id}_grid"))
                    .num_columns(5)
                    .spacing([6.0, 5.0])
                    .show(ui, |ui| {
                        ui.label("");
                        ui.label(
                            RichText::new("CHAVE")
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
                        ui.label(
                            RichText::new("OCULTA")
                                .size(10.5)
                                .strong()
                                .color(palette.text_muted),
                        );
                        ui.label("");
                        ui.end_row();

                        for (idx, v) in vars.iter_mut().enumerate() {
                            if ui.checkbox(&mut v.enabled, "").changed() {
                                changed = true;
                            }
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut v.key)
                                        .hint_text("baseUrl")
                                        .desired_width(110.0)
                                        .font(egui::TextStyle::Monospace),
                                )
                                .changed()
                            {
                                changed = true;
                            }
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut v.value)
                                        .password(v.is_secret)
                                        .hint_text("valor")
                                        .desired_width(145.0)
                                        .font(egui::TextStyle::Monospace),
                                )
                                .changed()
                            {
                                changed = true;
                            }
                            if ui.checkbox(&mut v.is_secret, "").changed() {
                                changed = true;
                            }
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("×").color(palette.text_muted))
                                        .frame(false),
                                )
                                .clicked()
                            {
                                remove_idx = Some(idx);
                            }
                            ui.end_row();
                        }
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
