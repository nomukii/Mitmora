//! `FlowService` implementation on [`Runtime`].

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use mitmora_contentview::Metadata as ViewMetadata;
use mitmora_filter::{ContentDecoder, Filter, FlowRef};
use mitmora_formats::ExportFormat;
use mitmora_model::{Body, Flow, FlowId, Headers, HttpFlow, Response};
use mitmora_plugins::BusEvent;

use crate::Runtime;
use crate::service::{
    ContentViewInfo, ContentViewOutput, FlowDiff, FlowFileImportSummary, FlowPatch, FlowService,
    HeaderDiff, MessagePatch, ServiceError,
};

/// Upper bound on decoded body size when filtering, searching or rendering (16 MiB).
const MAX_DECODED_BYTES: usize = 16 << 20;

/// Decoder passed to `mitmora-filter` so `~b` matches decoded bodies, including bodies the
/// store spilled to disk.
struct ProtoDecoder<'s>(&'s mitmora_store::FlowStore);

impl ContentDecoder for ProtoDecoder<'_> {
    fn decode<'a>(&self, encoding: &str, body: &'a [u8]) -> Option<std::borrow::Cow<'a, [u8]>> {
        mitmora_proto::encoding::decode(body, encoding, MAX_DECODED_BYTES)
            .ok()
            .map(std::borrow::Cow::Owned)
    }

    fn load(&self, body: &Body) -> Option<Vec<u8>> {
        self.0.read_body(body).ok().map(|bytes| bytes.to_vec())
    }
}

fn edit_rejection(runtime: &Runtime, id: FlowId) -> ServiceError {
    if runtime.store.get(id).is_some() {
        ServiceError::new(
            "flow_body_budget",
            "The edited flow and its undo snapshot exceed the flow store body budget",
        )
    } else {
        ServiceError::flow_not_found(id)
    }
}

pub(crate) fn flow_matches(store: &mitmora_store::FlowStore, flow: &Flow, filter: &Filter) -> bool {
    FlowRef::of(flow).is_some_and(|flow| filter.matches_with(flow, &ProtoDecoder(store)))
}

pub(crate) fn apply_patch(flow: &mut HttpFlow, patch: &FlowPatch) -> Result<(), ServiceError> {
    if let Some(req_patch) = &patch.request {
        apply_request_patch(flow, req_patch)?;
    }
    if let Some(resp_patch) = &patch.response {
        apply_response_patch(flow, resp_patch)?;
    }
    if let Some(marked) = &patch.marked {
        flow.marked = marked.clone();
    }
    if let Some(comment) = &patch.comment {
        flow.comment = comment.clone();
    }
    Ok(())
}

fn apply_request_patch(flow: &mut HttpFlow, patch: &MessagePatch) -> Result<(), ServiceError> {
    if let Some(method) = &patch.method {
        flow.request.method = Bytes::copy_from_slice(method.as_bytes());
    }
    if let Some(url) = &patch.url {
        flow.request
            .set_url(url)
            .map_err(|err| ServiceError::new("invalid_url", err.to_string()))?;
    }
    if let Some(headers) = &patch.headers {
        flow.request.headers = build_headers(headers);
    }
    if let Some(body) = patch_body(&flow.request.headers, patch)? {
        flow.request.set_body(body);
    }
    Ok(())
}

/// The raw body a patch asks for: `decoded_body` re-encoded with the message's
/// `Content-Encoding`, or the raw `body` as given.
fn patch_body(headers: &Headers, patch: &MessagePatch) -> Result<Option<Vec<u8>>, ServiceError> {
    let Some(decoded) = &patch.decoded_body else {
        return Ok(patch.body.clone());
    };
    match headers.get_str("content-encoding") {
        Some(encoding) if !encoding.trim().is_empty() && !decoded.is_empty() => {
            mitmora_proto::encoding::encode(decoded, encoding)
                .map(Some)
                .map_err(|err| {
                    ServiceError::new(
                        "invalid_body",
                        format!("cannot re-encode edited body as `{encoding}`: {err}"),
                    )
                })
        }
        _ => Ok(Some(decoded.clone())),
    }
}

fn apply_response_patch(flow: &mut HttpFlow, patch: &MessagePatch) -> Result<(), ServiceError> {
    if flow.response.is_none()
        && let Some(status) = patch.status_code
    {
        let headers = patch
            .headers
            .as_deref()
            .map(build_headers)
            .unwrap_or_default();
        // Status, reason and body are filled in below like for an existing response.
        flow.response = Some(Response::new(status, headers, Vec::new()));
    }
    if let Some(resp) = &mut flow.response {
        if let Some(status) = patch.status_code {
            resp.status_code = status;
        }
        if let Some(reason) = &patch.reason {
            resp.reason = Bytes::copy_from_slice(reason.as_bytes());
        }
        if let Some(headers) = &patch.headers {
            resp.headers = build_headers(headers);
        }
        if let Some(body) = patch_body(&resp.headers, patch)? {
            resp.set_body(body);
        }
    }
    Ok(())
}

fn build_headers(pairs: &[(String, String)]) -> Headers {
    let mut headers = Headers::new();
    for (k, v) in pairs {
        headers.append(k.clone(), v.clone());
    }
    headers
}

fn diff_headers(left: &Headers, right: &Headers) -> Vec<HeaderDiff> {
    let mut keys: BTreeMap<String, String> = BTreeMap::new();
    for (k, _) in left.iter().chain(right.iter()) {
        let name = String::from_utf8_lossy(k).into_owned();
        keys.entry(name.to_ascii_lowercase()).or_insert(name);
    }
    let collect = |headers: &Headers, lower: &str| -> Vec<String> {
        headers
            .iter()
            .filter(|(k, _)| String::from_utf8_lossy(k).eq_ignore_ascii_case(lower))
            .map(|(_, v)| String::from_utf8_lossy(v).into_owned())
            .collect()
    };
    let mut out = Vec::new();
    for (lower, display_name) in keys {
        let l = collect(left, &lower);
        let r = collect(right, &lower);
        if l != r {
            out.push(HeaderDiff {
                name: display_name,
                left: l,
                right: r,
            });
        }
    }
    out
}

fn diff_text_lines(left: &[u8], right: &[u8]) -> Vec<String> {
    if left == right {
        return Vec::new();
    }
    let l_text = String::from_utf8_lossy(left);
    let r_text = String::from_utf8_lossy(right);
    let l_lines: Vec<&str> = l_text.lines().collect();
    let r_lines: Vec<&str> = r_text.lines().collect();
    let max_len = l_lines.len().max(r_lines.len());
    let mut diff = Vec::new();
    for i in 0..max_len {
        match (l_lines.get(i), r_lines.get(i)) {
            (Some(l), Some(r)) if l == r => {}
            (Some(l), Some(r)) => {
                diff.push(format!("- {l}"));
                diff.push(format!("+ {r}"));
            }
            (Some(l), None) => diff.push(format!("- {l}")),
            (None, Some(r)) => diff.push(format!("+ {r}")),
            (None, None) => {}
        }
    }
    diff
}

fn matches_query(flow: &Flow, query_lower: &str) -> bool {
    let contains = |bytes: &[u8]| {
        String::from_utf8_lossy(bytes)
            .to_ascii_lowercase()
            .contains(query_lower)
    };
    match flow {
        Flow::Http(http) => {
            if http
                .request
                .pretty_url()
                .to_ascii_lowercase()
                .contains(query_lower)
                || http
                    .request
                    .method_str()
                    .to_ascii_lowercase()
                    .contains(query_lower)
                || http.comment.to_ascii_lowercase().contains(query_lower)
            {
                return true;
            }
            if http
                .request
                .headers
                .iter()
                .any(|(k, v)| contains(k) || contains(v))
            {
                return true;
            }
            if contains(http.request.body.as_bytes()) {
                return true;
            }
            if let Some(resp) = &http.response {
                if resp.headers.iter().any(|(k, v)| contains(k) || contains(v)) {
                    return true;
                }
                if contains(resp.body.as_bytes()) {
                    return true;
                }
            }
            false
        }
        Flow::Tcp(tcp) | Flow::Udp(tcp) | Flow::Dns(tcp) => {
            if let Some((host, _)) = &tcp.server_conn.address
                && host.to_ascii_lowercase().contains(query_lower)
            {
                return true;
            }
            tcp.messages.iter().any(|msg| contains(&msg.content))
        }
        _ => false,
    }
}

#[async_trait]
impl FlowService for Runtime {
    fn list(
        &self,
        filter: Option<&str>,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<Arc<Flow>>, ServiceError> {
        let compiled = match filter.map(str::trim).filter(|s| !s.is_empty()) {
            Some(expr) => {
                Some(Filter::parse(expr).map_err(|err| ServiceError::invalid_filter(&err))?)
            }
            None => None,
        };
        let Some(compiled) = compiled else {
            return Ok(self.store.list(offset, limit));
        };
        let matched = self
            .store
            .all()
            .into_iter()
            .filter(|flow| flow_matches(&self.store, flow, &compiled))
            .skip(offset)
            .take(limit)
            .collect();
        Ok(matched)
    }

    fn count(&self, filter: Option<&str>) -> Result<usize, ServiceError> {
        let Some(expr) = filter.map(str::trim).filter(|s| !s.is_empty()) else {
            return Ok(self.store.len());
        };
        let compiled = Filter::parse(expr).map_err(|err| ServiceError::invalid_filter(&err))?;
        Ok(self
            .store
            .all()
            .iter()
            .filter(|flow| flow_matches(&self.store, flow, &compiled))
            .count())
    }

    fn all_flows(&self) -> Vec<Arc<Flow>> {
        self.store.all()
    }

    fn validate_filter(&self, expr: &str) -> Result<(), mitmora_filter::ParseError> {
        if expr.trim().is_empty() {
            return Ok(());
        }
        Filter::parse(expr).map(|_| ())
    }

    fn get(&self, id: FlowId) -> Option<Arc<Flow>> {
        self.store.get(id)
    }

    fn is_modified(&self, id: FlowId) -> bool {
        self.store.is_modified(id)
    }

    fn search(&self, query: &str, limit: usize) -> Vec<FlowId> {
        let needle = query.trim().to_ascii_lowercase();
        if needle.is_empty() {
            return Vec::new();
        }
        self.store
            .all()
            .into_iter()
            .filter(|flow| matches_query(flow, &needle))
            .take(limit)
            .map(|flow| flow.id())
            .collect()
    }

    fn read_body(&self, body: &Body) -> Result<Bytes, ServiceError> {
        self.store
            .read_body(body)
            .map_err(|err| ServiceError::new("body_read_failed", err.to_string()))
    }

    fn decode_body(&self, headers: &Headers, body: &Body) -> Result<Bytes, ServiceError> {
        let raw = self.read_body(body)?;
        if raw.is_empty() {
            return Ok(raw);
        }
        let Some(encoding) = headers.get_str("content-encoding") else {
            return Ok(raw);
        };
        match mitmora_proto::encoding::decode(&raw, encoding, MAX_DECODED_BYTES) {
            Ok(decoded) => Ok(Bytes::from(decoded)),
            Err(_) => Ok(raw),
        }
    }

    fn content_views(&self) -> Vec<ContentViewInfo> {
        self.content_views
            .views()
            .iter()
            .map(|view| ContentViewInfo {
                id: view.id().to_owned(),
                name: view.name().to_owned(),
            })
            .collect()
    }

    fn render_content(
        &self,
        view_id: Option<&str>,
        data: &[u8],
        content_type: Option<&str>,
        grpc_encoding: Option<&str>,
    ) -> Result<(String, ContentViewOutput), ServiceError> {
        let meta = ViewMetadata {
            content_type,
            grpc_encoding,
        };
        if let Some(id) = view_id.filter(|id| !id.is_empty() && *id != "auto") {
            let rendered = self
                .content_views
                .render_by_id(id, data, &meta)
                .map_err(|err| ServiceError::new("contentview_error", err.to_string()))?;
            Ok((id.to_owned(), rendered))
        } else {
            let (chosen, rendered) = self.content_views.render_auto(data, &meta);
            Ok((chosen.to_owned(), rendered))
        }
    }

    fn export_flow(&self, id: FlowId, format: ExportFormat) -> Result<String, ServiceError> {
        let flow = self
            .store
            .get(id)
            .ok_or_else(|| ServiceError::flow_not_found(id))?;
        let Flow::Http(http) = flow.as_ref() else {
            return Err(ServiceError::new(
                "not_http_flow",
                "only HTTP flows can be exported",
            ));
        };
        let req_body = self.decode_body(&http.request.headers, &http.request.body)?;
        let resp_body = match &http.response {
            Some(resp) => Some(self.decode_body(&resp.headers, &resp.body)?),
            None => None,
        };
        mitmora_formats::export(format, http, Some(&req_body), resp_body.as_deref())
            .map_err(|err| ServiceError::new("export_failed", err.to_string()))
    }

    fn export_har(&self, ids: &[FlowId], path: &std::path::Path) -> Result<usize, ServiceError> {
        super::har::export(&self.store, ids, path)
    }

    fn import_har(&self, path: &std::path::Path) -> Result<FlowFileImportSummary, ServiceError> {
        super::har::import(&self.store, &self.bus, path)
    }

    fn write_flow_file(
        &self,
        ids: &[FlowId],
        format: crate::FlowFileFormat,
        output: &mut dyn std::io::Write,
    ) -> Result<usize, ServiceError> {
        match format {
            crate::FlowFileFormat::Mitm => crate::flow_file::write(&self.store, ids, output),
            crate::FlowFileFormat::Har => super::har::write_flows(&self.store, ids, output),
        }
        .map_err(|error| ServiceError::new("flow_file_write_failed", error.to_string()))
    }

    fn read_flow_file(
        &self,
        format: crate::FlowFileFormat,
        input: &mut dyn std::io::Read,
    ) -> Result<FlowFileImportSummary, ServiceError> {
        match format {
            crate::FlowFileFormat::Mitm => crate::flow_file::read(&self.store, &self.bus, input),
            crate::FlowFileFormat::Har => super::har::read_flows(&self.store, &self.bus, input),
        }
    }

    fn diff_flows(&self, left: FlowId, right: FlowId) -> Result<FlowDiff, ServiceError> {
        let left_flow = self
            .store
            .get(left)
            .ok_or_else(|| ServiceError::flow_not_found(left))?;
        let right_flow = self
            .store
            .get(right)
            .ok_or_else(|| ServiceError::flow_not_found(right))?;
        let (Flow::Http(l), Flow::Http(r)) = (left_flow.as_ref(), right_flow.as_ref()) else {
            return Err(ServiceError::new(
                "not_http_flow",
                "both flows must be HTTP flows to diff",
            ));
        };

        let l_method = l.request.method_str().into_owned();
        let r_method = r.request.method_str().into_owned();
        let l_url = l.request.pretty_url();
        let r_url = r.request.pretty_url();
        let l_status = l.response.as_ref().map(|resp| resp.status_code);
        let r_status = r.response.as_ref().map(|resp| resp.status_code);

        let l_req_body = self.decode_body(&l.request.headers, &l.request.body)?;
        let r_req_body = self.decode_body(&r.request.headers, &r.request.body)?;
        let l_resp_body = match &l.response {
            Some(resp) => self.decode_body(&resp.headers, &resp.body)?,
            None => Bytes::new(),
        };
        let r_resp_body = match &r.response {
            Some(resp) => self.decode_body(&resp.headers, &resp.body)?,
            None => Bytes::new(),
        };
        let empty = Headers::new();
        let l_resp_headers = l.response.as_ref().map_or(&empty, |resp| &resp.headers);
        let r_resp_headers = r.response.as_ref().map_or(&empty, |resp| &resp.headers);

        Ok(FlowDiff {
            left_id: left.to_string(),
            right_id: right.to_string(),
            method: (l_method != r_method).then_some((l_method, r_method)),
            url: (l_url != r_url).then_some((l_url, r_url)),
            status_code: (l_status != r_status).then_some((l_status, r_status)),
            request_headers: diff_headers(&l.request.headers, &r.request.headers),
            response_headers: diff_headers(l_resp_headers, r_resp_headers),
            request_body_diff: diff_text_lines(&l_req_body, &r_req_body),
            response_body_diff: diff_text_lines(&l_resp_body, &r_resp_body),
        })
    }

    fn set_mark(&self, id: FlowId, mark: String) -> Result<Arc<Flow>, ServiceError> {
        let (updated, events) = self
            .store
            .mutate_with_events(id, |flow| match flow {
                Flow::Http(http) => http.marked = mark,
                Flow::Tcp(tcp) | Flow::Udp(tcp) | Flow::Dns(tcp) => tcp.marked = mark,
                _ => {}
            })
            .ok_or_else(|| edit_rejection(self, id))?;
        crate::recorder::publish_store_events(&self.bus, events);
        Ok(updated)
    }

    fn set_comment(&self, id: FlowId, comment: String) -> Result<Arc<Flow>, ServiceError> {
        let (updated, events) = self
            .store
            .mutate_with_events(id, |flow| match flow {
                Flow::Http(http) => http.comment = comment,
                Flow::Tcp(tcp) | Flow::Udp(tcp) | Flow::Dns(tcp) => tcp.comment = comment,
                _ => {}
            })
            .ok_or_else(|| edit_rejection(self, id))?;
        crate::recorder::publish_store_events(&self.bus, events);
        Ok(updated)
    }

    fn update_flow(&self, id: FlowId, patch: FlowPatch) -> Result<Arc<Flow>, ServiceError> {
        // The patch is applied to a copy; a failing field leaves the stored flow, its undo
        // snapshot and the event stream untouched.
        let updated = self.store.try_mutate_with_events(id, |flow| match flow {
            Flow::Http(http) => apply_patch(http, &patch),
            _ => Err(ServiceError::new(
                "not_http_flow",
                "only HTTP flows support request/response patches",
            )),
        })?;
        let (updated, events) = updated.ok_or_else(|| edit_rejection(self, id))?;
        crate::recorder::publish_store_events(&self.bus, events);
        Ok(updated)
    }

    fn duplicate(&self, id: FlowId) -> Result<Arc<Flow>, ServiceError> {
        let (copy, events) = self
            .store
            .duplicate_with_events(id)
            .ok_or_else(|| ServiceError::flow_not_found(id))?;
        crate::recorder::publish_store_events(&self.bus, events);
        Ok(copy)
    }

    fn revert(&self, id: FlowId) -> Result<Arc<Flow>, ServiceError> {
        let restored = self.store.revert(id).ok_or_else(|| {
            if self.store.get(id).is_none() {
                ServiceError::flow_not_found(id)
            } else {
                ServiceError::new("flow_not_modified", "flow has no local edits to revert")
            }
        })?;
        self.bus
            .publish(BusEvent::FlowUpdated(Arc::clone(&restored)));
        Ok(restored)
    }

    fn delete(&self, id: FlowId) -> bool {
        let removed = self.store.remove(id);
        if removed {
            self.bus.publish(BusEvent::FlowRemoved(id));
        }
        removed
    }

    fn clear(&self) {
        self.store.clear();
        self.bus.publish(BusEvent::FlowsCleared);
    }

    fn set_intercept_filter(&self, filter: Option<&str>) -> Result<(), ServiceError> {
        if filter.is_some() && !self.is_plugin_active(crate::INTERCEPT_PLUGIN_ID) {
            return Err(ServiceError::new(
                "plugin_inactive",
                "the interception plugin is inactive",
            ));
        }
        let normalized = filter.map(str::trim).filter(|s| !s.is_empty());
        self.interception
            .set_filter(normalized)
            .map_err(|err| ServiceError::invalid_filter(&err))?;
        self.bus.publish(BusEvent::OptionChanged {
            name: "intercept".into(),
        });
        Ok(())
    }

    fn intercept_filter(&self) -> Option<String> {
        self.interception.filter()
    }

    fn set_intercept_active(&self, active: bool) {
        if active && !self.is_plugin_active(crate::INTERCEPT_PLUGIN_ID) {
            return;
        }
        self.interception.set_active(active);
        self.bus.publish(BusEvent::OptionChanged {
            name: "intercept_active".into(),
        });
    }

    fn is_intercept_active(&self) -> bool {
        self.is_plugin_active(crate::INTERCEPT_PLUGIN_ID) && self.interception.is_active()
    }

    fn intercepted_flows(&self) -> Vec<FlowId> {
        self.interception.intercepted()
    }

    fn resume_flow(&self, id: FlowId, patch: Option<FlowPatch>) -> Result<bool, ServiceError> {
        let edited = match patch {
            Some(patch) => {
                let stored = self
                    .store
                    .get(id)
                    .ok_or_else(|| ServiceError::flow_not_found(id))?;
                let Flow::Http(http) = stored.as_ref() else {
                    return Err(ServiceError::new(
                        "not_http_flow",
                        "only HTTP flows can be patched on resume",
                    ));
                };
                let mut cloned = http.clone();
                apply_patch(&mut cloned, &patch)?;
                Some(cloned)
            }
            None => None,
        };
        let resumed = self.interception.resume(id, edited);
        if resumed && let Some(flow) = self.store.get(id) {
            self.bus.publish(BusEvent::FlowUpdated(flow));
        }
        Ok(resumed)
    }

    fn kill_flow(&self, id: FlowId) -> bool {
        self.interception.kill(id)
    }

    fn resume_all(&self) -> usize {
        let ids = self.interception.intercepted();
        let count = self.interception.resume_all();
        for id in ids {
            if let Some(flow) = self.store.get(id) {
                self.bus.publish(BusEvent::FlowUpdated(flow));
            }
        }
        count
    }

    async fn replay(
        &self,
        id: FlowId,
        patch: Option<FlowPatch>,
    ) -> Result<Arc<Flow>, ServiceError> {
        if let Some(patch) = patch {
            // Refuse before committing the edit, so a rejected replay leaves the flow as it was.
            let stored = self
                .store
                .get(id)
                .ok_or_else(|| ServiceError::flow_not_found(id))?;
            if let Flow::Http(http) = stored.as_ref() {
                let mut edited = http.clone();
                apply_patch(&mut edited, &patch)?;
                crate::replay::check_replayable(&edited)
                    .map_err(|err| ServiceError::new("replay_rejected", err.to_string()))?;
            }
            self.update_flow(id, patch)?;
        }
        let fut = self
            .replayer
            .replay(id)
            .map_err(|err| ServiceError::new("replay_rejected", err.to_string()))?;
        let final_flow = fut.await;
        let snapshot = self
            .store
            .get(id)
            .unwrap_or_else(|| Arc::new(Flow::Http(final_flow)));
        self.bus
            .publish(BusEvent::FlowUpdated(Arc::clone(&snapshot)));
        Ok(snapshot)
    }
}
