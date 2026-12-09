//! Moving message bodies from one connection to the other: buffered whole, or streamed once
//! they are larger than `stream_large_bodies` (FR-PROTO-008).
//!
//! Behaviour ported from mitmproxy `proxy/layers/http/__init__.py` (`check_body_size`, v12.2.3,
//! MIT): the decision is made from `Content-Length` before reading, or as soon as the bytes read
//! so far exceed the threshold. `body_size_limit` is checked first and applies only to what is
//! buffered. A streamed body is forwarded in the framing it arrived in; the flow keeps its first
//! bytes (all of it with `store_streamed_bodies`).

use std::io;

use bytes::{Bytes, BytesMut};
use mitmora_model::{Body, Headers};
use mitmora_proto::http1::{BodyDecoder, BodyEvent, BodySize, encode_chunk, encode_last_chunk};

use super::wire::{Conn, ReadError};
use crate::options::Options;
use crate::stream::BoxStream;

/// How much of a streamed body the flow keeps unless `store_streamed_bodies` is set.
const STREAMED_PREFIX: usize = 64 * 1024;

/// Size limits for bodies, from the options.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BodyLimits {
    /// Stream bodies larger than this (`stream_large_bodies`).
    stream_above: Option<u64>,
    /// Refuse buffered bodies larger than this (`body_size_limit`).
    max: Option<u64>,
    /// How many bytes of a streamed body to keep; `None` keeps everything.
    keep_streamed: Option<usize>,
}

impl BodyLimits {
    pub(crate) fn new(options: &Options) -> Self {
        Self {
            stream_above: options.stream_large_bodies,
            max: options.body_size_limit,
            keep_streamed: (!options.store_streamed_bodies).then_some(STREAMED_PREFIX),
        }
    }
}

/// A body read from a connection.
pub(crate) enum Received {
    /// The whole body.
    Complete {
        body: Bytes,
        trailers: Option<Headers>,
    },
    /// The body is to be streamed; the rest of it is still on the connection.
    Streaming(PendingBody),
}

/// The part of a body still to be relayed.
pub(crate) struct PendingBody {
    decoder: BodyDecoder,
    size: BodySize,
    /// Bytes read before the decision to stream.
    read: Bytes,
}

/// A relayed body, as the flow records it.
pub(crate) struct Relayed {
    pub(crate) body: Body,
    pub(crate) trailers: Option<Headers>,
}

/// Why relaying a body failed.
pub(crate) enum RelayError {
    /// Reading from the sending side failed.
    Read(ReadError),
    /// Writing to the receiving side failed.
    Write(io::Error),
}

/// Reads a body framed as `size`, buffering it unless `stream` is set or it is larger than the
/// streaming threshold.
pub(crate) async fn receive(
    conn: &mut Conn<BoxStream>,
    size: BodySize,
    stream: bool,
    limits: BodyLimits,
) -> Result<Received, ReadError> {
    let exceeds = |limit: Option<u64>, length: u64| limit.is_some_and(|limit| length > limit);
    if let BodySize::Known(length) = size
        && exceeds(limits.max, length)
    {
        return Err(ReadError::TooLarge);
    }
    let mut decoder = BodyDecoder::new(size);
    let known_large =
        matches!(size, BodySize::Known(length) if exceeds(limits.stream_above, length));
    if stream || known_large {
        return Ok(Received::Streaming(PendingBody {
            decoder,
            size,
            read: Bytes::new(),
        }));
    }
    let mut body = BytesMut::new();
    loop {
        match conn.next_body_event(&mut decoder).await? {
            BodyEvent::Data(data) => {
                body.extend_from_slice(&data);
                let length = body.len() as u64;
                if exceeds(limits.max, length) {
                    return Err(ReadError::TooLarge);
                }
                if exceeds(limits.stream_above, length) {
                    let read = body.freeze();
                    return Ok(Received::Streaming(PendingBody {
                        decoder,
                        size,
                        read,
                    }));
                }
            }
            BodyEvent::End { trailers } => {
                return Ok(Received::Complete {
                    body: body.freeze(),
                    trailers,
                });
            }
        }
    }
}

impl PendingBody {
    /// Forwards the rest of the body from `from` to `to` in its original framing (the head
    /// sent to `to` announced it) and flushes after every piece.
    pub(crate) async fn relay(
        mut self,
        from: &mut Conn<BoxStream>,
        to: &mut Conn<BoxStream>,
        limits: BodyLimits,
    ) -> Result<Relayed, RelayError> {
        let mut kept = Kept::new(limits.keep_streamed);
        let mut piece = std::mem::take(&mut self.read);
        let trailers = loop {
            if !piece.is_empty() {
                kept.push(&piece);
                write_data(to, self.size, &piece)
                    .await
                    .map_err(RelayError::Write)?;
                to.flush().await.map_err(RelayError::Write)?;
            }
            match from.next_body_event(&mut self.decoder).await {
                Ok(BodyEvent::Data(data)) => piece = data,
                Ok(BodyEvent::End { trailers }) => break trailers,
                Err(error) => return Err(RelayError::Read(error)),
            }
        };
        let finished = async {
            write_end(to, self.size, trailers.as_ref()).await?;
            to.flush().await
        };
        finished.await.map_err(RelayError::Write)?;
        Ok(Relayed {
            body: kept.into_body(),
            trailers,
        })
    }
}

/// The beginning of a streamed body, up to a limit.
struct Kept {
    bytes: BytesMut,
    limit: Option<usize>,
    size: u64,
}

impl Kept {
    fn new(limit: Option<usize>) -> Self {
        Self {
            bytes: BytesMut::new(),
            limit,
            size: 0,
        }
    }

    fn push(&mut self, data: &[u8]) {
        self.size += data.len() as u64;
        let room = self
            .limit
            .map_or(data.len(), |limit| limit.saturating_sub(self.bytes.len()));
        self.bytes.extend_from_slice(&data[..room.min(data.len())]);
    }

    fn into_body(self) -> Body {
        let prefix = self.bytes.freeze();
        if prefix.len() as u64 == self.size {
            Body::from(prefix)
        } else {
            Body::Truncated {
                prefix,
                size: self.size,
            }
        }
    }
}

/// Writes a whole body in the framing given by `size` (not flushed).
///
/// `Known(0)` writes nothing even if `body` is non-empty: responses to HEAD, 1xx, 204 and 304
/// never carry a body. Other `Known` sizes and `UntilEof` write the body as is.
pub(crate) async fn write_body(
    conn: &mut Conn<BoxStream>,
    size: BodySize,
    body: &[u8],
    trailers: Option<&Headers>,
) -> io::Result<()> {
    if size == BodySize::Known(0) {
        return Ok(());
    }
    write_data(conn, size, body).await?;
    write_end(conn, size, trailers).await
}

async fn write_data(conn: &mut Conn<BoxStream>, size: BodySize, data: &[u8]) -> io::Result<()> {
    match size {
        BodySize::Chunked => {
            let mut chunk = Vec::with_capacity(data.len() + 16);
            encode_chunk(data, &mut chunk);
            conn.write(&chunk).await
        }
        BodySize::Known(_) | BodySize::UntilEof => conn.write(data).await,
    }
}

async fn write_end(
    conn: &mut Conn<BoxStream>,
    size: BodySize,
    trailers: Option<&Headers>,
) -> io::Result<()> {
    if size != BodySize::Chunked {
        return Ok(());
    }
    let mut last = Vec::new();
    encode_last_chunk(trailers, &mut last);
    conn.write(&last).await
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt, duplex};

    use super::*;

    fn limits(stream_above: Option<u64>, max: Option<u64>) -> BodyLimits {
        BodyLimits {
            stream_above,
            max,
            keep_streamed: Some(4),
        }
    }

    fn conn_with(data: &'static [u8]) -> Conn<BoxStream> {
        let (client, mut server) = duplex(1024);
        tokio::spawn(async move { server.write_all(data).await });
        Conn::new(Box::new(client))
    }

    #[tokio::test]
    async fn small_bodies_are_buffered() {
        let mut conn = conn_with(b"5\r\nhello\r\n0\r\nX-T: 1\r\n\r\n");
        let received = receive(&mut conn, BodySize::Chunked, false, limits(Some(10), None));
        let Ok(Received::Complete { body, trailers }) = received.await else {
            panic!("expected a complete body");
        };
        assert_eq!(&body[..], b"hello");
        assert!(trailers.is_some());
    }

    #[tokio::test]
    async fn body_size_limit_is_enforced_before_streaming() {
        let mut conn = conn_with(b"5\r\nhello\r\n0\r\n\r\n");
        let chunked = receive(&mut conn, BodySize::Chunked, false, limits(None, Some(4)));
        assert!(matches!(chunked.await, Err(ReadError::TooLarge)));
        let mut conn = conn_with(b"");
        let known = receive(
            &mut conn,
            BodySize::Known(10),
            true,
            limits(Some(1), Some(4)),
        );
        assert!(matches!(known.await, Err(ReadError::TooLarge)));
    }

    #[tokio::test]
    async fn bodies_above_the_threshold_are_relayed_in_their_framing() {
        let mut from = conn_with(b"3\r\nabc\r\n3\r\ndef\r\n0\r\n\r\n");
        let (to, mut peer) = duplex(1024);
        let mut to: Conn<BoxStream> = Conn::new(Box::new(to));
        let limits = limits(Some(2), None);

        let Ok(Received::Streaming(pending)) =
            receive(&mut from, BodySize::Chunked, false, limits).await
        else {
            panic!("expected streaming");
        };
        let relayed = pending
            .relay(&mut from, &mut to, limits)
            .await
            .ok()
            .unwrap();
        drop(to);

        let mut forwarded = Vec::new();
        peer.read_to_end(&mut forwarded).await.unwrap();
        assert_eq!(forwarded, b"3\r\nabc\r\n3\r\ndef\r\n0\r\n\r\n");
        let prefix = Bytes::from_static(b"abcd");
        assert_eq!(relayed.body, Body::Truncated { prefix, size: 6 });
    }

    #[tokio::test]
    async fn known_large_bodies_stream_without_reading() {
        let mut conn = conn_with(b"0123456789");
        let received = receive(&mut conn, BodySize::Known(10), false, limits(Some(5), None));
        assert!(matches!(received.await, Ok(Received::Streaming(_))));
        assert!(conn.buf.is_empty());
    }
}
