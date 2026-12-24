pub mod collection_panel;
pub mod example_panel;
pub mod load_test_modal;
pub mod modals;
pub mod request_panel;
pub mod response_panel;
pub mod right_panel;
pub mod sidebar;
pub mod text_context_menu;
pub mod theme;
pub mod websocket_panel;
pub mod widgets;

use crate::http_client::{RequestExecutionContext, execute_http_request};
use crate::i18n::{is_pt, set_active_language, tr};
use crate::json_viewer::JsonTreeDoc;
use crate::load_test::{LoadTestConfig, LoadTestEvent, run_load_test};
use crate::models::{
    ApiRequest, ApiResponse, AuthConfig, BodyMode, Collection, Folder, HistoryEntry, HttpMethod,
    KeyValue, RawContentType, SavedExample, SavedTab, WorkspaceData, WsMessage,
};
use crate::storage::{load_workspace, save_workspace, workspace_file_path};
use crate::ui::collection_panel::{
    COLLECTION_BADGE_COLOR, CollectionPanelAction, CollectionSubTab,
    set_inherit_auth_on_all_requests, show_collection_panel,
};
use crate::ui::example_panel::{ExamplePanelAction, ExamplePanelViewState, show_example_panel};
use crate::ui::load_test_modal::{LoadTestModalAction, LoadTestModalState, show_load_test_modal};
use crate::ui::modals::{
    EnvModalState, ExportModalState, ImportModalResult, ImportModalState, ImportMode,
    SaveTargetAction, SaveToCollectionModalState, show_about_modal, show_environments_modal,
    show_export_modal, show_import_modal, show_save_to_collection_modal, show_settings_modal,
};
use crate::ui::request_panel::{
    BreadcrumbSegment, RequestBarAction, RequestSubTab, show_request_panel,
};
use crate::ui::response_panel::{ResponsePanelAction, ResponseSubTab, show_response_panel};
use crate::ui::right_panel::{
    RightDrawerTab, RightPanelAction, RightPanelState, show_right_drawer, show_right_rail,
};
use crate::ui::sidebar::{
    SidebarAction, SidebarState, SidebarTab, collapse_collection_tree, expand_collection_path,
    expand_request_tree, show_sidebar,
};
use crate::ui::theme::{
    ACCENT_ORANGE, INFO_BLUE, Palette, SUCCESS_GREEN, apply_theme, method_color, status_color,
};
use crate::ui::websocket_panel::{WsPanelAction, show_websocket_panel};
use crate::ui::widgets::{
    badge_pill, icon_env_button, icon_info_button, icon_settings_button, icon_split_button,
    icon_theme_button, paint_brand_mark, splitter_handle,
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
    viewing_example_id: Option<Uuid>,
    viewing_example_name: Option<String>,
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
            viewing_example_id: None,
            viewing_example_name: None,
            last_error: None,
            in_flight: None,
            ws_handle: None,
            ws_messages: Vec::new(),
            ws_outgoing: String::new(),
        }
    }

    fn load_example_preview(&mut self, ex: &SavedExample) {
        let headers: Vec<(String, String)> = ex
            .response_headers
            .iter()
            .map(|h| (h.key.clone(), h.value.clone()))
            .collect();
        let content_type = headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
            .map(|(_, v)| v.clone())
            .unwrap_or_else(|| match ex.preview_language.to_ascii_lowercase().as_str() {
                "json" => "application/json".to_string(),
                "xml" => "application/xml".to_string(),
                "html" => "text/html".to_string(),
                _ => "text/plain".to_string(),
            });
        let body_bytes = ex.response_body.as_bytes().to_vec();
        let size_bytes = body_bytes.len();
        let resp = ApiResponse {
            status: ex.status_code.unwrap_or(0),
            status_text: ex.status_text.clone(),
            duration_ms: 0,
            size_bytes,
            headers,
            cookies: Vec::new(),
            body_bytes,
            body_text: ex.response_body.clone(),
            content_type,
            final_url: ex.request_url.clone(),
            http_version: "Exemplo".to_string(),
            assertion_results: Vec::new(),
            timestamp: Utc::now(),
        };
        self.resp_json_doc = JsonTreeDoc::parse(&resp.body_text);
        self.resp_collapsed_lines.clear();
        self.response = Some(resp);
        self.viewing_example_id = Some(ex.id);
        self.viewing_example_name = Some(ex.name.clone());
        self.last_error = None;
        self.resp_sub_tab = ResponseSubTab::Body;
    }

    fn clear_example_preview(&mut self) {
        if self.viewing_example_id.is_some() {
            self.viewing_example_id = None;
            self.viewing_example_name = None;
            self.response = None;
            self.resp_json_doc = None;
            self.resp_collapsed_lines.clear();
        }
    }
}

struct CollectionTab {
    collection_id: Uuid,
    sub_tab: CollectionSubTab,
    /// Unsaved edits of the collection settings (name, auth, headers, variables...).
    /// Applied to the workspace (and the sidebar) only on Save / Ctrl+S.
    /// Its `folders` / `requests` are always empty outside of rendering.
    draft: Option<Collection>,
    dirty: bool,
}

/// Copy of a collection's settings without its folders/requests (cheap to clone).
fn collection_settings_draft(col: &Collection) -> Collection {
    Collection {
        id: col.id,
        name: col.name.clone(),
        description: col.description.clone(),
        base_url: col.base_url.clone(),
        auth: col.auth.clone(),
        headers: col.headers.clone(),
        variables: col.variables.clone(),
        folders: Vec::new(),
        requests: Vec::new(),
    }
}

/// Writes the settings of `draft` into `col`, keeping `col`'s folders and requests.
fn apply_collection_settings(col: &mut Collection, draft: &Collection) {
    col.name = draft.name.clone();
    col.description = draft.description.clone();
    col.base_url = draft.base_url.clone();
    col.auth = draft.auth.clone();
    col.headers = draft.headers.clone();
    col.variables = draft.variables.clone();
}

struct ExampleTab {
    collection_id: Option<Uuid>,
    request_id: Uuid,
    request_name: String,
    example: SavedExample,
    view: ExamplePanelViewState,
    dirty: bool,
}

impl ExampleTab {
    fn new(
        collection_id: Option<Uuid>,
        request_id: Uuid,
        request_name: String,
        example: SavedExample,
    ) -> Self {
        let view = ExamplePanelViewState::from_example(&example);
        Self {
            collection_id,
            request_id,
            request_name,
            example,
            view,
            dirty: false,
        }
    }
}

enum WorkspaceTab {
    Request(RequestTab),
    Collection(CollectionTab),
    Example(ExampleTab),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TabCloseCommand {
    This,
    Others,
    Left,
    Right,
    All,
}

enum ActiveTabKind {
    Request(Option<Uuid>),
    Collection(Uuid),
    Example {
        collection_id: Option<Uuid>,
        request_id: Uuid,
    },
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
    right_panel: RightPanelState,
    import_modal: ImportModalState,
    export_modal: ExportModalState,
    env_modal: EnvModalState,
    save_modal: SaveToCollectionModalState,
    load_test_modal: LoadTestModalState,
    settings_open: bool,
    about_open: bool,
    toast: Option<(String, Instant)>,
    text_context_menu: crate::ui::text_context_menu::TextContextMenu,
}

impl SmeagolApp {
    pub fn new(runtime: tokio::runtime::Runtime) -> Self {
        let workspace = load_workspace();
        set_active_language(workspace.language.resolve());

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
                            draft: None,
                            dirty: false,
                        }));
                    }
                }
                SavedTab::Example {
                    collection_id,
                    request_id,
                    example_id,
                } => {
                    if let Some(cid) = collection_id {
                        if let Some(col) = workspace.collections.iter().find(|c| c.id == *cid) {
                            if let Some(req) = col.find_request(*request_id) {
                                if let Some(ex) = req.examples.iter().find(|e| e.id == *example_id)
                                {
                                    tabs.push(WorkspaceTab::Example(ExampleTab::new(
                                        Some(*cid),
                                        req.id,
                                        req.name.clone(),
                                        ex.clone(),
                                    )));
                                }
                            }
                        }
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
                        draft: None,
                        dirty: false,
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
            right_panel: RightPanelState::default(),
            import_modal: ImportModalState::default(),
            export_modal: ExportModalState::default(),
            env_modal: EnvModalState::default(),
            save_modal: SaveToCollectionModalState::default(),
            load_test_modal: LoadTestModalState::default(),
            settings_open: false,
            about_open: false,
            toast: None,
            text_context_menu: Default::default(),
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
            WorkspaceTab::Example(e) => SavedTab::Example {
                collection_id: e.collection_id,
                request_id: e.request_id,
                example_id: e.example.id,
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
            self.set_toast(format!(
                "{}: {e}",
                tr("Local save warning", "Aviso ao salvar localmente")
            ));
        }
    }

    fn close_tab_at(&mut self, idx: usize) {
        if idx >= self.tabs.len() {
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
        if self.tabs.is_empty() {
            self.tabs
                .push(WorkspaceTab::Request(RequestTab::from_request(
                    None,
                    ApiRequest::blank(),
                )));
            self.active_tab = 0;
        } else if self.active_tab >= self.tabs.len() {
            self.active_tab = self.tabs.len().saturating_sub(1);
        } else if idx < self.active_tab {
            self.active_tab = self.active_tab.saturating_sub(1);
        }
        self.persist();
    }

    /// Bulk tab closing from the tab context menu, relative to the tab at `idx`.
    fn close_tabs(&mut self, idx: usize, cmd: TabCloseCommand) {
        let len = self.tabs.len();
        if idx >= len {
            return;
        }
        let to_close: Vec<usize> = (0..len)
            .filter(|&i| match cmd {
                TabCloseCommand::This => i == idx,
                TabCloseCommand::Others => i != idx,
                TabCloseCommand::Left => i < idx,
                TabCloseCommand::Right => i > idx,
                TabCloseCommand::All => true,
            })
            .collect();
        if to_close.is_empty() {
            return;
        }
        let active_closed = to_close.contains(&self.active_tab);
        let clicked_survives = !to_close.contains(&idx);
        let shift = |i: usize| i - to_close.iter().filter(|&&c| c < i).count();
        let new_active = if !active_closed {
            Some(shift(self.active_tab))
        } else if clicked_survives {
            Some(shift(idx))
        } else {
            None
        };
        // Close from the end so earlier indices stay valid.
        for &i in to_close.iter().rev() {
            self.close_tab_at(i);
        }
        if let Some(a) = new_active {
            if a < self.tabs.len() {
                self.active_tab = a;
                self.persist();
            }
        }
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
            SavedTab::Example {
                collection_id,
                request_id,
                example_id,
            } => {
                if let Some(cid) = collection_id {
                    if let Some((req_name, ex)) = self
                        .workspace
                        .collections
                        .iter()
                        .find(|c| c.id == cid)
                        .and_then(|c| c.find_request(request_id))
                        .and_then(|r| {
                            r.examples
                                .iter()
                                .find(|e| e.id == example_id)
                                .map(|ex| (r.name.clone(), ex.clone()))
                        })
                    {
                        self.open_or_focus_example(Some(cid), request_id, req_name, ex);
                    }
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
                            Err(tr(
                                "Request cancelled or terminated unexpectedly.",
                                "Requisição cancelada ou encerrada inesperadamente.",
                            )
                            .to_string()),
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
                        tab.viewing_example_id = None;
                        tab.viewing_example_name = None;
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
                            const MAX_WS_MESSAGES: usize = 2000;
                            tab.ws_messages.push(msg);
                            if tab.ws_messages.len() > MAX_WS_MESSAGES {
                                let drain = tab.ws_messages.len() - MAX_WS_MESSAGES;
                                tab.ws_messages.drain(0..drain);
                            }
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
            tab.viewing_example_id = None;
            tab.viewing_example_name = None;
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
                tab.last_error = Some(
                    tr(
                        "Request cancelled by user.",
                        "Requisição cancelada pelo usuário.",
                    )
                    .to_string(),
                );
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
            let draft = match self.tabs.get(self.active_tab) {
                Some(WorkspaceTab::Collection(ctab)) => ctab.draft.clone(),
                _ => None,
            };
            let has_dups = match &draft {
                Some(d) => d.has_duplicate_variables(),
                None => self
                    .workspace
                    .collections
                    .iter()
                    .find(|c| c.id == col_id)
                    .map(|c| c.has_duplicate_variables())
                    .unwrap_or(false),
            };
            if has_dups {
                self.set_toast(tr(
                    "Cannot save: there are active duplicate variables in this collection.",
                    "Não é possível salvar: existem variáveis duplicadas ativas na coleção.",
                ));
                return;
            }
            if let Some(d) = &draft {
                if let Some(col) = self
                    .workspace
                    .collections
                    .iter_mut()
                    .find(|c| c.id == col_id)
                {
                    apply_collection_settings(col, d);
                }
            }
            if let Some(WorkspaceTab::Collection(ctab)) = self.tabs.get_mut(self.active_tab) {
                ctab.dirty = false;
            }
            self.persist();
            self.set_toast(tr(
                "Collection settings saved!",
                "Configurações da coleção salvas!",
            ));
            return;
        }

        if let Some(WorkspaceTab::Example(_)) = self.tabs.get(self.active_tab) {
            self.save_example_tab(self.active_tab);
            return;
        }

        if let Some(WorkspaceTab::Request(tab)) = self.tabs.get_mut(self.active_tab) {
            if let Some(col_id) = tab.collection_id {
                if let Some(col) = self
                    .workspace
                    .collections
                    .iter_mut()
                    .find(|c| c.id == col_id)
                {
                    if !col.update_request(&tab.request) {
                        col.requests.push(tab.request.clone());
                    }
                    tab.dirty = false;
                    let name = tab.request.name.clone();
                    self.persist();
                    self.set_toast(if is_pt() {
                        format!("Requisição '{name}' salva!")
                    } else {
                        format!("Request '{name}' saved!")
                    });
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
        if let Some(idx) = self.tabs.iter().position(
            |t| matches!(t, WorkspaceTab::Collection(c) if c.collection_id == collection_id),
        ) {
            if self.active_tab != idx {
                self.active_tab = idx;
                self.persist();
            }
            return;
        }
        self.tabs.push(WorkspaceTab::Collection(CollectionTab {
            collection_id,
            sub_tab: CollectionSubTab::Overview,
            draft: None,
            dirty: false,
        }));
        self.active_tab = self.tabs.len() - 1;
        self.persist();
    }

    fn open_or_focus_example(
        &mut self,
        collection_id: Option<Uuid>,
        request_id: Uuid,
        request_name: String,
        example: SavedExample,
    ) {
        if let Some(idx) = self.tabs.iter().position(|t| {
            matches!(
                t,
                WorkspaceTab::Example(e)
                    if e.example.id == example.id && e.request_id == request_id
            )
        }) {
            if self.active_tab != idx {
                self.active_tab = idx;
                self.persist();
            }
            return;
        }
        self.tabs.push(WorkspaceTab::Example(ExampleTab::new(
            collection_id,
            request_id,
            request_name,
            example,
        )));
        self.active_tab = self.tabs.len() - 1;
        self.persist();
    }

    fn save_example_tab(&mut self, tab_idx: usize) {
        let Some(WorkspaceTab::Example(etab)) = self.tabs.get(tab_idx) else {
            return;
        };
        let col_id = etab.collection_id;
        let req_id = etab.request_id;
        let updated_ex = etab.example.clone();

        if let Some(cid) = col_id {
            if let Some(col) = self.workspace.collections.iter_mut().find(|c| c.id == cid) {
                if let Some(mut req) = col.find_request(req_id).cloned() {
                    if let Some(slot) = req.examples.iter_mut().find(|e| e.id == updated_ex.id) {
                        *slot = updated_ex.clone();
                    } else {
                        req.examples.push(updated_ex.clone());
                    }
                    col.update_request(&req);
                }
            }
        }

        // Keep any open RequestTab for this request synchronized
        for wtab in &mut self.tabs {
            if let WorkspaceTab::Request(rtab) = wtab {
                if rtab.request.id == req_id {
                    if let Some(slot) = rtab
                        .request
                        .examples
                        .iter_mut()
                        .find(|e| e.id == updated_ex.id)
                    {
                        *slot = updated_ex.clone();
                    } else {
                        rtab.request.examples.push(updated_ex.clone());
                    }
                    if rtab.viewing_example_id == Some(updated_ex.id) {
                        rtab.load_example_preview(&updated_ex);
                    }
                }
            }
        }

        if let Some(WorkspaceTab::Example(etab)) = self.tabs.get_mut(tab_idx) {
            etab.dirty = false;
        }
        let ex_name = updated_ex.name;
        self.persist();
        self.set_toast(if is_pt() {
            format!("Exemplo '{ex_name}' salvo!")
        } else {
            format!("Example '{ex_name}' saved!")
        });
    }

    fn delete_example_everywhere(
        &mut self,
        collection_id: Option<Uuid>,
        request_id: Uuid,
        example_id: Uuid,
    ) {
        if let Some(cid) = collection_id {
            if let Some(col) = self.workspace.collections.iter_mut().find(|c| c.id == cid) {
                if let Some(mut req) = col.find_request(request_id).cloned() {
                    req.examples.retain(|e| e.id != example_id);
                    col.update_request(&req);
                }
            }
        }

        for wtab in &mut self.tabs {
            if let WorkspaceTab::Request(rtab) = wtab {
                if rtab.request.id == request_id {
                    rtab.request.examples.retain(|e| e.id != example_id);
                    if rtab.viewing_example_id == Some(example_id) {
                        rtab.clear_example_preview();
                    }
                }
            }
        }

        self.tabs.retain(|t| {
            !matches!(
                t,
                WorkspaceTab::Example(e) if e.request_id == request_id && e.example.id == example_id
            )
        });
        if self.tabs.is_empty() {
            self.tabs
                .push(WorkspaceTab::Request(RequestTab::from_request(
                    None,
                    ApiRequest::blank(),
                )));
            self.active_tab = 0;
        } else if self.active_tab >= self.tabs.len() {
            self.active_tab = self.tabs.len() - 1;
        }
        self.persist();
        self.set_toast(tr("Example removed.", "Exemplo removido."));
    }

    fn save_live_response_as_example(&mut self, ctx: &egui::Context) {
        let Some(WorkspaceTab::Request(tab)) = self.tabs.get(self.active_tab) else {
            return;
        };
        let Some(resp) = tab.response.as_ref() else {
            return;
        };
        let col_id = tab.collection_id;
        let req_id = tab.request.id;
        let req_name = tab.request.name.clone();
        let ex = SavedExample::from_live_response(&tab.request, resp);
        let ex_id = ex.id;

        if let Some(WorkspaceTab::Request(tab)) = self.tabs.get_mut(self.active_tab) {
            tab.request.examples.push(ex.clone());
            if col_id.is_none() {
                tab.dirty = true;
            }
        }

        if let Some(cid) = col_id {
            let mut folder_ids = Vec::new();
            if let Some(col) = self.workspace.collections.iter_mut().find(|c| c.id == cid) {
                if let Some(folders) = col.find_request_folder_path(req_id) {
                    folder_ids = folders.into_iter().map(|(fid, _)| fid).collect();
                }
                if let Some(mut saved_req) = col.find_request(req_id).cloned() {
                    saved_req.examples.push(ex.clone());
                    col.update_request(&saved_req);
                }
            }
            self.sidebar_state.active_tab = SidebarTab::Collections;
            expand_collection_path(ctx, cid, &folder_ids);
            expand_request_tree(ctx, req_id);
        }

        self.right_panel.expanded_examples.insert(ex_id);
        self.open_or_focus_example(col_id, req_id, req_name, ex);
        self.set_toast(tr(
            "Response saved as example (e.g.)! You can rename or edit the output.",
            "Resposta salva como exemplo (e.g.)! Você pode renomear ou editar o output.",
        ));
    }

    /// Moves an endpoint to another folder / collection root (drag & drop in the sidebar).
    /// Open tabs follow the endpoint when it changes collection.
    fn move_request(
        &mut self,
        ctx: &egui::Context,
        from_collection_id: Uuid,
        request_id: Uuid,
        to_collection_id: Uuid,
        to_folder_id: Option<Uuid>,
        after_request_id: Option<Uuid>,
    ) -> bool {
        // Refuse unknown destinations before touching the source.
        let dest_ok = self
            .workspace
            .collections
            .iter_mut()
            .find(|c| c.id == to_collection_id)
            .is_some_and(|c| to_folder_id.is_none_or(|fid| c.find_folder_mut(fid).is_some()));
        if !dest_ok {
            return false;
        }
        let Some(req) = self
            .workspace
            .collections
            .iter_mut()
            .find(|c| c.id == from_collection_id)
            .and_then(|c| c.take_request(request_id))
        else {
            return false;
        };
        let Some(dest) = self
            .workspace
            .collections
            .iter_mut()
            .find(|c| c.id == to_collection_id)
        else {
            return false;
        };
        if dest
            .insert_request(to_folder_id, req, after_request_id)
            .is_some()
        {
            return false;
        }
        if let Some(path) = dest.find_request_folder_path(request_id) {
            let ids: Vec<Uuid> = path.iter().map(|(id, _)| *id).collect();
            expand_collection_path(ctx, to_collection_id, &ids);
        }

        if from_collection_id != to_collection_id {
            for tab in &mut self.tabs {
                match tab {
                    WorkspaceTab::Request(r) if r.request.id == request_id => {
                        r.collection_id = Some(to_collection_id);
                    }
                    WorkspaceTab::Example(e) if e.request_id == request_id => {
                        e.collection_id = Some(to_collection_id);
                    }
                    _ => {}
                }
            }
            let st = &mut self.sidebar_state;
            for key in st
                .selected_requests
                .iter_mut()
                .chain(st.copied_requests.iter_mut())
                .chain(st.selection_anchor.iter_mut())
            {
                if *key == (from_collection_id, request_id) {
                    *key = (to_collection_id, request_id);
                }
            }
        }
        true
    }

    fn handle_sidebar_actions(&mut self, ctx: &egui::Context, actions: Vec<SidebarAction>) {
        let mut changed = false;
        // Copies created in this batch become the new sidebar selection.
        let mut duplicated: Vec<(Uuid, Uuid)> = Vec::new();
        for action in actions {
            match action {
                SidebarAction::OpenRequest {
                    collection_id,
                    request,
                } => {
                    self.open_or_focus_request(Some(collection_id), request);
                }
                SidebarAction::OpenExample {
                    collection_id,
                    request,
                    example_id,
                } => {
                    if let Some(ex) = request
                        .examples
                        .iter()
                        .find(|e| e.id == example_id)
                        .cloned()
                    {
                        self.open_or_focus_example(
                            Some(collection_id),
                            request.id,
                            request.name,
                            ex,
                        );
                    }
                }
                SidebarAction::AddBlankExample {
                    collection_id,
                    request_id,
                } => {
                    let mut created: Option<(String, SavedExample)> = None;
                    if let Some(col) = self
                        .workspace
                        .collections
                        .iter_mut()
                        .find(|c| c.id == collection_id)
                    {
                        if let Some(mut req) = col.find_request(request_id).cloned() {
                            let ex = SavedExample::blank_for(&req);
                            req.examples.push(ex.clone());
                            col.update_request(&req);
                            created = Some((req.name, ex));
                        }
                    }
                    if let Some((req_name, ex)) = created {
                        for wtab in &mut self.tabs {
                            if let WorkspaceTab::Request(rtab) = wtab {
                                if rtab.request.id == request_id {
                                    rtab.request.examples.push(ex.clone());
                                }
                            }
                        }
                        expand_request_tree(ctx, request_id);
                        self.open_or_focus_example(Some(collection_id), request_id, req_name, ex);
                        self.set_toast(tr(
                            "New example added to request!",
                            "Novo exemplo adicionado à requisição!",
                        ));
                        changed = true;
                    }
                }
                SidebarAction::DuplicateExample {
                    collection_id,
                    request_id,
                    example_id,
                } => {
                    let mut dup: Option<(String, SavedExample)> = None;
                    if let Some(col) = self
                        .workspace
                        .collections
                        .iter_mut()
                        .find(|c| c.id == collection_id)
                    {
                        if let Some(mut req) = col.find_request(request_id).cloned() {
                            if let Some(orig) = req.examples.iter().find(|e| e.id == example_id) {
                                let mut copy = orig.clone();
                                copy.id = Uuid::new_v4();
                                copy.name = format!("{} ({})", copy.name, tr("copy", "cópia"));
                                req.examples.push(copy.clone());
                                col.update_request(&req);
                                dup = Some((req.name, copy));
                            }
                        }
                    }
                    if let Some((req_name, copy)) = dup {
                        for wtab in &mut self.tabs {
                            if let WorkspaceTab::Request(rtab) = wtab {
                                if rtab.request.id == request_id {
                                    rtab.request.examples.push(copy.clone());
                                }
                            }
                        }
                        expand_request_tree(ctx, request_id);
                        self.open_or_focus_example(Some(collection_id), request_id, req_name, copy);
                        self.set_toast(tr("Example duplicated!", "Exemplo duplicado!"));
                        changed = true;
                    }
                }
                SidebarAction::DeleteExample {
                    collection_id,
                    request_id,
                    example_id,
                } => {
                    self.delete_example_everywhere(Some(collection_id), request_id, example_id);
                }
                SidebarAction::NewCollection(name) => {
                    let col = Collection::new(name.clone());
                    let col_id = col.id;
                    self.workspace.collections.push(col);
                    self.open_or_focus_collection(col_id);
                    self.set_toast(if is_pt() {
                        format!("Coleção '{name}' criada.")
                    } else {
                        format!("Collection '{name}' created.")
                    });
                    changed = true;
                }
                SidebarAction::DeleteCollection(id) => {
                    self.workspace.collections.retain(|c| c.id != id);
                    self.tabs.retain(
                        |t| !matches!(t, WorkspaceTab::Collection(c) if c.collection_id == id),
                    );
                    for wtab in &mut self.tabs {
                        if let WorkspaceTab::Request(tab) = wtab {
                            if tab.collection_id == Some(id) {
                                tab.collection_id = None;
                            }
                        }
                    }
                    if self.tabs.is_empty() {
                        self.tabs
                            .push(WorkspaceTab::Request(RequestTab::from_request(
                                None,
                                ApiRequest::blank(),
                            )));
                    }
                    if self.active_tab >= self.tabs.len() {
                        self.active_tab = self.tabs.len() - 1;
                    }
                    self.set_toast(tr("Collection deleted.", "Coleção removida."));
                    changed = true;
                }
                SidebarAction::EditCollectionSettings(id) => {
                    self.open_or_focus_collection(id);
                }
                SidebarAction::ExportCollection(id) => {
                    self.export_modal
                        .open_for(Some(id), &self.workspace.collections);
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
                        col.delete_folder(folder_id);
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
                        if let Some(folder) = col.find_folder_mut(folder_id) {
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
                        let suffix = format!("({})", tr("Copy", "Cópia"));
                        if let Some(dup) = col.duplicate_request(request_id, &suffix) {
                            if let Some(path) = col.find_request_folder_path(dup.id) {
                                let ids: Vec<Uuid> = path.iter().map(|(id, _)| *id).collect();
                                expand_collection_path(ctx, collection_id, &ids);
                            }
                            changed = true;
                            duplicated.push((collection_id, dup.id));
                        }
                    }
                }
                SidebarAction::MoveRequests {
                    items,
                    to_collection_id,
                    to_folder_id,
                    after_request_id,
                } => {
                    // Insert each item after the previous one so the group keeps its order.
                    let mut after = after_request_id;
                    for (from_collection_id, request_id) in items {
                        if Some(request_id) == after_request_id {
                            continue;
                        }
                        if self.move_request(
                            ctx,
                            from_collection_id,
                            request_id,
                            to_collection_id,
                            to_folder_id,
                            after,
                        ) {
                            changed = true;
                            if after.is_some() {
                                after = Some(request_id);
                            }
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
                SidebarAction::RenameRequest {
                    collection_id,
                    request_id,
                    name,
                } => {
                    if let Some(col) = self
                        .workspace
                        .collections
                        .iter_mut()
                        .find(|c| c.id == collection_id)
                    {
                        if let Some(mut req) = col.find_request(request_id).cloned() {
                            req.name = name.clone();
                            col.update_request(&req);
                            changed = true;
                        }
                    }
                    // Open tabs keep their other (possibly unsaved) edits; only the name changes.
                    for tab in &mut self.tabs {
                        match tab {
                            WorkspaceTab::Request(r) if r.request.id == request_id => {
                                r.request.name = name.clone();
                            }
                            WorkspaceTab::Example(e) if e.request_id == request_id => {
                                e.request_name = name.clone();
                            }
                            _ => {}
                        }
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
        if !duplicated.is_empty() {
            self.sidebar_state.selection_anchor = duplicated.first().copied();
            self.sidebar_state.selected_requests = duplicated;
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

        // Right-click Cut/Copy/Paste menu for text fields and selectable output.
        self.text_context_menu.begin_frame(&ctx);
        self.text_context_menu.show(&ctx, palette);

        // Poll async HTTP, WebSocket, and Load Test updates
        self.poll_async_tasks();
        self.load_test_modal.poll();

        // Global keyboard shortcuts
        let shortcut_send = ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
        let shortcut_save = ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S));
        let shortcut_reopen_tab =
            ctx.input(|i| i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::T));
        let shortcut_new_tab =
            ctx.input(|i| i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::T));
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
            self.tabs
                .push(WorkspaceTab::Request(RequestTab::from_request(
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
                        RichText::new(tr("+ New Req", "+ Nova Req"))
                            .color(Color32::WHITE)
                            .strong(),
                    )
                    .fill(ACCENT_ORANGE);
                    if ui.add(new_btn).clicked() {
                        self.tabs
                            .push(WorkspaceTab::Request(RequestTab::from_request(
                                None,
                                ApiRequest::blank(),
                            )));
                        self.active_tab = self.tabs.len() - 1;
                        self.persist();
                    }
                    if ui
                        .button(tr("Import", "Importar"))
                        .on_hover_text(tr(
                            "Import OpenAPI YAML/JSON, Swagger, Collection v2.1 or cURL",
                            "Importar OpenAPI YAML/JSON, Swagger, Collection v2.1 ou cURL",
                        ))
                        .clicked()
                    {
                        self.import_modal.open = true;
                        self.import_modal.mode = ImportMode::SpecOrCollection;
                        self.import_modal.status_msg = None;
                    }
                    if ui
                        .button(tr("Export", "Exportar"))
                        .on_hover_text(tr(
                            "Export Collection to OpenAPI YAML/JSON, Collection v2.1 or Smeagol",
                            "Exportar Coleção para OpenAPI YAML/JSON, Collection v2.1 ou Smeagol",
                        ))
                        .clicked()
                    {
                        self.export_modal
                            .open_for(None, &self.workspace.collections);
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;

                        if icon_info_button(ui, palette)
                            .on_hover_text(tr(
                                "About Smeagol and keyboard shortcuts",
                                "Sobre o Smeagol e atalhos de teclado",
                            ))
                            .clicked()
                        {
                            self.about_open = true;
                        }

                        if icon_settings_button(ui, palette)
                            .on_hover_text(tr(
                                "Settings (Language, Theme, Layout)",
                                "Configurações (Idioma, Tema, Layout)",
                            ))
                            .clicked()
                        {
                            self.settings_open = true;
                        }

                        let theme_tip = if self.workspace.dark_mode {
                            tr("Switch to Light Theme", "Alternar para Tema Claro")
                        } else {
                            tr("Switch to Dark Theme", "Alternar para Tema Escuro")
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
                            tr(
                                "Switch to Stacked layout",
                                "Alternar para visualização Empilhada",
                            )
                        } else {
                            tr(
                                "Switch to Side-by-Side layout",
                                "Alternar para visualização Lado a Lado",
                            )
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
                            .on_hover_text(tr(
                                "Manage Environments and Global Variables",
                                "Gerenciar Ambientes e Variáveis Globais",
                            ))
                            .clicked()
                        {
                            self.env_modal.open = true;
                        }

                        let no_env_label = tr("No Environment", "Sem Ambiente");
                        let active_env_name = self
                            .workspace
                            .active_environment_id
                            .and_then(|id| self.workspace.environments.iter().find(|e| e.id == id))
                            .map(|e| e.name.as_str())
                            .unwrap_or(no_env_label);

                        let prev_env = self.workspace.active_environment_id;
                        egui::ComboBox::from_id_salt("active_env_combo")
                            .width(165.0)
                            .selected_text(active_env_name)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.workspace.active_environment_id,
                                    None,
                                    no_env_label,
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
                            ui.label(RichText::new(msg).color(palette.text_primary).size(11.5));
                        } else {
                            self.toast = None;
                        }
                    } else {
                        ui.label(
                            RichText::new(format!(
                                "{}: {}",
                                tr("Local workspace", "Workspace local"),
                                workspace_file_path().display()
                            ))
                            .size(11.0)
                            .color(palette.text_muted),
                        );
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(tr(
                                "Ctrl+Enter Send   ·   Ctrl+S Save   ·   Ctrl+T New Tab",
                                "Ctrl+Enter Enviar   ·   Ctrl+S Salvar   ·   Ctrl+T Nova Aba",
                            ))
                            .size(11.0)
                            .color(palette.text_muted),
                        );
                    });
                });
            });

        // Left Resizable Sidebar
        let (active_req_id, active_example_id) = match self.tabs.get(self.active_tab) {
            Some(WorkspaceTab::Request(r)) => (Some(r.request.id), r.viewing_example_id),
            Some(WorkspaceTab::Example(e)) => (Some(e.request_id), Some(e.example.id)),
            _ => (None, None),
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
                    active_example_id,
                    active_col_tab_id,
                    palette,
                )
            })
            .inner;

        if !sidebar_actions.is_empty() {
            self.handle_sidebar_actions(&ctx, sidebar_actions);
        }

        // Right Utility Sidebar (slim icon rail + collapsible resizable drawer)
        let active_req_col = match self.tabs.get(self.active_tab) {
            Some(WorkspaceTab::Request(r)) => Some(r.collection_id),
            _ => None,
        };
        if let Some(col_id) = active_req_col {
            let right_vars = self.variables_for(col_id);
            let right_auth = self.inherited_auth_for(col_id);
            let right_headers = self.inherited_headers_for(col_id);

            let rail_frame = Frame::new()
                .fill(palette.sidebar)
                .stroke(Stroke::new(1.0, palette.border))
                .inner_margin(Margin::symmetric(4, 6));

            egui::Panel::right("right_icon_rail")
                .frame(rail_frame)
                .resizable(false)
                .exact_size(40.0)
                .show(ui, |ui| {
                    if let Some(WorkspaceTab::Request(tab)) = self.tabs.get(self.active_tab) {
                        show_right_rail(ui, &mut self.right_panel, &tab.request, palette);
                    }
                });

            let mut right_action = RightPanelAction::None;
            if self.right_panel.active_tab.is_some() {
                let drawer_frame = Frame::new()
                    .fill(palette.sidebar)
                    .stroke(Stroke::new(1.0, palette.border))
                    .inner_margin(Margin::same(10));

                egui::Panel::right("right_drawer")
                    .frame(drawer_frame)
                    .resizable(true)
                    .default_size(390.0)
                    .min_size(280.0)
                    .max_size(680.0)
                    .show(ui, |ui| {
                        if let Some(WorkspaceTab::Request(tab)) = self.tabs.get_mut(self.active_tab)
                        {
                            let live_resp = if tab.viewing_example_id.is_none() {
                                tab.response.as_ref()
                            } else {
                                None
                            };
                            right_action = show_right_drawer(
                                ui,
                                &mut self.right_panel,
                                &mut tab.request,
                                live_resp,
                                &mut tab.dirty,
                                &right_vars,
                                &right_auth,
                                &right_headers,
                                palette,
                            );
                        }
                    });
            }

            match right_action {
                RightPanelAction::Toast(msg) => self.set_toast(msg),
                RightPanelAction::LoadExampleIntoRequest(ex) => {
                    if let Some(WorkspaceTab::Request(tab)) = self.tabs.get_mut(self.active_tab) {
                        tab.request.method = ex.request_method;
                        if !ex.request_url.trim().is_empty() {
                            tab.request.url = ex.request_url;
                        }
                        if !ex.request_headers.is_empty() {
                            tab.request.headers = ex.request_headers;
                        }
                        if !ex.request_body.trim().is_empty() {
                            tab.request.body.mode = BodyMode::Raw;
                            tab.request.body.raw_type =
                                if crate::syntax::try_pretty_json(&ex.request_body).is_some() {
                                    RawContentType::Json
                                } else {
                                    RawContentType::Text
                                };
                            tab.request.body.raw_content = ex.request_body;
                        }
                        tab.dirty = true;
                    }
                    self.set_toast(if is_pt() {
                        format!("Exemplo '{}' carregado na requisição!", ex.name)
                    } else {
                        format!("Example '{}' loaded into request!", ex.name)
                    });
                }
                RightPanelAction::None => {}
            }
        }

        // Main Central Workspace
        let central_frame = Frame::new()
            .fill(palette.canvas)
            .inner_margin(Margin::symmetric(14, 10));

        egui::CentralPanel::default()
            .frame(central_frame)
            .show(ui, |ui| {
                // Single-row horizontally scrollable Tab Bar
                let mut switch_to_idx: Option<usize> = None;
                let mut close_idx: Option<usize> = None;
                let mut tab_close_cmd: Option<(usize, TabCloseCommand)> = None;
                let tab_count = self.tabs.len();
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
                                            .unwrap_or_else(|| tr("Collection", "Coleção").to_string());
                                        let dirty_mark = if ctab.dirty { " •" } else { "" };
                                        (
                                            "COL".to_string(),
                                            COLLECTION_BADGE_COLOR,
                                            format!("{col_name}{dirty_mark}"),
                                        )
                                    }
                                    WorkspaceTab::Example(etab) => {
                                        let dirty_mark = if etab.dirty { " •" } else { "" };
                                        let col = etab
                                            .example
                                            .status_code
                                            .map(status_color)
                                            .unwrap_or(INFO_BLUE);
                                        (
                                            "e.g.".to_string(),
                                            col,
                                            format!("{}{dirty_mark}", etab.example.name),
                                        )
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
                                        let title_resp = ui.add(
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
                                        );
                                        if title_resp.clicked() {
                                            switch_to_idx = Some(idx);
                                        }
                                        if title_resp.middle_clicked() {
                                            close_idx = Some(idx);
                                        }
                                        title_resp.context_menu(|ui| {
                                            let mut item = |ui: &mut egui::Ui,
                                                            enabled: bool,
                                                            label: &str,
                                                            cmd: TabCloseCommand| {
                                                if ui
                                                    .add_enabled(enabled, egui::Button::new(label))
                                                    .clicked()
                                                {
                                                    tab_close_cmd = Some((idx, cmd));
                                                    ui.close();
                                                }
                                            };
                                            item(
                                                ui,
                                                true,
                                                tr("Close Tab\tCtrl+W", "Fechar Aba\tCtrl+W"),
                                                TabCloseCommand::This,
                                            );
                                            item(
                                                ui,
                                                tab_count > 1,
                                                tr("Close Other Tabs", "Fechar Outras Abas"),
                                                TabCloseCommand::Others,
                                            );
                                            item(
                                                ui,
                                                idx > 0,
                                                tr("Close Tabs to the Left", "Fechar Abas à Esquerda"),
                                                TabCloseCommand::Left,
                                            );
                                            item(
                                                ui,
                                                idx + 1 < tab_count,
                                                tr("Close Tabs to the Right", "Fechar Abas à Direita"),
                                                TabCloseCommand::Right,
                                            );
                                            ui.separator();
                                            item(
                                                ui,
                                                true,
                                                tr("Close All Tabs", "Fechar Todas as Abas"),
                                                TabCloseCommand::All,
                                            );
                                        });
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("×")
                                                        .size(13.0)
                                                        .color(palette.text_muted),
                                                )
                                                .frame(false),
                                            )
                                            .on_hover_text(tr("Close tab (Ctrl+W)", "Fechar aba (Ctrl+W)"))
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
                                .on_hover_text(tr("New tab (Ctrl+T)", "Nova aba (Ctrl+T)"))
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
                } else if let Some((idx, cmd)) = tab_close_cmd {
                    self.close_tabs(idx, cmd);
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
                    WorkspaceTab::Request(r) => ActiveTabKind::Request(r.collection_id),
                    WorkspaceTab::Collection(c) => ActiveTabKind::Collection(c.collection_id),
                    WorkspaceTab::Example(e) => ActiveTabKind::Example {
                        collection_id: e.collection_id,
                        request_id: e.request_id,
                    },
                });

                match active_kind {
                    Some(ActiveTabKind::Request(active_col_id)) => {
                        let vars = self.variables_for(active_col_id);
                        let active_req_uuid = match self.tabs.get(self.active_tab) {
                            Some(WorkspaceTab::Request(t)) => Some(t.request.id),
                            _ => None,
                        };
                        let mut breadcrumb: Vec<BreadcrumbSegment> = Vec::new();
                        if let Some(cid) = active_col_id {
                            if let Some(col) =
                                self.workspace.collections.iter().find(|c| c.id == cid)
                            {
                                breadcrumb.push(BreadcrumbSegment {
                                    id: col.id,
                                    name: col.name.clone(),
                                    is_collection: true,
                                });
                                if let Some(rid) = active_req_uuid {
                                    if let Some(folders) = col.find_request_folder_path(rid) {
                                        for (fid, fname) in folders {
                                            breadcrumb.push(BreadcrumbSegment {
                                                id: fid,
                                                name: fname,
                                                is_collection: false,
                                            });
                                        }
                                    }
                                }
                            }
                        }

                        let mut bar_action = RequestBarAction::None;
                        let mut ws_action = WsPanelAction::None;
                        let mut resp_action = ResponsePanelAction::None;

                        if let Some(WorkspaceTab::Request(tab)) = self.tabs.get_mut(self.active_tab)
                        {
                            let is_loading = tab.in_flight.is_some();
                            let ws_connected =
                                tab.ws_handle.as_ref().map(|w| w.connected).unwrap_or(false);
                            let is_ws = tab.request.method.is_websocket();
                            let viewing_example = tab
                                .viewing_example_id
                                .zip(tab.viewing_example_name.as_deref());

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
                                            &breadcrumb,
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
                                            resp_action = show_response_panel(
                                                ui,
                                                tab.response.as_ref(),
                                                tab.resp_json_doc.as_ref(),
                                                &mut tab.resp_collapsed_lines,
                                                tab.last_error.as_deref(),
                                                is_loading,
                                                &mut tab.resp_sub_tab,
                                                &mut tab.resp_pretty,
                                                &mut tab.resp_search,
                                                &tab.request.examples,
                                                viewing_example,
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
                                            &breadcrumb,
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
                                    resp_action = show_response_panel(
                                        ui,
                                        tab.response.as_ref(),
                                        tab.resp_json_doc.as_ref(),
                                        &mut tab.resp_collapsed_lines,
                                        tab.last_error.as_deref(),
                                        is_loading,
                                        &mut tab.resp_sub_tab,
                                        &mut tab.resp_pretty,
                                        &mut tab.resp_search,
                                        &tab.request.examples,
                                        viewing_example,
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

                        match resp_action {
                            ResponsePanelAction::Toast(t) => self.set_toast(t),
                            ResponsePanelAction::SelectExample(ex_id) => {
                                if let Some(WorkspaceTab::Request(tab)) =
                                    self.tabs.get_mut(self.active_tab)
                                {
                                    if let Some(ex) =
                                        tab.request.examples.iter().find(|e| e.id == ex_id).cloned()
                                    {
                                        tab.load_example_preview(&ex);
                                    }
                                }
                                self.right_panel.expanded_examples.insert(ex_id);
                            }
                            ResponsePanelAction::CloseExamplePreview => {
                                if let Some(WorkspaceTab::Request(tab)) =
                                    self.tabs.get_mut(self.active_tab)
                                {
                                    tab.clear_example_preview();
                                }
                            }
                            ResponsePanelAction::SaveAsExample => {
                                self.save_live_response_as_example(&ctx);
                            }
                            ResponsePanelAction::None => {}
                        }

                        match bar_action {
                            RequestBarAction::Send => self.send_active_request(&ctx),
                            RequestBarAction::Cancel => self.cancel_active_request(),
                            RequestBarAction::Save => self.save_active_tab(),
                            RequestBarAction::ShowCode => {
                                self.right_panel.toggle(RightDrawerTab::Code);
                            }
                            RequestBarAction::ShowDocs => {
                                self.right_panel.toggle(RightDrawerTab::Docs);
                            }
                            RequestBarAction::ClickCollection(col_id) => {
                                self.sidebar_state.active_tab = SidebarTab::Collections;
                                self.sidebar_state.highlighted_folder_id = None;
                                expand_collection_path(&ctx, col_id, &[]);
                                self.open_or_focus_collection(col_id);
                            }
                            RequestBarAction::ClickFolder {
                                collection_id,
                                folder_chain,
                            } => {
                                self.sidebar_state.active_tab = SidebarTab::Collections;
                                self.sidebar_state.search.clear();
                                expand_collection_path(&ctx, collection_id, &folder_chain);
                                if let Some(&target_folder) = folder_chain.last() {
                                    self.sidebar_state.highlighted_folder_id = Some(target_folder);
                                    self.sidebar_state.scroll_to_folder = Some(target_folder);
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
                    Some(ActiveTabKind::Collection(col_id)) => {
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
                                // Edit a draft so typing doesn't rewrite the workspace (and the
                                // sidebar) on every keystroke. Folders/requests are moved in
                                // (not cloned) just for rendering, then moved back.
                                let draft = ctab
                                    .draft
                                    .get_or_insert_with(|| collection_settings_draft(col));
                                draft.folders = std::mem::take(&mut col.folders);
                                draft.requests = std::mem::take(&mut col.requests);
                                let (ch, act) =
                                    show_collection_panel(ui, draft, &mut ctab.sub_tab, palette);
                                col.folders = std::mem::take(&mut draft.folders);
                                col.requests = std::mem::take(&mut draft.requests);
                                if ch {
                                    ctab.dirty = true;
                                }
                                col_action = act;
                            } else {
                                ui.label(
                                    RichText::new(tr(
                                        "This collection no longer exists.",
                                        "Esta coleção não existe mais.",
                                    ))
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
                                self.export_modal
                                    .open_for(Some(col_id), &self.workspace.collections);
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
                                self.set_toast(tr(
                                    "Inherited auth applied to all requests in this collection!",
                                    "Autenticação herdada aplicada em todas as requisições da coleção!",
                                ));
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
                    Some(ActiveTabKind::Example {
                        collection_id,
                        request_id,
                    }) => {
                        let mut breadcrumb: Vec<BreadcrumbSegment> = Vec::new();
                        let mut live_req_name: Option<String> = None;
                        if let Some(cid) = collection_id {
                            if let Some(col) =
                                self.workspace.collections.iter().find(|c| c.id == cid)
                            {
                                breadcrumb.push(BreadcrumbSegment {
                                    id: col.id,
                                    name: col.name.clone(),
                                    is_collection: true,
                                });
                                if let Some(folders) = col.find_request_folder_path(request_id) {
                                    for (fid, fname) in folders {
                                        breadcrumb.push(BreadcrumbSegment {
                                            id: fid,
                                            name: fname,
                                            is_collection: false,
                                        });
                                    }
                                }
                                if let Some(r) = col.find_request(request_id) {
                                    live_req_name = Some(r.name.clone());
                                }
                            }
                        }

                        let mut ex_action = ExamplePanelAction::None;
                        let mut try_payload: Option<SavedExample> = None;
                        let mut del_ex_id: Option<Uuid> = None;

                        if let Some(WorkspaceTab::Example(etab)) =
                            self.tabs.get_mut(self.active_tab)
                        {
                            if let Some(rn) = live_req_name {
                                etab.request_name = rn;
                            }
                            ex_action = show_example_panel(
                                ui,
                                &mut etab.example,
                                etab.request_id,
                                &etab.request_name,
                                etab.collection_id,
                                &breadcrumb,
                                &mut etab.view,
                                &mut etab.dirty,
                                self.horizontal_split,
                                &mut self.split_fraction,
                                palette,
                            );
                            if matches!(ex_action, ExamplePanelAction::TryInRequest) {
                                try_payload = Some(etab.example.clone());
                            }
                            if matches!(ex_action, ExamplePanelAction::Delete) {
                                del_ex_id = Some(etab.example.id);
                            }
                        }

                        match ex_action {
                            ExamplePanelAction::Save => {
                                self.save_example_tab(self.active_tab);
                            }
                            ExamplePanelAction::Delete => {
                                if let Some(ex_id) = del_ex_id {
                                    self.delete_example_everywhere(
                                        collection_id,
                                        request_id,
                                        ex_id,
                                    );
                                }
                            }
                            ExamplePanelAction::TryInRequest => {
                                if let Some(ex) = try_payload {
                                    let existing_req = collection_id
                                        .and_then(|cid| {
                                            self.workspace
                                                .collections
                                                .iter()
                                                .find(|c| c.id == cid)
                                        })
                                        .and_then(|c| c.find_request(request_id))
                                        .cloned();
                                    if let Some(req) = existing_req {
                                        self.open_or_focus_request(collection_id, req);
                                    } else if let Some(idx) = self.tabs.iter().position(|t| {
                                        matches!(t, WorkspaceTab::Request(r) if r.request.id == request_id)
                                    }) {
                                        self.active_tab = idx;
                                    }
                                    if let Some(WorkspaceTab::Request(rtab)) =
                                        self.tabs.get_mut(self.active_tab)
                                    {
                                        rtab.request.method = ex.request_method;
                                        if !ex.request_url.trim().is_empty() {
                                            rtab.request.url = ex.request_url;
                                        }
                                        if !ex.request_query_params.is_empty() {
                                            rtab.request.query_params = ex.request_query_params;
                                        }
                                        if !ex.request_headers.is_empty() {
                                            rtab.request.headers = ex.request_headers;
                                        }
                                        if !ex.request_body.trim().is_empty() {
                                            rtab.request.body.mode = BodyMode::Raw;
                                            rtab.request.body.raw_type =
                                                if crate::syntax::try_pretty_json(&ex.request_body)
                                                    .is_some()
                                                {
                                                    RawContentType::Json
                                                } else {
                                                    RawContentType::Text
                                                };
                                            rtab.request.body.raw_content = ex.request_body;
                                        }
                                        rtab.dirty = true;
                                    }
                                    self.set_toast(tr(
                                        "Example loaded into request! Click Send to test.",
                                        "Exemplo carregado na requisição! Clique em Enviar para testar.",
                                    ));
                                }
                            }
                            ExamplePanelAction::ClickCollection(col_id) => {
                                self.sidebar_state.active_tab = SidebarTab::Collections;
                                self.sidebar_state.highlighted_folder_id = None;
                                expand_collection_path(&ctx, col_id, &[]);
                                self.open_or_focus_collection(col_id);
                            }
                            ExamplePanelAction::ClickFolder {
                                collection_id: cid,
                                folder_chain,
                            } => {
                                self.sidebar_state.active_tab = SidebarTab::Collections;
                                self.sidebar_state.search.clear();
                                expand_collection_path(&ctx, cid, &folder_chain);
                                if let Some(&target_folder) = folder_chain.last() {
                                    self.sidebar_state.highlighted_folder_id = Some(target_folder);
                                    self.sidebar_state.scroll_to_folder = Some(target_folder);
                                }
                            }
                            ExamplePanelAction::ClickRequest {
                                collection_id: cid,
                                request_id: rid,
                            } => {
                                let existing_req = cid
                                    .and_then(|c| {
                                        self.workspace.collections.iter().find(|col| col.id == c)
                                    })
                                    .and_then(|col| col.find_request(rid))
                                    .cloned();
                                if let Some(req) = existing_req {
                                    self.open_or_focus_request(cid, req);
                                } else if let Some(idx) = self.tabs.iter().position(|t| {
                                    matches!(t, WorkspaceTab::Request(r) if r.request.id == rid)
                                }) {
                                    self.active_tab = idx;
                                }
                            }
                            ExamplePanelAction::Toast(msg) => self.set_toast(msg),
                            ExamplePanelAction::None => {}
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
                self.set_toast(tr(
                    "cURL command imported into a new tab!",
                    "Comando cURL importado para nova aba!",
                ));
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

        let settings_res = show_settings_modal(
            &ctx,
            &mut self.settings_open,
            &mut self.workspace.language,
            &mut self.workspace.dark_mode,
            &mut self.horizontal_split,
            palette,
        );
        if settings_res.language_changed {
            set_active_language(self.workspace.language.resolve());
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(
                tr(
                    "Smeagol — Local API Client (Offline)",
                    "Smeagol — Cliente de APIs Local (Offline)",
                )
                .to_string(),
            ));
        }
        if settings_res.theme_changed {
            apply_theme(&ctx, self.workspace.dark_mode);
        }
        if settings_res.changed {
            self.persist();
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
                    let cancel_flag =
                        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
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
                    self.load_test_modal.error = Some(
                        tr(
                            "Open an HTTP request tab to run a load test.",
                            "Abra uma aba de requisição HTTP para rodar o teste de carga.",
                        )
                        .to_string(),
                    );
                }
            }
            LoadTestModalAction::Cancel => {
                self.set_toast(tr(
                    "Cancelling load test...",
                    "Cancelando teste de carga...",
                ));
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
                    if let Some(col) = self
                        .workspace
                        .collections
                        .iter_mut()
                        .find(|c| c.id == col_id)
                    {
                        col.requests.push(tab.request.clone());
                        tab.dirty = false;
                    }
                }
                self.persist();
                self.set_toast(tr(
                    "Request saved to collection!",
                    "Requisição salva na coleção!",
                ));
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
                self.set_toast(tr(
                    "New collection created and request saved!",
                    "Nova coleção criada e requisição salva!",
                ));
            }
            SaveTargetAction::None => {}
        }
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        self.text_context_menu.process_raw_input(ctx, raw_input);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.persist();
    }
}
