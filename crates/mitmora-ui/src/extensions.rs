//! UI extension registry: actions, action groups, shortcuts, table columns, detail tabs,
//! tool windows, status bar widgets and settings pages (ADR-0010, FR-PLUG-005).

use mitmora_runtime::{ExportFormat, PluginService};

/// Built-in UI actions registered into core action groups (`MainToolbar`, `FlowContextMenu`,
/// `FlowDetailToolbar`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UiActionId {
    /// Toggle interception active state (`Ctrl+I`).
    ToggleIntercept,
    /// Resume every paused flow.
    ResumeAll,
    /// Pause or resume recording new flows (`Ctrl+P`).
    TogglePauseCapture,
    /// Clear all stored flows (`Ctrl+K`).
    ClearFlows,
    /// Focus the filter / search bar (`Ctrl+F`).
    FocusSearch,
    /// Replay the selected HTTP flow (`Ctrl+R`).
    ReplayFlow,
    /// Duplicate the selected flow.
    DuplicateFlow,
    /// Revert edits on the selected flow.
    RevertFlow,
    /// Delete the selected flow (`Delete`).
    DeleteFlow,
    /// Pin the selected flow as the left side of a diff comparison.
    PinForDiff,
    /// Export the selected flow in the given format.
    CopyAs(ExportFormat),
    /// Toggle the Settings → MCP server category.
    ToggleMcpPanel,
    /// Toggle settings panel.
    ToggleSettingsPanel,
    /// Cycle theme preference.
    CycleTheme,
    /// Switch language.
    ToggleLocale,
}

/// Metadata for a registered action.
#[derive(Debug, Clone)]
pub struct ActionEntry {
    /// Action identifier.
    pub id: UiActionId,
    /// Fluent i18n message key.
    pub label_key: &'static str,
    /// Optional keyboard shortcut hint.
    pub shortcut: Option<&'static str>,
    /// Core action group id (`MainToolbar`, `FlowContextMenu`, `FlowDetailToolbar`).
    pub group: &'static str,
}

/// Flow list table columns (FR-VIEW-001; user can toggle visibility and sort).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FlowColumnId {
    /// Sequence index.
    Index,
    /// Marker emoji/text.
    Mark,
    /// HTTP method or `TCP`.
    Method,
    /// Hostname.
    Host,
    /// Request path.
    Path,
    /// HTTP status code or state.
    Status,
    /// Content MIME type.
    ContentType,
    /// Response / total body size.
    Size,
    /// Request-to-response duration.
    Duration,
    /// Creation timestamp.
    Time,
}

impl FlowColumnId {
    /// Default column ordering.
    pub const ALL: &'static [Self] = &[
        Self::Index,
        Self::Mark,
        Self::Method,
        Self::Host,
        Self::Path,
        Self::Status,
        Self::ContentType,
        Self::Size,
        Self::Duration,
        Self::Time,
    ];

    /// Fluent i18n header key.
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Index => "col-index",
            Self::Mark => "col-mark",
            Self::Method => "col-method",
            Self::Host => "col-host",
            Self::Path => "col-path",
            Self::Status => "col-status",
            Self::ContentType => "col-type",
            Self::Size => "col-size",
            Self::Duration => "col-duration",
            Self::Time => "col-time",
        }
    }

    /// Default pixel width.
    pub fn default_width(self) -> f32 {
        match self {
            Self::Index => 46.0,
            Self::Mark => 36.0,
            Self::Method => 64.0,
            Self::Host => 170.0,
            Self::Path => 240.0,
            Self::Status => 62.0,
            Self::ContentType => 110.0,
            Self::Size => 74.0,
            Self::Duration => 72.0,
            Self::Time => 78.0,
        }
    }
}

/// Detail inspector tabs (FR-VIEW-003, FR-VIEW-008, FR-VIEW-009).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DetailTabId {
    /// Summary, marker, comment and quick actions.
    #[default]
    Overview,
    /// Request headers + contentview body + edit mode.
    Request,
    /// Response headers + contentview body + edit mode.
    Response,
    /// Parsed request & response cookies.
    Cookies,
    /// Parsed URL query string parameters.
    Query,
    /// Timing waterfall (connect / TLS / TTFB / total).
    Timeline,
    /// Client/Server connection and TLS/ClientHello details.
    Tls,
    /// WebSocket / TCP messages.
    WebSocket,
    /// Side-by-side flow diff.
    Diff,
}

impl DetailTabId {
    /// All built-in detail tabs in display order.
    pub const ALL: &'static [Self] = &[
        Self::Overview,
        Self::Request,
        Self::Response,
        Self::Cookies,
        Self::Query,
        Self::Timeline,
        Self::Tls,
        Self::WebSocket,
        Self::Diff,
    ];

    /// Fluent i18n label key.
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Overview => "detail-tab-overview",
            Self::Request => "detail-tab-request",
            Self::Response => "detail-tab-response",
            Self::Cookies => "detail-tab-cookies",
            Self::Query => "detail-tab-query",
            Self::Timeline => "detail-tab-timeline",
            Self::Tls => "detail-tab-tls",
            Self::WebSocket => "detail-tab-websocket",
            Self::Diff => "detail-tab-diff",
        }
    }
}

/// Summary of a plugin-contributed UI extension discovered via [`PluginService`].
#[derive(Debug, Clone)]
pub struct PluginUiExtension {
    /// Contributing plugin id.
    pub plugin_id: String,
    /// Extension id or title declared in `plugin.json`.
    pub title: String,
}

/// Aggregates built-in and plugin-contributed UI extensions (FR-PLUG-005).
#[derive(Debug, Clone)]
pub struct UiExtensionRegistry {
    /// Registered actions across all core action groups.
    pub actions: Vec<ActionEntry>,
    /// Plugin-contributed extra tool windows (`mitmora.toolWindow`).
    pub tool_windows: Vec<PluginUiExtension>,
    /// Plugin-contributed extra status bar widgets (`mitmora.statusBarWidget`).
    pub status_widgets: Vec<PluginUiExtension>,
    /// Plugin-contributed extra settings pages (`mitmora.settingsPage`).
    pub settings_pages: Vec<PluginUiExtension>,
}

impl UiExtensionRegistry {
    /// Builds the UI extension registry from core actions and loaded plugin extensions.
    pub fn from_plugins(plugins: &dyn PluginService) -> Self {
        let actions = vec![
            ActionEntry {
                id: UiActionId::ToggleIntercept,
                label_key: "toolbar-intercept",
                shortcut: Some("Ctrl+I"),
                group: "MainToolbar",
            },
            ActionEntry {
                id: UiActionId::ResumeAll,
                label_key: "toolbar-resume-all",
                shortcut: None,
                group: "MainToolbar",
            },
            ActionEntry {
                id: UiActionId::TogglePauseCapture,
                label_key: "toolbar-pause",
                shortcut: Some("Ctrl+P"),
                group: "MainToolbar",
            },
            ActionEntry {
                id: UiActionId::ClearFlows,
                label_key: "toolbar-clear",
                shortcut: Some("Ctrl+K"),
                group: "MainToolbar",
            },
            ActionEntry {
                id: UiActionId::ReplayFlow,
                label_key: "detail-replay",
                shortcut: Some("Ctrl+R"),
                group: "FlowContextMenu",
            },
            ActionEntry {
                id: UiActionId::DuplicateFlow,
                label_key: "detail-duplicate",
                shortcut: None,
                group: "FlowContextMenu",
            },
            ActionEntry {
                id: UiActionId::RevertFlow,
                label_key: "detail-revert",
                shortcut: None,
                group: "FlowContextMenu",
            },
            ActionEntry {
                id: UiActionId::PinForDiff,
                label_key: "detail-compare",
                shortcut: None,
                group: "FlowContextMenu",
            },
            ActionEntry {
                id: UiActionId::DeleteFlow,
                label_key: "detail-delete",
                shortcut: Some("Del"),
                group: "FlowContextMenu",
            },
        ];

        Self {
            actions,
            tool_windows: collect_ext(plugins, "mitmora.toolWindow"),
            status_widgets: collect_ext(plugins, "mitmora.statusBarWidget"),
            settings_pages: collect_ext(plugins, "mitmora.settingsPage"),
        }
    }

    /// Lists actions belonging to `group`.
    pub fn actions_in_group(&self, group: &str) -> impl Iterator<Item = &ActionEntry> {
        self.actions
            .iter()
            .filter(move |entry| entry.group == group)
    }
}

fn collect_ext(plugins: &dyn PluginService, point: &str) -> Vec<PluginUiExtension> {
    plugins
        .extensions(point)
        .unwrap_or_default()
        .into_iter()
        .map(|(plugin_id, ext)| {
            let title = ext
                .get("title")
                .or_else(|| ext.get("name"))
                .or_else(|| ext.get("id"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or("Extension")
                .to_owned();
            PluginUiExtension {
                plugin_id: plugin_id.to_string(),
                title,
            }
        })
        .collect()
}
