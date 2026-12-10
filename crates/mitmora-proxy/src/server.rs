//! Listening socket, accept loop and connection tasks.
//!
//! Plays the role of mitmproxy `addons/proxyserver.py` + `proxy/mode_servers.py` for the
//! regular mode.

use std::net::SocketAddr;
use std::sync::{Arc, PoisonError, RwLock};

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
use crate::mode::ModeSpec;
use crate::options::Options;
use crate::tls::TlsSettings;

/// Shared, read-only state of all connection tasks.
#[derive(Debug)]
pub(crate) struct Context {
    pub(crate) options: Options,
    pub(crate) addons: AddonChain,
    pub(crate) hosts: RwLock<HostFilter>,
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
            hosts: RwLock::new(HostFilter::new(&options)?),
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

    /// Compiles and applies updated `ignore_hosts`, `allow_hosts` and `tcp_hosts` patterns
    /// immediately for subsequent connections (e.g. one-click ignore on TLS failure, FR-TLS-006).
    pub fn update_host_filters(&self, options: &Options) -> Result<(), Error> {
        let compiled = HostFilter::new(options)?;
        let mut guard = self
            .context
            .hosts
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        *guard = compiled;
        Ok(())
    }

    /// The handle for resuming and killing intercepted flows.
    pub fn flow_control(&self) -> &crate::FlowControl {
        self.context.addons.flow_control()
    }

    /// Starts a server for each mode of the `mode` option. Fails, stopping the servers
    /// already started, if one cannot start.
    pub async fn start(&self) -> Result<RunningProxy, Error> {
        let mut servers = Vec::new();
        for spec in self.context.options.modes()? {
            match self.start_mode(spec).await {
                Ok(server) => servers.push(server),
                Err(error) => {
                    for server in servers {
                        server.shutdown().await;
                    }
                    return Err(error);
                }
            }
        }
        Ok(RunningProxy { servers })
    }

    /// Starts a server for one mode, listening where the specification (or else the options)
    /// says, and accepts connections in a background task until it is shut down.
    pub async fn start_mode(&self, spec: ModeSpec) -> Result<RunningServer, Error> {
        if matches!(
            spec.mode(),
            crate::Mode::WireGuard(_) | crate::Mode::Local(_)
        ) || spec.mode().is_datagram_reverse()
        {
            return Err(Error::UnsupportedMode(spec.to_string()));
        }
        let Some((host, port)) = self.context.options.listen_address(&spec) else {
            return Err(Error::UnsupportedMode(spec.to_string()));
        };
        // An empty host listens on all (IPv4) interfaces, like mitmproxy's default.
        let host = if host.is_empty() { "0.0.0.0" } else { &host };
        let address = mitmora_model::authority::host_port(b"", host, port);
        let resolve = |source| Error::Resolve {
            address: address.clone(),
            source,
        };
        let socket_addr = lookup_host((host, port))
            .await
            .map_err(resolve)?
            .next()
            .ok_or_else(|| resolve(std::io::ErrorKind::NotFound.into()))?;
        let bind = |source| Error::Bind {
            address: socket_addr,
            source,
        };
        let listener = TcpListener::bind(socket_addr).await.map_err(bind)?;
        let local_addr = listener.local_addr().map_err(bind)?;
        let (shutdown, shutdown_rx) = watch::channel(false);
        let accepting = accept_loop(self.clone(), Arc::new(spec.clone()), listener, shutdown_rx);
        let task = tokio::spawn(accepting);
        tracing::info!(%local_addr, mode = %spec, "proxy server listening");
        Ok(RunningServer {
            spec,
            local_addr,
            shutdown,
            task,
        })
    }

    /// Serves one already-accepted client connection until it closes.
    ///
    /// `spec` is the mode it is served in. Used by the accept loop and by other connection
    /// sources (e.g. packet capture).
    pub async fn serve_connection<S>(
        &self,
        spec: Arc<ModeSpec>,
        stream: S,
        peername: SocketAddr,
        sockname: SocketAddr,
    ) where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        self.serve_stream(
            spec,
            stream,
            ClientConn::new(peername, sockname, now()),
            None,
        )
        .await;
    }

    /// Serves a transparently captured TCP connection to its original destination.
    pub async fn serve_captured<S>(
        &self,
        spec: Arc<ModeSpec>,
        stream: S,
        peername: SocketAddr,
        destination: SocketAddr,
        process: Option<mitmora_model::ProcessInfo>,
    ) where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let mut client = ClientConn::new(peername, destination, now());
        client.process = process;
        self.serve_stream(spec, stream, client, Some(destination))
            .await;
    }

    async fn serve_stream<S>(
        &self,
        spec: Arc<ModeSpec>,
        stream: S,
        client: ClientConn,
        destination: Option<SocketAddr>,
    ) where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let addons = &self.context.addons;
        addons.client_connected(&client).await;
        let mut client = Session::new(Arc::clone(&self.context), spec, Box::new(stream), client)
            .run(destination)
            .await;
        client.timestamp_end = Some(now());
        addons.client_disconnected(&client).await;
    }
}

/// The servers started for the `mode` option.
#[derive(Debug)]
pub struct RunningProxy {
    servers: Vec<RunningServer>,
}

impl RunningProxy {
    /// The address the first server is listening on (useful when its port was 0).
    pub fn local_addr(&self) -> SocketAddr {
        // `Options::validate` requires a mode and `start` fails unless every mode started.
        self.servers.first().map_or(
            SocketAddr::from(([0, 0, 0, 0], 0)),
            RunningServer::local_addr,
        )
    }

    /// The running servers, in the order of the `mode` option.
    pub fn servers(&self) -> &[RunningServer] {
        &self.servers
    }

    /// Shuts every server down (see [`RunningServer::shutdown`]).
    pub async fn shutdown(self) {
        for server in self.servers {
            server.shutdown().await;
        }
    }
}

/// A server running one proxy mode. Dropping it without [`RunningServer::shutdown`] leaves it
/// running until the tokio runtime shuts down.
#[derive(Debug)]
pub struct RunningServer {
    spec: ModeSpec,
    local_addr: SocketAddr,
    shutdown: watch::Sender<bool>,
    task: JoinHandle<()>,
}

impl RunningServer {
    /// The mode the server runs.
    pub fn spec(&self) -> &ModeSpec {
        &self.spec
    }

    /// The address the server is listening on.
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Stops accepting connections, closes the server's client connections and waits for that.
    pub async fn shutdown(self) {
        // The receiver lives in the accept task; if it is gone, the task already ended.
        let _ = self.shutdown.send(true);
        if let Err(error) = self.task.await {
            tracing::warn!(%error, "proxy accept task failed");
        }
    }
}

async fn accept_loop(
    proxy: Proxy,
    spec: Arc<ModeSpec>,
    listener: TcpListener,
    mut shutdown: watch::Receiver<bool>,
) {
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
                    let (proxy, spec) = (proxy.clone(), Arc::clone(&spec));
                    connections.spawn(async move {
                        proxy.serve_connection(spec, stream, peername, sockname).await;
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
