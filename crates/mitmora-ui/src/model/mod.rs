//! Window-independent view-model types for `mitmora-ui`.

pub mod appearance;
pub mod flow_row;
pub mod plugins;
pub mod state;
pub mod system;

pub use appearance::{PluginTheme, ThemeChoice};
pub use plugins::{
    InstallPathKind, PendingInstall, PluginNotice, PluginPage, PluginTask, reorder,
    validate_repository_url,
};

pub use flow_row::{
    FlowRow, QuickFilter, SortDirection, format_clock, format_duration, format_size,
};
pub use state::{
    ActivePage, AppViewModel, DetailCache, EditDraft, McpController, McpStatus, NoopMcpController,
    SettingsCategory,
};
pub use system::{SystemNotice, SystemState};
