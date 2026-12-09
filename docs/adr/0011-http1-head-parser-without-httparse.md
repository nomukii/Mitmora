# ADR-0011 HTTP/1 头部解析自己实现，不使用 httparse

- 状态：已接受
- 日期：2026-12-09
- 相关：ADR-0005（修订其决策第 1 条中“用 httparse 解析”的部分）、FR-PROTO-001/002、NFR-SEC-003

## 背景

ADR-0005 计划用 `httparse` 解析请求行、状态行和头部。实现时对照 mitmproxy
`net/http/http1/read.py` 发现：mitmproxy 对真实世界里不规范的报文更宽容——接受只用 LF 的换行、
跳过请求前多余的空行、支持 obs-fold 折行头部、状态行可以没有原因短语。`httparse` 会拒绝其中
一部分（例如 obs-fold），而调试代理的首要目标是“能看到并转发”客户端实际发出的报文。

## 决策

`mitmora-proto::http1::head` 自己实现按行解析：先用 `scan_head` 定位头部结尾（`\n\n` 或
`\n\r\n`，有总长度上限），再逐行解析起始行和头部；折行与 mitmproxy 一样以 `\r\n ` 拼接到上一个值。
请求走私相关的校验（`validate_headers`）与 mitmproxy `validate.py` 一致，在解析之后单独进行。
ADR-0005 的其余决策（自己做分帧、保留头部原样、HTTP/2 用 h2）不变。

## 备选方案

- **httparse + 预处理**（先把折行、裸 LF 规范化再交给 httparse）：要复制一遍报文，而且规范化本身
  就是一个需要测试的解析器，得不偿失。

## 后果

- 解析器由我们维护，已有单元测试、insta 快照、proptest 和 `fuzz/` 下的 cargo-fuzz 目标覆盖。
- 宽容解析不等于宽容转发：有歧义的帧信息（重复 Content-Length、非法 Transfer-Encoding 等）
  仍按 mitmproxy 规则拒绝。
