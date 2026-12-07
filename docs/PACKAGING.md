# Mitmora 构建、打包与发布

> 状态：v0.1 草案（2026-12-07）。下面的 YAML 是骨架，实现时以能跑通为准，并把实际文件回写到这里的要点中。

## 1. 产物

每次发布（推送 `v*` tag）由 GitHub Actions 在 `windows-latest` 上构建，上传到 GitHub Release：

| 文件 | 说明 |
| --- | --- |
| `Mitmora_<ver>_x64-portable.exe` | 便携版单文件：双击即用，数据放在 exe 同目录 `mitmora-data\` |
| `Mitmora_<ver>_x64-setup.exe` | NSIS 安装包：默认“仅当前用户”安装，免管理员；可选所有用户 |
| `Mitmora_<ver>_x64_zh-CN.msi` / `_en-US.msi` | MSI 安装包：给需要组策略/批量部署的用户 |
| `mitmora-cli_<ver>_x86_64-pc-windows-msvc.zip` | 无界面命令行版 `mitmora.exe` |
| `SHA256SUMS.txt` | 以上所有文件的 SHA256 |

便携版和安装版是同一份代码，区别只在编译期 feature `portable`（决定数据目录位置），
不靠运行时猜测，行为可预期、可测试。

## 2. 单文件的实现要点

- **前端资源内嵌**：`web/dist` 由 `mitmora-api` 用 `rust-embed` 编进二进制；桌面窗口加载本地 API 地址。
- **静态 CRT**：`.cargo/config.toml` 中
  ```toml
  [target.x86_64-pc-windows-msvc]
  rustflags = ["-C", "target-feature=+crt-static"]
  ```
  使 exe 不依赖 VC++ 运行库。
- **WebView2**：Windows 11 自带；Windows 10 多数已安装。便携版检测不到 WebView2 时用系统浏览器打开界面
  （FR-SYS-006）；安装包配置为内嵌 WebView2 引导程序，缺失时自动安装。
- **WinDivert（本机抓包）**：CI 下载固定版本的 WinDivert 发行包并校验 SHA256，放到
  `crates/mitmora-capture/assets/`（git 忽略），`include_bytes!` 编入（feature `local-capture`）；
  运行时释放到 `<数据目录>\bin\windivert-<版本>\` 再启动重定向器。WinDivert 为 LGPLv3/GPLv2 双许可，
  作为独立文件分发，在 `THIRD_PARTY_NOTICES.md` 中声明并附许可文本。
- **图标与版本信息**：通过 Tauri 配置（桌面版）和 `winresource`（CLI）写入 exe 资源（图标、产品名、版本号）。

## 3. 版本号

- 单一来源：根 `Cargo.toml` 的 `[workspace.package] version`，所有 crate 用 `version.workspace = true`；
  Tauri 配置与 `web/package.json` 的版本由 `cargo xtask bump <ver>` 同步修改。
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
      - name: coverage (windows only)
        if: matrix.os == 'windows-latest'
        run: cargo llvm-cov --workspace --lcov --output-path lcov.info
      - uses: codecov/codecov-action@<sha>
        if: matrix.os == 'windows-latest'

  deny:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@<sha>
      - uses: EmbarkStudios/cargo-deny-action@<sha>

  web:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@<sha>
      - uses: pnpm/action-setup@<sha>
      - uses: actions/setup-node@<sha>
        with: { node-version-file: web/.nvmrc, cache: pnpm, cache-dependency-path: web/pnpm-lock.yaml }
      - run: pnpm -C web install --frozen-lockfile
      - run: pnpm -C web lint
      - run: pnpm -C web typecheck
      - run: pnpm -C web test
      - run: cargo xtask gen-api --check   # 前端 API 类型与后端 OpenAPI 一致
      - run: pnpm -C web build

  e2e:
    needs: [rust, web]
    runs-on: windows-latest
    steps:
      - uses: actions/checkout@<sha>
      # 构建 web + mitmora-cli，Playwright 启动 `mitmora run --web --data-dir <临时目录>` 跑界面测试
      - run: cargo xtask e2e
```

说明：
- M0 已落地的实际文件见 `.github/workflows/ci.yml`：rust（Windows + Linux）、deny、web 三个 job。
  coverage 在 M1 有实际代码后加入，`gen-api --check` 与 e2e 在 M5 加入。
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
      - uses: dtolnay/rust-toolchain@<sha>
      - uses: Swatinem/rust-cache@<sha>
      - uses: pnpm/action-setup@<sha>
      - uses: actions/setup-node@<sha>
        with: { node-version-file: web/.nvmrc, cache: pnpm, cache-dependency-path: web/pnpm-lock.yaml }

      - name: verify tag matches workspace version
        run: cargo xtask verify-version "${{ github.ref_name }}"

      - name: fetch WinDivert (pinned + sha256)
        run: cargo xtask fetch-windivert

      - name: build web
        run: |
          pnpm -C web install --frozen-lockfile
          pnpm -C web build

      - name: installers (NSIS + MSI)
        run: cargo xtask dist installers      # 内部调用 tauri build --bundles nsis,msi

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

- NSIS：`installMode = currentUser`（默认）/ 可选 `both`；开始菜单快捷方式；卸载时询问是否删除用户数据
  （默认保留，CA 私钥在里面）；卸载前若系统代理指向本程序，先恢复。
- MSI：WiX 生成，提供中英文两个包。
- 升级：安装包覆盖安装保持数据目录不变；升级前通过单实例机制通知运行中的实例退出。
- 两种形态都不在安装时自动导入证书或修改系统代理，由用户在程序内操作。

## 7. 本地复现

```powershell
pnpm -C web install; pnpm -C web build
cargo xtask fetch-windivert
cargo xtask dist all      # 产物在 target\dist\
cargo xtask smoke target\dist
```
