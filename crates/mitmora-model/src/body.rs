//! Message bodies.

use bytes::Bytes;

/// A raw (still content-encoded) HTTP message body.
///
/// Decoding (`Content-Encoding`) happens on demand in the view layer. Variants for spilled and
/// truncated bodies are added with large-body streaming (milestone M3).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Body {
    /// No body bytes.
    #[default]
    Empty,
    /// The complete body, held in memory.
    Bytes(Bytes),
}

impl Body {
    /// Length in bytes.
    pub fn len(&self) -> usize {
        self.as_bytes().len()
    }

    /// Whether the body has no bytes.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The body bytes.
    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Body::Empty => &[],
            Body::Bytes(bytes) => bytes,
        }
    }

    /// The body as a cheaply cloneable [`Bytes`].
    pub fn to_bytes(&self) -> Bytes {
        match self {
            Body::Empty => Bytes::new(),
            Body::Bytes(bytes) => bytes.clone(),
        }
    }
}

impl From<Bytes> for Body {
    fn from(bytes: Bytes) -> Self {
        if bytes.is_empty() {
            Body::Empty
        } else {
            Body::Bytes(bytes)
        }
    }
}

impl From<Vec<u8>> for Body {
    fn from(bytes: Vec<u8>) -> Self {
        Bytes::from(bytes).into()
    }
}

impl From<&'static [u8]> for Body {
    fn from(bytes: &'static [u8]) -> Self {
        Bytes::from_static(bytes).into()
    }
}

impl From<&'static str> for Body {
    fn from(text: &'static str) -> Self {
        Bytes::from_static(text.as_bytes()).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_input_normalises_to_empty_variant() {
        assert_eq!(Body::from(Vec::new()), Body::Empty);
        assert_eq!(Body::from("abc").len(), 3);
    }
}
