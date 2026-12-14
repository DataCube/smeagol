use crate::assertions::evaluate_assertions;
use crate::models::{
    ApiKeyLocation, ApiRequest, ApiResponse, AuthConfig, BodyMode, CookieEntry, FormFieldKind,
    HttpMethod, KeyValue,
};
use crate::variables::{apply_path_params, interpolate};
use base64::Engine as _;
use chrono::Utc;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use reqwest::redirect::Policy;
use reqwest::{Client, Method, Proxy};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

/// Maximum response body size read into memory (50 MB) to prevent OOM on huge/infinite streams.
pub const MAX_RESPONSE_BYTES: usize = 50 * 1024 * 1024;
/// Maximum upload file size read into memory (100 MB).
pub const MAX_UPLOAD_FILE_BYTES: u64 = 100 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ClientCacheKey {
    timeout_secs: u64,
    follow_redirects: bool,
    max_redirects: usize,
    verify_ssl: bool,
    proxy_url: String,
    pool_max_idle: usize,
}

static CLIENT_CACHE: LazyLock<Mutex<HashMap<ClientCacheKey, Client>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Builds or retrieves a cached `reqwest::Client` with keep-alive connection pooling.
pub fn get_or_build_client(
    settings: &crate::models::RequestSettings,
    resolved_proxy_url: &str,
    pool_max_idle: usize,
) -> Result<Client, String> {
    let key = ClientCacheKey {
        timeout_secs: settings.timeout_secs.max(1),
        follow_redirects: settings.follow_redirects,
        max_redirects: settings.max_redirects,
        verify_ssl: settings.verify_ssl,
        proxy_url: resolved_proxy_url.to_string(),
        pool_max_idle,
    };

    if let Ok(cache) = CLIENT_CACHE.lock() {
        if let Some(client) = cache.get(&key) {
            return Ok(client.clone());
        }
    }

    let mut client_builder = Client::builder()
        .timeout(Duration::from_secs(key.timeout_secs))
        .danger_accept_invalid_certs(!key.verify_ssl)
        .pool_max_idle_per_host(pool_max_idle)
        .tcp_nodelay(true);

    if key.follow_redirects {
        client_builder = client_builder.redirect(Policy::limited(key.max_redirects));
    } else {
        client_builder = client_builder.redirect(Policy::none());
    }

    if !key.proxy_url.is_empty() {
        let proxy = Proxy::all(&key.proxy_url)
            .map_err(|e| format!("Proxy inválido '{}': {e}", key.proxy_url))?;
        client_builder = client_builder.proxy(proxy);
    }

    let client = client_builder
        .build()
        .map_err(|e| format!("Falha ao inicializar cliente HTTP: {e}"))?;

    if let Ok(mut cache) = CLIENT_CACHE.lock() {
        if cache.len() > 32 {
            cache.clear();
        }
        cache.insert(key, client.clone());
    }

    Ok(client)
}

#[derive(Debug, Clone)]
pub struct RequestExecutionContext {
    pub variables: HashMap<String, String>,
    pub inherited_auth: AuthConfig,
    pub inherited_headers: Vec<KeyValue>,
    pub cookies: Vec<CookieEntry>,
}

/// Build the resolved final URL (after variable interpolation, path param substitution,
/// query params, and API key in query if applicable).
pub fn resolve_request_url(
    req: &ApiRequest,
    ctx: &RequestExecutionContext,
) -> Result<url::Url, String> {
    let raw_url = interpolate(req.url.trim(), &ctx.variables);
    if raw_url.is_empty() {
        return Err("A URL da requisição está vazia.".to_string());
    }

    let with_scheme = if raw_url.contains("://") {
        raw_url
    } else {
        format!("http://{raw_url}")
    };

    let with_path_params = apply_path_params(&with_scheme, &req.path_params, &ctx.variables);

    let mut parsed = url::Url::parse(&with_path_params)
        .map_err(|e| format!("URL inválida '{with_path_params}': {e}"))?;

    // Check if query_params has enabled items; rebuild query cleanly from enabled params
    // while keeping any inline query params if query_params is empty.
    let enabled_params: Vec<(String, String)> = req
        .query_params
        .iter()
        .filter(|kv| kv.enabled && !kv.key.trim().is_empty())
        .map(|kv| {
            (
                interpolate(kv.key.trim(), &ctx.variables),
                interpolate(&kv.value, &ctx.variables),
            )
        })
        .collect();

    if !enabled_params.is_empty() {
        parsed.set_query(None);
        {
            let mut pairs = parsed.query_pairs_mut();
            for (k, v) in &enabled_params {
                pairs.append_pair(k, v);
            }
        }
    }

    // Apply API Key in query if configured
    let effective_auth = match &req.auth {
        AuthConfig::Inherit => &ctx.inherited_auth,
        other => other,
    };
    if let AuthConfig::ApiKey {
        key,
        value,
        location: ApiKeyLocation::Query,
    } = effective_auth
    {
        let k = interpolate(key.trim(), &ctx.variables);
        let v = interpolate(value, &ctx.variables);
        if !k.is_empty() {
            parsed.query_pairs_mut().append_pair(&k, &v);
        }
    }

    Ok(parsed)
}

pub async fn execute_http_request(
    req: ApiRequest,
    ctx: RequestExecutionContext,
) -> Result<ApiResponse, String> {
    let proxy_url = interpolate(req.settings.proxy_url.trim(), &ctx.variables);
    let client = get_or_build_client(&req.settings, &proxy_url, 64)?;
    execute_http_request_with_client(&client, req, ctx).await
}

pub async fn execute_http_request_with_client(
    client: &Client,
    req: ApiRequest,
    ctx: RequestExecutionContext,
) -> Result<ApiResponse, String> {
    if req.method.is_websocket() {
        return Err(
            "Requisições WebSocket devem ser abertas usando o botão Conectar no painel WebSocket."
                .to_string(),
        );
    }

    let method = to_reqwest_method(&req.method)?;
    let url = resolve_request_url(&req, &ctx)?;

    // Build headers: collection-level inherited headers first, then request-level headers
    // (request-level headers override inherited headers with the same name).
    let mut headers = HeaderMap::new();
    let mut has_content_type = false;
    let mut has_cookie_header = false;

    for kv in &ctx.inherited_headers {
        if !kv.enabled || kv.key.trim().is_empty() {
            continue;
        }
        let k_str = interpolate(kv.key.trim(), &ctx.variables);
        let v_str = interpolate(&kv.value, &ctx.variables);
        let name = HeaderName::from_bytes(k_str.as_bytes())
            .map_err(|e| format!("Nome de header inválido na coleção '{k_str}': {e}"))?;
        let val = HeaderValue::from_str(&v_str)
            .map_err(|e| format!("Valor inválido para header da coleção '{k_str}': {e}"))?;
        if name.as_str().eq_ignore_ascii_case("content-type") {
            has_content_type = true;
        }
        if name.as_str().eq_ignore_ascii_case("cookie") {
            has_cookie_header = true;
        }
        headers.insert(name, val);
    }

    // Track which request header names were already inserted so multiple request headers
    // with the same name can still append while overriding inherited collection headers.
    let mut overridden_from_request: std::collections::HashSet<HeaderName> =
        std::collections::HashSet::new();
    for kv in &req.headers {
        if !kv.enabled || kv.key.trim().is_empty() {
            continue;
        }
        let k_str = interpolate(kv.key.trim(), &ctx.variables);
        let v_str = interpolate(&kv.value, &ctx.variables);
        let name = HeaderName::from_bytes(k_str.as_bytes())
            .map_err(|e| format!("Nome de header inválido '{k_str}': {e}"))?;
        let val = HeaderValue::from_str(&v_str)
            .map_err(|e| format!("Valor inválido para header '{k_str}': {e}"))?;
        if name.as_str().eq_ignore_ascii_case("content-type") {
            has_content_type = true;
        }
        if name.as_str().eq_ignore_ascii_case("cookie") {
            has_cookie_header = true;
        }
        if overridden_from_request.insert(name.clone()) {
            headers.insert(name, val);
        } else {
            headers.append(name, val);
        }
    }

    // Apply Auth headers
    let effective_auth = match &req.auth {
        AuthConfig::Inherit => &ctx.inherited_auth,
        other => other,
    };
    apply_auth_headers(effective_auth, &ctx.variables, &mut headers)?;

    // Apply local Cookie Jar if enabled and user didn't override Cookie header
    if req.settings.send_cookies && !has_cookie_header {
        if let Some(host) = url.host_str() {
            let is_https = url.scheme().eq_ignore_ascii_case("https");
            let path = url.path();
            let matching: Vec<String> = ctx
                .cookies
                .iter()
                .filter(|c| {
                    (!c.secure || is_https)
                        && domain_matches(host, &c.domain)
                        && path_matches(path, &c.path)
                        && is_safe_cookie_token(&c.name)
                        && is_safe_cookie_value(&c.value)
                })
                .map(|c| format!("{}={}", c.name, c.value))
                .collect();
            if !matching.is_empty() {
                if let Ok(val) = HeaderValue::from_str(&matching.join("; ")) {
                    headers.insert(HeaderName::from_static("cookie"), val);
                }
            }
        }
    }

    let mut builder = client.request(method, url.clone());

    // Build Body
    match req.body.mode {
        BodyMode::None => {}
        BodyMode::Raw => {
            let content = interpolate(&req.body.raw_content, &ctx.variables);
            if !has_content_type {
                headers.insert(
                    HeaderName::from_static("content-type"),
                    HeaderValue::from_static(req.body.raw_type.mime_type()),
                );
            }
            builder = builder.body(content);
        }
        BodyMode::UrlEncoded => {
            let pairs: Vec<(String, String)> = req
                .body
                .url_encoded
                .iter()
                .filter(|kv| kv.enabled && !kv.key.trim().is_empty())
                .map(|kv| {
                    (
                        interpolate(kv.key.trim(), &ctx.variables),
                        interpolate(&kv.value, &ctx.variables),
                    )
                })
                .collect();
            builder = builder.form(&pairs);
        }
        BodyMode::Multipart => {
            let mut form = reqwest::multipart::Form::new();
            for field in &req.body.multipart {
                if !field.enabled || field.key.trim().is_empty() {
                    continue;
                }
                let key = interpolate(field.key.trim(), &ctx.variables);
                let val = interpolate(&field.value, &ctx.variables);
                match field.kind {
                    FormFieldKind::Text => {
                        form = form.text(key, val);
                    }
                    FormFieldKind::File => {
                        let path = Path::new(&val);
                        let meta = tokio::fs::metadata(path).await.map_err(|e| {
                            format!("Failed to access upload file '{}': {e}", path.display())
                        })?;
                        if meta.len() > MAX_UPLOAD_FILE_BYTES {
                            return Err(format!(
                                "Upload file '{}' exceeds the {} MB safety limit.",
                                path.display(),
                                MAX_UPLOAD_FILE_BYTES / (1024 * 1024)
                            ));
                        }
                        let bytes = tokio::fs::read(path).await.map_err(|e| {
                            format!("Failed to read upload file '{}': {e}", path.display())
                        })?;
                        let file_name = path
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| "file".to_string());
                        let mut part = reqwest::multipart::Part::bytes(bytes).file_name(file_name);
                        if !field.content_type.trim().is_empty() {
                            part = part
                                .mime_str(field.content_type.trim())
                                .map_err(|e| format!("Content-Type inválido no form-data: {e}"))?;
                        }
                        form = form.part(key, part);
                    }
                }
            }
            // Remove manual Content-Type for multipart so reqwest sets the proper boundary
            headers.remove(HeaderName::from_static("content-type"));
            builder = builder.multipart(form);
        }
        BodyMode::Binary => {
            let file_path = interpolate(req.body.binary_path.trim(), &ctx.variables);
            if file_path.is_empty() {
                return Err("No binary file selected in request body.".to_string());
            }
            let meta = tokio::fs::metadata(&file_path)
                .await
                .map_err(|e| format!("Failed to access binary file '{file_path}': {e}"))?;
            if meta.len() > MAX_UPLOAD_FILE_BYTES {
                return Err(format!(
                    "Binary file '{file_path}' exceeds the {} MB safety limit.",
                    MAX_UPLOAD_FILE_BYTES / (1024 * 1024)
                ));
            }
            let bytes = tokio::fs::read(&file_path)
                .await
                .map_err(|e| format!("Failed to read binary file '{file_path}': {e}"))?;
            if !has_content_type {
                headers.insert(
                    HeaderName::from_static("content-type"),
                    HeaderValue::from_static("application/octet-stream"),
                );
            }
            builder = builder.body(bytes);
        }
        BodyMode::GraphQl => {
            let query = interpolate(&req.body.graphql_query, &ctx.variables);
            let vars_raw = interpolate(req.body.graphql_variables.trim(), &ctx.variables);
            let vars_json: serde_json::Value = if vars_raw.is_empty() {
                serde_json::json!({})
            } else {
                serde_json::from_str(&vars_raw)
                    .map_err(|e| format!("Variáveis GraphQL não são um JSON válido: {e}"))?
            };
            let payload = serde_json::json!({
                "query": query,
                "variables": vars_json
            });
            if !has_content_type {
                headers.insert(
                    HeaderName::from_static("content-type"),
                    HeaderValue::from_static("application/json"),
                );
            }
            builder = builder.body(payload.to_string());
        }
    }

    builder = builder.headers(headers);

    let start = Instant::now();
    let resp = builder
        .send()
        .await
        .map_err(|e| format!("Erro na requisição HTTP: {e}"))?;

    let status = resp.status();
    let status_code = status.as_u16();
    let status_text = status.canonical_reason().unwrap_or("").to_string();
    let final_url = resp.url().to_string();
    let http_version = format!("{:?}", resp.version());

    let mut resp_headers = Vec::new();
    let mut content_type = String::new();
    let mut parsed_cookies = Vec::new();
    let resp_host = resp.url().host_str().unwrap_or("").to_string();

    for (name, val) in resp.headers() {
        let k = name.to_string();
        let v = String::from_utf8_lossy(val.as_bytes()).to_string();
        if k.eq_ignore_ascii_case("content-type") {
            content_type = v.clone();
        }
        if k.eq_ignore_ascii_case("set-cookie") {
            if let Some(cookie) = parse_set_cookie(&v, &resp_host) {
                parsed_cookies.push(cookie);
            }
        }
        resp_headers.push((k, v));
    }

    let mut resp = resp;
    let mut body_bytes = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Error reading response body: {e}"))?
    {
        if body_bytes.len().saturating_add(chunk.len()) > MAX_RESPONSE_BYTES {
            return Err(format!(
                "Response body exceeded the {} MB safety limit.",
                MAX_RESPONSE_BYTES / (1024 * 1024)
            ));
        }
        body_bytes.extend_from_slice(&chunk);
    }

    let duration_ms = start.elapsed().as_millis() as u64;
    let size_bytes = body_bytes.len();
    let body_text = String::from_utf8_lossy(&body_bytes).to_string();

    let mut api_response = ApiResponse {
        status: status_code,
        status_text,
        duration_ms,
        size_bytes,
        headers: resp_headers,
        cookies: parsed_cookies,
        body_bytes,
        body_text,
        content_type,
        final_url,
        http_version,
        assertion_results: Vec::new(),
        timestamp: Utc::now(),
    };

    api_response.assertion_results =
        evaluate_assertions(&req.assertions, &api_response, &ctx.variables);

    Ok(api_response)
}

fn to_reqwest_method(method: &HttpMethod) -> Result<Method, String> {
    match method {
        HttpMethod::Get => Ok(Method::GET),
        HttpMethod::Post => Ok(Method::POST),
        HttpMethod::Put => Ok(Method::PUT),
        HttpMethod::Patch => Ok(Method::PATCH),
        HttpMethod::Delete => Ok(Method::DELETE),
        HttpMethod::Head => Ok(Method::HEAD),
        HttpMethod::Options => Ok(Method::OPTIONS),
        HttpMethod::Trace => Ok(Method::TRACE),
        HttpMethod::Connect => Ok(Method::CONNECT),
        HttpMethod::Custom(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                return Err("Método HTTP customizado está vazio.".to_string());
            }
            Method::from_bytes(trimmed.as_bytes())
                .map_err(|e| format!("Método HTTP customizado inválido '{trimmed}': {e}"))
        }
        HttpMethod::WebSocket => Err("WebSocket não usa método HTTP reqwest".to_string()),
    }
}

fn apply_auth_headers(
    auth: &AuthConfig,
    vars: &HashMap<String, String>,
    headers: &mut HeaderMap,
) -> Result<(), String> {
    match auth {
        AuthConfig::None | AuthConfig::Inherit => Ok(()),
        AuthConfig::Bearer { token } => {
            let tok = interpolate(token.trim(), vars);
            if !tok.is_empty() {
                let val = HeaderValue::from_str(&format!("Bearer {tok}"))
                    .map_err(|e| format!("Bearer token inválido: {e}"))?;
                headers.insert(HeaderName::from_static("authorization"), val);
            }
            Ok(())
        }
        AuthConfig::Basic { username, password } => {
            let u = interpolate(username, vars);
            let p = interpolate(password, vars);
            let encoded = base64::engine::general_purpose::STANDARD.encode(format!("{u}:{p}"));
            let val = HeaderValue::from_str(&format!("Basic {encoded}"))
                .map_err(|e| format!("Basic auth inválido: {e}"))?;
            headers.insert(HeaderName::from_static("authorization"), val);
            Ok(())
        }
        AuthConfig::ApiKey {
            key,
            value,
            location: ApiKeyLocation::Header,
        } => {
            let k = interpolate(key.trim(), vars);
            let v = interpolate(value, vars);
            if !k.is_empty() {
                let name = HeaderName::from_bytes(k.as_bytes())
                    .map_err(|e| format!("Nome de header API Key inválido '{k}': {e}"))?;
                let val = HeaderValue::from_str(&v)
                    .map_err(|e| format!("Valor de API Key inválido: {e}"))?;
                headers.insert(name, val);
            }
            Ok(())
        }
        AuthConfig::ApiKey {
            location: ApiKeyLocation::Query,
            ..
        } => Ok(()),
        AuthConfig::OAuth2 {
            token,
            header_prefix,
        } => {
            let tok = interpolate(token.trim(), vars);
            let prefix = interpolate(header_prefix.trim(), vars);
            let prefix = if prefix.is_empty() {
                "Bearer".to_string()
            } else {
                prefix
            };
            if !tok.is_empty() {
                let val = HeaderValue::from_str(&format!("{prefix} {tok}"))
                    .map_err(|e| format!("Token OAuth2 inválido: {e}"))?;
                headers.insert(HeaderName::from_static("authorization"), val);
            }
            Ok(())
        }
    }
}

fn domain_matches(host: &str, cookie_domain: &str) -> bool {
    let h = host.to_lowercase();
    let d = cookie_domain.trim_start_matches('.').to_lowercase();
    if d.is_empty() || h.is_empty() {
        return false;
    }
    h == d || h.ends_with(&format!(".{d}"))
}

/// RFC 6265 §5.1.4 path matching: prevents `/admin` from matching `/admin-panel`.
fn path_matches(req_path: &str, cookie_path: &str) -> bool {
    let cp = if cookie_path.is_empty() {
        "/"
    } else {
        cookie_path
    };
    if req_path == cp {
        return true;
    }
    if req_path.starts_with(cp) {
        if cp.ends_with('/') {
            return true;
        }
        if req_path.as_bytes().get(cp.len()) == Some(&b'/') {
            return true;
        }
    }
    false
}

fn is_safe_cookie_token(s: &str) -> bool {
    !s.is_empty()
        && !s
            .bytes()
            .any(|b| b <= 0x20 || b == 0x7f || matches!(b, b';' | b'=' | b','))
}

fn is_safe_cookie_value(s: &str) -> bool {
    !s.bytes().any(|b| b < 0x20 || b == 0x7f || b == b';')
}

pub fn parse_set_cookie(raw: &str, default_domain: &str) -> Option<CookieEntry> {
    let mut parts = raw.split(';');
    let first = parts.next()?.trim();
    let (name, value) = first.split_once('=')?;
    let name = name.trim();
    let value = value.trim();
    if !is_safe_cookie_token(name) || !is_safe_cookie_value(value) {
        return None;
    }

    let mut cookie = CookieEntry {
        domain: default_domain.to_string(),
        name: name.to_string(),
        value: value.to_string(),
        path: "/".to_string(),
        http_only: false,
        secure: false,
        expires: None,
    };

    for attr in parts {
        let attr = attr.trim();
        if let Some((k, v)) = attr.split_once('=') {
            match k.trim().to_lowercase().as_str() {
                "domain" => {
                    let candidate = v.trim().trim_start_matches('.');
                    // RFC 6265: reject cross-domain Set-Cookie spoofing; only accept if response host matches
                    if !candidate.is_empty()
                        && !candidate.contains('/')
                        && domain_matches(default_domain, candidate)
                    {
                        cookie.domain = candidate.to_string();
                    }
                }
                "path" => {
                    let p = v.trim();
                    if p.starts_with('/') {
                        cookie.path = p.to_string();
                    }
                }
                "expires" => cookie.expires = Some(v.trim().to_string()),
                "max-age" => {
                    if cookie.expires.is_none() {
                        cookie.expires = Some(format!("Max-Age={}s", v.trim()));
                    }
                }
                _ => {}
            }
        } else {
            match attr.to_lowercase().as_str() {
                "httponly" => cookie.http_only = true,
                "secure" => cookie.secure = true,
                _ => {}
            }
        }
    }

    Some(cookie)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookie_path_matching_follows_rfc6265_boundaries() {
        assert!(path_matches("/admin", "/admin"));
        assert!(path_matches("/admin/users", "/admin"));
        assert!(path_matches("/admin/users", "/admin/"));
        assert!(path_matches("/anything", "/"));
        assert!(!path_matches("/admin-panel", "/admin"));
    }

    #[test]
    fn set_cookie_rejects_cross_domain_spoofing() {
        let c = parse_set_cookie("sid=abc; Domain=bank.com; Path=/; Secure", "evil.com")
            .expect("valid cookie");
        assert_eq!(c.domain, "evil.com");
        assert!(c.secure);

        let sub = parse_set_cookie("sid=abc; Domain=.example.com; Path=/api", "api.example.com")
            .expect("valid subdomain cookie");
        assert_eq!(sub.domain, "example.com");
        assert_eq!(sub.path, "/api");
    }

    #[test]
    fn set_cookie_rejects_control_char_injection() {
        assert!(parse_set_cookie("sid=abc\r\nX-Evil: 1", "example.com").is_none());
        assert!(parse_set_cookie("bad name=abc", "example.com").is_none());
    }
}
