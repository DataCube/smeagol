use crate::models::{
    ApiKeyLocation, ApiRequest, AuthConfig, BodyMode, Collection, CollectionVariable, Folder,
    FormDataField, FormFieldKind, HttpMethod, KeyValue, RawContentType, RequestBody,
};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetectedFormat {
    OpenApi3,
    Swagger2,
    PostmanV2,
    SmeagolNative,
}

impl DetectedFormat {
    pub fn label(&self) -> &'static str {
        match self {
            DetectedFormat::OpenApi3 => "OpenAPI 3.x",
            DetectedFormat::Swagger2 => "Swagger 2.0",
            DetectedFormat::PostmanV2 => "Postman Collection v2",
            DetectedFormat::SmeagolNative => "Coleção Smeagol",
        }
    }
}

pub fn import_collection_from_file(path: &Path) -> Result<(Collection, DetectedFormat), String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("Falha ao ler arquivo '{}': {e}", path.display()))?;
    import_collection_from_str(&raw)
}

/// Auto-detects JSON or YAML and parses OpenAPI 3.x, Swagger 2.0, Postman v2.x, or Smeagol native Collection.
pub fn import_collection_from_str(content: &str) -> Result<(Collection, DetectedFormat), String> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Err("Conteúdo vazio para importação.".to_string());
    }

    // Parse as JSON first if it starts with '{', otherwise try YAML (which is also a superset of JSON).
    // Note: Smeagol native YAML may contain YAML tags (e.g. `!Bearer`), which `serde_json::Value`
    // doesn't accept, so if generic Value parsing fails we fall back to direct `Collection` YAML parsing.
    let root_res: Result<Value, String> = if trimmed.starts_with('{') {
        serde_json::from_str(trimmed)
            .or_else(|_| serde_yaml_ng::from_str::<Value>(trimmed))
            .map_err(|e| format!("Falha ao analisar JSON/YAML: {e}"))
    } else {
        serde_yaml_ng::from_str::<Value>(trimmed)
            .or_else(|_| serde_json::from_str::<Value>(trimmed))
            .map_err(|e| format!("Falha ao analisar YAML/JSON: {e}"))
    };

    let root = match root_res {
        Ok(val) => val,
        Err(err) => {
            if let Ok(col) = serde_yaml_ng::from_str::<Collection>(trimmed) {
                return Ok((col, DetectedFormat::SmeagolNative));
            }
            return Err(err);
        }
    };

    // Detect format
    if root.get("openapi").is_some() {
        let col = parse_openapi3(&root)?;
        return Ok((col, DetectedFormat::OpenApi3));
    }
    if root.get("swagger").is_some() {
        let col = parse_swagger2(&root)?;
        return Ok((col, DetectedFormat::Swagger2));
    }
    if root.get("info").and_then(|i| i.get("_postman_id")).is_some()
        || root
            .get("info")
            .and_then(|i| i.get("schema"))
            .and_then(|s| s.as_str())
            .map(|s| s.contains("getpostman.com"))
            .unwrap_or(false)
        || (root.get("info").is_some() && root.get("item").and_then(|v| v.as_array()).is_some())
    {
        let col = parse_postman_v2(&root)?;
        return Ok((col, DetectedFormat::PostmanV2));
    }

    // Try native Smeagol Collection
    if let Ok(col) = serde_json::from_value::<Collection>(root.clone()) {
        return Ok((col, DetectedFormat::SmeagolNative));
    }

    Err("Formato não reconhecido. Suportados: OpenAPI 3.0/3.1 (YAML/JSON), Swagger 2.0 (YAML/JSON), Postman Collection v2.1 (JSON) e Coleção Smeagol (YAML/JSON).".to_string())
}

// ============================================================================
// OpenAPI 3.0 / 3.1 Importer
// ============================================================================

fn parse_openapi3(root: &Value) -> Result<Collection, String> {
    let title = root
        .pointer("/info/title")
        .and_then(Value::as_str)
        .unwrap_or("API OpenAPI Importada");
    let description = root
        .pointer("/info/description")
        .and_then(Value::as_str)
        .unwrap_or("");

    let mut collection = Collection::new(title);
    collection.description = description.to_string();

    // Parse first server URL and substitute server variables with defaults
    let base_url = extract_openapi3_server_url(root);
    collection.base_url = base_url.clone();
    if !base_url.is_empty() {
        collection
            .variables
            .push(CollectionVariable::new("baseUrl", base_url.clone()));
    }

    // Parse security schemes
    let security_schemes = parse_openapi3_security_schemes(root);
    if let Some(root_auth) = resolve_security_requirement(root.get("security"), &security_schemes) {
        collection.auth = root_auth;
    }

    let paths = root
        .get("paths")
        .and_then(Value::as_object)
        .ok_or_else(|| "Especificação OpenAPI não contém objeto 'paths'.".to_string())?;

    let mut tagged_folders: BTreeMap<String, Vec<ApiRequest>> = BTreeMap::new();
    let http_methods = [
        ("get", HttpMethod::Get),
        ("post", HttpMethod::Post),
        ("put", HttpMethod::Put),
        ("patch", HttpMethod::Patch),
        ("delete", HttpMethod::Delete),
        ("head", HttpMethod::Head),
        ("options", HttpMethod::Options),
        ("trace", HttpMethod::Trace),
    ];

    for (path_key, path_item_raw) in paths {
        let path_item = resolve_ref(root, path_item_raw, 0);
        let Some(path_obj) = path_item.as_object() else {
            continue;
        };

        let path_level_params = path_obj
            .get("parameters")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        for (method_key, method_enum) in &http_methods {
            let Some(op_raw) = path_obj.get(*method_key) else {
                continue;
            };
            let op = resolve_ref(root, op_raw, 0);

            let req_name = op
                .get("summary")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .or_else(|| op.get("operationId").and_then(Value::as_str))
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("{} {}", method_enum.as_str(), path_key));

            let req_desc = op
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();

            let url_prefix = if base_url.is_empty() {
                String::new()
            } else {
                "{{baseUrl}}".to_string()
            };
            let full_url = if path_key.starts_with('/') {
                format!("{url_prefix}{path_key}")
            } else {
                format!("{url_prefix}/{path_key}")
            };

            let mut req = ApiRequest::new(req_name, method_enum.clone(), full_url);
            req.description = req_desc;

            // Merge path-level and operation-level parameters
            let mut combined_params = path_level_params.clone();
            if let Some(op_params) = op.get("parameters").and_then(Value::as_array) {
                combined_params.extend(op_params.iter().cloned());
            }

            for param_raw in &combined_params {
                let param = resolve_ref(root, param_raw, 0);
                let p_name = param.get("name").and_then(Value::as_str).unwrap_or("");
                let p_in = param.get("in").and_then(Value::as_str).unwrap_or("");
                if p_name.is_empty() {
                    continue;
                }
                let p_desc = param
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let required = param
                    .get("required")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let example_val = extract_param_example(root, &param);

                let kv = KeyValue {
                    enabled: required || !example_val.is_empty() || p_in == "path",
                    key: p_name.to_string(),
                    value: example_val,
                    description: p_desc,
                };

                match p_in {
                    "query" => upsert_kv(&mut req.query_params, kv),
                    "header" => upsert_kv(&mut req.headers, kv),
                    "path" => upsert_kv(&mut req.path_params, kv),
                    _ => {}
                }
            }

            // Operation security or inherit from collection
            if let Some(op_sec) = op.get("security") {
                if let Some(auth) = resolve_security_requirement(Some(op_sec), &security_schemes) {
                    req.auth = auth;
                }
            } else if !matches!(collection.auth, AuthConfig::None) {
                req.auth = AuthConfig::Inherit;
            }

            // Request Body
            if let Some(body_raw) = op.get("requestBody") {
                let body_obj = resolve_ref(root, body_raw, 0);
                parse_openapi3_request_body(root, &body_obj, &mut req);
            }

            // Place in folder by first tag
            let tag = op
                .get("tags")
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());

            match tag {
                Some(t) => tagged_folders.entry(t).or_default().push(req),
                None => collection.requests.push(req),
            }
        }
    }

    for (tag_name, reqs) in tagged_folders {
        let mut folder = Folder::new(tag_name);
        folder.requests = reqs;
        collection.folders.push(folder);
    }

    Ok(collection)
}

fn extract_openapi3_server_url(root: &Value) -> String {
    let Some(server) = root
        .get("servers")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
    else {
        return String::new();
    };
    let mut url = server
        .get("url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim_end_matches('/')
        .to_string();

    if let Some(vars) = server.get("variables").and_then(Value::as_object) {
        for (var_name, var_def) in vars {
            if let Some(default_val) = var_def.get("default").and_then(Value::as_str) {
                url = url.replace(&format!("{{{var_name}}}"), default_val);
            }
        }
    }
    url
}

fn parse_openapi3_security_schemes(root: &Value) -> BTreeMap<String, AuthConfig> {
    let mut map = BTreeMap::new();
    let Some(schemes) = root
        .pointer("/components/securitySchemes")
        .and_then(Value::as_object)
    else {
        return map;
    };

    for (name, scheme_raw) in schemes {
        let scheme = resolve_ref(root, scheme_raw, 0);
        let stype = scheme.get("type").and_then(Value::as_str).unwrap_or("");
        let auth = match stype {
            "http" => {
                let http_scheme = scheme
                    .get("scheme")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_lowercase();
                if http_scheme == "bearer" {
                    AuthConfig::Bearer {
                        token: "{{token}}".to_string(),
                    }
                } else if http_scheme == "basic" {
                    AuthConfig::Basic {
                        username: "{{username}}".to_string(),
                        password: "{{password}}".to_string(),
                    }
                } else {
                    AuthConfig::None
                }
            }
            "apiKey" => {
                let key_name = scheme
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("X-API-Key")
                    .to_string();
                let location = match scheme.get("in").and_then(Value::as_str) {
                    Some("query") => ApiKeyLocation::Query,
                    _ => ApiKeyLocation::Header,
                };
                AuthConfig::ApiKey {
                    key: key_name,
                    value: "{{apiKey}}".to_string(),
                    location,
                }
            }
            "oauth2" | "openIdConnect" => AuthConfig::OAuth2 {
                token: "{{oauthToken}}".to_string(),
                header_prefix: "Bearer".to_string(),
            },
            _ => AuthConfig::None,
        };
        if !matches!(auth, AuthConfig::None) {
            map.insert(name.clone(), auth);
        }
    }
    map
}

fn resolve_security_requirement(
    security: Option<&Value>,
    schemes: &BTreeMap<String, AuthConfig>,
) -> Option<AuthConfig> {
    let arr = security?.as_array()?;
    for item in arr {
        if let Some(obj) = item.as_object() {
            for key in obj.keys() {
                if let Some(auth) = schemes.get(key) {
                    return Some(auth.clone());
                }
            }
        }
    }
    None
}

fn parse_openapi3_request_body(root: &Value, body_obj: &Value, req: &mut ApiRequest) {
    let Some(content) = body_obj.get("content").and_then(Value::as_object) else {
        return;
    };

    // Prioritize JSON, then urlencoded, then multipart, then xml/text/binary
    if let Some((mime, media)) = content
        .iter()
        .find(|(k, _)| k.contains("json"))
    {
        upsert_kv(&mut req.headers, KeyValue::new("Content-Type", mime.clone()));
        req.body.mode = BodyMode::Raw;
        req.body.raw_type = RawContentType::Json;
        let example = extract_media_example(root, media);
        req.body.raw_content =
            serde_json::to_string_pretty(&example).unwrap_or_else(|_| "{}".to_string());
    } else if let Some((_, media)) = content
        .iter()
        .find(|(k, _)| k.contains("x-www-form-urlencoded"))
    {
        req.body.mode = BodyMode::UrlEncoded;
        if let Some(schema) = media.get("schema") {
            let resolved = resolve_ref(root, schema, 0);
            if let Some(props) = resolved.get("properties").and_then(Value::as_object) {
                for (k, prop_schema) in props {
                    let v = scalar_example(root, prop_schema);
                    req.body.url_encoded.push(KeyValue::new(k.clone(), v));
                }
            }
        }
    } else if let Some((_, media)) = content.iter().find(|(k, _)| k.contains("multipart/form-data"))
    {
        req.body.mode = BodyMode::Multipart;
        if let Some(schema) = media.get("schema") {
            let resolved = resolve_ref(root, schema, 0);
            if let Some(props) = resolved.get("properties").and_then(Value::as_object) {
                for (k, prop_schema) in props {
                    let p_res = resolve_ref(root, prop_schema, 0);
                    let is_binary = p_res.get("format").and_then(Value::as_str) == Some("binary");
                    if is_binary {
                        req.body.multipart.push(FormDataField::file(k.clone(), ""));
                    } else {
                        let v = scalar_example(root, &p_res);
                        req.body.multipart.push(FormDataField::text(k.clone(), v));
                    }
                }
            }
        }
    } else if let Some((mime, media)) = content.iter().find(|(k, _)| k.contains("xml")) {
        upsert_kv(&mut req.headers, KeyValue::new("Content-Type", mime.clone()));
        req.body.mode = BodyMode::Raw;
        req.body.raw_type = RawContentType::Xml;
        req.body.raw_content = media
            .get("example")
            .and_then(Value::as_str)
            .unwrap_or("<root></root>")
            .to_string();
    } else if let Some((mime, media)) = content.iter().next() {
        if mime.contains("octet-stream") {
            req.body.mode = BodyMode::Binary;
        } else {
            upsert_kv(&mut req.headers, KeyValue::new("Content-Type", mime.clone()));
            req.body.mode = BodyMode::Raw;
            req.body.raw_type = RawContentType::Text;
            let ex = extract_media_example(root, media);
            req.body.raw_content = match ex {
                Value::String(s) => s,
                other => other.to_string(),
            };
        }
    }
}

fn extract_media_example(root: &Value, media: &Value) -> Value {
    if let Some(ex) = media.get("example") {
        return ex.clone();
    }
    if let Some(examples) = media.get("examples").and_then(Value::as_object) {
        if let Some(first) = examples.values().next() {
            let resolved = resolve_ref(root, first, 0);
            if let Some(val) = resolved.get("value") {
                return val.clone();
            }
        }
    }
    if let Some(schema) = media.get("schema") {
        let mut seen = HashSet::new();
        return synthesize_from_schema(root, schema, &mut seen, 0);
    }
    Value::Object(serde_json::Map::new())
}

// ============================================================================
// Swagger 2.0 Importer
// ============================================================================

fn parse_swagger2(root: &Value) -> Result<Collection, String> {
    let title = root
        .pointer("/info/title")
        .and_then(Value::as_str)
        .unwrap_or("API Swagger 2.0 Importada");
    let description = root
        .pointer("/info/description")
        .and_then(Value::as_str)
        .unwrap_or("");

    let mut collection = Collection::new(title);
    collection.description = description.to_string();

    let scheme = root
        .get("schemes")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(Value::as_str)
        .unwrap_or("https");
    let host = root.get("host").and_then(Value::as_str).unwrap_or("");
    let base_path = root
        .get("basePath")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim_end_matches('/');

    let base_url = if !host.is_empty() {
        format!("{scheme}://{host}{base_path}")
    } else {
        base_path.to_string()
    };
    collection.base_url = base_url.clone();
    if !base_url.is_empty() {
        collection
            .variables
            .push(CollectionVariable::new("baseUrl", base_url.clone()));
    }

    // Security definitions
    let mut security_schemes = BTreeMap::new();
    if let Some(defs) = root.get("securityDefinitions").and_then(Value::as_object) {
        for (name, def) in defs {
            let auth = match def.get("type").and_then(Value::as_str).unwrap_or("") {
                "basic" => AuthConfig::Basic {
                    username: "{{username}}".to_string(),
                    password: "{{password}}".to_string(),
                },
                "apiKey" => AuthConfig::ApiKey {
                    key: def
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("X-API-Key")
                        .to_string(),
                    value: "{{apiKey}}".to_string(),
                    location: match def.get("in").and_then(Value::as_str) {
                        Some("query") => ApiKeyLocation::Query,
                        _ => ApiKeyLocation::Header,
                    },
                },
                "oauth2" => AuthConfig::OAuth2 {
                    token: "{{oauthToken}}".to_string(),
                    header_prefix: "Bearer".to_string(),
                },
                _ => AuthConfig::None,
            };
            if !matches!(auth, AuthConfig::None) {
                security_schemes.insert(name.clone(), auth);
            }
        }
    }
    if let Some(root_auth) = resolve_security_requirement(root.get("security"), &security_schemes) {
        collection.auth = root_auth;
    }

    let paths = root
        .get("paths")
        .and_then(Value::as_object)
        .ok_or_else(|| "Especificação Swagger 2.0 não contém objeto 'paths'.".to_string())?;

    let mut tagged_folders: BTreeMap<String, Vec<ApiRequest>> = BTreeMap::new();
    let http_methods = [
        ("get", HttpMethod::Get),
        ("post", HttpMethod::Post),
        ("put", HttpMethod::Put),
        ("patch", HttpMethod::Patch),
        ("delete", HttpMethod::Delete),
        ("head", HttpMethod::Head),
        ("options", HttpMethod::Options),
    ];

    for (path_key, path_item) in paths {
        let Some(path_obj) = path_item.as_object() else {
            continue;
        };
        let path_params = path_obj
            .get("parameters")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        for (method_key, method_enum) in &http_methods {
            let Some(op) = path_obj.get(*method_key) else {
                continue;
            };
            let req_name = op
                .get("summary")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .or_else(|| op.get("operationId").and_then(Value::as_str))
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("{} {}", method_enum.as_str(), path_key));

            let url_prefix = if base_url.is_empty() {
                String::new()
            } else {
                "{{baseUrl}}".to_string()
            };
            let full_url = if path_key.starts_with('/') {
                format!("{url_prefix}{path_key}")
            } else {
                format!("{url_prefix}/{path_key}")
            };

            let mut req = ApiRequest::new(req_name, method_enum.clone(), full_url);
            req.description = op
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();

            let mut combined = path_params.clone();
            if let Some(op_params) = op.get("parameters").and_then(Value::as_array) {
                combined.extend(op_params.iter().cloned());
            }

            for param_raw in &combined {
                let param = resolve_ref(root, param_raw, 0);
                let p_name = param.get("name").and_then(Value::as_str).unwrap_or("");
                let p_in = param.get("in").and_then(Value::as_str).unwrap_or("");
                let p_desc = param
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let required = param
                    .get("required")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);

                match p_in {
                    "query" => upsert_kv(
                        &mut req.query_params,
                        KeyValue {
                            enabled: required,
                            key: p_name.to_string(),
                            value: extract_param_example(root, &param),
                            description: p_desc,
                        },
                    ),
                    "header" => upsert_kv(
                        &mut req.headers,
                        KeyValue {
                            enabled: required,
                            key: p_name.to_string(),
                            value: extract_param_example(root, &param),
                            description: p_desc,
                        },
                    ),
                    "path" => upsert_kv(
                        &mut req.path_params,
                        KeyValue {
                            enabled: true,
                            key: p_name.to_string(),
                            value: extract_param_example(root, &param),
                            description: p_desc,
                        },
                    ),
                    "body" => {
                        req.body.mode = BodyMode::Raw;
                        req.body.raw_type = RawContentType::Json;
                        upsert_kv(
                            &mut req.headers,
                            KeyValue::new("Content-Type", "application/json"),
                        );
                        if let Some(schema) = param.get("schema") {
                            let mut seen = HashSet::new();
                            let val = synthesize_from_schema(root, schema, &mut seen, 0);
                            req.body.raw_content = serde_json::to_string_pretty(&val)
                                .unwrap_or_else(|_| "{}".to_string());
                        }
                    }
                    "formData" => {
                        let is_file = param.get("type").and_then(Value::as_str) == Some("file");
                        if is_file || req.body.mode == BodyMode::Multipart {
                            req.body.mode = BodyMode::Multipart;
                            if is_file {
                                req.body.multipart.push(FormDataField::file(p_name, ""));
                            } else {
                                req.body.multipart.push(FormDataField::text(
                                    p_name,
                                    extract_param_example(root, &param),
                                ));
                            }
                        } else {
                            req.body.mode = BodyMode::UrlEncoded;
                            req.body.url_encoded.push(KeyValue::new(
                                p_name,
                                extract_param_example(root, &param),
                            ));
                        }
                    }
                    _ => {}
                }
            }

            if let Some(op_sec) = op.get("security") {
                if let Some(auth) = resolve_security_requirement(Some(op_sec), &security_schemes) {
                    req.auth = auth;
                }
            } else if !matches!(collection.auth, AuthConfig::None) {
                req.auth = AuthConfig::Inherit;
            }

            let tag = op
                .get("tags")
                .and_then(Value::as_array)
                .and_then(|a| a.first())
                .and_then(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());

            match tag {
                Some(t) => tagged_folders.entry(t).or_default().push(req),
                None => collection.requests.push(req),
            }
        }
    }

    for (tag_name, reqs) in tagged_folders {
        let mut folder = Folder::new(tag_name);
        folder.requests = reqs;
        collection.folders.push(folder);
    }

    Ok(collection)
}

// ============================================================================
// Postman Collection v2.x Importer
// ============================================================================

fn parse_postman_v2(root: &Value) -> Result<Collection, String> {
    let name = root
        .pointer("/info/name")
        .and_then(Value::as_str)
        .unwrap_or("Coleção Postman Importada");
    let description = root
        .pointer("/info/description")
        .and_then(Value::as_str)
        .or_else(|| root.pointer("/info/description/content").and_then(Value::as_str))
        .unwrap_or("");

    let mut collection = Collection::new(name);
    collection.description = description.to_string();

    if let Some(auth_val) = root.get("auth") {
        collection.auth = parse_postman_auth(auth_val);
    }

    if let Some(vars) = root.get("variable").and_then(Value::as_array) {
        for v in vars {
            let key = v.get("key").and_then(Value::as_str).unwrap_or("");
            let val = v.get("value").and_then(Value::as_str).unwrap_or("");
            let disabled = v.get("disabled").and_then(Value::as_bool).unwrap_or(false);
            if !key.is_empty() {
                collection.variables.push(CollectionVariable {
                    enabled: !disabled,
                    key: key.to_string(),
                    value: val.to_string(),
                    current_value: val.to_string(),
                    description: String::new(),
                });
            }
        }
    }

    if let Some(items) = root.get("item").and_then(Value::as_array) {
        for item in items {
            if item.get("item").and_then(Value::as_array).is_some() {
                collection.folders.push(parse_postman_folder(item));
            } else if item.get("request").is_some() {
                collection.requests.push(parse_postman_request(item));
            }
        }
    }

    Ok(collection)
}

fn parse_postman_folder(item: &Value) -> Folder {
    let name = item
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("Pasta");
    let mut folder = Folder::new(name);
    if let Some(children) = item.get("item").and_then(Value::as_array) {
        for child in children {
            if child.get("item").and_then(Value::as_array).is_some() {
                folder.folders.push(parse_postman_folder(child));
            } else if child.get("request").is_some() {
                folder.requests.push(parse_postman_request(child));
            }
        }
    }
    folder
}

fn parse_postman_request(item: &Value) -> ApiRequest {
    let name = item
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("Requisição");
    let req_val = item.get("request").unwrap_or(&Value::Null);

    let method = req_val
        .get("method")
        .and_then(Value::as_str)
        .map(HttpMethod::from_str_loose)
        .unwrap_or(HttpMethod::Get);

    let (raw_url, query_params, path_params) = match req_val.get("url") {
        Some(Value::String(s)) => (s.clone(), Vec::new(), Vec::new()),
        Some(Value::Object(obj)) => {
            let raw = obj
                .get("raw")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let q = obj
                .get("query")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .map(|p| KeyValue {
                            enabled: !p.get("disabled").and_then(Value::as_bool).unwrap_or(false),
                            key: p.get("key").and_then(Value::as_str).unwrap_or("").to_string(),
                            value: p
                                .get("value")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string(),
                            description: p
                                .get("description")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let path_vars = obj
                .get("variable")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .map(|p| KeyValue {
                            enabled: true,
                            key: p.get("key").and_then(Value::as_str).unwrap_or("").to_string(),
                            value: p
                                .get("value")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string(),
                            description: p
                                .get("description")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            (raw, q, path_vars)
        }
        _ => (String::new(), Vec::new(), Vec::new()),
    };

    let mut req = ApiRequest::new(name, method, raw_url);
    req.headers.clear();
    req.query_params = query_params;
    req.path_params = path_params;

    if let Some(desc) = req_val.get("description").and_then(Value::as_str) {
        req.description = desc.to_string();
    }

    if let Some(headers) = req_val.get("header").and_then(Value::as_array) {
        for h in headers {
            let key = h.get("key").and_then(Value::as_str).unwrap_or("");
            if key.is_empty() {
                continue;
            }
            req.headers.push(KeyValue {
                enabled: !h.get("disabled").and_then(Value::as_bool).unwrap_or(false),
                key: key.to_string(),
                value: h.get("value").and_then(Value::as_str).unwrap_or("").to_string(),
                description: h
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            });
        }
    }

    if let Some(auth_val) = req_val.get("auth") {
        req.auth = parse_postman_auth(auth_val);
    }

    if let Some(body_val) = req_val.get("body") {
        req.body = parse_postman_body(body_val);
    }

    req
}

fn parse_postman_auth(auth: &Value) -> AuthConfig {
    let auth_type = auth.get("type").and_then(Value::as_str).unwrap_or("");
    let get_attr = |section: &str, key: &str| -> String {
        if let Some(arr) = auth.get(section).and_then(Value::as_array) {
            for item in arr {
                if item.get("key").and_then(Value::as_str) == Some(key) {
                    return item
                        .get("value")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                }
            }
        } else if let Some(obj) = auth.get(section).and_then(Value::as_object) {
            if let Some(val) = obj.get(key).and_then(Value::as_str) {
                return val.to_string();
            }
        }
        String::new()
    };

    match auth_type {
        "bearer" => AuthConfig::Bearer {
            token: get_attr("bearer", "token"),
        },
        "basic" => AuthConfig::Basic {
            username: get_attr("basic", "username"),
            password: get_attr("basic", "password"),
        },
        "apikey" => {
            let loc = if get_attr("apikey", "in") == "query" {
                ApiKeyLocation::Query
            } else {
                ApiKeyLocation::Header
            };
            AuthConfig::ApiKey {
                key: get_attr("apikey", "key"),
                value: get_attr("apikey", "value"),
                location: loc,
            }
        }
        "oauth2" => AuthConfig::OAuth2 {
            token: get_attr("oauth2", "accessToken"),
            header_prefix: {
                let p = get_attr("oauth2", "headerPrefix");
                if p.is_empty() {
                    "Bearer".to_string()
                } else {
                    p
                }
            },
        },
        _ => AuthConfig::None,
    }
}

fn parse_postman_body(body: &Value) -> RequestBody {
    let mut out = RequestBody::default();
    let mode = body.get("mode").and_then(Value::as_str).unwrap_or("");
    match mode {
        "raw" => {
            out.mode = BodyMode::Raw;
            out.raw_content = body
                .get("raw")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let lang = body
                .pointer("/options/raw/language")
                .and_then(Value::as_str)
                .unwrap_or("json");
            out.raw_type = match lang {
                "json" => RawContentType::Json,
                "xml" => RawContentType::Xml,
                "html" => RawContentType::Html,
                "javascript" => RawContentType::JavaScript,
                _ => RawContentType::Text,
            };
        }
        "urlencoded" => {
            out.mode = BodyMode::UrlEncoded;
            if let Some(arr) = body.get("urlencoded").and_then(Value::as_array) {
                for item in arr {
                    out.url_encoded.push(KeyValue {
                        enabled: !item.get("disabled").and_then(Value::as_bool).unwrap_or(false),
                        key: item.get("key").and_then(Value::as_str).unwrap_or("").to_string(),
                        value: item
                            .get("value")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        description: item
                            .get("description")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                    });
                }
            }
        }
        "formdata" => {
            out.mode = BodyMode::Multipart;
            if let Some(arr) = body.get("formdata").and_then(Value::as_array) {
                for item in arr {
                    let kind = if item.get("type").and_then(Value::as_str) == Some("file") {
                        FormFieldKind::File
                    } else {
                        FormFieldKind::Text
                    };
                    let val = if kind == FormFieldKind::File {
                        item.get("src")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string()
                    } else {
                        item.get("value")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string()
                    };
                    out.multipart.push(FormDataField {
                        enabled: !item.get("disabled").and_then(Value::as_bool).unwrap_or(false),
                        key: item.get("key").and_then(Value::as_str).unwrap_or("").to_string(),
                        value: val,
                        kind,
                        content_type: item
                            .get("contentType")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                    });
                }
            }
        }
        "file" => {
            out.mode = BodyMode::Binary;
            out.binary_path = body
                .pointer("/file/src")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
        }
        "graphql" => {
            out.mode = BodyMode::GraphQl;
            out.graphql_query = body
                .pointer("/graphql/query")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            out.graphql_variables = body
                .pointer("/graphql/variables")
                .and_then(Value::as_str)
                .unwrap_or("{}")
                .to_string();
        }
        _ => {}
    }
    out
}

// ============================================================================
// cURL Command Importer
// ============================================================================

pub fn import_curl_command(input: &str) -> Result<ApiRequest, String> {
    let normalized = input.replace("\\\r\n", " ").replace("\\\n", " ");
    let tokens = shell_split(&normalized);
    if tokens.is_empty() {
        return Err("Comando cURL vazio.".to_string());
    }

    let mut req = ApiRequest::new("Importado do cURL", HttpMethod::Get, "");
    req.headers.clear();

    let mut method_explicit = false;
    let mut data_parts: Vec<String> = Vec::new();
    let mut is_form_urlencoded = false;
    let mut i = 0;

    if tokens[0].eq_ignore_ascii_case("curl") {
        i = 1;
    }

    while i < tokens.len() {
        let tok = &tokens[i];
        match tok.as_str() {
            "-X" | "--request" => {
                if let Some(m) = tokens.get(i + 1) {
                    req.method = HttpMethod::from_str_loose(m);
                    method_explicit = true;
                    i += 2;
                    continue;
                }
            }
            "-H" | "--header" => {
                if let Some(h) = tokens.get(i + 1) {
                    if let Some((k, v)) = h.split_once(':') {
                        let key = k.trim();
                        let val = v.trim();
                        if key.eq_ignore_ascii_case("authorization")
                            && val.to_lowercase().starts_with("bearer ")
                        {
                            req.auth = AuthConfig::Bearer {
                                token: val[7..].trim().to_string(),
                            };
                        } else {
                            req.headers.push(KeyValue::new(key, val));
                        }
                    }
                    i += 2;
                    continue;
                }
            }
            "-d" | "--data" | "--data-raw" | "--data-binary" | "--data-ascii" => {
                if let Some(d) = tokens.get(i + 1) {
                    data_parts.push(d.clone());
                    if !method_explicit {
                        req.method = HttpMethod::Post;
                    }
                    i += 2;
                    continue;
                }
            }
            "--data-urlencode" => {
                if let Some(d) = tokens.get(i + 1) {
                    is_form_urlencoded = true;
                    data_parts.push(d.clone());
                    if !method_explicit {
                        req.method = HttpMethod::Post;
                    }
                    i += 2;
                    continue;
                }
            }
            "-F" | "--form" => {
                if let Some(f) = tokens.get(i + 1) {
                    req.body.mode = BodyMode::Multipart;
                    if !method_explicit {
                        req.method = HttpMethod::Post;
                    }
                    if let Some((k, v)) = f.split_once('=') {
                        if let Some(file_path) = v.strip_prefix('@') {
                            req.body.multipart.push(FormDataField::file(k, file_path));
                        } else {
                            req.body.multipart.push(FormDataField::text(k, v));
                        }
                    }
                    i += 2;
                    continue;
                }
            }
            "-u" | "--user" => {
                if let Some(cred) = tokens.get(i + 1) {
                    let (u, p) = cred.split_once(':').unwrap_or((cred.as_str(), ""));
                    req.auth = AuthConfig::Basic {
                        username: u.to_string(),
                        password: p.to_string(),
                    };
                    i += 2;
                    continue;
                }
            }
            "-I" | "--head" => {
                req.method = HttpMethod::Head;
                method_explicit = true;
            }
            "-k" | "--insecure" => {
                req.settings.verify_ssl = false;
            }
            "-L" | "--location" => {
                req.settings.follow_redirects = true;
            }
            "-A" | "--user-agent" => {
                if let Some(ua) = tokens.get(i + 1) {
                    req.headers.push(KeyValue::new("User-Agent", ua.clone()));
                    i += 2;
                    continue;
                }
            }
            "--url" => {
                if let Some(u) = tokens.get(i + 1) {
                    req.url = u.clone();
                    i += 2;
                    continue;
                }
            }
            s if !s.starts_with('-') => {
                if req.url.is_empty() {
                    req.url = s.to_string();
                }
            }
            _ => {}
        }
        i += 1;
    }

    if req.url.is_empty() {
        return Err("Nenhuma URL encontrada no comando cURL.".to_string());
    }

    if !data_parts.is_empty() {
        let joined = data_parts.join("&");
        let is_ct_form = req.headers.iter().any(|h| {
            h.key.eq_ignore_ascii_case("content-type")
                && h.value.contains("application/x-www-form-urlencoded")
        });
        if is_form_urlencoded || is_ct_form {
            req.body.mode = BodyMode::UrlEncoded;
            for pair in joined.split('&') {
                let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
                req.body.url_encoded.push(KeyValue::new(k, v));
            }
        } else {
            req.body.mode = BodyMode::Raw;
            req.body.raw_content = joined.clone();
            if joined.trim_start().starts_with('{') || joined.trim_start().starts_with('[') {
                req.body.raw_type = RawContentType::Json;
            } else if joined.trim_start().starts_with('<') {
                req.body.raw_type = RawContentType::Xml;
            } else {
                req.body.raw_type = RawContentType::Text;
            }
        }
    }

    req.query_params = crate::variables::parse_query_params_from_url(&req.url, &[]);
    crate::variables::sync_path_params_from_url(&req.url, &mut req.path_params);

    if let Ok(parsed) = url::Url::parse(&req.url) {
        let seg = parsed.path().trim_matches('/');
        if !seg.is_empty() {
            req.name = format!("{} /{}", req.method.as_str(), seg);
        }
    }

    Ok(req)
}

fn shell_split(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;

    for ch in input.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && !in_single {
            escaped = true;
            continue;
        }
        if ch == '\'' && !in_double {
            in_single = !in_single;
            continue;
        }
        if ch == '"' && !in_single {
            in_double = !in_double;
            continue;
        }
        if ch.is_whitespace() && !in_single && !in_double {
            if !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
        } else {
            current.push(ch);
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

// ============================================================================
// Shared OpenAPI Schema / $ref Helpers
// ============================================================================

fn resolve_ref<'a>(root: &'a Value, node: &'a Value, depth: usize) -> Value {
    if depth > 12 {
        return node.clone();
    }
    if let Some(ref_str) = node.get("$ref").and_then(Value::as_str) {
        if let Some(pointer) = ref_str.strip_prefix('#') {
            if let Some(target) = root.pointer(pointer) {
                return resolve_ref(root, target, depth + 1);
            }
        }
    }
    node.clone()
}

fn extract_param_example(root: &Value, param: &Value) -> String {
    if let Some(ex) = param.get("example") {
        return value_to_plain_string(ex);
    }
    if let Some(def) = param.get("default") {
        return value_to_plain_string(def);
    }
    if let Some(schema) = param.get("schema") {
        return scalar_example(root, schema);
    }
    String::new()
}

fn scalar_example(root: &Value, schema_raw: &Value) -> String {
    let schema = resolve_ref(root, schema_raw, 0);
    if let Some(ex) = schema.get("example") {
        return value_to_plain_string(ex);
    }
    if let Some(def) = schema.get("default") {
        return value_to_plain_string(def);
    }
    if let Some(first_enum) = schema
        .get("enum")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
    {
        return value_to_plain_string(first_enum);
    }
    match schema.get("type").and_then(Value::as_str).unwrap_or("") {
        "integer" => "1".to_string(),
        "number" => "1.0".to_string(),
        "boolean" => "true".to_string(),
        _ => String::new(),
    }
}

fn synthesize_from_schema(
    root: &Value,
    schema_raw: &Value,
    seen_refs: &mut HashSet<String>,
    depth: usize,
) -> Value {
    if depth > 8 {
        return Value::Null;
    }

    if let Some(ref_str) = schema_raw.get("$ref").and_then(Value::as_str) {
        if !seen_refs.insert(ref_str.to_string()) {
            return Value::Object(serde_json::Map::new());
        }
        let target = resolve_ref(root, schema_raw, 0);
        let res = synthesize_from_schema(root, &target, seen_refs, depth + 1);
        seen_refs.remove(ref_str);
        return res;
    }

    if let Some(ex) = schema_raw.get("example") {
        return ex.clone();
    }
    if let Some(def) = schema_raw.get("default") {
        return def.clone();
    }
    if let Some(first_enum) = schema_raw
        .get("enum")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
    {
        return first_enum.clone();
    }

    // Handle allOf by merging objects
    if let Some(all_of) = schema_raw.get("allOf").and_then(Value::as_array) {
        let mut merged = serde_json::Map::new();
        for sub in all_of {
            if let Value::Object(m) = synthesize_from_schema(root, sub, seen_refs, depth + 1) {
                for (k, v) in m {
                    merged.insert(k, v);
                }
            }
        }
        return Value::Object(merged);
    }

    // Handle oneOf / anyOf by taking first branch
    for combiner in ["oneOf", "anyOf"] {
        if let Some(first) = schema_raw
            .get(combiner)
            .and_then(Value::as_array)
            .and_then(|a| a.first())
        {
            return synthesize_from_schema(root, first, seen_refs, depth + 1);
        }
    }

    let typ = schema_raw
        .get("type")
        .and_then(|t| {
            t.as_str().or_else(|| {
                // OpenAPI 3.1 allows type: ["string", "null"]
                t.as_array()
                    .and_then(|arr| arr.iter().find_map(|v| v.as_str().filter(|s| *s != "null")))
            })
        })
        .unwrap_or_else(|| {
            if schema_raw.get("properties").is_some() {
                "object"
            } else if schema_raw.get("items").is_some() {
                "array"
            } else {
                "string"
            }
        });

    match typ {
        "object" => {
            let mut map = serde_json::Map::new();
            if let Some(props) = schema_raw.get("properties").and_then(Value::as_object) {
                for (k, prop_schema) in props {
                    map.insert(
                        k.clone(),
                        synthesize_from_schema(root, prop_schema, seen_refs, depth + 1),
                    );
                }
            }
            Value::Object(map)
        }
        "array" => {
            if let Some(items) = schema_raw.get("items") {
                Value::Array(vec![synthesize_from_schema(
                    root,
                    items,
                    seen_refs,
                    depth + 1,
                )])
            } else {
                Value::Array(Vec::new())
            }
        }
        "integer" => Value::Number(0.into()),
        "number" => serde_json::Number::from_f64(0.0)
            .map(Value::Number)
            .unwrap_or(Value::Number(0.into())),
        "boolean" => Value::Bool(true),
        "string" => {
            let fmt = schema_raw.get("format").and_then(Value::as_str).unwrap_or("");
            let sample = match fmt {
                "date" => "2026-01-01",
                "date-time" => "2026-01-01T00:00:00Z",
                "email" => "usuario@exemplo.com",
                "uuid" => "00000000-0000-0000-0000-000000000000",
                "uri" | "url" => "https://exemplo.com",
                _ => "string",
            };
            Value::String(sample.to_string())
        }
        _ => Value::Null,
    }
}

fn value_to_plain_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn upsert_kv(list: &mut Vec<KeyValue>, kv: KeyValue) {
    if let Some(existing) = list
        .iter_mut()
        .find(|item| item.key.eq_ignore_ascii_case(&kv.key))
    {
        *existing = kv;
    } else {
        list.push(kv);
    }
}
