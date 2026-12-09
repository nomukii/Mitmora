# Mitmora

[English](README.en.md) | 中文

用 Rust 编写的原生抓包/调试代理。以 [mitmproxy](https://github.com/mitmproxy/mitmproxy) 为技术参考，
复用 [mitmproxy_rs](https://github.com/mitmproxy/mitmproxy_rs) 的底层组件，中文优先的现代化原生界面，
内置 MCP 服务器供其他 agent 使用，Windows 上一个 exe 开箱即用。

> 项目处于早期开发阶段（里程碑 M0：仓库骨架），尚无可用版本。

## 计划功能

- HTTP/1、HTTP/2、WebSocket 的 HTTPS 拦截，兼容 mitmproxy 的 CA、流量文件和过滤语法
- 拦截修改、重放、Map Local/Remote、改写规则
- 一键系统代理与证书安装，手机扫码通过 WireGuard 抓包，按进程本机抓包
- 原生界面（egui），不依赖浏览器或 WebView，10 万条流量流畅滚动
- 原生支持 MCP：其他 agent 可以直接查询、标记、拦截放行、重放流量，操作实时反映在界面上
- 便携版单文件 exe、NSIS/MSI 安装包、命令行版

## 从源码构建

需要 Rust（版本由 `rust-toolchain.toml` 固定，rustup 会自动安装）。
Windows 上还需要 Visual Studio Build Tools 的 C++ 组件。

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
