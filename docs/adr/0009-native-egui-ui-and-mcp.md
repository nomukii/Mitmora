# ADR-0009 原生 egui 界面，去掉 Web 界面和 REST API，MCP 作为对外接口

- 状态：已接受
- 日期：2026-12-09
- 相关：取代 ADR-0004；同时完成 ADR-0007（桌面壳选型）；FR-UI-*、FR-VIEW-*、FR-MCP-*、NFR-SEC-001、
  NFR-PERF-004、NFR-PKG-003

## 背景

ADR-0004 的设想是“一个后端、多个前端”：React Web 界面经 `/api/v1` 访问后端，桌面版用 Tauri 包一层
WebView。项目是全新编写的，没有既有 Web 界面需要兼容，维护者决定：

- 不要 Web 界面，直接用原生 UI，界面要现代化；
- 原生支持 MCP，让其他 agent 能查询和操作流量。

保留 Web 方案的代价是两套技术栈（Rust + TypeScript/pnpm）、OpenAPI 类型生成、WebView2 依赖与回退、
一个只为界面服务的本地 HTTP 端口。

## 决策

1. **界面框架用 egui/eframe**（MIT/Apache-2.0）。界面代码放在新的 L5 crate `mitmora-ui`，
   它是唯一可以依赖 `egui`/`eframe`/`egui_extras` 的 crate（`check-layers` 强制）。
   `apps/mitmora-desktop` 只做组装：构建 runtime、按设置启动 MCP、调用 `mitmora-ui` 打开窗口、托盘。
2. **去掉 Web 界面和本地 REST API**：删除 `web/` 和 `mitmora-api`。界面在进程内直接调用
   `mitmora-runtime` 的服务 trait（`FlowService`、`ModeService`、`OptionService`、`SystemService`、
   `EventService`）；存储事件经 channel 推给界面，收到后请求重绘。`mitmora-ui` 只依赖
   `mitmora-runtime` 和 `mitmora-model`。
3. **MCP 是唯一的对外接口**（`mitmora-mcp`，基于 `rmcp`，唯一可以依赖 `rmcp` 的 crate）：
   Streamable HTTP，默认只监听 `127.0.0.1`，要求访问令牌并校验 `Host`/`Origin`。桌面版和 CLI
   都能开启；工具集、只读模式、禁止修改的选项见 FR-MCP-*。界面提供开关和一键复制接入配置。
4. **现代化外观**：不用 egui 默认皮肤。`mitmora-ui` 定义一套主题（配色、圆角、间距、字号），
   浅色/深色跟随系统；图标用图标字体（候选 `egui-phosphor`，引入时核对许可证）。
5. **中文字体**：运行时加载系统字体（如微软雅黑），字体文件位置由 `mitmora-platform` 提供，
   不在 exe 里打包 CJK 字体，以满足体积目标（NFR-PKG-003）；找不到时用内置拉丁字体并在日志中提示。
6. **性能**：流量列表用 `egui_extras` 表格/`ScrollArea::show_rows` 只布局可见行；过滤、搜索、
   包体解码放到后台任务，界面线程只读结果（NFR-PERF-004、FR-VIEW-002）。
7. **国际化**：界面文案放在 Fluent（`.ftl`）语言包里，默认 zh-CN，另有 en；语言包以插件形式加载
   （ADR-0010 补充决定）。后端只产出错误码和参数，由界面翻译。
8. **测试**：界面状态写成不依赖窗口的视图模型类型，用普通单元测试覆盖；交互和渲染用
   `egui_kittest`（含快照）测试。不再有 Playwright/Vitest。
9. **M5 技术验证结论（2026-12-10）**：
   - **版本基线**：固定 `egui`/`eframe`/`egui_extras`/`egui_kittest` `0.33.3` 与 `egui-phosphor` `0.11.0`，
     MSRV 为 Rust 1.88，与 workspace（`mitmproxy_rs` MSRV 1.88）完全一致（`0.38` 要求 Rust 1.95）。
   - **渲染后端选用 `glow`**：在 Windows x64 `release`（`lto = "thin"`, `codegen-units = 1`, `strip = "symbols"`）下
     实测最小应用（含 `egui-phosphor`）体积：`glow` 为 **4.96 MB**（增量编译 9.6 s），`wgpu` 为 **8.14 MB**
     （+3.18 MB，含 `naga`/`wgpu-core`/`wgpu-hal`，增量编译 44.4 s）。`glow` 体积小、编译快、依赖树干净且为
     `eframe 0.33` 默认后端；由于 `eframe` 隔离在 `mitmora-ui` 内，若后续遇到缺少 OpenGL 驱动的 Windows 10
     环境需要 DX12/WARP 回退，可仅改一处 feature 切换至 `wgpu`（仍在 30 MB 预算内）。
   - **中文字体与中文输入法**：Windows 10/11 系统目录实测包含 `msyh.ttc`（微软雅黑）、`Deng.ttf`（等线）、
     `simhei.ttf`（黑体）、`simsun.ttc`（宋体）；运行时由平台层按优先级探测路径传入 `mitmora-ui` 作为
     Proportional/Monospace 回退字体，不打包进 exe。中文输入法由 `egui-winit 0.33` 的 Win32 IME 组合事件
     （`Preedit`/`Commit` + 光标位置上报）原生支持。
   - **托盘实现选用 `tray-icon`**：Tauri 团队维护，MIT OR Apache-2.0，MSRV 1.73，原生支持 Windows 托盘与菜单
     （随 M7 集成到 `mitmora-desktop`）。
   - **许可证白名单影响**：`eframe 0.33` 的传递依赖需要 `BSL-1.0`（`clipboard-win`/`error-code`）、
     `OFL-1.1` 与 `Ubuntu-font-1.0`（`epaint_default_fonts`），在引入 `eframe` 时加入 `deny.toml` 并注明来源。

## 备选方案

- **Web 界面 + Tauri（原 ADR-0004/0007 方向）**：维护者明确不要；还要多维护一套前端栈和 HTTP API。
- **Slint**：外观更接近原生，但许可证是 GPLv3 / 免版税（需显示标识）/ 商业三选一，和 MIT 项目搭配需要额外处理。
- **iced**：MIT，但大列表虚拟滚动要自己实现，输入法支持与成熟度不如 egui。

## 后果

- 只剩一种语言和构建工具（Rust/cargo），CI 去掉前端 job，`cargo xtask ci` 只跑 Rust 检查。
- 需求调整：FR-CLI-003（`--web`）、FR-SYS-006（WebView2 回退）、NFR-MAINT-004（OpenAPI）废弃；
  NFR-SEC-001 只针对 MCP 服务。
- 没有浏览器访问界面的方式；远程或自动化使用只能走 MCP 或 CLI。
- egui 的外观需要自己打磨（主题、图标、动效），这部分工作量计入 M5。
- 安装包不再由 Tauri 生成，改由 `xtask dist` 调用 NSIS 与 WiX（见 PACKAGING.md）。
