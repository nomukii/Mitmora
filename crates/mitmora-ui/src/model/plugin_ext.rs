//! What plugins add to the Flows page (FR-PLUG-005, FR-PLUG-007): actions in the flow context
//! menu and detail toolbar, detail tabs drawn from declarative UI trees, and body content views.
//!
//! Plugin calls take up to the script time budget, so they run in the background; the results
//! are collected by [`AppViewModel::poll_plugin_calls`].

use std::sync::Arc;

use mitmora_model::FlowId;
use mitmora_runtime::{
    ContentViewOutput, PluginId, PluginService, PluginText, ServiceError, UiNode,
};
use serde_json::{Value, json};
use tokio::sync::oneshot;

use crate::i18n::I18n;
use crate::model::AppViewModel;

/// Prefix of the content view ids of plugin views, followed by `<plugin id>/<view id>`.
pub const PLUGIN_VIEW_PREFIX: &str = "plugin:";

/// A plugin action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginActionItem {
    /// The plugin.
    pub plugin: PluginId,
    /// The action id.
    pub id: String,
    /// Translated label.
    pub label: String,
    /// Translated tooltip.
    pub description: Option<String>,
    /// Listed in the flow context menu.
    pub in_context_menu: bool,
    /// Listed in the detail toolbar.
    pub in_detail_toolbar: bool,
}

/// A plugin detail tab (`mitmora.flowDetailTab`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginDetailTab {
    /// The plugin.
    pub plugin: PluginId,
    /// The `onUiRender` handler id.
    pub id: String,
    /// The tab label.
    pub title: String,
}

/// A plugin body view (`mitmora.contentView`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginContentView {
    /// `plugin:<plugin id>/<view id>`, as stored in the detail cache.
    pub key: String,
    /// The plugin.
    pub plugin: PluginId,
    /// The `onContentView` handler id.
    pub id: String,
    /// Shown in the view picker.
    pub name: String,
    /// Media types (`text/event-stream`, `application/graphql*`) the view is picked for
    /// automatically.
    pub content_types: Vec<String>,
}

impl PluginContentView {
    /// Whether the view is picked automatically for `content_type`.
    pub fn handles(&self, content_type: &str) -> bool {
        let media = content_type
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        self.content_types.iter().any(|pattern| {
            let pattern = pattern.to_ascii_lowercase();
            match pattern.strip_suffix('*') {
                Some(prefix) => media.starts_with(prefix),
                None => media == pattern,
            }
        })
    }
}

/// Everything loaded plugins add to the Flows page.
#[derive(Debug, Clone, Default)]
pub struct PluginContributions {
    /// Actions, in load order.
    pub actions: Vec<PluginActionItem>,
    /// Detail tabs, in load order.
    pub detail_tabs: Vec<PluginDetailTab>,
    /// Body views, in load order.
    pub content_views: Vec<PluginContentView>,
    /// The interface language the labels were translated to.
    pub language: String,
}

impl PluginContributions {
    /// Reads the contributions of the loaded plugins, translating labels with `i18n`.
    pub fn load(plugins: &dyn PluginService, i18n: &I18n) -> Self {
        let text = |text: &PluginText| match text {
            PluginText::Literal(text) => text.clone(),
            PluginText::Localized { key, default } => {
                let translated = i18n.t(key);
                if translated == *key {
                    default.clone()
                } else {
                    translated
                }
            }
        };
        let actions = plugins
            .plugin_actions()
            .into_iter()
            .map(|(plugin, action)| {
                let in_group = |group: &str| action.groups.iter().any(|g| g == group);
                PluginActionItem {
                    id: action.id.to_string(),
                    label: text(&action.text),
                    description: action.description.as_ref().map(text),
                    in_context_menu: in_group("FlowContextMenu"),
                    in_detail_toolbar: in_group("FlowDetailToolbar"),
                    plugin,
                }
            })
            .collect();
        let string = |ext: &serde_json::Map<String, Value>, key: &str| {
            ext.get(key).and_then(Value::as_str).map(str::to_owned)
        };
        let detail_tabs = plugins
            .extensions("mitmora.flowDetailTab")
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(plugin, ext)| {
                let id = string(&ext, "id")?;
                let title = string(&ext, "title").unwrap_or_else(|| id.clone());
                Some(PluginDetailTab { plugin, id, title })
            })
            .collect();
        let content_views = plugins
            .extensions("mitmora.contentView")
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(plugin, ext)| {
                let id = string(&ext, "id")?;
                let content_types = ext
                    .get("contentTypes")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|t| t.as_str().map(str::to_owned))
                    .collect();
                Some(PluginContentView {
                    key: format!("{PLUGIN_VIEW_PREFIX}{plugin}/{id}"),
                    name: string(&ext, "name").unwrap_or_else(|| id.clone()),
                    plugin,
                    id,
                    content_types,
                })
            })
            .collect();
        Self {
            actions,
            detail_tabs,
            content_views,
            language: i18n.language_code().to_owned(),
        }
    }

    /// The view with `key`.
    pub fn content_view(&self, key: &str) -> Option<&PluginContentView> {
        self.content_views.iter().find(|view| view.key == key)
    }

    /// The first view picked automatically for `content_type`.
    pub fn auto_content_view(&self, content_type: Option<&str>) -> Option<&PluginContentView> {
        let content_type = content_type?;
        self.content_views
            .iter()
            .find(|view| view.handles(content_type))
    }
}

/// What a plugin action asked the interface to do.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActionEffects {
    /// Show this as a toast.
    pub notify: Option<String>,
    /// Put this on the clipboard.
    pub copy: Option<String>,
    /// Offer to save this file: suggested name and content.
    pub save_file: Option<(String, String)>,
}

impl ActionEffects {
    /// Reads the effects from a handler's return value; anything else is ignored.
    pub fn from_value(value: &Value) -> Self {
        let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
        let save_file = value.get("saveFile").and_then(|file| {
            let name = file.get("name").and_then(Value::as_str)?;
            let text = file.get("text").and_then(Value::as_str)?;
            Some((name.to_owned(), text.to_owned()))
        });
        Self {
            notify: text("notify"),
            copy: text("copy"),
            save_file,
        }
    }
}

/// A finished plugin call.
enum Outcome {
    Action {
        label: String,
        result: Result<Value, ServiceError>,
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
    /// The tree, or why the plugin could not render it.
    pub result: Result<UiNode, String>,
}

/// Plugin calls in flight and their latest results.
#[derive(Default)]
pub struct PluginTasks {
    pending: Vec<oneshot::Receiver<Outcome>>,
    /// Content views being rendered: `(for_response, flow, key)`.
    rendering: Vec<(bool, FlowId, String)>,
    /// The tab being rendered: `(flow, tab)`.
    tab_pending: Option<(FlowId, usize)>,
    /// The latest rendered tab.
    pub tab_view: Option<PluginTabView>,
    /// Text to put on the clipboard on the next frame.
    pub clipboard: Option<String>,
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
        !self.pending.is_empty()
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
        self.plugin_tasks.tab_view = None;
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
        let runtime = Arc::clone(self.runtime());
        let ids: Vec<String> = flows.iter().map(ToString::to_string).collect();
        let label = action.label.clone();
        let locale = self.i18n.language_code().to_owned();
        let spawned = self.plugin_tasks.spawn(async move {
            let context = json!({ "flowIds": ids, "locale": locale });
            let result = runtime
                .invoke_plugin_action(&action.plugin, &action.id, &context)
                .await;
            Outcome::Action { label, result }
        });
        if spawned.is_err() {
            self.notify_error(self.i18n.t("system-chain-no-runtime"));
        }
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
        if self.plugin_tasks.rendering(for_response, flow, &key) {
            return;
        }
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

    /// The selected flow's rendering of plugin tab `tab`, starting it if needed.
    pub fn plugin_tab_view(&mut self, tab: usize) -> Option<&PluginTabView> {
        let flow = self.selected_flow?;
        let current = self
            .plugin_tasks
            .tab_view
            .as_ref()
            .is_some_and(|view| view.flow == flow && view.tab == tab);
        if !current && !self.plugin_tasks.tab_rendering(flow, tab) {
            self.render_plugin_tab(flow, tab);
        }
        self.plugin_tasks
            .tab_view
            .as_ref()
            .filter(|view| view.flow == flow && view.tab == tab)
    }

    fn render_plugin_tab(&mut self, flow: FlowId, tab: usize) {
        let Some(detail) = self.plugin_contributions.detail_tabs.get(tab).cloned() else {
            return;
        };
        let runtime = Arc::clone(self.runtime());
        let locale = self.i18n.language_code().to_owned();
        let spawned = self.plugin_tasks.spawn(async move {
            let context = json!({ "flowId": flow.to_string(), "locale": locale });
            let result = runtime
                .invoke_plugin_ui(&detail.plugin, &detail.id, &context)
                .await;
            Outcome::Tab { flow, tab, result }
        });
        if spawned.is_ok() {
            self.plugin_tasks.tab_pending = Some((flow, tab));
        }
    }

    /// A button in plugin tab `tab` was clicked: runs the plugin's `onAction(action)` for the
    /// selected flow, then draws the tab again.
    pub fn plugin_tab_button(&mut self, tab: usize, action: &str) {
        let (Some(flow), Some(detail)) = (
            self.selected_flow,
            self.plugin_contributions.detail_tabs.get(tab).cloned(),
        ) else {
            return;
        };
        let runtime = Arc::clone(self.runtime());
        let label = detail.title.clone();
        let action = action.to_owned();
        let locale = self.i18n.language_code().to_owned();
        let _ = self.plugin_tasks.spawn(async move {
            let context = json!({ "flowIds": [flow.to_string()], "locale": locale });
            let result = runtime
                .invoke_plugin_action(&detail.plugin, &action, &context)
                .await;
            Outcome::Action { label, result }
        });
        self.plugin_tasks.tab_view = None;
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
        changed
    }

    fn apply_plugin_outcome(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Action { label, result } => match result {
                Ok(value) => {
                    let effects = ActionEffects::from_value(&value);
                    if let Some(text) = effects.notify {
                        self.notify(text);
                    }
                    if let Some(text) = effects.copy {
                        self.plugin_tasks.clipboard = Some(text);
                        self.notify(self.i18n.t("mcp-copied"));
                    }
                    if let Some((name, text)) = effects.save_file {
                        self.request_save_text(name, text);
                    }
                }
                Err(error) => self.notify_error(format!("{label}: {}", error.message)),
            },
            Outcome::ContentView {
                for_response,
                flow,
                key,
                result,
            } => {
                self.plugin_tasks
                    .rendering
                    .retain(|(r, f, k)| !(*r == for_response && *f == flow && *k == key));
                if self.selected_flow != Some(flow) {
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
                *slot = Some((key, rendered));
            }
            Outcome::Tab { flow, tab, result } => {
                if self.plugin_tasks.tab_pending == Some((flow, tab)) {
                    self.plugin_tasks.tab_pending = None;
                }
                self.plugin_tasks.tab_view = Some(PluginTabView {
                    flow,
                    tab,
                    result: result.map_err(|error| error.message),
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_views_match_media_types_and_actions_read_their_effects() {
        let view = PluginContentView {
            key: "plugin:a/sse".into(),
            plugin: "io.github.tester.sse".parse().unwrap(),
            id: "sse".into(),
            name: "SSE".into(),
            content_types: vec!["text/event-stream".into(), "application/graphql*".into()],
        };
        assert!(view.handles("text/event-stream; charset=utf-8"));
        assert!(view.handles("application/graphql-response+json"));
        assert!(!view.handles("application/json"));

        let effects = ActionEffects::from_value(&json!({
            "notify": "done",
            "saveFile": {"name": "redacted.har", "text": "{}"},
            "unknown": 1,
        }));
        assert_eq!(effects.notify.as_deref(), Some("done"));
        assert_eq!(effects.copy, None);
        assert_eq!(
            effects.save_file,
            Some(("redacted.har".into(), "{}".into()))
        );
        assert_eq!(
            ActionEffects::from_value(&Value::Null),
            ActionEffects::default()
        );
    }
}
