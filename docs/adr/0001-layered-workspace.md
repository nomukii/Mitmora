# ADR-0001 Rust workspace 多 crate 分层，CI 强制依赖方向

- 状态：已接受
- 日期：2026-12-07
- 相关：NFR-MAINT-001、ARCHITECTURE.md §4

## 背景

Mitmora 要同时服务桌面界面、CLI 和 MCP，还要包住几个不稳定的外部依赖
（mitmproxy_rs、界面框架、Windows API）。如果代码放在一个 crate 里，模块之间的依赖只能靠自觉，
时间一长就会出现引擎直接调界面、模型层做 IO 之类的耦合，测试和替换都会变难。

## 决策

1. 采用 Cargo workspace，按 ARCHITECTURE.md 的 L0–L6 分为 14 个库 crate 和 2 个 app，
   外加不在分层里的 `xtask`。
2. 分层规则写成数据，放在 `xtask/src/layers/rules.rs`，`cargo xtask check-layers` 读取
   `cargo metadata --no-deps` 检查，CI 每次都跑。规则包括：
   - 只能依赖严格更低的层，同层互不依赖（普通、构建和开发依赖都检查）；
   - `mitmora-platform` 不依赖任何 Mitmora crate；`mitmora-capture` 只依赖 `mitmora-model`；
     `mitmora-ui`、`mitmora-mcp` 只依赖 `mitmora-runtime` 和 `mitmora-model`（ADR-0009 前为 `mitmora-api`）；
   - 任何 crate 不得依赖 `xtask`；
   - 外部依赖隔离：`mitmproxy` 只在 capture，`egui`/`eframe`/`egui_extras` 只在 ui（ADR-0009 前为 `tauri` 只在 desktop），`rmcp` 只在 mcp，`windows`/`windows-sys`/`winreg`
     只在 platform，`anyhow` 只在 apps 和 xtask（开发依赖不受此限）；`mitmora-model` 不得依赖 tokio；
   - 除 platform、capture 外，每个 crate 根文件必须有 `#![forbid(unsafe_code)]`；
   - workspace 里的包必须登记在层级表中。
3. 例外必须写 ADR，并登记到 `rules.rs` 的 `EXCEPTIONS`（带 ADR 编号）。
4. 内部依赖在第一次真正用到时才写进 `Cargo.toml`。新版 cargo 默认对未使用的依赖告警，
   预先声明没有意义；依赖方向由上面的检查把关。
5. `unsafe_code` 在 `[workspace.lints]` 中设为 `deny` 而不是 `forbid`：`forbid` 无法在 crate 内
   局部放开，platform 和 capture 就没法在单独的小模块里用 `unsafe`。其他 crate 用
   `#![forbid(unsafe_code)]` 补上，并由 check-layers 检查。

## 备选方案

- **单 crate + 模块**：编译单元少、增量编译慢，模块可见性无法表达“只能向下依赖”。
- **用 cargo-deny 的 bans 表达分层**：只能禁止某个依赖，表达不了层级和“只依赖白名单”。
- **第三方工具（cargo-modules、cargo-depgraph 等）**：用来可视化不错，但不能按我们的层级表做门禁。

## 后果

- 依赖方向违规在 CI 中直接失败；故意加一条反向依赖会报
  `L0 crate must not depend on mitmora-proxy (L2)`，xtask 里有单元测试覆盖每条规则。
- 新增 crate 必须同时更新 ARCHITECTURE.md 和 `rules.rs`，否则 check-layers 报“不在层级表中”。
- crate 数量多，跨 crate 改接口时需要多改几个 `Cargo.toml`，这是有意为之的代价。
