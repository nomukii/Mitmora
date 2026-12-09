# ADR-0005 自己实现 HTTP/1 分帧并保留原始头部，HTTP/2 直接用 h2

- 状态：已接受（决策第 1 条中“用 httparse 解析”被 ADR-0011 修订）
- 日期：2026-12-07
- 相关：FR-PROTO-001/002/003、NFR-SEC-003、ARCHITECTURE.md §5（mitmora-model、mitmora-proto）

## 背景

调试代理必须把请求“原样”转发并展示：头部顺序、大小写、重复头都要保留（FR-PROTO-002）。
`hyper` 和 `http::HeaderMap` 会规范化头部名称（转小写）、不保证原始顺序，并且自动处理
分帧和连接管理，代理没法逐字节控制和记录。

## 决策

1. **HTTP/1**：用 `httparse` 解析请求行/状态行和头部（零拷贝、成熟、有 fuzz），分帧
   （Content-Length、chunked、读到关闭、`Expect: 100-continue`、`Upgrade`）由
   `mitmora-proto::http1` 自己实现，sans-IO 状态机（ADR-0002）。组装时按原始头顺序和大小写输出。
2. **头部存储**：`mitmora-model::Headers` 是 `Vec<(Bytes, Bytes)>`，保留顺序与大小写，提供大小写
   不敏感的查询；只在与 `h2` 交互的边界转换为 `http` 类型。
3. **HTTP/2**：直接使用 `h2` crate（不经过 hyper）。HTTP/2 头部本来就要求小写，规范化不影响保真度；
   流控和 HPACK 自己实现成本高且容易出错。
4. 所有解析都有上限（头部数量、单行长度、chunk 大小、包体大小），超限返回错误，不 panic、不无界分配。

## 备选方案

- **直接用 hyper 做客户端和服务端**：开发快，但头部被规范化，无法满足 FR-PROTO-002，
  也难以拦截“读完头部、还没读包体”这个钩子点（`request_headers`）。
- **HTTP/2 也自己实现**：工作量大，h2 已被广泛验证。

## 后果

- HTTP/1 分帧代码要自己维护，必须有快照测试和 fuzz 目标（ROADMAP M1）。
- HTTP/1 ↔ HTTP/2 转换（客户端 h2、上游 HTTP/1）时需要在边界做头部转换，规则要写清楚并测试。
