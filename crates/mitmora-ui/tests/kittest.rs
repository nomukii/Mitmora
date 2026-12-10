use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;

use bytes::Bytes;
use egui_kittest::Harness;
use mitmora_model::{
    Body, ClientConn, Flow, FlowId, Headers, HttpFlow, Request, Response, ServerConn,
};
use mitmora_runtime::{Runtime, RuntimeConfig};
use mitmora_ui::{ActivePage, FlowRow, MitmoraApp, NoopMcpController, UiActionId, builtin_plugins};

fn sample_flow() -> Flow {
    let addr = SocketAddr::from(([127, 0, 0, 1], 43000));
    let mut headers = Headers::new();
    headers.append("Host", "api.kittest.local");
    let request = Request {
        host: "api.kittest.local".into(),
        port: 443,
        method: Bytes::from_static(b"GET"),
        scheme: Bytes::from_static(b"https"),
        authority: Bytes::new(),
        path: Bytes::from_static(b"/status"),
        http_version: Bytes::from_static(b"HTTP/1.1"),
        headers,
        body: Body::Empty,
        trailers: None,
        stream: false,
        timestamp_start: Some(1.0),
        timestamp_end: Some(1.01),
    };
    let mut flow = HttpFlow::new(
        ClientConn::new(addr, addr, 1.0),
        ServerConn::new(Some(("api.kittest.local".into(), 443))),
        request,
        1.0,
    );
    flow.live = false;
    let mut rh = Headers::new();
    rh.append("Content-Type", "application/json");
    flow.response = Some(Response::new(200, rh, r#"{"status":"ok"}"#));
    Flow::Http(flow)
}

#[test]
fn kittest_renders_main_ui_settings_mcp_and_detail_without_panics() {
    let runtime = Arc::new(
        Runtime::build(RuntimeConfig {
            plugins: builtin_plugins(),
            ..RuntimeConfig::default()
        })
        .unwrap(),
    );
    let flow = sample_flow();
    let id = flow.id();
    runtime.store().upsert(flow);

    let mut app = MitmoraApp::new(runtime, Arc::new(NoopMcpController));
    app.vm.select_flow(Some(id));

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build(move |ctx| {
            app.render(ctx);
        });

    harness.run_steps(2);

    // Also verify dedicated Settings and MCP pages render cleanly.
    let runtime2 = Arc::new(
        Runtime::build(RuntimeConfig {
            plugins: builtin_plugins(),
            ..RuntimeConfig::default()
        })
        .unwrap(),
    );
    let mut app2 = MitmoraApp::new(runtime2, Arc::new(NoopMcpController));
    app2.vm.set_active_page(ActivePage::Settings);
    let mut settings_harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build(move |ctx| {
            app2.render(ctx);
        });
    settings_harness.run_steps(2);

    let runtime3 = Arc::new(Runtime::build(RuntimeConfig::default()).unwrap());
    let mut app3 = MitmoraApp::new(runtime3, Arc::new(NoopMcpController));
    app3.vm.set_active_page(ActivePage::Mcp);
    app3.vm.toggle_mcp();
    let mut mcp_harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build(move |ctx| {
            app3.render(ctx);
        });
    mcp_harness.run_steps(2);
}

#[test]
fn kittest_virtual_scrolls_100k_flows_smoothly() {
    let runtime = Arc::new(Runtime::build(RuntimeConfig::default()).unwrap());
    let mut app = MitmoraApp::new(runtime, Arc::new(NoopMcpController));
    app.vm.dispatch_action(UiActionId::ToggleLocale);

    let rows: Vec<FlowRow> = (0..100_000usize)
        .map(|i| FlowRow {
            index: i + 1,
            id: FlowId::new(),
            mark: String::new(),
            method: "GET".into(),
            host: "bench.local".into(),
            path: format!("/row/{i}"),
            status: Some(200),
            content_type: "json".into(),
            size: 512,
            duration_ms: Some(12),
            timestamp_created: i as f64,
            intercepted: false,
            has_error: false,
            is_websocket: false,
            search_haystack: format!("bench.local/row/{i}"),
        })
        .collect();
    app.vm.load_rows_for_benchmark(rows);

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build(move |ctx| {
            app.render(ctx);
        });

    // Warm up layout, then measure 5 rendered frames over 100k rows.
    harness.run_steps(2);
    let start = Instant::now();
    harness.run_steps(5);
    let elapsed = start.elapsed();
    assert!(
        elapsed.as_millis() < 1000,
        "rendering 5 frames with 100k virtual rows took {elapsed:?}"
    );
}
