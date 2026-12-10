# Mitmora 构建、打包与发布

> M8 的 Windows x64 发布包已接入 WinDivert 和独立重定向器。MSI 安装包计划在 M10 接入。

## 1. 产物

每次发布（推送 `v*` tag）由 GitHub Actions 在 `windows-latest` 上构建，上传到 GitHub Release：

| 文件 | 说明 |
| --- | --- |
| `Mitmora_<ver>_x64-portable.exe` | 便携版单文件：免安装，双击即用；数据和安装版一样放在 `%APPDATA%\Mitmora` |
| `Mitmora_<ver>_x64-setup.exe` | NSIS 安装包：默认“仅当前用户”安装，免管理员；可选所有用户 |
| `Mitmora_<ver>_x64_zh-CN.msi` / `_en-US.msi` | MSI 安装包：给需要组策略/批量部署的用户 |
| `mitmora-cli_<ver>_x86_64-pc-windows-msvc.zip` | 无界面命令行版 `mitmora.exe` |
| `SHA256SUMS.txt` | 以上所有文件的 SHA256 |

便携版和安装版是同一份代码，数据目录也相同：都放在当前用户的 `%APPDATA%\Mitmora`
（和 Charles、Fiddler Everywhere 等桌面应用一致），换位置、换版本或删除 exe 都不会丢 CA 和
WireGuard 密钥。编译期 feature `portable` 只用于在 `--version` 里标明产物类型。
早期便携版把数据放在 exe 同目录的 `mitmora-data\`：新版首次启动时把它**复制**到
`%APPDATA%\Mitmora`（已存在的文件不覆盖，原文件夹保留不动），并写入 `legacy-import-done`
标记，之后不再重复导入。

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
- **图标与版本信息**：桌面版和 CLI 都用 `winresource`（build script）写入 exe 资源（图标、产品名、版本号）；
  桌面版另设 `windows_subsystem = "windows"`，不弹控制台窗口。

## 3. 版本号

- 单一来源：根 `Cargo.toml` 的 `[workspace.package] version`，所有 crate 用 `version.workspace = true`；
  安装包脚本（NSIS/WiX）中的版本由 `xtask dist` 在构建时从 workspace 版本注入，不手写。
- 发布流程：`cargo xtask bump 0.3.0` → 生成 CHANGELOG（git-cliff，基于 Conventional Commits）→ PR 合并 →
  在 main 上打 `v0.3.0` tag → release 工作流自动构建并创建 **草稿** Release → 人工检查后发布。
- release 工作流第一步校验 tag 与 workspace 版本一致，不一致直接失败。
- 预发布：`v0.3.0-beta.1` 形式的 tag 发布为 pre-release。

## 4. CI 工作流 `.github/workflows/ci.yml`

触发：PR、推送到 main。目标：10 分钟内给出结果。

```yaml
name: ci
on:
  pull_request:
  push:
    branches: [main]
concurrency:
  group: ci-${{ github.ref }}
  cancel-in-progress: true
permissions:
  contents: read
env:
  CARGO_TERM_COLOR: always
  # 不设置 RUSTFLAGS：它会覆盖 .cargo/config.toml 里的静态 CRT 设置；警告由 clippy -D warnings 拦截

jobs:
  rust:
    strategy:
      fail-fast: false
      matrix:
        os: [windows-latest, ubuntu-latest]
    runs-on: ${{ matrix.os }}
    steps:
      - uses: actions/checkout@<sha>        # 所有第三方 action 固定到 commit SHA
      - run: rustup toolchain install       # 按 rust-toolchain.toml 安装（含 rustfmt、clippy）
      - uses: Swatinem/rust-cache@<sha>
      - run: cargo fmt --all --check
      - run: cargo xtask check-layers
      - run: cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
        # Linux 上排除仅 Windows 的 crate 特性，由 xtask 处理 feature 组合
      - run: cargo test --workspace --all-features --locked

  coverage:                             # 只在 Windows 跑；结果作为 lcov 制品上传，不依赖外部服务
    runs-on: windows-latest
    steps:
      - uses: actions/checkout@<sha>
      - run: rustup toolchain install && rustup component add llvm-tools-preview
      - uses: Swatinem/rust-cache@<sha>
      - uses: taiki-e/install-action@<sha>  # tool: cargo-llvm-cov
      - run: cargo llvm-cov --workspace --all-features --locked --lcov --output-path lcov.info
      - run: cargo llvm-cov report --summary-only
      - uses: actions/upload-artifact@<sha>

  deny:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@<sha>
      - uses: EmbarkStudios/cargo-deny-action@<sha>

```

说明：
- 实际文件见 `.github/workflows/ci.yml`：rust（Windows + Linux）、coverage（M2 加入）、deny 三个 job。界面测试（`egui_kittest`）随 `cargo test` 一起跑，不需要单独的 job。
- 所有 job 不修改系统代理、不装证书、不需要管理员；平台相关的 `#[ignore]` 测试不在 CI 跑。
- 依赖 mitmproxy_rs 的 `mitmora-capture` 在 Windows 上编译测试；Linux 上编译其跨平台部分。
- `fuzz` 另开定时工作流（每晚，每个目标跑固定时长），不阻塞 PR。

## 5. 发布工作流 `.github/workflows/release.yml`

```yaml
name: release
on:
  push:
    tags: ["v*"]
permissions:
  contents: write
jobs:
  build-windows:
    runs-on: windows-latest
    env:
      SIGNING_ENABLED: ${{ secrets.SIGNING_ENABLED }}   # job 级 env，step 的 if 才能读到
    steps:
      - uses: actions/checkout@<sha>
      - run: rustup toolchain install
      - uses: Swatinem/rust-cache@<sha>

      - name: verify tag matches workspace version
        run: cargo xtask verify-version "${{ github.ref_name }}"

      - name: fetch Windows capture helper
        run: cargo xtask fetch-capture-helper

      - name: installers (NSIS + MSI)
        run: cargo xtask dist installers      # 内部调用 makensis（NSIS）和 WiX 工具链生成安装包

      - name: portable exe
        run: cargo xtask dist portable        # cargo build -p mitmora-desktop --release --features portable

      - name: cli zip
        run: cargo xtask dist cli

      - name: sign (optional)
        if: ${{ env.SIGNING_ENABLED == 'true' }}
        run: cargo xtask sign target/dist   # signtool 或 Azure Trusted Signing，密钥来自 secrets

      - name: smoke test
        run: cargo xtask smoke target/dist  # 便携版与 CLI：--version；CLI selftest：起代理→本地请求→校验记录

      - name: checksums
        run: cargo xtask checksums target/dist

      - uses: softprops/action-gh-release@<sha>
        with:
          draft: true
          prerelease: ${{ contains(github.ref_name, '-') }}
          files: target/dist/*
          body_path: target/dist/RELEASE_NOTES.md   # 由 git-cliff 生成本版本段落
```

要点：
- 打包逻辑全部写在 `xtask dist` 里（Rust），工作流只调用命令；本地也能 `cargo xtask dist all` 复现同样的产物。
- 签名是可选的：没配置 secrets 时跳过，并在 Release 说明里注明“未签名，首次运行可能出现 SmartScreen 提示”。
- 产物命名、目录统一由 xtask 决定，工作流里不出现硬编码文件名。

## 6. 安装包细节

- NSIS：仓库内维护 `.nsi` 脚本，由 xtask 注入版本与文件列表；默认仅当前用户安装（免管理员）/ 可选所有用户；开始菜单快捷方式；卸载时询问是否删除用户数据
  （默认保留，CA 私钥在里面）；卸载前若系统代理指向本程序，先恢复。
- MSI：WiX 生成，提供中英文两个包。
- 升级：安装包覆盖安装保持数据目录不变；升级前通过单实例机制通知运行中的实例退出。
- 两种形态都不在安装时自动导入证书或修改系统代理，由用户在程序内操作。

## 7. 本地复现

```powershell
cargo xtask fetch-windivert
cargo xtask dist all      # 产物在 target\dist\
cargo xtask smoke target\dist
```
