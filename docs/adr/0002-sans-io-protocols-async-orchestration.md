# ADR-0002 协议解析 sans-IO，连接编排 async/await

- 状态：已接受
- 日期：2026-12-07
- 相关：FR-PROTO-*、NFR-SEC-003、ARCHITECTURE.md §5（mitmora-proto、mitmora-proxy）

## 背景

mitmproxy 的代理核心（`proxy/layer.py`、`proxy/layers/*`）是纯 sans-IO 的命令/事件状态机：
层接收事件、产出命令，由外层服务器负责真实 IO。这个模型在 Python 里很好测试，但 Rust 生态的
关键组件（`h2`、`rustls`、`tokio-rustls`）都是基于 `AsyncRead`/`AsyncWrite` 的流式 API，
完全照搬命令/事件模型需要为它们写大量适配胶水。

## 决策

1. **协议编解码坚持 sans-IO**：`mitmora-proto` 的 HTTP/1 解析与组装、WebSocket 帧、内容编码、DNS
   都是“输入字节、输出事件/字节”，不持有 socket，不起任务。这些代码用快照测试和 fuzz 覆盖。
   例外：`http2` 模块只提供把 `h2` 跑在任意流上的帮助函数，用到 tokio 的 io trait，不起任务。
2. **连接编排用 async/await**：`mitmora-proxy` 里每个客户端连接一个 tokio 任务，按层
   （Mode → TLS → NextLayer → 协议层）处理。层之间传递统一的 boxed 流
   （`AsyncRead + AsyncWrite + Unpin + Send`），测试用 `tokio::io::duplex` 做确定性驱动，
   不需要真实 socket。
3. 行为（钩子顺序、TLS 决策、错误处理）对齐 mitmproxy；结构不对齐。

## 备选方案

- **完整移植命令/事件状态机**：与 mitmproxy 结构一致，便于逐行对照，但与 h2/rustls 的流式
  API 冲突，要么重写 HTTP/2 和 TLS 状态机，要么写大量桥接代码，工作量和出错面都更大。
- **全部 async，不区分 sans-IO**：解析器和 IO 混在一起，难以 fuzz 和快照测试，
  也违反“网络输入解析不 panic、不无界分配”需要的可隔离测试。

## 后果

- 解析器可独立 fuzz、可快照，安全要求（NFR-SEC-003）容易验证。
- 连接层的测试依赖 duplex 流和 tokio 测试运行时，比纯状态机测试稍重，但仍不需要网络。
- 与 mitmproxy 对照时按“行为”比对（对照测试和夹具），而不是按代码结构比对。
