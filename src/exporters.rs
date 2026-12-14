use crate::i18n::tr;
use crate::models::{
    ApiKeyLocation, ApiRequest, AuthConfig, BodyMode, Collection, Folder, FormFieldKind,
    HttpMethod, KeyValue, RawContentType,
};
use crate::variables::{apply_path_params, interpolate};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    OpenApiYaml,
    OpenApiJson,
    CollectionV2Json,
    SmeagolYaml,
    SmeagolJson,
}

impl ExportFormat {
    pub fn label(&self) -> &'static str {
        match self {
            ExportFormat::OpenApiYaml => "OpenAPI 3.0 (YAML)",
            ExportFormat::OpenApiJson => "OpenAPI 3.0 (JSON)",
            ExportFormat::CollectionV2Json => "Collection v2.1 (JSON)",
            ExportFormat::SmeagolYaml => tr("Smeagol Native (YAML)", "Smeagol Nativo (YAML)"),
            ExportFormat::SmeagolJson => tr("Smeagol Native (JSON)", "Smeagol Nativo (JSON)"),
        }
    }

    pub fn extension(&self) -> &'static str {
        match self {
            ExportFormat::OpenApiYaml | ExportFormat::SmeagolYaml => "yaml",
            ExportFormat::OpenApiJson
            | ExportFormat::CollectionV2Json
            | ExportFormat::SmeagolJson => "json",
        }
    }

    pub fn all() -> [ExportFormat; 5] {
        [
            ExportFormat::OpenApiYaml,
            ExportFormat::OpenApiJson,
            ExportFormat::CollectionV2Json,
            ExportFormat::SmeagolYaml,
            ExportFormat::SmeagolJson,
        ]
    }
}

pub fn export_collection_to_string(
    collection: &Collection,
    format: ExportFormat,
) -> Result<String, String> {
    match format {
        ExportFormat::OpenApiJson => export_openapi_json(collection),
        ExportFormat::OpenApiYaml => export_openapi_yaml(collection),
        ExportFormat::CollectionV2Json => export_collection_v2_json(collection),
        ExportFormat::SmeagolYaml => {
            let sanitized = collection_for_export(collection);
            serde_yaml_ng::to_string(&sanitized)
                .map_err(|e| format!("Failed to serialize collection as YAML: {e}"))
        }
        ExportFormat::SmeagolJson => {
            let sanitized = collection_for_export(collection);
            serde_json::to_string_pretty(&sanitized)
                .map_err(|e| format!("Failed to serialize collection as JSON: {e}"))
        }
    }
}

pub fn export_collection_to_file(
    collection: &Collection,
    format: ExportFormat,
    path: &Path,
) -> Result<(), String> {
    let content = export_collection_to_string(collection, format)?;
    fs::write(path, content).map_err(|e| format!("Failed to write file '{}': {e}", path.display()))
}

/// Returns a copy of `collection` stripped of local-only `current_value` fields
/// so exported files only ever contain the shareable Initial `value`.
fn collection_for_export(collection: &Collection) -> Collection {
    let mut cloned = collection.clone();
    for v in &mut cloned.variables {
        v.current_value.clear();
    }
    cloned
}

// ============================================================================
// OpenAPI 3.0.3 Exporter (JSON & YAML)
// ============================================================================

pub fn build_openapi_value(collection: &Collection) -> Value {
    let base_url = determine_base_url(collection);
    let mut security_schemes: BTreeMap<String, Value> = BTreeMap::new();
    let mut root_security: Option<Vec<Value>> = None;

    if let Some((scheme_name, scheme_obj)) = auth_to_openapi_scheme(&collection.auth) {
        security_schemes.insert(scheme_name.clone(), scheme_obj);
        root_security = Some(vec![json!({ scheme_name: [] })]);
    }

    let mut paths_map: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
    let mut used_tags: Vec<String> = Vec::new();

    for (tag_opt, req) in collection.all_requests() {
        // Skip WebSocket or non-OpenAPI custom methods in OpenAPI paths
        let Some(method_lower) = openapi_method_key(&req.method) else {
            continue;
        };

        let mut path_str = extract_openapi_path(&req.url, &base_url);
        // Convert `:id` segments to `{id}` OpenAPI syntax
        path_str = convert_colon_params_to_braces(&path_str);

        let mut op = Map::new();
        op.insert("summary".to_string(), Value::String(req.name.clone()));
        if !req.description.trim().is_empty() {
            op.insert(
                "description".to_string(),
                Value::String(req.description.clone()),
            );
        }
        if let Some(tag) = tag_opt {
            if !used_tags.contains(&tag) {
                used_tags.push(tag.clone());
            }
            op.insert("tags".to_string(), json!([tag]));
        }

        // Parameters: path, query, header
        let mut params = Vec::new();
        for p in &req.path_params {
            if p.key.trim().is_empty() {
                continue;
            }
            let mut param_obj = json!({
                "name": p.key.trim(),
                "in": "path",
                "required": true,
                "schema": { "type": "string" }
            });
            if !p.description.is_empty() {
                param_obj["description"] = Value::String(p.description.clone());
            }
            if !p.value.is_empty() {
                param_obj["example"] = Value::String(p.value.clone());
            }
            params.push(param_obj);
        }
        for q in &req.query_params {
            if q.key.trim().is_empty() {
                continue;
            }
            let mut param_obj = json!({
                "name": q.key.trim(),
                "in": "query",
                "required": q.enabled,
                "schema": { "type": "string" }
            });
            if !q.description.is_empty() {
                param_obj["description"] = Value::String(q.description.clone());
            }
            if !q.value.is_empty() {
                param_obj["example"] = Value::String(q.value.clone());
            }
            params.push(param_obj);
        }
        for h in &req.headers {
            if !h.enabled || h.key.trim().is_empty() {
                continue;
            }
            let lower = h.key.trim().to_lowercase();
            // Skip standard auto headers in OpenAPI parameter list
            if matches!(
                lower.as_str(),
                "content-type" | "accept" | "authorization" | "user-agent"
            ) {
                continue;
            }
            let mut param_obj = json!({
                "name": h.key.trim(),
                "in": "header",
                "required": false,
                "schema": { "type": "string" }
            });
            if !h.description.is_empty() {
                param_obj["description"] = Value::String(h.description.clone());
            }
            if !h.value.is_empty() {
                param_obj["example"] = Value::String(h.value.clone());
            }
            params.push(param_obj);
        }
        if !params.is_empty() {
            op.insert("parameters".to_string(), Value::Array(params));
        }

        // Request-specific auth
        if !matches!(req.auth, AuthConfig::None | AuthConfig::Inherit) {
            if let Some((scheme_name, scheme_obj)) = auth_to_openapi_scheme(&req.auth) {
                security_schemes
                    .entry(scheme_name.clone())
                    .or_insert(scheme_obj);
                op.insert("security".to_string(), json!([{ scheme_name: [] }]));
            }
        }

        // Request Body
        if let Some(req_body) = build_openapi_request_body(req) {
            op.insert("requestBody".to_string(), req_body);
        }

        // Default 200 response (required by OpenAPI 3.0)
        op.insert(
            "responses".to_string(),
            json!({
                "200": {
                    "description": "Resposta bem-sucedida"
                }
            }),
        );

        paths_map
            .entry(path_str)
            .or_default()
            .insert(method_lower.to_string(), Value::Object(op));
    }

    let mut doc = Map::new();
    doc.insert("openapi".to_string(), Value::String("3.0.3".to_string()));

    let mut info = Map::new();
    info.insert("title".to_string(), Value::String(collection.name.clone()));
    info.insert("version".to_string(), Value::String("1.0.0".to_string()));
    if !collection.description.trim().is_empty() {
        info.insert(
            "description".to_string(),
            Value::String(collection.description.clone()),
        );
    }
    doc.insert("info".to_string(), Value::Object(info));

    if !base_url.is_empty() {
        doc.insert("servers".to_string(), json!([{ "url": base_url }]));
    }

    if !used_tags.is_empty() {
        let tags_val: Vec<Value> = used_tags
            .into_iter()
            .map(|t| json!({ "name": t }))
            .collect();
        doc.insert("tags".to_string(), Value::Array(tags_val));
    }

    if let Some(sec) = root_security {
        doc.insert("security".to_string(), Value::Array(sec));
    }

    let paths_obj: Map<String, Value> = paths_map
        .into_iter()
        .map(|(k, v)| (k, Value::Object(v)))
        .collect();
    doc.insert("paths".to_string(), Value::Object(paths_obj));

    if !security_schemes.is_empty() {
        let schemes_obj: Map<String, Value> = security_schemes.into_iter().collect();
        doc.insert(
            "components".to_string(),
            json!({ "securitySchemes": Value::Object(schemes_obj) }),
        );
    }

    Value::Object(doc)
}

pub fn export_openapi_json(collection: &Collection) -> Result<String, String> {
    let val = build_openapi_value(collection);
    serde_json::to_string_pretty(&val).map_err(|e| format!("Erro ao gerar OpenAPI JSON: {e}"))
}

pub fn export_openapi_yaml(collection: &Collection) -> Result<String, String> {
    let val = build_openapi_value(collection);
    serde_yaml_ng::to_string(&val).map_err(|e| format!("Erro ao gerar OpenAPI YAML: {e}"))
}

fn determine_base_url(collection: &Collection) -> String {
    if !collection.base_url.trim().is_empty() {
        return collection.base_url.trim().trim_end_matches('/').to_string();
    }
    if let Some(v) = collection
        .variables
        .iter()
        .find(|v| v.enabled && v.key == "baseUrl" && !v.value.trim().is_empty())
    {
        return v.value.trim().trim_end_matches('/').to_string();
    }
    // Infer from first HTTP request with an absolute URL
    for (_, req) in collection.all_requests() {
        if let Ok(parsed) = url::Url::parse(req.url.trim()) {
            let mut origin = format!("{}://{}", parsed.scheme(), parsed.host_str().unwrap_or(""));
            if let Some(port) = parsed.port() {
                origin.push_str(&format!(":{port}"));
            }
            return origin;
        }
    }
    "http://localhost:8080".to_string()
}

fn extract_openapi_path(raw_url: &str, base_url: &str) -> String {
    let without_query = raw_url.trim().split(['?', '#']).next().unwrap_or("");
    let stripped = without_query.strip_prefix("{{baseUrl}}").or_else(|| {
        if !base_url.is_empty() {
            without_query.strip_prefix(base_url)
        } else {
            None
        }
    });

    let path = if let Some(s) = stripped {
        s.to_string()
    } else if let Ok(parsed) = url::Url::parse(without_query) {
        parsed.path().to_string()
    } else {
        without_query.to_string()
    };

    if path.is_empty() {
        "/".to_string()
    } else if path.starts_with('/') {
        path
    } else {
        format!("/{path}")
    }
}

fn convert_colon_params_to_braces(path: &str) -> String {
    let segments: Vec<String> = path
        .split('/')
        .map(|seg| {
            if let Some(name) = seg.strip_prefix(':') {
                if !name.is_empty() {
                    return format!("{{{name}}}");
                }
            }
            seg.to_string()
        })
        .collect();
    segments.join("/")
}

fn openapi_method_key(method: &HttpMethod) -> Option<&'static str> {
    match method {
        HttpMethod::Get => Some("get"),
        HttpMethod::Post => Some("post"),
        HttpMethod::Put => Some("put"),
        HttpMethod::Patch => Some("patch"),
        HttpMethod::Delete => Some("delete"),
        HttpMethod::Head => Some("head"),
        HttpMethod::Options => Some("options"),
        HttpMethod::Trace => Some("trace"),
        _ => None,
    }
}

fn auth_to_openapi_scheme(auth: &AuthConfig) -> Option<(String, Value)> {
    match auth {
        AuthConfig::Bearer { .. } => Some((
            "bearerAuth".to_string(),
            json!({
                "type": "http",
                "scheme": "bearer"
            }),
        )),
        AuthConfig::Basic { .. } => Some((
            "basicAuth".to_string(),
            json!({
                "type": "http",
                "scheme": "basic"
            }),
        )),
        AuthConfig::ApiKey { key, location, .. } => {
            let name = if key.trim().is_empty() {
                "X-API-Key"
            } else {
                key.trim()
            };
            let loc = match location {
                ApiKeyLocation::Header => "header",
                ApiKeyLocation::Query => "query",
            };
            Some((
                "apiKeyAuth".to_string(),
                json!({
                    "type": "apiKey",
                    "name": name,
                    "in": loc
                }),
            ))
        }
        AuthConfig::OAuth2 { .. } => Some((
            "oauth2Auth".to_string(),
            json!({
                "type": "http",
                "scheme": "bearer"
            }),
        )),
        AuthConfig::None | AuthConfig::Inherit => None,
    }
}

fn build_openapi_request_body(req: &ApiRequest) -> Option<Value> {
    match req.body.mode {
        BodyMode::None => None,
        BodyMode::Raw => {
            let mime = req.body.raw_type.mime_type();
            if req.body.raw_type == RawContentType::Json {
                if let Ok(parsed) = serde_json::from_str::<Value>(&req.body.raw_content) {
                    let schema = infer_json_schema(&parsed);
                    return Some(json!({
                        "required": true,
                        "content": {
                            mime: {
                                "schema": schema,
                                "example": parsed
                            }
                        }
                    }));
                }
            }
            Some(json!({
                "required": true,
                "content": {
                    mime: {
                        "schema": { "type": "string" },
                        "example": req.body.raw_content
                    }
                }
            }))
        }
        BodyMode::UrlEncoded => {
            let mut props = Map::new();
            for kv in &req.body.url_encoded {
                if kv.key.trim().is_empty() {
                    continue;
                }
                props.insert(
                    kv.key.trim().to_string(),
                    json!({ "type": "string", "example": kv.value }),
                );
            }
            Some(json!({
                "required": true,
                "content": {
                    "application/x-www-form-urlencoded": {
                        "schema": {
                            "type": "object",
                            "properties": Value::Object(props)
                        }
                    }
                }
            }))
        }
        BodyMode::Multipart => {
            let mut props = Map::new();
            for f in &req.body.multipart {
                if f.key.trim().is_empty() {
                    continue;
                }
                let prop = match f.kind {
                    FormFieldKind::File => json!({ "type": "string", "format": "binary" }),
                    FormFieldKind::Text => json!({ "type": "string", "example": f.value }),
                };
                props.insert(f.key.trim().to_string(), prop);
            }
            Some(json!({
                "required": true,
                "content": {
                    "multipart/form-data": {
                        "schema": {
                            "type": "object",
                            "properties": Value::Object(props)
                        }
                    }
                }
            }))
        }
        BodyMode::Binary => Some(json!({
            "required": true,
            "content": {
                "application/octet-stream": {
                    "schema": { "type": "string", "format": "binary" }
                }
            }
        })),
        BodyMode::GraphQl => {
            let vars: Value =
                serde_json::from_str(&req.body.graphql_variables).unwrap_or_else(|_| json!({}));
            Some(json!({
                "required": true,
                "content": {
                    "application/json": {
                        "schema": {
                            "type": "object",
                            "properties": {
                                "query": { "type": "string" },
                                "variables": { "type": "object" }
                            }
                        },
                        "example": {
                            "query": req.body.graphql_query,
                            "variables": vars
                        }
                    }
                }
            }))
        }
    }
}

fn infer_json_schema(val: &Value) -> Value {
    match val {
        Value::Null => json!({ "type": "string", "nullable": true }),
        Value::Bool(_) => json!({ "type": "boolean" }),
        Value::Number(n) => {
            if n.is_i64() || n.is_u64() {
                json!({ "type": "integer" })
            } else {
                json!({ "type": "number" })
            }
        }
        Value::String(_) => json!({ "type": "string" }),
        Value::Array(arr) => {
            let item_schema = arr
                .first()
                .map(infer_json_schema)
                .unwrap_or_else(|| json!({ "type": "string" }));
            json!({ "type": "array", "items": item_schema })
        }
        Value::Object(map) => {
            let mut props = Map::new();
            for (k, v) in map {
                props.insert(k.clone(), infer_json_schema(v));
            }
            json!({ "type": "object", "properties": Value::Object(props) })
        }
    }
}

// ============================================================================
// Collection v2.1 (JSON) Exporter
// ============================================================================

pub fn export_collection_v2_json(collection: &Collection) -> Result<String, String> {
    let mut items = Vec::new();
    for folder in &collection.folders {
        items.push(folder_to_collection_v2(folder));
    }
    for req in &collection.requests {
        items.push(request_to_collection_v2(req));
    }

    let vars: Vec<Value> = collection
        .variables
        .iter()
        .map(|v| {
            json!({
                "key": v.key,
                "value": v.value,
                "disabled": !v.enabled
            })
        })
        .collect();

    let mut root = json!({
        "info": {
            "id": collection.id.to_string(),
            "name": collection.name,
            "description": collection.description,
            "schema": "collection/v2.1.0"
        },
        "item": items,
        "variable": vars
    });

    if let Some(auth_val) = auth_to_collection_v2(&collection.auth) {
        root["auth"] = auth_val;
    }

    serde_json::to_string_pretty(&root)
        .map_err(|e| format!("Failed to generate Collection v2.1 JSON: {e}"))
}

fn folder_to_collection_v2(folder: &Folder) -> Value {
    let mut items = Vec::new();
    for sub in &folder.folders {
        items.push(folder_to_collection_v2(sub));
    }
    for req in &folder.requests {
        items.push(request_to_collection_v2(req));
    }
    let mut obj = json!({
        "name": folder.name,
        "item": items
    });
    if !folder.description.trim().is_empty() {
        obj["description"] = Value::String(folder.description.clone());
    }
    obj
}

fn request_to_collection_v2(req: &ApiRequest) -> Value {
    let headers: Vec<Value> = req
        .headers
        .iter()
        .map(|h| {
            json!({
                "key": h.key,
                "value": h.value,
                "description": h.description,
                "disabled": !h.enabled
            })
        })
        .collect();

    let query: Vec<Value> = req
        .query_params
        .iter()
        .map(|q| {
            json!({
                "key": q.key,
                "value": q.value,
                "description": q.description,
                "disabled": !q.enabled
            })
        })
        .collect();

    let path_vars: Vec<Value> = req
        .path_params
        .iter()
        .map(|p| {
            json!({
                "key": p.key,
                "value": p.value,
                "description": p.description
            })
        })
        .collect();

    let mut req_obj = json!({
        "method": req.method.as_str(),
        "header": headers,
        "url": {
            "raw": req.url,
            "query": query,
            "variable": path_vars
        },
        "description": req.description
    });

    if let Some(auth_val) = auth_to_collection_v2(&req.auth) {
        req_obj["auth"] = auth_val;
    }

    if let Some(body_val) = body_to_collection_v2(req) {
        req_obj["body"] = body_val;
    }

    let responses: Vec<Value> = req
        .examples
        .iter()
        .map(|ex| {
            let ex_req_headers: Vec<Value> = ex
                .request_headers
                .iter()
                .map(|h| {
                    json!({
                        "key": h.key,
                        "value": h.value,
                        "description": h.description,
                        "disabled": !h.enabled
                    })
                })
                .collect();
            let ex_resp_headers: Vec<Value> = ex
                .response_headers
                .iter()
                .map(|h| {
                    json!({
                        "key": h.key,
                        "value": h.value,
                        "description": h.description
                    })
                })
                .collect();

            let ex_req_query: Vec<Value> = ex
                .request_query_params
                .iter()
                .map(|q| {
                    json!({
                        "key": q.key,
                        "value": q.value,
                        "description": q.description,
                        "disabled": !q.enabled
                    })
                })
                .collect();
            let mut orig_req = json!({
                "method": ex.request_method.as_str(),
                "header": ex_req_headers,
                "url": {
                    "raw": ex.request_url,
                    "query": ex_req_query
                }
            });
            if !ex.request_body.is_empty() {
                orig_req["body"] = json!({
                    "mode": "raw",
                    "raw": ex.request_body
                });
            }

            let mut resp_obj = json!({
                "name": ex.name,
                "originalRequest": orig_req,
                "status": ex.status_text,
                "header": ex_resp_headers,
                "body": ex.response_body
            });
            if let Some(code) = ex.status_code {
                resp_obj["code"] = json!(code);
            }
            if !ex.preview_language.is_empty() {
                resp_obj["previewLanguage"] = json!(ex.preview_language);
            }
            resp_obj
        })
        .collect();

    let mut item_obj = json!({
        "name": req.name,
        "request": req_obj
    });
    if !responses.is_empty() {
        item_obj["response"] = Value::Array(responses);
    }
    item_obj
}

fn auth_to_collection_v2(auth: &AuthConfig) -> Option<Value> {
    match auth {
        AuthConfig::None | AuthConfig::Inherit => None,
        AuthConfig::Bearer { token } => Some(json!({
            "type": "bearer",
            "bearer": [{ "key": "token", "value": token, "type": "string" }]
        })),
        AuthConfig::Basic { username, password } => Some(json!({
            "type": "basic",
            "basic": [
                { "key": "username", "value": username, "type": "string" },
                { "key": "password", "value": password, "type": "string" }
            ]
        })),
        AuthConfig::ApiKey {
            key,
            value,
            location,
        } => Some(json!({
            "type": "apikey",
            "apikey": [
                { "key": "key", "value": key, "type": "string" },
                { "key": "value", "value": value, "type": "string" },
                { "key": "in", "value": match location { ApiKeyLocation::Header => "header", ApiKeyLocation::Query => "query" }, "type": "string" }
            ]
        })),
        AuthConfig::OAuth2 {
            token,
            header_prefix,
        } => Some(json!({
            "type": "oauth2",
            "oauth2": [
                { "key": "accessToken", "value": token, "type": "string" },
                { "key": "headerPrefix", "value": header_prefix, "type": "string" }
            ]
        })),
    }
}

fn body_to_collection_v2(req: &ApiRequest) -> Option<Value> {
    match req.body.mode {
        BodyMode::None => None,
        BodyMode::Raw => Some(json!({
            "mode": "raw",
            "raw": req.body.raw_content,
            "options": {
                "raw": {
                    "language": match req.body.raw_type {
                        RawContentType::Json => "json",
                        RawContentType::Xml => "xml",
                        RawContentType::Html => "html",
                        RawContentType::JavaScript => "javascript",
                        RawContentType::Text => "text",
                    }
                }
            }
        })),
        BodyMode::UrlEncoded => {
            let list: Vec<Value> = req
                .body
                .url_encoded
                .iter()
                .map(|kv| {
                    json!({
                        "key": kv.key,
                        "value": kv.value,
                        "disabled": !kv.enabled
                    })
                })
                .collect();
            Some(json!({ "mode": "urlencoded", "urlencoded": list }))
        }
        BodyMode::Multipart => {
            let list: Vec<Value> = req
                .body
                .multipart
                .iter()
                .map(|f| match f.kind {
                    FormFieldKind::Text => json!({
                        "key": f.key,
                        "value": f.value,
                        "type": "text",
                        "disabled": !f.enabled
                    }),
                    FormFieldKind::File => json!({
                        "key": f.key,
                        "src": f.value,
                        "type": "file",
                        "disabled": !f.enabled
                    }),
                })
                .collect();
            Some(json!({ "mode": "formdata", "formdata": list }))
        }
        BodyMode::Binary => Some(json!({
            "mode": "file",
            "file": { "src": req.body.binary_path }
        })),
        BodyMode::GraphQl => Some(json!({
            "mode": "graphql",
            "graphql": {
                "query": req.body.graphql_query,
                "variables": req.body.graphql_variables
            }
        })),
    }
}

// ============================================================================
// cURL Command Generator
// ============================================================================

pub fn export_curl(
    req: &ApiRequest,
    vars: &HashMap<String, String>,
    inherited_auth: &AuthConfig,
    inherited_headers: &[KeyValue],
) -> String {
    let mut parts = vec![format!("curl -X {}", req.method.as_str())];

    let resolved_url =
        apply_path_params(&interpolate(req.url.trim(), vars), &req.path_params, vars);
    parts.push(shell_quote(&resolved_url));

    if !req.settings.verify_ssl {
        parts.push("-k".to_string());
    }
    if req.settings.follow_redirects {
        parts.push("-L".to_string());
    }

    // Emit collection-level inherited headers unless overridden by request-level headers
    for h in inherited_headers {
        if h.enabled && !h.key.trim().is_empty() {
            let k = interpolate(h.key.trim(), vars);
            let overridden = req
                .headers
                .iter()
                .any(|rh| rh.enabled && interpolate(rh.key.trim(), vars).eq_ignore_ascii_case(&k));
            if !overridden {
                let v = interpolate(&h.value, vars);
                parts.push(format!("-H {}", shell_quote(&format!("{k}: {v}"))));
            }
        }
    }

    for h in &req.headers {
        if h.enabled && !h.key.trim().is_empty() {
            let k = interpolate(h.key.trim(), vars);
            let v = interpolate(&h.value, vars);
            parts.push(format!("-H {}", shell_quote(&format!("{k}: {v}"))));
        }
    }

    let eff_auth = match &req.auth {
        AuthConfig::Inherit => inherited_auth,
        other => other,
    };
    match eff_auth {
        AuthConfig::Bearer { token } => {
            let t = interpolate(token, vars);
            parts.push(format!(
                "-H {}",
                shell_quote(&format!("Authorization: Bearer {t}"))
            ));
        }
        AuthConfig::Basic { username, password } => {
            let u = interpolate(username, vars);
            let p = interpolate(password, vars);
            parts.push(format!("-u {}", shell_quote(&format!("{u}:{p}"))));
        }
        AuthConfig::ApiKey {
            key,
            value,
            location: ApiKeyLocation::Header,
        } => {
            let k = interpolate(key, vars);
            let v = interpolate(value, vars);
            parts.push(format!("-H {}", shell_quote(&format!("{k}: {v}"))));
        }
        AuthConfig::OAuth2 {
            token,
            header_prefix,
        } => {
            let t = interpolate(token, vars);
            let p = interpolate(header_prefix, vars);
            parts.push(format!(
                "-H {}",
                shell_quote(&format!("Authorization: {p} {t}"))
            ));
        }
        _ => {}
    }

    match req.body.mode {
        BodyMode::None => {}
        BodyMode::Raw => {
            let body = interpolate(&req.body.raw_content, vars);
            parts.push(format!("--data-raw {}", shell_quote(&body)));
        }
        BodyMode::UrlEncoded => {
            for kv in &req.body.url_encoded {
                if kv.enabled && !kv.key.trim().is_empty() {
                    let k = interpolate(kv.key.trim(), vars);
                    let v = interpolate(&kv.value, vars);
                    parts.push(format!(
                        "--data-urlencode {}",
                        shell_quote(&format!("{k}={v}"))
                    ));
                }
            }
        }
        BodyMode::Multipart => {
            for f in &req.body.multipart {
                if f.enabled && !f.key.trim().is_empty() {
                    let k = interpolate(f.key.trim(), vars);
                    let v = interpolate(&f.value, vars);
                    match f.kind {
                        FormFieldKind::Text => {
                            parts.push(format!("-F {}", shell_quote(&format!("{k}={v}"))));
                        }
                        FormFieldKind::File => {
                            parts.push(format!("-F {}", shell_quote(&format!("{k}=@{v}"))));
                        }
                    }
                }
            }
        }
        BodyMode::Binary => {
            let p = interpolate(&req.body.binary_path, vars);
            parts.push(format!("--data-binary {}", shell_quote(&format!("@{p}"))));
        }
        BodyMode::GraphQl => {
            let query = interpolate(&req.body.graphql_query, vars);
            let vars_val: Value =
                serde_json::from_str(&interpolate(&req.body.graphql_variables, vars))
                    .unwrap_or_else(|_| json!({}));
            let payload = json!({ "query": query, "variables": vars_val }).to_string();
            parts.push(format!("--data-raw {}", shell_quote(&payload)));
        }
    }

    parts.join(" \\\n  ")
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}
