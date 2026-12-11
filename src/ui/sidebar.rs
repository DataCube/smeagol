use crate::i18n::tr;
use crate::models::{ApiRequest, Collection, CookieEntry, Folder, HistoryEntry, SavedExample};
use crate::ui::theme::{DANGER_RED, INFO_BLUE, Palette, status_color};
use crate::ui::widgets::{badge_pill, method_pill, segmented_button, surface_card};
use egui::{Color32, Context, CornerRadius, Frame, Id, Margin, RichText, Stroke, Ui};
use uuid::Uuid;

pub fn collection_tree_id(id: Uuid) -> Id {
    Id::unique(("smeagol_col_tree", id))
}

pub fn folder_tree_id(id: Uuid) -> Id {
    Id::unique(("smeagol_folder_tree", id))
}

pub fn request_tree_id(id: Uuid) -> Id {
    Id::unique(("smeagol_req_tree", id))
}

/// Expands a collection and the specified chain of nested folders in egui's persisted collapsing state.
pub fn expand_collection_path(ctx: &Context, collection_id: Uuid, folder_ids: &[Uuid]) {
    let mut col_state = egui::collapsing_header::CollapsingState::load_with_default_open(
        ctx,
        collection_tree_id(collection_id),
        false,
    );
    col_state.set_open(true);
    col_state.store(ctx);

    for &fid in folder_ids {
        let mut st = egui::collapsing_header::CollapsingState::load_with_default_open(
            ctx,
            folder_tree_id(fid),
            false,
        );
        st.set_open(true);
        st.store(ctx);
    }
}

/// Expands a specific request node in the sidebar tree so its saved examples (`e.g.`) are visible.
pub fn expand_request_tree(ctx: &Context, request_id: Uuid) {
    let mut st = egui::collapsing_header::CollapsingState::load_with_default_open(
        ctx,
        request_tree_id(request_id),
        false,
    );
    st.set_open(true);
    st.store(ctx);
}

/// Collapses a collection and every folder/subfolder inside it in egui's persisted collapsing state.
pub fn collapse_collection_tree(ctx: &Context, collection: &Collection) {
    let mut col_state = egui::collapsing_header::CollapsingState::load_with_default_open(
        ctx,
        collection_tree_id(collection.id),
        false,
    );
    col_state.set_open(false);
    col_state.store(ctx);

    fn collapse_folders(ctx: &Context, folders: &[Folder]) {
        for f in folders {
            let mut st = egui::collapsing_header::CollapsingState::load_with_default_open(
                ctx,
                folder_tree_id(f.id),
                false,
            );
            st.set_open(false);
            st.store(ctx);
            collapse_folders(ctx, &f.folders);
        }
    }
    collapse_folders(ctx, &collection.folders);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarTab {
    Collections,
    History,
    Cookies,
}

#[derive(Debug, Clone)]
pub enum SidebarAction {
    OpenRequest {
        collection_id: Uuid,
        request: ApiRequest,
    },
    OpenExample {
        collection_id: Uuid,
        request: ApiRequest,
        example_id: Uuid,
    },
    AddBlankExample {
        collection_id: Uuid,
        request_id: Uuid,
    },
    DuplicateExample {
        collection_id: Uuid,
        request_id: Uuid,
        example_id: Uuid,
    },
    DeleteExample {
        collection_id: Uuid,
        request_id: Uuid,
        example_id: Uuid,
    },
    NewCollection(String),
    DeleteCollection(Uuid),
    EditCollectionSettings(Uuid),
    ExportCollection(Uuid),
    NewFolder {
        collection_id: Uuid,
        name: String,
    },
    DeleteFolder {
        collection_id: Uuid,
        folder_id: Uuid,
    },
    NewRequestInCollection(Uuid),
    NewRequestInFolder {
        collection_id: Uuid,
        folder_id: Uuid,
    },
    DuplicateRequest {
        collection_id: Uuid,
        request_id: Uuid,
    },
    DeleteRequest {
        collection_id: Uuid,
        request_id: Uuid,
    },
    OpenHistoryRequest(ApiRequest),
    ClearHistory,
    AddCookie(CookieEntry),
    DeleteCookie(usize),
    ClearCookies,
    OpenImportModal,
}

pub struct SidebarState {
    pub active_tab: SidebarTab,
    pub search: String,
    pub new_collection_name: String,
    pub adding_folder_for: Option<Uuid>,
    pub new_folder_name: String,
    pub new_cookie_domain: String,
    pub new_cookie_name: String,
    pub new_cookie_value: String,
    pub highlighted_folder_id: Option<Uuid>,
    pub scroll_to_folder: Option<Uuid>,
}

impl Default for SidebarState {
    fn default() -> Self {
        Self {
            active_tab: SidebarTab::Collections,
            search: String::new(),
            new_collection_name: String::new(),
            adding_folder_for: None,
            new_folder_name: String::new(),
            new_cookie_domain: "localhost".to_string(),
            new_cookie_name: String::new(),
            new_cookie_value: String::new(),
            highlighted_folder_id: None,
            scroll_to_folder: None,
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn show_sidebar(
    ui: &mut Ui,
    state: &mut SidebarState,
    collections: &[Collection],
    history: &[HistoryEntry],
    cookies: &[CookieEntry],
    active_request_id: Option<Uuid>,
    active_example_id: Option<Uuid>,
    active_collection_id: Option<Uuid>,
    palette: Palette,
) -> Vec<SidebarAction> {
    let mut actions = Vec::new();

    // Lock max width to the current panel inner width so children can never
    // accidentally auto-expand the resizable left panel on hover/repaint.
    let panel_inner_w = ui.available_width();
    ui.set_max_width(panel_inner_w);

    // Clean segmented switcher bar
    Frame::new()
        .fill(palette.code_bg)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(7))
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            let inner_w = (panel_inner_w - 8.0).max(150.0);
            let seg_w = ((inner_w - 8.0) / 3.0).floor().max(44.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if segmented_button(
                    ui,
                    state.active_tab == SidebarTab::Collections,
                    tr("Collections", "Coleções"),
                    seg_w,
                    palette,
                )
                .clicked()
                {
                    state.active_tab = SidebarTab::Collections;
                }
                let hist_lbl = if history.is_empty() {
                    tr("History", "Histórico").to_string()
                } else {
                    format!("Hist. ({})", history.len())
                };
                if segmented_button(
                    ui,
                    state.active_tab == SidebarTab::History,
                    &hist_lbl,
                    seg_w,
                    palette,
                )
                .clicked()
                {
                    state.active_tab = SidebarTab::History;
                }
                let cook_lbl = if cookies.is_empty() {
                    "Cookies".to_string()
                } else {
                    format!("Cook. ({})", cookies.len())
                };
                if segmented_button(
                    ui,
                    state.active_tab == SidebarTab::Cookies,
                    &cook_lbl,
                    seg_w,
                    palette,
                )
                .clicked()
                {
                    state.active_tab = SidebarTab::Cookies;
                }
            });
        });

    ui.add_space(6.0);

    match state.active_tab {
        SidebarTab::Collections => {
            show_collections_sidebar(
                ui,
                state,
                collections,
                active_request_id,
                active_example_id,
                active_collection_id,
                palette,
                &mut actions,
            );
        }
        SidebarTab::History => {
            show_history_sidebar(ui, state, history, palette, &mut actions);
        }
        SidebarTab::Cookies => {
            show_cookies_sidebar(ui, state, cookies, palette, &mut actions);
        }
    }

    actions
}

#[allow(clippy::too_many_arguments)]
fn show_collections_sidebar(
    ui: &mut Ui,
    state: &mut SidebarState,
    collections: &[Collection],
    active_request_id: Option<Uuid>,
    active_example_id: Option<Uuid>,
    active_collection_id: Option<Uuid>,
    palette: Palette,
    actions: &mut Vec<SidebarAction>,
) {
    // Search + Import row (right-to-left so button is measured first and TextEdit never overflows)
    let row_w = ui.available_width();
    ui.allocate_ui_with_layout(
        egui::vec2(row_w, 28.0),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            if ui
                .button(tr("Import", "Importar"))
                .on_hover_text(tr(
                    "Import OpenAPI YAML/JSON, Swagger, Collection v2.1 or cURL",
                    "Importar OpenAPI YAML/JSON, Swagger, Collection v2.1 ou cURL",
                ))
                .clicked()
            {
                actions.push(SidebarAction::OpenImportModal);
            }
            if !state.search.is_empty()
                && ui
                    .add_sized(
                        [22.0, 26.0],
                        egui::Button::new(RichText::new("×").color(palette.text_muted)),
                    )
                    .on_hover_text(tr("Clear search", "Limpar busca"))
                    .clicked()
            {
                state.search.clear();
            }
            let search_w = ui.available_width().max(60.0);
            ui.add_sized(
                [search_w, 26.0],
                egui::TextEdit::singleline(&mut state.search)
                    .hint_text(tr("Filter routes...", "Filtrar rotas..."))
                    .clip_text(true),
            );
        },
    );

    // Quick create collection row (right-to-left so '+' button never overflows)
    ui.allocate_ui_with_layout(
        egui::vec2(row_w, 28.0),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            let add_clicked = ui
                .add_sized([28.0, 26.0], egui::Button::new(RichText::new("+").strong()))
                .on_hover_text(tr("Create new collection", "Criar nova coleção"))
                .clicked();
            let input_w = ui.available_width().max(60.0);
            let resp = ui.add_sized(
                [input_w, 26.0],
                egui::TextEdit::singleline(&mut state.new_collection_name)
                    .hint_text(tr("New collection...", "Nova coleção..."))
                    .clip_text(true),
            );
            let pressed_enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (add_clicked || pressed_enter) && !state.new_collection_name.trim().is_empty() {
                actions.push(SidebarAction::NewCollection(
                    state.new_collection_name.trim().to_string(),
                ));
                state.new_collection_name.clear();
            }
        },
    );

    ui.add_space(4.0);
    ui.separator();
    ui.add_space(4.0);

    let filter = state.search.trim().to_lowercase();

    egui::ScrollArea::vertical()
        .id_salt("collections_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            if collections.is_empty() {
                ui.add_space(16.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new(tr("No collections", "Sem coleções"))
                            .strong()
                            .color(palette.text_secondary),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(tr(
                            "Create a collection above or import an OpenAPI file.",
                            "Crie uma coleção acima ou importe um arquivo OpenAPI.",
                        ))
                        .size(11.5)
                        .color(palette.text_muted),
                    );
                });
                return;
            }

            let is_searching = !filter.is_empty();

            for col in collections {
                let col_name_matches = is_searching && col.name.to_lowercase().contains(&filter);
                let any_endpoint_or_folder_matches = !is_searching
                    || col.folders.iter().any(|f| folder_matches_filter(f, &filter))
                    || col.requests.iter().any(|r| request_matches(r, &filter));

                if !col_name_matches && !any_endpoint_or_folder_matches {
                    continue;
                }

                // If user searched by collection name directly (and not a specific child),
                // show all items inside this collection; otherwise filter children directly.
                let child_filter = if col_name_matches && !any_endpoint_or_folder_matches {
                    ""
                } else {
                    filter.as_str()
                };

                let header_id = if is_searching {
                    Id::unique(("smeagol_search_col", col.id))
                } else {
                    collection_tree_id(col.id)
                };
                let is_col_selected = active_collection_id == Some(col.id);
                let req_count = col.all_requests().len();
                let mut should_toggle = false;
                let mut force_open = false;

                let mut header = egui::collapsing_header::CollapsingState::load_with_default_open(
                    ui.ctx(),
                    header_id,
                    is_searching,
                )
                .show_header(ui, |ui| {
                    ui.horizontal(|ui| {
                        let name_text = RichText::new(&col.name).strong().size(12.5).color(
                            if is_col_selected {
                                palette.accent
                            } else {
                                palette.text_primary
                            },
                        );
                        let resp = ui
                            .selectable_label(is_col_selected, name_text)
                            .on_hover_text(tr(
                                "Click to expand and configure collection · Right-click for options",
                                "Clique para expandir e configurar a coleção · Botão direito para opções",
                            ));

                        if resp.clicked() {
                            actions.push(SidebarAction::EditCollectionSettings(col.id));
                            should_toggle = true;
                        }

                        resp.context_menu(|ui| {
                            if ui.button(tr("+ New Request", "+ Nova Requisição")).clicked() {
                                actions.push(SidebarAction::NewRequestInCollection(col.id));
                                force_open = true;
                                ui.close();
                            }
                            if ui.button(tr("+ New Folder", "+ Nova Pasta")).clicked() {
                                state.adding_folder_for = Some(col.id);
                                state.new_folder_name.clear();
                                force_open = true;
                                ui.close();
                            }
                            if ui
                                .button(tr(
                                    "Configure Collection (Auth / Headers / Vars)",
                                    "Configurar Coleção (Auth / Headers / Vars)",
                                ))
                                .clicked()
                            {
                                actions.push(SidebarAction::EditCollectionSettings(col.id));
                                ui.close();
                            }
                            if ui
                                .button(tr(
                                    "Export (OpenAPI / YAML / JSON)",
                                    "Exportar (OpenAPI / YAML / JSON)",
                                ))
                                .clicked()
                            {
                                actions.push(SidebarAction::ExportCollection(col.id));
                                ui.close();
                            }
                            ui.separator();
                            if ui
                                .button(
                                    RichText::new(tr("Delete Collection", "Excluir Coleção"))
                                        .color(DANGER_RED),
                                )
                                .clicked()
                            {
                                actions.push(SidebarAction::DeleteCollection(col.id));
                                ui.close();
                            }
                        });

                        if req_count > 0 {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(req_count.to_string())
                                            .size(10.5)
                                            .monospace()
                                            .color(palette.text_muted),
                                    );
                                },
                            );
                        }
                    });
                });

                if is_searching || force_open {
                    header.set_open(true);
                } else if should_toggle {
                    header.toggle();
                }

                header.body(|ui| {
                    if state.adding_folder_for == Some(col.id) {
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut state.new_folder_name)
                                    .hint_text(tr("Folder name...", "Nome da pasta..."))
                                    .desired_width(120.0),
                            );
                            if ui.small_button("OK").clicked()
                                && !state.new_folder_name.trim().is_empty()
                            {
                                actions.push(SidebarAction::NewFolder {
                                    collection_id: col.id,
                                    name: state.new_folder_name.trim().to_string(),
                                });
                                state.adding_folder_for = None;
                                state.new_folder_name.clear();
                            }
                            if ui.small_button("×").clicked() {
                                state.adding_folder_for = None;
                            }
                        });
                    }

                    for folder in &col.folders {
                        render_folder(
                            ui,
                            state,
                            col.id,
                            folder,
                            child_filter,
                            is_searching,
                            active_request_id,
                            active_example_id,
                            palette,
                            actions,
                        );
                    }

                    for req in &col.requests {
                        if request_matches(req, child_filter) {
                            render_request_row(
                                ui,
                                col.id,
                                req,
                                child_filter,
                                is_searching,
                                active_request_id,
                                active_example_id,
                                palette,
                                actions,
                            );
                        }
                    }
                });

                ui.add_space(3.0);
            }
        });
}

#[allow(clippy::too_many_arguments)]
fn render_folder(
    ui: &mut Ui,
    state: &mut SidebarState,
    collection_id: Uuid,
    folder: &Folder,
    filter: &str,
    auto_expand: bool,
    active_request_id: Option<Uuid>,
    active_example_id: Option<Uuid>,
    palette: Palette,
    actions: &mut Vec<SidebarAction>,
) {
    if !folder_matches_filter(folder, filter) {
        return;
    }

    let is_searching = !filter.is_empty();
    let folder_name_matches = is_searching && folder.name.to_lowercase().contains(filter);
    let any_descendant_matches = !is_searching
        || folder.requests.iter().any(|r| request_matches(r, filter))
        || folder.folders.iter().any(|sub| folder_matches_filter(sub, filter));

    // If the folder name itself matched and no specific descendant matched, show all endpoints inside it
    let child_filter = if folder_name_matches && !any_descendant_matches {
        ""
    } else {
        filter
    };

    let id = if auto_expand {
        Id::unique(("smeagol_search_folder", folder.id))
    } else {
        folder_tree_id(folder.id)
    };
    let total_reqs = folder.total_request_count();
    let is_highlighted = state.highlighted_folder_id == Some(folder.id);
    let should_scroll = state.scroll_to_folder == Some(folder.id);
    let mut should_toggle = false;
    let mut force_open = false;

    let mut header =
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, auto_expand)
            .show_header(ui, |ui| {
                let row_frame = Frame::new()
                    .fill(if is_highlighted {
                        palette.row_selected_bg
                    } else {
                        Color32::TRANSPARENT
                    })
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::symmetric(3, 1));
                row_frame.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let resp = ui
                            .selectable_label(
                                false,
                                RichText::new(&folder.name)
                                    .size(12.0)
                                    .strong()
                                    .color(if is_highlighted {
                                        palette.text_primary
                                    } else {
                                        palette.text_secondary
                                    }),
                            )
                            .on_hover_text(tr(
                                "Click to expand/collapse · Right-click for options",
                                "Clique para expandir/recolher · Botão direito para opções",
                            ));

                        if should_scroll {
                            resp.scroll_to_me(Some(egui::Align::Center));
                            state.scroll_to_folder = None;
                        }

                        if resp.clicked() {
                            should_toggle = true;
                            state.highlighted_folder_id = Some(folder.id);
                        }

                        resp.context_menu(|ui| {
                            if ui.button(tr("+ New Request", "+ Nova Requisição")).clicked() {
                                actions.push(SidebarAction::NewRequestInFolder {
                                    collection_id,
                                    folder_id: folder.id,
                                });
                                force_open = true;
                                ui.close();
                            }
                            ui.separator();
                            if ui
                                .button(
                                    RichText::new(tr("Delete Folder", "Excluir Pasta"))
                                        .color(DANGER_RED),
                                )
                                .clicked()
                            {
                                actions.push(SidebarAction::DeleteFolder {
                                    collection_id,
                                    folder_id: folder.id,
                                });
                                ui.close();
                            }
                        });

                        if total_reqs > 0 {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    RichText::new(total_reqs.to_string())
                                        .size(10.0)
                                        .monospace()
                                        .color(palette.text_muted),
                                );
                            });
                        }
                    });
                });
            });

    if auto_expand || force_open {
        header.set_open(true);
    } else if should_toggle {
        header.toggle();
    }

    header.body(|ui| {
        for sub in &folder.folders {
            render_folder(
                ui,
                state,
                collection_id,
                sub,
                child_filter,
                auto_expand,
                active_request_id,
                active_example_id,
                palette,
                actions,
            );
        }
        for req in &folder.requests {
            if request_matches(req, child_filter) {
                render_request_row(
                    ui,
                    collection_id,
                    req,
                    child_filter,
                    auto_expand,
                    active_request_id,
                    active_example_id,
                    palette,
                    actions,
                );
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn render_request_row(
    ui: &mut Ui,
    collection_id: Uuid,
    req: &ApiRequest,
    filter: &str,
    auto_expand: bool,
    active_request_id: Option<Uuid>,
    active_example_id: Option<Uuid>,
    palette: Palette,
    actions: &mut Vec<SidebarAction>,
) {
    let is_selected = active_request_id == Some(req.id) && active_example_id.is_none();

    if req.examples.is_empty() {
        render_request_row_inner(ui, collection_id, req, is_selected, palette, actions);
        return;
    }

    let id = if auto_expand {
        Id::unique(("smeagol_search_req", req.id))
    } else {
        request_tree_id(req.id)
    };

    // Collapsed by default (`> POST ...`), expands on click or during search
    let mut header =
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, auto_expand)
            .show_header(ui, |ui| {
                render_request_row_inner(ui, collection_id, req, is_selected, palette, actions);
            });

    if auto_expand {
        header.set_open(true);
    }

    let req_self_matches = filter.is_empty()
        || req.name.to_lowercase().contains(filter)
        || req.url.to_lowercase().contains(filter)
        || req.method.as_str().to_lowercase().contains(filter);

    header.body(|ui| {
        for ex in &req.examples {
            if req_self_matches || ex.name.to_lowercase().contains(filter) {
                let is_ex_selected =
                    active_request_id == Some(req.id) && active_example_id == Some(ex.id);
                render_example_row(ui, collection_id, req, ex, is_ex_selected, palette, actions);
            }
        }
    });
}

fn render_request_row_inner(
    ui: &mut Ui,
    collection_id: Uuid,
    req: &ApiRequest,
    is_selected: bool,
    palette: Palette,
    actions: &mut Vec<SidebarAction>,
) {
    let frame = Frame::new()
        .fill(if is_selected {
            palette.row_selected_bg
        } else {
            Color32::TRANSPARENT
        })
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(4, 2));

    frame.show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            method_pill(ui, &req.method, palette.dark);

            let label_color = if is_selected {
                palette.text_primary
            } else {
                palette.text_secondary
            };
            let resp = ui
                .selectable_label(
                    false,
                    RichText::new(&req.name).size(12.0).color(label_color),
                )
                .on_hover_text(&req.url);

            if resp.clicked() {
                actions.push(SidebarAction::OpenRequest {
                    collection_id,
                    request: req.clone(),
                });
            }

            resp.context_menu(|ui| {
                if ui
                    .button(tr(
                        "+ Add Example (Response)",
                        "+ Adicionar Exemplo (Response)",
                    ))
                    .clicked()
                {
                    actions.push(SidebarAction::AddBlankExample {
                        collection_id,
                        request_id: req.id,
                    });
                    ui.close();
                }
                ui.separator();
                if ui.button(tr("Duplicate", "Duplicar")).clicked() {
                    actions.push(SidebarAction::DuplicateRequest {
                        collection_id,
                        request_id: req.id,
                    });
                    ui.close();
                }
                if ui
                    .button(RichText::new(tr("Delete", "Excluir")).color(DANGER_RED))
                    .clicked()
                {
                    actions.push(SidebarAction::DeleteRequest {
                        collection_id,
                        request_id: req.id,
                    });
                    ui.close();
                }
            });
        });
    });
}

fn render_example_row(
    ui: &mut Ui,
    collection_id: Uuid,
    req: &ApiRequest,
    ex: &SavedExample,
    is_selected: bool,
    palette: Palette,
    actions: &mut Vec<SidebarAction>,
) {
    let frame = Frame::new()
        .fill(if is_selected {
            palette.row_selected_bg
        } else {
            Color32::TRANSPARENT
        })
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(4, 2));

    frame.show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            let badge_color = ex.status_code.map(status_color).unwrap_or(INFO_BLUE);
            badge_pill(ui, "e.g.", badge_color, palette.dark, 30.0);

            let label_color = if is_selected {
                palette.text_primary
            } else {
                palette.text_muted
            };
            let ex_prefix = tr("Saved example", "Exemplo salvo");
            let hover = if let Some(code) = ex.status_code {
                if ex.status_text.is_empty() {
                    format!("{ex_prefix} ({code}): {}", ex.name)
                } else {
                    format!("{ex_prefix} ({code} {}): {}", ex.status_text, ex.name)
                }
            } else {
                format!("{ex_prefix}: {}", ex.name)
            };
            let resp = ui
                .selectable_label(
                    false,
                    RichText::new(&ex.name).size(11.5).color(label_color),
                )
                .on_hover_text(hover);

            if resp.clicked() {
                actions.push(SidebarAction::OpenExample {
                    collection_id,
                    request: req.clone(),
                    example_id: ex.id,
                });
            }

            resp.context_menu(|ui| {
                if ui.button(tr("Duplicate", "Duplicar")).clicked() {
                    actions.push(SidebarAction::DuplicateExample {
                        collection_id,
                        request_id: req.id,
                        example_id: ex.id,
                    });
                    ui.close();
                }
                if ui
                    .button(RichText::new(tr("Delete", "Excluir")).color(DANGER_RED))
                    .clicked()
                {
                    actions.push(SidebarAction::DeleteExample {
                        collection_id,
                        request_id: req.id,
                        example_id: ex.id,
                    });
                    ui.close();
                }
            });
        });
    });
}

fn folder_matches_filter(folder: &Folder, filter: &str) -> bool {
    filter.is_empty()
        || folder.name.to_lowercase().contains(filter)
        || folder.requests.iter().any(|r| request_matches(r, filter))
        || folder
            .folders
            .iter()
            .any(|sub| folder_matches_filter(sub, filter))
}

fn request_matches(req: &ApiRequest, filter: &str) -> bool {
    filter.is_empty()
        || req.name.to_lowercase().contains(filter)
        || req.url.to_lowercase().contains(filter)
        || req.method.as_str().to_lowercase().contains(filter)
        || req
            .examples
            .iter()
            .any(|ex| ex.name.to_lowercase().contains(filter))
}

fn show_history_sidebar(
    ui: &mut Ui,
    state: &mut SidebarState,
    history: &[HistoryEntry],
    palette: Palette,
    actions: &mut Vec<SidebarAction>,
) {
    let row_w = ui.available_width();
    ui.allocate_ui_with_layout(
        egui::vec2(row_w, 28.0),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            if ui.button(tr("Clear", "Limpar")).clicked() {
                actions.push(SidebarAction::ClearHistory);
            }
            let w = ui.available_width().max(60.0);
            ui.add_sized(
                [w, 26.0],
                egui::TextEdit::singleline(&mut state.search)
                    .hint_text(tr("Filter history...", "Filtrar histórico..."))
                    .clip_text(true),
            );
        },
    );
    ui.add_space(6.0);

    let filter = state.search.trim().to_lowercase();
    egui::ScrollArea::vertical()
        .id_salt("history_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            if history.is_empty() {
                ui.add_space(16.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new(tr("History is empty", "Histórico vazio"))
                            .strong()
                            .color(palette.text_secondary),
                    );
                    ui.label(
                        RichText::new(tr(
                            "Executed requests will appear here.",
                            "As requisições executadas aparecem aqui.",
                        ))
                        .size(11.5)
                        .color(palette.text_muted),
                    );
                });
                return;
            }
            for entry in history.iter().rev() {
                if !filter.is_empty()
                    && !entry.request.url.to_lowercase().contains(&filter)
                    && !entry.request.method.as_str().to_lowercase().contains(&filter)
                {
                    continue;
                }

                surface_card(palette)
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            method_pill(ui, &entry.request.method, palette.dark);
                            if let Some(st) = entry.status {
                                badge_pill(
                                    ui,
                                    &st.to_string(),
                                    status_color(st),
                                    palette.dark,
                                    34.0,
                                );
                            } else if entry.error.is_some() {
                                badge_pill(
                                    ui,
                                    tr("ERROR", "ERRO"),
                                    DANGER_RED,
                                    palette.dark,
                                    38.0,
                                );
                            }
                            if let Some(ms) = entry.duration_ms {
                                ui.label(
                                    RichText::new(format!("{ms}ms"))
                                        .size(11.0)
                                        .monospace()
                                        .color(palette.text_muted),
                                );
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(entry.timestamp.format("%H:%M:%S").to_string())
                                            .size(10.5)
                                            .monospace()
                                            .color(palette.text_muted),
                                    );
                                },
                            );
                        });
                        ui.add_space(3.0);
                        let url_short = if entry.request.url.chars().count() > 38 {
                            let s: String = entry.request.url.chars().take(37).collect();
                            format!("{s}…")
                        } else {
                            entry.request.url.clone()
                        };
                        if ui
                            .selectable_label(
                                false,
                                RichText::new(url_short)
                                    .size(11.5)
                                    .monospace()
                                    .color(palette.text_secondary),
                            )
                            .on_hover_text(&entry.request.url)
                            .clicked()
                        {
                            actions.push(SidebarAction::OpenHistoryRequest(entry.request.clone()));
                        }
                    });
                ui.add_space(4.0);
            }
        });
}

fn show_cookies_sidebar(
    ui: &mut Ui,
    state: &mut SidebarState,
    cookies: &[CookieEntry],
    palette: Palette,
    actions: &mut Vec<SidebarAction>,
) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(tr("Local Cookie Jar", "Cookie Jar Local"))
                .strong()
                .size(12.5),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button(tr("Clear", "Limpar")).clicked() {
                actions.push(SidebarAction::ClearCookies);
            }
        });
    });

    ui.add_space(4.0);
    surface_card(palette)
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ui.label(
                RichText::new(tr("Add Cookie", "Adicionar Cookie"))
                    .size(11.5)
                    .strong()
                    .color(palette.text_secondary),
            );
            ui.add_space(4.0);
            let field_w = ui.available_width().max(80.0);
            ui.add(
                egui::TextEdit::singleline(&mut state.new_cookie_domain)
                    .hint_text(tr("Domain (e.g. localhost)", "Domínio (ex: localhost)"))
                    .desired_width(field_w)
                    .clip_text(true),
            );
            ui.add(
                egui::TextEdit::singleline(&mut state.new_cookie_name)
                    .hint_text(tr("Cookie name", "Nome do cookie"))
                    .desired_width(field_w)
                    .clip_text(true),
            );
            ui.add(
                egui::TextEdit::singleline(&mut state.new_cookie_value)
                    .hint_text(tr("Value", "Valor"))
                    .desired_width(field_w)
                    .clip_text(true),
            );
            ui.add_space(2.0);
            if ui.button(tr("+ Add Cookie", "+ Adicionar Cookie")).clicked()
                && !state.new_cookie_domain.trim().is_empty()
                && !state.new_cookie_name.trim().is_empty()
            {
                actions.push(SidebarAction::AddCookie(CookieEntry {
                    domain: state.new_cookie_domain.trim().to_string(),
                    name: state.new_cookie_name.trim().to_string(),
                    value: state.new_cookie_value.clone(),
                    path: "/".to_string(),
                    http_only: false,
                    secure: false,
                    expires: None,
                }));
                state.new_cookie_name.clear();
                state.new_cookie_value.clear();
            }
        });

    ui.add_space(6.0);
    egui::ScrollArea::vertical()
        .id_salt("cookies_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if cookies.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(tr("No cookies stored.", "Nenhum cookie armazenado."))
                            .size(11.5)
                            .color(palette.text_muted),
                    );
                });
                return;
            }
            for (idx, c) in cookies.iter().enumerate() {
                surface_card(palette)
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&c.name).strong().monospace().size(12.0));
                            ui.label(
                                RichText::new(format!("({})", c.domain))
                                    .size(11.0)
                                    .color(palette.text_muted),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("×").color(palette.text_muted),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        actions.push(SidebarAction::DeleteCookie(idx));
                                    }
                                },
                            );
                        });
                        ui.label(
                            RichText::new(&c.value)
                                .monospace()
                                .size(11.0)
                                .color(palette.text_secondary),
                        );
                    });
                ui.add_space(4.0);
            }
        });
}
