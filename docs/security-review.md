# M10 安全自查

| 需求 | 验证范围 |
| --- | --- |
| NFR-SEC-001 | MCP 拒绝非回环绑定，默认要求令牌并检查 Host 与 Origin。CLI 常规日志和服务配置的调试输出不含令牌。显式传入 `--mcp-show-config` 才输出客户端配置。 |
| NFR-SEC-002 | 新建的 PEM 和含私钥的 PKCS#12 在写入前限制为当前用户访问，Windows 不依赖目标数据目录的继承 ACL。用临时数据目录实测，两份文件均只有当前用户的显式访问规则。应用对已有证书私钥采用读取路径。 |
| NFR-SEC-003 | HTTP 头部及常见协议帧使用原有解析边界。HTTP 包体默认超过 16 MiB 开始流式转发，重放默认缓冲上限为 64 MiB。MCP HTTP 请求上限为 24 MiB，可容纳 Base64 编码后的 16 MiB 流量文件。本机实测超限请求返回 HTTP 413。 |
| NFR-SEC-004 | 本地完整 CI 使用 `cargo deny check` 检查公告、许可证及来源。 |
| NFR-SEC-005 | 打包产物附 SHA256。签名取决于发布环境持有的证书，签名配置和产物验证已加入发布工作流。 |
| NFR-SEC-006 | 源码核对未发现程序遥测入口。插件仓库刷新与检查更新由用户触发。 |

## 模糊测试

使用 nightly Rust、cargo-fuzz 0.13.2 和 Windows AddressSanitizer 进行短轮次验证。每个目标最多 100,000 次或约 30 秒，输入上限 8 KiB。

| 目标 | 执行次数 |
| --- | ---: |
| `http1_head` | 100,000 |
| `http1_body` | 100,000 |
| `tls_client_hello` | 100,000 |
| `content_decode` | 53,999 |
| `websocket_reader` | 100,000 |
| `filter_parse` | 15,370 |
| `tnetstring` | 100,000 |

首轮合计 569,369 次。另将真实 mitmproxy 抓包文件加入 `tnetstring` 语料，按 16 KiB 输入上限执行 41,188 次。两轮均未发现崩溃。Windows 运行时从 Visual Studio Build Tools 的 x64 工具目录加载，泄漏检测关闭。
