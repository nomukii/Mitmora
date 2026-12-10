//! Listening socket, accept loop and connection tasks.
//!
//! Plays the role of mitmproxy `addons/proxyserver.py` + `proxy/mode_servers.py` for the
//! regular mode.

use std::net::SocketAddr;
use std::sync::Arc;

use mitmora_model::ClientConn;
use mitmora_proto::http2::ALPN_H2;
use mitmora_tls::{CertStore, UpstreamTls};
use rustls::ClientConfig;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::{TcpListener, lookup_host};
use tokio::sync::watch;
use tokio::task::{JoinHandle, JoinSet};

use crate::clock::now;
use crate::error::Error;
use crate::hooks::AddonChain;
use crate::http1::{HTTP_1_1, Session};
use crate::ignore::HostFilter;
use crate::options::Options;
use crate::tls::TlsSettings;

/// Shared, read-only state of all connection tasks.
#[derive(Debug)]
pub(crate) struct Context {
    pub(crate) options: Options,
    pub(crate) addons: AddonChain,
    pub(crate) hosts: HostFilter,
    pub(crate) certificates: Arc<CertStore>,
    /// TLS settings for connections to servers.
    pub(crate) upstream_tls: UpstreamConfigs,
}

/// TLS settings for connections to servers, by the protocols offered with ALPN.
#[derive(Debug)]
pub(crate) struct UpstreamConfigs {
    http1: Arc<ClientConfig>,
    http2: Arc<ClientConfig>,
}

impl UpstreamConfigs {
    /// Offers `h2` and `http/1.1` if `http2` is set, `http/1.1` alone otherwise.
    pub(crate) fn offering(&self, http2: bool) -> Arc<ClientConfig> {
        Arc::clone(if http2 { &self.http2 } else { &self.http1 })
    }
}

/// The proxy engine: options plus addons. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Proxy {
    pub(crate) context: Arc<Context>,
}

impl Proxy {
    /// Creates an engine. Fails if the options cannot be run.
    pub fn new(options: Options, addons: AddonChain, tls: TlsSettings) -> Result<Self, Error> {
        options.validate()?;
        let upstream_tls = if options.ssl_insecure {
            UpstreamTls::insecure()
        } else {
            UpstreamTls::verified(tls.trusted_roots)
        }?;
        let upstream_tls = UpstreamConfigs {
            http1: upstream_tls.client_config(vec![HTTP_1_1.to_vec()]),
            http2: upstream_tls.client_config(vec![ALPN_H2.to_vec(), HTTP_1_1.to_vec()]),
        };
        let context = Context {
            hosts: HostFilter::new(&options)?,
            options,
            addons,
            certificates: tls.certificates,
            upstream_tls,
        };
        Ok(Self {
            context: Arc::new(context),
        })
    }

    /// The options the engine was created with.
    pub fn options(&self) -> &Options {
        &self.context.options
    }

    /// The handle for resuming and killing intercepted flows.
    pub fn flow_control(&self) -> &crate::FlowControl {
        self.context.addons.flow_control()
    }

    /// Binds `listen_host:listen_port` and starts accepting connections in a background task.
    pub async fn start(&self) -> Result<RunningProxy, Error> {
        let options = &self.context.options;
        let address = format!("{}:{}", options.listen_host, options.listen_port);
        let resolve = |source| Error::Resolve {
            address: address.clone(),
            source,
        };
        let socket_addr = lookup_host(address.as_str())
            .await
            .map_err(resolve)?
            .next()
            .ok_or_else(|| resolve(std::io::ErrorKind::NotFound.into()))?;
        let listener = TcpListener::bind(socket_addr)
            .await
            .map_err(|source| Error::Bind {
                address: socket_addr,
                source,
            })?;
        let local_addr = listener.local_addr().map_err(|source| Error::Bind {
            address: socket_addr,
            source,
        })?;
        let (shutdown, shutdown_rx) = watch::channel(false);
        let task = tokio::spawn(accept_loop(self.clone(), listener, shutdown_rx));
        tracing::info!(%local_addr, "HTTP(S) proxy listening");
        Ok(RunningProxy {
            local_addr,
            shutdown,
            task,
        })
    }

    /// Serves one already-accepted client connection until it closes.
    ///
    /// Used by the accept loop and by other connection sources (e.g. packet capture).
    pub async fn serve_connection<S>(&self, stream: S, peername: SocketAddr, sockname: SocketAddr)
    where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let addons = &self.context.addons;
        let client = ClientConn::new(peername, sockname, now());
        addons.client_connected(&client).await;
        let mut client = Session::new(Arc::clone(&self.context), Box::new(stream), client)
            .run()
            .await;
        client.timestamp_end = Some(now());
        addons.client_disconnected(&client).await;
    }
}

/// A started proxy server. Dropping it without [`RunningProxy::shutdown`] leaves the server
/// running until the runtime shuts down.
#[derive(Debug)]
pub struct RunningProxy {
    local_addr: SocketAddr,
    shutdown: watch::Sender<bool>,
    task: JoinHandle<()>,
}

impl RunningProxy {
    /// The address the server is listening on (useful when `listen_port` was 0).
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Stops accepting connections, closes all client connections and waits for that.
    pub async fn shutdown(self) {
        // The receiver lives in the accept task; if it is gone, the task already ended.
        let _ = self.shutdown.send(true);
        if let Err(error) = self.task.await {
            tracing::warn!(%error, "proxy accept task failed");
        }
    }
}

async fn accept_loop(proxy: Proxy, listener: TcpListener, mut shutdown: watch::Receiver<bool>) {
    let mut connections = JoinSet::new();
    loop {
        tokio::select! {
            _ = shutdown.changed() => break,
            Some(_) = connections.join_next(), if !connections.is_empty() => {}
            accepted = listener.accept() => match accepted {
                Ok((stream, peername)) => {
                    let sockname = stream.local_addr().unwrap_or(peername);
                    if let Err(error) = stream.set_nodelay(true) {
                        tracing::debug!(%error, "cannot disable Nagle's algorithm");
                    }
                    let proxy = proxy.clone();
                    connections.spawn(async move {
                        proxy.serve_connection(stream, peername, sockname).await;
                    });
                }
                Err(error) => {
                    // Typically a per-connection error (reset before accept) or fd exhaustion;
                    // back off briefly so the latter does not spin.
                    tracing::warn!(%error, "accept failed");
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                }
            },
        }
    }
    connections.shutdown().await;
}
