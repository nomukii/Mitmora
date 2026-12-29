# Mitmora 1.4.3

本次更新修复界面上几处显示成方块的符号，并修补 Linux 版的一个安全问题。

## 界面

- **JSON 折叠箭头恢复正常**：以前包体里 JSON 左侧的箭头显示成空方块，看不出可以点击折叠。
- **消息里的换行符号恢复正常**：TCP、DNS 和 WebSocket 消息列表用来表示换行的符号，以前也显示成方块。

## Linux

- 修复其他程序的一条异常 D-Bus 消息就能让托盘图标和读屏支持失去响应的问题（RUSTSEC-2026-0724）。Windows 和 macOS 不受影响。

## 官网

- [mitmora.com](https://mitmora.com/) 上线了，可以看使用指南、下载安装包，也能直接在网页里试用界面。

完整列表见[更新日志](https://github.com/nomukii/Mitmora/blob/v1.4.3/CHANGELOG.md)。

## 下载与安装

| 平台 | 安装方式 |
| --- | --- |
| Windows x64 | 便携版 EXE、Setup EXE 或中英文 MSI |
| macOS Apple Silicon | 打开 DMG，将 Mitmora 拖入「应用程序」 |
| Linux x86_64 | 安装 DEB，或为 AppImage 添加执行权限后运行 |

各平台均提供独立 CLI 压缩包。下载后可用 `SHA256SUMS.txt` 校验文件完整性。
