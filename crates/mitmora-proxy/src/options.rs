//! Proxy options. Names and meanings follow mitmproxy `options.py` and
//! `addons/proxyserver.py` (v12.2.3, MIT) so that `--set key=value` works the same way.

use crate::error::Error;

/// Options understood by the engine.
///
/// Only the subset needed by the current milestone exists; more are added as features land.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// Address to bind the proxy server to. Mitmora defaults to loopback (mitmproxy binds to all
    /// interfaces), so a fresh install is not an open proxy on the local network.
    pub listen_host: String,
    /// Port to bind the proxy server to.
    pub listen_port: u16,
    /// Proxy modes to run. Only `regular` is supported so far.
    pub mode: Vec<String>,
    /// Reject requests with headers that could enable request smuggling.
    pub validate_inbound_headers: bool,
    /// Largest request or response body the proxy buffers, in bytes; `None` means unlimited.
    pub body_size_limit: Option<u64>,
    /// Bodies larger than this many bytes are forwarded while they arrive instead of being
    /// buffered; addons cannot modify them. `None` buffers every body.
    pub stream_large_bodies: Option<u64>,
    /// Keep streamed bodies, WebSocket and raw TCP connections in full rather than only their
    /// beginning (the first 64 KiB of a body, the first 1 MiB of a connection's messages).
    pub store_streamed_bodies: bool,
    /// Regular expressions for `host:port` destinations whose traffic is passed through without
    /// interception. Matched case-insensitively against the address and the TLS SNI.
    pub ignore_hosts: Vec<String>,
    /// The opposite of `ignore_hosts`: only matching destinations are intercepted.
    pub allow_hosts: Vec<String>,
    /// Record connections passed through because of `ignore_hosts`/`allow_hosts` as TCP flows.
    pub show_ignored_hosts: bool,
    /// Regular expressions for hosts (server address or TLS SNI, without port) whose traffic is
    /// treated as raw TCP, after TLS is intercepted.
    pub tcp_hosts: Vec<String>,
    /// Record connections that are not HTTP as TCP flows; when disabled, they are passed through
    /// unrecorded.
    pub rawtcp: bool,
    /// Do not verify upstream server certificates.
    pub ssl_insecure: bool,
    /// Connect to the server before answering the client's TLS handshake, so the generated
    /// certificate can copy the names of the real one.
    pub upstream_cert: bool,
    /// Intercept WebSocket connections and record their messages; when disabled, upgraded
    /// connections are passed through as raw bytes.
    pub websocket: bool,
    /// Offer HTTP/2 to clients and servers; when disabled, intercepted TLS connections speak
    /// HTTP/1.1 only.
    pub http2: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            listen_host: "127.0.0.1".to_owned(),
            listen_port: 8080,
            mode: vec!["regular".to_owned()],
            validate_inbound_headers: true,
            body_size_limit: None,
            stream_large_bodies: None,
            store_streamed_bodies: false,
            ignore_hosts: Vec::new(),
            allow_hosts: Vec::new(),
            show_ignored_hosts: false,
            tcp_hosts: Vec::new(),
            rawtcp: true,
            ssl_insecure: false,
            upstream_cert: true,
            websocket: true,
            http2: true,
        }
    }
}

/// Message content a WebSocket or TCP flow keeps unless `store_streamed_bodies` is set.
const KEPT_CONNECTION_CONTENT: usize = 1 << 20;

impl Options {
    /// How many bytes of messages a WebSocket or TCP flow keeps; `None` keeps everything.
    pub(crate) fn kept_connection_content(&self) -> Option<usize> {
        (!self.store_streamed_bodies).then_some(KEPT_CONNECTION_CONTENT)
    }

    /// Sets an option from its textual form, as given by one or more `--set name=value`.
    ///
    /// Like mitmproxy, a list option takes all values while other options take exactly one.
    pub fn set(&mut self, name: &str, values: &[&str]) -> Result<(), Error> {
        let list = |values: &[&str]| values.iter().map(|&value| value.to_owned()).collect();
        match name {
            "mode" => self.mode = list(values),
            "ignore_hosts" => self.ignore_hosts = list(values),
            "allow_hosts" => self.allow_hosts = list(values),
            "tcp_hosts" => self.tcp_hosts = list(values),
            _ => {
                let [value] = values else {
                    return Err(invalid(name, format!("expected one value, got {values:?}")));
                };
                self.set_scalar(name, value)?;
            }
        }
        Ok(())
    }

    fn set_scalar(&mut self, name: &str, value: &str) -> Result<(), Error> {
        let boolean = || parse_bool(value).ok_or_else(|| invalid(name, "not a boolean"));
        match name {
            "listen_host" => self.listen_host = value.to_owned(),
            "listen_port" => {
                self.listen_port = value.parse().map_err(|_| invalid(name, "not a port"))?;
            }
            "validate_inbound_headers" => self.validate_inbound_headers = boolean()?,
            "ssl_insecure" => self.ssl_insecure = boolean()?,
            "upstream_cert" => self.upstream_cert = boolean()?,
            "store_streamed_bodies" => self.store_streamed_bodies = boolean()?,
            "websocket" => self.websocket = boolean()?,
            "rawtcp" => self.rawtcp = boolean()?,
            "show_ignored_hosts" => self.show_ignored_hosts = boolean()?,
            "http2" => self.http2 = boolean()?,
            "body_size_limit" => self.body_size_limit = optional_size(name, value)?,
            "stream_large_bodies" => self.stream_large_bodies = optional_size(name, value)?,
            _ => return Err(Error::UnknownOption(name.to_owned())),
        }
        Ok(())
    }

    /// Checks that the options describe something the engine can run.
    pub fn validate(&self) -> Result<(), Error> {
        if self.mode.is_empty() {
            return Err(invalid("mode", "at least one mode is required"));
        }
        match self.mode.iter().find(|mode| mode.as_str() != "regular") {
            Some(mode) => Err(Error::UnsupportedMode(mode.clone())),
            None => Ok(()),
        }
    }
}

/// An empty value means "no limit".
fn optional_size(name: &str, value: &str) -> Result<Option<u64>, Error> {
    if value.is_empty() {
        return Ok(None);
    }
    parse_size(value)
        .map(Some)
        .ok_or_else(|| invalid(name, "not a size"))
}

fn invalid(name: &str, reason: impl Into<String>) -> Error {
    Error::InvalidOption {
        name: name.to_owned(),
        reason: reason.into(),
    }
}

/// Parses a size such as `1024`, `10k` or `3m` (binary units `b`, `k`, `m`, `g`, `t`), like
/// mitmproxy `utils/human.py` `parse_size`.
pub fn parse_size(text: &str) -> Option<u64> {
    if let Ok(bytes) = text.parse() {
        return Some(bytes);
    }
    let (number, unit) = text.split_at(text.len().checked_sub(1)?);
    let shift = match unit {
        "b" => 0,
        "k" => 10,
        "m" => 20,
        "g" => 30,
        "t" => 40,
        _ => return None,
    };
    number.parse::<u64>().ok()?.checked_mul(1 << shift)
}

fn parse_bool(text: &str) -> Option<bool> {
    match text.to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_use_binary_units() {
        assert_eq!(parse_size("1024"), Some(1024));
        assert_eq!(parse_size("3k"), Some(3 * 1024));
        assert_eq!(parse_size("2m"), Some(2 * 1024 * 1024));
        assert_eq!(parse_size("1x"), None);
        assert_eq!(parse_size(""), None);
        assert_eq!(parse_size("99999999999t"), None);
    }

    #[test]
    fn set_updates_known_options() {
        let mut options = Options::default();
        options.set("listen_port", &["9090"]).unwrap();
        options.set("body_size_limit", &["1m"]).unwrap();
        options.set("stream_large_bodies", &["10k"]).unwrap();
        options.set("validate_inbound_headers", &["false"]).unwrap();
        options.set("ssl_insecure", &["true"]).unwrap();
        options.set("websocket", &["false"]).unwrap();
        assert!(!options.websocket);
        assert_eq!(options.listen_port, 9090);
        assert_eq!(options.body_size_limit, Some(1024 * 1024));
        assert_eq!(options.stream_large_bodies, Some(10 * 1024));
        assert!(!options.validate_inbound_headers);
        assert!(options.ssl_insecure);
    }

    #[test]
    fn list_options_take_every_value() {
        let mut options = Options::default();
        options.set("ignore_hosts", &["a", "b"]).unwrap();
        assert_eq!(options.ignore_hosts, ["a", "b"]);
    }

    #[test]
    fn set_rejects_unknown_and_invalid_values() {
        let mut options = Options::default();
        assert!(matches!(
            options.set("nope", &["1"]),
            Err(Error::UnknownOption(_))
        ));
        for (name, values) in [
            ("listen_port", &["70000"][..]),
            ("ssl_insecure", &["a", "b"]),
        ] {
            assert!(matches!(
                options.set(name, values),
                Err(Error::InvalidOption { .. })
            ));
        }
    }

    #[test]
    fn only_regular_mode_is_supported() {
        assert!(Options::default().validate().is_ok());
        let options = Options {
            mode: vec!["socks5".to_owned()],
            ..Options::default()
        };
        assert!(matches!(options.validate(), Err(Error::UnsupportedMode(_))));
    }
}
