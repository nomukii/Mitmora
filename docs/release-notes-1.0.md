# Mitmora 1.0

Mitmora 是 Windows 上的本地抓包与调试代理。桌面版可查看 HTTP、HTTPS、HTTP/2、WebSocket 和传输层流量，支持拦截、重放、请求改写及 HAR 导入导出。

- Windows 桌面版提供域名筛选、流量详情、系统代理、证书安装和托盘控制。
- 捕获手机流量时可用 WireGuard 扫码。Windows 上也可按进程抓包。
- CLI 可读写 mitmproxy 12.x 的 `.mitm` 流量文件。MCP 客户端可通过本机接口查询、操作及导入导出流量。
- 插件可扩展规则、内容视图和界面，或提供自动化能力。

Windows x64 用户可选择免安装的便携版、当前账户安装包，或面向集中部署的 MSI。无界面环境可下载 CLI 压缩包。发布目录附 SHA256 校验值。

[安装、证书、手机抓包与 MCP 接入](https://github.com/nomukii/Mitmora/blob/main/docs/user-guide.md)
