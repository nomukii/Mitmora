# ADR-0013 HTTP/2 的协议选择与 HTTP/2 → HTTP/1 桥接

- 状态：已接受
- 日期：2026-12-09
- 相关：FR-PROTO-003、FR-PROTO-008、ADR-0005

## 背景

客户端和上游各自用 ALPN 协商协议，两边可能不一样。mitmproxy 支持任意组合（HTTP/1 ↔ HTTP/2），
但默认（`upstream_cert` 开启、提前连上游）让上游的 ALPN 候选照抄客户端的，客户端再沿用上游选中的协议，
所以实际上两边一般是同一个协议。需要决定 Mitmora 支持哪些组合、怎么管理上游连接。

## 决策

1. **ALPN 选择与 mitmproxy `alpn_select_callback` 一致**：上游 TLS 已建立（`upstream_cert`）时，
   客户端用上游选中的协议（上游什么也没选就不选）；否则按客户端的偏好顺序，从 `h2`（`http2` 选项开启时）
   和 `http/1.1` 里挑第一个。提前连上游时，只有客户端提供了 `h2` 才向上游提供 `h2`。
2. **只桥接 HTTP/2 客户端 → HTTP/1 上游**，不做 HTTP/1 客户端 → HTTP/2 上游：HTTP/1 客户端的上游连接
   只提供 `http/1.1`。HTTP/2 客户端的上游连接提供 `h2` 和 `http/1.1`。
3. **上游连接**：上游选了 `h2` 时，同一客户端连接的所有 stream 共用一条上游连接；选了 HTTP/1 时，
   每个请求单独开一条连接、用完即关（与 mitmproxy 相同，避免读到关闭为止的响应和队头阻塞）。
4. **降级请求**（`mitmora-proto::http2::downgrade_request`）：`:authority` 转成 `Host` 头，多个 `Cookie`
   合并成一个；没有 `Content-Length`/`Transfer-Encoding` 的包体补上分帧——已缓存的写 `Content-Length`，
   流式的用 chunked。mitmproxy 在这里不补分帧，包体会被上游当成下一个请求，这是有意的差异。
5. **流量记录**：请求保持 `HTTP/2.0`，响应按上游实际版本记录；只在发出时转换。
6. **分层**：`mitmora-proto::http2` 只做 model 与 `http` 类型之间的转换，不依赖 tokio；
   `h2` 连接由 `mitmora-proxy::http2` 驱动。包体的缓存/流式判断（`crate::body`）与协议无关，
   HTTP/1 和 HTTP/2 共用。

## 备选方案

- **HTTP/1 客户端 → HTTP/2 上游**：mitmproxy 支持，但默认配置下几乎不会出现，而且要处理头部大小写、
  `Connection` 语义等细节。需要时再加。
- **HTTP/2 → HTTP/1 复用上游连接**：省连接，但一个读到关闭为止的响应就会让后面的请求排队或失败，
  mitmproxy 也放弃了。

## 后果

- 暂不支持：明文 HTTP/2（prior knowledge、`h2c` 升级）、HTTP/2 上的 WebSocket（扩展 CONNECT，
  不向客户端声明，浏览器会改用 HTTP/1.1 连接）、服务器推送、转发 1xx 临时响应、`http2_ping_keepalive`。
- HTTP/2 → HTTP/1 时，客户端的并发 stream 会变成同样多的上游连接，没有上限。
