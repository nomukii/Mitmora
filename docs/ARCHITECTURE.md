# Mitmora 架构文档

> 状态：v0.3 草案（2026-12-09，ADR-0009 原生 egui 界面；ADR-0010 插件系统）。改 crate 边界、公共 trait、依赖方向时必须同步更新本文件。

## 1. 设计原则

1. **单一职责的 crate**：一个 crate 只回答一个问题（“HTTP/1 字节怎么解析”“证书怎么签”），
   可以独立测试、独立理解。
2. **纯逻辑与 IO 分离**：数据模型、编解码、过滤、文件格式不碰网络和文件系统，
   用字节和结构体做输入输出；IO 由上层驱动。这样大部分代码可以用快照测试和 fuzz 覆盖。
3. **依赖倒置**：上层需要的能力（系统代理、证书库、存储、时钟）由使用方定义 trait，
   具体实现由 `apps/` 组装时注入；测试注入假实现。
4. **把不稳定的外部依赖关进笼子**：mitmproxy_rs（git 依赖、无 crates.io 发布）、egui、
   rmcp、Windows API 各自只出现在一个 crate 里，替换时影响面最小。
5. **一个服务层，多个入口**：原生界面、CLI、MCP 都在进程内调用同一个服务层（`mitmora-runtime`）。
   没有 Web 界面和 REST API；对外（给其他 agent）只暴露 MCP（ADR-0009）。
6. **插件扩展**（ADR-0010）。核心定义扩展点，MCP、规则、导出格式、内容视图、语言包和主题
   以内置插件提供。外部资源插件和 JavaScript 插件使用同一套扩展点。

## 2. 参考基线

| 项目 | 版本 | 用途 |
| --- | --- | --- |
| mitmproxy | 12.2.x（MIT；参考源码检出 v12.2.3） | 行为参考：分层代理、TLS 决策、HTTP 状态机、选项、过滤语法、文件格式 |
| mitmproxy_rs | v0.12.16（MIT，workspace `publish = false`，edition 2024，MSRV 1.95） | 直接复用：WireGuard、Windows 本机重定向、smoltcp 用户态网络栈、进程信息 |
| mitmproxy-MCP | 最新版 | MCP 工具集与安全限制参考 |

mitmproxy_rs 的核心 crate 名为 `mitmproxy`，在 crates.io 上只有占位版本 0.0.1，**不能**从
crates.io 引用；必须用 git 依赖并固定到具体 tag 或 commit（见 §7）。它的 `src/` 顶层模块有：
`packet_sources/`、`network/`、`dns.rs`、`processes/`、`windows/`、`ipc/`、`certificates/`、
`intercept_conf.rs`、`messages.rs`、`shutdown.rs`。`mitmproxy-contentviews`（包体美化，
含 protobuf/msgpack/gRPC）同样未发布，复用方式在 M5 评估。

## 3. 仓库布局

```
mitmora/
├─ Cargo.toml                 # workspace：成员、[workspace.dependencies]、[workspace.lints]
├─ rust-toolchain.toml
├─ deny.toml                  # 许可证白名单、安全公告、禁止的依赖、允许的 git 源
├─ .cargo/config.toml         # Windows MSVC 静态 CRT、xtask 别名
├─ crates/
│  ├─ mitmora-model/         # L0 数据模型
│  ├─ mitmora-filter/        # L1 过滤表达式
│  ├─ mitmora-proto/         # L1 协议编解码（HTTP/1、HTTP/2 适配、WebSocket 帧、DNS）
│  ├─ mitmora-tls/           # L1 CA、签发、ClientHello 解析、rustls 配置
│  ├─ mitmora-contentview/   # L1 包体视图
│  ├─ mitmora-formats/       # L1 mitmproxy 流量文件、HAR、cURL 导出
│  ├─ mitmora-plugin-api/    # L1 插件描述文件、扩展点、动作、权限、界面组件 schema（纯数据）
│  ├─ mitmora-proxy/         # L2 代理引擎：模式、连接层、Addon 钩子、选项
│  ├─ mitmora-store/         # L2 流量存储、索引、事件
│  ├─ mitmora-capture/       # L2 包源适配（WireGuard、本机抓包）——唯一依赖 mitmproxy_rs
│  ├─ mitmora-platform/      # L2 操作系统集成（系统代理、证书信任、网卡、提权、单实例）
│  ├─ mitmora-addons/        # L3 引擎级 Addon（拦截、重放、控制台输出…）
│  ├─ mitmora-plugins/       # L3 插件宿主（注册表、扩展点、消息总线、QuickJS 运行时、安装加载）
│  ├─ mitmora-runtime/       # L4 组装与服务层（对外的 Service trait）
│  ├─ mitmora-ui/            # L5 原生界面（egui/eframe）
│  └─ mitmora-mcp/           # L5 MCP 服务器（rmcp），对外唯一接口
├─ apps/
│  ├─ mitmora-cli/           # L6 二进制 `mitmora`
│  └─ mitmora-desktop/       # L6 二进制 `Mitmora`（组装 runtime + 界面 + 托盘）
├─ xtask/                     # cargo xtask：ci、check-layers、dist、bench
├─ tests/                     # 跨 crate 集成测试、fixtures（含 mitmproxy 生成的夹具和生成脚本）
├─ fuzz/                      # cargo-fuzz 目标
└─ docs/
```

## 4. 分层与依赖规则

```
L6  apps/mitmora-cli   apps/mitmora-desktop
        │                      │
L5  mitmora-ui         mitmora-mcp
        └──────────┬───────────┘
L4           mitmora-runtime
     ┌──────────┬──┴───────┬────────────┬─────────────┐
L3  mitmora-addons  mitmora-plugins     │             │
     │                     │            │             │
L2  mitmora-proxy   mitmora-store  mitmora-capture  mitmora-platform
     │
L1  mitmora-proto  mitmora-tls  mitmora-filter  mitmora-contentview  mitmora-formats  mitmora-plugin-api
     └───────────────────────────┬──────────────────────────────────────┘
L0                         mitmora-model
```

规则（`cargo xtask check-layers` 读取 `cargo metadata` 强制执行，规则数据在
`xtask/src/layers/rules.rs`，决策见 ADR-0001）：

- 只能依赖更低层的 crate；同层之间禁止依赖（L1 之间、L2 之间互不依赖）。
  例外需写 ADR 并加入 xtask 白名单。
- `mitmora-platform` 不依赖任何 `mitmora-*` crate（它是纯 OS 适配层）。
- `mitmora-capture` 只依赖 `mitmora-model` 和 mitmproxy_rs，对外暴露与 mitmproxy_rs 无关的类型。
- `mitmora-ui` 与 `mitmora-mcp` 只依赖 `mitmora-runtime` 的公共服务接口和 `mitmora-model`，
  不直接依赖引擎内部 crate。
- 允许的跨层“向上”通信只有两种：下层定义 trait 由上层实现；下层发事件（channel）。
- 外部依赖隔离：`mitmproxy`（mitmproxy_rs）只在 `mitmora-capture`，`egui`/`eframe`/`egui_extras` 只在 `mitmora-ui`，`rmcp` 只在 `mitmora-mcp`，`rquickjs` 只在 `mitmora-plugins`，
  `windows`/`windows-sys`/`winreg` 只在 `mitmora-platform`，`anyhow` 只在 `apps/` 和 `xtask`；
  `mitmora-model` 不依赖 tokio。
- 除 `mitmora-platform`、`mitmora-capture` 外，每个 crate 根文件都有 `#![forbid(unsafe_code)]`。
- 内部依赖在第一次用到时才加入 `Cargo.toml`（新版 cargo 对未使用依赖告警），上面的分层图描述的是
  **允许**的方向，不是必须存在的依赖。

## 5. 各 crate 职责

### L0 `mitmora-model`

所有 crate 共享的数据结构，`serde` 可序列化，无 IO、无 tokio。

- `Flow`（枚举：`Http(HttpFlow)`、`Tcp(TcpFlow)`、`Udp(UdpFlow)`、`Dns(DnsFlow)`）、`FlowId`（UUID）。
- `HttpFlow { id, client_conn, server_conn, request, response: Option, websocket: Option, error, marked, comment, intercepted, is_replay, timestamps, metadata }`
- `Request`/`Response`：`http_version`、`method`、`scheme`、`authority`、`host`、`port`、`path`、
  `status_code`、`reason`、`headers: Headers`、`body: Body`、`trailers`、时间戳。
- `Headers`：`Vec<(Bytes, Bytes)>`，**保留顺序与大小写**，大小写不敏感查询；不使用 `http::HeaderMap`
  作为存储（只在与 hyper/h2 交互的边界转换）。
- `Body`：`Empty | Bytes(Bytes) | Spilled { path, len } | Truncated { prefix, total_len }`，
  原始（编码后）内容；解码由视图层按需进行。
- `ClientConn`/`ServerConn`：地址、TLS 信息（SNI、ALPN、版本、套件、证书链摘要）、
  ClientHello 摘要、时间戳、进程信息（本机模式）。
- `WebSocketMessage`、`TcpMessage`、`UdpMessage`、`DnsMessage`。
- `MessageLog<T>`：WebSocket/TCP 消息的分块日志（每 64 条封成一个 `Arc<[T]>` 块），克隆一条长连接的
  流量快照只复制块指针，避免每条消息都做一次 O(n) 快照；超过保留上限的消息只计数（`Omitted`）。
- 不放行为逻辑（除了纯计算的辅助方法，如 `Request::url()`、`Headers::get_all()`）。

对应 mitmproxy：`flow.py`、`http.py`、`connection.py`、`tcp.py`、`udp.py`、`dns.py`、
`websocket.py`、`coretypes/multidict.py`。

### L1 `mitmora-proto`

协议编解码，**sans-IO**：输入字节、输出事件/字节，不持有 socket。

- `http1`：自己实现的按行请求/响应头解析（ADR-0011）、包体分帧（Content-Length、chunked、读到关闭）、
  组装（按原始头顺序输出）。API：`scan_head` 定位头部 → `parse_request_head`/`parse_response_head`
  → `expected_body_size` → `BodyDecoder::decode(&mut BytesMut) -> Option<BodyEvent>` 增量解码包体。
- `http2`：model 与 `h2` 使用的 `http` 类型之间的转换（伪头、小写头名、去掉 HTTP/2 禁止的连接专用头），
  以及 HTTP/2 请求降级为 HTTP/1.1（`Host`、合并 `Cookie`、补分帧头，ADR-0013）。不依赖 tokio，
  `h2` 连接由 `mitmora-proxy` 驱动。
- `websocket`：帧解析/组装、分片重组、掩码、permessage-deflate。`Reader` 从一端读出完整消息与控制帧，
  `Writer` 为另一端生成帧（未改动的消息沿用原分片大小；对端窗口小于 15 位时改发不压缩消息，
  RFC 7692 允许）。
- `encoding`：gzip/deflate/br/zstd 解码与编码。
- `socks5`：SOCKS5 握手报文（RFC 1928）：问候/方法选择、`CONNECT` 请求（IPv4/IPv6/域名）、应答码，
  错误信息与 mitmproxy 一致；方法协商失败按 RFC 回两字节（mitmproxy 回十字节）。用户名密码认证随
  `proxyauth` 选项再做。
- `dns`：DNS 报文解析（基于 `hickory-proto`），用于 DNS 流量展示。

对应 mitmproxy：`net/http/http1/`、`proxy/layers/http/_http1.py` 的解析部分、`_http2.py` 的帧处理、
`net/encoding.py`、`websocket` 相关、`net/dns/`。

### L1 `mitmora-tls`

- `CertAuthority`：生成/加载 CA（`rcgen` + `rustls-pki-types`），文件格式兼容 mitmproxy；
  `issue(hostnames, ips, upstream_info) -> CertifiedKey`；LRU 缓存。
- `client_hello`：从字节流中**窥视**（peek）并解析 ClientHello（SNI、ALPN、版本、套件），
  不消费数据。
- `config`：构造面向客户端的 `rustls::ServerConfig`（动态证书解析器）和面向上游的
  `rustls::ClientConfig`（系统根证书 + `webpki-roots`，支持 `ssl_insecure`）。
- 不做“是否拦截”的决策（那是引擎的策略），只提供能力。

对应 mitmproxy：`certs.py`、`addons/tlsconfig.py`、`net/tls.py`、`proxy/layers/tls.py` 的解析部分。

### L1 `mitmora-filter`

mitmproxy 过滤表达式：手写递归下降解析为 AST（优先级 `!` > `&` > `|` > 并列，与 mitmproxy 一致），
`Filter::parse(&str)`、`Filter::matches(flow)` / `matches_with(flow, &dyn ContentDecoder)`，`flow` 是
`FlowRef`（`&HttpFlow` 或 `&TcpFlow`）。错误是 `ParseError { offset, column, kind }`，`ErrorKind` 供界面翻译。
包体匹配通过 `ContentDecoder` trait 解码（由上层用 `mitmora-proto::encoding` 实现），不依赖同层的 proto；
溢写到磁盘的包体也经 `ContentDecoder::load` 由上层读取，过滤库本身不做 IO；
一次匹配里解码后的包体和序列化的头部只算一次，且只在用到时才算（mitmproxy 每个 `~b` 都重新解码）。
正则用 Rust `regex`（线性时间，不可信的表达式也卡不住代理），默认不区分大小写，编译大小上限 1 MiB。
与 mitmproxy 的差异（`~h` 里 `$` 能匹配行尾、括号里可以直接放 `~q` 等）写在 crate 文档里；
对照测试的夹具由真实 mitmproxy 生成（`tests/fixtures/mitmproxy/generate_filters.py`）。
对应 mitmproxy：`flowfilter.py`。

### L1 `mitmora-contentview`

`trait ContentView { fn name(); fn should_render(&ContentType, &[u8]) -> Priority; fn render(&[u8]) -> View }`，
内置 JSON、XML/HTML、URL 编码表单、multipart、图片元信息、JavaScript/CSS 美化、protobuf（无 schema 解析）、
msgpack、gRPC、十六进制。输出结构化的“行+高亮片段”，界面负责渲染。
对应 mitmproxy：`contentviews/`、mitmproxy_rs 的 `mitmproxy-contentviews`。

### L1 `mitmora-formats`

- `mitm`：按条读写 mitmproxy 12.x 的 tnetstring 格式（`FLOW_FORMAT_VERSION = 21`），保留原始 HTTP
  包体、头部、WebSocket 消息和连接信息，并转换 TCP、UDP 和 DNS 流量。mitmproxy 的 DNS 记录只存一轮
  请求与响应。包含多轮或无法解析包的 DNS 会话用 UDP 记录保存所有数据报。导入生成历史快照。
  对照夹具由 `tests/fixtures/mitmproxy/generate_mitm.py` 双向验证。
- `har`：HAR 1.2 导入/导出。`to_har(flows, creator, &dyn BodyReader)` / `from_har(bytes) -> HarImport { flows, skipped }`；
  包体解码与读取落盘包体由上层实现 `BodyReader`（本 crate 不做 IO）。与 mitmproxy 的差异见模块文档；
  对照夹具由 `tests/fixtures/mitmproxy/generate_har.py` 用真实 mitmproxy 生成，双向验证。
- `export`：cURL、原始 HTTP、fetch、Python requests。
对应 mitmproxy：`io/io.py`、`io/tnetstring.py`、`io/compat.py`、`io/har.py`、`addons/export.py`。

### L1 `mitmora-plugin-api`

插件系统的纯数据层（ADR-0010）：`plugin.json` 描述文件、扩展点与扩展、动作与动作组、权限、兼容范围、
界面组件 schema、主题令牌、键位；描述文件的解析与校验。无 IO，serde 可序列化。

- `Descriptor::parse(json, Origin)` 一步完成解析和校验，字段私有，拿到 `Descriptor` 就说明它合法。
  格式错误报行列号；规则错误（重复 id、未声明的扩展点、扩展别人的扩展点却没有依赖它、资源插件用了需要代码的扩展点、
  动作组成环等）一次全部列出，并带 JSON 路径。`check_compatibility` 按 `compatibility.apiVersion`（semver 范围）
  判断能否加载，`API_VERSION` 当前为 1.0.0。
- 名称都是校验过的新类型：`PluginId`（点分小写段，`mitmora` 命名空间留给内置插件）、`ExtensionPointName`
  （`<插件 id>.<camelCase>`，插件自定义扩展点必须以自己的 id 开头）、`LocalId`、`ResourcePath`
  （只能是插件内的相对路径，拒绝绝对路径、盘符、反斜杠和 `.`/`..`，防止插件包解压时越界）。
- `CORE_EXTENSION_POINTS` 列出 API v1 的核心扩展点，并标明哪些需要代码。已定型的扩展有类型
  （`FlowHook`：`id`、`hooks`、`match`；`RuleDecl`（`mitmora.rule`，规则包，FR-PLUG-012）：`id`、可选 `match`、
  `type` 为 `mapLocal`/`mapRemote`/`modifyHeaders`/`modifyBody`/`block` 及各自字段，含义同 mitmproxy 对应选项，
  但值是普通 JSON 字符串（没有反斜杠转义），文件是插件内路径）；其余扩展先保留 JSON，等实现它们的里程碑定下格式。
  `match` 过滤表达式的语法由宿主（`mitmora-plugins`）用 `mitmora-filter` 校验。
- `Permissions`：`flows`（none/read/write）、`storage`、`fetch`（主机名或 `*.mitmora.com`）、`clipboard`、
  `notifications`，默认全部拒绝，只有脚本插件可以申请。

### L2 `mitmora-proxy`（代理引擎）

最核心的 crate，tokio 驱动。

- `options`：强类型的 `Options` 结构（选项名兼容 mitmproxy），带默认值、校验、
  `set(name, values)`（与 mitmproxy 一样，列表选项取全部值，其他选项只接受一个值）；
  变更通过 `watch` channel 广播。
- `mode`：`ModeSpec` 解析（与 `mode_specs.py`、`server_spec.py` 一致，错误信息相同）：
  `mode[:data][@[listen_host:]listen_port]`，解析成带类型的 `Mode` 枚举（`Upstream`/`Reverse` 带
  `ServerSpec`）。与 mitmproxy 不同，`local`、`tun` 这类不监听端口的模式不受全局 `listen_port` 影响，
  端口 0 也不参与“同一地址不能起多个服务”的检查。`listen_port` 为空时用各模式默认端口
  （regular 8080、socks5 1080、wireguard 51820）。
- `server`：`Proxy::start()` 为 `mode` 选项里每个模式起一个监听服务（`RunningProxy` 持有全部
  `RunningServer`，任一失败则停掉已启动的）；`Proxy::start_mode(spec)` 单独启动一个，
  `RunningServer::shutdown` 单独停止（FR-MODE-002）。尚未实现的模式在 `Options::validate` 时报
  `UnsupportedMode`。外部包源通过运行时管理，透明 TCP 连接走 `serve_captured`，按原始目标接入协议识别、TLS 和流量记录。
- 上游代理模式（`route`，对应 mitmproxy `_upstream_proxy.py`、`upstream_auth.py`）：每个会话按模式得到
  `Route`（`Direct` 或 `Via(上游代理)`），所有建连点（CONNECT、转发、HTTP/2、TLS 拦截、SOCKS5）都经它。
  TLS 目标和隧道通过上游代理的 `CONNECT` 到达；明文 HTTP 请求以绝对形式发给上游代理，共用一条连接。
  `https://` 上游代理先建 TLS。客户端的 `CONNECT` 会先经上游代理连通再应答（mitmproxy 先回 200），
  上游拒绝时把原因以 502 返回给客户端。`upstream_auth` 的 `Proxy-Authorization` 只加在发往上游代理的
  报文上，不进流量记录（mitmproxy 会写进流量）。客户端重放目前总是直连。
- 反向代理模式（`http1::reverse`，对应 mitmproxy `ReverseProxy`、`_setup_reverse_proxy`）：先连目标，
  按目标 scheme 决定：`http`/`https` 跑 HTTP，`tcp`/`tls` 跑原始 TCP（总是记录）；`https`/`tls` 服务端
  一律 TLS（SNI 用目标主机），客户端是否 TLS 看首字节。请求的 `Host`（HTTP/2 为 `:authority`）改成目标地址
  （mitmproxy 未开 `keep_host_header` 时的行为）。`dns`、`http3`、`quic`、`udp`、`dtls` 通过运行时做
  原始 UDP 转发并记录数据报。`upstream_auth` 在反代下加 `Authorization` 暂不支持。
- SOCKS5 模式（`http1::socks5`）：握手后先连上目标（eager）再应答，之后与 `CONNECT` 隧道走同一套处理
  （TLS 拦截、HTTP 流量、原始 TCP、`ignore_hosts`）；握手本身不产生流量记录。
- `conn`：每个客户端连接一个 tokio 任务，按“层”处理：
  `ModeLayer`（CONNECT/SOCKS/反代目标确定）→ `TlsLayer`（窥视 ClientHello → 调用
  `tls_clienthello` 钩子 → 根据 `ignore_hosts`/`allow_hosts` 决定解密或透传）→
  `NextLayer`（按 ALPN/首字节判定 HTTP/1、HTTP/2、WebSocket、原始 TCP）→ 协议层 →
  对每个请求生成 Flow 并调用钩子。
  层之间通过统一的 `BoxStream`（`AsyncRead + AsyncWrite + Unpin + Send`）传递，测试用
  `tokio::io::duplex`。
- `body`：与协议无关的包体收发（`BodySource`/`BodySink`）：`body_size_limit`、`stream_large_bodies`
  的判断和流式包体只保留前缀，HTTP/1 与 HTTP/2 共用。
- `http1::tunnel`/`http1::intercept`：`CONNECT` 隧道里的协议判定（TLS、HTTP、原始 TCP；请求行或 TLS
  记录头被拆包时会等齐再判断）和 TLS 拦截（握手后按 ALPN 交给 HTTP/2、HTTP/1 或原始 TCP）。
- `tcp`：原始 TCP 中继，两个方向并发转发，只在调用钩子时持锁；每条流量默认只保留前 1 MiB 内容。
- `hooks`：`Addon` trait 和 `AddonChain`（按注册顺序依次调用）。已有钩子：`client_connected`、
  `client_disconnected`、`http_connect`、`tls_clienthello`（可改 `ignore_connection`）、
  `request_headers`、`request`、`response_headers`、`response`、`error`、`websocket_start`、
  `websocket_message`（可改写或丢弃消息）、`websocket_end`、`tcp_start`、`tcp_message`（可改写消息）、
  `tcp_end`、`tcp_error`。HTTP 钩子里 `flow.kill()`（记录 mitmproxy 的 `Connection killed.` 错误）
  会让引擎在钩子返回后停止转发、调用 `error` 钩子并关闭客户端连接（HTTP/2 重置流）。
- 上游连接按请求选择（与 mitmproxy `GetHttpConnection` 一致）：请求仍指向隧道目标时复用隧道连接
  （保留 SNI），被插件改到别处（`Request::set_url`，map remote）时连到新地址；HTTP/2 客户端的
  这类请求各自用一条一次性的 HTTP/1.1 连接。
- `server_conn`：上游连接建立（直连/上游代理/SOCKS），DNS 解析（`hickory-resolver`），超时。
- `control`：拦截挂起机制——插件在 `request`/`response` 钩子里 `flow.intercept()`，整条插件链跑完后
  连接任务等待 `oneshot`；外部通过 `FlowControl`（`AddonChain::flow_control()`/`Proxy::flow_control()`）
  `resume(id, 编辑后的流量)`/`kill`/`resume_all`。连接任务被取消时自动注销。WebSocket/TCP 消息的拦截待做
  （TCP 中继在调用钩子时持锁，需先调整）。
- 引擎对外只暴露：`Proxy::new(options, addons, tls: TlsSettings) -> Proxy`（`TlsSettings` 带
  `CertStore` 和上游根证书，由 runtime 准备，引擎自己不读文件和系统证书库）、`start_mode`、`stop_mode`、
  `flow_control()`、`replay(flow)`、`reconfigure(options)`；不知道存储、界面、平台的存在。
  `reconfigure` 换掉新连接使用的配置快照（含上游 TLS 校验策略），已建立的连接保留接入时的快照，
  已在监听的地址不变。
- 客户端重放（`replay` 模块，对应 mitmproxy `addons/clientplayback.py` 的 `ReplayHandler`）：
  `Proxy::replay(flow)` 把流量作为同一条流量的新一轮（`is_replay = Request`）走
  `request_headers`/`request`/`response_headers`/`response`（失败走 `error`），按请求里的地址连服务器，
  一律以 HTTP/1.1 发送、响应完整缓冲（受 `body_size_limit` 限制）。插件在 `request` 里给出响应时不连服务器。

对应 mitmproxy：`proxy/`（`layer.py`、`layers/*`、`server.py`、`mode_servers.py`、`mode_specs.py`、
`context.py`、`tunnel.py`）、`addons/proxyserver.py`、`addons/next_layer.py`、`options.py`、
`optmanager.py`。

> 关于 sans-IO：mitmproxy 的层是纯 sans-IO 的命令/事件状态机。Rust 版只在 `mitmora-proto`
> 里坚持 sans-IO（解析器可 fuzz、可快照）；连接编排使用 async/await + 可替换的流，
> 用 duplex 流做确定性测试。这比照搬命令/事件模型更符合 Rust 生态（h2、rustls 都是流式 API），
> 详见 ADR-0002。

### L2 `mitmora-store`

- 保存流量快照：`Arc<Flow>` + 二级索引（时间序、主机、状态），容量上限与淘汰（NFR-PERF-006）。
- 包体超过阈值写入数据目录下的会话临时目录，`Body::Spilled` 引用。
- `subscribe() -> broadcast::Receiver<StoreEvent>`（`Added/Updated/Removed/Cleared`）；
  订阅者落后时收到 `Lagged`，自行全量重拉。
- 查询：`list(filter, cursor, limit)`、`get(id)`、`count(filter)`。
- 不依赖引擎：由 runtime 注册的记录插件（实现引擎的 `Addon` trait，排在插件链最后）在各钩子节点
  把快照写入存储（ADR-0006）。
对应 mitmproxy：`addons/view.py`。

### L2 `mitmora-capture`

- 唯一依赖 mitmproxy_rs 的 crate（git 依赖，固定 tag/commit）。
- 将 WireGuard、Windows 重定向和反代 UDP 包源接成 `CapturedConnection { stream, peer, destination, process }`。
  TCP 使用 `AsyncRead + AsyncWrite`，UDP 保留数据报边界。运行时把 TCP 交给代理，把 UDP 与 DNS 写入同一流量存储。
- WireGuard 配置文件读写（兼容 `wireguard.conf`）、客户端配置生成（Endpoint 用绑定地址）。
- 本机抓包按 ADR-0008 解包独立的 Windows 重定向器及 WinDivert 驱动，只为该辅助程序请求提权。
  代理沿用 mitmproxy_rs 的命名管道协议。

### L2 `mitmora-platform`

OS 集成，Windows 实现 + 其他平台的 `Unsupported` 实现，全部以 trait 暴露：

- `SystemProxy`：`get() -> ProxySettings`、`set(&ProxySettings)`、`restore(&Snapshot)`；
  注册表键可配置（测试用 `MITMORA_PROXY_REG_KEY`），设置后调用 `InternetSetOption` 通知刷新。
- `CertTrust`：安装/卸载/检查 CA 于“当前用户 Root”存储。
- `NetInfo`：局域网 IPv4 地址列表与默认路由标记（`GetIpForwardTable`/`GetIpAddrTable`
  或 `GetAdaptersAddresses`）。
- `Elevation`：判断是否管理员、以管理员身份启动子进程。
- `SingleInstance`：命名互斥体 + 激活已有实例。
- 恢复记录：修改系统代理前先把原值和将写入的值写入数据目录 `proxy-restore.json`，正常恢复后删除，
  启动时存在即说明上次异常退出（FR-SYS-002）。写入中途失败时先回滚，回滚成功才删除记录；恢复前核对
  系统当前值仍是 Mitmora 写入的值，被其他程序改过就不覆盖（`RestoreOutcome::ChangedElsewhere`）。
  旧格式（只有原值）的记录仍可恢复。runtime 只在常规/上游代理确实在监听时才写系统代理，
  该监听停止后立即恢复。

### L3 `mitmora-addons`

内置插件，每个插件一个模块，实现 `Addon` trait，只依赖 proxy/model/filter/formats：
`intercept`、`map_local`、`map_remote`、`modify_headers`、`modify_body`、`block_list`、`anticache`、
`anticomp`、`sticky_cookie`、`upstream_auth`、`client_replay`、`server_replay`（P2）、
`console_dump`（CLI 输出）、`save`（写流量文件）、`onboarding`（证书下载页，`mitm.it` 兼容）。
对应 mitmproxy：`addons/` 下同名模块。

已实现 `rules` 模块（FR-RULE-001~006）：`RuleOptions`（`map_local`、`map_remote`、`modify_headers`、
`modify_body`、`block_list`、`anticache`、`anticomp`、`stickycookie`，写法与 mitmproxy 选项相同）
由 `Rules::new` 解析成一个 Addon，按 mitmproxy 的插件顺序执行。与 mitmproxy 的差异都写在模块文档里
（如 `map_remote` 的分组引用在解析时检查、sticky cookie 按 RFC 6265 解析）。

### L3 `mitmora-plugins`

插件宿主（ADR-0010）：

- 注册表：内置插件（Rust，实现 `BuiltinPlugin` trait，由 apps 注册）、资源插件、脚本插件统一管理；
  依赖解析决定加载顺序；启用/禁用/卸载动态生效。
  `PluginHost::builder().bundled(..).disable(..).build()` 解析描述文件、编译 `match` 过滤器、按依赖拓扑排序；
  加载不了的插件记录原因（`LoadFailure`：id 重复、API 不兼容、`match` 无效、缺少依赖、版本不符、依赖被禁用或失败、
  依赖成环——环上每个插件都报告整条环），并传递给依赖它的插件；可选依赖只影响顺序，缺失时指向它扩展点的扩展不生效并给出警告。
  `PluginHost::rules()` 按加载顺序给出已加载插件的规则（`LoadedRule`，过滤器已编译）。
- 流量分发：`FlowHookAddon` 在构建时按阶段分好桶，每个阶段只遍历声明了该阶段的钩子，先用 `match` 过滤再调用；
  过滤器解码包体用 `mitmora-proto::encoding`（上限 16 MiB）。`tlsClienthello` 钩子的 `match` 把连接当作 TCP 流量看
  （`~src`、`~dst`、`~all` 有意义）。
- 扩展点注册与查询：核心 `mitmora.*` 扩展点和插件自定义扩展点。
- 消息总线：主题订阅与发布（流量、选项、模式、插件状态）。
- 流量分发：把所有 `mitmora.flowHook` 扩展按顺序包装成一个 `mitmora-proxy` 的 Addon，按 `match` 预过滤。
  `AddonHandler` 把一个 Addon 包装成流量钩子的实现，内置功能写成 Addon 后即可作为内置插件注册。
- QuickJS 运行时（`rquickjs` 唯一允许出现的地方）：每个脚本插件独立线程、内存与时间上限、权限化 API。
- 插件包（`.mitmora-plugin`）的安装、校验、解压、卸载。

### L4 `mitmora-runtime`

组装层与服务接口：

- `Runtime::build(config, platform: PlatformDeps) -> Runtime`：创建 options、CA、store、addons、
  proxy、capture，把写入 store 的记录插件注册到插件链末尾。
- `Interception`（`Runtime::interception()`）：拦截过滤器与开关（`intercept`/`intercept_active`），
  放行/丢弃被挂起的流量；放行时先把流量的新状态写进 store，界面立即看到。
- `Runtime::replay(id)`：按 mitmproxy 的条件检查（非 HTTP、进行中、被拦截、WebSocket、请求体不完整都拒绝，
  `ReplayError`），立即把流量以“重放中”写进 store，返回一个由调用方运行的 future。多个重放轮流执行
  （公平锁，按开始顺序，等同 mitmproxy 的并发 1），不在运行时里起常驻队列任务。拦截插件不拦截重放的流量。
- 内置插件（`plugins` 模块）：`mitmora.intercept`（拦截）；`mitmora.rules`（规则引擎，描述文件 `plugins/rules.json`），应用选项里的规则，
  再按加载顺序追加各已加载插件的 `mitmora.rule`（不能用的规则记警告后跳过；引用插件文件的规则要等 M6 有插件目录）。
  apps 通过 `RuntimeConfig.plugins` 注册自己的内置插件。插件宿主的流量钩子排在插件链最前面，
  控制台输出和 store 看到的是改写后的流量。
- 对外服务 trait（界面、MCP、CLI 都只用这些）：
  `FlowService`（列表/详情/修改/标记/删除/清空/重放/复制/还原/导入/导出/拦截放行）、
  `ModeService`（启停模式、状态、WireGuard 二维码配置）、`OptionService`（读/写/元数据，
  带“禁止修改”名单供 MCP 用）、`SystemService`（系统代理、证书、局域网地址）、`EventService`（事件订阅）、`PluginService`（插件列表、启停、安装卸载、
  扩展查询，并重新导出 `BuiltinPlugin` trait 供 L5/L6 实现内置插件）。
- 数据目录解析（见 PACKAGING.md §1）、配置文件加载保存（TOML）、日志初始化不在这里
  （日志初始化属于 apps）。

### L5 `mitmora-ui`

- 原生界面（egui/eframe，ADR-0009），唯一可以依赖 egui 的 crate。只依赖 `mitmora-runtime` 和
  `mitmora-model`，在进程内调用服务 trait。
- 结构：`theme`（配色、圆角、间距、深浅色跟随系统）、`i18n`（zh-CN 默认、en）、各视图
  （流量列表、详情、过滤栏、拦截编辑、规则、模式与 WireGuard 二维码、设置、MCP 开关与接入说明）。
- 每个视图分为“视图模型”（纯数据 + 动作，可单测）和“绘制”（egui 代码）。耗时工作（过滤、
  搜索、包体解码、导入导出）交给后台任务，界面线程只读结果，事件到达时请求重绘。
- 大列表只布局可见行（`egui_extras` 表格 / `ScrollArea::show_rows`），目标 10 万条流量不卡。
- 中文字体运行时加载系统字体，字体路径由调用方（desktop 组装时从 `mitmora-platform` 取）传入。
- Windows 托盘的恢复、退出命令通过运行时暴露的平台接口唤醒隐藏窗口，再由 egui 处理窗口恢复或正常退出。退出时唤醒窗口不抢占焦点。
- 界面按扩展点组织（ADR-0010）：菜单、工具栏、右键菜单由动作组生成；工具窗口、详情标签、列表列、状态栏、
  设置页都来自扩展（内置功能也一样）；文案来自 Fluent 语言包插件，配色和尺寸来自主题插件的设计令牌。

### L5 `mitmora-mcp`

- Mitmora 对其他 agent 的唯一对外接口（ADR-0009）。基于官方 Rust SDK `rmcp`，Streamable HTTP 传输，
  默认只监听 `127.0.0.1`，要求访问令牌并校验 `Host`/`Origin`。
- 工具与 mitmproxy-MCP `addon.py` 对齐（REQUIREMENTS FR-MCP-002），每个工具是 `FlowService` 等服务
  接口上的一层薄包装；只读模式只注册查询工具；`set_option` 使用 `OptionService` 的禁止名单。
- 桌面版和 CLI 都可以开启；界面里的操作和 MCP 的操作走同一个服务层，结果互相可见。
- `export_flows` 和 `import_flows` 支持 `mitm` 和 `har`。文件通过 `data_base64` 传输，单文件解码
  上限 16 MiB。导出可按流量 ID 选择或按过滤表达式筛选。导入会写入当前会话，仅在可写模式开放。
- 本身是一个内置插件（ADR-0010，由 apps 注册）：除自带工具外，把所有插件的 `mitmora.mcpTool`/`mcpPrompt`/
  `mcpResource` 扩展暴露给 MCP 客户端。

### L6 `apps/`

- `mitmora-cli`（`mitmora.exe`）：`clap` 解析命令行，初始化 `tracing`，构建 runtime，按参数启动
  MCP，前台运行直到 Ctrl+C，退出时恢复系统代理。子命令：`run`、`cert`、`selftest`、`redirector`（内部用）。
  `run -r` 离线读取，并可用 `--mcp` 提供已导入的会话。`run -w` 将完成的记录逐条写入新的 `.mitm` 文件。
- `mitmora-desktop`（`Mitmora.exe`；Cargo 二进制名为 `mitmora-desktop`，避免非 snake_case 的 crate 名，
  打包时改名）：初始化日志，构建 runtime，按设置启动 MCP，从 `mitmora-platform` 取字体路径和单实例锁，
  调用 `mitmora-ui` 打开窗口；托盘、关闭到托盘。**不实现任何业务逻辑**。

## 6. 关键数据流

### 6.1 HTTPS 请求（常规代理）

```
客户端 ──CONNECT host:443──▶ ModeLayer(Regular)
    ◀── 200 Connection Established
客户端 ──ClientHello──▶ TlsLayer: peek → 解析 SNI/ALPN → 钩子 tls_clienthello
    ├─ host 命中 ignore_hosts → 透传原始 TCP（`show_ignored_hosts` 时记录为 TcpFlow）
    ├─ host 命中 tcp_hosts，或首字节既不是 TLS 也不是 HTTP → 原始 TCP（`rawtcp` 时记录为 TcpFlow）
    └─ 拦截 → 连接上游（可选 upstream_cert）→ CA 签发证书 → 与客户端握手（ALPN 选择见 ADR-0013）
NextLayer: ALPN=h2 → Http2Layer：每个 stream 一条流量，钩子顺序同 Http1Layer；上游选了 h2 就共用
    一条连接，否则每个请求一条 HTTP/1.1 连接；否则 Http1Layer；101 + Upgrade: websocket（且 `websocket` 选项开启）
    → WebSocketLayer：websocket_start → 每条消息 websocket_message → 关闭时 websocket_end；
    其他 101 → 原始字节透传
Http1Layer 每个请求：
    request_headers 钩子 → 读包体（或流式）→ request 钩子（拦截可能在此挂起）
    → 发往上游 → response_headers 钩子 → 读包体 → response 钩子 → 回写客户端
每个钩子节点：Flow 快照 → 记录插件 → store → StoreEvent → EventService（channel）→ 界面重绘 / MCP
```

### 6.2 拦截

```
intercept 插件在 request 钩子中判定匹配 → flow.intercepted = true，注册 oneshot
→ 推送快照（界面显示“已拦截”）→ 连接任务 await
界面或 MCP 调用 FlowService 修改 → FlowService 通过 FlowControl 修改挂起中的流量
界面或 MCP 调用 resume → oneshot 发送 Resume → 连接任务继续；kill → 返回错误并断开
```

### 6.3 Addon 钩子

```rust
#[async_trait::async_trait]
pub trait Addon: Send + Sync + 'static {
    fn name(&self) -> &'static str;
    async fn client_connected(&self, _c: &ClientConn) -> HookResult { Ok(()) }
    async fn tls_clienthello(&self, _d: &mut ClientHelloData) -> HookResult { Ok(()) }
    async fn request_headers(&self, _f: &mut HttpFlow) -> HookResult { Ok(()) }
    async fn request(&self, _f: &mut HttpFlow) -> HookResult { Ok(()) }
    async fn response_headers(&self, _f: &mut HttpFlow) -> HookResult { Ok(()) }
    async fn response(&self, _f: &mut HttpFlow) -> HookResult { Ok(()) }
    async fn error(&self, _f: &mut HttpFlow) -> HookResult { Ok(()) }
    async fn websocket_message(&self, _f: &mut HttpFlow) -> HookResult { Ok(()) }
    async fn tcp_message(&self, _f: &mut TcpFlow) -> HookResult { Ok(()) }
    async fn configure(&self, _changed: &OptionsDelta) -> HookResult { Ok(()) }
}
```

钩子名称与 mitmproxy 事件一一对应（`requestheaders`→`request_headers` 等），方便移植插件逻辑。
钩子按注册顺序串行执行；某插件可以通过设置 `flow.response` 短路上游请求（Map Local、Block 的做法与
mitmproxy 相同）。上面的签名是方向性草图，M4 实现时以代码为准并回写本节。

## 7. 外部依赖策略

| 用途 | 选型 | 备注 |
| --- | --- | --- |
| 异步运行时 | tokio | 全项目统一 |
| TLS | rustls + rcgen + webpki-roots / rustls-native-certs，加密后端 aws-lc-rs（ADR-0012） | 不用 OpenSSL |
| HTTP/1 解析 | 自己实现（ADR-0011） | 宽容解析、保留原始头，分帧与请求走私校验对齐 mitmproxy |
| HTTP/2 | h2 | 直接用 h2，不经过 hyper，避免头部被规范化 |
| HTTP 服务 | 由 rmcp 的 Streamable HTTP 传输决定 | 只用于 MCP，不提供 REST API |
| WebSocket（测试客户端） | tokio-tungstenite | 被代理流量的 WebSocket 帧用自己的 sans-IO 实现 |
| DNS | hickory-resolver / hickory-proto | 与 mitmproxy_rs 一致 |
| 包源 | mitmproxy_rs（git） | `mitmproxy = { git = "https://github.com/mitmproxy/mitmproxy_rs", rev = "<commit>" }`，`deny.toml` 只允许这一个 git 源 |
| MCP | rmcp | 官方 Rust SDK |
| 序列化 | serde、serde_json、toml | |
| 错误 | thiserror（库）、anyhow（apps） | |
| 日志 | tracing、tracing-subscriber、tracing-appender | 日志文件按天滚动存数据目录 |
| CLI | clap（derive） | |
| 界面 | egui + eframe + egui_extras | ADR-0009；渲染后端（glow/wgpu）与托盘实现 M5 选定 |
| 界面 i18n | Fluent（`fluent-bundle`） | 语言包以插件形式运行时加载（ADR-0010） |
| 插件脚本 | rquickjs（QuickJS） | 只在 `mitmora-plugins`（ADR-0010） |
| 测试 | insta、proptest、criterion、cargo-fuzz、reqwest、egui_kittest | |

升级 mitmproxy_rs 的流程：在 `../reference/mitmproxy_rs` 看变更日志 → 改 rev → 跑
`mitmora-capture` 测试和手动 WireGuard/本机抓包验证 → 在 PR 中记录新旧版本。

## 8. 横切关注点

- **配置**：`config.toml` 存数据目录；只保存与默认值不同的选项；规则（map_local 等）分文件存储。
- **数据目录**：便携版和安装版都是 `%APPDATA%\Mitmora\`（非 Windows 为 `~/.mitmora`）；
  CLI 可用 `--data-dir` 覆盖。目录内：`config.toml`、`mitmproxy-ca*.pem`、`wireguard.conf`、`logs/`、
  `sessions/`、`bin/`（释放的驱动）、`proxy-restore.json`。
- **错误展示**：服务层错误带稳定的错误码（`snake_case` 字符串）和可本地化的消息参数，界面按错误码翻译。
- **国际化**：后端不产出界面文案，只产出错误码和参数；界面（`mitmora-ui`）负责翻译。CLI 输出用英文。
- **可观测性**：`tracing` span 以连接 ID、流量 ID 为字段；界面“日志”面板订阅 WARN 以上事件。
- **关闭流程**：Ctrl+C / 托盘退出 / 系统关机 → 停止接受新连接 → 恢复系统代理 → 等待在途连接（超时 3 s）→ 退出。

## 9. 测试架构

| 层级 | 位置 | 内容 |
| --- | --- | --- |
| 单元 | 各 crate `src/` 内 `#[cfg(test)]` | 纯函数、状态机、解析器 |
| 快照 | 各 crate `tests/` + insta | 解析结果、导出格式、contentview 输出 |
| 属性/模糊 | proptest、`fuzz/` | HTTP/1、tnetstring、过滤语法、WebSocket 帧 |
| 引擎集成 | `crates/mitmora-proxy/tests/` | duplex 流驱动连接任务，无真实 socket |
| 端到端 | `tests/e2e/` | 真实监听端口 + 本地上游（`tests/support` 提供测试 CA、HTTP/1/2/WS 上游服务器）+ 真实客户端 |
| 兼容 | `tests/fixtures/mitmproxy/` | mitmproxy 生成的流量文件、CA 文件，含生成脚本与版本号 |
| 界面 | `crates/mitmora-ui` | 视图模型单元测试（无窗口）；`egui_kittest` 交互与快照测试 |
| 平台 | `mitmora-platform` `#[ignore]` 测试 | 需真实注册表/证书库/管理员，手动运行，使用测试注册表键 |

## 10. 架构决策记录（ADR）

存放在 `docs/adr/NNNN-标题.md`，格式：背景 / 决策 / 备选方案 / 后果。初始应补写：

- ADR-0001 使用 Rust workspace 多 crate 分层，CI 强制依赖方向
- ADR-0002 协议解析 sans-IO，连接编排 async/await（不照搬 mitmproxy 命令/事件模型）
- ADR-0003 mitmproxy_rs 以 git 依赖固定 commit，仅 `mitmora-capture` 可依赖
- ADR-0004 前后端只走 HTTP/WS API，桌面壳不承载业务 IPC（已被 ADR-0009 取代）
- ADR-0005 自己实现 HTTP/1 分帧并保留原始头部，HTTP/2 直接用 h2
- ADR-0006 流量存储：内存索引 + 大包体落盘（M1）
- ADR-0007 桌面壳选型（已由 ADR-0009 决定，不再单独编写）
- ADR-0008 Windows 本机抓包重定向器的分发形式
- ADR-0009 原生 egui 界面，去掉 Web 界面和 REST API，MCP 作为对外接口
- ADR-0010 插件系统与扩展点
- ADR-0013 HTTP/2 的协议选择与 HTTP/2 → HTTP/1 桥接
