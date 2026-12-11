# 官方插件

这里是 `com.mitmora.*` 官方插件的源码。`crates/mitmora-runtime/tests/official_plugins.rs` 在真实的 QuickJS 运行时里测试它们。发布时用 `mitmora plugin pack <目录> <安装包>` 打包，放进 [官方插件仓库](https://github.com/nomukii/Mitmora-Plugins) 并登记到 `index.json`。

| 插件 | 作用 | 用到的扩展 |
| --- | --- | --- |
| [Token Decoder](token-decoder) | 找出流量里的 JWT 和 Basic 凭据，显示头部、声明和过期时间，密码只显示长度 | 详情标签页、动作 |
| [GraphQL](graphql) | 显示 GraphQL 请求的操作类型、名称、查询和变量，以及响应里的数据和错误；高亮 GraphQL 文档 | 详情标签页、内容视图 |
| [Redacted HAR Export](redact-export) | 把所选流量导出为去掉凭据、Cookie、Token 和敏感字段的 HAR；也提供 MCP 工具 `redact_har` | 右键菜单与详情工具栏动作、语言包、MCP 工具 |
| [Streams & LLM Viewer](sse-viewer) | 逐个列出 SSE 和 NDJSON 事件；把 OpenAI、Anthropic 风格的大模型响应还原成回复文本、工具调用和 token 用量 | 内容视图、详情标签页 |

这些插件都需要插件 API 1.1（Mitmora 1.0.2 起）和 `flows: read` 权限，不会修改流量。
