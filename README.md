# Mitmora

[English](README.en.md) | 中文

用 Rust 编写的原生抓包/调试代理。以 [mitmproxy](https://github.com/mitmproxy/mitmproxy) 为技术参考，
复用 [mitmproxy_rs](https://github.com/mitmproxy/mitmproxy_rs) 的底层组件，中文优先的现代化原生界面，
内置 MCP 服务器供其他 agent 使用，Windows 上一个 exe 开箱即用。

## 下载 Mitmora 1.0

在 [GitHub Releases](https://github.com/nomukii/Mitmora/releases/latest) 下载 Windows x64 版本。
日常使用可双击便携版，或用 `_x64-setup.exe` 安装到当前账户。批量部署可选中英文 MSI，无界面使用可下载 CLI 压缩包。首次使用参见[使用指南](docs/user-guide.md)。

## 主要功能

- HTTP/1、HTTP/2、WebSocket 的 HTTPS 拦截，兼容 mitmproxy 的 CA、流量文件和过滤语法
- 拦截修改、重放、Map Local/Remote、改写规则
- 一键系统代理与证书安装，手机扫码通过 WireGuard 抓包，按进程本机抓包
- 原生界面（egui），无需 WebView；左侧按域名筛选，详情随窗口宽度放在列表右侧或下方，请求和响应各有独立标签
- 多选流量导出 HAR 1.2（所选/筛选结果/全部），导入 HAR 或直接把 .har 拖进窗口
- 原生支持 MCP：其他 agent 可以直接查询、标记、拦截放行、重放流量，操作实时反映在界面上
- 便携版单文件 exe、NSIS/MSI 安装包、命令行版

## 从源码试用桌面版与命令行

```powershell
cargo run -p mitmora-desktop                            # 启动原生 egui 桌面界面（默认监听 127.0.0.1:8080）
cargo run -p mitmora-cli -- run                         # 无界面运行，监听 127.0.0.1:8080 并打印流量摘要
cargo run -p mitmora-cli -- run --mcp                   # 同时开启内置 MCP 服务器（默认 127.0.0.1:8000/mcp，带访问令牌）
cargo run -p mitmora-cli -- run -p 9090 --flow-detail 2 # 换端口，同时打印头部
cargo run -p mitmora-cli -- run -w capture.mitm         # 抓包并逐条写入新文件
cargo run -p mitmora-cli -- run -r capture.mitm         # 离线读取并打印，随后退出
curl -x http://127.0.0.1:8080 http://mitmora.com/
curl -x http://127.0.0.1:8080 --cacert "$env:APPDATA\Mitmora\mitmproxy-ca-cert.pem" --ssl-no-revoke https://mitmora.com/
```

浏览器或手机经代理访问 `http://mitmora.local/` 可打开证书下载页下载 `.pem`/`.cer` 根证书（同时静默兼容 `mitm.it`）。

MCP 服务器选项（桌面版可在「设置 → MCP 服务器」一键开关并复制客户端接入 JSON）：
`--mcp`、`--mcp-port PORT`（默认 8000，仅监听 `127.0.0.1`）、`--mcp-read-only`（只读模式）、
`--mcp-token TOKEN`（默认随机生成）、`--mcp-show-config`（输出客户端配置）、
`--mcp-no-token`（关闭令牌，仅限受信任本机环境）。

外部插件（资源插件与 QuickJS 沙箱脚本插件，桌面版可在侧栏「插件」页与「设置 → 外观」管理）：
- 开发模式热重载：`mitmora run --plugin plugins/examples/api-rewrite`
- 打包 / 预览权限 / 安装 / 卸载 / 列出：`mitmora plugin pack <目录> <输出.mitmora-plugin>`、`inspect`、`install`、`uninstall`、`list`、`exec`
- TypeScript 类型定义与示例插件位于 `plugins/sdk/` 与 `plugins/examples/`（接口改写脚本、日语语言包、Sunset Dark 主题）。
- 官方插件仓库：<https://github.com/nomukii/Mitmora-Plugins>，已内置在桌面版的仓库列表中。

桌面版的「设置 → 关于」会自动检查正式更新，也可手动检查。有新版本时可阅读更新日志，并点「更新」下载安装，完成后 Mitmora 会重新启动。

HTTPS：首次启动在数据目录（安装版和便携版都是 `%APPDATA%\Mitmora`，CLI 可用 `--data-dir` 指定）生成与 mitmproxy
格式兼容的 CA（`mitmproxy-ca.pem`、`mitmproxy-ca-cert.pem/.cer` 及 `.p12`）；如果 `~/.mitmproxy` 里已有
mitmproxy 的 CA，会复制过来继续用（原文件不动）。桌面版可在「设置 → 系统集成」一键安装/卸载当前用户根证书、开关系统代理（自动记录原设置并在异常退出时恢复，检测到已有上游代理时支持一键串联）及重新打开首次使用引导；命令行可用 `mitmora cert status|path|export|install|uninstall` 与 `mitmora selftest`。
Windows 自带的 curl 对没有吊销信息的 CA 会报 `CERT_TRUST_REVOCATION_STATUS_UNKNOWN`，需加 `--ssl-no-revoke`。

常用参数：`--listen HOST:PORT`、`--listen-host`、`-p/--listen-port`、`--data-dir`、
`--ignore-hosts 正则`、`--allow-hosts 正则`、`-k/--ssl-insecure`、`--set 选项=值`
（选项名与 mitmproxy 一致，如 `body_size_limit=10m`、`stream_large_bodies=1m`、`upstream_cert=false`、`ignore_hosts=…`）、
`--flow-detail 0-3`、`-q`、`--showhost`。

代理模式与 mitmproxy 的 `--mode` 写法相同，可重复以同时运行多个（每个模式一个监听端口）：
`-m regular`（默认，8080）、`-m socks5`（默认 1080）、`-m upstream:http://127.0.0.1:10809`
（所有流量经上游代理，认证用 `--set upstream_auth=用户:密码`）、
`-m reverse:https://mitmora.com@8443`（反向代理）、`-m regular@8081 -m socks5@127.0.0.1:1081`。

改写规则与 mitmproxy 写法相同（`/` 可换成任意分隔符，过滤表达式可省略）：

```powershell
mitmora run --map-local "|mitmora.com/static|D:\site" `
  -M "|^https://api\.mitmora\.com/|http://localhost:3000/" `
  -H "/~q/X-Debug/1" -B "/~s/foo/bar" `
  --set "block_list=/~d ads.mitmora.com/404" --anticache --anticomp --stickycookie "~d mitmora.com"
```

## 从源码构建

需要 Rust（版本由 `rust-toolchain.toml` 固定，rustup 会自动安装）。
还需要 C 编译器（TLS 加密库 aws-lc-rs 需要）：Windows 上装 Visual Studio Build Tools 的 C++ 组件。

```powershell
cargo build --workspace
cargo xtask ci             # 完整检查：fmt、分层、clippy、测试、cargo-deny
cargo xtask dist portable  # 产出便携版单文件 exe 到 target/dist/
cargo xtask dist cli       # 产出 CLI zip 到 target/dist/
cargo xtask smoke target/dist
cargo xtask checksums target/dist
```

## 文档

- [使用指南](docs/user-guide.md)
- [1.0.1 发布说明](docs/release-notes-1.0.1.md) · [1.0.0 发布说明](docs/release-notes-1.0.0.md)
- [需求](docs/REQUIREMENTS.md)
- [架构](docs/ARCHITECTURE.md)
- [路线图](docs/ROADMAP.md)
- [构建与发布](docs/PACKAGING.md)
- [架构决策记录](docs/adr/)
- [参与贡献](CONTRIBUTING.md)
- [开发指南（AI 协作者必读）](CLAUDE.md)

## 许可

[MIT](LICENSE)。包含源自 mitmproxy / mitmproxy_rs（MIT）的设计与代码，版权声明见
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。
