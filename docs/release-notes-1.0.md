# Mitmora 1.0.0

Mitmora 是 Windows 上的本地抓包与调试代理。桌面版可查看 HTTP、HTTPS、HTTP/2、WebSocket 和传输层流量，支持拦截、重放、请求改写及 HAR 导入导出。

- **抓包流量**。用域名列表筛选，或在同一个搜索框输入关键词和过滤表达式。详情随窗口宽度显示在列表右侧或下方，「请求」「响应」可独立切换。选中多条记录即可导出 HAR，也可以导出筛选结果。
- **抓包方式**。桌面版支持一键系统代理、当前用户根证书安装和托盘控制。用 WireGuard 扫码捕获手机流量，或只抓取选中的 Windows 软件和进程。
- **CLI 和 MCP**。CLI 可读写 mitmproxy 12.x 的 `.mitm` 流量文件。MCP 客户端可通过本机接口查询、操作及导入导出流量，服务运行期间的会话不会因空闲而过期。
- **插件与更新**。插件页内置官方插件仓库。关于页可手动检查 GitHub 上的正式更新。

Windows x64 用户可选择免安装的便携版、当前账户安装包，或面向集中部署的中英文 MSI。无界面环境可下载 CLI 压缩包。发布附件提供 `SHA256SUMS.txt`。

[安装、证书、手机抓包与 MCP 接入](https://github.com/nomukii/Mitmora/blob/main/docs/user-guide.md)
