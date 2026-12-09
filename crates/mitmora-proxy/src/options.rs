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
    /// Proxy modes to run. M1 supports `regular` only.
    pub mode: Vec<String>,
    /// Reject requests with headers that could enable request smuggling.
    pub validate_inbound_headers: bool,
    /// Largest request or response body the proxy buffers, in bytes; `None` means unlimited.
    pub body_size_limit: Option<u64>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            listen_host: "127.0.0.1".to_owned(),
            listen_port: 8080,
            mode: vec!["regular".to_owned()],
            validate_inbound_headers: true,
            body_size_limit: None,
        }
    }
}

impl Options {
    /// Sets an option from its textual form, as given by `--set name=value`.
    pub fn set_from_str(&mut self, name: &str, value: &str) -> Result<(), Error> {
        let invalid = |reason: String| Error::InvalidOption {
            name: name.to_owned(),
            reason,
        };
        match name {
            "listen_host" => self.listen_host = value.to_owned(),
            "listen_port" => {
                self.listen_port = value
                    .parse()
                    .map_err(|_| invalid(format!("{value:?} is not a port")))?;
            }
            "mode" => self.mode = vec![value.to_owned()],
            "validate_inbound_headers" => {
                self.validate_inbound_headers = parse_bool(value)
                    .ok_or_else(|| invalid(format!("{value:?} is not a boolean")))?
            }
            "body_size_limit" => {
                self.body_size_limit = if value.is_empty() {
                    None
                } else {
                    Some(
                        parse_size(value)
                            .ok_or_else(|| invalid(format!("invalid size {value:?}")))?,
                    )
                };
            }
            _ => return Err(Error::UnknownOption(name.to_owned())),
        }
        Ok(())
    }

    /// Checks that the options describe something the engine can run.
    pub fn validate(&self) -> Result<(), Error> {
        if self.mode.is_empty() {
            return Err(Error::InvalidOption {
                name: "mode".to_owned(),
                reason: "at least one mode is required".to_owned(),
            });
        }
        match self.mode.iter().find(|mode| mode.as_str() != "regular") {
            Some(mode) => Err(Error::UnsupportedMode(mode.clone())),
            None => Ok(()),
        }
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
    fn set_from_str_updates_known_options() {
        let mut options = Options::default();
        options.set_from_str("listen_port", "9090").unwrap();
        options.set_from_str("body_size_limit", "1m").unwrap();
        options
            .set_from_str("validate_inbound_headers", "false")
            .unwrap();
        assert_eq!(options.listen_port, 9090);
        assert_eq!(options.body_size_limit, Some(1024 * 1024));
        assert!(!options.validate_inbound_headers);
    }

    #[test]
    fn set_from_str_rejects_unknown_and_invalid_values() {
        let mut options = Options::default();
        assert!(matches!(
            options.set_from_str("nope", "1"),
            Err(Error::UnknownOption(_))
        ));
        assert!(matches!(
            options.set_from_str("listen_port", "70000"),
            Err(Error::InvalidOption { .. })
        ));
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
