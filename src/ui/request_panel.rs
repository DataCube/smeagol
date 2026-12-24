use crate::i18n::{is_pt, tr};
use crate::models::{
    ApiKeyLocation, ApiRequest, Assertion, AssertionKind, AuthConfig, BodyMode, FormDataField,
    FormFieldKind, HttpMethod, KeyValue, RawContentType,
};
use crate::syntax::{highlight_json, try_pretty_json};
use crate::ui::theme::{ACCENT_ORANGE, DANGER_RED, Palette, method_color};
use crate::ui::widgets::{
    code_frame, icon_code_button, icon_docs_button, icon_load_test_button,
    icon_save_request_button, show_responsive_kv_table, surface_card, underline_tab,
};
use crate::variables::{
    apply_path_params, interpolate, parse_query_params_from_url, rebuild_url_with_query_params,
    sync_path_params_from_url,
};
use egui::{Color32, CornerRadius, Frame, Margin, RichText, Stroke, Ui};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct BreadcrumbSegment {
    pub id: Uuid,
    pub name: String,
    pub is_collection: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestSubTab {
    Params,
    Auth,
    Headers,
    Body,
    Tests,
    Settings,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RequestBarAction {
    None,
    Send,
    Cancel,
    Save,
    ShowCode,
    ShowDocs,
    OpenLoadTest,
    WsConnect,
    WsDisconnect,
    ClickCollection(Uuid),
    ClickFolder {
        collection_id: Uuid,
        folder_chain: Vec<Uuid>,
    },
}

#[allow(clippy::too_many_arguments)]
pub fn show_request_panel(
    ui: &mut Ui,
    req: &mut ApiRequest,
    breadcrumb: &[BreadcrumbSegment],
    custom_method_input: &mut String,
    sub_tab: &mut RequestSubTab,
    dirty: &mut bool,
    is_loading: bool,
    ws_connected: bool,
    palette: Palette,
    vars: &HashMap<String, String>,
) -> RequestBarAction {
    let mut action = RequestBarAction::None;

    // Top metadata row: clickable breadcrumb (Collection > Folder 1 > Folder 2 > [Editable Request Name]) + crisp icon buttons
    let req_panel_w = ui.available_width();
    let icons_count = if req.method.is_websocket() { 3.0 } else { 4.0 };
    let icons_w = icons_count * 26.0 + (icons_count - 1.0) * 5.0 + 12.0;
    let breadcrumb_w = (req_panel_w - icons_w).max(120.0);

    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(breadcrumb_w, 26.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                egui::ScrollArea::horizontal()
                    .id_salt(("req_breadcrumb_scroll", req.id))
                    .auto_shrink([false, true])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            if breadcrumb.is_empty() {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(tr("No collection", "Sem coleção"))
                                                .size(11.5)
                                                .color(palette.text_muted),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_text(tr(
                                        "Click to save this request to a collection",
                                        "Clique para salvar esta requisição em uma coleção",
                                    ))
                                    .clicked()
                                {
                                    action = RequestBarAction::Save;
                                }
                                ui.label(RichText::new(">").size(11.0).color(palette.text_muted));
                            } else {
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
                                            action = RequestBarAction::ClickCollection(col_id);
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
                                            action = RequestBarAction::ClickFolder {
                                                collection_id: col_id,
                                                folder_chain: chain_snapshot,
                                            };
                                        }
                                    }
                                    ui.label(
                                        RichText::new(">").size(11.0).color(palette.text_muted),
                                    );
                                }
                            }

                            let name_w = ui.available_width().clamp(120.0, 260.0);
                            let name_resp = ui.add(
                                egui::TextEdit::singleline(&mut req.name)
                                    .hint_text(tr("Request name", "Nome da requisição"))
                                    .desired_width(name_w)
                                    .clip_text(true),
                            );
                            if name_resp.changed() {
                                *dirty = true;
                            }
                        });
                    });
            },
        );

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            if !req.method.is_websocket()
                && icon_load_test_button(ui, palette)
                    .on_hover_text(tr(
                        "Load — run performance test on this request",
                        "Carga — executar teste de performance nesta requisição",
                    ))
                    .clicked()
            {
                action = RequestBarAction::OpenLoadTest;
            }
            if icon_code_button(ui, palette)
                .on_hover_text(tr(
                    "Code — generate/copy snippet (cURL, Python, Bash, Go, PHP and more)",
                    "Código — gerar/copiar snippet (cURL, Python, Bash, Go, PHP e outros)",
                ))
                .clicked()
            {
                action = RequestBarAction::ShowCode;
            }
            let has_docs_or_examples =
                !req.examples.is_empty() || !req.description.trim().is_empty();
            let docs_tip = if req.examples.is_empty() {
                tr(
                    "Docs — view or edit description and saved examples",
                    "Docs — ver ou editar descrição e exemplos salvos",
                )
                .to_string()
            } else if is_pt() {
                format!(
                    "Docs — descrição e {} exemplo(s) salvo(s) desta requisição",
                    req.examples.len()
                )
            } else {
                format!(
                    "Docs — description and {} saved example(s) for this request",
                    req.examples.len()
                )
            };
            if icon_docs_button(ui, has_docs_or_examples, palette)
                .on_hover_text(docs_tip)
                .clicked()
            {
                action = RequestBarAction::ShowDocs;
            }
            let save_tip = if *dirty {
                tr(
                    "Save * — unsaved changes (Ctrl+S)",
                    "Salvar * — há alterações não salvas (Ctrl+S)",
                )
            } else {
                tr("Save to collection (Ctrl+S)", "Salvar na coleção (Ctrl+S)")
            };
            if icon_save_request_button(ui, *dirty, palette)
                .on_hover_text(save_tip)
                .clicked()
            {
                action = RequestBarAction::Save;
            }
        });
    });

    ui.add_space(6.0);

    // Unified Request Composer Bar
    Frame::new()
        .fill(palette.surface)
        .stroke(Stroke::new(1.0, palette.border_strong))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(6, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let m_color = method_color(&req.method);
                let is_custom = matches!(req.method, HttpMethod::Custom(_));

                egui::ComboBox::from_id_salt(("method_combo", req.id))
                    .width(96.0)
                    .selected_text(
                        RichText::new(if is_custom {
                            "CUSTOM"
                        } else {
                            req.method.as_str()
                        })
                        .color(m_color)
                        .strong()
                        .monospace(),
                    )
                    .show_ui(ui, |ui| {
                        for m in HttpMethod::standard_http_methods() {
                            let col = method_color(&m);
                            if ui
                                .selectable_value(
                                    &mut req.method,
                                    m.clone(),
                                    RichText::new(m.as_str()).color(col).strong().monospace(),
                                )
                                .changed()
                            {
                                *dirty = true;
                            }
                        }
                        ui.separator();
                        let custom_selected = matches!(req.method, HttpMethod::Custom(_));
                        if ui
                            .selectable_label(
                                custom_selected,
                                RichText::new("CUSTOM...")
                                    .color(Color32::from_rgb(236, 196, 86))
                                    .strong()
                                    .monospace(),
                            )
                            .clicked()
                        {
                            if custom_method_input.trim().is_empty() {
                                *custom_method_input = "PROPFIND".to_string();
                            }
                            req.method = HttpMethod::Custom(custom_method_input.to_uppercase());
                            *dirty = true;
                        }
                    });

                if matches!(req.method, HttpMethod::Custom(_)) {
                    let resp = ui.add(
                        egui::TextEdit::singleline(custom_method_input)
                            .hint_text(tr("METHOD", "MÉTODO"))
                            .desired_width(88.0)
                            .font(egui::TextStyle::Monospace),
                    );
                    if resp.changed() {
                        *custom_method_input = custom_method_input.to_uppercase();
                        req.method = HttpMethod::Custom(custom_method_input.clone());
                        *dirty = true;
                    }
                }

                let button_width = 104.0;
                let url_width = (ui.available_width() - button_width - 10.0).max(120.0);

                let preview_url =
                    apply_path_params(&interpolate(req.url.trim(), vars), &req.path_params, vars);
                let url_resp = ui
                    .add_sized(
                        [url_width, 28.0],
                        egui::TextEdit::singleline(&mut req.url)
                            .hint_text(if req.method.is_websocket() {
                                tr(
                                    "wss://echo.websocket.events or ws://localhost:8080/ws",
                                    "wss://echo.websocket.events ou ws://localhost:8080/ws",
                                )
                            } else {
                                tr(
                                    "https://api.example.com/v1/resource or {{baseUrl}}/posts",
                                    "https://api.exemplo.com/v1/recurso ou {{baseUrl}}/posts",
                                )
                            })
                            .font(egui::TextStyle::Monospace),
                    )
                    .on_hover_text(if preview_url.is_empty() {
                        tr(
                            "Enter URL (supports {{variables}} and :params)",
                            "Digite a URL (suporta {{variaveis}} e :parametros)",
                        )
                        .to_string()
                    } else {
                        format!("{}:\n{preview_url}", tr("Resolved URL", "URL resolvida"))
                    });

                if url_resp.changed() {
                    *dirty = true;
                    req.query_params = parse_query_params_from_url(&req.url, &req.query_params);
                    sync_path_params_from_url(&req.url, &mut req.path_params);
                }

                let enter_pressed =
                    url_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

                if req.method.is_websocket() {
                    if ws_connected {
                        let btn = egui::Button::new(
                            RichText::new(tr("Disconnect", "Desconectar"))
                                .color(Color32::WHITE)
                                .strong(),
                        )
                        .fill(DANGER_RED);
                        if ui.add_sized([button_width, 28.0], btn).clicked() {
                            action = RequestBarAction::WsDisconnect;
                        }
                    } else {
                        let btn = egui::Button::new(
                            RichText::new(tr("Connect", "Conectar"))
                                .color(Color32::WHITE)
                                .strong(),
                        )
                        .fill(Color32::from_rgb(30, 150, 180));
                        if ui.add_sized([button_width, 28.0], btn).clicked() || enter_pressed {
                            action = RequestBarAction::WsConnect;
                        }
                    }
                } else if is_loading {
                    let btn = egui::Button::new(
                        RichText::new(tr("Cancel", "Cancelar"))
                            .color(Color32::WHITE)
                            .strong(),
                    )
                    .fill(DANGER_RED);
                    if ui.add_sized([button_width, 28.0], btn).clicked() {
                        action = RequestBarAction::Cancel;
                    }
                } else {
                    let btn = egui::Button::new(
                        RichText::new(tr("Send", "Enviar"))
                            .color(Color32::WHITE)
                            .strong(),
                    )
                    .fill(ACCENT_ORANGE);
                    if ui.add_sized([button_width, 28.0], btn).clicked() || enter_pressed {
                        action = RequestBarAction::Send;
                    }
                }
            });
        });

    ui.add_space(6.0);

    // Underline sub-tabs
    let active_params = req
        .query_params
        .iter()
        .filter(|q| q.enabled && !q.key.is_empty())
        .count()
        + req.path_params.len();
    let active_headers = req
        .headers
        .iter()
        .filter(|h| h.enabled && !h.key.is_empty())
        .count();
    let active_tests = req.assertions.iter().filter(|a| a.enabled).count();
    let has_auth = !matches!(req.auth, AuthConfig::None);
    let has_body = !matches!(req.body.mode, BodyMode::None);

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if underline_tab(
            ui,
            *sub_tab == RequestSubTab::Params,
            "Params",
            Some(active_params),
            false,
            palette,
        )
        .clicked()
        {
            *sub_tab = RequestSubTab::Params;
        }
        if underline_tab(
            ui,
            *sub_tab == RequestSubTab::Auth,
            "Auth",
            None,
            has_auth,
            palette,
        )
        .clicked()
        {
            *sub_tab = RequestSubTab::Auth;
        }
        if underline_tab(
            ui,
            *sub_tab == RequestSubTab::Headers,
            "Headers",
            Some(active_headers),
            false,
            palette,
        )
        .clicked()
        {
            *sub_tab = RequestSubTab::Headers;
        }
        if underline_tab(
            ui,
            *sub_tab == RequestSubTab::Body,
            "Body",
            None,
            has_body,
            palette,
        )
        .clicked()
        {
            *sub_tab = RequestSubTab::Body;
        }
        if underline_tab(
            ui,
            *sub_tab == RequestSubTab::Tests,
            tr("Tests", "Testes"),
            Some(active_tests),
            false,
            palette,
        )
        .clicked()
        {
            *sub_tab = RequestSubTab::Tests;
        }
        if underline_tab(
            ui,
            *sub_tab == RequestSubTab::Settings,
            tr("Settings", "Config"),
            None,
            false,
            palette,
        )
        .clicked()
        {
            *sub_tab = RequestSubTab::Settings;
        }
    });

    ui.separator();
    ui.add_space(4.0);

    // Sub-tab body
    egui::ScrollArea::vertical()
        .id_salt(("req_sub_scroll", req.id, *sub_tab as u8))
        .auto_shrink([false, false])
        .show(ui, |ui| match sub_tab {
            RequestSubTab::Params => show_params_tab(ui, req, dirty, palette),
            RequestSubTab::Auth => show_auth_tab(ui, req, dirty, palette),
            RequestSubTab::Headers => show_headers_tab(ui, req, dirty, palette),
            RequestSubTab::Body => show_body_tab(ui, req, dirty, palette),
            RequestSubTab::Tests => show_tests_tab(ui, req, dirty, palette),
            RequestSubTab::Settings => show_settings_tab(ui, req, dirty, palette),
        });

    action
}

fn show_params_tab(ui: &mut Ui, req: &mut ApiRequest, dirty: &mut bool, palette: Palette) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(tr("Query Parameters", "Parâmetros de Query"))
                .strong()
                .color(palette.text_secondary),
        );
        if ui.small_button(tr("+ Add", "+ Adicionar")).clicked() {
            req.query_params.push(KeyValue::empty());
            *dirty = true;
        }
    });
    ui.add_space(4.0);

    if show_responsive_kv_table(ui, "query_params", &mut req.query_params, true, palette) {
        *dirty = true;
        req.url = rebuild_url_with_query_params(&req.url, &req.query_params);
    }

    if !req.path_params.is_empty() {
        ui.add_space(12.0);
        ui.label(
            RichText::new(tr(
                "Path Variables (:param or {param})",
                "Variáveis de Path (:param ou {param})",
            ))
            .strong()
            .color(palette.text_secondary),
        );
        ui.add_space(4.0);
        if show_responsive_kv_table(ui, "path_params", &mut req.path_params, false, palette) {
            *dirty = true;
        }
    }
}

fn show_headers_tab(ui: &mut Ui, req: &mut ApiRequest, dirty: &mut bool, palette: Palette) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(tr("HTTP Headers", "Headers HTTP"))
                .strong()
                .color(palette.text_secondary),
        );
        if ui.small_button(tr("+ Add", "+ Adicionar")).clicked() {
            req.headers.push(KeyValue::empty());
            *dirty = true;
        }
        ui.menu_button("Presets", |ui| {
            let presets = [
                ("Content-Type", "application/json"),
                ("Accept", "application/json"),
                ("Cache-Control", "no-cache"),
                ("Accept-Language", tr("en-US,en;q=0.9", "pt-BR,pt;q=0.9")),
                ("X-Requested-With", "XMLHttpRequest"),
            ];
            for (k, v) in presets {
                if ui.button(format!("{k}: {v}")).clicked() {
                    req.headers.push(KeyValue::new(k, v));
                    *dirty = true;
                    ui.close();
                }
            }
        });
    });
    ui.add_space(4.0);

    if show_responsive_kv_table(ui, "headers_editor", &mut req.headers, true, palette) {
        *dirty = true;
    }
}

fn show_auth_tab(ui: &mut Ui, req: &mut ApiRequest, dirty: &mut bool, palette: Palette) {
    surface_card(palette).show(ui, |ui| {
        let mut kind_idx = match &req.auth {
            AuthConfig::None => 0,
            AuthConfig::Inherit => 1,
            AuthConfig::Bearer { .. } => 2,
            AuthConfig::Basic { .. } => 3,
            AuthConfig::ApiKey { .. } => 4,
            AuthConfig::OAuth2 { .. } => 5,
        };

        let labels = [
            tr("No Auth", "Sem Autenticação"),
            tr("Inherit from Collection", "Herdar da Coleção"),
            "Bearer Token",
            "Basic Auth",
            "API Key",
            "OAuth 2.0",
        ];

        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr("Auth Type:", "Tipo de Autenticação:"))
                    .color(palette.text_secondary),
            );
            let prev = kind_idx;
            egui::ComboBox::from_id_salt(("auth_type", req.id))
                .width(190.0)
                .selected_text(labels[kind_idx])
                .show_ui(ui, |ui| {
                    for (i, label) in labels.iter().enumerate() {
                        ui.selectable_value(&mut kind_idx, i, *label);
                    }
                });
            if kind_idx != prev {
                req.auth = match kind_idx {
                    0 => AuthConfig::None,
                    1 => AuthConfig::Inherit,
                    2 => AuthConfig::Bearer {
                        token: String::new(),
                    },
                    3 => AuthConfig::Basic {
                        username: String::new(),
                        password: String::new(),
                    },
                    4 => AuthConfig::ApiKey {
                        key: "X-API-Key".to_string(),
                        value: String::new(),
                        location: ApiKeyLocation::Header,
                    },
                    5 => AuthConfig::OAuth2 {
                        token: String::new(),
                        header_prefix: "Bearer".to_string(),
                    },
                    _ => AuthConfig::None,
                };
                *dirty = true;
            }
        });

        ui.add_space(10.0);
        show_auth_fields(ui, &mut req.auth, dirty, palette);
    });
}

pub fn show_auth_fields(ui: &mut Ui, auth: &mut AuthConfig, dirty: &mut bool, palette: Palette) {
    match auth {
        AuthConfig::None => {
            ui.label(
                RichText::new(tr(
                    "This request does not send automatic authentication credentials.",
                    "Esta requisição não envia credenciais de autenticação automáticas.",
                ))
                .color(palette.text_muted),
            );
        }
        AuthConfig::Inherit => {
            ui.label(
                RichText::new(tr(
                    "Automatically uses the authentication configured on the parent Collection.",
                    "Usa automaticamente a autenticação configurada na Coleção pai.",
                ))
                .color(palette.text_muted),
            );
        }
        AuthConfig::Bearer { token } => {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Token:").color(palette.text_secondary));
                if ui
                    .add(
                        egui::TextEdit::singleline(token)
                            .hint_text(tr(
                                "Paste Bearer token or {{token}}",
                                "Cole o Bearer token ou {{token}}",
                            ))
                            .desired_width(380.0)
                            .font(egui::TextStyle::Monospace),
                    )
                    .changed()
                {
                    *dirty = true;
                }
            });
        }
        AuthConfig::Basic { username, password } => {
            egui::Grid::new("basic_auth_grid")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(tr("Username:", "Usuário:")).color(palette.text_secondary),
                    );
                    if ui
                        .add(
                            egui::TextEdit::singleline(username)
                                .desired_width(280.0)
                                .hint_text(tr("username or {{user}}", "usuário ou {{user}}")),
                        )
                        .changed()
                    {
                        *dirty = true;
                    }
                    ui.end_row();

                    ui.label(
                        RichText::new(tr("Password:", "Senha:")).color(palette.text_secondary),
                    );
                    if ui
                        .add(
                            egui::TextEdit::singleline(password)
                                .password(true)
                                .desired_width(280.0)
                                .hint_text(tr("password or {{pass}}", "senha ou {{pass}}")),
                        )
                        .changed()
                    {
                        *dirty = true;
                    }
                    ui.end_row();
                });
        }
        AuthConfig::ApiKey {
            key,
            value,
            location,
        } => {
            egui::Grid::new("apikey_auth_grid")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    ui.label(RichText::new(tr("Key:", "Chave:")).color(palette.text_secondary));
                    if ui
                        .add(
                            egui::TextEdit::singleline(key)
                                .desired_width(260.0)
                                .font(egui::TextStyle::Monospace),
                        )
                        .changed()
                    {
                        *dirty = true;
                    }
                    ui.end_row();

                    ui.label(RichText::new(tr("Value:", "Valor:")).color(palette.text_secondary));
                    if ui
                        .add(
                            egui::TextEdit::singleline(value)
                                .desired_width(320.0)
                                .hint_text(tr("value or {{apiKey}}", "valor ou {{apiKey}}"))
                                .font(egui::TextStyle::Monospace),
                        )
                        .changed()
                    {
                        *dirty = true;
                    }
                    ui.end_row();

                    ui.label(
                        RichText::new(tr("Add to:", "Enviar em:")).color(palette.text_secondary),
                    );
                    ui.horizontal(|ui| {
                        if ui
                            .radio_value(location, ApiKeyLocation::Header, "Header")
                            .changed()
                        {
                            *dirty = true;
                        }
                        if ui
                            .radio_value(location, ApiKeyLocation::Query, "Query Param")
                            .changed()
                        {
                            *dirty = true;
                        }
                    });
                    ui.end_row();
                });
        }
        AuthConfig::OAuth2 {
            token,
            header_prefix,
        } => {
            egui::Grid::new("oauth2_grid")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(tr("Header Prefix:", "Prefixo do Header:"))
                            .color(palette.text_secondary),
                    );
                    if ui
                        .add(
                            egui::TextEdit::singleline(header_prefix)
                                .desired_width(140.0)
                                .hint_text("Bearer")
                                .font(egui::TextStyle::Monospace),
                        )
                        .changed()
                    {
                        *dirty = true;
                    }
                    ui.end_row();

                    ui.label(RichText::new("Access Token:").color(palette.text_secondary));
                    if ui
                        .add(
                            egui::TextEdit::singleline(token)
                                .desired_width(360.0)
                                .hint_text("{{oauthToken}}")
                                .font(egui::TextStyle::Monospace),
                        )
                        .changed()
                    {
                        *dirty = true;
                    }
                    ui.end_row();
                });
        }
    }
}

fn show_body_tab(ui: &mut Ui, req: &mut ApiRequest, dirty: &mut bool, palette: Palette) {
    ui.horizontal_wrapped(|ui| {
        for mode in BodyMode::all() {
            if ui
                .radio_value(&mut req.body.mode, mode.clone(), mode.label())
                .changed()
            {
                *dirty = true;
            }
        }

        if req.body.mode == BodyMode::Raw {
            ui.separator();
            egui::ComboBox::from_id_salt(("raw_type", req.id))
                .width(105.0)
                .selected_text(req.body.raw_type.label())
                .show_ui(ui, |ui| {
                    for rt in RawContentType::all() {
                        if ui
                            .selectable_value(&mut req.body.raw_type, rt, rt.label())
                            .changed()
                        {
                            *dirty = true;
                        }
                    }
                });

            if req.body.raw_type == RawContentType::Json
                && ui
                    .small_button(tr("Format JSON", "Formatar JSON"))
                    .clicked()
            {
                if let Some(pretty) = try_pretty_json(&req.body.raw_content) {
                    req.body.raw_content = pretty;
                    *dirty = true;
                }
            }
        } else if req.body.mode == BodyMode::UrlEncoded {
            ui.separator();
            if ui
                .small_button(tr("+ Add Field", "+ Adicionar Campo"))
                .clicked()
            {
                req.body.url_encoded.push(KeyValue::empty());
                *dirty = true;
            }
        } else if req.body.mode == BodyMode::Multipart {
            ui.separator();
            if ui
                .small_button(tr("+ Text Field", "+ Campo Texto"))
                .clicked()
            {
                req.body.multipart.push(FormDataField::text("", ""));
                *dirty = true;
            }
            if ui
                .small_button(tr("+ File Field", "+ Campo Arquivo"))
                .clicked()
            {
                req.body.multipart.push(FormDataField::file("", ""));
                *dirty = true;
            }
        }
    });

    ui.add_space(6.0);

    match req.body.mode {
        BodyMode::None => {
            surface_card(palette).show(ui, |ui| {
                ui.label(
                    RichText::new(tr(
                        "This request does not have a body.",
                        "Esta requisição não possui corpo (body).",
                    ))
                    .color(palette.text_muted),
                );
            });
        }
        BodyMode::Raw => {
            let is_json = req.body.raw_type == RawContentType::Json;
            let dark_mode = palette.dark;
            let mut layouter = move |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap_width: f32| {
                let mut job = if is_json {
                    cached_highlight_json(ui.ctx(), buf.as_str(), dark_mode)
                } else {
                    egui::text::LayoutJob::simple(
                        buf.as_str().to_string(),
                        egui::FontId::monospace(12.5),
                        ui.visuals().text_color(),
                        wrap_width,
                    )
                };
                job.wrap.max_width = wrap_width;
                ui.fonts_mut(|f| f.layout_job(job))
            };

            code_frame(palette).show(ui, |ui| {
                let resp = ui.add(
                    egui::TextEdit::multiline(&mut req.body.raw_content)
                        .desired_width(f32::INFINITY)
                        .desired_rows(10)
                        .frame(egui::Frame::NONE)
                        .code_editor()
                        .layouter(&mut layouter),
                );
                if resp.changed() {
                    *dirty = true;
                }
            });
        }
        BodyMode::UrlEncoded => {
            if show_responsive_kv_table(
                ui,
                "urlencoded_editor",
                &mut req.body.url_encoded,
                true,
                palette,
            ) {
                *dirty = true;
            }
        }
        BodyMode::Multipart => {
            let mut remove_idx = None;
            code_frame(palette).show(ui, |ui| {
                if req.body.multipart.is_empty() {
                    ui.label(
                        RichText::new(tr(
                            "No form-data fields added.",
                            "Nenhum campo form-data adicionado.",
                        ))
                        .color(palette.text_muted),
                    );
                    return;
                }
                egui::Grid::new("multipart_editor")
                    .num_columns(5)
                    .spacing([8.0, 5.0])
                    .show(ui, |ui| {
                        ui.label("");
                        ui.label(
                            RichText::new(tr("KEY", "CHAVE"))
                                .size(10.5)
                                .strong()
                                .color(palette.text_muted),
                        );
                        ui.label(
                            RichText::new(tr("TYPE", "TIPO"))
                                .size(10.5)
                                .strong()
                                .color(palette.text_muted),
                        );
                        ui.label(
                            RichText::new(tr("VALUE / FILE", "VALOR / ARQUIVO"))
                                .size(10.5)
                                .strong()
                                .color(palette.text_muted),
                        );
                        ui.label("");
                        ui.end_row();

                        for (idx, field) in req.body.multipart.iter_mut().enumerate() {
                            if ui.checkbox(&mut field.enabled, "").changed() {
                                *dirty = true;
                            }
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut field.key)
                                        .hint_text(tr("field", "campo"))
                                        .desired_width(140.0)
                                        .font(egui::TextStyle::Monospace),
                                )
                                .changed()
                            {
                                *dirty = true;
                            }
                            egui::ComboBox::from_id_salt(("mp_kind", idx))
                                .width(84.0)
                                .selected_text(match field.kind {
                                    FormFieldKind::Text => tr("Text", "Texto"),
                                    FormFieldKind::File => tr("File", "Arquivo"),
                                })
                                .show_ui(ui, |ui| {
                                    if ui
                                        .selectable_value(
                                            &mut field.kind,
                                            FormFieldKind::Text,
                                            tr("Text", "Texto"),
                                        )
                                        .changed()
                                    {
                                        *dirty = true;
                                    }
                                    if ui
                                        .selectable_value(
                                            &mut field.kind,
                                            FormFieldKind::File,
                                            tr("File", "Arquivo"),
                                        )
                                        .changed()
                                    {
                                        *dirty = true;
                                    }
                                });

                            ui.horizontal(|ui| {
                                if ui
                                    .add(
                                        egui::TextEdit::singleline(&mut field.value)
                                            .hint_text(match field.kind {
                                                FormFieldKind::Text => tr("value", "valor"),
                                                FormFieldKind::File => {
                                                    tr("file path...", "caminho do arquivo...")
                                                }
                                            })
                                            .desired_width(240.0)
                                            .font(egui::TextStyle::Monospace),
                                    )
                                    .changed()
                                {
                                    *dirty = true;
                                }
                                if field.kind == FormFieldKind::File
                                    && ui.small_button(tr("Choose...", "Escolher...")).clicked()
                                {
                                    if let Some(path) = rfd::FileDialog::new().pick_file() {
                                        field.value = path.display().to_string();
                                        *dirty = true;
                                    }
                                }
                            });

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
            if let Some(i) = remove_idx {
                req.body.multipart.remove(i);
                *dirty = true;
            }
        }
        BodyMode::Binary => {
            surface_card(palette).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tr("File:", "Arquivo:")).color(palette.text_secondary));
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut req.body.binary_path)
                                .hint_text(tr(
                                    "Select a binary file to upload...",
                                    "Selecione um arquivo binário para envio...",
                                ))
                                .desired_width(340.0)
                                .font(egui::TextStyle::Monospace),
                        )
                        .changed()
                    {
                        *dirty = true;
                    }
                    if ui
                        .button(tr("Select File...", "Selecionar Arquivo..."))
                        .clicked()
                    {
                        if let Some(path) = rfd::FileDialog::new().pick_file() {
                            req.body.binary_path = path.display().to_string();
                            *dirty = true;
                        }
                    }
                });
            });
        }
        BodyMode::GraphQl => {
            ui.columns(2, |cols| {
                cols[0].label(
                    RichText::new(tr("GRAPHQL QUERY", "QUERY GRAPHQL"))
                        .size(10.5)
                        .strong()
                        .color(palette.text_muted),
                );
                cols[0].add_space(3.0);
                code_frame(palette).show(&mut cols[0], |ui| {
                    if ui
                        .add(
                            egui::TextEdit::multiline(&mut req.body.graphql_query)
                                .hint_text("query {\n  users {\n    id\n    name\n  }\n}")
                                .desired_width(f32::INFINITY)
                                .desired_rows(9)
                                .frame(egui::Frame::NONE)
                                .code_editor(),
                        )
                        .changed()
                    {
                        *dirty = true;
                    }
                });

                cols[1].horizontal(|ui| {
                    ui.label(
                        RichText::new(tr("GRAPHQL VARIABLES (JSON)", "VARIÁVEIS GRAPHQL (JSON)"))
                            .size(10.5)
                            .strong()
                            .color(palette.text_muted),
                    );
                    if ui.small_button(tr("Format", "Formatar")).clicked() {
                        if let Some(pretty) = try_pretty_json(&req.body.graphql_variables) {
                            req.body.graphql_variables = pretty;
                            *dirty = true;
                        }
                    }
                });
                cols[1].add_space(3.0);
                code_frame(palette).show(&mut cols[1], |ui| {
                    if ui
                        .add(
                            egui::TextEdit::multiline(&mut req.body.graphql_variables)
                                .hint_text("{\n  \"id\": 1\n}")
                                .desired_width(f32::INFINITY)
                                .desired_rows(9)
                                .frame(egui::Frame::NONE)
                                .code_editor(),
                        )
                        .changed()
                    {
                        *dirty = true;
                    }
                });
            });
        }
    }
}

fn show_tests_tab(ui: &mut Ui, req: &mut ApiRequest, dirty: &mut bool, palette: Palette) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(tr(
                "Automatic Assertions (Offline Tests)",
                "Asserções Automáticas (Testes Offline)",
            ))
            .strong()
            .color(palette.text_secondary),
        );
        if ui
            .small_button(tr("+ New Assertion", "+ Nova Asserção"))
            .clicked()
        {
            req.assertions.push(Assertion::status_200());
            *dirty = true;
        }
    });
    ui.label(
        RichText::new(tr(
            "Automatically validated when receiving a response. For JSON path use e.g. 'data.user.id' or 'items.0.name'.",
            "Validadas automaticamente ao receber a resposta. Para JSON path use ex: 'data.user.id' ou 'items.0.name'.",
        ))
        .size(11.5)
        .color(palette.text_muted),
    );
    ui.add_space(6.0);

    let mut remove_idx = None;
    code_frame(palette).show(ui, |ui| {
        if req.assertions.is_empty() {
            ui.label(
                RichText::new(tr("No assertions defined.", "Nenhuma asserção cadastrada."))
                    .color(palette.text_muted),
            );
            return;
        }
        egui::Grid::new("assertions_grid")
            .num_columns(5)
            .spacing([8.0, 5.0])
            .show(ui, |ui| {
                ui.label("");
                ui.label(
                    RichText::new(tr("RULE", "REGRA"))
                        .size(10.5)
                        .strong()
                        .color(palette.text_muted),
                );
                ui.label(
                    RichText::new(tr(
                        "TARGET (HEADER / JSON PATH)",
                        "ALVO (HEADER / JSON PATH)",
                    ))
                    .size(10.5)
                    .strong()
                    .color(palette.text_muted),
                );
                ui.label(
                    RichText::new(tr("EXPECTED VALUE", "VALOR ESPERADO"))
                        .size(10.5)
                        .strong()
                        .color(palette.text_muted),
                );
                ui.label("");
                ui.end_row();

                for (idx, a) in req.assertions.iter_mut().enumerate() {
                    if ui.checkbox(&mut a.enabled, "").changed() {
                        *dirty = true;
                    }
                    egui::ComboBox::from_id_salt(("assert_kind", idx))
                        .width(145.0)
                        .selected_text(a.kind.label())
                        .show_ui(ui, |ui| {
                            for k in AssertionKind::all() {
                                if ui.selectable_value(&mut a.kind, k, k.label()).changed() {
                                    *dirty = true;
                                }
                            }
                        });

                    let needs_target = matches!(
                        a.kind,
                        AssertionKind::HeaderExists
                            | AssertionKind::HeaderEquals
                            | AssertionKind::JsonPathExists
                            | AssertionKind::JsonPathEquals
                    );
                    let needs_expected = !matches!(
                        a.kind,
                        AssertionKind::StatusIn2xx
                            | AssertionKind::HeaderExists
                            | AssertionKind::JsonPathExists
                    );

                    if ui
                        .add_enabled(
                            needs_target,
                            egui::TextEdit::singleline(&mut a.target)
                                .hint_text(if needs_target {
                                    tr(
                                        "e.g. content-type or data.id",
                                        "ex: content-type ou data.id",
                                    )
                                } else {
                                    "-"
                                })
                                .desired_width(180.0)
                                .font(egui::TextStyle::Monospace),
                        )
                        .changed()
                    {
                        *dirty = true;
                    }
                    if ui
                        .add_enabled(
                            needs_expected,
                            egui::TextEdit::singleline(&mut a.expected)
                                .hint_text(if needs_expected {
                                    tr("expected", "esperado")
                                } else {
                                    "-"
                                })
                                .desired_width(150.0)
                                .font(egui::TextStyle::Monospace),
                        )
                        .changed()
                    {
                        *dirty = true;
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

    if let Some(i) = remove_idx {
        req.assertions.remove(i);
        *dirty = true;
    }
}

fn show_settings_tab(ui: &mut Ui, req: &mut ApiRequest, dirty: &mut bool, palette: Palette) {
    surface_card(palette).show(ui, |ui| {
        egui::Grid::new("req_settings_grid")
            .num_columns(2)
            .spacing([16.0, 10.0])
            .show(ui, |ui| {
                ui.label(
                    RichText::new(tr("Timeout (seconds):", "Timeout (segundos):"))
                        .color(palette.text_secondary),
                );
                if ui
                    .add(egui::DragValue::new(&mut req.settings.timeout_secs).range(1..=600))
                    .changed()
                {
                    *dirty = true;
                }
                ui.end_row();

                ui.label(
                    RichText::new(tr(
                        "Follow redirects (3xx):",
                        "Seguir redirecionamentos (3xx):",
                    ))
                    .color(palette.text_secondary),
                );
                ui.horizontal(|ui| {
                    if ui
                        .checkbox(&mut req.settings.follow_redirects, tr("Enabled", "Ativo"))
                        .changed()
                    {
                        *dirty = true;
                    }
                    if req.settings.follow_redirects {
                        ui.label(RichText::new(tr("Max:", "Máx:")).color(palette.text_muted));
                        if ui
                            .add(
                                egui::DragValue::new(&mut req.settings.max_redirects).range(1..=50),
                            )
                            .changed()
                        {
                            *dirty = true;
                        }
                    }
                });
                ui.end_row();

                ui.label(
                    RichText::new(tr(
                        "Verify SSL/TLS certificate:",
                        "Verificar certificado SSL/TLS:",
                    ))
                    .color(palette.text_secondary),
                );
                if ui
                    .checkbox(
                        &mut req.settings.verify_ssl,
                        tr(
                            "Uncheck for local servers with self-signed certificates",
                            "Desmarque para servidores locais com certificado autoassinado",
                        ),
                    )
                    .changed()
                {
                    *dirty = true;
                }
                ui.end_row();

                ui.label(
                    RichText::new(tr(
                        "Send cookies from Cookie Jar:",
                        "Enviar cookies do Cookie Jar:",
                    ))
                    .color(palette.text_secondary),
                );
                if ui
                    .checkbox(&mut req.settings.send_cookies, tr("Enabled", "Ativo"))
                    .changed()
                {
                    *dirty = true;
                }
                ui.end_row();

                ui.label(
                    RichText::new(tr(
                        "HTTP/HTTPS/SOCKS Proxy (optional):",
                        "Proxy HTTP/HTTPS/SOCKS (opcional):",
                    ))
                    .color(palette.text_secondary),
                );
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut req.settings.proxy_url)
                            .hint_text(tr(
                                "e.g. http://127.0.0.1:8888",
                                "ex: http://127.0.0.1:8888",
                            ))
                            .desired_width(300.0)
                            .font(egui::TextStyle::Monospace),
                    )
                    .changed()
                {
                    *dirty = true;
                }
                ui.end_row();
            });
    });
}

/// JSON highlighting memoized per frame: the body editor re-runs its layouter on every repaint
/// (each keystroke anywhere in the window), so large bodies are only re-tokenized when they change.
fn cached_highlight_json(
    ctx: &egui::Context,
    text: &str,
    dark_mode: bool,
) -> egui::text::LayoutJob {
    #[derive(Default)]
    struct Highlighter;
    impl egui::cache::ComputerMut<(&str, bool), egui::text::LayoutJob> for Highlighter {
        fn compute(&mut self, (text, dark): (&str, bool)) -> egui::text::LayoutJob {
            highlight_json(text, dark, 12.5)
        }
    }
    type Cache = egui::cache::FrameCache<egui::text::LayoutJob, Highlighter>;
    ctx.memory_mut(|m| m.caches.cache::<Cache>().get((text, dark_mode)).clone())
}
