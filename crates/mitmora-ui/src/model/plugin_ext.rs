//! What plugins add to the Flows page (FR-PLUG-005, FR-PLUG-007): actions in the flow context
//! menu and detail toolbar, detail tabs drawn from declarative UI trees, and body content views.
//!
//! Plugin calls take up to the script time budget, so they run in the background; the results
//! are collected by [`AppViewModel::poll_plugin_calls`].

use std::sync::Arc;

use mitmora_model::FlowId;
use mitmora_runtime::{ContentViewOutput, PluginId, ServiceError, UiNode};
use serde_json::{Value, json};
use tokio::sync::oneshot;

use crate::model::{ActivePage, AppViewModel};

mod action;
mod column;
mod contributions;
pub(crate) mod job;
#[cfg(test)]
mod tests;
mod tool;

pub use action::ActionEffects;
use action::{ActionContext, ActionResult};
pub use contributions::{
    PLUGIN_VIEW_PREFIX, PluginActionItem, PluginContentView, PluginContributions, PluginDetailTab,
};
pub use tool::PluginTool;
use tool::ToolSession;

/// A finished plugin call.
enum Outcome {
    Column(column::ColumnBatch),
    Action {
        tool_generation: Option<u64>,
        action: ActionResult,
    },
    ContentView {
        for_response: bool,
        flow: FlowId,
        key: String,
        result: Result<ContentViewOutput, ServiceError>,
    },
    Tab {
        flow: FlowId,
        tab: usize,
        generation: u64,
        result: Result<UiNode, ServiceError>,
    },
    ToolView {
        generation: u64,
        result: Result<UiNode, ServiceError>,
    },
}

/// A rendered plugin detail tab.
#[derive(Debug, Clone)]
pub struct PluginTabView {
    /// The flow it was rendered for.
    pub flow: FlowId,
    /// Index into [`PluginContributions::detail_tabs`].
    pub tab: usize,
    /// The contributions it was rendered against; an index means nothing across a reload.
    pub generation: u64,
    /// The tree, or why the plugin could not render it.
    pub result: Result<UiNode, String>,
}

/// Plugin calls in flight and their latest results.
#[derive(Default)]
pub struct PluginTasks {
    pending: Vec<oneshot::Receiver<Outcome>>,
    /// Content views being rendered: `(for_response, flow, key)`.
    rendering: Vec<(bool, FlowId, String)>,
    deferred_body: [Option<BodyViewRequest>; 2],
    wanted_body: [Option<(FlowId, String)>; 2],
    /// The tab being rendered: `(flow, tab)`.
    tab_pending: Option<(FlowId, usize)>,
    tab_action: Option<(FlowId, usize)>,
    pub(crate) live_tab_dirty: bool,
    /// The latest rendered tab.
    pub tab_view: Option<PluginTabView>,
    /// Text to put on the clipboard on the next frame.
    pub clipboard: Option<String>,
    tool: Option<ToolSession>,
    tool_generation: u64,
    /// Bumped whenever the plugin contributions are reloaded, so results and buttons of an
    /// older tab list never bind to the plugin now at the same index.
    pub(crate) contributions_generation: u64,
    pub(crate) palette: Option<String>,
    pub(crate) jobs: Vec<job::PluginJob>,
    pub(crate) show_jobs: bool,
    pub(crate) columns: column::PluginColumns,
}

struct BodyViewRequest {
    flow: FlowId,
    key: String,
    bytes: Vec<u8>,
    content_type: String,
}

impl std::fmt::Debug for PluginTasks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PluginTasks")
            .field("pending", &self.pending.len())
            .field("tab_view", &self.tab_view.is_some())
            .finish_non_exhaustive()
    }
}

impl PluginTasks {
    /// Whether a plugin call is running.
    pub fn busy(&self) -> bool {
        !self.pending.is_empty() || self.jobs.iter().any(job::PluginJob::active)
    }

    /// Whether the content view `key` is being rendered for `flow`.
    pub fn rendering(&self, for_response: bool, flow: FlowId, key: &str) -> bool {
        self.rendering
            .iter()
            .any(|(r, f, k)| *r == for_response && *f == flow && k == key)
    }

    /// Whether any content view is being rendered for `flow`'s request or response body.
    pub fn rendering_any(&self, for_response: bool, flow: FlowId) -> bool {
        self.rendering
            .iter()
            .any(|(r, f, _)| *r == for_response && *f == flow)
    }

    /// Whether `tab` is being rendered for `flow`.
    pub fn tab_rendering(&self, flow: FlowId, tab: usize) -> bool {
        self.tab_pending == Some((flow, tab))
    }

    fn spawn<F>(&mut self, work: F) -> Result<(), ()>
    where
        F: std::future::Future<Output = Outcome> + Send + 'static,
    {
        let handle = tokio::runtime::Handle::try_current().map_err(|_| ())?;
        let (tx, rx) = oneshot::channel();
        handle.spawn(async move {
            // The receiver is gone only if the interface shut down.
            let _ = tx.send(work.await);
        });
        self.pending.push(rx);
        Ok(())
    }
}

impl AppViewModel {
    /// Reloads what plugins add to the interface (after a plugin change).
    pub fn refresh_plugin_contributions(&mut self) {
        self.plugin_contributions = PluginContributions::load(self.runtime().as_ref(), &self.i18n);
        self.plugin_tasks.contributions_generation += 1;
        self.plugin_tasks.tab_view = None;
        self.plugin_tasks.tab_pending = None;
        self.plugin_tasks.tab_action = None;
        let filtered = self.plugin_tasks.columns.filter.is_some();
        self.plugin_tasks.columns.reset();
        if let Some((key, _)) = &self.plugin_tasks.columns.filter
            && !self
                .plugin_contributions
                .columns
                .iter()
                .any(|column| column.key == *key)
        {
            self.plugin_tasks.columns.filter = None;
        }
        if filtered {
            self.rebuild_visible();
        }
        self.plugin_tasks.tab_view = None;
        if let Some(tool) = &self.plugin_tasks.tool
            && self.active_plugin_tool().is_some()
        {
            self.open_plugin_tool_with_flows(&tool.key.clone(), tool.flows.clone());
        } else if self.active_page == ActivePage::PluginTool {
            self.set_active_page(ActivePage::Flows);
        }
        // A tab whose plugin went away falls back to the request.
        if let crate::extensions::DetailTabId::Plugin(tab) = self.detail_tab
            && usize::from(tab) >= self.plugin_contributions.detail_tabs.len()
        {
            self.detail_tab = crate::extensions::DetailTabId::Request;
        }
    }

    /// Runs plugin action `index` on the selected flows (or the one under the cursor).
    pub fn run_plugin_action(&mut self, index: usize, flows: Vec<FlowId>) {
        let Some(action) = self.plugin_contributions.actions.get(index).cloned() else {
            return;
        };
        if action.requires_selection && flows.is_empty() {
            return;
        }
        let context = self.plugin_action_context(flows);
        if !self.invoke_plugin_command(action.plugin, action.id, action.label, context, None) {
            self.notify_error(self.i18n.t("system-chain-no-runtime"));
        }
    }

    fn plugin_action_context(&self, flow_ids: Vec<FlowId>) -> ActionContext {
        ActionContext {
            flow_ids,
            locale: self.i18n.language_code().to_owned(),
            tool_window_id: None,
            settings_page_id: None,
            detail_tab_id: None,
            values: Default::default(),
        }
    }

    fn invoke_plugin_command(
        &mut self,
        plugin: PluginId,
        id: String,
        label: String,
        context: ActionContext,
        tool_generation: Option<u64>,
    ) -> bool {
        let runtime = Arc::clone(self.runtime());
        self.plugin_tasks
            .spawn(async move {
                let result = runtime
                    .invoke_plugin_action(&plugin, &id, &json!(context))
                    .await;
                Outcome::Action {
                    tool_generation,
                    action: ActionResult {
                        plugin,
                        label,
                        context,
                        result,
                    },
                }
            })
            .is_ok()
    }

    /// Starts rendering the plugin content view `key` for the selected flow's body.
    pub(crate) fn render_plugin_view(
        &mut self,
        for_response: bool,
        key: String,
        body: Vec<u8>,
        content_type: String,
    ) {
        let (Some(view), Some(flow)) = (
            self.plugin_contributions.content_view(&key).cloned(),
            self.selected_flow,
        ) else {
            return;
        };
        let slot = usize::from(for_response);
        self.plugin_tasks.wanted_body[slot] = Some((flow, key.clone()));
        if self.plugin_tasks.rendering(for_response, flow, &key) {
            self.plugin_tasks.deferred_body[slot] = Some(BodyViewRequest {
                flow,
                key,
                bytes: body,
                content_type,
            });
            return;
        }
        self.plugin_tasks.deferred_body[slot] = None;
        let runtime = Arc::clone(self.runtime());
        let task_key = key.clone();
        let spawned = self.plugin_tasks.spawn(async move {
            let result = runtime
                .invoke_plugin_content_view(&view.plugin, &view.id, &content_type, &body)
                .await;
            Outcome::ContentView {
                for_response,
                flow,
                key: task_key,
                result,
            }
        });
        if spawned.is_ok() {
            self.plugin_tasks.rendering.push((for_response, flow, key));
        }
    }

    pub(crate) fn clear_pending_plugin_view(&mut self, for_response: bool) {
        let slot = usize::from(for_response);
        self.plugin_tasks.wanted_body[slot] = None;
        self.plugin_tasks.deferred_body[slot] = None;
    }

    /// The selected flow's rendering of plugin tab `tab`, starting it if needed.
    pub fn plugin_tab_view(&mut self, tab: usize) -> Option<&PluginTabView> {
        let flow = self.selected_flow?;
        let generation = self.plugin_tasks.contributions_generation;
        let current = self.plugin_tasks.tab_view.as_ref().is_some_and(|view| {
            view.flow == flow && view.tab == tab && view.generation == generation
        });
        let live_update = self.plugin_tasks.live_tab_dirty
            && self
                .plugin_contributions
                .detail_tabs
                .get(tab)
                .is_some_and(|tab| tab.live);
        if (!current || live_update)
            && self.plugin_tasks.tab_pending.is_none()
            && self.plugin_tasks.tab_action.is_none()
        {
            self.render_plugin_tab(flow, tab);
        }
        self.plugin_tasks
            .tab_view
            .as_ref()
            .filter(|view| view.flow == flow && view.tab == tab && view.generation == generation)
    }

    fn render_plugin_tab(&mut self, flow: FlowId, tab: usize) {
        let Some(detail) = self.plugin_contributions.detail_tabs.get(tab).cloned() else {
            return;
        };
        let runtime = Arc::clone(self.runtime());
        let locale = self.i18n.language_code().to_owned();
        let generation = self.plugin_tasks.contributions_generation;
        let spawned = self.plugin_tasks.spawn(async move {
            let context = json!({ "flowId": flow.to_string(), "locale": locale });
            let result = runtime
                .invoke_plugin_ui(&detail.plugin, &detail.id, &context)
                .await;
            Outcome::Tab {
                flow,
                tab,
                generation,
                result,
            }
        });
        if spawned.is_ok() {
            self.plugin_tasks.tab_pending = Some((flow, tab));
            self.plugin_tasks.live_tab_dirty = false;
        }
    }

    /// A button in plugin tab `tab` was clicked: runs the plugin's `onAction(action)` for the
    /// selected flow, then draws the tab again.
    pub fn plugin_tab_button(&mut self, tab: usize, action: &str) {
        self.plugin_tab_form(tab, action.to_owned(), Default::default());
    }

    pub(crate) fn plugin_tab_form(
        &mut self,
        tab: usize,
        action: String,
        values: serde_json::Map<String, Value>,
    ) {
        let (Some(flow), Some(detail)) = (
            self.selected_flow,
            self.plugin_contributions.detail_tabs.get(tab).cloned(),
        ) else {
            return;
        };
        if self.plugin_tasks.tab_action.is_some() {
            return;
        }
        let mut context = self.plugin_action_context(vec![flow]);
        context.values = values;
        context.detail_tab_id = Some(detail.id);
        if self.invoke_plugin_command(detail.plugin, action, detail.title, context, None) {
            self.plugin_tasks.tab_action = Some((flow, tab));
        }
    }

    /// Collects finished plugin calls. Returns `true` when something changed.
    pub fn poll_plugin_calls(&mut self) -> bool {
        // Labels follow the interface language, however it was switched.
        if self.plugin_contributions.language != self.i18n.language_code() {
            self.refresh_plugin_contributions();
        }
        let mut finished = Vec::new();
        self.plugin_tasks
            .pending
            .retain_mut(|rx| match rx.try_recv() {
                Ok(outcome) => {
                    finished.push(outcome);
                    false
                }
                Err(oneshot::error::TryRecvError::Empty) => true,
                Err(oneshot::error::TryRecvError::Closed) => false,
            });
        let changed = !finished.is_empty();
        for outcome in finished {
            self.apply_plugin_outcome(outcome);
        }
        self.poll_column_filter();
        changed | self.poll_plugin_jobs()
    }

    fn apply_plugin_outcome(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Column(batch) => self.finish_plugin_column(batch),
            Outcome::Action {
                tool_generation,
                action,
            } => {
                if tool_generation == Some(self.plugin_tasks.tool_generation)
                    && let Some(session) = &mut self.plugin_tasks.tool
                {
                    session.pending = false;
                }
                if action.context.detail_tab_id.is_some() {
                    self.plugin_tasks.tab_action = None;
                    self.plugin_tasks.tab_view = None;
                }
                self.apply_plugin_action_result(action);
            }
            Outcome::ToolView { generation, result } => {
                if generation == self.plugin_tasks.tool_generation
                    && let Some(session) = &mut self.plugin_tasks.tool
                {
                    session.pending = false;
                    session.view = Some(result.map_err(|error| error.message));
                }
            }
            Outcome::ContentView {
                for_response,
                flow,
                key,
                result,
            } => {
                self.plugin_tasks
                    .rendering
                    .retain(|(r, f, k)| !(*r == for_response && *f == flow && *k == key));
                let side = usize::from(for_response);
                let wanted = &self.plugin_tasks.wanted_body[side];
                if self.selected_flow != Some(flow)
                    || !wanted
                        .as_ref()
                        .is_some_and(|(id, view)| *id == flow && *view == key)
                {
                    return;
                }
                let rendered = match result {
                    Ok(view) => view,
                    Err(error) => ContentViewOutput {
                        description: error.message,
                        lines: Vec::new(),
                    },
                };
                let slot = if for_response {
                    &mut self.detail_cache.resp_rendered
                } else {
                    &mut self.detail_cache.req_rendered
                };
                *slot = Some((key.clone(), rendered));
                if let Some(request) = self.plugin_tasks.deferred_body[side].take()
                    && request.flow == flow
                    && request.key == key
                {
                    self.render_plugin_view(for_response, key, request.bytes, request.content_type);
                }
            }
            Outcome::Tab {
                flow,
                tab,
                generation,
                result,
            } => {
                if generation != self.plugin_tasks.contributions_generation {
                    return; // rendered for a tab list that has since been reloaded
                }
                if self.plugin_tasks.tab_pending == Some((flow, tab)) {
                    self.plugin_tasks.tab_pending = None;
                }
                self.plugin_tasks.tab_view = Some(PluginTabView {
                    flow,
                    tab,
                    generation,
                    result: result.map_err(|error| error.message),
                });
            }
        }
    }
}
