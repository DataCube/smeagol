use crate::models::{Collection, EnvVariable, Environment, KeyValue};
use chrono::Utc;
use regex::Regex;
use std::collections::HashMap;
use std::sync::LazyLock;
use uuid::Uuid;

static VAR_REGEX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{\{\s*([^{}\s]+)\s*\}\}").unwrap());
static COLON_PARAM_REGEX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"/(:([A-Za-z_][A-Za-z0-9_]*))").unwrap());
static BRACE_PARAM_REGEX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{([A-Za-z_][A-Za-z0-9_]*)\}").unwrap());

/// Build the merged variable map following standard scope precedence:
/// Globals < Collection variables < Active Environment variables
pub fn build_variable_map(
    globals: &[EnvVariable],
    collection: Option<&Collection>,
    active_env: Option<&Environment>,
) -> HashMap<String, String> {
    let mut map = HashMap::new();

    for v in globals {
        if v.enabled && !v.key.trim().is_empty() {
            map.insert(v.key.trim().to_string(), v.value.clone());
        }
    }

    if let Some(col) = collection {
        if !col.base_url.trim().is_empty() {
            map.insert("baseUrl".to_string(), col.base_url.trim().to_string());
        }
        for v in &col.variables {
            if v.enabled && !v.key.trim().is_empty() {
                map.insert(v.key.trim().to_string(), v.effective_value().to_string());
            }
        }
    }

    if let Some(env) = active_env {
        for v in &env.variables {
            if v.enabled && !v.key.trim().is_empty() {
                map.insert(v.key.trim().to_string(), v.value.clone());
            }
        }
    }

    map
}

/// Interpolate `{{variable}}` placeholders and built-in dynamic variables.
pub fn interpolate(input: &str, vars: &HashMap<String, String>) -> String {
    // Support up to 3 passes for nested variables like {{baseUrl}} -> http://{{host}}:8080
    let mut current = input.to_string();
    for _ in 0..3 {
        let mut changed = false;
        let next = VAR_REGEX
            .replace_all(&current, |caps: &regex::Captures| {
                let name = &caps[1];
                if let Some(dynamic) = resolve_dynamic_var(name) {
                    changed = true;
                    return dynamic;
                }
                if let Some(val) = vars.get(name) {
                    changed = true;
                    return val.clone();
                }
                caps[0].to_string()
            })
            .into_owned();
        current = next;
        if !changed {
            break;
        }
    }
    current
}

fn resolve_dynamic_var(name: &str) -> Option<String> {
    match name {
        "$guid" | "$uuid" => Some(Uuid::new_v4().to_string()),
        "$timestamp" => Some(Utc::now().timestamp().to_string()),
        "$isoTimestamp" => Some(Utc::now().to_rfc3339()),
        "$randomInt" => {
            let nanos = Utc::now().timestamp_subsec_nanos();
            Some((nanos % 1000).to_string())
        }
        _ => None,
    }
}

/// Extract path parameter names like `/users/:id/posts/{postId}` (ignoring `{{var}}` syntax).
pub fn extract_path_param_names(url: &str) -> Vec<String> {
    // Strip query string and fragment first
    let without_query = url.split(['?', '#']).next().unwrap_or(url);
    // Strip scheme + host if present so `:8080` port isn't confused with `:param`
    let path_part = if let Some(idx) = without_query.find("://") {
        let after_scheme = &without_query[idx + 3..];
        if let Some(slash) = after_scheme.find('/') {
            &after_scheme[slash..]
        } else {
            ""
        }
    } else {
        without_query
    };

    // Temporarily mask `{{...}}` so `{var}` regex doesn't match template variables
    let masked = VAR_REGEX.replace_all(path_part, "__TEMPLATE_VAR__");

    let mut names = Vec::new();
    for cap in COLON_PARAM_REGEX.captures_iter(&masked) {
        let name = cap[2].to_string();
        if !names.contains(&name) {
            names.push(name);
        }
    }
    for cap in BRACE_PARAM_REGEX.captures_iter(&masked) {
        let name = cap[1].to_string();
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// Sync `path_params` list with path parameters currently detected in `url`,
/// preserving existing values and descriptions.
pub fn sync_path_params_from_url(url: &str, existing: &mut Vec<KeyValue>) {
    let detected = extract_path_param_names(url);
    let mut updated = Vec::with_capacity(detected.len());
    for name in detected {
        if let Some(old) = existing.iter().find(|kv| kv.key == name) {
            updated.push(old.clone());
        } else {
            updated.push(KeyValue::new(name, ""));
        }
    }
    *existing = updated;
}

/// Substitute `:param` and `{param}` in a URL path using enabled path_params.
pub fn apply_path_params(
    url: &str,
    path_params: &[KeyValue],
    vars: &HashMap<String, String>,
) -> String {
    let (base, suffix) = match url.find(['?', '#']) {
        Some(idx) => (&url[..idx], &url[idx..]),
        None => (url, ""),
    };

    let (prefix, path) = if let Some(idx) = base.find("://") {
        let after = &base[idx + 3..];
        if let Some(slash) = after.find('/') {
            let split_at = idx + 3 + slash;
            (&base[..split_at], &base[split_at..])
        } else {
            (base, "")
        }
    } else {
        ("", base)
    };

    let mut result_path = path.to_string();
    for param in path_params {
        if !param.enabled || param.key.trim().is_empty() {
            continue;
        }
        let val = interpolate(&param.value, vars);
        let encoded = url::form_urlencoded::byte_serialize(val.as_bytes()).collect::<String>();
        let colon_pat = format!("/:{key}", key = param.key.trim());
        let colon_rep = format!("/{encoded}");
        result_path = result_path.replace(&colon_pat, &colon_rep);

        let brace_pat = format!("{{{key}}}", key = param.key.trim());
        result_path = result_path.replace(&brace_pat, &encoded);
    }

    format!("{prefix}{result_path}{suffix}")
}

/// Parse query string from a URL into KeyValue pairs, keeping disabled items from `existing`.
pub fn parse_query_params_from_url(url: &str, existing: &[KeyValue]) -> Vec<KeyValue> {
    let mut result = Vec::new();
    if let Some(q_idx) = url.find('?') {
        let after_q = &url[q_idx + 1..];
        let query_str = after_q.split('#').next().unwrap_or(after_q);
        if !query_str.is_empty() {
            for pair in query_str.split('&') {
                if pair.is_empty() {
                    continue;
                }
                let (k, v) = match pair.split_once('=') {
                    Some((k, v)) => (k, v),
                    None => (pair, ""),
                };
                let desc = existing
                    .iter()
                    .find(|item| item.key == k && item.enabled)
                    .map(|i| i.description.clone())
                    .unwrap_or_default();
                result.push(KeyValue {
                    enabled: true,
                    key: k.to_string(),
                    value: v.to_string(),
                    description: desc,
                });
            }
        }
    }
    // Preserve disabled params so user doesn't lose unchecked rows
    for item in existing {
        if !item.enabled {
            result.push(item.clone());
        }
    }
    result
}

/// Rebuild the URL's query string from enabled `query_params`.
pub fn rebuild_url_with_query_params(url: &str, params: &[KeyValue]) -> String {
    let (before_hash, hash_part) = match url.split_once('#') {
        Some((a, b)) => (a, Some(b)),
        None => (url, None),
    };
    let base = before_hash.split('?').next().unwrap_or(before_hash);

    let pairs: Vec<String> = params
        .iter()
        .filter(|kv| kv.enabled && !kv.key.is_empty())
        .map(|kv| {
            if kv.value.is_empty() {
                kv.key.clone()
            } else {
                format!("{}={}", kv.key, kv.value)
            }
        })
        .collect();

    let mut rebuilt = base.to_string();
    if !pairs.is_empty() {
        rebuilt.push('?');
        rebuilt.push_str(&pairs.join("&"));
    }
    if let Some(h) = hash_part {
        rebuilt.push('#');
        rebuilt.push_str(h);
    }
    rebuilt
}
