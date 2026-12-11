use serde_json::Value;
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JsonScalarKind {
    String(String),
    Number(String),
    Bool(bool),
    Null,
    EmptyObject,
    EmptyArray,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JsonLineKind {
    OpenObject { end_idx: usize, child_count: usize },
    OpenArray { end_idx: usize, child_count: usize },
    CloseBrace,
    CloseBracket,
    Scalar(JsonScalarKind),
}

#[derive(Debug, Clone)]
pub struct JsonLine {
    pub line_number: usize,
    pub indent: usize,
    pub key: Option<String>,
    pub kind: JsonLineKind,
    pub trailing_comma: bool,
    pub search_text: String,
}

impl JsonLine {
    pub fn is_foldable(&self) -> bool {
        matches!(
            self.kind,
            JsonLineKind::OpenObject { .. } | JsonLineKind::OpenArray { .. }
        )
    }

    pub fn fold_end_idx(&self) -> Option<usize> {
        match self.kind {
            JsonLineKind::OpenObject { end_idx, .. } | JsonLineKind::OpenArray { end_idx, .. } => {
                Some(end_idx)
            }
            _ => None,
        }
    }
}

/// Pre-parsed flat line-indexed JSON document supporting O(1) subtree skipping for folding
/// and O(1) virtualized row rendering via `egui::ScrollArea::show_rows`.
#[derive(Debug, Clone)]
pub struct JsonTreeDoc {
    pub lines: Vec<JsonLine>,
}

const MAX_JSON_TREE_DEPTH: usize = 128;
const MAX_JSON_TREE_LINES: usize = 500_000;

impl JsonTreeDoc {
    pub fn parse(raw: &str) -> Option<Self> {
        let val: Value = serde_json::from_str(raw.trim()).ok()?;
        let mut lines = Vec::new();
        if !build_lines(&val, 0, None, false, &mut lines) {
            return None;
        }
        Some(Self { lines })
    }

    pub fn total_lines(&self) -> usize {
        self.lines.len()
    }

    /// Computes the list of line indices currently visible, respecting `collapsed` fold nodes
    /// (or showing all matching lines when `search_query` is non-empty).
    pub fn visible_line_indices(
        &self,
        collapsed: &HashSet<usize>,
        search_query: &str,
    ) -> Vec<usize> {
        let q = search_query.trim().to_lowercase();
        if !q.is_empty() {
            return self
                .lines
                .iter()
                .enumerate()
                .filter(|(_, line)| line.search_text.contains(&q))
                .map(|(idx, _)| idx)
                .collect();
        }

        let mut visible = Vec::with_capacity(self.lines.len());
        let mut idx = 0;
        while idx < self.lines.len() {
            visible.push(idx);
            if collapsed.contains(&idx) {
                if let Some(end_idx) = self.lines[idx].fold_end_idx() {
                    idx = end_idx + 1;
                    continue;
                }
            }
            idx += 1;
        }
        visible
    }

    /// Collapses all nested foldable objects/arrays (`indent >= 1`), or the root if only the root is foldable.
    pub fn collapse_nested(&self, collapsed: &mut HashSet<usize>) {
        collapsed.clear();
        let mut has_nested = false;
        for (idx, line) in self.lines.iter().enumerate() {
            if line.is_foldable() && line.indent >= 1 {
                collapsed.insert(idx);
                has_nested = true;
            }
        }
        if !has_nested && self.lines.first().map(|l| l.is_foldable()).unwrap_or(false) {
            collapsed.insert(0);
        }
    }

    /// Collapses every foldable node including the root.
    pub fn collapse_all(&self, collapsed: &mut HashSet<usize>) {
        collapsed.clear();
        for (idx, line) in self.lines.iter().enumerate() {
            if line.is_foldable() {
                collapsed.insert(idx);
            }
        }
    }
}

fn build_lines(
    val: &Value,
    indent: usize,
    key: Option<String>,
    trailing_comma: bool,
    out: &mut Vec<JsonLine>,
) -> bool {
    if indent > MAX_JSON_TREE_DEPTH || out.len() >= MAX_JSON_TREE_LINES {
        return false;
    }
    match val {
        Value::Object(map) => {
            if map.is_empty() {
                let search_text = make_search_text(key.as_deref(), "{}");
                out.push(JsonLine {
                    line_number: out.len() + 1,
                    indent,
                    key,
                    kind: JsonLineKind::Scalar(JsonScalarKind::EmptyObject),
                    trailing_comma,
                    search_text,
                });
                return true;
            }
            let open_idx = out.len();
            let search_text = make_search_text(key.as_deref(), "{");
            out.push(JsonLine {
                line_number: open_idx + 1,
                indent,
                key,
                kind: JsonLineKind::OpenObject {
                    end_idx: open_idx,
                    child_count: map.len(),
                },
                trailing_comma: false,
                search_text,
            });
            let len = map.len();
            for (i, (k, v)) in map.iter().enumerate() {
                if !build_lines(v, indent + 1, Some(k.clone()), i + 1 < len, out) {
                    return false;
                }
            }
            let close_idx = out.len();
            out.push(JsonLine {
                line_number: close_idx + 1,
                indent,
                key: None,
                kind: JsonLineKind::CloseBrace,
                trailing_comma,
                search_text: "}".to_string(),
            });
            if let JsonLineKind::OpenObject { end_idx, .. } = &mut out[open_idx].kind {
                *end_idx = close_idx;
            }
            true
        }
        Value::Array(arr) => {
            if arr.is_empty() {
                let search_text = make_search_text(key.as_deref(), "[]");
                out.push(JsonLine {
                    line_number: out.len() + 1,
                    indent,
                    key,
                    kind: JsonLineKind::Scalar(JsonScalarKind::EmptyArray),
                    trailing_comma,
                    search_text,
                });
                return true;
            }
            let open_idx = out.len();
            let search_text = make_search_text(key.as_deref(), "[");
            out.push(JsonLine {
                line_number: open_idx + 1,
                indent,
                key,
                kind: JsonLineKind::OpenArray {
                    end_idx: open_idx,
                    child_count: arr.len(),
                },
                trailing_comma: false,
                search_text,
            });
            let len = arr.len();
            for (i, item) in arr.iter().enumerate() {
                if !build_lines(item, indent + 1, None, i + 1 < len, out) {
                    return false;
                }
            }
            let close_idx = out.len();
            out.push(JsonLine {
                line_number: close_idx + 1,
                indent,
                key: None,
                kind: JsonLineKind::CloseBracket,
                trailing_comma,
                search_text: "]".to_string(),
            });
            if let JsonLineKind::OpenArray { end_idx, .. } = &mut out[open_idx].kind {
                *end_idx = close_idx;
            }
            true
        }
        Value::String(s) => {
            let quoted = serde_json::to_string(s).unwrap_or_else(|_| format!("\"{s}\""));
            let search_text = make_search_text(key.as_deref(), &quoted);
            out.push(JsonLine {
                line_number: out.len() + 1,
                indent,
                key,
                kind: JsonLineKind::Scalar(JsonScalarKind::String(quoted)),
                trailing_comma,
                search_text,
            });
            true
        }
        Value::Number(n) => {
            let ns = n.to_string();
            let search_text = make_search_text(key.as_deref(), &ns);
            out.push(JsonLine {
                line_number: out.len() + 1,
                indent,
                key,
                kind: JsonLineKind::Scalar(JsonScalarKind::Number(ns)),
                trailing_comma,
                search_text,
            });
            true
        }
        Value::Bool(b) => {
            let bs = if *b { "true" } else { "false" };
            let search_text = make_search_text(key.as_deref(), bs);
            out.push(JsonLine {
                line_number: out.len() + 1,
                indent,
                key,
                kind: JsonLineKind::Scalar(JsonScalarKind::Bool(*b)),
                trailing_comma,
                search_text,
            });
            true
        }
        Value::Null => {
            let search_text = make_search_text(key.as_deref(), "null");
            out.push(JsonLine {
                line_number: out.len() + 1,
                indent,
                key,
                kind: JsonLineKind::Scalar(JsonScalarKind::Null),
                trailing_comma,
                search_text,
            });
            true
        }
    }
}

fn make_search_text(key: Option<&str>, val_repr: &str) -> String {
    match key {
        Some(k) => format!("\"{}\": {}", k.to_lowercase(), val_repr.to_lowercase()),
        None => val_repr.to_lowercase(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_preserves_original_json_key_order() {
        let raw = r#"{"status":true,"message":"ok","nested":{"zeta":1,"alpha":2},"paid":true}"#;
        let doc = JsonTreeDoc::parse(raw).expect("valid JSON");

        let top_level_keys: Vec<&str> = doc
            .lines
            .iter()
            .filter(|l| l.indent == 1)
            .filter_map(|l| l.key.as_deref())
            .collect();
        assert_eq!(top_level_keys, vec!["status", "message", "nested", "paid"]);

        let nested_keys: Vec<&str> = doc
            .lines
            .iter()
            .filter(|l| l.indent == 2)
            .filter_map(|l| l.key.as_deref())
            .collect();
        assert_eq!(nested_keys, vec!["zeta", "alpha"]);
    }
}
