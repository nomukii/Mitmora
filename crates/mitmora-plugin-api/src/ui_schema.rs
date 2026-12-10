//! Declarative UI component schema for plugins (ADR-0010 §3 & §6).
//!
//! Plugins never draw `egui` directly; they emit a tree of [`UiNode`] values that `mitmora-ui`
//! renders using the active design tokens.

use serde::{Deserialize, Serialize};

/// A declarative UI node rendered by the host UI using the active theme.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
#[non_exhaustive]
pub enum UiNode {
    /// Plain styled text label.
    Text {
        /// Text content.
        text: String,
        /// Visual emphasis (`normal`, `muted`, `strong`, `accent`, `warning`, `error`).
        #[serde(default)]
        tone: TextTone,
    },
    /// Monospace code block (read-only).
    Code {
        /// Optional language hint (e.g. `json`, `http`).
        #[serde(default)]
        language: Option<String>,
        /// Source text.
        content: String,
    },
    /// Key-value metadata table.
    KeyValue {
        /// Ordered `(key, value)` pairs.
        rows: Vec<(String, String)>,
    },
    /// Tabular data with headers and string cells.
    Table {
        /// Column headings.
        columns: Vec<String>,
        /// Row values (same length as `columns`).
        rows: Vec<Vec<String>>,
    },
    /// Compact status pill badge.
    Badge {
        /// Badge text.
        label: String,
        /// Semantic color tone.
        #[serde(default)]
        tone: TextTone,
    },
    /// Action button that invokes a plugin callback id when clicked.
    Button {
        /// Button label.
        label: String,
        /// Callback identifier passed back to the plugin.
        action: String,
    },
    /// Horizontal divider line.
    Divider,
    /// Vertical stack of child nodes.
    Column {
        /// Child nodes in top-down order.
        children: Vec<UiNode>,
    },
    /// Horizontal row of child nodes.
    Row {
        /// Child nodes in left-to-right order.
        children: Vec<UiNode>,
    },
}

/// Semantic text/badge color tone mapped to active theme tokens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TextTone {
    /// Standard foreground text.
    #[default]
    Normal,
    /// Secondary muted text.
    Muted,
    /// Emphasized bold foreground text.
    Strong,
    /// Theme brand accent.
    Accent,
    /// Positive / success state.
    Success,
    /// Warning highlight.
    Warning,
    /// Error / destructive highlight.
    Error,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_declarative_ui_tree() {
        let tree = UiNode::Column {
            children: vec![
                UiNode::Text {
                    text: "JWT Claims".into(),
                    tone: TextTone::Strong,
                },
                UiNode::KeyValue {
                    rows: vec![("sub".into(), "user-42".into())],
                },
                UiNode::Divider,
                UiNode::Button {
                    label: "Verify".into(),
                    action: "verifyJwt".into(),
                },
            ],
        };
        let json = serde_json::to_string(&tree).unwrap();
        let back: UiNode = serde_json::from_str(&json).unwrap();
        assert_eq!(back, tree);
    }
}
