# Mitmora

[English](README.en.md) | 中文

用 Rust 编写的原生抓包/调试代理。以 [mitmproxy](https://github.com/mitmproxy/mitmproxy) 为技术参考，
复用 [mitmproxy_rs](https://github.com/mitmproxy/mitmproxy_rs) 的底层组件，中文优先的现代化原生界面，
内置 MCP 服务器供其他 agent 使用，Windows 上一个 exe 开箱即用。

> 项目处于早期开发阶段（已完成里程碑 M2：HTTP/HTTPS 代理 + 命令行），尚无正式发布版本。

## 计划功能

- HTTP/1、HTTP/2、WebSocket 的 HTTPS 拦截，兼容 mitmproxy 的 CA、流量文件和过滤语法
- 拦截修改、重放、Map Local/Remote、改写规则
- 一键系统代理与证书安装，手机扫码通过 WireGuard 抓包，按进程本机抓包
- 原生界面（egui），不依赖浏览器或 WebView，10 万条流量流畅滚动
- 原生支持 MCP：其他 agent 可以直接查询、标记、拦截放行、重放流量，操作实时反映在界面上
- 便携版单文件 exe、NSIS/MSI 安装包、命令行版

## 试用（命令行）

```powershell
cargo run -p mitmora-cli -- run                         # 监听 127.0.0.1:8080，打印流量摘要
cargo run -p mitmora-cli -- run -p 9090 --flow-detail 2 # 换端口，同时打印头部
curl -x http://127.0.0.1:8080 http://example.com/
curl -x http://127.0.0.1:8080 --cacert "$env:APPDATA\Mitmora\mitmproxy-ca-cert.pem" --ssl-no-revoke https://example.com/
```

HTTPS：首次启动在数据目录（默认 `%APPDATA%\Mitmora`，可用 `--data-dir` 指定）生成与 mitmproxy
格式兼容的 CA（`mitmproxy-ca.pem`、`mitmproxy-ca-cert.pem/.cer`）；如果 `~/.mitmproxy` 里已有
mitmproxy 的 CA，会复制过来继续用（原文件不动）。客户端信任 `mitmproxy-ca-cert.pem` 后即可看到明文。
Windows 自带的 curl 对没有吊销信息的 CA 会报 `CERT_TRUST_REVOCATION_STATUS_UNKNOWN`，需加 `--ssl-no-revoke`。

常用参数：`--listen HOST:PORT`、`--listen-host`、`-p/--listen-port`、`--data-dir`、
`--ignore-hosts 正则`、`--allow-hosts 正则`、`-k/--ssl-insecure`、`--set 选项=值`
（选项名与 mitmproxy 一致，如 `body_size_limit=10m`、`stream_large_bodies=1m`、`upstream_cert=false`、`ignore_hosts=…`）、
`--flow-detail 0-3`、`-q`、`--showhost`。

代理模式与 mitmproxy 的 `--mode` 写法相同，可重复以同时运行多个（每个模式一个监听端口）：
`-m regular`（默认，8080）、`-m socks5`（默认 1080）、`-m upstream:http://127.0.0.1:10809`
（所有流量经上游代理，认证用 `--set upstream_auth=用户:密码`）、
`-m reverse:https://example.com@8443`（反向代理）、`-m regular@8081 -m socks5@127.0.0.1:1081`。

改写规则与 mitmproxy 写法相同（`/` 可换成任意分隔符，过滤表达式可省略）：

```powershell
mitmora run --map-local "|example.com/static|D:\site" `
  -M "|^https://api\.example\.com/|http://localhost:3000/" `
  -H "/~q/X-Debug/1" -B "/~s/foo/bar" `
  --set "block_list=/~d ads.example/404" --anticache --anticomp --stickycookie "~d example.com"
```

## 从源码构建

需要 Rust（版本由 `rust-toolchain.toml` 固定，rustup 会自动安装）。
还需要 C 编译器（TLS 加密库 aws-lc-rs 需要）：Windows 上装 Visual Studio Build Tools 的 C++ 组件。

```powershell
cargo build --workspace
cargo xtask ci        # 完整检查：fmt、分层、clippy、测试、cargo-deny
```

## 文档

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
