# ADR-0003 mitmproxy_rs 以 git 依赖固定 commit，仅 mitmora-capture 可依赖

- 状态：已接受（版本信息在 M8 技术验证时补充）
- 日期：2026-12-07
- 相关：FR-MODE-007/008/009、FR-PROTO-007、ARCHITECTURE.md §2、§7

## 背景

WireGuard、Windows 本机进程重定向（WinDivert）、smoltcp 用户态网络栈在 mitmproxy_rs 里已经有
成熟的 Rust 实现，没必要重写。但 mitmproxy_rs 的核心 crate `mitmproxy` 不在 crates.io 发布
（只有占位版本 0.0.1），workspace 标记 `publish = false`，API 也会随 mitmproxy 的需要变化。

## 决策

1. 以 git 依赖引用，并固定到具体 commit（`rev`），不跟随分支：
   `mitmproxy = { git = "https://github.com/mitmproxy/mitmproxy_rs", rev = "<commit>" }`。
2. 只有 `mitmora-capture` 可以依赖它（`cargo xtask check-layers` 强制）。capture 对外只暴露
   Mitmora 自己的类型（`CapturedConnection` 等），不泄漏 mitmproxy_rs 的类型。
3. `deny.toml` 的 `[sources] allow-git` 只允许这一个 git 源，其他 git 依赖一律拒绝。
4. 升级流程：看 `../reference/mitmproxy_rs` 的变更日志 → 改 `rev` → 跑 capture 测试和手动
   WireGuard/本机抓包验证 → PR 中记录新旧 commit。
5. M0 阶段 capture 还是空 crate，不引入该依赖；M8 技术验证时选定 commit，并在本文补充版本号和
   MSRV 验证结果。

## 备选方案

- **重写 WireGuard/重定向/网络栈**：工作量巨大，且容易引入安全问题。
- **vendor 源码进仓库**：升级时要手动合并，许可证和来源追踪也更麻烦。
- **fork 后发布到 crates.io**：要长期维护 fork，与上游脱节。

## 后果

- mitmproxy_rs 的 MSRV 决定了本项目的最低 Rust 版本（v0.12.9 为 1.88，workspace `rust-version` 与之一致）。
- 上游 API 变化只影响 capture 一个 crate。
- 无法发布依赖 capture 的 crate 到 crates.io（git 依赖），目前所有 crate 都是 `publish = false`，没有影响。
