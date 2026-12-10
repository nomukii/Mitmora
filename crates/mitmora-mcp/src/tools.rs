//! MCP tool definitions, plugin extension bridging and `ServerHandler` dispatch
//! (FR-MCP-002, FR-MCP-003, FR-MCP-004, FR-PLUG-009).

use std::sync::Arc;

use mitmora_model::{Flow, FlowId};
use mitmora_runtime::{
    ExportFormat, FlowPatch, FlowService, MessagePatch, ModeService, OptionService, PluginService,
    Runtime, ServiceError,
};
use rmcp::handler::server::ServerHandler;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ErrorData as McpError,
    Implementation, JsonObject, ListPromptsResult, ListResourcesResult, ListToolsResult,
    PaginatedRequestParams, Prompt, Resource, ServerCapabilities, ServerConfig, Tool,
    ToolAnnotations,
};
use rmcp::service::{RequestContext, RoleServer};
use serde_json::{Value, json};

/// `rmcp::ServerHandler` wired directly to the in-process Mitmora service layer.
#[derive(Clone)]
pub(crate) struct MitmoraMcpHandler {
    runtime: Arc<Runtime>,
    read_only: bool,
}

impl MitmoraMcpHandler {
    pub(crate) fn new(runtime: Arc<Runtime>, read_only: bool) -> Self {
        Self { runtime, read_only }
    }

    fn builtin_tools(&self) -> Vec<Tool> {
        let mut tools = vec![
            ro_tool(
                "list_flows",
                "List captured flows matching an optional mitmproxy filter expression.",
                schema_obj(json!({
                    "filter": { "type": "string", "description": "Optional mitmproxy filter expression." },
                    "offset": { "type": "integer", "minimum": 0, "default": 0 },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 500, "default": 50 }
                })),
            ),
            ro_tool(
                "get_flow",
                "Get full details of one flow by id, including headers and decoded body preview.",
                schema_req(
                    json!({
                        "flow_id": { "type": "string", "description": "UUID of the flow." },
                        "include_body": { "type": "boolean", "default": true }
                    }),
                    &["flow_id"],
                ),
            ),
            ro_tool(
                "count_flows",
                "Count flows matching an optional mitmproxy filter expression.",
                schema_obj(json!({
                    "filter": { "type": "string" }
                })),
            ),
            ro_tool(
                "search_flows",
                "Full-text search across flow URLs, headers and cached bodies.",
                schema_req(
                    json!({
                        "query": { "type": "string" },
                        "limit": { "type": "integer", "minimum": 1, "maximum": 200, "default": 50 }
                    }),
                    &["query"],
                ),
            ),
            ro_tool(
                "diff_flows",
                "Compare two HTTP flows (method, URL, status, headers, decoded bodies).",
                schema_req(
                    json!({
                        "left_id": { "type": "string" },
                        "right_id": { "type": "string" }
                    }),
                    &["left_id", "right_id"],
                ),
            ),
            ro_tool(
                "export_flow",
                "Export an HTTP flow as curl, raw, raw_request, raw_response, fetch, or python_requests.",
                schema_req(
                    json!({
                        "flow_id": { "type": "string" },
                        "format": { "type": "string", "enum": ["curl", "raw", "raw_request", "raw_response", "fetch", "python_requests"] }
                    }),
                    &["flow_id", "format"],
                ),
            ),
            ro_tool(
                "list_intercepted",
                "List ids of flows currently paused at an interception breakpoint.",
                schema_obj(json!({})),
            ),
            ro_tool(
                "list_options",
                "List all Mitmora runtime options, values, defaults and MCP restrictions.",
                schema_obj(json!({})),
            ),
            ro_tool(
                "get_option",
                "Read one Mitmora runtime option by name.",
                schema_req(json!({ "name": { "type": "string" } }), &["name"]),
            ),
            ro_tool(
                "list_modes",
                "List configured proxy modes and their running status / bound address.",
                schema_obj(json!({})),
            ),
        ];

        if !self.read_only {
            tools.extend([
                rw_tool(
                    "mark_flow",
                    "Set or clear the marker on a flow.",
                    schema_req(
                        json!({
                            "flow_id": { "type": "string" },
                            "mark": { "type": "string" }
                        }),
                        &["flow_id", "mark"],
                    ),
                ),
                rw_tool(
                    "comment_flow",
                    "Set or clear the comment on a flow.",
                    schema_req(
                        json!({
                            "flow_id": { "type": "string" },
                            "comment": { "type": "string" }
                        }),
                        &["flow_id", "comment"],
                    ),
                ),
                rw_tool(
                    "update_flow",
                    "Edit an HTTP flow's request/response fields (headers, body, method, URL, status_code).",
                    schema_req(
                        json!({
                            "flow_id": { "type": "string" },
                            "patch": { "type": "object" }
                        }),
                        &["flow_id", "patch"],
                    ),
                ),
                rw_tool(
                    "set_intercept",
                    "Configure interception filter expression and active toggle.",
                    schema_obj(json!({
                        "filter": { "type": ["string", "null"] },
                        "active": { "type": "boolean" }
                    })),
                ),
                rw_tool(
                    "resume_flow",
                    "Resume a flow paused at an interception breakpoint, optionally applying edits.",
                    schema_req(
                        json!({
                            "flow_id": { "type": "string" },
                            "patch": { "type": "object" }
                        }),
                        &["flow_id"],
                    ),
                ),
                rw_tool(
                    "kill_flow",
                    "Kill (drop) a flow paused at an interception breakpoint.",
                    schema_req(json!({ "flow_id": { "type": "string" } }), &["flow_id"]),
                ),
                rw_tool(
                    "resume_all_flows",
                    "Resume all currently intercepted flows unchanged.",
                    schema_obj(json!({})),
                ),
                rw_tool(
                    "replay_flow",
                    "Replay a stored HTTP flow, optionally applying edits before sending.",
                    schema_req(
                        json!({
                            "flow_id": { "type": "string" },
                            "patch": { "type": "object" }
                        }),
                        &["flow_id"],
                    ),
                ),
                rw_tool(
                    "duplicate_flow",
                    "Duplicate a stored flow under a new flow id.",
                    schema_req(json!({ "flow_id": { "type": "string" } }), &["flow_id"]),
                ),
                rw_tool(
                    "revert_flow",
                    "Revert local edits made to a flow.",
                    schema_req(json!({ "flow_id": { "type": "string" } }), &["flow_id"]),
                ),
                rw_tool(
                    "delete_flow",
                    "Delete a single flow from the store.",
                    schema_req(json!({ "flow_id": { "type": "string" } }), &["flow_id"]),
                ),
                rw_tool(
                    "clear_flows",
                    "Clear all flows from the store.",
                    schema_obj(json!({})),
                ),
                rw_tool(
                    "set_option",
                    "Update a non-restricted runtime option (high-risk options are rejected).",
                    schema_req(
                        json!({
                            "name": { "type": "string" },
                            "values": { "type": "array", "items": { "type": "string" } }
                        }),
                        &["name", "values"],
                    ),
                ),
            ]);
        }

        // Expose plugin-contributed `mitmora.mcpTool` declarations (FR-PLUG-009).
        if let Ok(exts) = self.runtime.extensions("mitmora.mcpTool") {
            for (plugin_id, ext) in exts {
                let is_ro = ext.get("readOnly").and_then(Value::as_bool).unwrap_or(true);
                if self.read_only && !is_ro {
                    continue;
                }
                let tool_name = ext
                    .get("name")
                    .and_then(Value::as_str)
                    .or_else(|| ext.get("id").and_then(Value::as_str));
                if let Some(name) = tool_name {
                    let desc = ext
                        .get("description")
                        .and_then(Value::as_str)
                        .unwrap_or("Plugin MCP tool");
                    let schema = ext
                        .get("inputSchema")
                        .and_then(Value::as_object)
                        .cloned()
                        .unwrap_or_else(|| schema_obj(json!({})));
                    tools.push(
                        Tool::new(
                            format!("{plugin_id}.{name}"),
                            desc.to_owned(),
                            Arc::new(schema),
                        )
                        .annotate(ToolAnnotations::new().read_only(is_ro)),
                    );
                }
            }
        }

        tools
    }

    async fn dispatch(&self, name: &str, args: Value) -> Result<Value, ServiceError> {
        let is_write = matches!(
            name,
            "mark_flow"
                | "comment_flow"
                | "update_flow"
                | "set_intercept"
                | "resume_flow"
                | "kill_flow"
                | "resume_all_flows"
                | "replay_flow"
                | "duplicate_flow"
                | "revert_flow"
                | "delete_flow"
                | "clear_flows"
                | "set_option"
        );
        if is_write && self.read_only {
            return Err(ServiceError::new(
                "read_only_mode",
                format!("tool `{name}` is disabled in read-only mode"),
            ));
        }

        match name {
            "list_flows" => {
                let filter = args.get("filter").and_then(Value::as_str);
                let offset = args.get("offset").and_then(Value::as_u64).unwrap_or(0) as usize;
                let limit = args
                    .get("limit")
                    .and_then(Value::as_u64)
                    .unwrap_or(50)
                    .min(500) as usize;
                let flows = self.runtime.list(filter, offset, limit)?;
                let summaries: Vec<Value> = flows.iter().map(|f| summarize_flow(f)).collect();
                Ok(json!({ "flows": summaries, "count": summaries.len() }))
            }
            "get_flow" => {
                let id = parse_flow_id(&args, "flow_id")?;
                let include_body = args
                    .get("include_body")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let flow = self
                    .runtime
                    .get(id)
                    .ok_or_else(|| ServiceError::flow_not_found(id))?;
                Ok(detail_flow(&self.runtime, &flow, include_body))
            }
            "count_flows" => {
                let filter = args.get("filter").and_then(Value::as_str);
                let count = self.runtime.count(filter)?;
                Ok(json!({ "count": count }))
            }
            "search_flows" => {
                let query = req_str(&args, "query")?;
                let limit = args
                    .get("limit")
                    .and_then(Value::as_u64)
                    .unwrap_or(50)
                    .min(200) as usize;
                let ids: Vec<String> = self
                    .runtime
                    .search(query, limit)
                    .into_iter()
                    .map(|id| id.to_string())
                    .collect();
                Ok(json!({ "flow_ids": ids, "count": ids.len() }))
            }
            "diff_flows" => {
                let left = parse_flow_id(&args, "left_id")?;
                let right = parse_flow_id(&args, "right_id")?;
                let diff = self.runtime.diff_flows(left, right)?;
                to_json_value(diff)
            }
            "export_flow" => {
                let id = parse_flow_id(&args, "flow_id")?;
                let fmt_name = req_str(&args, "format")?;
                let fmt = ExportFormat::from_id(fmt_name).ok_or_else(|| {
                    ServiceError::new("invalid_format", format!("unknown format `{fmt_name}`"))
                })?;
                let text = self.runtime.export_flow(id, fmt)?;
                Ok(json!({ "format": fmt.id(), "content": text }))
            }
            "list_intercepted" => {
                let ids: Vec<String> = self
                    .runtime
                    .intercepted_flows()
                    .into_iter()
                    .map(|id| id.to_string())
                    .collect();
                Ok(json!({
                    "active": self.runtime.is_intercept_active(),
                    "filter": self.runtime.intercept_filter(),
                    "flow_ids": ids,
                }))
            }
            "list_options" => to_json_value(self.runtime.list_options()),
            "get_option" => {
                let opt_name = req_str(&args, "name")?;
                to_json_value(self.runtime.get_option(opt_name)?)
            }
            "list_modes" => to_json_value(self.runtime.modes()),
            "mark_flow" => {
                let id = parse_flow_id(&args, "flow_id")?;
                let mark = req_str(&args, "mark")?.to_owned();
                let updated = self.runtime.set_mark(id, mark)?;
                Ok(summarize_flow(&updated))
            }
            "comment_flow" => {
                let id = parse_flow_id(&args, "flow_id")?;
                let comment = req_str(&args, "comment")?.to_owned();
                let updated = self.runtime.set_comment(id, comment)?;
                Ok(summarize_flow(&updated))
            }
            "update_flow" => {
                let id = parse_flow_id(&args, "flow_id")?;
                let patch = parse_patch(args.get("patch"))?;
                let updated = self.runtime.update_flow(id, patch)?;
                Ok(summarize_flow(&updated))
            }
            "set_intercept" => {
                if let Some(filter_val) = args.get("filter") {
                    let filter = filter_val.as_str();
                    self.runtime.set_intercept_filter(filter)?;
                }
                if let Some(active) = args.get("active").and_then(Value::as_bool) {
                    self.runtime.set_intercept_active(active);
                }
                Ok(json!({
                    "filter": self.runtime.intercept_filter(),
                    "active": self.runtime.is_intercept_active(),
                }))
            }
            "resume_flow" => {
                let id = parse_flow_id(&args, "flow_id")?;
                let patch = match args.get("patch") {
                    Some(v) if !v.is_null() => Some(parse_patch(Some(v))?),
                    _ => None,
                };
                let resumed = self.runtime.resume_flow(id, patch)?;
                Ok(json!({ "resumed": resumed }))
            }
            "kill_flow" => {
                let id = parse_flow_id(&args, "flow_id")?;
                Ok(json!({ "killed": self.runtime.kill_flow(id) }))
            }
            "resume_all_flows" => Ok(json!({ "resumed": self.runtime.resume_all() })),
            "replay_flow" => {
                let id = parse_flow_id(&args, "flow_id")?;
                let patch = match args.get("patch") {
                    Some(v) if !v.is_null() => Some(parse_patch(Some(v))?),
                    _ => None,
                };
                let replayed = FlowService::replay(self.runtime.as_ref(), id, patch).await?;
                Ok(summarize_flow(&replayed))
            }
            "duplicate_flow" => {
                let id = parse_flow_id(&args, "flow_id")?;
                let copy = self.runtime.duplicate(id)?;
                Ok(summarize_flow(&copy))
            }
            "revert_flow" => {
                let id = parse_flow_id(&args, "flow_id")?;
                let restored = self.runtime.revert(id)?;
                Ok(summarize_flow(&restored))
            }
            "delete_flow" => {
                let id = parse_flow_id(&args, "flow_id")?;
                Ok(json!({ "deleted": self.runtime.delete(id) }))
            }
            "clear_flows" => {
                self.runtime.clear();
                Ok(json!({ "cleared": true }))
            }
            "set_option" => {
                let opt_name = req_str(&args, "name")?;
                let values: Vec<String> = args
                    .get("values")
                    .and_then(Value::as_array)
                    .ok_or_else(|| {
                        ServiceError::new("invalid_params", "`values` must be an array of strings")
                    })?
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect();
                // Always enforce FR-MCP-004 restrictions on MCP calls.
                let updated = self.runtime.set_option(opt_name, values, true)?;
                to_json_value(updated)
            }
            other => {
                if let Ok(exts) = self.runtime.extensions("mitmora.mcpTool") {
                    for (plugin_id, ext) in exts {
                        let tool_name = ext
                            .get("name")
                            .and_then(Value::as_str)
                            .or_else(|| ext.get("id").and_then(Value::as_str));
                        let Some(tool_name) = tool_name else {
                            continue;
                        };
                        if format!("{plugin_id}.{tool_name}") == other {
                            let is_ro =
                                ext.get("readOnly").and_then(Value::as_bool).unwrap_or(true);
                            if self.read_only && !is_ro {
                                return Err(ServiceError::new(
                                    "read_only_mode",
                                    format!("tool `{other}` is disabled in read-only mode"),
                                ));
                            }
                            let handler_id =
                                ext.get("id").and_then(Value::as_str).unwrap_or(tool_name);
                            return self
                                .runtime
                                .call_plugin_extension(&plugin_id, "mcpTool", handler_id, &args)
                                .await;
                        }
                    }
                }
                Err(ServiceError::new(
                    "unknown_tool",
                    format!("unknown MCP tool `{other}`"),
                ))
            }
        }
    }
}

impl ServerHandler for MitmoraMcpHandler {
    fn get_info(&self) -> ServerConfig {
        let mut caps = ServerCapabilities::builder().enable_tools().build();
        caps.prompts = Some(Default::default());
        caps.resources = Some(Default::default());
        ServerConfig::new(caps)
            .with_server_info(Implementation::new("mitmora", env!("CARGO_PKG_VERSION")))
            .with_instructions(
                "Mitmora HTTP/HTTPS debugging proxy MCP server. Inspect, filter, diff, intercept, \
                 edit and replay captured traffic.",
            )
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        Ok(ListToolsResult {
            tools: self.builtin_tools(),
            ..Default::default()
        })
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        let args = Value::Object(request.arguments.unwrap_or_default());
        let result = match self.dispatch(request.name.as_ref(), args).await {
            Ok(payload) => {
                let text = serde_json::to_string_pretty(&payload).unwrap_or_default();
                CallToolResult::success(vec![ContentBlock::text(text)])
            }
            Err(err) => {
                let text = serde_json::to_string(&json!({
                    "error": err.code,
                    "message": err.message,
                }))
                .unwrap_or(err.message);
                CallToolResult::error(vec![ContentBlock::text(text)])
            }
        };
        Ok(CallToolResponse::from(result))
    }

    async fn list_prompts(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListPromptsResult, McpError> {
        let mut prompts = Vec::new();
        if let Ok(exts) = self.runtime.extensions("mitmora.mcpPrompt") {
            for (plugin_id, ext) in exts {
                if let Some(name) = ext.get("name").and_then(Value::as_str) {
                    let desc = ext
                        .get("description")
                        .and_then(Value::as_str)
                        .map(str::to_owned);
                    prompts.push(Prompt::new(format!("{plugin_id}.{name}"), desc, None));
                }
            }
        }
        Ok(ListPromptsResult {
            prompts,
            ..Default::default()
        })
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, McpError> {
        let mut resources = Vec::new();
        if let Ok(exts) = self.runtime.extensions("mitmora.mcpResource") {
            for (plugin_id, ext) in exts {
                if let Some(uri) = ext.get("uri").and_then(Value::as_str) {
                    let name = ext.get("name").and_then(Value::as_str).unwrap_or(uri);
                    resources.push(Resource::new(uri.to_owned(), format!("{plugin_id}:{name}")));
                }
            }
        }
        Ok(ListResourcesResult {
            resources,
            ..Default::default()
        })
    }
}

fn ro_tool(name: &'static str, description: &'static str, schema: JsonObject) -> Tool {
    Tool::new(name, description, Arc::new(schema)).annotate(ToolAnnotations::new().read_only(true))
}

fn rw_tool(name: &'static str, description: &'static str, schema: JsonObject) -> Tool {
    Tool::new(name, description, Arc::new(schema)).annotate(ToolAnnotations::new().read_only(false))
}

fn schema_obj(properties: Value) -> JsonObject {
    let mut map = JsonObject::new();
    map.insert("type".into(), json!("object"));
    map.insert("properties".into(), properties);
    map
}

fn schema_req(properties: Value, required: &[&str]) -> JsonObject {
    let mut map = schema_obj(properties);
    map.insert("required".into(), json!(required));
    map
}

fn req_str<'a>(args: &'a Value, key: &str) -> Result<&'a str, ServiceError> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| ServiceError::new("invalid_params", format!("missing string `{key}`")))
}

fn parse_flow_id(args: &Value, key: &str) -> Result<FlowId, ServiceError> {
    let raw = req_str(args, key)?;
    raw.parse::<FlowId>()
        .map_err(|err| ServiceError::new("invalid_flow_id", err.to_string()))
}

fn parse_patch(value: Option<&Value>) -> Result<FlowPatch, ServiceError> {
    let value =
        value.ok_or_else(|| ServiceError::new("invalid_params", "missing `patch` object"))?;
    let parse_msg = |obj: &Value| -> MessagePatch {
        let headers = obj.get("headers").and_then(Value::as_array).map(|items| {
            items
                .iter()
                .filter_map(|pair| {
                    let arr = pair.as_array()?;
                    Some((
                        arr.first()?.as_str()?.to_owned(),
                        arr.get(1)?.as_str()?.to_owned(),
                    ))
                })
                .collect()
        });
        let body = obj
            .get("body")
            .and_then(Value::as_str)
            .map(|s| s.as_bytes().to_vec());
        MessagePatch {
            method: obj.get("method").and_then(Value::as_str).map(str::to_owned),
            url: obj.get("url").and_then(Value::as_str).map(str::to_owned),
            status_code: obj
                .get("status_code")
                .and_then(Value::as_u64)
                .and_then(|n| u16::try_from(n).ok()),
            reason: obj.get("reason").and_then(Value::as_str).map(str::to_owned),
            headers,
            body,
        }
    };
    Ok(FlowPatch {
        request: value.get("request").map(parse_msg),
        response: value.get("response").map(parse_msg),
        marked: value
            .get("marked")
            .and_then(Value::as_str)
            .map(str::to_owned),
        comment: value
            .get("comment")
            .and_then(Value::as_str)
            .map(str::to_owned),
    })
}

fn to_json_value<T: serde::Serialize>(value: T) -> Result<Value, ServiceError> {
    serde_json::to_value(value).map_err(|err| ServiceError::new("serialize_error", err.to_string()))
}

fn summarize_flow(flow: &Flow) -> Value {
    match flow {
        Flow::Http(http) => json!({
            "id": http.id.to_string(),
            "type": "http",
            "method": http.request.method_str(),
            "url": http.request.pretty_url(),
            "status_code": http.response.as_ref().map(|r| r.status_code),
            "content_type": http.response.as_ref().and_then(|r| r.headers.get_str("content-type")),
            "request_size": http.request.body.size(),
            "response_size": http.response.as_ref().map(|r| r.body.size()),
            "intercepted": http.intercepted,
            "live": http.live,
            "marked": http.marked,
            "comment": http.comment,
            "error": http.error.as_ref().map(|e| &e.msg),
            "websocket_messages": http.websocket.as_ref().map(|ws| ws.messages.len()),
            "timestamp_created": http.timestamp_created,
        }),
        Flow::Tcp(tcp) | Flow::Udp(tcp) | Flow::Dns(tcp) => json!({
            "id": tcp.id.to_string(),
            "type": flow.protocol(),
            "server": tcp.server_conn.address.as_ref().map(|(h, p)| format!("{h}:{p}")),
            "messages": tcp.messages.len(),
            "live": tcp.live,
            "marked": tcp.marked,
            "comment": tcp.comment,
            "error": tcp.error.as_ref().map(|e| &e.msg),
            "timestamp_created": tcp.timestamp_created,
        }),
        _ => json!({ "id": flow.id().to_string(), "type": "unknown" }),
    }
}

fn detail_flow(runtime: &Runtime, flow: &Flow, include_body: bool) -> Value {
    match flow {
        Flow::Http(http) => {
            let req_headers: Vec<[String; 2]> = http
                .request
                .headers
                .iter()
                .map(|(k, v)| {
                    [
                        String::from_utf8_lossy(k).into_owned(),
                        String::from_utf8_lossy(v).into_owned(),
                    ]
                })
                .collect();
            let req_body = if include_body {
                runtime
                    .decode_body(&http.request.headers, &http.request.body)
                    .ok()
                    .map(|b| String::from_utf8_lossy(&b[..b.len().min(65_536)]).into_owned())
            } else {
                None
            };
            let response = http.response.as_ref().map(|resp| {
                let resp_headers: Vec<[String; 2]> = resp
                    .headers
                    .iter()
                    .map(|(k, v)| {
                        [
                            String::from_utf8_lossy(k).into_owned(),
                            String::from_utf8_lossy(v).into_owned(),
                        ]
                    })
                    .collect();
                let resp_body = if include_body {
                    runtime
                        .decode_body(&resp.headers, &resp.body)
                        .ok()
                        .map(|b| String::from_utf8_lossy(&b[..b.len().min(65_536)]).into_owned())
                } else {
                    None
                };
                json!({
                    "http_version": String::from_utf8_lossy(&resp.http_version),
                    "status_code": resp.status_code,
                    "reason": resp.reason_str(),
                    "headers": resp_headers,
                    "body_size": resp.body.size(),
                    "body": resp_body,
                })
            });
            json!({
                "id": http.id.to_string(),
                "type": "http",
                "intercepted": http.intercepted,
                "live": http.live,
                "marked": http.marked,
                "comment": http.comment,
                "error": http.error.as_ref().map(|e| &e.msg),
                "request": {
                    "method": http.request.method_str(),
                    "url": http.request.pretty_url(),
                    "http_version": String::from_utf8_lossy(&http.request.http_version),
                    "headers": req_headers,
                    "body_size": http.request.body.size(),
                    "body": req_body,
                },
                "response": response,
            })
        }
        other => summarize_flow(other),
    }
}
