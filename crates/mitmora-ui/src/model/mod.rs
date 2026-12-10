//! Window-independent view-model types for `mitmora-ui`.

pub mod flow_row;
pub mod state;

pub use flow_row::{
    FlowRow, QuickFilter, SortDirection, format_clock, format_duration, format_size,
};
pub use state::{
    ActivePage, AppViewModel, DetailCache, EditDraft, McpController, McpStatus, NoopMcpController,
    SettingsCategory,
};
