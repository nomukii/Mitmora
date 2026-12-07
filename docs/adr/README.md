# 架构决策记录（ADR）

每篇记录一个架构决策：背景 / 决策 / 备选方案 / 后果。编号顺延、不复用；已接受的 ADR 不改写结论，
要推翻时新写一篇并把旧的状态改为“已被 ADR-NNNN 取代”。新建时复制 [template.md](template.md)。

| 编号 | 标题 | 状态 |
| --- | --- | --- |
| [0001](0001-layered-workspace.md) | Rust workspace 多 crate 分层，CI 强制依赖方向 | 已接受 |
| [0002](0002-sans-io-protocols-async-orchestration.md) | 协议解析 sans-IO，连接编排 async/await | 已接受 |
| [0003](0003-mitmproxy-rs-git-dependency.md) | mitmproxy_rs 以 git 依赖固定 commit，仅 `mitmora-capture` 可依赖 | 已接受 |
| [0004](0004-http-api-only-frontend.md) | 前后端只走 HTTP/WS API，桌面壳不承载业务 IPC | 已接受 |
| [0005](0005-own-http1-framing-h2-direct.md) | 自己实现 HTTP/1 分帧并保留原始头部，HTTP/2 直接用 h2 | 已接受 |
| 0006 | 流量存储：内存索引 + 大包体落盘 | 待写（M1） |
| 0007 | 桌面壳选型 | 待写（M6 前） |
| 0008 | 本机抓包重定向器的分发形式 | 待写（M7 前） |
