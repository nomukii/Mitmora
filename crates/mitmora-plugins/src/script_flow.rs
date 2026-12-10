//! Bridge between QuickJS [`ScriptRuntime`] and [`FlowHookHandler`], converting HTTP/TCP flows
//! to JSON snapshots and applying validated mutations when `permissions.flows == Write`.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use bytes::Bytes;
use mitmora_model::{Body, FlowError, Headers, HttpFlow, Response, TcpFlow};
use mitmora_plugin_api::{FlowAccess, HookName, LocalId};
use mitmora_proxy::ClientHelloData;
use serde::{Deserialize, Serialize};

use crate::builtin::FlowHookHandler;
use crate::script::ScriptRuntime;
use crate::storage::PluginLogLevel;

/// Maximum body size serialized to UTF-8 text for a script flow hook (2 MiB).
const MAX_SCRIPT_BODY_BYTES: usize = 2 << 20;

/// [`FlowHookHandler`] backed by a sandboxed QuickJS [`ScriptRuntime`].
pub(crate) struct ScriptFlowHook {
    pub(crate) id: LocalId,
    pub(crate) runtime: Arc<ScriptRuntime>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct HttpFlowSnapshot {
    stage: String,
    id: String,
    request: RequestSnapshot,
    response: Option<ResponseSnapshot>,
    mark: String,
    comment: String,
    intercepted: bool,
    websocket_message: Option<MessageSnapshot>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RequestSnapshot {
    method: String,
    scheme: String,
    host: String,
    port: u16,
    path: String,
    url: String,
    headers: Vec<(String, String)>,
    body_text: Option<String>,
    body_size: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ResponseSnapshot {
    status_code: u16,
    reason: String,
    headers: Vec<(String, String)>,
    body_text: Option<String>,
    body_size: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct MessageSnapshot {
    from_client: bool,
    text: String,
    size: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct TcpFlowSnapshot {
    stage: String,
    id: String,
    server_host: Option<String>,
    server_port: Option<u16>,
    message: Option<MessageSnapshot>,
}

/// Optional mutation object returned by a script `mitmora.flowHook` handler.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FlowHookPatch {
    #[serde(default)]
    request: Option<RequestPatch>,
    #[serde(default)]
    response: Option<ResponsePatch>,
    /// Synthetic response short-circuiting upstream (e.g. API mock plugin).
    #[serde(default)]
    respond: Option<SyntheticResponse>,
    #[serde(default)]
    kill: bool,
    #[serde(default)]
    intercept: bool,
    #[serde(default)]
    mark: Option<String>,
    #[serde(default)]
    comment: Option<String>,
    #[serde(default)]
    drop_message: bool,
    #[serde(default)]
    message_text: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RequestPatch {
    method: Option<String>,
    url: Option<String>,
    #[serde(default)]
    set_headers: Vec<(String, String)>,
    #[serde(default)]
    remove_headers: Vec<String>,
    body_text: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResponsePatch {
    status_code: Option<u16>,
    reason: Option<String>,
    #[serde(default)]
    set_headers: Vec<(String, String)>,
    #[serde(default)]
    remove_headers: Vec<String>,
    body_text: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SyntheticResponse {
    status_code: u16,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    headers: Vec<(String, String)>,
    #[serde(default)]
    body_text: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TlsClientHelloPatch {
    ignore: Option<bool>,
}

#[async_trait]
impl FlowHookHandler for ScriptFlowHook {
    async fn http(&self, stage: HookName, flow: &mut HttpFlow) {
        let access = self.runtime.permissions().flows;
        if access == FlowAccess::None {
            self.runtime.logs().push(
                PluginLogLevel::Warn,
                format!(
                    "flow hook `{}` skipped: `flows` permission is `none`",
                    self.id
                ),
            );
            return;
        }
        let snapshot = snapshot_http(stage, flow);
        let Ok(payload) = serde_json::to_value(snapshot) else {
            return;
        };
        let value = match self
            .runtime
            .call("flowHook", self.id.as_str(), &payload)
            .await
        {
            Ok(v) => v,
            Err(_) => return, // Discard all mutations on error or timeout.
        };
        if value.is_null() || access != FlowAccess::Write {
            return;
        }
        match serde_json::from_value::<FlowHookPatch>(value) {
            Ok(patch) => apply_http_patch(flow, patch),
            Err(err) => {
                self.runtime.logs().push(
                    PluginLogLevel::Warn,
                    format!("flow hook `{}` returned invalid patch: {err}", self.id),
                );
            }
        }
    }

    async fn tcp(&self, stage: HookName, flow: &mut TcpFlow) {
        let access = self.runtime.permissions().flows;
        if access == FlowAccess::None {
            return;
        }
        let last_msg = flow.messages.iter().next_back().map(|m| MessageSnapshot {
            from_client: m.from_client,
            text: String::from_utf8_lossy(&m.content[..m.content.len().min(MAX_SCRIPT_BODY_BYTES)])
                .into_owned(),
            size: m.content.len(),
        });
        let snapshot = TcpFlowSnapshot {
            stage: stage_name(stage).to_owned(),
            id: flow.id.to_string(),
            server_host: flow.server_conn.address.as_ref().map(|(h, _)| h.clone()),
            server_port: flow.server_conn.address.as_ref().map(|(_, p)| *p),
            message: last_msg,
        };
        let Ok(payload) = serde_json::to_value(snapshot) else {
            return;
        };
        let Ok(value) = self
            .runtime
            .call("flowHook", self.id.as_str(), &payload)
            .await
        else {
            return;
        };
        if value.is_null() || access != FlowAccess::Write {
            return;
        }
        if let Ok(patch) = serde_json::from_value::<FlowHookPatch>(value) {
            if patch.kill {
                flow.error = Some(FlowError::killed(now_secs()));
            }
            if let Some(last) = flow.messages.last_mut() {
                if patch.drop_message {
                    last.content = Bytes::new();
                } else if let Some(text) = patch.message_text {
                    last.content = Bytes::from(text.into_bytes());
                }
            }
        }
    }

    async fn tls_clienthello(&self, data: &mut ClientHelloData) {
        let access = self.runtime.permissions().flows;
        if access == FlowAccess::None {
            return;
        }
        let payload = serde_json::json!({
            "stage": "tlsClienthello",
            "sni": data.client_hello.server_name,
            "alpn": data.client_hello.alpn_protocols.iter().map(|a| String::from_utf8_lossy(a).into_owned()).collect::<Vec<_>>(),
            "server": data.server.address.as_ref().map(|(h, p)| format!("{h}:{p}")),
        });
        let Ok(value) = self
            .runtime
            .call("flowHook", self.id.as_str(), &payload)
            .await
        else {
            return;
        };
        if access == FlowAccess::Write
            && let Ok(patch) = serde_json::from_value::<TlsClientHelloPatch>(value)
            && let Some(ignore) = patch.ignore
        {
            data.ignore_connection = ignore;
        }
    }
}

fn snapshot_http(stage: HookName, flow: &HttpFlow) -> HttpFlowSnapshot {
    let req_body = body_preview(&flow.request.body);
    let resp_snap = flow.response.as_ref().map(|resp| ResponseSnapshot {
        status_code: resp.status_code,
        reason: resp.reason_str().into_owned(),
        headers: headers_to_pairs(&resp.headers),
        body_text: body_preview(&resp.body),
        body_size: resp.body.size(),
    });
    let ws_msg = flow
        .websocket
        .as_ref()
        .and_then(|ws| ws.messages.iter().next_back())
        .map(|m| MessageSnapshot {
            from_client: m.from_client,
            text: String::from_utf8_lossy(&m.content[..m.content.len().min(MAX_SCRIPT_BODY_BYTES)])
                .into_owned(),
            size: m.content.len(),
        });

    HttpFlowSnapshot {
        stage: stage_name(stage).to_owned(),
        id: flow.id.to_string(),
        request: RequestSnapshot {
            method: flow.request.method_str().into_owned(),
            scheme: String::from_utf8_lossy(&flow.request.scheme).into_owned(),
            host: flow.request.host.clone(),
            port: flow.request.port,
            path: String::from_utf8_lossy(&flow.request.path).into_owned(),
            url: flow.request.pretty_url(),
            headers: headers_to_pairs(&flow.request.headers),
            body_text: req_body,
            body_size: flow.request.body.size(),
        },
        response: resp_snap,
        mark: flow.marked.clone(),
        comment: flow.comment.clone(),
        intercepted: flow.intercepted,
        websocket_message: ws_msg,
    }
}

fn apply_http_patch(flow: &mut HttpFlow, patch: FlowHookPatch) {
    if patch.kill {
        flow.error = Some(FlowError::killed(now_secs()));
    }
    if patch.intercept {
        flow.intercepted = true;
    }
    if let Some(mark) = patch.mark {
        flow.marked = mark;
    }
    if let Some(comment) = patch.comment {
        flow.comment = comment;
    }
    if let Some(req) = patch.request {
        if let Some(method) = req.method {
            flow.request.method = Bytes::from(method.into_bytes());
        }
        if let Some(url) = req.url {
            let _ = flow.request.set_url(&url);
        }
        for name in req.remove_headers {
            flow.request.headers.remove(&name);
        }
        for (k, v) in req.set_headers {
            flow.request.headers.set(&k, v.into_bytes());
        }
        if let Some(text) = req.body_text {
            let bytes = Bytes::from(text.into_bytes());
            let len = bytes.len();
            flow.request.body = if len == 0 {
                Body::Empty
            } else {
                Body::Bytes(bytes)
            };
            flow.request
                .headers
                .set("Content-Length", len.to_string().into_bytes());
            flow.request.headers.remove("Transfer-Encoding");
            flow.request.headers.remove("Content-Encoding");
        }
    }
    if let Some(synth) = patch.respond {
        let mut headers = Headers::new();
        for (k, v) in synth.headers {
            headers.append(k.into_bytes(), v.into_bytes());
        }
        let body = Bytes::from(synth.body_text.into_bytes());
        if headers.get("content-length").is_none() {
            headers.set("Content-Length", body.len().to_string().into_bytes());
        }
        let mut resp = Response::new(synth.status_code, headers, body);
        if let Some(reason) = synth.reason {
            resp.reason = Bytes::from(reason.into_bytes());
        }
        flow.response = Some(resp);
    } else if let Some(resp_patch) = patch.response
        && let Some(resp) = flow.response.as_mut()
    {
        if let Some(code) = resp_patch.status_code {
            resp.status_code = code;
        }
        if let Some(reason) = resp_patch.reason {
            resp.reason = Bytes::from(reason.into_bytes());
        }
        for name in resp_patch.remove_headers {
            resp.headers.remove(&name);
        }
        for (k, v) in resp_patch.set_headers {
            resp.headers.set(&k, v.into_bytes());
        }
        if let Some(text) = resp_patch.body_text {
            let bytes = Bytes::from(text.into_bytes());
            let len = bytes.len();
            resp.body = if len == 0 {
                Body::Empty
            } else {
                Body::Bytes(bytes)
            };
            resp.headers
                .set("Content-Length", len.to_string().into_bytes());
            resp.headers.remove("Transfer-Encoding");
            resp.headers.remove("Content-Encoding");
        }
    }
    if let Some(ws) = flow.websocket.as_mut()
        && let Some(last) = ws.messages.last_mut()
    {
        if patch.drop_message {
            last.dropped = true;
        } else if let Some(text) = patch.message_text {
            last.content = Bytes::from(text.into_bytes());
        }
    }
}

fn body_preview(body: &Body) -> Option<String> {
    let bytes = body.as_bytes();
    if bytes.is_empty() || bytes.len() > MAX_SCRIPT_BODY_BYTES {
        return None;
    }
    Some(String::from_utf8_lossy(bytes).into_owned())
}

fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn headers_to_pairs(headers: &Headers) -> Vec<(String, String)> {
    headers
        .iter()
        .map(|(k, v)| {
            (
                String::from_utf8_lossy(k).into_owned(),
                String::from_utf8_lossy(v).into_owned(),
            )
        })
        .collect()
}

fn stage_name(stage: HookName) -> &'static str {
    match stage {
        HookName::HttpConnect => "httpConnect",
        HookName::TlsClienthello => "tlsClienthello",
        HookName::RequestHeaders => "requestHeaders",
        HookName::Request => "request",
        HookName::ResponseHeaders => "responseHeaders",
        HookName::Response => "response",
        HookName::Error => "error",
        HookName::WebsocketStart => "websocketStart",
        HookName::WebsocketMessage => "websocketMessage",
        HookName::WebsocketEnd => "websocketEnd",
        HookName::TcpStart => "tcpStart",
        HookName::TcpMessage => "tcpMessage",
        HookName::TcpEnd => "tcpEnd",
        HookName::TcpError => "tcpError",
    }
}
