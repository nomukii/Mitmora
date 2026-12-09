//! Buffered reading of HTTP/1 messages from an async stream, using the sans-IO codecs.

use std::io;

use bytes::{Bytes, BytesMut};
use mitmora_model::Headers;
use mitmora_proto::http1::{
    BodyDecoder, BodyEvent, BodySize, DEFAULT_MAX_HEAD_SIZE, HeadScan, encode_last_chunk, scan_head,
};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::stream::{BoxStream, Prefixed};

const READ_CHUNK: usize = 16 * 1024;

/// Why reading a message failed.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ReadError {
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("{0}")]
    Protocol(#[from] mitmora_proto::Error),
    #[error("connection closed in the middle of a message")]
    Closed,
    #[error("body exceeds the body_size_limit option")]
    TooLarge,
}

/// A stream plus the bytes read from it but not consumed yet.
#[derive(Debug)]
pub(crate) struct Conn<S> {
    pub(crate) stream: S,
    pub(crate) buf: BytesMut,
}

impl<S: AsyncRead + AsyncWrite + Unpin> Conn<S> {
    pub(crate) fn new(stream: S) -> Self {
        Self {
            stream,
            buf: BytesMut::new(),
        }
    }

    /// The stream and the bytes read from it but not consumed.
    pub(crate) fn into_parts(self) -> (S, Bytes) {
        (self.stream, self.buf.freeze())
    }

    /// Reads more bytes into the buffer; `false` on end of stream.
    pub(crate) async fn fill(&mut self) -> io::Result<bool> {
        self.buf.reserve(READ_CHUNK);
        Ok(self.stream.read_buf(&mut self.buf).await? > 0)
    }

    /// Reads the next message head (start line, headers, empty line).
    ///
    /// Returns `None` if the peer closed the connection between messages.
    pub(crate) async fn read_head(&mut self) -> Result<Option<Bytes>, ReadError> {
        loop {
            if let HeadScan::Complete { start, end } = scan_head(&self.buf, DEFAULT_MAX_HEAD_SIZE)?
            {
                return Ok(Some(self.buf.split_to(end).freeze().slice(start..)));
            }
            if !self.fill().await? {
                let only_newlines = self.buf.iter().all(|b| matches!(b, b'\r' | b'\n'));
                return if only_newlines {
                    Ok(None)
                } else {
                    Err(ReadError::Closed)
                };
            }
        }
    }

    /// Reads a complete body framed as `size`, enforcing `limit`.
    pub(crate) async fn read_body(
        &mut self,
        size: BodySize,
        limit: Option<u64>,
    ) -> Result<(Bytes, Option<Headers>), ReadError> {
        if let (BodySize::Known(length), Some(limit)) = (size, limit)
            && length > limit
        {
            return Err(ReadError::TooLarge);
        }
        let mut decoder = BodyDecoder::new(size);
        let mut body = BytesMut::new();
        loop {
            while let Some(event) = decoder.decode(&mut self.buf)? {
                match event {
                    BodyEvent::Data(data) => {
                        let total = (body.len() + data.len()) as u64;
                        if limit.is_some_and(|limit| total > limit) {
                            return Err(ReadError::TooLarge);
                        }
                        body.extend_from_slice(&data);
                    }
                    BodyEvent::End { trailers } => return Ok((body.freeze(), trailers)),
                }
            }
            if !self.fill().await? {
                return match decoder.finish_eof()? {
                    Some(BodyEvent::End { trailers }) => Ok((body.freeze(), trailers)),
                    _ => Err(ReadError::Closed),
                };
            }
        }
    }

    /// Writes all of `data` (not flushed).
    pub(crate) async fn write(&mut self, data: &[u8]) -> io::Result<()> {
        self.stream.write_all(data).await
    }

    /// Flushes buffered writes.
    pub(crate) async fn flush(&mut self) -> io::Result<()> {
        self.stream.flush().await
    }
}

impl Conn<BoxStream> {
    /// Takes the stream out, with the unread bytes in front of it, e.g. to wrap it in TLS.
    /// The connection is left closed until a new stream is put in.
    pub(crate) fn take(&mut self) -> Prefixed<BoxStream> {
        let stream = std::mem::replace(&mut self.stream, Box::new(tokio::io::empty()));
        Prefixed::new(self.buf.split().freeze(), stream)
    }
}

/// Writes a message body in the framing given by `size` (not flushed).
///
/// `Known(0)` writes nothing even if `body` is non-empty: responses to HEAD, 1xx, 204 and 304
/// never carry a body. Other `Known` sizes and `UntilEof` write the body as is.
pub(crate) async fn write_body<S: AsyncRead + AsyncWrite + Unpin>(
    conn: &mut Conn<S>,
    size: BodySize,
    body: &[u8],
    trailers: Option<&Headers>,
) -> io::Result<()> {
    match size {
        BodySize::Known(0) => Ok(()),
        BodySize::Chunked => {
            if !body.is_empty() {
                conn.write(format!("{:x}\r\n", body.len()).as_bytes())
                    .await?;
                conn.write(body).await?;
                conn.write(b"\r\n").await?;
            }
            let mut last = Vec::new();
            encode_last_chunk(trailers, &mut last);
            conn.write(&last).await
        }
        BodySize::Known(_) | BodySize::UntilEof => conn.write(body).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::duplex;

    #[tokio::test]
    async fn reads_head_then_body_across_partial_writes() {
        let (client, mut server) = duplex(64);
        let writer = tokio::spawn(async move {
            for part in [
                &b"POST / HTTP/1.1\r\nContent-"[..],
                b"Length: 3\r\n\r\nab",
                b"c",
            ] {
                server.write_all(part).await.unwrap();
            }
            server
        });
        let mut conn = Conn::new(client);
        let head = conn.read_head().await.unwrap().unwrap();
        assert!(head.ends_with(b"Length: 3\r\n\r\n"));
        let (body, _) = conn.read_body(BodySize::Known(3), None).await.unwrap();
        assert_eq!(&body[..], b"abc");
        drop(writer.await.unwrap());
        assert!(conn.read_head().await.unwrap().is_none());
    }

    #[tokio::test]
    async fn body_limit_is_enforced() {
        let (client, mut server) = duplex(64);
        server.write_all(b"5\r\nhello\r\n0\r\n\r\n").await.unwrap();
        let mut conn = Conn::new(client);
        let result = conn.read_body(BodySize::Chunked, Some(4)).await;
        assert!(matches!(result, Err(ReadError::TooLarge)));
        let result = Conn::new(duplex(8).0)
            .read_body(BodySize::Known(10), Some(4))
            .await;
        assert!(matches!(result, Err(ReadError::TooLarge)));
    }

    #[tokio::test]
    async fn eof_inside_head_is_an_error() {
        let (client, mut server) = duplex(64);
        server.write_all(b"GET / HT").await.unwrap();
        drop(server);
        assert!(matches!(
            Conn::new(client).read_head().await,
            Err(ReadError::Closed)
        ));
    }
}
