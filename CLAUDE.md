# Mitmora 开发指南（给 Claude）

Mitmora 是一个用 Rust 原生实现的抓包/调试代理，以 mitmproxy 为技术参考，
直接复用 mitmproxy_rs 中可用的 Rust 底层组件（WireGuard、本机进程抓包、用户态网络栈），
把 mitmproxy 的 Python 核心代理逻辑用 Rust 重写。项目开源（MIT），首发平台 Windows，
通过 GitHub Actions 打包成单文件便携版 exe 和安装包。

本文件是每次会话的入口，先读完它，再按需读下面的文档。

## 必读文档

| 文档 | 什么时候读 |
| --- | --- |
| `docs/REQUIREMENTS.md` | 做任何功能前，确认需求编号、优先级和验收标准 |
| `docs/ARCHITECTURE.md` | 新建/修改 crate、跨 crate 调用、加依赖前 |
| `docs/ROADMAP.md` | 选下一个任务、判断当前里程碑范围 |
| `docs/PACKAGING.md` | 改 CI、打包、版本号、发布流程时 |
| `docs/adr/` | 做出或推翻一个架构决策时（新增一篇 ADR） |

需求、架构和代码冲突时，以文档为准；文档本身不合理时，先改文档（或写 ADR）再改代码，
不要让代码和文档悄悄分叉。

开发阶段按当前需求实现。确有必要迁移旧数据或保留旧版应用行为时，先向用户确认。

## 常用命令

```powershell
cargo xtask ci            # 本地完整检查：fmt、依赖分层检查、clippy、test、deny
cargo xtask check-layers  # 只检查 crate 依赖方向是否符合 ARCHITECTURE.md
cargo test -p mitmora-proto            # 单个 crate 的测试
cargo run -p mitmora-cli -- run --listen 127.0.0.1:8080   # 无界面运行（类似 mitmdump）
cargo run -p mitmora-desktop           # 桌面版（原生 egui 界面）
cargo test -p mitmora-ui               # 界面视图模型与 egui_kittest 测试
```

声称“完成”之前必须跑过 `cargo xtask ci` 且全部通过；没跑或跑不了（例如需要管理员权限的测试）
要在回复里明说。

## 仓库结构（概要，细节见 ARCHITECTURE.md）

```
crates/   库 crate，按分层组织，每个 crate 一个职责
apps/     mitmora-cli（无界面）和 mitmora-desktop（原生桌面版），只做组装
xtask/    构建与检查脚本（Rust 编写，不写 shell/PowerShell 脚本）
docs/     需求、架构、路线图、打包、ADR
tests/    跨 crate 的集成测试与测试夹具（fixtures）
```

## 架构铁律

1. **依赖只能向下**。分层见 `ARCHITECTURE.md` 的“分层与依赖规则”，`cargo xtask check-layers`
   在 CI 里强制执行。需要反向调用时用 trait（由下层定义、上层实现）或事件，不准加反向依赖。
2. **`mitmora-model` 不做 IO**，不依赖 tokio。协议编解码（`mitmora-proto`）、过滤表达式
   （`mitmora-filter`）、文件格式（`mitmora-formats`）也不做网络 IO，只处理字节和数据结构。
3. **外部不稳定依赖只允许出现在一个 crate 里**：mitmproxy_rs 只能被 `mitmora-capture` 依赖；
   egui/eframe 只能被 `mitmora-ui` 依赖；rmcp 只能被 `mitmora-mcp` 依赖；rquickjs 只能被 `mitmora-plugins` 依赖；
   Windows 注册表/证书库 API 只能出现在 `mitmora-platform`。其他 crate 通过这些 crate 暴露的 trait 使用它们。
4. **界面和 MCP 只通过 `mitmora-runtime` 的服务 trait 访问后端**（进程内调用，ADR-0009）。
   没有 Web 界面和 REST API；对其他 agent 的唯一对外接口是 MCP。界面与 MCP 共用同一套服务层，
   不直接依赖引擎内部 crate。
   新功能优先做成插件（ADR-0010）：先看有没有合适的扩展点，没有就先定义扩展点，再以内置插件实现功能。
5. **组装只在 `apps/` 和 `mitmora-runtime` 里做**。库 crate 不读全局配置、不读环境变量、
   不起后台线程，依赖都通过构造函数传入。
6. **没有全局可变状态**（`static mut`、全局 `Mutex`、`lazy_static` 存业务状态都不允许）。
   只读常量和 `OnceLock` 缓存的纯计算结果除外。

## Rust 代码规范

- edition 2024；工具链版本由 `rust-toolchain.toml` 固定，不低于 mitmproxy_rs 要求的 MSRV。
- `rustfmt` 默认风格，`max_width = 100`；`clippy` 以 `-D warnings` 运行，workspace 级 lint
  在根 `Cargo.toml` 的 `[workspace.lints]` 里统一配置，crate 内不要随意 `#[allow]`，
  确需时写明原因。
- 库 crate 用 `thiserror` 定义错误类型，按 crate 一个 `Error` 枚举；`anyhow` 只允许出现在
  `apps/` 和 `xtask/`。
- 非测试代码禁止 `unwrap()`/`expect()`/`panic!`，除非是不可能失败的不变量，并在旁边写注释说明。
  网络输入永远不可信：解析失败返回错误，不准 panic。
- 默认 `#![forbid(unsafe_code)]`。只有 `mitmora-platform`、`mitmora-capture` 可以用 `unsafe`，
  每处都要有 `// SAFETY:` 注释，并尽量收拢到一个小模块里。
- 日志只用 `tracing`，不用 `println!`/`eprintln!`（CLI 的用户输出除外，走专门的输出模块）。
  日志里不打印完整请求体、Cookie、Authorization 等敏感值。
- 公共 API 写文档注释，库 crate 开 `#![warn(missing_docs)]`。复杂逻辑（协议状态机、
  TLS 决策、过滤语法）写模块级说明。
- 函数尽量不超过 50 行，文件尽量不超过 500 行；超了先考虑拆分职责。
- 命名：类型 `PascalCase`，函数/变量 `snake_case`，常量 `UPPER_CASE`；不用缩写造词。
- 异步统一用 tokio。不要在异步上下文里做阻塞 IO 或长时间计算（用 `spawn_blocking`）。
- 新增第三方依赖前：确认维护状态、许可证（必须在 `deny.toml` 白名单内）、是否已有同类依赖；
  在 PR 描述里写一句为什么需要它。优先用 workspace 统一声明版本（`[workspace.dependencies]`）。

## 界面规范（`mitmora-ui`，egui）

- 每个视图分成“视图模型”（纯数据 + 动作，不碰 egui，可单测）和“绘制”（egui 代码），业务判断不写在绘制里。
- 界面线程不做耗时工作：过滤、搜索、包体解码、导入导出放后台任务，结果回来后请求重绘。
- 大列表只布局可见行（目标 10 万条流量不卡）。
- 外观走 `theme` 模块的统一配色、圆角、间距和字号，不在视图里写死颜色和尺寸；深浅色跟随系统。
- 所有用户可见文字走 i18n（默认 `zh-CN`，另有 `en`），不在界面代码里硬编码中文或英文。

## 测试规范

- 新功能和 bug 修复都要有测试；bug 修复先写能复现的失败测试。新代码覆盖率目标 80%+
  （`cargo llvm-cov`）。
- 收到用户、子代理的反馈或自行发现问题后，先复现触发条件，再检查复用同一组件、布局或逻辑的入口。
  修复已确认的同因问题。交互回归测试要触发故障状态，例如打开下拉框后验证可见、可滚动、可选择。
- 测试命名描述行为：`connect_request_with_ignored_host_passes_tls_through`。
- 协议和解析：单元测试 + 快照测试（`insta`）；解析器（HTTP/1、过滤语法、tnetstring）
  有 `cargo-fuzz` 目标。
- 代理行为：在 `tests/` 里起进程内代理 + 本地测试上游（带测试 CA 的 HTTPS 服务器），
  用真实客户端（`reqwest`、`tokio-tungstenite`、`h2`）走代理断言结果。不依赖外网。
- 与 mitmproxy 行为对齐的地方，写“对照测试”：夹具由真实 mitmproxy 生成并提交到
  `tests/fixtures/`，同时提交生成脚本和 mitmproxy 版本号。
- 界面：视图模型写普通单元测试；交互与渲染用 `egui_kittest`（含快照），不需要真实窗口。

## 本机环境与安全红线（测试和开发时必须遵守）

- **不准修改开发者真实的系统代理**。系统代理操作只经过 `mitmora-platform` 的 `SystemProxy`
  trait；测试用内存假实现。真实注册表测试必须写到独立的测试注册表键
  （由 `MITMORA_PROXY_REG_KEY` 指定），标记 `#[ignore]`，结束后清理。
- **不准在自动化测试里触发 UAC/管理员权限**（本机抓包、安装驱动、写机器级证书库）。
  这类测试标记 `#[ignore]` 并在文档说明手动验证步骤。
- **不准往真实的用户证书库安装测试 CA**。证书安装逻辑用假实现测试。
- 不准删除或覆盖用户数据目录（`mitmora-data`、`%APPDATA%\Mitmora`、`~/.mitmproxy`）里的
  CA 私钥和 WireGuard 密钥；迁移/导入一律复制，不移动。
- 测试监听端口用 `127.0.0.1:0` 让系统分配，不要占用 8080/8000 等常用端口。
- MCP 服务默认只监听 `127.0.0.1`，必须带访问令牌并校验 `Host`/`Origin`；任何放宽都要有 ADR。
  测试里的 MCP 服务同样用 `127.0.0.1:0`。

## 从 mitmproxy 移植的规则

- 参考源码放在仓库外：`../reference/mitmproxy`、`../reference/mitmproxy_rs`，
  检出到 `ARCHITECTURE.md` 里记录的版本（当前基线 mitmproxy 12.2.x、mitmproxy_rs 0.12.x）。
  动手前先在参考源码里确认文件路径和行为，不要凭记忆。
- 移植的是**行为**，不是 Python 写法：用 Rust 的类型、枚举和所有权重新设计，
  不要逐行翻译，不要模拟 Python 的动态特性。
- 被移植的模块在模块文档里注明来源，例如：
  `//! Behaviour ported from mitmproxy `proxy/layers/http/_http1.py` (v12.2.1, MIT).`
- 能直接复用 mitmproxy_rs 的就复用（经 `mitmora-capture` 包装），不要重写 WireGuard、
  WinDivert 重定向、smoltcp 网络栈。
- 保持与 mitmproxy 的兼容点：选项名（`listen_port`、`ignore_hosts`、`allow_hosts`、
  `ssl_insecure` 等）、过滤表达式语法、CA 文件格式（`mitmproxy-ca.pem`）、流量文件格式、
  `wireguard.conf` 格式。具体清单见 REQUIREMENTS.md。
- 遵守 MIT 许可：`THIRD_PARTY_NOTICES.md` 里保留 mitmproxy/mitmproxy_rs 的版权声明。

## 工作流程

1. 从 `docs/ROADMAP.md` 当前里程碑里取任务，确认对应需求编号（如 `FR-TLS-003`）。
2. 动手前简述方案：改哪些 crate、加哪些类型/trait、怎么测。涉及跨 crate 接口变化先更新
   ARCHITECTURE.md。
3. 先写测试，再实现；小步提交，一个提交只做一件事。
4. 跑 `cargo xtask ci`。
5. 同步文档：用户可见行为改了更新 README/用户文档；MCP 工具变了更新 REQUIREMENTS FR-MCP-002；
   完成的路线图条目打勾。
6. 提交信息用 Conventional Commits，英文：`feat(proxy): support HTTP CONNECT tunneling`。
   范围用 crate 名去掉 `mitmora-` 前缀。

## 语言约定

- 代码、标识符、代码注释、提交信息、PR 标题：英文（开源协作需要）。
- `docs/` 下的设计文档：中文为主；面向用户的 README 提供中英文。
- 界面文字：i18n，默认中文。

## 完成的定义（Definition of Done）

- [ ] 需求的验收标准逐条满足，并有测试覆盖
- [ ] `cargo xtask ci` 全绿（含 clippy、deny、分层检查）
- [ ] 没有新增 `unwrap`/`unsafe`/`allow` 例外，或例外都有注释说明
- [ ] 公共 API 有文档注释；架构/接口变化已更新文档或 ADR
- [ ] 没有修改本机真实环境（系统代理、证书库、用户数据目录）

## 参考资料

- mitmproxy（MIT）：https://github.com/mitmproxy/mitmproxy
- mitmproxy_rs（MIT）：https://github.com/mitmproxy/mitmproxy_rs
- mitmproxy-MCP（MCP 工具集参考，工具清单见 REQUIREMENTS.md FR-MCP-002）
