//! JSON content view.
//!
//! Behaviour ported from mitmproxy `contentviews/_view_json.py` (v12.2.3, MIT).

use serde_json::Value;

use crate::{ContentView, Error, Line, Metadata, Span, TokenKind, View};

/// Pretty-prints JSON payloads with token highlighting.
#[derive(Debug, Default, Clone, Copy)]
pub struct JsonView;

impl ContentView for JsonView {
    fn id(&self) -> &'static str {
        "json"
    }

    fn name(&self) -> &'static str {
        "JSON"
    }

    fn priority(&self, data: &[u8], meta: &Metadata<'_>) -> f32 {
        if data.is_empty() {
            return 0.0;
        }
        if let Some(media) = meta.media_type()
            && (media == "application/json"
                || media == "application/json-rpc"
                || (media.starts_with("application/") && media.ends_with("json")))
        {
            return 1.0;
        }
        let trimmed = trim_ascii_start(data);
        if matches!(trimmed.first(), Some(b'{' | b'['))
            && serde_json::from_slice::<Value>(data).is_ok()
        {
            return 0.6;
        }
        0.0
    }

    fn render(&self, data: &[u8], _meta: &Metadata<'_>) -> Result<View, Error> {
        let value: Value = serde_json::from_slice(data)
            .map_err(|err| Error::Decode(format!("invalid JSON: {err}")))?;
        let mut lines = Vec::new();
        let mut current = Vec::new();
        format_value(&value, 0, &mut current, &mut lines);
        if !current.is_empty() {
            lines.push(Line::new(current));
        }
        Ok(View::new("JSON", lines))
    }
}

fn trim_ascii_start(mut data: &[u8]) -> &[u8] {
    while let Some((&first, rest)) = data.split_first() {
        if first.is_ascii_whitespace() {
            data = rest;
        } else {
            break;
        }
    }
    data
}

fn push_indent(spans: &mut Vec<Span>, depth: usize) {
    if depth > 0 {
        spans.push(Span::new(TokenKind::Plain, "  ".repeat(depth)));
    }
}

fn format_value(value: &Value, depth: usize, current: &mut Vec<Span>, lines: &mut Vec<Line>) {
    match value {
        Value::Null => current.push(Span::new(TokenKind::Null, "null")),
        Value::Bool(b) => current.push(Span::new(
            TokenKind::Bool,
            if *b { "true" } else { "false" },
        )),
        Value::Number(n) => current.push(Span::new(TokenKind::Number, n.to_string())),
        Value::String(s) => {
            let encoded = serde_json::to_string(s).unwrap_or_else(|_| format!("\"{s}\""));
            current.push(Span::new(TokenKind::String, encoded));
        }
        Value::Array(items) => {
            if items.is_empty() {
                current.push(Span::new(TokenKind::Punctuation, "[]"));
                return;
            }
            current.push(Span::new(TokenKind::Punctuation, "["));
            lines.push(Line::new(std::mem::take(current)));
            for (index, item) in items.iter().enumerate() {
                push_indent(current, depth + 1);
                format_value(item, depth + 1, current, lines);
                if index + 1 < items.len() {
                    current.push(Span::new(TokenKind::Punctuation, ","));
                }
                lines.push(Line::new(std::mem::take(current)));
            }
            push_indent(current, depth);
            current.push(Span::new(TokenKind::Punctuation, "]"));
        }
        Value::Object(map) => {
            if map.is_empty() {
                current.push(Span::new(TokenKind::Punctuation, "{}"));
                return;
            }
            current.push(Span::new(TokenKind::Punctuation, "{"));
            lines.push(Line::new(std::mem::take(current)));
            let len = map.len();
            for (index, (key, val)) in map.iter().enumerate() {
                push_indent(current, depth + 1);
                let encoded = serde_json::to_string(key).unwrap_or_else(|_| format!("\"{key}\""));
                current.push(Span::new(TokenKind::Key, encoded));
                current.push(Span::new(TokenKind::Punctuation, ": "));
                format_value(val, depth + 1, current, lines);
                if index + 1 < len {
                    current.push(Span::new(TokenKind::Punctuation, ","));
                }
                lines.push(Line::new(std::mem::take(current)));
            }
            push_indent(current, depth);
            current.push(Span::new(TokenKind::Punctuation, "}"));
        }
    }
}
