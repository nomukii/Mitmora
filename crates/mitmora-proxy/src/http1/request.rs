//! Turning a received request head into a request the proxy can forward, and the failures
//! that end a flow.
//!
//! Behaviour ported from mitmproxy `proxy/layers/http/__init__.py` (`validate_request`,
//! `HttpStream.state_wait_for_request_headers`, v12.2.3, MIT).

use bytes::Bytes;
use mitmora_model::Request;
use mitmora_model::authority::parse_authority;
use mitmora_proto::http1::{MessageKind, parse_request_head, validate_headers};

use super::wire::ReadError;
use crate::options::Options;

/// Why a flow ended without a regular response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Failure {
    /// Status of the error response sent to the client; `None` when the client is gone.
    pub(crate) status: Option<u16>,
    /// Recorded as the flow error.
    pub(crate) message: String,
}

impl Failure {
    pub(crate) fn respond(status: u16, message: impl Into<String>) -> Self {
        Self {
            status: Some(status),
            message: message.into(),
        }
    }

    pub(crate) fn silent(message: impl Into<String>) -> Self {
        Self {
            status: None,
            message: message.into(),
        }
    }

    /// Maps an error reading from the client.
    pub(crate) fn from_client_read(error: ReadError) -> Self {
        match error {
            ReadError::Protocol(error) => Self::respond(400, error.to_string()),
            ReadError::TooLarge => {
                Self::respond(413, "Request body exceeds the body_size_limit option.")
            }
            ReadError::Io(_) | ReadError::Closed => Self::silent("Client disconnected."),
        }
    }
}

/// Parses and validates a request head received in regular proxy mode and resolves its
/// destination. The returned request has origin-form (empty authority), which is what the
/// upstream server receives.
pub(crate) fn prepare_request(head: &[u8], options: &Options) -> Result<Request, Failure> {
    let mut request =
        parse_request_head(head).map_err(|error| Failure::respond(400, error.to_string()))?;
    if request.is_method("CONNECT") {
        return Err(Failure::respond(
            501,
            "CONNECT tunnels are not supported yet.",
        ));
    }
    match &request.scheme[..] {
        b"" | b"http" => {}
        b"https" => {
            return Err(Failure::respond(
                501,
                "HTTPS requests are not supported yet.",
            ));
        }
        other => {
            let scheme = String::from_utf8_lossy(other);
            return Err(Failure::respond(
                400,
                format!("Invalid request scheme: {scheme}"),
            ));
        }
    }
    if options.validate_inbound_headers {
        validate_headers(
            &request.headers,
            &request.http_version,
            MessageKind::Request,
        )
        .map_err(|error| {
            Failure::respond(
                400,
                format!(
                    "Received {error} from client, refusing to prevent request smuggling \
                         attacks. Disable the validate_inbound_headers option to skip this \
                         security check."
                ),
            )
        })?;
    }
    if request.host.is_empty() {
        let (host, port) = request
            .host_header()
            .and_then(|value| parse_authority(value).ok())
            .ok_or_else(|| {
                Failure::respond(400, "HTTP request has no host header, destination unknown.")
            })?;
        request.host = host;
        request.port = port.unwrap_or(80);
        request.scheme = Bytes::from_static(b"http");
    }
    // Some servers do not support absolute-form requests (mitmproxy issue #1759).
    request.authority = Bytes::new();
    Ok(request)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prepare(head: &[u8]) -> Result<Request, Failure> {
        prepare_request(head, &Options::default())
    }

    #[test]
    fn absolute_form_becomes_origin_form() {
        let request = prepare(b"GET http://example.com:81/x HTTP/1.1\r\nHost: a\r\n\r\n").unwrap();
        assert_eq!((request.host.as_str(), request.port), ("example.com", 81));
        assert!(request.authority.is_empty());
        assert_eq!(&request.path[..], b"/x");
    }

    #[test]
    fn origin_form_uses_host_header() {
        let request = prepare(b"GET /x HTTP/1.1\r\nHost: example.com\r\n\r\n").unwrap();
        assert_eq!((request.host.as_str(), request.port), ("example.com", 80));
        assert_eq!(request.url(), "http://example.com/x");
    }

    #[test]
    fn rejects_requests_the_proxy_cannot_handle() {
        let status = |head: &[u8]| prepare(head).unwrap_err().status;
        assert_eq!(status(b"GET /x HTTP/1.1\r\n\r\n"), Some(400));
        assert_eq!(status(b"CONNECT a:443 HTTP/1.1\r\n\r\n"), Some(501));
        assert_eq!(status(b"GET ftp://a/ HTTP/1.1\r\n\r\n"), Some(400));
        assert_eq!(
            status(
                b"POST http://a/ HTTP/1.1\r\nContent-Length: 1\r\nTransfer-Encoding: chunked\r\n\r\n"
            ),
            Some(400)
        );
    }
}
