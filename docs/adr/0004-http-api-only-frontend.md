# ADR-0004 前后端只走 HTTP/WS API，桌面壳不承载业务 IPC

- 状态：已被 [ADR-0009](0009-native-egui-ui-and-mcp.md) 取代（2026-12-09）
- 日期：2026-12-07
- 相关：FR-CLI-003、FR-MCP-*、NFR-SEC-001、NFR-MAINT-004、ARCHITECTURE.md §1、§5（mitmora-api）

## 背景

同一个后端要支持桌面窗口、浏览器访问（`mitmora run --web`）和 MCP 客户端。如果桌面版通过
Tauri IPC 调后端，浏览器模式就要再实现一套 HTTP 接口，两套接口迟早会出现行为差异；
业务逻辑也容易渗进桌面壳。

## 决策

1. 前端（`web/`）与后端只通过版本化的 `/api/v1` HTTP REST + WebSocket 事件通信，桌面版也一样。
2. 桌面壳只负责：启动 runtime 和 API（随机端口 + 启动时生成的令牌）、打开窗口加载
   `http://127.0.0.1:<port>/#token=...`、托盘、单实例。不注册任何业务 IPC 命令。
3. API 只监听 `127.0.0.1`，要求访问令牌，并校验 `Host`/`Origin` 防 DNS 重绑定和 CSRF。
   任何放宽都要新写 ADR。
4. API 由 `utoipa` 生成 OpenAPI，`cargo xtask gen-api` 生成前端 TypeScript 类型，CI 检查是否过期；
   前端不手写接口类型和 URL。

## 备选方案

- **桌面用 Tauri IPC，浏览器用 HTTP**：两套接口、两套鉴权，测试翻倍。
- **前端直接嵌入后端进程（如 WASM 前端调用 Rust）**：浏览器模式和 MCP 仍需要 HTTP 接口。

## 后果

- 浏览器、桌面、MCP 共用同一套服务层，Playwright e2e 跑在真实 CLI 后端上就能覆盖桌面版的界面逻辑。
- 本地 HTTP 端口成为攻击面，必须严格执行令牌和 Host/Origin 校验（见 SECURITY.md 范围）。
- 桌面壳很薄，更换壳技术（ADR-0007）的成本低。
