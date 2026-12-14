use crate::models::{ApiResponse, Assertion, AssertionKind, AssertionResult};
use crate::variables::interpolate;
use serde_json::Value;
use std::collections::HashMap;

pub fn evaluate_assertions(
    assertions: &[Assertion],
    response: &ApiResponse,
    vars: &HashMap<String, String>,
) -> Vec<AssertionResult> {
    let enabled: Vec<&Assertion> = assertions.iter().filter(|a| a.enabled).collect();
    if enabled.is_empty() {
        return Vec::new();
    }
    let needs_json = enabled.iter().any(|a| {
        matches!(
            a.kind,
            AssertionKind::JsonPathExists | AssertionKind::JsonPathEquals
        )
    });
    let parsed_json: Option<Value> = if needs_json {
        serde_json::from_str(&response.body_text).ok()
    } else {
        None
    };

    enabled
        .into_iter()
        .map(|a| evaluate_one(a, response, parsed_json.as_ref(), vars))
        .collect()
}

fn evaluate_one(
    assertion: &Assertion,
    response: &ApiResponse,
    parsed_json: Option<&Value>,
    vars: &HashMap<String, String>,
) -> AssertionResult {
    let target = interpolate(&assertion.target, vars);
    let expected = interpolate(&assertion.expected, vars);

    match assertion.kind {
        AssertionKind::StatusEquals => {
            let expected_code = expected.trim().parse::<u16>().ok();
            let passed = expected_code == Some(response.status);
            AssertionResult {
                passed,
                label: format!("Status == {}", expected.trim()),
                detail: if passed {
                    format!("Recebido {}", response.status)
                } else {
                    format!("Esperado {}, recebido {}", expected.trim(), response.status)
                },
            }
        }
        AssertionKind::StatusIn2xx => {
            let passed = (200..300).contains(&response.status);
            AssertionResult {
                passed,
                label: "Status é 2xx".to_string(),
                detail: format!("Recebido {} {}", response.status, response.status_text),
            }
        }
        AssertionKind::ResponseTimeLessThanMs => {
            let limit = expected.trim().parse::<u64>().unwrap_or(0);
            let passed = response.duration_ms < limit;
            AssertionResult {
                passed,
                label: format!("Tempo < {limit} ms"),
                detail: format!("Tempo real: {} ms", response.duration_ms),
            }
        }
        AssertionKind::HeaderExists => {
            let found = response
                .headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(target.trim()));
            AssertionResult {
                passed: found.is_some(),
                label: format!("Header '{}' existe", target.trim()),
                detail: match found {
                    Some((k, v)) => format!("{k}: {v}"),
                    None => "Header não encontrado".to_string(),
                },
            }
        }
        AssertionKind::HeaderEquals => {
            let found = response
                .headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(target.trim()));
            let passed = found
                .map(|(_, v)| {
                    v.eq_ignore_ascii_case(expected.trim()) || v.contains(expected.trim())
                })
                .unwrap_or(false);
            AssertionResult {
                passed,
                label: format!("Header '{}' == '{}'", target.trim(), expected.trim()),
                detail: match found {
                    Some((_, v)) => format!("Valor recebido: {v}"),
                    None => "Header não encontrado".to_string(),
                },
            }
        }
        AssertionKind::BodyContains => {
            let passed = response.body_text.contains(&expected);
            AssertionResult {
                passed,
                label: format!("Body contém '{}'", expected),
                detail: if passed {
                    "Trecho encontrado no corpo".to_string()
                } else {
                    "Trecho não encontrado no corpo".to_string()
                },
            }
        }
        AssertionKind::JsonPathExists => match parsed_json {
            None => AssertionResult {
                passed: false,
                label: format!("JSON '{}' existe", target.trim()),
                detail: "A resposta não é um JSON válido".to_string(),
            },
            Some(json) => {
                let val = lookup_json_path(json, target.trim());
                AssertionResult {
                    passed: val.is_some(),
                    label: format!("JSON '{}' existe", target.trim()),
                    detail: match val {
                        Some(v) => format!("Valor: {}", format_json_scalar(v)),
                        None => "Caminho não encontrado".to_string(),
                    },
                }
            }
        },
        AssertionKind::JsonPathEquals => match parsed_json {
            None => AssertionResult {
                passed: false,
                label: format!("JSON '{}' == '{}'", target.trim(), expected),
                detail: "A resposta não é um JSON válido".to_string(),
            },
            Some(json) => match lookup_json_path(json, target.trim()) {
                None => AssertionResult {
                    passed: false,
                    label: format!("JSON '{}' == '{}'", target.trim(), expected),
                    detail: "Caminho não encontrado".to_string(),
                },
                Some(val) => {
                    let actual = format_json_scalar(val);
                    let passed = actual == expected.trim();
                    AssertionResult {
                        passed,
                        label: format!("JSON '{}' == '{}'", target.trim(), expected.trim()),
                        detail: if passed {
                            format!("Valor confirmado: {actual}")
                        } else {
                            format!("Esperado '{}', recebido '{}'", expected.trim(), actual)
                        },
                    }
                }
            },
        },
    }
}

/// Supports paths like `data.user.name`, `items.0.id`, `$.items[0].id`.
pub fn lookup_json_path<'a>(root: &'a Value, path: &str) -> Option<&'a Value> {
    let cleaned = path.trim().trim_start_matches('$').trim_start_matches('.');
    if cleaned.is_empty() {
        return Some(root);
    }

    let mut current = root;
    // Split on '.' and handle bracket notation like `items[0]`
    for raw_seg in cleaned.split('.') {
        if raw_seg.is_empty() {
            continue;
        }
        // Parse segment into key + optional [index] suffixes
        let mut rest = raw_seg;
        if let Some(bracket_pos) = rest.find('[') {
            let key = &rest[..bracket_pos];
            if !key.is_empty() {
                current = current.get(key)?;
            }
            rest = &rest[bracket_pos..];
            while rest.starts_with('[') {
                let Some(end_pos) = rest.find(']') else {
                    return None;
                };
                if end_pos <= 1 {
                    return None;
                }
                let idx_str = &rest[1..end_pos];
                let idx: usize = idx_str.parse().ok()?;
                current = current.get(idx)?;
                rest = &rest[end_pos + 1..];
            }
            if !rest.is_empty() {
                return None;
            }
        } else if let Ok(idx) = rest.parse::<usize>() {
            // Try array index first, fallback to object key
            if let Some(arr_val) = current.get(idx) {
                current = arr_val;
            } else {
                current = current.get(rest)?;
            }
        } else {
            current = current.get(rest)?;
        }
    }

    Some(current)
}

fn format_json_scalar(val: &Value) -> String {
    match val {
        Value::String(s) => s.clone(),
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        other => other.to_string(),
    }
}
