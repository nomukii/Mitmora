# Mitmora 需求文档

> 状态：v0.3 草案（2026-12-09，ADR-0009 原生界面 + MCP；ADR-0010 插件系统）。需求编号一经发布不复用；废弃的需求标记为“已废弃”保留。

## 1. 背景

mitmproxy 是成熟的开源拦截代理，但核心逻辑是 Python：分发需要 Python 运行时，
打成单个 exe 时体积大、启动慢、依赖脆弱；官方 Web 界面偏工具化，没有中文，
Windows 上的系统代理、证书安装、手机抓包等环节需要用户自己处理。

Mitmora 是一个全新的开源项目，用 Rust 从头编写原生抓包软件：以 mitmproxy 为技术参考，
直接复用 mitmproxy_rs 里的 Rust 组件，把 Python 核心代理逻辑用 Rust 重写，
最终产出不依赖 Python 的单文件 exe 和安装包。

## 2. 目标与非目标

### 2.1 目标

- G1：原生 Rust 实现的 HTTP(S)/HTTP2/WebSocket 拦截代理，功能覆盖日常抓包调试场景。
- G2：中文优先、现代化的原生图形界面（同时提供英文），上手无需命令行；不提供 Web 界面。
- G3：Windows 上开箱即用：一键设置系统代理、一键安装证书、手机扫码通过 WireGuard 抓包、
  按进程本机抓包。
- G4：与 mitmproxy 生态兼容：CA 证书、流量文件、过滤语法、常用选项名，
  老用户可以直接迁移证书和会话。
- G5：原生支持 MCP：内置 MCP 服务器，其他 agent 可以直接查询和操作流量；MCP 是唯一的对外程序接口。
- G6：开源项目质量：模块化、低耦合、测试充分、文档齐全、CI 自动构建发布。
- G7：支持以插件扩展功能、界面、语言包和主题。外部插件可打包分享和安装，内置插件随应用分发。

### 2.2 非目标

- 不兼容 mitmproxy 的 Python 插件（addon 脚本）。脚本扩展另行设计（P2）。
- 不做终端 TUI（mitmproxy console）。无界面场景由 CLI 覆盖。
- 首个正式版不做 Linux/macOS 安装包（核心 crate 保持跨平台可编译，平台功能后续补）。
- 不做 HTTP 连接池、负载均衡等生产网关能力。
- 不做“绕过证书固定（pinning）”类的应用破解功能。

## 3. 用户与场景

| 用户 | 典型场景 |
| --- | --- |
| 前端/客户端开发 | 看浏览器或 App 的接口请求，改响应调试，Map Local 替换线上文件 |
| 测试工程师 | 拦截修改请求、重放、导出 HAR 附在缺陷单上 |
| 移动端开发 | 手机扫码连 WireGuard，抓 App 流量，不用手动配 Wi-Fi 代理 |
| 安全/逆向学习者 | 看 TLS 握手信息、WebSocket 消息、按进程抓包 |
| AI 辅助调试 | 让 AI 客户端通过 MCP 查询、标记、重放流量 |

## 4. 优先级与里程碑

- **P0**：1.0 必须有。**P1**：1.0 应该有，可在 1.x 补齐。**P2**：以后再说。
- 每条需求标注计划里程碑（M1–M10，见 ROADMAP.md）。

## 5. 功能需求

### 5.1 代理模式（FR-MODE）

| 编号 | 需求 | 优先级 | 里程碑 |
| --- | --- | --- | --- |
| FR-MODE-001 | 常规代理（regular）：HTTP 代理 + `CONNECT` 隧道，默认监听 `127.0.0.1:8080` | P0 | M1/M2 |
| FR-MODE-002 | 同时运行多个模式实例（如常规代理 + WireGuard），每个可单独启停 | P0 | M4 |
| FR-MODE-003 | 上游代理（upstream）：所有流量转发到上游 HTTP 代理，支持上游认证 | P0 | M4 |
| FR-MODE-004 | 自动链式上游：启用系统代理前若已存在系统代理（如 `127.0.0.1:10809`），可选择把它作为上游，避免断网。串联时用同一监听地址上的 upstream 模式替换正在运行的 regular 模式（系统代理无需改动），启动失败则恢复原模式 | P1 | M7 |
| FR-MODE-005 | 反向代理（reverse）：`reverse:https://mitmora.com` | P1 | M4 |
| FR-MODE-006 | SOCKS5 代理 | P1 | M4 |
| FR-MODE-007 | WireGuard 模式：复用 mitmproxy_rs；界面显示客户端配置二维码 | P0 | M8 |
| FR-MODE-008 | WireGuard 绑定地址选择：列出本机局域网地址（带默认网关的排前），默认只监听选中地址；监听所有网卡时提示“开着全局 VPN 时手机可能收不到回应” | P0 | M8 |
| FR-MODE-009 | 本机进程抓包（local）：复用 mitmproxy_rs Windows 重定向器，按进程名/PID 选择，需管理员权限时单独提权。选择器按软件（可执行文件名）分组，可搜索；勾选软件抓取它的全部进程（含之后启动的），展开后可只勾选某个 PID，支持多选，也可添加尚未运行的软件名 | P1 | M8 |
| FR-MODE-010 | DNS 模式、TUN 模式 | P2 | — |
| FR-MODE-011 | 模式规格字符串与 mitmproxy 兼容：`regular@8080`、`upstream:http://host:port`、`wireguard@192.168.1.2:51820`、`local:chrome` 等 | P0 | M4 |

验收要点：
- 每个模式有独立状态（未启动/运行中/失败+原因），界面显示真实监听地址（通配地址显示
  “所有网卡 · 本机 127.0.0.1:端口 · 局域网 x.x.x.x:端口”）。
- 端口被占用、权限不足等失败要给出可读原因，不能静默失败。

### 5.2 协议支持（FR-PROTO）

| 编号 | 需求 | 优先级 | 里程碑 |
| --- | --- | --- | --- |
| FR-PROTO-001 | HTTP/1.0、1.1，包括 keep-alive、chunked、`Expect: 100-continue`、`Upgrade` | P0 | M1 |
| FR-PROTO-002 | 保留原始头部顺序和大小写，原样转发（不规范化） | P0 | M1 |
| FR-PROTO-003 | HTTP/2（客户端和服务端两侧，ALPN 协商），流量按 stream 拆成独立流量记录 | P0 | M3 |
| FR-PROTO-004 | WebSocket：记录每条消息（方向、类型、时间、内容），支持拦截/修改消息（P1） | P0 | M3 |
| FR-PROTO-005 | 内容解码：gzip、deflate、br、zstd，展示解码后内容，转发保持原编码 | P0 | M3 |
| FR-PROTO-006 | 非 HTTP 的 TCP 流量：透传并记录（TCP 流量记录，按消息块展示） | P1 | M3 |
| FR-PROTO-007 | UDP / DNS 流量记录（WireGuard/本机模式下） | P1 | M8 |
| FR-PROTO-008 | 大包体流式转发：超过 `stream_large_bodies` 的包体不缓存全量，只记录前 N KB | P0 | M3 |
| FR-PROTO-009 | HTTP/3（QUIC） | P2 | — |
| FR-PROTO-010 | gRPC / gRPC-Web 识别与展示（依赖 FR-VIEW-004 的 protobuf 视图） | P1 | M5 |

### 5.3 TLS 与证书（FR-TLS）

| 编号 | 需求 | 优先级 | 里程碑 |
| --- | --- | --- | --- |
| FR-TLS-001 | 首次启动生成根 CA；文件格式与 mitmproxy 兼容（`mitmproxy-ca.pem` 私钥+证书、`-ca-cert.pem/.cer/.p12`） | P0 | M2 |
| FR-TLS-002 | 导入已有 mitmproxy CA（默认检测 `~/.mitmproxy`），复制而非移动 | P0 | M2 |
| FR-TLS-003 | 按 SNI/Host 动态签发站点证书，带缓存；可选先连上游取真实证书的 SAN/CN（`upstream_cert`） | P0 | M2 |
| FR-TLS-004 | `ignore_hosts` / `allow_hosts`（正则，与 mitmproxy 语义一致）：命中忽略的连接不解密，直接透传 | P0 | M2 |
| FR-TLS-005 | 读取 ClientHello（SNI、ALPN、版本、密码套件）后再决定是否拦截；ClientHello 信息在流量详情中展示 | P0 | M2 |
| FR-TLS-006 | 客户端握手失败（多为证书固定或未信任 CA）时记录事件，并在界面提示“一键加入忽略列表”。提示是工具栏上的警告角标（主机数），点开列出每个主机，可逐个忽略或“全部忽略提示”，不占用流量列表的空间 | P1 | M5 |
| FR-TLS-007 | `ssl_insecure`：不校验上游证书；默认校验（使用系统根证书 + 内置 webpki 根） | P0 | M2 |
| FR-TLS-008 | 客户端证书（mTLS 到上游） | P2 | — |
| FR-TLS-009 | Windows 一键安装 CA 到“当前用户-受信任的根证书颁发机构”，可卸载；不要求管理员 | P0 | M7 |
| FR-TLS-010 | 证书下载页：手机/电脑经代理访问 `http://mitmora.local/`（并静默兼容 `mitm.it`）可下载 CA 和安装说明 | P1 | M5 |

### 5.4 流量查看（FR-VIEW）

| 编号 | 需求 | 优先级 | 里程碑 |
| --- | --- | --- | --- |
| FR-VIEW-001 | 流量列表：实时追加，列依次为序号（前面显示标记或“已拦截”图标）、方法、状态码、URL（域名 + 路径）、大小、耗时、时间，类型列默认隐藏；列可显示/隐藏、排序，窗口窄时按优先级自动收起次要列；Ctrl/Shift 多选、Ctrl+A 全选，右键对所选批量导出 HAR、删除 | P0 | M5 |
| FR-VIEW-002 | 10 万条流量时列表滚动、筛选不卡顿（见 NFR-PERF） | P0 | M5 |
| FR-VIEW-003 | 详情：请求/响应头、包体、Cookie、查询参数、表单、时间线（DNS/连接/TLS/首字节/完成）、连接与 TLS 信息；窗口宽度 ≥ 1100 时详情在列表右侧（列表保持完整高度），更窄时在列表下方全宽显示；分隔条可拖动、可一键最大化，Esc 还原。请求、响应是两个独立标签，默认打开请求，概览（含标记与备注）放在最后；URL 单独一行显示完整内容，可选中复制 | P0 | M5 |
| FR-VIEW-004 | 包体视图：自动识别 JSON、XML/HTML、表单、图片、JavaScript/CSS、protobuf、msgpack、十六进制；可手动切换 | P0 | M5 |
| FR-VIEW-005 | 过滤：兼容 mitmproxy 过滤语法（`~d`、`~u`、`~m`、`~c`、`~h`、`~b`、`~t`、`~q`、`~s`、`~websocket`、`!`、`&`、`|`、括号），语法错误给出位置提示。与全文搜索共用工具栏上的一个搜索框：以 `~`、`!` 或 `(` 开头按过滤表达式处理，其余文字按全文搜索 | P0 | M4/M5 |
| FR-VIEW-006 | 快捷筛选：按类型（XHR/JS/CSS/图片/WS）、按主机（左侧域名列表：每个域名的流量数与错误数，按最近活动或名称排序，可搜索、置顶，单击只看该域名、Ctrl+单击多选）、只看错误 | P1 | M5 |
| FR-VIEW-007 | 全文搜索（URL、头、包体），大包体只搜已缓存部分 | P1 | M5 |
| FR-VIEW-008 | WebSocket 消息列表视图 | P0 | M5 |
| FR-VIEW-009 | 两条流量对比（diff） | P1 | M5 |
| FR-VIEW-010 | 复制为 cURL / 原始 HTTP / fetch / Python requests | P1 | M5 |

### 5.5 流量操作（FR-ACT）

| 编号 | 需求 | 优先级 | 里程碑 |
| --- | --- | --- | --- |
| FR-ACT-001 | 拦截（断点）：按过滤表达式拦截请求或响应，暂停后可编辑头/包体/状态码，再放行或丢弃；支持全部放行 | P0 | M4/M5 |
| FR-ACT-002 | 重放请求（客户端重放），可编辑后重放 | P0 | M4/M5 |
| FR-ACT-003 | 复制流量、还原修改、删除、清空 | P0 | M5 |
| FR-ACT-004 | 标记（多种标记）和备注 | P1 | M5 |
| FR-ACT-005 | 服务端回放（用已保存的响应应答匹配请求） | P2 | — |

### 5.6 规则与改写（FR-RULE）

| 编号 | 需求 | 优先级 | 里程碑 |
| --- | --- | --- | --- |
| FR-RULE-001 | Map Local：匹配请求用本地文件/目录应答 | P0 | M4 |
| FR-RULE-002 | Map Remote：改写请求目标地址 | P0 | M4 |
| FR-RULE-003 | 修改请求/响应头（增删改） | P0 | M4 |
| FR-RULE-004 | 修改包体（正则替换） | P1 | M4 |
| FR-RULE-005 | 屏蔽请求（返回指定状态码或直接断开） | P1 | M4 |
| FR-RULE-006 | anticache、anticomp、sticky cookie（一个实例共享一个 Cookie 罐，只适合单人调试；遵守 `Max-Age`/`Expires` 与 `Secure`） | P1 | M4 |
| FR-RULE-007 | 规则有启用开关、顺序、导入/导出（JSON/TOML），规则写法与 mitmproxy 对应选项语法兼容 | P1 | M5 |
| FR-RULE-008 | ~~脚本扩展（候选 Rhai 或 WASM）~~（已废弃：由插件系统 FR-PLUG-* 取代，ADR-0010） | — | — |

### 5.7 会话与文件（FR-FILE）

| 编号 | 需求 | 优先级 | 里程碑 |
| --- | --- | --- | --- |
| FR-FILE-001 | 读写 mitmproxy 流量文件（tnetstring 格式），读取 mitmproxy 12.x 生成的文件，写出的文件 mitmproxy 12.x 能打开 | P0 | M9 |
| FR-FILE-002 | 导入/导出 HAR 1.2（界面：工具栏 HAR 菜单、把 .har 文件拖进窗口） | P0 | M9 |
| FR-FILE-003 | 导出选中流量 / 筛选结果 / 全部 | P0 | M9 |
| FR-FILE-004 | 可选自动保存会话，崩溃后可恢复 | P2 | — |

### 5.8 系统集成（FR-SYS，Windows）

| 编号 | 需求 | 优先级 | 里程碑 |
| --- | --- | --- | --- |
| FR-SYS-001 | 一键开关系统代理；开启前保存原设置，关闭/退出时恢复原设置 | P0 | M7 |
| FR-SYS-002 | 异常退出后下次启动检测到“系统代理仍指向 Mitmora”，自动或提示恢复 | P0 | M7 |
| FR-SYS-003 | 系统托盘：显示状态、开关系统代理、打开窗口、退出 | P1 | M7 |
| FR-SYS-004 | 单实例：再次启动时激活已有窗口 | P1 | M7 |
| FR-SYS-005 | 列出局域网地址（排除回环、链路本地；带默认路由的排前） | P0 | M7 |
| FR-SYS-006 | ~~WebView2 缺失时自动退回系统浏览器打开界面~~（已废弃：原生界面不依赖 WebView2，ADR-0009） | — | — |
| FR-SYS-007 | 开机自启 | P2 | — |
| FR-SYS-008 | 数据目录：便携版与安装版均使用 `%APPDATA%\Mitmora` | P0 | M7 |

### 5.9 MCP 服务器（FR-MCP）

| 编号 | 需求 | 优先级 | 里程碑 |
| --- | --- | --- | --- |
| FR-MCP-001 | 内置 MCP 服务器（Streamable HTTP，默认 `127.0.0.1:8000/mcp`，可改端口），桌面版界面一键开关、一键复制接入配置；CLI 用 `mitmora run --mcp` 开启 | P0 | M5 |
| FR-MCP-002 | 工具集与 mitmproxy-MCP `addon.py` 对齐：list/get/count/diff 流量、标记/备注、拦截与放行/丢弃、重放/复制/还原/删除/清空、导入/导出、列出/读取/设置选项。`get_flow` 对 TCP/UDP 返回各条消息内容（文本或 base64），对 DNS 返回解码后的问题与应答记录；`list_flows` 中的 DNS 流量带查询摘要。`update_flow` 等工具的非法参数返回 `invalid_params` 并指出字段，不静默丢弃。`list_exporters`/`export_with_plugin` 调用插件的 `mitmora.exporter`。插件提示词和资源可列出也可读取（`prompts/get`、`resources/read`）。只读会话只开放声明 `readOnly: true` 且没有 `flows: write`、存储和 fetch 权限的插件工具 | P0 | M5/M9 |
| FR-MCP-003 | 只读模式：只暴露查询类工具 | P0 | M5 |
| FR-MCP-004 | `set_option` 禁止修改高风险选项（模式、监听地址/端口、证书目录、`ignore_hosts`/`allow_hosts`） | P0 | M5 |
| FR-MCP-005 | 访问令牌：默认开启，接入配置里自带令牌；可在设置中关闭（关闭时界面提示风险）。原为“可选访问令牌 P1”，按 ADR-0009 提升 | P0 | M5 |
| FR-MCP-006 | 界面与 MCP 走同一服务层：agent 的标记、拦截放行、重放等操作实时反映在界面上，反之亦然 | P0 | M5 |

### 5.10 命令行（FR-CLI）

| 编号 | 需求 | 优先级 | 里程碑 |
| --- | --- | --- | --- |
| FR-CLI-001 | `mitmora run`：无界面运行，`--mode`、`--listen`、`--set key=value`（选项名兼容 mitmproxy） | P0 | M1 |
| FR-CLI-002 | 控制台输出流量摘要（类似 mitmdump），支持过滤表达式 | P0 | M1/M4 |
| FR-CLI-003 | ~~`--web` 同时开启 Web 界面（浏览器访问）~~（已废弃：不提供 Web 界面，ADR-0009；CLI 用 `--mcp` 开启 MCP，见 FR-MCP-001） | — | — |
| FR-CLI-004 | `-w file` 保存流量，`-r file` 读取流量 | P1 | M9 |
| FR-CLI-005 | `mitmora cert export/install/uninstall`、`mitmora selftest` | P1 | M7 |

### 5.11 设置与国际化（FR-UI）

| 编号 | 需求 | 优先级 | 里程碑 |
| --- | --- | --- | --- |
| FR-UI-001 | 设置页：常用选项分组展示，高级选项列表可搜索 | P0 | M5 |
| FR-UI-002 | 中文/英文切换，默认跟随系统；语言以语言包插件提供（zh-CN、en 内置），安装语言包即可增加语言 | P0 | M5 |
| FR-UI-003 | 浅色/深色主题，跟随系统 | P1 | M5 |
| FR-UI-004 | 键盘快捷键（清空、暂停记录、拦截开关、搜索） | P1 | M5 |
| FR-UI-005 | 新手引导：证书安装、系统代理、手机抓包三步 | P1 | M7 |
| FR-UI-006 | 现代化原生界面（egui，ADR-0009）：统一主题（配色、圆角、间距、字号）、图标，不使用框架默认皮肤；中文用系统字体渲染，支持中文输入法 | P0 | M5 |
| FR-UI-007 | 侧栏导航：上方抓包流量、抓包方式、插件；下方语言、主题、关于、设置。只用图标，名称在悬停提示与无障碍标签里；MCP 只在设置页 | P0 | M10 |
| FR-UI-008 | 「关于」为设置最后一项。进入时查询 GitHub 最新正式版本，也可手动检查。发现新版时显示更新日志，检查按钮变为「更新」。Windows x64 发布包可在点击后下载并校验适配的包，正常退出、安装、重启；检查和下载失败可重试 | P1 | M10 |
| FR-UI-009 | 设置跨重启保留：桌面版把用户改过的选项、插件启用/顺序/自定义仓库、主题、语言、置顶域名、域名排序、关闭到托盘和 MCP 表单写入数据目录的 `settings.json`（原子替换；损坏时另存为 `settings.invalid.json` 并用默认值）。拦截开关和 MCP 智能体改的选项只在本次运行有效 | P0 | M10 |
| FR-UI-010 | 操作结果与错误以浮动通知显示在窗口右上角，任何页面都可见：普通提示 3 秒后消失，错误保留 10 秒，可手动关闭。地址、错误信息、详情中的值等文字可选中复制 | P0 | M10 |

### 5.12 插件系统（FR-PLUG，ADR-0010）

核心和插件可声明扩展点。内置插件和外部插件通过扩展点提供功能。

| 编号 | 需求 | 优先级 | 里程碑 |
| --- | --- | --- | --- |
| FR-PLUG-001 | 插件描述文件 `plugin.json`：id、名称、版本、作者、说明、图标、兼容的插件 API 版本范围、必选/可选依赖、扩展、动作、权限；加载前校验并给出可读错误。id 用反向域名：`mitmora.*` 只给内置插件；`com.mitmora.*` 是官方插件命名空间，只能安装官方仓库索引里列出的安装包（id、版本、SHA-256 都要一致），目录安装一律拒绝；第三方插件用自己的域名（没有域名可用 `io.github.<用户名>.*`） | P0 | M4 |
| FR-PLUG-002 | 扩展点模型：核心定义 `mitmora.*` 扩展点；插件可以声明自己的扩展点供其他插件扩展；依赖解析决定加载顺序，缺少必选依赖则不加载并说明原因 | P0 | M4 |
| FR-PLUG-003 | 流量钩子扩展（`mitmora.flowHook`）：全部钩子；可修改请求/响应、返回模拟响应、改写目标、断开、挂起等待用户拦截编辑；必须声明 `match` 过滤表达式，只对命中流量调用 | P0 | M4/M6 |
| FR-PLUG-004 | 内置插件：MCP、规则引擎、拦截、证书下载页以内置插件实现，可在插件管理里停用，停用后对应的设置、入口和服务一并消失或关闭。zh-CN/en 两种界面语言和浅色/深色主题属于软件本体，不作为插件出现，也不能停用；其他语言和主题由插件提供 | P0 | M4/M5 |
| FR-PLUG-005 | 界面扩展：动作与动作组（主工具栏、菜单、流量右键菜单、详情工具栏）、快捷键、全局动作搜索、工具窗口、详情标签页、列表列、状态栏项、设置页、通知；界面由宿主组件声明式组合，按当前主题渲染 | P0 | M5/M6 |
| FR-PLUG-006 | 脚本插件：JavaScript（可用 TypeScript 编写后打包），QuickJS 沙箱，每个插件独立运行时 | P0 | M6 |
| FR-PLUG-007 | 数据类扩展：规则类型、包体编解码（如解密 App 自定义加密的接口数据，编辑后自动重新加密）、内容视图、过滤谓词、导入/导出格式、“复制为”生成器 | P0 | M6 |
| FR-PLUG-008 | 权限与隔离：安装时显示权限清单、`match` 范围和依赖并需确认；内存与单次调用时间上限，超时或异常时本次修改作废、流量照常继续；连续失败自动停用并通知；无文件系统/进程/原始 socket 访问；`fetch` 只能访问声明的主机 | P0 | M6 |
| FR-PLUG-009 | 集成扩展：插件提供的 MCP 工具/提示词/资源自动出现在内置 MCP 服务器；插件 CLI 子命令；订阅消息总线事件（流量、选项、模式、插件状态） | P0 | M6 |
| FR-PLUG-010 | 打包与安装：`.mitmora-plugin`（zip）；从文件（系统文件对话框或拖进窗口）、插件仓库安装；仓库安装前按索引里的 SHA-256 校验（官方仓库必须提供），单个安装包上限 32 MiB；安装前一律显示权限确认；卸载同时删除插件存储；安装、卸载、启用、禁用无需重启 | P0 | M6 |
| FR-PLUG-011 | 资源插件：语言包（Fluent `.ftl`，可覆盖核心和其他插件的文案）、主题（设计令牌 JSON）、快捷键方案 | P0 | M5/M6 |
| FR-PLUG-012 | 规则包：一组拦截/改写规则 + 内嵌的响应文件打成资源插件，安装后即可对指定域名的接口生效，无需写代码 | P0 | M4/M6 |
| FR-PLUG-013 | 插件管理页：「已安装」与「插件仓库」两个标签页；已安装页可启用/禁用、排序、查看权限和日志；仓库页列出官方与自定义仓库的插件，按已装版本显示安装/更新/已安装/不兼容；「从文件安装」是标签栏上的一个按钮 | P0 | M6 |
| FR-PLUG-014 | 插件仓库：内置官方仓库（列表第一行，不可移除，不写入用户配置），支持添加自定义仓库 URL（JSON 索引）；检查更新需用户手动触发或开启 | P1 | M6 |
| FR-PLUG-015 | 开发体验：TypeScript 类型定义、插件模板、示例插件、开发模式热重载（`mitmora run --plugin <目录>`） | P1 | M6 |
| FR-PLUG-016 | 插件签名与官方插件市场 | P2 | — |
| FR-PLUG-017 | 插件读取流量：声明 `flows` 权限（`read`/`write`）的脚本可用 `mitmora.flows.list(过滤表达式, 数量)` 查询最新的流量摘要（单次最多 1000 条）、`get(id)` 取完整请求与响应、`har(ids)` 导出 HAR；钩子和 `get` 给出的包体都按 `Content-Encoding` 解码，文本给 `bodyText`，二进制给 `bodyBase64`（上限 2 MiB） | P0 | M11 |
| FR-PLUG-018 | 插件界面接入（插件 API 1.1，用到这些能力的插件声明 `"apiVersion": "^1.1"`）：`plugin.json` 中分组为 `FlowContextMenu`/`FlowDetailToolbar` 的动作出现在流量右键菜单（多选时作用于所选流量）与详情工具栏，`onAction` 可返回 `notify`（浮动通知）、`copy`（复制）、`saveFile`（通过保存对话框写文件）；`mitmora.flowDetailTab` 在详情标签栏显示，内容由 `onUiRender` 返回的声明式界面绘制，按钮回调 `onAction`；`mitmora.contentView` 出现在包体视图选择器，声明 `contentTypes` 的视图在「自动」模式下优先使用；插件调用在后台执行；`mitmora.notify` 显示为浮动通知，`mitmora.clipboard.write` 写入系统剪贴板 | P0 | M11 |
| FR-PLUG-019 | 插件生命周期统一判定：插件只有在本身已加载、未被停用、未因连续出错被自动停用、必选依赖都可用时才算可用。界面入口（动作、标签页、工具页、列、内容视图、语言、主题、快捷键）、MCP 工具、规则与流量钩子、内置功能入口都按同一判定显示或生效；插件停用、卸载、重新加载或自动停用后，之前发出的调用结果一律丢弃，不会写回界面；自动停用会通知界面立即刷新，并在无关的插件变更后保持停用，直到用户重新启用；新增插件自动遵循这套规则 | P0 | M11 |

### 插件扩展点能力矩阵

“已接通”表示有产品入口真正调用插件注册的回调；“仅声明”的扩展点可以注册，插件页会显示提示，产品流程暂不调用。

| 扩展点 | 状态 | 产品入口 |
| --- | --- | --- |
| `mitmora.flowHook` | 已接通 | 代理各阶段钩子 |
| `mitmora.rule` | 已接通 | 规则引擎 |
| `mitmora.contentView` | 已接通 | 包体视图选择器 |
| `mitmora.flowDetailTab`、`mitmora.toolWindow`、`mitmora.settingsPage`、`mitmora.flowColumn` | 已接通 | 桌面界面 |
| `mitmora.mcpTool`、`mitmora.mcpPrompt`、`mitmora.mcpResource` | 已接通 | MCP 工具、提示词、资源（列出和读取） |
| `mitmora.exporter` | 已接通 | MCP `list_exporters`、`export_with_plugin` |
| `mitmora.cliCommand`、`mitmora.listener` | 已接通 | CLI 子命令、消息总线 |
| `mitmora.ruleType`、`mitmora.bodyCodec`、`mitmora.filterPredicate`、`mitmora.importer`、`mitmora.codeGenerator` | 仅声明 | 暂无 |

## 6. 兼容性清单（与 mitmproxy）

| 项 | 要求 |
| --- | --- |
| CA 文件 | 读写 `mitmproxy-ca.pem`（PEM 私钥+证书）、`mitmproxy-ca-cert.pem/.cer/.p12`、`mitmproxy-dhparam.pem` 可忽略 |
| WireGuard 密钥 | 读写 mitmproxy 的 `wireguard.conf`（JSON：`server_key`、`client_key`） |
| 流量文件 | tnetstring，读写 mitmproxy 12.x 的 `FLOW_FORMAT_VERSION = 21` |
| 过滤语法 | `mitmproxy/flowfilter.py` 中的全部表达式 |
| 选项名 | 同名同义：`listen_host`、`listen_port`、`mode`、`ignore_hosts`、`allow_hosts`、`ssl_insecure`、`upstream_cert`、`http2`、`websocket`、`rawtcp`、`tcp_hosts`、`show_ignored_hosts`、`stream_large_bodies`、`body_size_limit`、`anticache`、`anticomp`、`showhost`、`map_local`、`map_remote`、`modify_headers`、`modify_body`、`block_list`、`intercept` 等 |
| 模式规格 | 与 `mitmproxy/proxy/mode_specs.py` 一致 |

## 7. 非功能需求

### 7.1 性能（NFR-PERF）

- NFR-PERF-001：本机回环测试下，代理转发小请求的额外延迟 p50 < 1 ms、p99 < 5 ms。
- NFR-PERF-002：支持 ≥ 2000 并发连接不报错。
- NFR-PERF-003：吞吐：本机回环下，大文件经代理流式下载 ≥ 理想 TCP 中继（两个套接字之间直接拷贝字节）的 80%。经代理时每个字节要多走一次回环协议栈，任何用户态代理都只有直连的一半左右，所以直连速度只记录作参考。
- NFR-PERF-004：界面在 10 万条流量时，列表滚动保持 60 fps 级流畅，过滤 < 500 ms。
- NFR-PERF-005：启动到可用 < 1 s（不含首次生成 CA），空闲 CPU ≈ 0。
- NFR-PERF-006：内存可控：默认最多保留 5 万条流量或包体总量 1 GB（可配置），超出按最旧淘汰。
- 性能指标用 `criterion` 基准和 `xtask bench` 场景脚本度量，CI 记录趋势（不作硬性门禁）。

### 7.2 安全（NFR-SEC）

- NFR-SEC-001：MCP 服务（程序唯一对外监听的管理接口）默认只监听 `127.0.0.1`，需访问令牌，校验
  `Host` 和 `Origin` 防 DNS 重绑定和 CSRF。
- NFR-SEC-002：CA 私钥文件只给当前用户读写权限（Windows ACL）；绝不上传、不写日志。
- NFR-SEC-003：所有网络输入解析不 panic、不无界分配（头部数量/长度、包体大小都有上限）；
  解析器有 fuzz 测试。
- NFR-SEC-004：依赖许可证与安全公告由 `cargo-deny` 在 CI 中检查。
- NFR-SEC-005：发布产物附 SHA256；配置了签名密钥时对 exe/安装包做代码签名。
- NFR-SEC-006：不收集任何遥测；检查更新（若有）需用户开启。

### 7.3 可靠性（NFR-REL）

- NFR-REL-001：单个连接出错不影响其他连接；任何连接任务 panic 被隔离并记录。
- NFR-REL-002：退出（含托盘退出、关机、Ctrl+C）时恢复系统代理。
- NFR-REL-003：配置文件损坏时备份后用默认值启动，并提示用户。

### 7.4 可移植与打包（NFR-PKG）

- NFR-PKG-001：Windows 10 1809+ / Windows 11 x64；不依赖 VC++ 运行库（静态 CRT）。
- NFR-PKG-002：产物：便携版单文件 exe、NSIS 安装包（默认当前用户安装，免管理员）、MSI 安装包、
  CLI zip。由 GitHub Actions 在打 tag 时自动构建并发布到 GitHub Releases。
- NFR-PKG-003：桌面版 exe 体积目标 < 30 MB。
- NFR-PKG-004：核心 crate 在 Linux/macOS 上可编译并通过测试（CI 覆盖 Linux）。

### 7.5 可维护性（NFR-MAINT）

- NFR-MAINT-001：crate 分层与依赖方向由 CI 强制检查。
- NFR-MAINT-002：新代码测试覆盖率 ≥ 80%。
- NFR-MAINT-003：公共 API 有文档；架构决策有 ADR。
- NFR-MAINT-004：~~前后端接口有 OpenAPI 描述，前端类型自动生成~~（已废弃：没有前后端分离，ADR-0009）。

## 8. 待决问题

| 问题 | 默认倾向 | 决定时机 |
| --- | --- | --- |
| ~~桌面壳选型~~ | 已决定：原生 egui/eframe，无 WebView（ADR-0009） | — |
| egui 渲染后端（glow/wgpu）、托盘实现 | 渲染后端看体积与 Win10 兼容性（界面 i18n 已定为 Fluent，ADR-0010） | M5 技术验证 |
| 本机抓包的重定向器：直接构建 mitmproxy_rs 的 redirector 二进制，还是在自己的 exe 里以子命令复用其库代码 | 先做技术验证，优先子命令（单文件） | M8 开始时 |
| 流量存储：纯内存 + 大包体落盘，还是 SQLite | 内存索引 + 包体超阈值落盘 | M1 写 ADR |
| 脚本扩展技术 | 未定（Rhai / WASM） | 1.0 之后 |
| 项目最终名称与商标检查 | 暂用 Mitmora | 首次公开发布前 |
