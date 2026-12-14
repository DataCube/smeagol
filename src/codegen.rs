use crate::models::{ApiKeyLocation, ApiRequest, AuthConfig, BodyMode, FormFieldKind, KeyValue};
use crate::variables::{apply_path_params, interpolate};
use base64::Engine as _;
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CodeLanguage {
    Curl,
    Bash,
    PythonRequests,
    GoNetHttp,
    PhpCurl,
    JavaScriptFetch,
    NodeAxios,
    RustReqwest,
    JavaHttpClient,
    CSharpHttpClient,
    Httpie,
    RawHttp,
}

impl CodeLanguage {
    pub fn label(&self) -> &'static str {
        match self {
            CodeLanguage::Curl => "cURL",
            CodeLanguage::Bash => "Bash (cURL)",
            CodeLanguage::PythonRequests => "Python (requests)",
            CodeLanguage::GoNetHttp => "Go (net/http)",
            CodeLanguage::PhpCurl => "PHP (cURL)",
            CodeLanguage::JavaScriptFetch => "JavaScript (fetch)",
            CodeLanguage::NodeAxios => "Node.js (axios)",
            CodeLanguage::RustReqwest => "Rust (reqwest)",
            CodeLanguage::JavaHttpClient => "Java (HttpClient)",
            CodeLanguage::CSharpHttpClient => "C# (HttpClient)",
            CodeLanguage::Httpie => "HTTPie (CLI)",
            CodeLanguage::RawHttp => "HTTP (Raw)",
        }
    }

    pub fn all() -> [CodeLanguage; 12] {
        [
            CodeLanguage::Curl,
            CodeLanguage::Bash,
            CodeLanguage::PythonRequests,
            CodeLanguage::GoNetHttp,
            CodeLanguage::PhpCurl,
            CodeLanguage::JavaScriptFetch,
            CodeLanguage::NodeAxios,
            CodeLanguage::RustReqwest,
            CodeLanguage::JavaHttpClient,
            CodeLanguage::CSharpHttpClient,
            CodeLanguage::Httpie,
            CodeLanguage::RawHttp,
        ]
    }
}

#[derive(Debug, Clone)]
enum ResolvedFormField {
    Text(String, String),
    File(String, String),
}

#[derive(Debug, Clone)]
enum ResolvedBody {
    None,
    Raw(String),
    UrlEncoded(Vec<(String, String)>),
    Multipart(Vec<ResolvedFormField>),
    Binary(String),
}

#[derive(Debug, Clone)]
struct ResolvedRequest {
    method: String,
    url: String,
    headers: Vec<(String, String)>,
    basic_auth: Option<(String, String)>,
    body: ResolvedBody,
    verify_ssl: bool,
    follow_redirects: bool,
    timeout_secs: u64,
}

fn maybe_interpolate(input: &str, vars: &HashMap<String, String>, resolve: bool) -> String {
    if resolve {
        interpolate(input, vars)
    } else {
        input.to_string()
    }
}

fn sanitize_header_part(s: &str) -> String {
    s.chars()
        .filter(|&c| c != '\r' && c != '\n' && c != '\0')
        .collect()
}

fn sanitize_url_line(s: &str) -> String {
    s.chars()
        .filter(|&c| c != '\r' && c != '\n' && c != '\0')
        .collect()
}

fn has_header_ci(headers: &[(String, String)], name: &str) -> bool {
    headers.iter().any(|(k, _)| k.eq_ignore_ascii_case(name))
}

fn build_resolved_url(
    req: &ApiRequest,
    vars: &HashMap<String, String>,
    effective_auth: &AuthConfig,
    resolve_vars: bool,
) -> String {
    let raw = maybe_interpolate(req.url.trim(), vars, resolve_vars);
    let with_path = if resolve_vars {
        apply_path_params(&raw, &req.path_params, vars)
    } else {
        raw
    };

    let mut query_pairs: Vec<(String, String)> = req
        .query_params
        .iter()
        .filter(|kv| kv.enabled && !kv.key.trim().is_empty())
        .map(|kv| {
            (
                maybe_interpolate(kv.key.trim(), vars, resolve_vars),
                maybe_interpolate(&kv.value, vars, resolve_vars),
            )
        })
        .collect();

    if let AuthConfig::ApiKey {
        key,
        value,
        location: ApiKeyLocation::Query,
    } = effective_auth
    {
        let k = maybe_interpolate(key.trim(), vars, resolve_vars);
        let v = maybe_interpolate(value, vars, resolve_vars);
        if !k.is_empty() {
            query_pairs.push((k, v));
        }
    }

    if query_pairs.is_empty() {
        return with_path;
    }

    // Use url::Url when it's a valid concrete URL without template placeholders
    if !with_path.contains("{{") && !with_path.contains("}}") {
        let candidate = if with_path.contains("://") {
            with_path.clone()
        } else if !with_path.is_empty() {
            format!("http://{with_path}")
        } else {
            String::new()
        };
        if let Ok(mut parsed) = url::Url::parse(&candidate) {
            if !req.query_params.is_empty() {
                parsed.set_query(None);
            }
            {
                let mut pairs = parsed.query_pairs_mut();
                for (k, v) in &query_pairs {
                    pairs.append_pair(k, v);
                }
            }
            return parsed.to_string();
        }
    }

    // Fallback: preserve template syntax cleanly
    let base = if !req.query_params.is_empty() {
        with_path
            .split('?')
            .next()
            .unwrap_or(&with_path)
            .to_string()
    } else {
        with_path
    };
    let qs = query_pairs
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("&");
    if base.contains('?') {
        format!("{base}&{qs}")
    } else {
        format!("{base}?{qs}")
    }
}

fn resolve_request(
    req: &ApiRequest,
    vars: &HashMap<String, String>,
    inherited_auth: &AuthConfig,
    inherited_headers: &[KeyValue],
    resolve_vars: bool,
) -> ResolvedRequest {
    let effective_auth = match &req.auth {
        AuthConfig::Inherit => inherited_auth,
        other => other,
    };

    let url = sanitize_url_line(&build_resolved_url(req, vars, effective_auth, resolve_vars));

    let mut headers: Vec<(String, String)> = Vec::new();

    // Collection-level inherited headers unless overridden by request-level headers
    for h in inherited_headers {
        if h.enabled && !h.key.trim().is_empty() {
            let k = sanitize_header_part(&maybe_interpolate(h.key.trim(), vars, resolve_vars));
            if k.is_empty() {
                continue;
            }
            let overridden = req.headers.iter().any(|rh| {
                rh.enabled
                    && sanitize_header_part(&maybe_interpolate(rh.key.trim(), vars, resolve_vars))
                        .eq_ignore_ascii_case(&k)
            });
            if !overridden {
                let v = sanitize_header_part(&maybe_interpolate(&h.value, vars, resolve_vars));
                headers.push((k, v));
            }
        }
    }

    for h in &req.headers {
        if h.enabled && !h.key.trim().is_empty() {
            let k = sanitize_header_part(&maybe_interpolate(h.key.trim(), vars, resolve_vars));
            if k.is_empty() {
                continue;
            }
            let v = sanitize_header_part(&maybe_interpolate(&h.value, vars, resolve_vars));
            headers.push((k, v));
        }
    }

    let mut basic_auth = None;
    match effective_auth {
        AuthConfig::Bearer { token } => {
            if !has_header_ci(&headers, "Authorization") {
                let t = sanitize_header_part(&maybe_interpolate(token, vars, resolve_vars));
                headers.push(("Authorization".to_string(), format!("Bearer {t}")));
            }
        }
        AuthConfig::Basic { username, password } => {
            let u = sanitize_header_part(&maybe_interpolate(username, vars, resolve_vars));
            let p = sanitize_header_part(&maybe_interpolate(password, vars, resolve_vars));
            basic_auth = Some((u, p));
        }
        AuthConfig::ApiKey {
            key,
            value,
            location: ApiKeyLocation::Header,
        } => {
            let k = sanitize_header_part(&maybe_interpolate(key.trim(), vars, resolve_vars));
            let v = sanitize_header_part(&maybe_interpolate(value, vars, resolve_vars));
            if !k.is_empty() && !has_header_ci(&headers, &k) {
                headers.push((k, v));
            }
        }
        AuthConfig::OAuth2 {
            token,
            header_prefix,
        } => {
            if !has_header_ci(&headers, "Authorization") {
                let t = sanitize_header_part(&maybe_interpolate(token, vars, resolve_vars));
                let p = sanitize_header_part(&maybe_interpolate(header_prefix, vars, resolve_vars));
                let prefix = if p.trim().is_empty() {
                    "Bearer"
                } else {
                    p.trim()
                };
                headers.push(("Authorization".to_string(), format!("{prefix} {t}")));
            }
        }
        _ => {}
    }

    let body = match req.body.mode {
        BodyMode::None => ResolvedBody::None,
        BodyMode::Raw => {
            let content = maybe_interpolate(&req.body.raw_content, vars, resolve_vars);
            if !content.is_empty() && !has_header_ci(&headers, "Content-Type") {
                headers.push((
                    "Content-Type".to_string(),
                    req.body.raw_type.mime_type().to_string(),
                ));
            }
            ResolvedBody::Raw(content)
        }
        BodyMode::UrlEncoded => {
            let pairs: Vec<(String, String)> = req
                .body
                .url_encoded
                .iter()
                .filter(|kv| kv.enabled && !kv.key.trim().is_empty())
                .map(|kv| {
                    (
                        maybe_interpolate(kv.key.trim(), vars, resolve_vars),
                        maybe_interpolate(&kv.value, vars, resolve_vars),
                    )
                })
                .collect();
            if !has_header_ci(&headers, "Content-Type") {
                headers.push((
                    "Content-Type".to_string(),
                    "application/x-www-form-urlencoded".to_string(),
                ));
            }
            ResolvedBody::UrlEncoded(pairs)
        }
        BodyMode::Multipart => {
            let fields: Vec<ResolvedFormField> = req
                .body
                .multipart
                .iter()
                .filter(|f| f.enabled && !f.key.trim().is_empty())
                .map(|f| {
                    let k = maybe_interpolate(f.key.trim(), vars, resolve_vars);
                    let v = maybe_interpolate(&f.value, vars, resolve_vars);
                    match f.kind {
                        FormFieldKind::Text => ResolvedFormField::Text(k, v),
                        FormFieldKind::File => ResolvedFormField::File(k, v),
                    }
                })
                .collect();
            ResolvedBody::Multipart(fields)
        }
        BodyMode::Binary => {
            let p = maybe_interpolate(req.body.binary_path.trim(), vars, resolve_vars);
            ResolvedBody::Binary(p)
        }
        BodyMode::GraphQl => {
            let query = maybe_interpolate(&req.body.graphql_query, vars, resolve_vars);
            let vars_raw = maybe_interpolate(&req.body.graphql_variables, vars, resolve_vars);
            let vars_json: Value = serde_json::from_str(&vars_raw).unwrap_or_else(|_| json!({}));
            let payload = serde_json::to_string_pretty(&json!({
                "query": query,
                "variables": vars_json
            }))
            .unwrap_or_default();
            if !has_header_ci(&headers, "Content-Type") {
                headers.push(("Content-Type".to_string(), "application/json".to_string()));
            }
            ResolvedBody::Raw(payload)
        }
    };

    ResolvedRequest {
        method: req.method.as_str().to_string(),
        url,
        headers,
        basic_auth,
        body,
        verify_ssl: req.settings.verify_ssl,
        follow_redirects: req.settings.follow_redirects,
        timeout_secs: req.settings.timeout_secs.max(1),
    }
}

pub fn generate_code_snippet(
    language: CodeLanguage,
    req: &ApiRequest,
    vars: &HashMap<String, String>,
    inherited_auth: &AuthConfig,
    inherited_headers: &[KeyValue],
    resolve_vars: bool,
) -> String {
    let r = resolve_request(req, vars, inherited_auth, inherited_headers, resolve_vars);
    match language {
        CodeLanguage::Curl => gen_curl(&r),
        CodeLanguage::Bash => gen_bash(&r),
        CodeLanguage::PythonRequests => gen_python(&r),
        CodeLanguage::GoNetHttp => gen_go(&r),
        CodeLanguage::PhpCurl => gen_php(&r),
        CodeLanguage::JavaScriptFetch => gen_js_fetch(&r),
        CodeLanguage::NodeAxios => gen_node_axios(&r),
        CodeLanguage::RustReqwest => gen_rust_reqwest(&r),
        CodeLanguage::JavaHttpClient => gen_java(&r),
        CodeLanguage::CSharpHttpClient => gen_csharp(&r),
        CodeLanguage::Httpie => gen_httpie(&r),
        CodeLanguage::RawHttp => gen_raw_http(&r),
    }
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn double_quote_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn php_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
}

fn basic_auth_header_value(u: &str, p: &str) -> String {
    let encoded = base64::engine::general_purpose::STANDARD.encode(format!("{u}:{p}"));
    format!("Basic {encoded}")
}

fn urlencoded_body_string(pairs: &[(String, String)]) -> String {
    let mut ser = url::form_urlencoded::Serializer::new(String::new());
    for (k, v) in pairs {
        ser.append_pair(k, v);
    }
    ser.finish()
}

fn headers_with_basic(r: &ResolvedRequest) -> Vec<(String, String)> {
    let mut all = r.headers.clone();
    if let Some((u, p)) = &r.basic_auth {
        if !has_header_ci(&all, "Authorization") {
            all.push(("Authorization".to_string(), basic_auth_header_value(u, p)));
        }
    }
    all
}

fn gen_curl(r: &ResolvedRequest) -> String {
    let mut parts = vec![format!("curl -X {}", r.method)];
    parts.push(shell_quote(&r.url));

    if !r.verify_ssl {
        parts.push("-k".to_string());
    }
    if r.follow_redirects {
        parts.push("-L".to_string());
    }

    for (k, v) in &r.headers {
        parts.push(format!("-H {}", shell_quote(&format!("{k}: {v}"))));
    }
    if let Some((u, p)) = &r.basic_auth {
        parts.push(format!("-u {}", shell_quote(&format!("{u}:{p}"))));
    }

    match &r.body {
        ResolvedBody::None => {}
        ResolvedBody::Raw(content) => {
            parts.push(format!("--data-raw {}", shell_quote(content)));
        }
        ResolvedBody::UrlEncoded(pairs) => {
            for (k, v) in pairs {
                parts.push(format!(
                    "--data-urlencode {}",
                    shell_quote(&format!("{k}={v}"))
                ));
            }
        }
        ResolvedBody::Multipart(fields) => {
            for f in fields {
                match f {
                    ResolvedFormField::Text(k, v) => {
                        parts.push(format!("-F {}", shell_quote(&format!("{k}={v}"))));
                    }
                    ResolvedFormField::File(k, path) => {
                        parts.push(format!("-F {}", shell_quote(&format!("{k}=@{path}"))));
                    }
                }
            }
        }
        ResolvedBody::Binary(path) => {
            if !path.is_empty() {
                parts.push(format!(
                    "--data-binary {}",
                    shell_quote(&format!("@{path}"))
                ));
            }
        }
    }

    parts.join(" \\\n  ")
}

fn gen_bash(r: &ResolvedRequest) -> String {
    let mut out = String::new();
    out.push_str("#!/usr/bin/env bash\n");
    out.push_str("set -euo pipefail\n\n");
    out.push_str(&format!("URL={}\n\n", shell_quote(&r.url)));

    let mut parts = vec![
        "curl --silent --show-error --fail-with-body".to_string(),
        format!("-X {}", r.method),
        "\"$URL\"".to_string(),
    ];
    if !r.verify_ssl {
        parts.push("-k".to_string());
    }
    if r.follow_redirects {
        parts.push("-L".to_string());
    }
    for (k, v) in &r.headers {
        parts.push(format!("-H {}", shell_quote(&format!("{k}: {v}"))));
    }
    if let Some((u, p)) = &r.basic_auth {
        parts.push(format!("-u {}", shell_quote(&format!("{u}:{p}"))));
    }

    match &r.body {
        ResolvedBody::None => {}
        ResolvedBody::Raw(content) => {
            parts.push(format!("--data-raw {}", shell_quote(content)));
        }
        ResolvedBody::UrlEncoded(pairs) => {
            for (k, v) in pairs {
                parts.push(format!(
                    "--data-urlencode {}",
                    shell_quote(&format!("{k}={v}"))
                ));
            }
        }
        ResolvedBody::Multipart(fields) => {
            for f in fields {
                match f {
                    ResolvedFormField::Text(k, v) => {
                        parts.push(format!("-F {}", shell_quote(&format!("{k}={v}"))));
                    }
                    ResolvedFormField::File(k, path) => {
                        parts.push(format!("-F {}", shell_quote(&format!("{k}=@{path}"))));
                    }
                }
            }
        }
        ResolvedBody::Binary(path) => {
            if !path.is_empty() {
                parts.push(format!(
                    "--data-binary {}",
                    shell_quote(&format!("@{path}"))
                ));
            }
        }
    }

    out.push_str(&parts.join(" \\\n  "));
    out.push('\n');
    out
}

fn gen_python(r: &ResolvedRequest) -> String {
    let mut out = String::from("import requests\n\n");
    out.push_str(&format!("url = {}\n", double_quote_escape(&r.url)));

    if !r.headers.is_empty() {
        out.push_str("headers = {\n");
        for (k, v) in &r.headers {
            out.push_str(&format!(
                "    {}: {},\n",
                double_quote_escape(k),
                double_quote_escape(v)
            ));
        }
        out.push_str("}\n");
    }

    let mut extra_args = Vec::new();
    if !r.headers.is_empty() {
        extra_args.push("headers=headers".to_string());
    }
    if let Some((u, p)) = &r.basic_auth {
        extra_args.push(format!(
            "auth=({}, {})",
            double_quote_escape(u),
            double_quote_escape(p)
        ));
    }

    match &r.body {
        ResolvedBody::None => {}
        ResolvedBody::Raw(content) => {
            if serde_json::from_str::<Value>(content.trim()).is_ok()
                && r.headers
                    .iter()
                    .any(|(k, v)| k.eq_ignore_ascii_case("content-type") && v.contains("json"))
            {
                out.push_str(&format!("payload = {}\n", double_quote_escape(content)));
                extra_args.push("data=payload.encode(\"utf-8\")".to_string());
            } else {
                out.push_str(&format!("payload = {}\n", double_quote_escape(content)));
                extra_args.push("data=payload".to_string());
            }
        }
        ResolvedBody::UrlEncoded(pairs) => {
            out.push_str("payload = {\n");
            for (k, v) in pairs {
                out.push_str(&format!(
                    "    {}: {},\n",
                    double_quote_escape(k),
                    double_quote_escape(v)
                ));
            }
            out.push_str("}\n");
            extra_args.push("data=payload".to_string());
        }
        ResolvedBody::Multipart(fields) => {
            let mut text_fields = Vec::new();
            let mut file_fields = Vec::new();
            for f in fields {
                match f {
                    ResolvedFormField::Text(k, v) => text_fields.push((k, v)),
                    ResolvedFormField::File(k, p) => file_fields.push((k, p)),
                }
            }
            if !text_fields.is_empty() {
                out.push_str("data = {\n");
                for (k, v) in text_fields {
                    out.push_str(&format!(
                        "    {}: {},\n",
                        double_quote_escape(k),
                        double_quote_escape(v)
                    ));
                }
                out.push_str("}\n");
                extra_args.push("data=data".to_string());
            }
            if !file_fields.is_empty() {
                out.push_str("files = [\n");
                for (k, p) in file_fields {
                    out.push_str(&format!(
                        "    ({}, open({}, \"rb\")),\n",
                        double_quote_escape(k),
                        double_quote_escape(p)
                    ));
                }
                out.push_str("]\n");
                extra_args.push("files=files".to_string());
            }
        }
        ResolvedBody::Binary(path) => {
            out.push_str(&format!(
                "with open({}, \"rb\") as f:\n    payload = f.read()\n",
                double_quote_escape(path)
            ));
            extra_args.push("data=payload".to_string());
        }
    }

    if !r.verify_ssl {
        extra_args.push("verify=False".to_string());
    }
    if !r.follow_redirects {
        extra_args.push("allow_redirects=False".to_string());
    }
    extra_args.push(format!("timeout={}", r.timeout_secs));

    out.push_str(&format!(
        "\nresponse = requests.request(\n    {},\n    url,\n",
        double_quote_escape(&r.method)
    ));
    for arg in extra_args {
        out.push_str(&format!("    {arg},\n"));
    }
    out.push_str(")\n\nprint(response.status_code)\nprint(response.text)\n");
    out
}

fn gen_go(r: &ResolvedRequest) -> String {
    let mut imports = vec!["\"fmt\"", "\"io\"", "\"net/http\""];
    match &r.body {
        ResolvedBody::None => {}
        ResolvedBody::Raw(_) => imports.push("\"strings\""),
        ResolvedBody::UrlEncoded(_) => {
            imports.push("\"net/url\"");
            imports.push("\"strings\"");
        }
        ResolvedBody::Multipart(_) => {
            imports.push("\"bytes\"");
            imports.push("\"mime/multipart\"");
            imports.push("\"os\"");
            imports.push("\"path/filepath\"");
        }
        ResolvedBody::Binary(_) => imports.push("\"os\""),
    }
    if !r.verify_ssl {
        imports.push("\"crypto/tls\"");
    }
    imports.sort();
    imports.dedup();

    let mut out = String::from("package main\n\nimport (\n");
    for imp in imports {
        out.push_str(&format!("\t{imp}\n"));
    }
    out.push_str(")\n\nfunc main() {\n");
    out.push_str(&format!("\turlStr := {}\n", double_quote_escape(&r.url)));

    let body_expr = match &r.body {
        ResolvedBody::None => "nil".to_string(),
        ResolvedBody::Raw(content) => {
            out.push_str(&format!(
                "\tpayload := strings.NewReader({})\n",
                double_quote_escape(content)
            ));
            "payload".to_string()
        }
        ResolvedBody::UrlEncoded(pairs) => {
            out.push_str("\tform := url.Values{}\n");
            for (k, v) in pairs {
                out.push_str(&format!(
                    "\tform.Add({}, {})\n",
                    double_quote_escape(k),
                    double_quote_escape(v)
                ));
            }
            out.push_str("\tpayload := strings.NewReader(form.Encode())\n");
            "payload".to_string()
        }
        ResolvedBody::Multipart(fields) => {
            out.push_str("\tpayload := &bytes.Buffer{}\n");
            out.push_str("\twriter := multipart.NewWriter(payload)\n");
            for f in fields {
                match f {
                    ResolvedFormField::Text(k, v) => {
                        out.push_str(&format!(
                            "\t_ = writer.WriteField({}, {})\n",
                            double_quote_escape(k),
                            double_quote_escape(v)
                        ));
                    }
                    ResolvedFormField::File(k, path) => {
                        out.push_str(&format!(
                            "\tfile, err := os.Open({})\n\tif err != nil {{\n\t\tpanic(err)\n\t}}\n\tdefer file.Close()\n\tpart, err := writer.CreateFormFile({}, filepath.Base({}))\n\tif err != nil {{\n\t\tpanic(err)\n\t}}\n\t_, _ = io.Copy(part, file)\n",
                            double_quote_escape(path),
                            double_quote_escape(k),
                            double_quote_escape(path)
                        ));
                    }
                }
            }
            out.push_str("\t_ = writer.Close()\n");
            "payload".to_string()
        }
        ResolvedBody::Binary(path) => {
            out.push_str(&format!(
                "\tpayload, err := os.Open({})\n\tif err != nil {{\n\t\tpanic(err)\n\t}}\n\tdefer payload.Close()\n",
                double_quote_escape(path)
            ));
            "payload".to_string()
        }
    };

    out.push_str(&format!(
        "\n\treq, err := http.NewRequest({}, urlStr, {body_expr})\n\tif err != nil {{\n\t\tpanic(err)\n\t}}\n",
        double_quote_escape(&r.method)
    ));

    if matches!(r.body, ResolvedBody::Multipart(_)) {
        out.push_str("\treq.Header.Set(\"Content-Type\", writer.FormDataContentType())\n");
    }
    for (k, v) in &r.headers {
        out.push_str(&format!(
            "\treq.Header.Add({}, {})\n",
            double_quote_escape(k),
            double_quote_escape(v)
        ));
    }
    if let Some((u, p)) = &r.basic_auth {
        out.push_str(&format!(
            "\treq.SetBasicAuth({}, {})\n",
            double_quote_escape(u),
            double_quote_escape(p)
        ));
    }

    if !r.verify_ssl {
        out.push_str("\n\tclient := &http.Client{\n\t\tTransport: &http.Transport{\n\t\t\tTLSClientConfig: &tls.Config{InsecureSkipVerify: true},\n\t\t},\n\t}\n");
    } else {
        out.push_str("\n\tclient := &http.Client{}\n");
    }

    out.push_str("\tresp, err := client.Do(req)\n\tif err != nil {\n\t\tpanic(err)\n\t}\n\tdefer resp.Body.Close()\n\n");
    out.push_str("\tbody, err := io.ReadAll(resp.Body)\n\tif err != nil {\n\t\tpanic(err)\n\t}\n");
    out.push_str("\tfmt.Println(resp.Status)\n\tfmt.Println(string(body))\n}\n");
    out
}

fn gen_php(r: &ResolvedRequest) -> String {
    let mut out = String::from("<?php\n\n$curl = curl_init();\n\n");
    out.push_str("curl_setopt_array($curl, [\n");
    out.push_str(&format!(
        "    CURLOPT_URL => {},\n",
        php_single_quote(&r.url)
    ));
    out.push_str("    CURLOPT_RETURNTRANSFER => true,\n");
    out.push_str(&format!("    CURLOPT_TIMEOUT => {},\n", r.timeout_secs));
    out.push_str(&format!(
        "    CURLOPT_FOLLOWLOCATION => {},\n",
        if r.follow_redirects { "true" } else { "false" }
    ));
    out.push_str(&format!(
        "    CURLOPT_CUSTOMREQUEST => {},\n",
        php_single_quote(&r.method)
    ));

    if !r.verify_ssl {
        out.push_str("    CURLOPT_SSL_VERIFYPEER => false,\n");
        out.push_str("    CURLOPT_SSL_VERIFYHOST => 0,\n");
    }

    if let Some((u, p)) = &r.basic_auth {
        out.push_str(&format!(
            "    CURLOPT_USERPWD => {},\n",
            php_single_quote(&format!("{u}:{p}"))
        ));
    }

    match &r.body {
        ResolvedBody::None => {}
        ResolvedBody::Raw(content) => {
            out.push_str(&format!(
                "    CURLOPT_POSTFIELDS => {},\n",
                php_single_quote(content)
            ));
        }
        ResolvedBody::UrlEncoded(pairs) => {
            out.push_str("    CURLOPT_POSTFIELDS => http_build_query([\n");
            for (k, v) in pairs {
                out.push_str(&format!(
                    "        {} => {},\n",
                    php_single_quote(k),
                    php_single_quote(v)
                ));
            }
            out.push_str("    ]),\n");
        }
        ResolvedBody::Multipart(fields) => {
            out.push_str("    CURLOPT_POSTFIELDS => [\n");
            for f in fields {
                match f {
                    ResolvedFormField::Text(k, v) => {
                        out.push_str(&format!(
                            "        {} => {},\n",
                            php_single_quote(k),
                            php_single_quote(v)
                        ));
                    }
                    ResolvedFormField::File(k, path) => {
                        out.push_str(&format!(
                            "        {} => new CURLFile({}),\n",
                            php_single_quote(k),
                            php_single_quote(path)
                        ));
                    }
                }
            }
            out.push_str("    ],\n");
        }
        ResolvedBody::Binary(path) => {
            out.push_str(&format!(
                "    CURLOPT_POSTFIELDS => file_get_contents({}),\n",
                php_single_quote(path)
            ));
        }
    }

    if !r.headers.is_empty() {
        out.push_str("    CURLOPT_HTTPHEADER => [\n");
        for (k, v) in &r.headers {
            out.push_str(&format!(
                "        {},\n",
                php_single_quote(&format!("{k}: {v}"))
            ));
        }
        out.push_str("    ],\n");
    }

    out.push_str("]);\n\n$response = curl_exec($curl);\n");
    out.push_str("if ($response === false) {\n    echo 'Erro cURL: ' . curl_error($curl);\n} else {\n    echo $response;\n}\n");
    out.push_str("curl_close($curl);\n");
    out
}

fn gen_js_fetch(r: &ResolvedRequest) -> String {
    let headers = headers_with_basic(r);
    let mut out = String::new();

    let body_var = match &r.body {
        ResolvedBody::None => None,
        ResolvedBody::Raw(content) => {
            out.push_str(&format!(
                "const body = {};\n\n",
                double_quote_escape(content)
            ));
            Some("body")
        }
        ResolvedBody::UrlEncoded(pairs) => {
            out.push_str("const body = new URLSearchParams({\n");
            for (k, v) in pairs {
                out.push_str(&format!(
                    "  {}: {},\n",
                    double_quote_escape(k),
                    double_quote_escape(v)
                ));
            }
            out.push_str("});\n\n");
            Some("body")
        }
        ResolvedBody::Multipart(fields) => {
            out.push_str("const body = new FormData();\n");
            for f in fields {
                match f {
                    ResolvedFormField::Text(k, v) => {
                        out.push_str(&format!(
                            "body.append({}, {});\n",
                            double_quote_escape(k),
                            double_quote_escape(v)
                        ));
                    }
                    ResolvedFormField::File(k, path) => {
                        out.push_str(&format!(
                            "// Anexe o arquivo: {path}\nbody.append({}, fileInput.files[0]);\n",
                            double_quote_escape(k)
                        ));
                    }
                }
            }
            out.push('\n');
            Some("body")
        }
        ResolvedBody::Binary(path) => {
            out.push_str(&format!(
                "// Arquivo binário: {path}\nconst body = fileBlob;\n\n"
            ));
            Some("body")
        }
    };

    out.push_str(&format!(
        "const response = await fetch({}, {{\n",
        double_quote_escape(&r.url)
    ));
    out.push_str(&format!("  method: {},\n", double_quote_escape(&r.method)));
    if !headers.is_empty() {
        out.push_str("  headers: {\n");
        for (k, v) in &headers {
            out.push_str(&format!(
                "    {}: {},\n",
                double_quote_escape(k),
                double_quote_escape(v)
            ));
        }
        out.push_str("  },\n");
    }
    if let Some(bv) = body_var {
        out.push_str(&format!("  body: {bv},\n"));
    }
    if !r.follow_redirects {
        out.push_str("  redirect: \"manual\",\n");
    }
    out.push_str(
        "});\n\nconst text = await response.text();\nconsole.log(response.status, text);\n",
    );
    out
}

fn gen_node_axios(r: &ResolvedRequest) -> String {
    let mut out = String::from("const axios = require('axios');\n");
    if matches!(r.body, ResolvedBody::Multipart(_) | ResolvedBody::Binary(_)) {
        out.push_str("const fs = require('fs');\n");
    }
    if matches!(r.body, ResolvedBody::Multipart(_)) {
        out.push_str("const FormData = require('form-data');\n");
    }
    out.push('\n');

    let data_expr = match &r.body {
        ResolvedBody::None => None,
        ResolvedBody::Raw(content) => {
            out.push_str(&format!(
                "const data = {};\n\n",
                double_quote_escape(content)
            ));
            Some("data")
        }
        ResolvedBody::UrlEncoded(pairs) => {
            out.push_str("const data = new URLSearchParams({\n");
            for (k, v) in pairs {
                out.push_str(&format!(
                    "  {}: {},\n",
                    double_quote_escape(k),
                    double_quote_escape(v)
                ));
            }
            out.push_str("});\n\n");
            Some("data")
        }
        ResolvedBody::Multipart(fields) => {
            out.push_str("const data = new FormData();\n");
            for f in fields {
                match f {
                    ResolvedFormField::Text(k, v) => {
                        out.push_str(&format!(
                            "data.append({}, {});\n",
                            double_quote_escape(k),
                            double_quote_escape(v)
                        ));
                    }
                    ResolvedFormField::File(k, path) => {
                        out.push_str(&format!(
                            "data.append({}, fs.createReadStream({}));\n",
                            double_quote_escape(k),
                            double_quote_escape(path)
                        ));
                    }
                }
            }
            out.push('\n');
            Some("data")
        }
        ResolvedBody::Binary(path) => {
            out.push_str(&format!(
                "const data = fs.readFileSync({});\n\n",
                double_quote_escape(path)
            ));
            Some("data")
        }
    };

    out.push_str("const config = {\n");
    out.push_str(&format!(
        "  method: {},\n",
        double_quote_escape(&r.method.to_lowercase())
    ));
    out.push_str(&format!("  url: {},\n", double_quote_escape(&r.url)));
    if !r.headers.is_empty() || matches!(r.body, ResolvedBody::Multipart(_)) {
        out.push_str("  headers: {\n");
        for (k, v) in &r.headers {
            out.push_str(&format!(
                "    {}: {},\n",
                double_quote_escape(k),
                double_quote_escape(v)
            ));
        }
        if matches!(r.body, ResolvedBody::Multipart(_)) {
            out.push_str("    ...data.getHeaders(),\n");
        }
        out.push_str("  },\n");
    }
    if let Some((u, p)) = &r.basic_auth {
        out.push_str(&format!(
            "  auth: {{ username: {}, password: {} }},\n",
            double_quote_escape(u),
            double_quote_escape(p)
        ));
    }
    if let Some(d) = data_expr {
        out.push_str(&format!("  data: {d},\n"));
    }
    out.push_str(&format!("  timeout: {},\n", r.timeout_secs * 1000));
    out.push_str("};\n\n");
    out.push_str("axios.request(config)\n  .then((res) => console.log(res.status, res.data))\n  .catch((err) => console.error(err));\n");
    out
}

fn gen_rust_reqwest(r: &ResolvedRequest) -> String {
    let mut out = String::from(
        "use reqwest::{Client, Method};\n\n#[tokio::main]\nasync fn main() -> Result<(), Box<dyn std::error::Error>> {\n",
    );
    if !r.verify_ssl {
        out.push_str("    let client = Client::builder()\n        .danger_accept_invalid_certs(true)\n        .build()?;\n");
    } else {
        out.push_str("    let client = Client::new();\n");
    }

    out.push_str(&format!(
        "    let mut req = client.request(Method::from_bytes(b{})?, {});\n",
        double_quote_escape(&r.method),
        double_quote_escape(&r.url)
    ));
    for (k, v) in &r.headers {
        out.push_str(&format!(
            "    req = req.header({}, {});\n",
            double_quote_escape(k),
            double_quote_escape(v)
        ));
    }
    if let Some((u, p)) = &r.basic_auth {
        out.push_str(&format!(
            "    req = req.basic_auth({}, Some({}));\n",
            double_quote_escape(u),
            double_quote_escape(p)
        ));
    }

    match &r.body {
        ResolvedBody::None => {}
        ResolvedBody::Raw(content) => {
            out.push_str(&format!(
                "    req = req.body({});\n",
                double_quote_escape(content)
            ));
        }
        ResolvedBody::UrlEncoded(pairs) => {
            out.push_str("    let params = [\n");
            for (k, v) in pairs {
                out.push_str(&format!(
                    "        ({}, {}),\n",
                    double_quote_escape(k),
                    double_quote_escape(v)
                ));
            }
            out.push_str("    ];\n    req = req.form(&params);\n");
        }
        ResolvedBody::Multipart(fields) => {
            out.push_str("    let form = reqwest::multipart::Form::new()");
            for f in fields {
                match f {
                    ResolvedFormField::Text(k, v) => {
                        out.push_str(&format!(
                            "\n        .text({}, {})",
                            double_quote_escape(k),
                            double_quote_escape(v)
                        ));
                    }
                    ResolvedFormField::File(k, path) => {
                        out.push_str(&format!(
                            "\n        .file({}, {}).await?",
                            double_quote_escape(k),
                            double_quote_escape(path)
                        ));
                    }
                }
            }
            out.push_str(";\n    req = req.multipart(form);\n");
        }
        ResolvedBody::Binary(path) => {
            out.push_str(&format!(
                "    let bytes = std::fs::read({})?;\n    req = req.body(bytes);\n",
                double_quote_escape(path)
            ));
        }
    }

    out.push_str("\n    let resp = req.send().await?;\n");
    out.push_str("    println!(\"Status: {}\", resp.status());\n");
    out.push_str("    println!(\"{}\", resp.text().await?);\n    Ok(())\n}\n");
    out
}

fn gen_java(r: &ResolvedRequest) -> String {
    let headers = headers_with_basic(r);
    let mut out = String::from(
        "import java.net.URI;\nimport java.net.http.HttpClient;\nimport java.net.http.HttpRequest;\nimport java.net.http.HttpResponse;\n\n",
    );
    out.push_str(
        "public class Main {\n    public static void main(String[] args) throws Exception {\n",
    );
    out.push_str("        HttpClient client = HttpClient.newHttpClient();\n");

    let body_publisher = match &r.body {
        ResolvedBody::None => "HttpRequest.BodyPublishers.noBody()".to_string(),
        ResolvedBody::Raw(content) => format!(
            "HttpRequest.BodyPublishers.ofString({})",
            double_quote_escape(content)
        ),
        ResolvedBody::UrlEncoded(pairs) => format!(
            "HttpRequest.BodyPublishers.ofString({})",
            double_quote_escape(&urlencoded_body_string(pairs))
        ),
        ResolvedBody::Multipart(_) => {
            "HttpRequest.BodyPublishers.ofString(\"/* multipart/form-data */\")".to_string()
        }
        ResolvedBody::Binary(path) => format!(
            "HttpRequest.BodyPublishers.ofFile(java.nio.file.Path.of({}))",
            double_quote_escape(path)
        ),
    };

    out.push_str(&format!(
        "        HttpRequest request = HttpRequest.newBuilder()\n            .uri(URI.create({}))\n            .method({}, {body_publisher})\n",
        double_quote_escape(&r.url),
        double_quote_escape(&r.method)
    ));
    for (k, v) in &headers {
        out.push_str(&format!(
            "            .header({}, {})\n",
            double_quote_escape(k),
            double_quote_escape(v)
        ));
    }
    out.push_str("            .build();\n\n");
    out.push_str("        HttpResponse<String> response = client.send(request, HttpResponse.BodyHandlers.ofString());\n");
    out.push_str("        System.out.println(response.statusCode());\n");
    out.push_str("        System.out.println(response.body());\n    }\n}\n");
    out
}

fn gen_csharp(r: &ResolvedRequest) -> String {
    let headers = headers_with_basic(r);
    let mut out = String::from("using System;\nusing System.Net.Http;\nusing System.Text;\n\n");
    out.push_str("using var client = new HttpClient();\n");
    out.push_str(&format!(
        "using var request = new HttpRequestMessage(new HttpMethod({}), {});\n",
        double_quote_escape(&r.method),
        double_quote_escape(&r.url)
    ));

    let content_type = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
        .map(|(_, v)| v.as_str())
        .unwrap_or("application/json");

    for (k, v) in &headers {
        if k.eq_ignore_ascii_case("content-type") {
            continue;
        }
        out.push_str(&format!(
            "request.Headers.TryAddWithoutValidation({}, {});\n",
            double_quote_escape(k),
            double_quote_escape(v)
        ));
    }

    match &r.body {
        ResolvedBody::None => {}
        ResolvedBody::Raw(content) => {
            out.push_str(&format!(
                "request.Content = new StringContent({}, Encoding.UTF8, {});\n",
                double_quote_escape(content),
                double_quote_escape(content_type)
            ));
        }
        ResolvedBody::UrlEncoded(pairs) => {
            out.push_str("request.Content = new FormUrlEncodedContent(new[] {\n");
            for (k, v) in pairs {
                out.push_str(&format!(
                    "    new KeyValuePair<string, string>({}, {}),\n",
                    double_quote_escape(k),
                    double_quote_escape(v)
                ));
            }
            out.push_str("});\n");
        }
        ResolvedBody::Multipart(fields) => {
            out.push_str("var form = new MultipartFormDataContent();\n");
            for f in fields {
                match f {
                    ResolvedFormField::Text(k, v) => {
                        out.push_str(&format!(
                            "form.Add(new StringContent({}), {});\n",
                            double_quote_escape(v),
                            double_quote_escape(k)
                        ));
                    }
                    ResolvedFormField::File(k, path) => {
                        out.push_str(&format!(
                            "form.Add(new StreamContent(System.IO.File.OpenRead({})), {}, System.IO.Path.GetFileName({}));\n",
                            double_quote_escape(path),
                            double_quote_escape(k),
                            double_quote_escape(path)
                        ));
                    }
                }
            }
            out.push_str("request.Content = form;\n");
        }
        ResolvedBody::Binary(path) => {
            out.push_str(&format!(
                "request.Content = new ByteArrayContent(System.IO.File.ReadAllBytes({}));\n",
                double_quote_escape(path)
            ));
        }
    }

    out.push_str("\nusing var response = await client.SendAsync(request);\n");
    out.push_str("Console.WriteLine((int)response.StatusCode);\n");
    out.push_str("Console.WriteLine(await response.Content.ReadAsStringAsync());\n");
    out
}

fn gen_httpie(r: &ResolvedRequest) -> String {
    let mut parts = vec!["http".to_string()];
    if !r.verify_ssl {
        parts.push("--verify=no".to_string());
    }
    if r.follow_redirects {
        parts.push("--follow".to_string());
    }
    if let Some((u, p)) = &r.basic_auth {
        parts.push(format!("-a {}", shell_quote(&format!("{u}:{p}"))));
    }
    if matches!(
        r.body,
        ResolvedBody::UrlEncoded(_) | ResolvedBody::Multipart(_)
    ) {
        parts.push("--form".to_string());
    }

    parts.push(r.method.clone());
    parts.push(shell_quote(&r.url));

    for (k, v) in &r.headers {
        parts.push(shell_quote(&format!("{k}:{v}")));
    }

    match &r.body {
        ResolvedBody::None => {}
        ResolvedBody::Raw(content) => {
            return format!(
                "echo {} | \\\n  {}",
                shell_quote(content),
                parts.join(" \\\n  ")
            );
        }
        ResolvedBody::UrlEncoded(pairs) => {
            for (k, v) in pairs {
                parts.push(shell_quote(&format!("{k}={v}")));
            }
        }
        ResolvedBody::Multipart(fields) => {
            for f in fields {
                match f {
                    ResolvedFormField::Text(k, v) => {
                        parts.push(shell_quote(&format!("{k}={v}")));
                    }
                    ResolvedFormField::File(k, path) => {
                        parts.push(shell_quote(&format!("{k}@{path}")));
                    }
                }
            }
        }
        ResolvedBody::Binary(path) => {
            if !path.is_empty() {
                return format!("{} < {}", parts.join(" \\\n  "), shell_quote(path));
            }
        }
    }

    parts.join(" \\\n  ")
}

fn gen_raw_http(r: &ResolvedRequest) -> String {
    let headers = headers_with_basic(r);
    let (host, path_and_query) = if let Ok(parsed) = url::Url::parse(&r.url) {
        let host = match parsed.port() {
            Some(port) => format!("{}:{port}", parsed.host_str().unwrap_or("")),
            None => parsed.host_str().unwrap_or("").to_string(),
        };
        let pq = match parsed.query() {
            Some(q) => format!("{}?{q}", parsed.path()),
            None => parsed.path().to_string(),
        };
        (host, pq)
    } else {
        (String::new(), r.url.clone())
    };

    let mut out = format!("{} {} HTTP/1.1\n", r.method, path_and_query);
    if !host.is_empty() && !has_header_ci(&headers, "Host") {
        out.push_str(&format!("Host: {host}\n"));
    }
    for (k, v) in &headers {
        out.push_str(&format!("{k}: {v}\n"));
    }

    let body_str = match &r.body {
        ResolvedBody::None => String::new(),
        ResolvedBody::Raw(c) => c.clone(),
        ResolvedBody::UrlEncoded(pairs) => urlencoded_body_string(pairs),
        ResolvedBody::Multipart(fields) => fields
            .iter()
            .map(|f| match f {
                ResolvedFormField::Text(k, v) => format!("{k}={v}"),
                ResolvedFormField::File(k, p) => format!("{k}=@{p}"),
            })
            .collect::<Vec<_>>()
            .join("\n"),
        ResolvedBody::Binary(p) => format!("<binary file: {p}>"),
    };

    if !body_str.is_empty() {
        out.push_str(&format!(
            "Content-Length: {}\n\n{body_str}\n",
            body_str.len()
        ));
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{HttpMethod, RawContentType};

    fn sample_post_request() -> ApiRequest {
        let mut req = ApiRequest::new(
            "Criar Usuário",
            HttpMethod::Post,
            "https://api.exemplo.com/v1/users/:id",
        );
        req.headers = vec![KeyValue::new("X-Trace-Id", "{{traceId}}")];
        req.path_params = vec![KeyValue::new("id", "42")];
        req.query_params = vec![KeyValue::new("notify", "true")];
        req.auth = AuthConfig::Bearer {
            token: "{{token}}".to_string(),
        };
        req.body.mode = BodyMode::Raw;
        req.body.raw_type = RawContentType::Json;
        req.body.raw_content = r#"{"name":"Ana","active":true}"#.to_string();
        req
    }

    #[test]
    fn generates_all_languages_with_resolved_variables() {
        let req = sample_post_request();
        let mut vars = HashMap::new();
        vars.insert("traceId".to_string(), "abc-123".to_string());
        vars.insert("token".to_string(), "secret-jwt".to_string());

        for lang in CodeLanguage::all() {
            let code = generate_code_snippet(lang, &req, &vars, &AuthConfig::None, &[], true);
            assert!(
                !code.trim().is_empty(),
                "empty code generated for {:?}",
                lang
            );
            assert!(
                code.contains("users/42") && code.contains("notify=true"),
                "URL params missing for {:?}:\n{}",
                lang,
                code
            );
            assert!(
                code.contains("secret-jwt") && code.contains("abc-123"),
                "interpolated auth/header missing for {:?}:\n{}",
                lang,
                code
            );
            assert!(
                code.contains("Ana"),
                "body payload missing for {:?}:\n{}",
                lang,
                code
            );
        }
    }

    #[test]
    fn preserves_variable_placeholders_when_resolve_disabled() {
        let req = sample_post_request();
        let mut vars = HashMap::new();
        vars.insert("token".to_string(), "secret-jwt".to_string());

        let curl = generate_code_snippet(
            CodeLanguage::Curl,
            &req,
            &vars,
            &AuthConfig::None,
            &[],
            false,
        );
        assert!(curl.contains("{{token}}"));
        assert!(!curl.contains("secret-jwt"));
    }

    #[test]
    fn supports_basic_auth_and_url_encoded_forms() {
        let mut req = ApiRequest::new("Login", HttpMethod::Post, "https://auth.local/token");
        req.headers.clear();
        req.auth = AuthConfig::Basic {
            username: "admin".to_string(),
            password: "p@ss".to_string(),
        };
        req.body.mode = BodyMode::UrlEncoded;
        req.body.url_encoded = vec![KeyValue::new("grant_type", "client_credentials")];

        let vars = HashMap::new();
        let bash = generate_code_snippet(
            CodeLanguage::Bash,
            &req,
            &vars,
            &AuthConfig::None,
            &[],
            true,
        );
        assert!(bash.starts_with("#!/usr/bin/env bash"));
        assert!(bash.contains("-u 'admin:p@ss'"));
        assert!(bash.contains("--data-urlencode 'grant_type=client_credentials'"));

        let php = generate_code_snippet(
            CodeLanguage::PhpCurl,
            &req,
            &vars,
            &AuthConfig::None,
            &[],
            true,
        );
        assert!(php.contains("CURLOPT_USERPWD => 'admin:p@ss'"));
        assert!(php.contains("http_build_query"));

        let py = generate_code_snippet(
            CodeLanguage::PythonRequests,
            &req,
            &vars,
            &AuthConfig::None,
            &[],
            true,
        );
        assert!(py.contains("auth=(\"admin\", \"p@ss\")"));

        let go = generate_code_snippet(
            CodeLanguage::GoNetHttp,
            &req,
            &vars,
            &AuthConfig::None,
            &[],
            true,
        );
        assert!(go.contains("req.SetBasicAuth(\"admin\", \"p@ss\")"));
    }
}
