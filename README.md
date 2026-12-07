# Mitmora

用 Rust 编写的原生抓包/调试代理。以 [mitmproxy](https://github.com/mitmproxy/mitmproxy) 为技术参考，
复用 [mitmproxy_rs](https://github.com/mitmproxy/mitmproxy_rs) 的底层组件，中文优先的图形界面，
Windows 上一个 exe 开箱即用。

> 项目处于设计阶段，尚无可用版本。

## 计划功能

- HTTP/1、HTTP/2、WebSocket 的 HTTPS 拦截，兼容 mitmproxy 的 CA、流量文件和过滤语法
- 拦截修改、重放、Map Local/Remote、改写规则
- 一键系统代理与证书安装，手机扫码通过 WireGuard 抓包，按进程本机抓包
- 内置 MCP 服务器，方便 AI 客户端查询和操作流量
- 便携版单文件 exe、NSIS/MSI 安装包、命令行版

## 文档

- [需求](docs/REQUIREMENTS.md)
- [架构](docs/ARCHITECTURE.md)
- [路线图](docs/ROADMAP.md)
- [构建与发布](docs/PACKAGING.md)
- [开发指南（AI 协作者必读）](CLAUDE.md)

## 许可

MIT。包含源自 mitmproxy / mitmproxy_rs（MIT）的设计与代码，版权声明见 `THIRD_PARTY_NOTICES.md`。
