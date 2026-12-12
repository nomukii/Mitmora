# ADR-0010 插件系统与扩展点

- 状态：已接受
- 日期：2026-12-09
- 相关：FR-PLUG-*（取代 FR-RULE-008）、FR-MCP-*、FR-UI-*、ADR-0009、ARCHITECTURE.md §5

## 背景

Mitmora 通过插件扩展流量处理、桌面界面、语言包和主题。MCP 等功能随应用以内置插件提供，
外部插件可打包分享。插件在描述文件中按需声明扩展点、依赖和权限。

## 决策

### 1. 核心概念

| 概念 | 说明 |
| --- | --- |
| 插件描述文件 `plugin.json` | 记录 ID、版本、作者、资源、兼容范围、依赖、扩展、动作和权限 |
| 扩展点 | 定义带名称的数据或回调契约，宿主和插件均可声明 |
| 扩展 | 向扩展点提供资源、声明式数据或代码回调 |
| 动作与动作组 | 一次注册，可放入菜单、工具栏和右键菜单，也可在全局动作搜索中查找 |
| 消息总线 | 插件可订阅流量、选项、模式和插件状态变化 |
| 插件服务 | 插件向依赖它的插件提供 API |
| 依赖 `depends` | 必选依赖决定是否加载，可选依赖决定相应扩展是否启用 |
| 兼容范围 `compatibility` | 按宿主的插件 API 版本判断能否加载 |
| 内置插件 | 随程序发布，可在插件页面启用或禁用 |
| 外部插件 | 支持在应用运行期间安装、卸载、启用或禁用 |
| 插件仓库 | 应用通过官方或用户添加的 JSON 索引查询版本和安装包 |

### 2. 插件的三种形态，一个模型

| 形态 | 实现 | 例子 | 信任 |
| --- | --- | --- | --- |
| 内置插件 | Rust，编译进程序，由 `apps/` 组装时注册 | MCP 服务器、规则引擎、控制台输出、证书下载页、HAR/mitm 格式、内置内容视图、zh-CN/en 语言包、默认浅色/深色主题 | 完全信任 |
| 资源插件 | 只有描述文件和资源文件，没有代码 | 语言包、主题、快捷键方案、规则包（一组拦截/改写规则 + 内嵌的响应文件） | 无需代码沙箱，只校验资源 |
| 脚本插件 | JavaScript（可用 TypeScript 编写后打包），QuickJS 沙箱运行 | 用户编写和分享的功能插件 | 沙箱 + 权限清单 |

三种形态在“插件管理”页统一展示、启用/禁用、配置、查看日志。可以关掉的核心功能以内置插件实现（MCP、规则、
拦截、证书下载页），保证扩展点真的够用——核心自己就是第一批用户。停用插件必须真正生效：入口、设置和服务一并消失或关闭。
内置的 zh-CN/en 界面语言和浅色/深色主题是软件本体，不作为插件出现，因为它们无法被停用；其他语言和主题由插件提供。

### 3. 核心扩展点（`mitmora.*`，API v1）

流量与数据：

- `mitmora.flowHook`：流量钩子（`requestHeaders`、`request`、`responseHeaders`、`response`、`error`、
  `websocketMessage`、`tcpMessage`、`tlsClienthello`）。可修改请求/响应、直接返回模拟响应、改写目标、断开、
  挂起等待用户在界面里拦截编辑。必须声明 `match`（mitmproxy 过滤表达式），宿主只对命中的流量调用。
- `mitmora.rule` / `mitmora.ruleType`：规则包提供规则实例；脚本插件还可以注册新的规则类型，出现在规则编辑器里。
- `mitmora.bodyCodec`：自定义包体编解码。例如 App 自己加密的接口数据：查看时解密成可读 JSON，
  在拦截编辑里改完后自动重新加密再放行。
- `mitmora.contentView`：包体视图（输入字节和内容类型，输出结构化的行），出现在详情的视图切换里。
- `mitmora.filterPredicate`：新的过滤谓词，例如 `~jwt`、`~graphql <操作名>`，在过滤栏、规则、`match` 里都能用。
- `mitmora.exporter` / `mitmora.importer`：导入导出格式（如 Postman Collection、Charles 会话）。
- `mitmora.codeGenerator`：“复制为 …”生成器（内置 cURL、fetch、Python requests 也是这个扩展点的扩展）。

界面：

- `mitmora.action` + 动作组（`MainToolbar`、`MainMenu.*`、`FlowContextMenu`、`FlowDetailToolbar` 等）。
- `mitmora.toolWindow`：独立工具页，入口在左侧「插件」下方；`mitmora.flowDetailTab`：详情标签页；`mitmora.flowColumn`：列表列；
  `mitmora.statusBarWidget`：状态栏项；`mitmora.settingsPage`：设置页；`mitmora.notificationGroup`：通知。
- 界面由宿主提供的组件声明式组合（文本/Markdown、表格、表单、按钮、代码编辑器、键值列表、树、图表等，持续扩充），
  插件推送视图数据、接收事件回调，由 `mitmora-ui` 按当前主题渲染。插件**不能**直接调用 egui 绘制。
- `mitmora.locale`：语言包（Fluent `.ftl` 资源），覆盖核心和各插件的文案；插件自己的文案也用它提供多语言。
- `mitmora.theme`：主题（配色、圆角、间距、字体等设计令牌的 JSON）。
- `mitmora.keymap`：快捷键方案。

脚本插件按需声明扩展。要添加独立工具，在 `extensions["mitmora.toolWindow"]` 中写入
`{ "id": "report", "title": "报告", "icon": "chart" }`，并用 `mitmora.onUiRender("report", handler)`
返回声明式界面。宿主在打开工具时调用渲染函数，并传入 `toolWindowId`、所选 `flowIds` 和 `locale`。
标题可使用 Fluent 键，图标可省略。工具页在打开时快照所选流量。插件按自己的用途声明以下能力。

- 动作可加入 `FlowContextMenu`、`FlowDetailToolbar`、`MainToolbar`，也可用 Ctrl+Shift+P 搜索。
  声明 `requiresSelection` 可在没有选中流量时禁用动作。`onAction` 返回通知、复制、保存文件，或导航到原始流量、
  应用流量筛选及打开本插件的工具页。
- `mitmora.settingsPage` 从已安装插件的详情打开，以 `settingsPageId` 调用同一个 `onUiRender`。
  `form` 将文本、下拉选项和复选框的值按字段 ID 提交，`actionTable` 将所点行的值放在 `values.row`。
  配置持久化使用声明了 `storage` 权限的插件私有存储。
- `mitmora.flowColumn` 通过 `onFlowColumn` 批量计算字符串，列头和「更多 → 插件列」均可按值筛选。
  宿主在后台计算，只为可见行或待筛选行取值。
- SSE 和 NDJSON 响应从响应头之后开始转发。宿主在流打开期间提供最多 64 KiB 的包体前缀，
  内容视图和声明 `live: true` 的详情标签页可用同一份快照。
- 动作可返回 `job`，宿主在后台逐项运行 `onJobStep`。状态栏的「后台任务」显示进度及已处理结果，
  支持取消。任务跨页面继续运行，每项使用既有的脚本时间预算，最多 500 项。成功时可调用 `onJobFinish`，
  传入按顺序聚合、总计最多 8 MiB 的结果值。

集成：

- `mitmora.mcpTool`、`mitmora.mcpPrompt`、`mitmora.mcpResource`：插件提供的命令、提示词、资源自动出现在内置
  MCP 服务器里，其他 agent 可以直接使用插件的能力。
- `mitmora.cliCommand`：`mitmora <插件命令>` 子命令。
- `mitmora.listener`：订阅消息总线主题。

插件也可以声明自己的扩展点（例如一个 GraphQL 工具插件声明 `graphql.schemaProvider`），供依赖它的插件扩展。

### 4. 脚本插件运行时：QuickJS（`rquickjs`）

- `rquickjs`（MIT，QuickJS 引擎，约 1 MB）只允许出现在 `mitmora-plugins` 一个 crate 里（`check-layers` 强制）。
- 每个脚本插件一个独立的 QuickJS 运行时，跑在专属线程上（QuickJS 不是 `Send`），与宿主通过 channel 通信。
- 资源限制：内存上限、单次调用时间上限（默认 100 ms，可配置）。超时或抛异常时，本次调用的修改作废、
  流量按原样继续，并在插件日志里记录；连续失败的插件自动停用并通知用户。
- 运行时没有文件系统、进程、原始 socket 访问；只暴露插件 API。按权限提供：流量读取/修改、存储（插件私有键值）、
  `fetch`（只能访问描述文件声明的主机）、剪贴板、通知等。

### 5. 打包、分享、安装

- 插件包：`.mitmora-plugin`（zip），内含 `plugin.json`、打包后的 JS 入口（脚本插件）、资源文件
  （`.ftl`、主题 JSON、规则与响应文件、图标）。
- 安装来源：文件、URL、插件仓库。安装前显示权限清单、`match` 范围和依赖，用户确认后启用；
  卸载删除插件目录和它的存储。
- 兼容：描述文件声明 `compatibility.apiVersion` 范围，不满足则拒绝加载并说明原因。
- 开发体验：TypeScript 类型定义包、插件模板、示例插件（按域名改写接口返回、语言包、主题）、
  开发模式（`mitmora run --plugin <目录>` 或界面“加载开发目录”，文件变化自动重载）、插件日志面板。
- 签名：1.0 先不强制；仓库与签名校验列为后续工作。
- 官方命名空间（2026-12-10 补充）：`com.mitmora.*` 属于项目自己的域名 mitmora.com。在签名落地前，
  安装这类插件时要求安装包的 id、版本和 SHA-256 与官方仓库索引里的条目完全一致（离线或不在索引里就拒绝），
  目录安装一律拒绝；开发官方插件用 `--plugin <目录>` 的开发模式。第三方插件用自己的反向域名。

### 6. crate 划分

- `mitmora-plugin-api`（L1）：描述文件、扩展点与扩展、动作与动作组、权限、界面组件 schema、主题令牌、
  键位等纯数据类型（serde），以及描述文件的解析与校验；无 IO。
- `mitmora-plugins`（L3）：插件宿主——注册表、依赖解析与加载顺序、扩展点注册、消息总线、内置插件 trait、
  按 `match` 分发并包装成 `mitmora-proxy` 的 Addon、QuickJS 运行时、插件包安装/卸载/动态加载。
- `mitmora-runtime`（L4）：提供 `PluginService`，并重新导出内置插件 trait；`mitmora-ui` 渲染界面类扩展、
  加载语言包与主题；`mitmora-mcp` 是内置插件（由 apps 注册），把 `mitmora.mcp*` 扩展暴露为 MCP 能力。

## 备选方案

- **WASM（wasmtime/Extism）作为脚本运行时**：沙箱最强、多语言，但 wasmtime 让 exe 增加约 10–20 MB（超出 30 MB
  目标），插件作者需要额外工具链；`wasmi` 解释器小但慢。保留为以后在同一扩展点模型下增加的第二种运行时。
- **Lua（mlua）/ Rhai**：小巧，但用户基础和分享生态不如 JavaScript；抓包改写脚本的现有生态（Surge、Loon、
  Quantumult X、Whistle 等）以 JavaScript 为主。
- **原生动态库（dll）**：无法沙箱，ABI 不稳定，分享插件等于让对方运行任意本地代码，拒绝。
- **插件直接绘制 egui**：灵活，但无法沙箱、无法跨版本兼容，插件出错会拖垮界面，拒绝；内置插件也走声明式界面，
  需要新能力时扩充组件库。
- **只做“钩子脚本”不做扩展点**：实现简单，但界面、语言包、主题、导出格式、MCP 都要各开一套机制，后期会分裂。

## 后果

- FR-RULE-008 被 FR-PLUG-* 取代并提升为 P0；规则功能（FR-RULE-001~007）以内置插件实现；
  界面 i18n 改为 Fluent，以便语言包能在运行时以插件形式加载（ADR-0009 第 7 点随之确定）。
- 路线图：M4 建插件框架（描述文件、扩展点注册、内置插件、规则作为第一个内置插件）；M5 界面按扩展点组织
  （动作、工具窗口、语言包、主题都走扩展点）；新增 M6“外部插件”做 QuickJS 运行时、资源插件、插件管理、
  打包分享；之后的里程碑顺延一位。
- 每次调用脚本插件都有跨线程和序列化开销，`match` 预过滤是性能关键；性能用例要覆盖“装了若干插件”的场景。
- 插件 API 和扩展点 schema 一旦发布要保持兼容，破坏性改动只能通过新的 `apiVersion`。
- 引擎内部的 `Addon` trait（M1）保持为最底层的 Rust 钩子接口，插件宿主建立在它之上。
