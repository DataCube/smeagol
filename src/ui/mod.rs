pub mod collection_panel;
pub mod load_test_modal;
pub mod modals;
pub mod request_panel;
pub mod response_panel;
pub mod sidebar;
pub mod theme;
pub mod websocket_panel;
pub mod widgets;

use crate::exporters::{ExportFormat, export_curl};
use crate::http_client::{RequestExecutionContext, execute_http_request};
use crate::json_viewer::JsonTreeDoc;
use crate::load_test::{LoadTestConfig, LoadTestEvent, run_load_test};
use crate::models::{
    ApiRequest, ApiResponse, AuthConfig, Collection, Folder, HistoryEntry, HttpMethod, KeyValue,
    SavedTab, WorkspaceData, WsMessage,
};
use crate::storage::{load_workspace, save_workspace, workspace_file_path};
use crate::ui::collection_panel::{
    COLLECTION_BADGE_COLOR, CollectionPanelAction, CollectionSubTab,
    set_inherit_auth_on_all_requests, show_collection_panel,
};
use crate::ui::load_test_modal::{LoadTestModalAction, LoadTestModalState, show_load_test_modal};
use crate::ui::modals::{
    CurlModalState, EnvModalState, ExportModalState, ImportModalResult, ImportModalState,
    ImportMode, SaveTargetAction, SaveToCollectionModalState, show_about_modal, show_curl_modal,
    show_environments_modal, show_export_modal, show_import_modal, show_save_to_collection_modal,
};
use crate::ui::request_panel::{RequestBarAction, RequestSubTab, show_request_panel};
use crate::ui::response_panel::{ResponseSubTab, show_response_panel};
use crate::ui::sidebar::{SidebarAction, SidebarState, collapse_collection_tree, show_sidebar};
use crate::ui::theme::{ACCENT_ORANGE, Palette, SUCCESS_GREEN, apply_theme, method_color};
use crate::ui::websocket_panel::{WsPanelAction, show_websocket_panel};
use crate::ui::widgets::{
    badge_pill, icon_env_button, icon_info_button, icon_split_button, icon_theme_button,
    paint_brand_mark, splitter_handle,
};
use crate::variables::{build_variable_map, interpolate};
use crate::websocket_client::{WsCommand, WsEvent, WsHandle, spawn_websocket};
use chrono::Utc;
use egui::{Color32, CornerRadius, Frame, Margin, Rect, RichText, Stroke, pos2, vec2};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc;
use std::time::Instant;
use uuid::Uuid;

struct InFlightRequest {
    rx: mpsc::Receiver<Result<ApiResponse, String>>,
    handle: tokio::task::JoinHandle<()>,
    sent_request: ApiRequest,
}

struct RequestTab {
    collection_id: Option<Uuid>,
    request: ApiRequest,
    custom_method_input: String,
    dirty: bool,
    req_sub_tab: RequestSubTab,
    resp_sub_tab: ResponseSubTab,
    resp_pretty: bool,
    resp_search: String,
    response: Option<ApiResponse>,
    resp_json_doc: Option<JsonTreeDoc>,
    resp_collapsed_lines: HashSet<usize>,
    last_error: Option<String>,
    in_flight: Option<InFlightRequest>,
    ws_handle: Option<WsHandle>,
    ws_messages: Vec<WsMessage>,
    ws_outgoing: String,
}

impl RequestTab {
    fn from_request(collection_id: Option<Uuid>, request: ApiRequest) -> Self {
        let custom_method_input = match &request.method {
            HttpMethod::Custom(s) => s.clone(),
            _ => String::new(),
        };
        Self {
            collection_id,
            request,
            custom_method_input,
            dirty: false,
            req_sub_tab: RequestSubTab::Params,
            resp_sub_tab: ResponseSubTab::Body,
            resp_pretty: true,
            resp_search: String::new(),
            response: None,
            resp_json_doc: None,
            resp_collapsed_lines: HashSet::new(),
            last_error: None,
            in_flight: None,
            ws_handle: None,
            ws_messages: Vec::new(),
            ws_outgoing: String::new(),
        }
    }
}

struct CollectionTab {
    collection_id: Uuid,
    sub_tab: CollectionSubTab,
}

enum WorkspaceTab {
    Request(RequestTab),
    Collection(CollectionTab),
}

pub struct SmeagolApp {
    runtime: tokio::runtime::Runtime,
    workspace: WorkspaceData,
    tabs: Vec<WorkspaceTab>,
    active_tab: usize,
    closed_tabs: Vec<SavedTab>,
    horizontal_split: bool,
    split_fraction: f32,
    theme_applied: bool,
    sidebar_state: SidebarState,
    import_modal: ImportModalState,
    export_modal: ExportModalState,
    env_modal: EnvModalState,
    curl_modal: CurlModalState,
    save_modal: SaveToCollectionModalState,
    load_test_modal: LoadTestModalState,
    about_open: bool,
    toast: Option<(String, Instant)>,
}

impl SmeagolApp {
    pub fn new(runtime: tokio::runtime::Runtime) -> Self {
        let workspace = load_workspace();

        // Restore previously open tabs from local workspace.json
        let mut tabs: Vec<WorkspaceTab> = Vec::new();
        for saved in &workspace.open_tabs {
            match saved {
                SavedTab::Request {
                    collection_id,
                    request,
                    dirty,
                } => {
                    let valid_col = collection_id
                        .filter(|cid| workspace.collections.iter().any(|c| c.id == *cid));
                    // If clean & saved in a collection, load latest saved request; if dirty/draft, keep draft
                    let req = if !dirty {
                        valid_col
                            .and_then(|cid| workspace.collections.iter().find(|c| c.id == cid))
                            .and_then(|c| c.find_request(request.id))
                            .cloned()
                            .unwrap_or_else(|| request.clone())
                    } else {
                        request.clone()
                    };
                    let mut rtab = RequestTab::from_request(valid_col, req);
                    rtab.dirty = *dirty;
                    tabs.push(WorkspaceTab::Request(rtab));
                }
                SavedTab::Collection { collection_id } => {
                    if workspace.collections.iter().any(|c| c.id == *collection_id) {
                        tabs.push(WorkspaceTab::Collection(CollectionTab {
                            collection_id: *collection_id,
                            sub_tab: CollectionSubTab::Overview,
                        }));
                    }
                }
            }
        }

        if tabs.is_empty() {
            let initial_tab = if let Some(col) = workspace.collections.first() {
                if let Some((_, first_req)) = col.all_requests().first() {
                    WorkspaceTab::Request(RequestTab::from_request(
                        Some(col.id),
                        (*first_req).clone(),
                    ))
                } else {
                    WorkspaceTab::Collection(CollectionTab {
                        collection_id: col.id,
                        sub_tab: CollectionSubTab::Overview,
                    })
                }
            } else {
                WorkspaceTab::Request(RequestTab::from_request(None, ApiRequest::blank()))
            };
            tabs.push(initial_tab);
        }

        let active_tab = workspace.active_tab.min(tabs.len().saturating_sub(1));
        let horizontal_split = workspace.horizontal_split;
        let split_fraction = workspace.split_fraction.clamp(0.22, 0.78);

        Self {
            runtime,
            workspace,
            tabs,
            active_tab,
            closed_tabs: Vec::new(),
            horizontal_split,
            split_fraction,
            theme_applied: false,
            sidebar_state: SidebarState::default(),
            import_modal: ImportModalState::default(),
            export_modal: ExportModalState::default(),
            env_modal: EnvModalState::default(),
            curl_modal: CurlModalState::default(),
            save_modal: SaveToCollectionModalState::default(),
            load_test_modal: LoadTestModalState::default(),
            about_open: false,
            toast: None,
        }
    }

    fn set_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    fn tab_to_saved(tab: &WorkspaceTab) -> SavedTab {
        match tab {
            WorkspaceTab::Request(r) => SavedTab::Request {
                collection_id: r.collection_id,
                request: r.request.clone(),
                dirty: r.dirty,
            },
            WorkspaceTab::Collection(c) => SavedTab::Collection {
                collection_id: c.collection_id,
            },
        }
    }

    fn sync_tabs_to_workspace(&mut self) {
        self.workspace.open_tabs = self.tabs.iter().map(Self::tab_to_saved).collect();
        self.workspace.active_tab = self.active_tab;
        self.workspace.horizontal_split = self.horizontal_split;
        self.workspace.split_fraction = self.split_fraction;
    }

    fn persist(&mut self) {
        if self
            .workspace
            .collections
            .iter()
            .any(|c| c.has_duplicate_variables())
        {
            return;
        }
        self.sync_tabs_to_workspace();
        if let Err(e) = save_workspace(&self.workspace) {
            self.set_toast(format!("Aviso ao salvar localmente: {e}"));
        }
    }

    fn close_tab_at(&mut self, idx: usize) {
        if self.tabs.len() <= 1 || idx >= self.tabs.len() {
            return;
        }
        let removed = self.tabs.remove(idx);
        let saved = Self::tab_to_saved(&removed);
        self.closed_tabs.push(saved);
        if self.closed_tabs.len() > 30 {
            self.closed_tabs.remove(0);
        }
        if let WorkspaceTab::Request(mut r) = removed {
            if let Some(f) = r.in_flight.take() {
                f.handle.abort();
            }
            if let Some(ws) = r.ws_handle.take() {
                let _ = ws.cmd_tx.send(WsCommand::Close);
            }
        }
        if self.active_tab >= self.tabs.len() {
            self.active_tab = self.tabs.len().saturating_sub(1);
        } else if idx < self.active_tab {
            self.active_tab = self.active_tab.saturating_sub(1);
        }
        self.persist();
    }

    fn reopen_last_closed_tab(&mut self) {
        let Some(saved) = self.closed_tabs.pop() else {
            return;
        };
        match saved {
            SavedTab::Request {
                collection_id,
                request,
                dirty,
            } => {
                let valid_col = collection_id
                    .filter(|cid| self.workspace.collections.iter().any(|c| c.id == *cid));
                let mut rtab = RequestTab::from_request(valid_col, request);
                rtab.dirty = dirty;
                self.tabs.push(WorkspaceTab::Request(rtab));
                self.active_tab = self.tabs.len() - 1;
                self.persist();
            }
            SavedTab::Collection { collection_id } => {
                if self
                    .workspace
                    .collections
                    .iter()
                    .any(|c| c.id == collection_id)
                {
                    self.open_or_focus_collection(collection_id);
                }
            }
        }
    }

    fn variables_for(&self, collection_id: Option<Uuid>) -> HashMap<String, String> {
        let col =
            collection_id.and_then(|id| self.workspace.collections.iter().find(|c| c.id == id));
        let env = self
            .workspace
            .active_environment_id
            .and_then(|id| self.workspace.environments.iter().find(|e| e.id == id));
        build_variable_map(&self.workspace.globals, col, env)
    }

    fn inherited_auth_for(&self, collection_id: Option<Uuid>) -> AuthConfig {
        collection_id
            .and_then(|id| self.workspace.collections.iter().find(|c| c.id == id))
            .map(|c| c.auth.clone())
            .unwrap_or(AuthConfig::None)
    }

    fn inherited_headers_for(&self, collection_id: Option<Uuid>) -> Vec<KeyValue> {
        collection_id
            .and_then(|id| self.workspace.collections.iter().find(|c| c.id == id))
            .map(|c| c.headers.clone())
            .unwrap_or_default()
    }

    fn poll_async_tasks(&mut self) {
        let mut new_history = Vec::new();
        let mut new_cookies = Vec::new();

        for wtab in &mut self.tabs {
            let WorkspaceTab::Request(tab) = wtab else {
                continue;
            };

            let mut completed_result: Option<(ApiRequest, Result<ApiResponse, String>)> = None;
            if let Some(flight) = &tab.in_flight {
                match flight.rx.try_recv() {
                    Ok(res) => {
                        completed_result = Some((flight.sent_request.clone(), res));
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        completed_result = Some((
                            flight.sent_request.clone(),
                            Err("Requisição cancelada ou encerrada inesperadamente.".to_string()),
                        ));
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                }
            }

            if let Some((sent_req, res)) = completed_result {
                tab.in_flight = None;
                match res {
                    Ok(resp) => {
                        new_history.push(HistoryEntry {
                            id: Uuid::new_v4(),
                            timestamp: Utc::now(),
                            request: sent_req,
                            status: Some(resp.status),
                            duration_ms: Some(resp.duration_ms),
                            error: None,
                        });
                        new_cookies.extend(resp.cookies.clone());
                        tab.resp_json_doc = JsonTreeDoc::parse(&resp.body_text);
                        tab.resp_collapsed_lines.clear();
                        tab.response = Some(resp);
                        tab.last_error = None;
                    }
                    Err(err) => {
                        new_history.push(HistoryEntry {
                            id: Uuid::new_v4(),
                            timestamp: Utc::now(),
                            request: sent_req,
                            status: None,
                            duration_ms: None,
                            error: Some(err.clone()),
                        });
                        tab.last_error = Some(err);
                    }
                }
            }

            let mut ws_closed = false;
            if let Some(ws) = &mut tab.ws_handle {
                while let Ok(ev) = ws.event_rx.try_recv() {
                    match ev {
                        WsEvent::Connected => {
                            ws.connected = true;
                        }
                        WsEvent::Message(msg) => {
                            tab.ws_messages.push(msg);
                        }
                        WsEvent::Disconnected(reason) => {
                            ws.connected = false;
                            ws_closed = true;
                            tab.ws_messages.push(WsMessage {
                                timestamp: Utc::now(),
                                direction: crate::models::WsDirection::System,
                                content: reason,
                            });
                        }
                    }
                }
            }
            if ws_closed {
                tab.ws_handle = None;
            }
        }

        let mut should_persist = false;
        if !new_history.is_empty() {
            self.workspace.history.extend(new_history);
            if self.workspace.history.len() > 200 {
                let drain_count = self.workspace.history.len() - 200;
                self.workspace.history.drain(0..drain_count);
            }
            should_persist = true;
        }
        if !new_cookies.is_empty() {
            for c in new_cookies {
                if let Some(existing) = self
                    .workspace
                    .cookies
                    .iter_mut()
                    .find(|x| x.domain == c.domain && x.name == c.name && x.path == c.path)
                {
                    *existing = c;
                } else {
                    self.workspace.cookies.push(c);
                }
            }
            should_persist = true;
        }
        if should_persist {
            self.persist();
        }
    }

    fn send_active_request(&mut self, ctx: &egui::Context) {
        let Some(WorkspaceTab::Request(tab)) = self.tabs.get(self.active_tab) else {
            return;
        };
        let req = tab.request.clone();
        let col_id = tab.collection_id;

        if req.method.is_websocket() {
            self.connect_active_websocket(ctx);
            return;
        }

        let exec_ctx = RequestExecutionContext {
            variables: self.variables_for(col_id),
            inherited_auth: self.inherited_auth_for(col_id),
            inherited_headers: self.inherited_headers_for(col_id),
            cookies: self.workspace.cookies.clone(),
        };

        let (tx, rx) = mpsc::channel();
        let repaint_ctx = ctx.clone();
        let req_for_task = req.clone();
        let handle = self.runtime.spawn(async move {
            let res = execute_http_request(req_for_task, exec_ctx).await;
            let _ = tx.send(res);
            repaint_ctx.request_repaint();
        });

        if let Some(WorkspaceTab::Request(tab)) = self.tabs.get_mut(self.active_tab) {
            if let Some(old) = tab.in_flight.take() {
                old.handle.abort();
            }
            tab.last_error = None;
            tab.in_flight = Some(InFlightRequest {
                rx,
                handle,
                sent_request: req,
            });
        }
    }

    fn cancel_active_request(&mut self) {
        if let Some(WorkspaceTab::Request(tab)) = self.tabs.get_mut(self.active_tab) {
            if let Some(flight) = tab.in_flight.take() {
                flight.handle.abort();
                tab.last_error = Some("Requisição cancelada pelo usuário.".to_string());
            }
        }
    }

    fn connect_active_websocket(&mut self, ctx: &egui::Context) {
        let Some(WorkspaceTab::Request(tab)) = self.tabs.get(self.active_tab) else {
            return;
        };
        let col_id = tab.collection_id;
        let vars = self.variables_for(col_id);
        let resolved_url = interpolate(tab.request.url.trim(), &vars);

        let mut headers: Vec<(String, String)> = self
            .inherited_headers_for(col_id)
            .into_iter()
            .filter(|h| h.enabled && !h.key.trim().is_empty())
            .map(|h| (interpolate(&h.key, &vars), interpolate(&h.value, &vars)))
            .collect();
        for h in &tab.request.headers {
            if h.enabled && !h.key.trim().is_empty() {
                let k = interpolate(&h.key, &vars);
                let v = interpolate(&h.value, &vars);
                headers.retain(|(ek, _)| !ek.eq_ignore_ascii_case(&k));
                headers.push((k, v));
            }
        }

        let handle = spawn_websocket(
            self.runtime.handle(),
            resolved_url,
            headers,
            Some(ctx.clone()),
        );
        if let Some(WorkspaceTab::Request(tab)) = self.tabs.get_mut(self.active_tab) {
            tab.ws_handle = Some(handle);
        }
    }

    fn disconnect_active_websocket(&mut self) {
        if let Some(WorkspaceTab::Request(tab)) = self.tabs.get_mut(self.active_tab) {
            if let Some(ws) = &tab.ws_handle {
                let _ = ws.cmd_tx.send(WsCommand::Close);
            }
        }
    }

    fn save_active_tab(&mut self) {
        let active_col_id = match self.tabs.get(self.active_tab) {
            Some(WorkspaceTab::Collection(ctab)) => Some(ctab.collection_id),
            _ => None,
        };
        if let Some(col_id) = active_col_id {
            let has_dups = self
                .workspace
                .collections
                .iter()
                .find(|c| c.id == col_id)
                .map(|c| c.has_duplicate_variables())
                .unwrap_or(false);
            if has_dups {
                self.set_toast(
                    "Não é possível salvar: existem variáveis duplicadas ativas na coleção.",
                );
                return;
            }
            self.persist();
            self.set_toast("Configurações da coleção salvas!");
            return;
        }

        if let Some(WorkspaceTab::Request(tab)) = self.tabs.get_mut(self.active_tab) {
            if let Some(col_id) = tab.collection_id {
                if let Some(col) = self.workspace.collections.iter_mut().find(|c| c.id == col_id) {
                    if !col.update_request(&tab.request) {
                        col.requests.push(tab.request.clone());
                    }
                    tab.dirty = false;
                    let name = tab.request.name.clone();
                    self.persist();
                    self.set_toast(format!("Requisição '{name}' salva!"));
                    return;
                }
            }
            self.save_modal.open = true;
        }
    }

    fn open_or_focus_request(&mut self, collection_id: Option<Uuid>, request: ApiRequest) {
        if let Some(idx) = self.tabs.iter().position(|t| {
            matches!(
                t,
                WorkspaceTab::Request(r) if r.request.id == request.id && r.collection_id == collection_id
            )
        }) {
            if self.active_tab != idx {
                self.active_tab = idx;
                self.persist();
            }
            return;
        }
        self.tabs
            .push(WorkspaceTab::Request(RequestTab::from_request(
                collection_id,
                request,
            )));
        self.active_tab = self.tabs.len() - 1;
        self.persist();
    }

    fn open_or_focus_collection(&mut self, collection_id: Uuid) {
        if let Some(idx) = self.tabs.iter().position(|t| {
            matches!(t, WorkspaceTab::Collection(c) if c.collection_id == collection_id)
        }) {
            if self.active_tab != idx {
                self.active_tab = idx;
                self.persist();
            }
            return;
        }
        self.tabs.push(WorkspaceTab::Collection(CollectionTab {
            collection_id,
            sub_tab: CollectionSubTab::Overview,
        }));
        self.active_tab = self.tabs.len() - 1;
        self.persist();
    }

    fn handle_sidebar_actions(&mut self, actions: Vec<SidebarAction>) {
        let mut changed = false;
        for action in actions {
            match action {
                SidebarAction::OpenRequest {
                    collection_id,
                    request,
                } => {
                    self.open_or_focus_request(Some(collection_id), request);
                }
                SidebarAction::NewCollection(name) => {
                    let col = Collection::new(name.clone());
                    let col_id = col.id;
                    self.workspace.collections.push(col);
                    self.open_or_focus_collection(col_id);
                    self.set_toast(format!("Coleção '{name}' criada."));
                    changed = true;
                }
                SidebarAction::DeleteCollection(id) => {
                    self.workspace.collections.retain(|c| c.id != id);
                    self.tabs.retain(|t| {
                        !matches!(t, WorkspaceTab::Collection(c) if c.collection_id == id)
                    });
                    for wtab in &mut self.tabs {
                        if let WorkspaceTab::Request(tab) = wtab {
                            if tab.collection_id == Some(id) {
                                tab.collection_id = None;
                            }
                        }
                    }
                    if self.tabs.is_empty() {
                        self.tabs.push(WorkspaceTab::Request(RequestTab::from_request(
                            None,
                            ApiRequest::blank(),
                        )));
                    }
                    if self.active_tab >= self.tabs.len() {
                        self.active_tab = self.tabs.len() - 1;
                    }
                    self.set_toast("Coleção removida.");
                    changed = true;
                }
                SidebarAction::EditCollectionSettings(id) => {
                    self.open_or_focus_collection(id);
                }
                SidebarAction::ExportCollection(id) => {
                    self.export_modal.collection_id = Some(id);
                    self.export_modal.format = ExportFormat::OpenApiYaml;
                    self.export_modal.status_msg = None;
                    self.export_modal.open = true;
                }
                SidebarAction::NewFolder {
                    collection_id,
                    name,
                } => {
                    if let Some(col) = self
                        .workspace
                        .collections
                        .iter_mut()
                        .find(|c| c.id == collection_id)
                    {
                        col.folders.push(Folder::new(name));
                        changed = true;
                    }
                }
                SidebarAction::DeleteFolder {
                    collection_id,
                    folder_id,
                } => {
                    if let Some(col) = self
                        .workspace
                        .collections
                        .iter_mut()
                        .find(|c| c.id == collection_id)
                    {
                        col.folders.retain(|f| f.id != folder_id);
                        changed = true;
                    }
                }
                SidebarAction::NewRequestInCollection(col_id) => {
                    let req = ApiRequest::blank();
                    if let Some(col) = self
                        .workspace
                        .collections
                        .iter_mut()
                        .find(|c| c.id == col_id)
                    {
                        col.requests.push(req.clone());
                        changed = true;
                    }
                    self.open_or_focus_request(Some(col_id), req);
                }
                SidebarAction::NewRequestInFolder {
                    collection_id,
                    folder_id,
                } => {
                    let req = ApiRequest::blank();
                    if let Some(col) = self
                        .workspace
                        .collections
                        .iter_mut()
                        .find(|c| c.id == collection_id)
                    {
                        if let Some(folder) = col.folders.iter_mut().find(|f| f.id == folder_id) {
                            folder.requests.push(req.clone());
                            changed = true;
                        }
                    }
                    self.open_or_focus_request(Some(collection_id), req);
                }
                SidebarAction::DuplicateRequest {
                    collection_id,
                    request_id,
                } => {
                    if let Some(col) = self
                        .workspace
                        .collections
                        .iter_mut()
                        .find(|c| c.id == collection_id)
                    {
                        if let Some(orig) = col.find_request(request_id).cloned() {
                            let mut dup = orig;
                            dup.id = Uuid::new_v4();
                            dup.name = format!("{} (Cópia)", dup.name);
                            col.requests.push(dup.clone());
                            changed = true;
                            self.open_or_focus_request(Some(collection_id), dup);
                        }
                    }
                }
                SidebarAction::DeleteRequest {
                    collection_id,
                    request_id,
                } => {
                    if let Some(col) = self
                        .workspace
                        .collections
                        .iter_mut()
                        .find(|c| c.id == collection_id)
                    {
                        col.delete_request(request_id);
                        changed = true;
                    }
                }
                SidebarAction::OpenHistoryRequest(mut req) => {
                    req.id = Uuid::new_v4();
                    self.tabs
                        .push(WorkspaceTab::Request(RequestTab::from_request(None, req)));
                    self.active_tab = self.tabs.len() - 1;
                    changed = true;
                }
                SidebarAction::ClearHistory => {
                    self.workspace.history.clear();
                    changed = true;
                }
                SidebarAction::AddCookie(cookie) => {
                    self.workspace.cookies.push(cookie);
                    changed = true;
                }
                SidebarAction::DeleteCookie(idx) => {
                    if idx < self.workspace.cookies.len() {
                        self.workspace.cookies.remove(idx);
                        changed = true;
                    }
                }
                SidebarAction::ClearCookies => {
                    self.workspace.cookies.clear();
                    changed = true;
                }
                SidebarAction::OpenImportModal => {
                    self.import_modal.open = true;
                    self.import_modal.status_msg = None;
                }
            }
        }
        if changed {
            self.persist();
        }
    }
}

impl eframe::App for SmeagolApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        if !self.theme_applied {
            apply_theme(&ctx, self.workspace.dark_mode);
            self.theme_applied = true;
        }

        let palette = Palette::for_mode(self.workspace.dark_mode);

        // Poll async HTTP, WebSocket, and Load Test updates
        self.poll_async_tasks();
        self.load_test_modal.poll();

        // Global keyboard shortcuts
        let shortcut_send =
            ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
        let shortcut_save = ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S));
        let shortcut_reopen_tab = ctx.input(|i| {
            i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::T)
        });
        let shortcut_new_tab = ctx.input(|i| {
            i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::T)
        });
        let shortcut_close_tab = ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::W));

        if shortcut_send {
            self.send_active_request(&ctx);
        }
        if shortcut_save {
            self.save_active_tab();
        }
        if shortcut_reopen_tab {
            self.reopen_last_closed_tab();
        }
        if shortcut_new_tab {
            self.tabs.push(WorkspaceTab::Request(RequestTab::from_request(
                None,
                ApiRequest::blank(),
            )));
            self.active_tab = self.tabs.len() - 1;
            self.persist();
        }
        if shortcut_close_tab {
            self.close_tab_at(self.active_tab);
        }

        // Top Application Bar
        let top_frame = Frame::new()
            .fill(palette.sidebar)
            .stroke(Stroke::new(1.0, palette.border))
            .inner_margin(Margin::symmetric(12, 7));

        egui::Panel::top("top_toolbar")
            .frame(top_frame)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    paint_brand_mark(ui, 22.0);
                    ui.label(
                        RichText::new("SMEAGOL")
                            .color(palette.text_primary)
                            .strong()
                            .size(15.0),
                    );
                    badge_pill(ui, "LOCAL", SUCCESS_GREEN, palette.dark, 46.0);
                    ui.separator();

                    let new_btn = egui::Button::new(
                        RichText::new("+ Nova Req")
                            .color(Color32::WHITE)
                            .strong(),
                    )
                    .fill(ACCENT_ORANGE);
                    if ui.add(new_btn).clicked() {
                        self.tabs.push(WorkspaceTab::Request(RequestTab::from_request(
                            None,
                            ApiRequest::blank(),
                        )));
                        self.active_tab = self.tabs.len() - 1;
                        self.persist();
                    }
                    if ui
                        .button("Importar")
                        .on_hover_text("Importar OpenAPI YAML/JSON, Swagger, Postman ou cURL")
                        .clicked()
                    {
                        self.import_modal.open = true;
                        self.import_modal.mode = ImportMode::SpecOrCollection;
                        self.import_modal.status_msg = None;
                    }
                    if ui
                        .button("Exportar")
                        .on_hover_text(
                            "Exportar Coleção para OpenAPI YAML/JSON, Postman ou Smeagol",
                        )
                        .clicked()
                    {
                        self.export_modal.open = true;
                        self.export_modal.status_msg = None;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;

                        if icon_info_button(ui, palette)
                            .on_hover_text("Sobre o Smeagol e atalhos de teclado")
                            .clicked()
                        {
                            self.about_open = true;
                        }

                        let theme_tip = if self.workspace.dark_mode {
                            "Alternar para Tema Claro"
                        } else {
                            "Alternar para Tema Escuro"
                        };
                        if icon_theme_button(ui, self.workspace.dark_mode, palette)
                            .on_hover_text(theme_tip)
                            .clicked()
                        {
                            self.workspace.dark_mode = !self.workspace.dark_mode;
                            apply_theme(&ctx, self.workspace.dark_mode);
                            self.persist();
                        }

                        let split_tip = if self.horizontal_split {
                            "Alternar para visualização Empilhada"
                        } else {
                            "Alternar para visualização Lado a Lado"
                        };
                        if icon_split_button(ui, self.horizontal_split, palette)
                            .on_hover_text(split_tip)
                            .clicked()
                        {
                            self.horizontal_split = !self.horizontal_split;
                            self.persist();
                        }

                        ui.separator();

                        if icon_env_button(ui, palette)
                            .on_hover_text("Gerenciar Ambientes e Variáveis Globais")
                            .clicked()
                        {
                            self.env_modal.open = true;
                        }

                        let active_env_name = self
                            .workspace
                            .active_environment_id
                            .and_then(|id| self.workspace.environments.iter().find(|e| e.id == id))
                            .map(|e| e.name.as_str())
                            .unwrap_or("Sem Ambiente");

                        let prev_env = self.workspace.active_environment_id;
                        egui::ComboBox::from_id_salt("active_env_combo")
                            .width(165.0)
                            .selected_text(active_env_name)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.workspace.active_environment_id,
                                    None,
                                    "Sem Ambiente",
                                );
                                for env in &self.workspace.environments {
                                    ui.selectable_value(
                                        &mut self.workspace.active_environment_id,
                                        Some(env.id),
                                        &env.name,
                                    );
                                }
                            });
                        if self.workspace.active_environment_id != prev_env {
                            self.persist();
                        }
                    });
                });
            });

        // Bottom Status Bar
        let bottom_frame = Frame::new()
            .fill(palette.sidebar)
            .stroke(Stroke::new(1.0, palette.border))
            .inner_margin(Margin::symmetric(12, 4));

        egui::Panel::bottom("bottom_status_bar")
            .frame(bottom_frame)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some((msg, when)) = &self.toast {
                        if when.elapsed().as_secs() < 6 {
                            badge_pill(ui, "OK", SUCCESS_GREEN, palette.dark, 28.0);
                            ui.label(
                                RichText::new(msg)
                                    .color(palette.text_primary)
                                    .size(11.5),
                            );
                        } else {
                            self.toast = None;
                        }
                    } else {
                        ui.label(
                            RichText::new(format!(
                                "Workspace local: {}",
                                workspace_file_path().display()
                            ))
                            .size(11.0)
                            .color(palette.text_muted),
                        );
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(
                                "Ctrl+Enter Enviar   ·   Ctrl+S Salvar   ·   Ctrl+T Nova Aba",
                            )
                            .size(11.0)
                            .color(palette.text_muted),
                        );
                    });
                });
            });

        // Left Resizable Sidebar
        let active_req_id = match self.tabs.get(self.active_tab) {
            Some(WorkspaceTab::Request(r)) => Some(r.request.id),
            _ => None,
        };
        let active_col_tab_id = match self.tabs.get(self.active_tab) {
            Some(WorkspaceTab::Collection(c)) => Some(c.collection_id),
            _ => None,
        };

        let sidebar_frame = Frame::new()
            .fill(palette.sidebar)
            .stroke(Stroke::new(1.0, palette.border))
            .inner_margin(Margin::same(10));

        let sidebar_actions = egui::Panel::left("left_sidebar")
            .frame(sidebar_frame)
            .resizable(true)
            .default_size(285.0)
            .min_size(225.0)
            .max_size(460.0)
            .show(ui, |ui| {
                show_sidebar(
                    ui,
                    &mut self.sidebar_state,
                    &self.workspace.collections,
                    &self.workspace.history,
                    &self.workspace.cookies,
                    active_req_id,
                    active_col_tab_id,
                    palette,
                )
            })
            .inner;

        if !sidebar_actions.is_empty() {
            self.handle_sidebar_actions(sidebar_actions);
        }

        // Main Central Workspace
        let central_frame = Frame::new()
            .fill(palette.canvas)
            .inner_margin(Margin::symmetric(14, 10));

        egui::CentralPanel::default()
            .frame(central_frame)
            .show(ui, |ui| {
                // Single-row horizontally scrollable Postman-style Tab Bar
                let mut switch_to_idx: Option<usize> = None;
                let mut close_idx: Option<usize> = None;
                let mut new_tab_clicked = false;

                egui::ScrollArea::horizontal()
                    .id_salt("workspace_tabs_scroll")
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            for (idx, wtab) in self.tabs.iter().enumerate() {
                                let is_active = idx == self.active_tab;

                                let (badge_text, badge_color, raw_title) = match wtab {
                                    WorkspaceTab::Request(tab) => {
                                        let dirty_mark = if tab.dirty { " •" } else { "" };
                                        (
                                            tab.request.method.short_label().to_string(),
                                            method_color(&tab.request.method),
                                            format!("{}{dirty_mark}", tab.request.name),
                                        )
                                    }
                                    WorkspaceTab::Collection(ctab) => {
                                        let col_name = self
                                            .workspace
                                            .collections
                                            .iter()
                                            .find(|c| c.id == ctab.collection_id)
                                            .map(|c| c.name.clone())
                                            .unwrap_or_else(|| "Coleção".to_string());
                                        ("COL".to_string(), COLLECTION_BADGE_COLOR, col_name)
                                    }
                                };

                                let title = if raw_title.chars().count() > 24 {
                                    let truncated: String = raw_title.chars().take(23).collect();
                                    format!("{truncated}…")
                                } else {
                                    raw_title
                                };

                                let tab_frame = Frame::new()
                                    .fill(if is_active {
                                        palette.active_tab_bg
                                    } else {
                                        Color32::TRANSPARENT
                                    })
                                    .stroke(Stroke::new(
                                        1.0,
                                        if is_active {
                                            palette.border_strong
                                        } else {
                                            palette.border
                                        },
                                    ))
                                    .corner_radius(CornerRadius {
                                        nw: 6,
                                        ne: 6,
                                        sw: 2,
                                        se: 2,
                                    })
                                    .inner_margin(Margin::symmetric(8, 5));

                                let frame_resp = tab_frame.show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        ui.label(
                                            RichText::new(badge_text)
                                                .color(badge_color)
                                                .monospace()
                                                .strong()
                                                .size(10.5),
                                        );
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(title).size(12.0).color(
                                                        if is_active {
                                                            palette.text_primary
                                                        } else {
                                                            palette.text_muted
                                                        },
                                                    ),
                                                )
                                                .frame(false),
                                            )
                                            .clicked()
                                        {
                                            switch_to_idx = Some(idx);
                                        }
                                        if self.tabs.len() > 1
                                            && ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("×")
                                                            .size(13.0)
                                                            .color(palette.text_muted),
                                                    )
                                                    .frame(false),
                                                )
                                                .clicked()
                                        {
                                            close_idx = Some(idx);
                                        }
                                    });
                                });

                                // Crisp 2px top orange accent on active tab
                                if is_active {
                                    let r = frame_resp.response.rect;
                                    ui.painter().rect_filled(
                                        Rect::from_min_max(
                                            pos2(r.left() + 4.0, r.top()),
                                            pos2(r.right() - 4.0, r.top() + 2.2),
                                        ),
                                        CornerRadius::same(1),
                                        ACCENT_ORANGE,
                                    );
                                }
                            }

                            if ui
                                .add_sized(
                                    [28.0, 26.0],
                                    egui::Button::new(RichText::new("+").strong()),
                                )
                                .on_hover_text("Nova aba (Ctrl+T)")
                                .clicked()
                            {
                                new_tab_clicked = true;
                            }
                        });
                    });

                if let Some(idx) = switch_to_idx {
                    if self.active_tab != idx {
                        self.active_tab = idx;
                        self.persist();
                    }
                }
                if let Some(idx) = close_idx {
                    self.close_tab_at(idx);
                }
                if new_tab_clicked {
                    self.tabs.push(WorkspaceTab::Request(RequestTab::from_request(
                        None,
                        ApiRequest::blank(),
                    )));
                    self.active_tab = self.tabs.len() - 1;
                    self.persist();
                }

                ui.add_space(4.0);
                ui.separator();
                ui.add_space(8.0);

                // Active tab content
                let active_kind = self.tabs.get(self.active_tab).map(|t| match t {
                    WorkspaceTab::Request(r) => Ok(r.collection_id),
                    WorkspaceTab::Collection(c) => Err(c.collection_id),
                });

                match active_kind {
                    Some(Ok(active_col_id)) => {
                        let vars = self.variables_for(active_col_id);
                        let inherited_auth = self.inherited_auth_for(active_col_id);
                        let inherited_headers = self.inherited_headers_for(active_col_id);

                        let mut bar_action = RequestBarAction::None;
                        let mut ws_action = WsPanelAction::None;
                        let mut resp_toast: Option<String> = None;

                        if let Some(WorkspaceTab::Request(tab)) = self.tabs.get_mut(self.active_tab)
                        {
                            let is_loading = tab.in_flight.is_some();
                            let ws_connected =
                                tab.ws_handle.as_ref().map(|w| w.connected).unwrap_or(false);
                            let is_ws = tab.request.method.is_websocket();

                            if self.horizontal_split {
                                let total_rect = ui.available_rect_before_wrap();
                                let split_w = 10.0;
                                let usable_w = (total_rect.width() - split_w).max(400.0);
                                let left_w = (usable_w * self.split_fraction)
                                    .clamp(240.0, (usable_w - 240.0).max(240.0));

                                let left_rect = Rect::from_min_size(
                                    total_rect.min,
                                    vec2(left_w, total_rect.height()),
                                );
                                let split_rect = Rect::from_min_size(
                                    pos2(left_rect.right(), total_rect.top()),
                                    vec2(split_w, total_rect.height()),
                                );
                                let right_rect = Rect::from_min_max(
                                    pos2(split_rect.right(), total_rect.top()),
                                    total_rect.max,
                                );

                                // Reserve exact full area in parent UI
                                ui.allocate_rect(total_rect, egui::Sense::hover());

                                ui.scope_builder(
                                    egui::UiBuilder::new()
                                        .max_rect(left_rect)
                                        .layout(egui::Layout::top_down(egui::Align::Min)),
                                    |ui| {
                                        ui.set_clip_rect(left_rect);
                                        bar_action = show_request_panel(
                                            ui,
                                            &mut tab.request,
                                            &mut tab.custom_method_input,
                                            &mut tab.req_sub_tab,
                                            &mut tab.dirty,
                                            is_loading,
                                            ws_connected,
                                            palette,
                                            &vars,
                                        );
                                    },
                                );

                                ui.scope_builder(
                                    egui::UiBuilder::new()
                                        .max_rect(split_rect)
                                        .layout(egui::Layout::top_down(egui::Align::Center)),
                                    |ui| {
                                        splitter_handle(
                                            ui,
                                            "horiz_split",
                                            false,
                                            usable_w,
                                            &mut self.split_fraction,
                                            palette,
                                        );
                                    },
                                );

                                ui.scope_builder(
                                    egui::UiBuilder::new()
                                        .max_rect(right_rect)
                                        .layout(egui::Layout::top_down(egui::Align::Min)),
                                    |ui| {
                                        ui.set_clip_rect(right_rect);
                                        if is_ws {
                                            ws_action = show_websocket_panel(
                                                ui,
                                                ws_connected,
                                                &mut tab.ws_outgoing,
                                                &tab.ws_messages,
                                                palette,
                                            );
                                        } else {
                                            resp_toast = show_response_panel(
                                                ui,
                                                tab.response.as_ref(),
                                                tab.resp_json_doc.as_ref(),
                                                &mut tab.resp_collapsed_lines,
                                                tab.last_error.as_deref(),
                                                is_loading,
                                                &mut tab.resp_sub_tab,
                                                &mut tab.resp_pretty,
                                                &mut tab.resp_search,
                                                palette,
                                            );
                                        }
                                    },
                                );
                            } else {
                                let avail_h = ui.available_height();
                                let top_h = ((avail_h - 14.0) * self.split_fraction).max(170.0);

                                ui.allocate_ui_with_layout(
                                    vec2(ui.available_width(), top_h),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        bar_action = show_request_panel(
                                            ui,
                                            &mut tab.request,
                                            &mut tab.custom_method_input,
                                            &mut tab.req_sub_tab,
                                            &mut tab.dirty,
                                            is_loading,
                                            ws_connected,
                                            palette,
                                            &vars,
                                        );
                                    },
                                );

                                splitter_handle(
                                    ui,
                                    "vert_split",
                                    true,
                                    avail_h,
                                    &mut self.split_fraction,
                                    palette,
                                );

                                if is_ws {
                                    ws_action = show_websocket_panel(
                                        ui,
                                        ws_connected,
                                        &mut tab.ws_outgoing,
                                        &tab.ws_messages,
                                        palette,
                                    );
                                } else {
                                    resp_toast = show_response_panel(
                                        ui,
                                        tab.response.as_ref(),
                                        tab.resp_json_doc.as_ref(),
                                        &mut tab.resp_collapsed_lines,
                                        tab.last_error.as_deref(),
                                        is_loading,
                                        &mut tab.resp_sub_tab,
                                        &mut tab.resp_pretty,
                                        &mut tab.resp_search,
                                        palette,
                                    );
                                }
                            }

                            match ws_action {
                                WsPanelAction::SendMessage => {
                                    if let Some(ws) = &tab.ws_handle {
                                        let msg = interpolate(&tab.ws_outgoing, &vars);
                                        let _ = ws.cmd_tx.send(WsCommand::SendText(msg));
                                        tab.ws_outgoing.clear();
                                    }
                                }
                                WsPanelAction::ClearLog => {
                                    tab.ws_messages.clear();
                                }
                                WsPanelAction::None => {}
                            }
                        }

                        if let Some(t) = resp_toast {
                            self.set_toast(t);
                        }

                        match bar_action {
                            RequestBarAction::Send => self.send_active_request(&ctx),
                            RequestBarAction::Cancel => self.cancel_active_request(),
                            RequestBarAction::Save => self.save_active_tab(),
                            RequestBarAction::ShowCurl => {
                                if let Some(WorkspaceTab::Request(tab)) =
                                    self.tabs.get(self.active_tab)
                                {
                                    self.curl_modal.command = export_curl(
                                        &tab.request,
                                        &vars,
                                        &inherited_auth,
                                        &inherited_headers,
                                    );
                                    self.curl_modal.open = true;
                                }
                            }
                            RequestBarAction::OpenLoadTest => {
                                if let Some(WorkspaceTab::Request(tab)) =
                                    self.tabs.get(self.active_tab)
                                {
                                    let resolved = interpolate(tab.request.url.trim(), &vars);
                                    self.load_test_modal.target_label = format!(
                                        "{} {}",
                                        tab.request.method.as_str(),
                                        if resolved.is_empty() {
                                            "(URL vazia)".to_string()
                                        } else {
                                            resolved
                                        }
                                    );
                                    self.load_test_modal.error = None;
                                    self.load_test_modal.open = true;
                                }
                            }
                            RequestBarAction::WsConnect => self.connect_active_websocket(&ctx),
                            RequestBarAction::WsDisconnect => self.disconnect_active_websocket(),
                            RequestBarAction::None => {}
                        }
                    }
                    Some(Err(col_id)) => {
                        let mut col_changed = false;
                        let mut col_action = CollectionPanelAction::None;

                        if let Some(WorkspaceTab::Collection(ctab)) =
                            self.tabs.get_mut(self.active_tab)
                        {
                            if let Some(col) = self
                                .workspace
                                .collections
                                .iter_mut()
                                .find(|c| c.id == col_id)
                            {
                                let (ch, act) =
                                    show_collection_panel(ui, col, &mut ctab.sub_tab, palette);
                                col_changed = ch;
                                col_action = act;
                            } else {
                                ui.label(
                                    RichText::new("Esta coleção não existe mais.")
                                        .color(palette.text_muted),
                                );
                            }
                        }

                        match col_action {
                            CollectionPanelAction::Save => {
                                self.save_active_tab();
                            }
                            CollectionPanelAction::NewRequest => {
                                let req = ApiRequest::blank();
                                if let Some(col) = self
                                    .workspace
                                    .collections
                                    .iter_mut()
                                    .find(|c| c.id == col_id)
                                {
                                    col.requests.push(req.clone());
                                    col_changed = true;
                                }
                                self.open_or_focus_request(Some(col_id), req);
                            }
                            CollectionPanelAction::Export => {
                                self.export_modal.collection_id = Some(col_id);
                                self.export_modal.format = ExportFormat::OpenApiYaml;
                                self.export_modal.status_msg = None;
                                self.export_modal.open = true;
                            }
                            CollectionPanelAction::ApplyInheritAuthToAll => {
                                if let Some(col) = self
                                    .workspace
                                    .collections
                                    .iter_mut()
                                    .find(|c| c.id == col_id)
                                {
                                    set_inherit_auth_on_all_requests(col);
                                    col_changed = true;
                                }
                                for wtab in &mut self.tabs {
                                    if let WorkspaceTab::Request(rtab) = wtab {
                                        if rtab.collection_id == Some(col_id) {
                                            rtab.request.auth = AuthConfig::Inherit;
                                        }
                                    }
                                }
                                self.set_toast(
                                    "Autenticação herdada aplicada em todas as requisições da coleção!",
                                );
                            }
                            CollectionPanelAction::None => {}
                        }

                        if col_changed {
                            let has_dups = self
                                .workspace
                                .collections
                                .iter()
                                .find(|c| c.id == col_id)
                                .map(|c| c.has_duplicate_variables())
                                .unwrap_or(false);
                            if !has_dups {
                                self.persist();
                            }
                        }
                    }
                    None => {}
                }
            });

        // Modals
        match show_import_modal(&ctx, &mut self.import_modal, palette) {
            ImportModalResult::ImportedCollection(col, msg) => {
                collapse_collection_tree(&ctx, &col);
                self.workspace.collections.push(col);
                self.persist();
                self.set_toast(msg);
            }
            ImportModalResult::ImportedCurl(req) => {
                self.tabs
                    .push(WorkspaceTab::Request(RequestTab::from_request(None, req)));
                self.active_tab = self.tabs.len() - 1;
                self.persist();
                self.set_toast("Comando cURL importado para nova aba!");
            }
            ImportModalResult::None => {}
        }

        if let Some(toast) = show_export_modal(
            &ctx,
            &mut self.export_modal,
            &self.workspace.collections,
            palette,
        ) {
            self.set_toast(toast);
        }

        if show_environments_modal(
            &ctx,
            &mut self.env_modal,
            &mut self.workspace.environments,
            &mut self.workspace.active_environment_id,
            &mut self.workspace.globals,
            palette,
        ) {
            self.persist();
        }

        if let Some(toast) = show_curl_modal(&ctx, &mut self.curl_modal, palette) {
            self.set_toast(toast);
        }

        show_about_modal(&ctx, &mut self.about_open, palette);

        match show_load_test_modal(&ctx, &mut self.load_test_modal, palette) {
            LoadTestModalAction::Start => {
                if let Some(WorkspaceTab::Request(tab)) = self.tabs.get(self.active_tab) {
                    let req = tab.request.clone();
                    let col_id = tab.collection_id;
                    let exec_ctx = RequestExecutionContext {
                        variables: self.variables_for(col_id),
                        inherited_auth: self.inherited_auth_for(col_id),
                        inherited_headers: self.inherited_headers_for(col_id),
                        cookies: self.workspace.cookies.clone(),
                    };
                    let cfg = LoadTestConfig {
                        total_requests: self.load_test_modal.total_requests,
                        concurrency: self.load_test_modal.concurrency,
                    };
                    let cancel_flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                    let (tx, rx) = mpsc::channel();
                    let repaint_ctx = ctx.clone();

                    self.load_test_modal.running = true;
                    self.load_test_modal.progress = None;
                    self.load_test_modal.report = None;
                    self.load_test_modal.error = None;
                    self.load_test_modal.cancel_flag = Some(cancel_flag.clone());
                    self.load_test_modal.event_rx = Some(rx);

                    self.runtime.spawn(async move {
                        if let Err(err) = run_load_test(
                            req,
                            exec_ctx,
                            cfg,
                            cancel_flag,
                            Some(tx.clone()),
                            Some(repaint_ctx.clone()),
                        )
                        .await
                        {
                            let _ = tx.send(LoadTestEvent::Failed(err));
                            repaint_ctx.request_repaint();
                        }
                    });
                } else {
                    self.load_test_modal.error =
                        Some("Abra uma aba de requisição HTTP para rodar o teste de carga.".to_string());
                }
            }
            LoadTestModalAction::Cancel => {
                self.set_toast("Cancelando teste de carga...");
            }
            LoadTestModalAction::None => {}
        }

        match show_save_to_collection_modal(
            &ctx,
            &mut self.save_modal,
            &self.workspace.collections,
            palette,
        ) {
            SaveTargetAction::SaveToExisting(col_id) => {
                if let Some(WorkspaceTab::Request(tab)) = self.tabs.get_mut(self.active_tab) {
                    tab.collection_id = Some(col_id);
                    if let Some(col) = self.workspace.collections.iter_mut().find(|c| c.id == col_id)
                    {
                        col.requests.push(tab.request.clone());
                        tab.dirty = false;
                    }
                }
                self.persist();
                self.set_toast("Requisição salva na coleção!");
            }
            SaveTargetAction::CreateAndSave(name) => {
                let mut col = Collection::new(name);
                let col_id = col.id;
                if let Some(WorkspaceTab::Request(tab)) = self.tabs.get_mut(self.active_tab) {
                    tab.collection_id = Some(col_id);
                    col.requests.push(tab.request.clone());
                    tab.dirty = false;
                }
                self.workspace.collections.push(col);
                self.persist();
                self.set_toast("Nova coleção criada e requisição salva!");
            }
            SaveTargetAction::None => {}
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.persist();
    }
}
