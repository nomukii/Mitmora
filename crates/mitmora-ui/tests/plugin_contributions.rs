//! A script plugin's actions, detail tab and content view, driven through the view model and
//! the rendered Flows page.

use std::fs;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bytes::Bytes;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use mitmora_model::{Body, ClientConn, Flow, Headers, HttpFlow, Request, Response, ServerConn};
use mitmora_runtime::{Runtime, RuntimeConfig};
use mitmora_ui::{
    AppViewModel, DetailTabId, MitmoraApp, NoopMcpController, PLUGIN_VIEW_PREFIX, ToastLevel,
    builtin_plugins,
};
use serde_json::json;

const SCRIPT: &str = r#"
mitmora.onAction("copyUrl", (ctx) => {
  const flow = mitmora.flows.get(ctx.flowIds[0]);
  return { copy: flow.url, notify: "Copied " + ctx.flowIds.length };
});
mitmora.onAction("save", (ctx) => ({ saveFile: { name: "flows.txt", text: ctx.flowIds.join("\n") } }));
mitmora.onAction("fail", () => { throw new Error("boom"); });
mitmora.onUiRender("summary", (ctx) => {
  const flow = mitmora.flows.get(ctx.flowId);
  return { type: "column", children: [
    { type: "text", text: "Status " + flow.statusCode, tone: "strong" },
    { type: "button", label: "Copy URL", action: "copyUrl" },
  ]};
});
mitmora.onContentView("events", (input) => ({
  description: "Events",
  lines: input.bodyText.split("\n").filter(Boolean).map((line) => ({ spans: [{ kind: "text", text: "> " + line }] })),
}));
"#;

fn write_plugin(dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    fs::write(dir.join("main.js"), SCRIPT)?;
    let descriptor = json!({
        "id": "io.github.tester.inspector",
        "name": "Inspector",
        "version": "1.0.0",
        "compatibility": {"apiVersion": "^1"},
        "main": "main.js",
        "permissions": {"flows": "read"},
        "actions": [
            {"id": "copyUrl", "text": "Copy URL", "groups": ["FlowContextMenu", "FlowDetailToolbar"]},
            {"id": "save", "text": "Save ids", "groups": ["FlowContextMenu"]},
            {"id": "fail", "text": "Fail", "groups": ["FlowContextMenu"]},
        ],
        "extensions": {
            "mitmora.flowDetailTab": [{"id": "summary", "title": "Summary"}],
            "mitmora.contentView": [
                {"id": "events", "name": "Events", "contentTypes": ["text/event-stream"]}
            ],
        },
    });
    fs::write(dir.join("plugin.json"), descriptor.to_string())
}

fn sse_flow() -> Flow {
    let addr = SocketAddr::from(([127, 0, 0, 1], 43000));
    let mut headers = Headers::new();
    headers.append("Host", "api.mitmora.com");
    let request = Request {
        host: "api.mitmora.com".into(),
        port: 443,
        method: Bytes::from_static(b"GET"),
        scheme: Bytes::from_static(b"https"),
        authority: Bytes::new(),
        path: Bytes::from_static(b"/stream"),
        http_version: Bytes::from_static(b"HTTP/1.1"),
        headers,
        body: Body::Empty,
        trailers: None,
        stream: false,
        timestamp_start: Some(1.0),
        timestamp_end: Some(1.0),
    };
    let server = ServerConn::new(Some(("api.mitmora.com".into(), 443)));
    let mut flow = HttpFlow::new(ClientConn::new(addr, addr, 1.0), server, request, 1.0);
    flow.live = false;
    let mut response_headers = Headers::new();
    response_headers.append("Content-Type", "text/event-stream");
    flow.response = Some(Response::new(
        200,
        response_headers,
        "data: one\n\ndata: two\n",
    ));
    Flow::Http(flow)
}

/// Polls plugin calls until `done` holds, failing after a few seconds.
fn wait(vm: &mut AppViewModel, done: impl Fn(&AppViewModel) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !done(vm) {
        assert!(Instant::now() < deadline, "plugin call did not finish");
        vm.poll_plugin_calls();
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn plugin_actions_tabs_and_content_views_reach_the_interface() {
    let dir = tempfile::tempdir().unwrap();
    write_plugin(dir.path()).unwrap();
    let runtime = Arc::new(
        Runtime::build(RuntimeConfig {
            plugins: builtin_plugins(),
            dev_plugin_dirs: vec![dir.path().to_path_buf()],
            ..RuntimeConfig::default()
        })
        .unwrap(),
    );
    let flow = sse_flow();
    let id = flow.id();
    runtime.store().upsert(flow);
    let mut vm = AppViewModel::new(Arc::clone(&runtime), Arc::new(NoopMcpController));
    let contributions = vm.plugin_contributions.clone();
    let labels: Vec<_> = contributions
        .actions
        .iter()
        .map(|a| a.label.as_str())
        .collect();
    assert_eq!(labels, ["Copy URL", "Save ids", "Fail"]);
    assert!(
        contributions.actions[0].in_detail_toolbar && !contributions.actions[1].in_detail_toolbar
    );

    // The content view is picked automatically for its media type and renders in the background.
    vm.select_flow(Some(id));
    wait(&mut vm, |vm| vm.detail_cache.resp_rendered.is_some());
    let (used, view) = vm.detail_cache.resp_rendered.clone().unwrap();
    assert!(used.starts_with(PLUGIN_VIEW_PREFIX), "{used}");
    let lines: Vec<String> = view.lines.iter().map(|l| l.spans[0].text.clone()).collect();
    assert_eq!(lines, ["> data: one", "> data: two"]);

    // Actions: copy with a toast, a file to save, and a failure reported as an error toast.
    vm.run_plugin_action(0, vec![id]);
    wait(&mut vm, |vm| vm.plugin_tasks.clipboard.is_some());
    assert_eq!(
        vm.plugin_tasks.clipboard.as_deref(),
        Some("https://api.mitmora.com/stream")
    );
    assert!(vm.toasts.items().iter().any(|t| t.message == "Copied 1"));
    vm.run_plugin_action(1, vec![id]);
    wait(&mut vm, |vm| vm.files.busy());
    let (request, _) = vm.files.take_dialog().unwrap();
    assert_eq!(
        request,
        mitmora_ui::FileDialogRequest::SaveFile {
            file_name: "flows.txt".into()
        }
    );
    vm.run_plugin_action(2, vec![id]);
    wait(&mut vm, |vm| {
        vm.toasts
            .items()
            .iter()
            .any(|t| t.level == ToastLevel::Error)
    });
    let error = vm
        .toasts
        .items()
        .iter()
        .find(|t| t.level == ToastLevel::Error)
        .unwrap();
    assert!(error.message.starts_with("Fail: ") && error.message.contains("boom"));

    // The detail tab renders the plugin's tree in the Flows page.
    vm.detail_tab = DetailTabId::Plugin(0);
    let mut app = MitmoraApp::new(runtime, Arc::new(NoopMcpController));
    app.vm = vm;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_state(|ctx, app: &mut MitmoraApp| app.render(ctx), app);
    let deadline = Instant::now() + Duration::from_secs(5);
    while harness.query_by_label("Status 200").is_none() {
        assert!(Instant::now() < deadline, "the plugin tab never rendered");
        harness.run_steps(1);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(harness.query_by_label("Summary").is_some(), "tab title");
    assert!(harness.query_by_label("Copy URL").is_some(), "tab button");
}

#[test]
fn plugin_action_labels_use_the_plugin_translations_and_follow_the_language() {
    let redact = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/official/redact-export");
    let runtime = Arc::new(
        Runtime::build(RuntimeConfig {
            dev_plugin_dirs: vec![redact],
            ..RuntimeConfig::default()
        })
        .unwrap(),
    );
    let mut vm = AppViewModel::new(runtime, Arc::new(NoopMcpController));
    vm.i18n.set_locale(mitmora_ui::Locale::ZhCn);
    vm.poll_plugin_calls();
    assert_eq!(vm.plugin_contributions.actions[0].label, "导出脱敏 HAR…");
    vm.i18n.set_locale(mitmora_ui::Locale::En);
    vm.poll_plugin_calls();
    assert_eq!(
        vm.plugin_contributions.actions[0].label,
        "Export redacted HAR…"
    );
}
