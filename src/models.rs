use crate::i18n::{LanguagePreference, tr};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HttpMethod {
    Get,
    Post,
    Put,
    Patch,
    Delete,
    Head,
    Options,
    Trace,
    Connect,
    WebSocket,
    Custom(String),
}

impl HttpMethod {
    pub fn standard_http_methods() -> Vec<HttpMethod> {
        vec![
            HttpMethod::Get,
            HttpMethod::Post,
            HttpMethod::Put,
            HttpMethod::Patch,
            HttpMethod::Delete,
            HttpMethod::Head,
            HttpMethod::Options,
            HttpMethod::Trace,
            HttpMethod::WebSocket,
        ]
    }

    pub fn as_str(&self) -> &str {
        match self {
            HttpMethod::Get => "GET",
            HttpMethod::Post => "POST",
            HttpMethod::Put => "PUT",
            HttpMethod::Patch => "PATCH",
            HttpMethod::Delete => "DELETE",
            HttpMethod::Head => "HEAD",
            HttpMethod::Options => "OPTIONS",
            HttpMethod::Trace => "TRACE",
            HttpMethod::Connect => "CONNECT",
            HttpMethod::WebSocket => "WS",
            HttpMethod::Custom(s) => s.as_str(),
        }
    }

    pub fn short_label(&self) -> &str {
        match self {
            HttpMethod::Delete => "DEL",
            HttpMethod::Options => "OPT",
            HttpMethod::Connect => "CON",
            HttpMethod::Patch => "PAT",
            other => other.as_str(),
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        let up = s.trim().to_uppercase();
        match up.as_str() {
            "GET" => HttpMethod::Get,
            "POST" => HttpMethod::Post,
            "PUT" => HttpMethod::Put,
            "PATCH" => HttpMethod::Patch,
            "DELETE" => HttpMethod::Delete,
            "HEAD" => HttpMethod::Head,
            "OPTIONS" => HttpMethod::Options,
            "TRACE" => HttpMethod::Trace,
            "CONNECT" => HttpMethod::Connect,
            "WS" | "WSS" | "WEBSOCKET" => HttpMethod::WebSocket,
            "" => HttpMethod::Get,
            _ => HttpMethod::Custom(up),
        }
    }

    pub fn is_websocket(&self) -> bool {
        matches!(self, HttpMethod::WebSocket)
    }
}

impl Default for HttpMethod {
    fn default() -> Self {
        HttpMethod::Get
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyValue {
    pub enabled: bool,
    pub key: String,
    pub value: String,
    #[serde(default)]
    pub description: String,
}

impl KeyValue {
    pub fn new(key: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            enabled: true,
            key: key.into(),
            value: value.into(),
            description: String::new(),
        }
    }

    pub fn empty() -> Self {
        Self {
            enabled: true,
            key: String::new(),
            value: String::new(),
            description: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FormFieldKind {
    Text,
    File,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormDataField {
    pub enabled: bool,
    pub key: String,
    pub value: String, // text value OR file path when kind == File
    pub kind: FormFieldKind,
    #[serde(default)]
    pub content_type: String,
}

impl FormDataField {
    pub fn text(key: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            enabled: true,
            key: key.into(),
            value: value.into(),
            kind: FormFieldKind::Text,
            content_type: String::new(),
        }
    }

    pub fn file(key: impl Into<String>, path: impl Into<String>) -> Self {
        Self {
            enabled: true,
            key: key.into(),
            value: path.into(),
            kind: FormFieldKind::File,
            content_type: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RawContentType {
    Json,
    Xml,
    Html,
    JavaScript,
    Text,
}

impl RawContentType {
    pub fn label(&self) -> &'static str {
        match self {
            RawContentType::Json => "JSON",
            RawContentType::Xml => "XML",
            RawContentType::Html => "HTML",
            RawContentType::JavaScript => "JavaScript",
            RawContentType::Text => tr("Text", "Texto"),
        }
    }

    pub fn mime_type(&self) -> &'static str {
        match self {
            RawContentType::Json => "application/json",
            RawContentType::Xml => "application/xml",
            RawContentType::Html => "text/html",
            RawContentType::JavaScript => "application/javascript",
            RawContentType::Text => "text/plain",
        }
    }

    pub fn all() -> [RawContentType; 5] {
        [
            RawContentType::Json,
            RawContentType::Xml,
            RawContentType::Html,
            RawContentType::JavaScript,
            RawContentType::Text,
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BodyMode {
    None,
    Raw,
    UrlEncoded,
    Multipart,
    Binary,
    GraphQl,
}

impl BodyMode {
    pub fn label(&self) -> &'static str {
        match self {
            BodyMode::None => tr("None", "Nenhum"),
            BodyMode::Raw => "Raw",
            BodyMode::UrlEncoded => "x-www-form-urlencoded",
            BodyMode::Multipart => "form-data",
            BodyMode::Binary => tr("Binary", "Binário"),
            BodyMode::GraphQl => "GraphQL",
        }
    }

    pub fn all() -> [BodyMode; 6] {
        [
            BodyMode::None,
            BodyMode::Raw,
            BodyMode::UrlEncoded,
            BodyMode::Multipart,
            BodyMode::Binary,
            BodyMode::GraphQl,
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestBody {
    pub mode: BodyMode,
    pub raw_type: RawContentType,
    pub raw_content: String,
    pub url_encoded: Vec<KeyValue>,
    pub multipart: Vec<FormDataField>,
    pub binary_path: String,
    pub graphql_query: String,
    pub graphql_variables: String,
}

impl Default for RequestBody {
    fn default() -> Self {
        Self {
            mode: BodyMode::None,
            raw_type: RawContentType::Json,
            raw_content: String::new(),
            url_encoded: Vec::new(),
            multipart: Vec::new(),
            binary_path: String::new(),
            graphql_query: String::new(),
            graphql_variables: "{}".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApiKeyLocation {
    Header,
    Query,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuthConfig {
    None,
    Inherit,
    Bearer {
        token: String,
    },
    Basic {
        username: String,
        password: String,
    },
    ApiKey {
        key: String,
        value: String,
        location: ApiKeyLocation,
    },
    OAuth2 {
        token: String,
        header_prefix: String,
    },
}

impl Default for AuthConfig {
    fn default() -> Self {
        AuthConfig::None
    }
}

impl AuthConfig {
    pub fn label(&self) -> &'static str {
        match self {
            AuthConfig::None => tr("No Auth", "Sem Autenticação"),
            AuthConfig::Inherit => tr("Inherit from Collection", "Herdar da Coleção"),
            AuthConfig::Bearer { .. } => "Bearer Token",
            AuthConfig::Basic { .. } => "Basic Auth",
            AuthConfig::ApiKey { .. } => "API Key",
            AuthConfig::OAuth2 { .. } => "OAuth 2.0",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestSettings {
    pub timeout_secs: u64,
    pub follow_redirects: bool,
    pub max_redirects: usize,
    pub verify_ssl: bool,
    #[serde(default)]
    pub proxy_url: String,
    #[serde(default = "default_true")]
    pub send_cookies: bool,
}

fn default_true() -> bool {
    true
}

impl Default for RequestSettings {
    fn default() -> Self {
        Self {
            timeout_secs: 30,
            follow_redirects: true,
            max_redirects: 10,
            verify_ssl: true,
            proxy_url: String::new(),
            send_cookies: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AssertionKind {
    StatusEquals,
    StatusIn2xx,
    ResponseTimeLessThanMs,
    HeaderExists,
    HeaderEquals,
    BodyContains,
    JsonPathEquals,
    JsonPathExists,
}

impl AssertionKind {
    pub fn label(&self) -> &'static str {
        match self {
            AssertionKind::StatusEquals => "Status ==",
            AssertionKind::StatusIn2xx => tr("Status is 2xx", "Status é 2xx"),
            AssertionKind::ResponseTimeLessThanMs => tr("Time < (ms)", "Tempo < (ms)"),
            AssertionKind::HeaderExists => tr("Header exists", "Header existe"),
            AssertionKind::HeaderEquals => "Header ==",
            AssertionKind::BodyContains => tr("Body contains", "Body contém"),
            AssertionKind::JsonPathEquals => "JSON path ==",
            AssertionKind::JsonPathExists => tr("JSON path exists", "JSON path existe"),
        }
    }

    pub fn all() -> [AssertionKind; 8] {
        [
            AssertionKind::StatusEquals,
            AssertionKind::StatusIn2xx,
            AssertionKind::ResponseTimeLessThanMs,
            AssertionKind::HeaderExists,
            AssertionKind::HeaderEquals,
            AssertionKind::BodyContains,
            AssertionKind::JsonPathEquals,
            AssertionKind::JsonPathExists,
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Assertion {
    pub enabled: bool,
    pub kind: AssertionKind,
    /// Used for Header name or JSON dot-path (e.g. "data.user.id" or "items.0.name")
    pub target: String,
    /// Expected value (status code, ms threshold, substring, expected JSON value)
    pub expected: String,
}

impl Assertion {
    pub fn status_200() -> Self {
        Self {
            enabled: true,
            kind: AssertionKind::StatusEquals,
            target: String::new(),
            expected: "200".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssertionResult {
    pub passed: bool,
    pub label: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedExample {
    #[serde(default = "Uuid::new_v4")]
    pub id: Uuid,
    pub name: String,
    #[serde(default)]
    pub status_code: Option<u16>,
    #[serde(default)]
    pub status_text: String,
    #[serde(default)]
    pub request_method: HttpMethod,
    #[serde(default)]
    pub request_url: String,
    #[serde(default)]
    pub request_query_params: Vec<KeyValue>,
    #[serde(default)]
    pub request_headers: Vec<KeyValue>,
    #[serde(default)]
    pub request_body: String,
    #[serde(default)]
    pub response_headers: Vec<KeyValue>,
    #[serde(default)]
    pub response_body: String,
    #[serde(default)]
    pub preview_language: String,
}

impl SavedExample {
    pub fn blank_for(req: &ApiRequest) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: "resultado".to_string(),
            status_code: Some(200),
            status_text: "OK".to_string(),
            request_method: req.method.clone(),
            request_url: req.url.clone(),
            request_query_params: req.query_params.clone(),
            request_headers: req.headers.clone(),
            request_body: req.body.raw_content.clone(),
            response_headers: vec![KeyValue::new("Content-Type", "application/json")],
            response_body: "{\n  \"status\": true\n}".to_string(),
            preview_language: "json".to_string(),
        }
    }

    pub fn from_live_response(req: &ApiRequest, resp: &ApiResponse) -> Self {
        let preview_language = resp
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
            .map(|(_, v)| {
                let lv = v.to_ascii_lowercase();
                if lv.contains("json") {
                    "json"
                } else if lv.contains("xml") {
                    "xml"
                } else if lv.contains("html") {
                    "html"
                } else {
                    "text"
                }
                .to_string()
            })
            .unwrap_or_else(|| "json".to_string());

        let name = if resp.status_text.is_empty() {
            format!("Resposta {}", resp.status)
        } else {
            format!("{} {}", resp.status, resp.status_text)
        };

        let request_body = match req.body.mode {
            BodyMode::Raw => req.body.raw_content.clone(),
            BodyMode::GraphQl => req.body.graphql_query.clone(),
            BodyMode::UrlEncoded => req
                .body
                .url_encoded
                .iter()
                .filter(|kv| kv.enabled && !kv.key.is_empty())
                .map(|kv| format!("{}={}", kv.key, kv.value))
                .collect::<Vec<_>>()
                .join("&"),
            _ => String::new(),
        };

        Self {
            id: Uuid::new_v4(),
            name,
            status_code: Some(resp.status),
            status_text: resp.status_text.clone(),
            request_method: req.method.clone(),
            request_url: req.url.clone(),
            request_query_params: req.query_params.clone(),
            request_headers: req.headers.clone(),
            request_body,
            response_headers: resp
                .headers
                .iter()
                .map(|(k, v)| KeyValue::new(k.clone(), v.clone()))
                .collect(),
            response_body: resp.body_text.clone(),
            preview_language,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiRequest {
    pub id: Uuid,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub method: HttpMethod,
    pub url: String,
    #[serde(default)]
    pub query_params: Vec<KeyValue>,
    #[serde(default)]
    pub path_params: Vec<KeyValue>,
    #[serde(default)]
    pub headers: Vec<KeyValue>,
    #[serde(default)]
    pub auth: AuthConfig,
    #[serde(default)]
    pub body: RequestBody,
    #[serde(default)]
    pub settings: RequestSettings,
    #[serde(default)]
    pub assertions: Vec<Assertion>,
    #[serde(default)]
    pub examples: Vec<SavedExample>,
}

impl ApiRequest {
    pub fn new(name: impl Into<String>, method: HttpMethod, url: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            description: String::new(),
            method,
            url: url.into(),
            query_params: Vec::new(),
            path_params: Vec::new(),
            headers: vec![
                KeyValue::new("Accept", "*/*"),
                KeyValue::new("User-Agent", concat!("Smeagol/", env!("CARGO_PKG_VERSION"))),
            ],
            auth: AuthConfig::None,
            body: RequestBody::default(),
            settings: RequestSettings::default(),
            assertions: Vec::new(),
            examples: Vec::new(),
        }
    }

    pub fn blank() -> Self {
        Self::new(tr("New Request", "Nova Requisição"), HttpMethod::Get, "")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    pub id: Uuid,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub requests: Vec<ApiRequest>,
    #[serde(default)]
    pub folders: Vec<Folder>,
}

impl Folder {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            description: String::new(),
            requests: Vec::new(),
            folders: Vec::new(),
        }
    }

    /// Total number of requests inside this folder, recursively including all subfolders.
    pub fn total_request_count(&self) -> usize {
        self.requests.len()
            + self
                .folders
                .iter()
                .map(Folder::total_request_count)
                .sum::<usize>()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectionVariable {
    pub enabled: bool,
    pub key: String,
    /// Initial / shared value (exported with the collection)
    pub value: String,
    /// Current / local value (used in requests, never exported)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub current_value: String,
    #[serde(default)]
    pub description: String,
}

impl CollectionVariable {
    pub fn new(key: impl Into<String>, value: impl Into<String>) -> Self {
        let val = value.into();
        Self {
            enabled: true,
            key: key.into(),
            current_value: val.clone(),
            value: val,
            description: String::new(),
        }
    }

    pub fn with_current(
        key: impl Into<String>,
        value: impl Into<String>,
        current_value: impl Into<String>,
    ) -> Self {
        Self {
            enabled: true,
            key: key.into(),
            value: value.into(),
            current_value: current_value.into(),
            description: String::new(),
        }
    }

    pub fn empty() -> Self {
        Self {
            enabled: true,
            key: String::new(),
            value: String::new(),
            current_value: String::new(),
            description: String::new(),
        }
    }

    /// Runtime value used in requests: uses `current_value` when set, otherwise falls back to `value`.
    pub fn effective_value(&self) -> &str {
        if !self.current_value.is_empty() {
            &self.current_value
        } else {
            &self.value
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Collection {
    pub id: Uuid,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub auth: AuthConfig,
    #[serde(default)]
    pub headers: Vec<KeyValue>,
    #[serde(default)]
    pub variables: Vec<CollectionVariable>,
    #[serde(default)]
    pub folders: Vec<Folder>,
    #[serde(default)]
    pub requests: Vec<ApiRequest>,
}

impl Collection {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            description: String::new(),
            base_url: String::new(),
            auth: AuthConfig::None,
            headers: Vec::new(),
            variables: Vec::new(),
            folders: Vec::new(),
            requests: Vec::new(),
        }
    }

    pub fn find_request(&self, request_id: Uuid) -> Option<&ApiRequest> {
        if let Some(r) = self.requests.iter().find(|r| r.id == request_id) {
            return Some(r);
        }
        fn search_folder(folder: &Folder, id: Uuid) -> Option<&ApiRequest> {
            if let Some(r) = folder.requests.iter().find(|r| r.id == id) {
                return Some(r);
            }
            for sub in &folder.folders {
                if let Some(r) = search_folder(sub, id) {
                    return Some(r);
                }
            }
            None
        }
        for folder in &self.folders {
            if let Some(r) = search_folder(folder, request_id) {
                return Some(r);
            }
        }
        None
    }

    /// Returns the chain of ancestor folders `(folder_id, folder_name)` from outermost to innermost
    /// containing `request_id`, or `None` if `request_id` is not in this collection.
    /// Returns `Some(vec![])` if the request lives directly at the root of the collection.
    pub fn find_request_folder_path(&self, request_id: Uuid) -> Option<Vec<(Uuid, String)>> {
        if self.requests.iter().any(|r| r.id == request_id) {
            return Some(Vec::new());
        }
        fn search_folder(folder: &Folder, id: Uuid, path: &mut Vec<(Uuid, String)>) -> bool {
            path.push((folder.id, folder.name.clone()));
            if folder.requests.iter().any(|r| r.id == id) {
                return true;
            }
            for sub in &folder.folders {
                if search_folder(sub, id, path) {
                    return true;
                }
            }
            path.pop();
            false
        }
        let mut path = Vec::new();
        for folder in &self.folders {
            if search_folder(folder, request_id, &mut path) {
                return Some(path);
            }
        }
        None
    }

    pub fn update_request(&mut self, updated: &ApiRequest) -> bool {
        if let Some(r) = self.requests.iter_mut().find(|r| r.id == updated.id) {
            *r = updated.clone();
            return true;
        }
        fn update_in_folder(folder: &mut Folder, updated: &ApiRequest) -> bool {
            if let Some(r) = folder.requests.iter_mut().find(|r| r.id == updated.id) {
                *r = updated.clone();
                return true;
            }
            for sub in &mut folder.folders {
                if update_in_folder(sub, updated) {
                    return true;
                }
            }
            false
        }
        for folder in &mut self.folders {
            if update_in_folder(folder, updated) {
                return true;
            }
        }
        false
    }

    pub fn delete_request(&mut self, request_id: Uuid) -> bool {
        let before = self.requests.len();
        self.requests.retain(|r| r.id != request_id);
        if self.requests.len() != before {
            return true;
        }
        fn delete_in_folder(folder: &mut Folder, id: Uuid) -> bool {
            let before = folder.requests.len();
            folder.requests.retain(|r| r.id != id);
            if folder.requests.len() != before {
                return true;
            }
            for sub in &mut folder.folders {
                if delete_in_folder(sub, id) {
                    return true;
                }
            }
            false
        }
        for folder in &mut self.folders {
            if delete_in_folder(folder, request_id) {
                return true;
            }
        }
        false
    }

    /// Returns a mutable reference to the folder with `folder_id`, searching nested subfolders.
    pub fn find_folder_mut(&mut self, folder_id: Uuid) -> Option<&mut Folder> {
        fn search(folders: &mut [Folder], id: Uuid) -> Option<&mut Folder> {
            for f in folders {
                if f.id == id {
                    return Some(f);
                }
                if let Some(found) = search(&mut f.folders, id) {
                    return Some(found);
                }
            }
            None
        }
        search(&mut self.folders, folder_id)
    }

    /// Removes the folder with `folder_id` (at any nesting depth). Returns `true` if removed.
    pub fn delete_folder(&mut self, folder_id: Uuid) -> bool {
        fn remove(folders: &mut Vec<Folder>, id: Uuid) -> bool {
            let before = folders.len();
            folders.retain(|f| f.id != id);
            if folders.len() != before {
                return true;
            }
            folders.iter_mut().any(|f| remove(&mut f.folders, id))
        }
        remove(&mut self.folders, folder_id)
    }

    /// Returns the request list (collection root or folder) that directly contains `request_id`.
    fn request_container_mut(&mut self, request_id: Uuid) -> Option<&mut Vec<ApiRequest>> {
        fn search(folders: &mut [Folder], id: Uuid) -> Option<&mut Vec<ApiRequest>> {
            for f in folders {
                if f.requests.iter().any(|r| r.id == id) {
                    return Some(&mut f.requests);
                }
                if let Some(found) = search(&mut f.folders, id) {
                    return Some(found);
                }
            }
            None
        }
        if self.requests.iter().any(|r| r.id == request_id) {
            return Some(&mut self.requests);
        }
        search(&mut self.folders, request_id)
    }

    /// Duplicates `request_id` right after the original, in the same folder.
    /// The copy gets fresh ids (request and saved examples) and `name_suffix` appended to its name.
    pub fn duplicate_request(&mut self, request_id: Uuid, name_suffix: &str) -> Option<ApiRequest> {
        let container = self.request_container_mut(request_id)?;
        let idx = container.iter().position(|r| r.id == request_id)?;
        let mut dup = container[idx].clone();
        dup.id = Uuid::new_v4();
        for ex in &mut dup.examples {
            ex.id = Uuid::new_v4();
        }
        dup.name = format!("{} {}", dup.name, name_suffix);
        container.insert(idx + 1, dup.clone());
        Some(dup)
    }

    /// Removes and returns the request with `request_id`, wherever it lives in this collection.
    pub fn take_request(&mut self, request_id: Uuid) -> Option<ApiRequest> {
        let container = self.request_container_mut(request_id)?;
        let idx = container.iter().position(|r| r.id == request_id)?;
        Some(container.remove(idx))
    }

    /// Inserts `req` into `folder_id` (or the collection root when `None`).
    /// When `after_request_id` is in that same list, the request is placed right after it;
    /// otherwise it is appended. Returns the request back (`Some`) if the folder does not exist.
    pub fn insert_request(
        &mut self,
        folder_id: Option<Uuid>,
        req: ApiRequest,
        after_request_id: Option<Uuid>,
    ) -> Option<ApiRequest> {
        let list = match folder_id {
            None => &mut self.requests,
            Some(fid) => match self.find_folder_mut(fid) {
                Some(f) => &mut f.requests,
                None => return Some(req),
            },
        };
        let pos = after_request_id
            .and_then(|after| list.iter().position(|r| r.id == after))
            .map(|i| i + 1)
            .unwrap_or(list.len());
        list.insert(pos, req);
        None
    }

    pub fn all_requests(&self) -> Vec<(Option<String>, &ApiRequest)> {
        let mut out = Vec::new();
        for req in &self.requests {
            out.push((None, req));
        }
        fn collect_folder<'a>(
            folder: &'a Folder,
            prefix: String,
            out: &mut Vec<(Option<String>, &'a ApiRequest)>,
        ) {
            let tag = if prefix.is_empty() {
                folder.name.clone()
            } else {
                format!("{}/{}", prefix, folder.name)
            };
            for req in &folder.requests {
                out.push((Some(tag.clone()), req));
            }
            for sub in &folder.folders {
                collect_folder(sub, tag.clone(), out);
            }
        }
        for folder in &self.folders {
            collect_folder(folder, String::new(), &mut out);
        }
        out
    }

    /// Returns the indices of active (enabled) collection variables whose trimmed key
    /// duplicates an earlier active (enabled) variable.
    /// If the older variable is disabled, the newer one is allowed and NOT flagged.
    pub fn duplicate_variable_indices(&self) -> std::collections::HashSet<usize> {
        let mut seen = std::collections::HashSet::new();
        let mut dups = std::collections::HashSet::new();
        for (idx, v) in self.variables.iter().enumerate() {
            if !v.enabled {
                continue;
            }
            let key = v.key.trim();
            if key.is_empty() {
                continue;
            }
            if !seen.insert(key.to_string()) {
                dups.insert(idx);
            }
        }
        dups
    }

    pub fn has_duplicate_variables(&self) -> bool {
        !self.duplicate_variable_indices().is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvVariable {
    pub enabled: bool,
    pub key: String,
    pub value: String,
    #[serde(default)]
    pub is_secret: bool,
}

impl EnvVariable {
    pub fn new(key: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            enabled: true,
            key: key.into(),
            value: value.into(),
            is_secret: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Environment {
    pub id: Uuid,
    pub name: String,
    pub variables: Vec<EnvVariable>,
}

impl Environment {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            variables: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CookieEntry {
    pub domain: String,
    pub name: String,
    pub value: String,
    pub path: String,
    pub http_only: bool,
    pub secure: bool,
    pub expires: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiResponse {
    pub status: u16,
    pub status_text: String,
    pub duration_ms: u64,
    pub size_bytes: usize,
    pub headers: Vec<(String, String)>,
    pub cookies: Vec<CookieEntry>,
    pub body_bytes: Vec<u8>,
    pub body_text: String,
    pub content_type: String,
    pub final_url: String,
    pub http_version: String,
    pub assertion_results: Vec<AssertionResult>,
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: Uuid,
    pub timestamp: DateTime<Utc>,
    pub request: ApiRequest,
    pub status: Option<u16>,
    pub duration_ms: Option<u64>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WsDirection {
    Sent,
    Received,
    System,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WsMessage {
    pub timestamp: DateTime<Utc>,
    pub direction: WsDirection,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SavedTab {
    Request {
        collection_id: Option<Uuid>,
        request: ApiRequest,
        #[serde(default)]
        dirty: bool,
    },
    Collection {
        collection_id: Uuid,
    },
    Example {
        collection_id: Option<Uuid>,
        request_id: Uuid,
        example_id: Uuid,
    },
}

fn default_split_fraction() -> f32 {
    0.48
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceData {
    pub collections: Vec<Collection>,
    pub environments: Vec<Environment>,
    pub active_environment_id: Option<Uuid>,
    pub globals: Vec<EnvVariable>,
    pub cookies: Vec<CookieEntry>,
    pub history: Vec<HistoryEntry>,
    #[serde(default = "default_true")]
    pub dark_mode: bool,
    #[serde(default)]
    pub language: LanguagePreference,
    #[serde(default)]
    pub open_tabs: Vec<SavedTab>,
    #[serde(default)]
    pub active_tab: usize,
    #[serde(default)]
    pub horizontal_split: bool,
    #[serde(default = "default_split_fraction")]
    pub split_fraction: f32,
}

impl Default for WorkspaceData {
    fn default() -> Self {
        let mut demo_col = Collection::new("Exemplo - API Local / Demo");
        demo_col.description =
            "Coleção inicial de demonstração (100% local, sem nuvem)".to_string();
        demo_col.base_url = "https://jsonplaceholder.typicode.com".to_string();
        demo_col.variables = vec![CollectionVariable::new(
            "baseUrl",
            "https://jsonplaceholder.typicode.com",
        )];

        let mut posts_folder = Folder::new("Posts");

        let mut list_posts = ApiRequest::new(
            "Listar Posts",
            HttpMethod::Get,
            "{{baseUrl}}/posts?_limit=5",
        );
        list_posts.query_params = vec![KeyValue::new("_limit", "5")];
        list_posts.assertions = vec![Assertion::status_200()];
        posts_folder.requests.push(list_posts);

        let mut get_post = ApiRequest::new(
            "Buscar Post por ID",
            HttpMethod::Get,
            "{{baseUrl}}/posts/:id",
        );
        get_post.path_params = vec![KeyValue::new("id", "1")];
        get_post.assertions = vec![
            Assertion::status_200(),
            Assertion {
                enabled: true,
                kind: AssertionKind::JsonPathEquals,
                target: "id".to_string(),
                expected: "1".to_string(),
            },
        ];
        posts_folder.requests.push(get_post);

        let mut create_post = ApiRequest::new("Criar Post", HttpMethod::Post, "{{baseUrl}}/posts");
        create_post.headers.push(KeyValue::new(
            "Content-Type",
            "application/json; charset=UTF-8",
        ));
        create_post.body.mode = BodyMode::Raw;
        create_post.body.raw_type = RawContentType::Json;
        create_post.body.raw_content = serde_json::to_string_pretty(&serde_json::json!({
            "title": "Olá do Smeagol",
            "body": "Requisição enviada de um cliente 100% offline em Rust!",
            "userId": 1
        }))
        .unwrap_or_default();
        create_post.assertions = vec![Assertion {
            enabled: true,
            kind: AssertionKind::StatusIn2xx,
            target: String::new(),
            expected: String::new(),
        }];
        posts_folder.requests.push(create_post);

        let mut update_post = ApiRequest::new(
            "Atualizar Post (PATCH)",
            HttpMethod::Patch,
            "{{baseUrl}}/posts/1",
        );
        update_post.body.mode = BodyMode::Raw;
        update_post.body.raw_type = RawContentType::Json;
        update_post.body.raw_content = "{\n  \"title\": \"Título atualizado\"\n}".to_string();
        posts_folder.requests.push(update_post);

        let delete_post =
            ApiRequest::new("Remover Post", HttpMethod::Delete, "{{baseUrl}}/posts/1");
        posts_folder.requests.push(delete_post);

        demo_col.folders.push(posts_folder);

        let mut ws_req = ApiRequest::new(
            "WebSocket Echo",
            HttpMethod::WebSocket,
            "wss://echo.websocket.events",
        );
        ws_req.description = "Exemplo de conexão WebSocket ao vivo".to_string();
        demo_col.requests.push(ws_req);

        Self {
            collections: vec![demo_col],
            environments: Vec::new(),
            active_environment_id: None,
            globals: vec![EnvVariable::new("appName", "Smeagol")],
            cookies: Vec::new(),
            history: Vec::new(),
            dark_mode: true,
            language: LanguagePreference::Auto,
            open_tabs: Vec::new(),
            active_tab: 0,
            horizontal_split: false,
            split_fraction: default_split_fraction(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_request_folder_path_resolves_root_and_nested_branches() {
        let mut col = Collection::new("Minha API");
        let root_req = ApiRequest::new("Health", HttpMethod::Get, "https://api.local/health");
        let root_id = root_req.id;
        col.requests.push(root_req);

        let mut f1 = Folder::new("Galho 1");
        let f1_id = f1.id;
        let mut f2 = Folder::new("Galho 2");
        let f2_id = f2.id;
        let nested_req = ApiRequest::new("Listar", HttpMethod::Get, "https://api.local/items");
        let nested_id = nested_req.id;
        f2.requests.push(nested_req);
        f1.folders.push(f2);
        col.folders.push(f1);

        assert_eq!(col.find_request_folder_path(root_id), Some(vec![]));
        assert_eq!(
            col.find_request_folder_path(nested_id),
            Some(vec![
                (f1_id, "Galho 1".to_string()),
                (f2_id, "Galho 2".to_string()),
            ])
        );
        assert_eq!(col.find_request_folder_path(Uuid::new_v4()), None);
    }

    #[test]
    fn saved_example_from_live_response_captures_request_and_response() {
        let mut req = ApiRequest::new("Consulta CNH", HttpMethod::Post, "{{api_url}}/cnh");
        req.query_params.push(KeyValue::new("v", "4"));
        req.body.mode = BodyMode::Raw;
        req.body.raw_content = r#"{"cpf":"123"}"#.to_string();

        let resp = ApiResponse {
            status: 200,
            status_text: "OK".to_string(),
            duration_ms: 120,
            size_bytes: 17,
            headers: vec![("Content-Type".to_string(), "application/json".to_string())],
            cookies: Vec::new(),
            body_bytes: br#"{"status": true}"#.to_vec(),
            body_text: r#"{"status": true}"#.to_string(),
            content_type: "application/json".to_string(),
            final_url: "https://api.local/cnh?v=4".to_string(),
            http_version: "HTTP/1.1".to_string(),
            assertion_results: Vec::new(),
            timestamp: Utc::now(),
        };

        let ex = SavedExample::from_live_response(&req, &resp);
        assert_eq!(ex.status_code, Some(200));
        assert_eq!(ex.status_text, "OK");
        assert_eq!(ex.preview_language, "json");
        assert_eq!(ex.request_query_params.len(), 1);
        assert_eq!(ex.request_body, r#"{"cpf":"123"}"#);
        assert_eq!(ex.response_body, r#"{"status": true}"#);
    }

    #[test]
    fn duplicate_and_move_request_between_folders() {
        let mut col = Collection::new("c");
        let mut outer = Folder::new("outer");
        let mut inner = Folder::new("inner");
        let a = ApiRequest::new("a", HttpMethod::Get, "http://x/a");
        let b = ApiRequest::new("b", HttpMethod::Get, "http://x/b");
        let (a_id, b_id, inner_id) = (a.id, b.id, inner.id);
        inner.requests = vec![a, b];
        outer.folders.push(inner);
        col.folders.push(outer);

        // Duplicate stays in the same nested folder, right after the original.
        let dup = col.duplicate_request(a_id, "(Copy)").unwrap();
        assert_eq!(dup.name, "a (Copy)");
        let names: Vec<_> = col.folders[0].folders[0]
            .requests
            .iter()
            .map(|r| r.name.as_str())
            .collect();
        assert_eq!(names, ["a", "a (Copy)", "b"]);
        assert!(col.requests.is_empty());

        // Move to root, then back into the nested folder after `b`.
        let moved = col.take_request(a_id).unwrap();
        assert!(col.insert_request(None, moved, None).is_none());
        assert_eq!(col.requests[0].id, a_id);
        let moved = col.take_request(a_id).unwrap();
        assert!(
            col.insert_request(Some(inner_id), moved, Some(b_id))
                .is_none()
        );
        let ids: Vec<_> = col.folders[0].folders[0]
            .requests
            .iter()
            .map(|r| r.id)
            .collect();
        assert_eq!(ids, [dup.id, b_id, a_id]);

        // Unknown folder hands the request back.
        let moved = col.take_request(a_id).unwrap();
        assert!(
            col.insert_request(Some(Uuid::new_v4()), moved, None)
                .is_some()
        );
    }
}
