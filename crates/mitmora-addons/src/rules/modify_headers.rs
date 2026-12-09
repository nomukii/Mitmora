//! Modify Headers: sets or removes request and response headers (`modify_headers`,
//! FR-RULE-003).
//!
//! Behaviour ported from mitmproxy `addons/modifyheaders.py` (v12.2.3, MIT).

use mitmora_filter::Filter;
use mitmora_model::{Headers, HttpFlow};

use super::matches;
use super::spec::{Replacement, parse_spec, unescape};

/// One `[/flow-filter]/name/[@]value` rule; an empty value only removes the header.
#[derive(Debug)]
pub(crate) struct ModifyHeaders {
    filter: Option<Filter>,
    name: String,
    value: Replacement,
}

impl ModifyHeaders {
    pub(crate) fn parse(option: &str) -> Result<Self, String> {
        let spec = parse_spec(option)?;
        let name = String::from_utf8(unescape(spec.subject))
            .ok()
            .filter(|name| !name.is_empty())
            .ok_or_else(|| format!("Invalid header name {:?}", spec.subject))?;
        Ok(Self {
            filter: spec.filter,
            name,
            value: Replacement::parse(spec.replacement)?,
        })
    }
}

/// Which headers of the flow to modify.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Side {
    Request,
    Response,
}

/// Every rule's filter sees the unmodified flow; then the headers of the matching rules are
/// removed, then their non-empty values added in rule order.
pub(crate) async fn apply(rules: &[ModifyHeaders], flow: &mut HttpFlow, side: Side) {
    let matching: Vec<&ModifyHeaders> = rules
        .iter()
        .filter(|rule| matches(rule.filter.as_ref(), flow))
        .collect();
    if matching.is_empty() {
        return;
    }
    let mut values = Vec::with_capacity(matching.len());
    for rule in &matching {
        values.push(rule.value.read().await);
    }
    let Some(headers) = headers(flow, side) else {
        return;
    };
    for rule in &matching {
        headers.remove(&rule.name);
    }
    for (rule, value) in matching.iter().zip(values) {
        if let Some(value) = value.filter(|value| !value.is_empty()) {
            headers.append(rule.name.clone(), value);
        }
    }
}

fn headers(flow: &mut HttpFlow, side: Side) -> Option<&mut Headers> {
    match side {
        Side::Request => Some(&mut flow.request.headers),
        Side::Response => flow.response.as_mut().map(|response| &mut response.headers),
    }
}
