# 架构决策记录（ADR）

每篇记录一个架构决策：背景 / 决策 / 备选方案 / 后果。编号顺延、不复用；已接受的 ADR 不改写结论，
要推翻时新写一篇并把旧的状态改为“已被 ADR-NNNN 取代”。新建时复制 [template.md](template.md)。

| 编号 | 标题 | 状态 |
| --- | --- | --- |
| [0001](0001-layered-workspace.md) | Rust workspace 多 crate 分层，CI 强制依赖方向 | 已接受 |
| [0002](0002-sans-io-protocols-async-orchestration.md) | 协议解析 sans-IO，连接编排 async/await | 已接受 |
| [0003](0003-mitmproxy-rs-git-dependency.md) | mitmproxy_rs 以 git 依赖固定 commit，仅 `mitmora-capture` 可依赖 | 已接受 |
| [0004](0004-http-api-only-frontend.md) | 前后端只走 HTTP/WS API，桌面壳不承载业务 IPC | 已被 0009 取代 |
| [0005](0005-own-http1-framing-h2-direct.md) | 自己实现 HTTP/1 分帧并保留原始头部，HTTP/2 直接用 h2 | 已接受（httparse 部分被 0011 修订） |
| [0006](0006-in-memory-flow-store.md) | 流量存储：内存快照 + 事件广播，由 runtime 注册的记录插件写入 | 已接受 |
| 0007 | 桌面壳选型 | 不再单独编写，由 0009 决定 |
| [0008](0008-windows-capture-helper.md) | 本机抓包重定向器的分发形式 | 已接受 |
| [0009](0009-native-egui-ui-and-mcp.md) | 原生 egui 界面，去掉 Web 界面和 REST API，MCP 作为对外接口 | 已接受 |
| [0010](0010-plugin-system.md) | 插件系统：参考 IntelliJ 扩展点模型，内置 Rust 插件 + 外部 JavaScript/资源插件 | 已接受 |
| [0011](0011-http1-head-parser-without-httparse.md) | HTTP/1 头部解析自己实现，不使用 httparse | 已接受 |
| [0012](0012-tls-crypto-backend-aws-lc-rs.md) | TLS 与证书统一使用 rustls + aws-lc-rs 加密后端 | 已接受 |
| [0013](0013-http2-bridging.md) | HTTP/2 的协议选择与 HTTP/2 → HTTP/1 桥接 | 已接受 |
