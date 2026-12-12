# Mitmora 路线图

> 每个里程碑结束时：所有任务打勾、`cargo xtask ci` 全绿、演示步骤可复现、文档已同步。
> 一个任务对应一个或几个小 PR。任务后的编号对应 REQUIREMENTS.md。
> 原则：先打通端到端最短路径，再加宽功能；打包流水线从第一天就存在。

## M0 仓库骨架

- [x] workspace 根 `Cargo.toml`：成员、`[workspace.package]`（edition 2024、license MIT、repository）、
      `[workspace.dependencies]`、`[workspace.lints]`（`unsafe_code = "deny"` + 各 crate `#![forbid(unsafe_code)]`，
      见 ADR-0001；clippy `unwrap_used`/`expect_used`/`panic`/`dbg_macro`/`todo`/`print_*`/`allow_attributes` 等）
- [x] `rust-toolchain.toml`（1.100.1，满足 mitmproxy_rs 的 MSRV）、`rustfmt.toml`（`max_width = 100`）、`clippy.toml`
- [x] 按 ARCHITECTURE.md 建空 crate（只有 `lib.rs` 和模块文档）、`apps/` 两个空二进制
- [x] `xtask`：`ci`、`check-layers`（读取 `cargo metadata`，按层级表校验依赖方向、外部依赖隔离、`forbid(unsafe_code)`）
- [x] `deny.toml`：许可证白名单、禁止 OpenSSL/native-tls、只允许 mitmproxy_rs 这一个 git 源
- [x] ~~`web/` 初始化：pnpm、Vite、React、TypeScript strict、ESLint、Prettier、Vitest、i18n~~（已按 ADR-0009 移除，改为原生界面）
- [x] GitHub：`ci.yml`（rust 双平台、deny；coverage 随 M1 加入）、Issue/PR 模板、`CODEOWNERS`、Dependabot
- [x] 开源文件：`LICENSE`（MIT）、`README.md`/`README.en.md`、`CONTRIBUTING.md`、`CODE_OF_CONDUCT.md`、
      `SECURITY.md`（漏洞私下报告方式）、`THIRD_PARTY_NOTICES.md`、`CHANGELOG.md`（git-cliff 配置 `cliff.toml`）
- [x] ADR-0001 ~ ADR-0005

演示：PR 上 CI 全绿；故意加一个反向依赖，`check-layers` 失败。

## M1 明文 HTTP 代理 + CLI（最短路径）

- [x] `mitmora-model`：Flow、Request/Response、Headers（保序保大小写）、Body、连接信息
- [x] `mitmora-proto::http1`：sans-IO 解析/组装，Content-Length、chunked、读到关闭；快照测试 + fuzz 目标 —— FR-PROTO-001/002
- [x] `mitmora-proxy`：Options（先实现 `listen_host`/`listen_port`/`mode` 等最小集）、Regular 模式的明文 HTTP
      （绝对 URI 请求）、上游直连、keep-alive、Addon trait 和 AddonChain
- [x] `mitmora-store`：内存存储、事件广播、容量淘汰；ADR-0006
- [x] `mitmora-addons::console_dump` —— FR-CLI-002
- [x] `mitmora-runtime` 最小组装；`mitmora-cli run` —— FR-CLI-001
- [x] e2e 测试基础设施：`tests/`（`mitmora-tests`）的本地 hyper 上游服务器、走代理的 reqwest 客户端

演示：`mitmora run`，`curl -x http://127.0.0.1:8080 http://127.0.0.1:<测试服务器>/` 成功，控制台打印流量。

## M2 HTTPS 拦截

- [x] `mitmora-tls`：CA 生成/加载（mitmproxy 格式）、签发与缓存、ClientHello 窥视解析 —— FR-TLS-001/003/005
      （`.p12` 文件移到 M7，与证书安装一起做）
- [x] 导入 `~/.mitmproxy` 的 CA（复制）—— FR-TLS-002
- [x] `CONNECT` 隧道、TlsLayer、NextLayer（HTTP/1 vs 原始 TCP；原始 TCP 先透传，流量记录在 M3）
- [x] `ignore_hosts`/`allow_hosts` 透传 —— FR-TLS-004（匹配地址、解析后的 IP、SNI 和明文 HTTP 的 Host 头；Host 头在 M3 补上）
- [x] 上游证书校验与 `ssl_insecure`、`upstream_cert` —— FR-TLS-007
- [x] 兼容测试：用 mitmproxy 生成的 CA 文件加载后签发的证书能被信任该 CA 的客户端接受
- [x] CI 覆盖率任务（`cargo llvm-cov`，从 M1 顺延）

演示：信任测试 CA 的客户端经代理访问本地 HTTPS 上游，流量里能看到明文。

## M3 HTTP/2、WebSocket、编码、流式

- [x] HTTP/2 双侧（客户端 ALPN h2 ↔ 上游 h2/http1 降级），每个 stream 一条流量（ADR-0013；明文 h2c、
      HTTP/2 上的 WebSocket 暂不支持）—— FR-PROTO-003
- [x] WebSocket 升级与消息记录（含 permessage-deflate，插件可改写/丢弃消息；每条流量默认只保留前 1 MiB 消息；注入消息随 M5 服务层做）—— FR-PROTO-004
- [x] 内容编码解码（gzip/deflate/br/zstd）—— FR-PROTO-005
- [x] `stream_large_bodies`、`body_size_limit`；流式包体只保留前 64 KiB（`store_streamed_bodies`
      可改为全量保留）—— FR-PROTO-008
- [x] 包体落盘（流式已避免大包体常驻内存，落盘随 M5 流量存储一起做）
- [x] 原始 TCP 流量记录（`rawtcp`、`tcp_hosts`、`show_ignored_hosts`；两个方向并发转发，每条流量
      默认只保留前 1 MiB 内容）—— FR-PROTO-006

## M4 插件框架与规则、更多模式（ADR-0010）

- [x] `mitmora-plugin-api`：`plugin.json` 描述文件、扩展点/扩展、动作与动作组、权限、兼容范围的类型与校验 —— FR-PLUG-001/002
- [x] `mitmora-plugins`：注册表、依赖解析与加载顺序、扩展点注册、内置插件 trait、
      按 `match` 分发并包装成 Addon —— FR-PLUG-001/003/004
- [x] 消息总线（等第一个使用者 `mitmora.listener` / 界面事件一起做，M5）
- [x] 规则引擎作为第一个内置插件；规则包（资源插件）格式 —— FR-PLUG-012
      （规则包里引用插件文件的规则随 M6 资源插件加载一起生效）
- [x] `mitmora-filter` 全语法 + fuzz + 对照 mitmproxy 的表达式用例 —— FR-VIEW-005
- [x] 拦截挂起/放行/丢弃机制（FlowControl）—— FR-ACT-001（请求与响应；WebSocket/TCP 消息拦截随界面在 M5 做）
- [x] 客户端重放 —— FR-ACT-002（编辑后重放随界面在 M5 做）
- [x] Map Local、Map Remote、修改头、修改包体、屏蔽、anticache/anticomp/sticky cookie（规则内置插件）—— FR-RULE-001~006
- [x] Upstream、Reverse、SOCKS5 模式；模式规格字符串解析；多模式并行 —— FR-MODE-002/003/005/006/011
      （反代的 UDP 类目标随 M8 的 UDP 支持一起做；SOCKS5 用户名密码认证随 `proxyauth` 做）

## M5 原生界面 MVP 与 MCP（ADR-0009）

- [x] 技术验证：eframe 渲染后端（glow/wgpu）在 Windows 10/11 的兼容性与 exe 体积、中文系统字体加载、
      中文输入法、托盘实现；结论回写 ADR-0009
- [x] `mitmora-runtime` 服务 trait 定稿（FlowService、ModeService、OptionService、SystemService、EventService）
- [x] `mitmora-contentview`（含评估复用 `mitmproxy-contentviews`）—— FR-VIEW-004
- [x] 界面按扩展点组织：动作与动作组、快捷键、工具窗口、详情标签、列表列、状态栏、设置页；
      Fluent 语言包（zh-CN、en 为内置语言包插件）、主题令牌（浅色/深色为内置主题插件）—— FR-PLUG-005/011
- [x] `mitmora-ui`：主题与图标、流量列表（只布局可见行）、详情、过滤、WebSocket 视图、拦截编辑、重放、
      标记备注、删除清空、对比、复制为 cURL 等、设置页、中英文、深浅色 —— FR-VIEW-*、FR-ACT-*、FR-UI-*
- [x] `mitmora-desktop` 最小组装：runtime + 界面窗口，能经代理抓到流量并显示
- [x] TLS 失败提示与一键忽略 —— FR-TLS-006；证书下载页 —— FR-TLS-010
- [x] 界面测试：视图模型单测 + `egui_kittest`；性能用例：灌入 10 万条流量测列表滚动与过滤 —— FR-VIEW-002
- [x] `mitmora-mcp`（内置插件，把各插件的 `mitmora.mcp*` 扩展暴露为 MCP 能力）：除导入/导出外的全部工具、只读模式、禁止修改的选项、默认开启的访问令牌、
      `Host`/`Origin` 校验 —— FR-MCP-001~005
- [x] 界面里的 MCP 开关、一键复制接入配置；`mitmora run --mcp` —— FR-MCP-001
- [x] 界面与 MCP 共用服务层：agent 的操作实时反映在界面上 —— FR-MCP-006
- [x] MCP 集成测试：用 rmcp 客户端连 `127.0.0.1:0` 上的服务，列出工具并调用；令牌缺失或 `Origin` 不符时被拒绝

## M6 外部插件（ADR-0010）

- [x] 资源插件：语言包、主题、快捷键方案、规则包的加载与校验 —— FR-PLUG-011/012
- [x] QuickJS 脚本运行时：每插件独立线程、内存与时间上限、权限化 API（流量、存储、受限 fetch、通知）—— FR-PLUG-006/008
- [x] 脚本插件可扩展：流量钩子、内容视图、动作、界面组件、MCP 工具/提示词/资源、CLI 命令、消息总线订阅
      —— FR-PLUG-003/005/009
- [ ] 数据类扩展接到产品入口 —— FR-PLUG-007。已声明但尚未接通的见 REQUIREMENTS 的“插件扩展点能力矩阵”：
      规则类型、包体编解码、过滤谓词、导入、“复制为”目前只能注册，插件页会给出提示；导出器已可通过
      MCP `export_with_plugin` 使用
- [x] `.mitmora-plugin` 打包、从文件/URL 安装、权限确认、卸载、动态加载/卸载（无需重启）—— FR-PLUG-010
- [x] 插件管理页（启用/禁用/排序/设置/日志）、插件仓库（自定义仓库 URL、手动检查更新）—— FR-PLUG-013/014
- [x] 开发体验：TypeScript 类型定义、插件模板、示例插件（按域名改写接口返回、日语语言包、主题）、
      `mitmora run --plugin <目录>` 热重载 —— FR-PLUG-015
- [x] 性能用例：装 10 个插件（其中大部分 `match` 不命中）时，转发延迟仍满足 NFR-PERF-001

## M7 桌面版与 Windows 集成

- [x] `mitmora-platform`：SystemProxy（含恢复记录、异常退出恢复）、CertTrust、NetInfo、Elevation、
      SingleInstance —— FR-SYS-001/002/004/005、FR-TLS-009
- [x] 自动链式上游（检测已有系统代理）—— FR-MODE-004
- [x] `mitmora-desktop`：托盘、关闭到托盘、单实例激活已有窗口 —— FR-SYS-003/004
- [x] 便携版与安装版共用当前用户的数据目录 —— FR-SYS-008
- [x] CA 的 `.p12` 文件（`mitmproxy-ca.p12`、`mitmproxy-ca-cert.p12`）—— FR-TLS-001 余项
- [x] 新手引导 —— FR-UI-005；`mitmora cert …`、`mitmora selftest` —— FR-CLI-005
- [x] release 工作流首次跑通：`v1.0.0-rc.1`、`v1.0.0-rc.2` 预发布已产出便携 exe、安装包、MSI 与 CLI 压缩包，SHA256 校验通过

## M8 WireGuard 与本机抓包（复用 mitmproxy_rs）

- [x] 技术验证：固定 mitmproxy_rs commit，在 Windows x64 用本工作区工具链编译；ADR-0003 记录版本与补丁
- [x] `mitmora-capture` WireGuard：密钥文件兼容、绑定地址、客户端配置与二维码 —— FR-MODE-007/008
- [x] UDP/DNS 流量记录 —— FR-PROTO-007
- [x] ADR-0008 重定向器分发形式；本机抓包（进程选择、提权、WinDivert 内嵌释放）—— FR-MODE-009
- [x] 手动验证清单已写入 [manual-tests.md](manual-tests.md)。手机扫码、全局 VPN 与真实 WinDivert 驱动验证在该清单中单独记录。

## M9 文件格式

- [x] `mitmora-formats::mitm`：tnetstring、与 mitmproxy 12.x 格式互通；用 mitmproxy 12.2.3 双向验证，12.0.0 与 12.1.0 也能读取导出夹具 —— FR-FILE-001
- [x] HAR 1.2 导入导出（`mitmora-formats::har`，mitmproxy 12.2.3 对照夹具）、`FlowService::export_har`/`import_har`，桌面版导出范围（所选/筛选结果/全部）、文件对话框与拖放导入 —— FR-FILE-002/003
- [x] CLI `run -r` 离线读取、`run -w` 逐条保存已完成流量 —— FR-CLI-004
- [x] MCP `import_flows` / `export_flows` 支持 `.mitm` 和 HAR —— FR-MCP-002

## M10 1.0 打磨与发布

- [x] [性能基准](benchmarks.md)：延迟、并发、流式吞吐（对照理想中继）、10 万行列表、CLI 启动与单条流量超预算策略 —— NFR-PERF-001~006
- [ ] 桌面端实测：显示帧率、桌面进程启动与空闲 CPU（需要真实桌面会话，步骤见 [manual-tests.md](manual-tests.md)）
- [x] 侧栏提供抓包流量、抓包方式、插件和设置。「设置 → 关于」在打开时检查正式更新，并显示新版本更新日志；插件页内置[官方插件仓库](https://github.com/nomukii/Mitmora-Plugins)。
- [x] 七个 fuzz 目标已运行并完成[安全自查](security-review.md)。
- [x] 已接入可选的 Windows 签名与产物验证，并补齐[发布说明](release-notes-1.0.0.md)和[用户指南](user-guide.md)。实际签名由发布环境配置证书后执行。
- [x] 抓包页按窗口宽度放置详情，请求和响应分标签；统一搜索框与过滤输入。
- [x] [1.0.0 GitHub Release](https://github.com/nomukii/Mitmora/releases/tag/v1.0.0)

## M11 插件系统补全（第一批）

插件系统声明的扩展点大多还没有接到宿主程序上。这一批先补插件最常用的能力，每项都配一个真实插件验证。

- [x] 插件读取流量：`mitmora.flows.list/get/har`，包体解码后给出文本或 base64 —— FR-PLUG-017
- [x] 界面扩展接入：插件动作出现在流量右键菜单与详情工具栏，动作可返回通知、复制、保存文件；详情标签页渲染插件的声明式界面；通知改为浮动通知，剪贴板可写 —— FR-PLUG-005
- [x] 插件可选注册独立工具页，入口位于左侧「插件」下方。脱敏 HAR 工具页支持导出所选或最近的 HTTP 流量 —— FR-PLUG-005
- [x] 内容视图接入包体视图选择器，按 `contentTypes` 自动选用 —— FR-PLUG-007
- [x] 插件动作搜索、主工具栏动作和流量导航。流量对比工具可打开原始流量、应用筛选、保存插件设置
- [x] 插件列与按列筛选，GraphQL 插件显示操作名称
- [x] SSE 和 NDJSON 实时查看，独立后台任务进度和取消，脱敏 HAR 预览后保存
- [x] 发布 Token 解码、GraphQL、脱敏导出、SSE/大模型流查看和流量对比插件至官方仓库

## 1.0 之后（候选）

插件签名与官方市场（FR-PLUG-016）、WASM 插件运行时、服务端回放、HTTP/3、DNS/TUN 模式、mTLS、Linux/macOS 打包、自动保存会话、开机自启。
