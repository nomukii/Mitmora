use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;

use bytes::Bytes;
use mitmora_mcp::{McpConfig, McpPlugin, start_server};
use mitmora_model::{Body, ClientConn, Flow, Headers, HttpFlow, Request, Response, ServerConn};
use mitmora_runtime::{FlowService, Runtime, RuntimeConfig};
use rmcp::ServiceExt;
use rmcp::model::CallToolRequestParams;
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use serde_json::{Map, Value, json};

fn sample_flow() -> Flow {
    let addr = SocketAddr::from(([127, 0, 0, 1], 45000));
    let mut headers = Headers::new();
    headers.append("Host", "api.demo.test");
    let request = Request {
        host: "api.demo.test".into(),
        port: 443,
        method: Bytes::from_static(b"GET"),
        scheme: Bytes::from_static(b"https"),
        authority: Bytes::new(),
        path: Bytes::from_static(b"/hello"),
        http_version: Bytes::from_static(b"HTTP/1.1"),
        headers,
        body: Body::Empty,
        trailers: None,
        stream: false,
        timestamp_start: Some(1.0),
        timestamp_end: Some(1.0),
    };
    let mut flow = HttpFlow::new(
        ClientConn::new(addr, addr, 1.0),
        ServerConn::new(Some(("api.demo.test".into(), 443))),
        request,
        1.0,
    );
    flow.live = false;
    flow.response = Some(Response::new(200, Headers::new(), r#"{"ok":true}"#));
    Flow::Http(flow)
}

fn json_args(value: Value) -> Option<Map<String, Value>> {
    value.as_object().cloned()
}

#[tokio::test]
async fn rmcp_client_lists_and_calls_tools_and_security_guards_reject_bad_requests() {
    let runtime = Arc::new(
        Runtime::build(RuntimeConfig {
            plugins: vec![Arc::new(McpPlugin)],
            ..RuntimeConfig::default()
        })
        .unwrap(),
    );
    let flow = sample_flow();
    let flow_id = flow.id();
    runtime.store().upsert(flow);

    let server = start_server(
        Arc::clone(&runtime),
        McpConfig {
            listen_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
            read_only: false,
            require_token: true,
            token: Some("test-secret-token".into()),
        },
    )
    .await
    .unwrap();

    let url = server.endpoint_url();
    let http = reqwest::Client::new();

    // Missing token -> 401 Unauthorized.
    let unauth = http
        .post(&url)
        .header("Content-Type", "application/json")
        .body("{}")
        .send()
        .await
        .unwrap();
    assert_eq!(unauth.status(), reqwest::StatusCode::UNAUTHORIZED);

    // Untrusted Origin -> 403 Forbidden.
    let bad_origin = http
        .post(&url)
        .header("Authorization", "Bearer test-secret-token")
        .header("Origin", "https://evil.example")
        .header("Content-Type", "application/json")
        .body("{}")
        .send()
        .await
        .unwrap();
    assert_eq!(bad_origin.status(), reqwest::StatusCode::FORBIDDEN);

    // Connect with the real rmcp Streamable HTTP client using the bearer token.
    let transport = StreamableHttpClientTransport::from_config(
        StreamableHttpClientTransportConfig::with_uri(url.clone()).auth_header("test-secret-token"),
    );
    let client = ().serve(transport).await.unwrap();

    let tools = client.list_all_tools().await.unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t.name.as_ref()).collect();
    assert!(names.contains(&"list_flows"));
    assert!(names.contains(&"mark_flow"));
    assert!(names.contains(&"set_option"));

    // Call count_flows.
    let count_res = client
        .call_tool(CallToolRequestParams::new("count_flows"))
        .await
        .unwrap();
    assert_ne!(count_res.is_error, Some(true));

    // Mutate flow via MCP and verify the shared runtime reflects it immediately (FR-MCP-006).
    let mut mark_params = CallToolRequestParams::new("mark_flow");
    mark_params.arguments = json_args(json!({
        "flow_id": flow_id.to_string(),
        "mark": ":rocket:"
    }));
    let mark_res = client.call_tool(mark_params).await.unwrap();
    assert_ne!(mark_res.is_error, Some(true));
    let stored = runtime.get(flow_id).unwrap();
    let Flow::Http(http_flow) = stored.as_ref() else {
        unreachable!()
    };
    assert_eq!(http_flow.marked, ":rocket:");

    // High-risk option must be rejected (FR-MCP-004).
    let mut opt_params = CallToolRequestParams::new("set_option");
    opt_params.arguments = json_args(json!({
        "name": "listen_port",
        "values": ["9999"]
    }));
    let opt_res = client.call_tool(opt_params).await.unwrap();
    assert_eq!(opt_res.is_error, Some(true));

    client.cancel().await.unwrap();
    server.shutdown().await;
}

#[tokio::test]
async fn read_only_mode_hides_and_rejects_write_tools() {
    let runtime = Arc::new(Runtime::build(RuntimeConfig::default()).unwrap());
    let server = start_server(
        Arc::clone(&runtime),
        McpConfig {
            listen_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
            read_only: true,
            require_token: true,
            token: Some("ro-token".into()),
        },
    )
    .await
    .unwrap();

    let transport = StreamableHttpClientTransport::from_config(
        StreamableHttpClientTransportConfig::with_uri(server.endpoint_url())
            .auth_header("ro-token"),
    );
    let client = ().serve(transport).await.unwrap();

    let tools = client.list_all_tools().await.unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t.name.as_ref()).collect();
    assert!(names.contains(&"list_flows"));
    assert!(!names.contains(&"clear_flows"));
    assert!(!names.contains(&"set_option"));

    let res = client
        .call_tool(CallToolRequestParams::new("clear_flows"))
        .await
        .unwrap();
    assert_eq!(res.is_error, Some(true));

    client.cancel().await.unwrap();
    server.shutdown().await;
}
