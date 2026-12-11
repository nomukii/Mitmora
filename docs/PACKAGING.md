# Mitmora 构建、打包与发布

> Windows x64 发布包内置 WinDivert 和独立重定向器。

## 1. 产物

每次发布（推送 `v*` tag）由 GitHub Actions 在 `windows-latest` 上构建，上传到 GitHub Release：

| 文件 | 说明 |
| --- | --- |
| `Mitmora_<ver>_x64-portable.exe` | 便携版单文件：免安装，双击即用；数据和安装版一样放在 `%APPDATA%\Mitmora` |
| `Mitmora_<ver>_x64-setup.exe` | NSIS 安装包，安装到当前账户，无需管理员权限 |
| `Mitmora_<ver>_x64_zh-CN.msi` / `_en-US.msi` | MSI 安装包：给需要组策略/批量部署的用户 |
| `mitmora-cli_<ver>_x86_64-pc-windows-msvc.zip` | 无界面命令行版 `mitmora.exe` |
| `SHA256SUMS.txt` | 以上所有文件的 SHA256 |

便携版和安装版是同一份代码，数据目录也相同：都放在当前用户的 `%APPDATA%\Mitmora`
（和 Charles、Fiddler Everywhere 等桌面应用一致），换位置、换版本或删除 exe 都不会丢 CA 和
WireGuard 密钥。编译期 feature `portable` 用于标明产物类型，也是应用内更新选择便携包的依据。

## 2. 单文件的实现要点

- **原生界面**：界面由 `mitmora-ui`（egui）直接编译进 exe，没有前端资源、没有 WebView2 依赖（ADR-0009）。
  中文字体运行时读取系统字体，不打包进 exe。
- **静态 CRT**：`.cargo/config.toml` 中
  ```toml
  [target.x86_64-pc-windows-msvc]
  rustflags = ["-C", "target-feature=+crt-static"]
  ```
  使 exe 不依赖 VC++ 运行库。
- **WinDivert（本机抓包）**：Windows x64 的 `cargo xtask dist` 自动下载并核验固定的
  `mitmproxy-windows 0.12.16` 上游包。构建将缓存的包编入 exe，用户开启本机抓包时才解包到临时目录。
  开发构建可先运行 `cargo xtask fetch-capture-helper`。许可与源码出处见 `THIRD_PARTY_NOTICES.md` 和
  发布目录内的 `WINDOWS-REDIRECTOR-LICENSE.txt`。
- **图标与版本信息**：桌面版构建时把应用图标嵌入 exe，通过 `windows_subsystem = "windows"` 启动界面。
  桌面版和 CLI 都可用 `--version` 查看版本，安装包版本号由构建流程注入。

## 3. 版本号

- 单一来源：根 `Cargo.toml` 的 `[workspace.package] version`，所有 crate 用 `version.workspace = true`；
  安装包脚本（NSIS/WiX）中的版本由 `xtask dist` 在构建时从 workspace 版本注入，不手写。
- 在根 `Cargo.toml` 设置版本并更新 `Cargo.lock`，同时写好该版本的 `docs/release-notes-<version>.md`，例如 `docs/release-notes-1.0.0.md`。
  完成 CI 后合并并推送对应的 tag，工作流会用该版本的说明创建草稿 Release。软件更新页使用已发布的同一份说明。
- release 工作流第一步校验 tag 与 workspace 版本一致，不一致直接失败。
- 预发布：`v0.3.0-beta.1` 形式的 tag 发布为 pre-release。

## 4. CI 工作流

[`.github/workflows/ci.yml`](../.github/workflows/ci.yml) 在 Windows 和 Linux 上运行格式、依赖分层、Clippy、测试及许可证和公告检查。Windows 主分支构建将 `cargo xtask bench` 的输出保存为 `benchmarks` 产物，便于比较趋势。

## 5. 发布工作流

[`.github/workflows/release.yml`](../.github/workflows/release.yml) 构建便携 exe、CLI zip、NSIS 和中英文 MSI，运行冒烟检查并生成 SHA256。推送版本 tag 后创建草稿，检查草稿与产物后再发布。也可手动运行工作流验证打包。

要启用签名，在 GitHub Actions secrets 中配置 Base64 编码的签名证书 `MITMORA_SIGN_PFX` 及其密码 `MITMORA_SIGN_PASSWORD`。构建会签名并验证 exe、MSI 及安装包内的程序，然后生成校验值。未配置证书时，发布说明会标出未签名状态。

## 6. 安装包细节

- NSIS 在当前用户下创建开始菜单快捷方式，卸载时询问是否删除用户数据
  （默认保留，CA 私钥在里面）；卸载前若系统代理指向本程序，先恢复。
- MSI 用 WiX 4 生成中英文版本，供管理员安装至 `%ProgramFiles%\Mitmora`。双击后显示标准安装向导（欢迎、MIT 许可、安装目录、进度、完成页可勾选「启动 Mitmora」），并创建开始菜单快捷方式。重新构建的同版本 MSI 会替换已安装的版本。MSI 卸载保留用户数据。
- 升级前从托盘退出软件，再运行对应安装包。
- 应用内更新会根据便携版、NSIS 或已安装的 MSI 语言选择对应附件，校验 GitHub 发布的 SHA256，再退出并安装。MSI 走 Windows Installer，可出现管理员权限确认。
- 两种形态都不在安装时自动导入证书或修改系统代理，由用户在程序内操作。

## 7. 本地复现

Windows 打包需要 NSIS 3 的 `makensis` 和 WiX 4 的 `wix`，以及 WiX 扩展 `WixToolset.UI.wixext` 与 `WixToolset.Util.wixext`（`wix extension add -g WixToolset.UI.wixext/4.0.6`，Util 同理）。如使用独立 WiX DLL，可将其路径填入 `MITMORA_WIX_DLL`。

```powershell
cargo xtask fetch-capture-helper
cargo xtask dist all      # 产物在 target\dist\
cargo xtask smoke target\dist
```
