# 参与贡献 / Contributing

感谢你愿意参与 Mitmora！Issues and pull requests in English are welcome too.

## 开始之前

1. 读 [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) 了解 crate 分层，读 [docs/ROADMAP.md](docs/ROADMAP.md)
   看当前里程碑。较大的改动请先开 issue 讨论方案。
2. 完整的编码、测试与安全规范在 [CLAUDE.md](CLAUDE.md)（人和 AI 协作者共用同一份规范）。

## 开发流程

```powershell
cargo xtask ci              # 提交 PR 前必须全部通过
cargo xtask ci --rust-only  # 只跑 Rust 部分
cargo xtask check-layers    # 只检查依赖方向
cargo test -p mitmora-proto # 单个 crate 的测试
pnpm -C web dev             # 前端开发服务器
```

需要先安装 `cargo install cargo-deny --locked`。

## 规则摘要

- **依赖只能向下**：分层规则由 `cargo xtask check-layers` 在 CI 中强制执行。确需例外时先写 ADR。
- **测试**：新功能和 bug 修复都要有测试；bug 修复先写能复现问题的失败测试。
- **不碰本机真实环境**：测试不得修改系统代理、证书库或用户数据目录，不得触发 UAC。
- **新依赖**：确认维护状态和许可证（`deny.toml` 白名单），在 PR 描述里写一句为什么需要它。
- **语言**：代码、注释、提交信息、PR 标题用英文；`docs/` 下的设计文档以中文为主；界面文字走 i18n。

## 提交信息

使用 [Conventional Commits](https://www.conventionalcommits.org/)，英文，范围用 crate 名去掉
`mitmora-` 前缀，例如：

```
feat(proxy): support HTTP CONNECT tunneling
fix(proto): reject chunk sizes larger than the body limit
docs(adr): add ADR-0006 flow storage
```

一个提交只做一件事。`CHANGELOG.md` 在发布时由 [git-cliff](https://git-cliff.org/) 根据提交信息生成。

## 架构决策

改变 crate 边界、公共 trait、依赖方向或安全默认值时，在 `docs/adr/` 新增一篇 ADR
（背景 / 决策 / 备选方案 / 后果），编号顺延，不改写已接受的 ADR，而是新写一篇取代它。

## 行为准则

参与本项目即表示同意遵守 [行为准则](CODE_OF_CONDUCT.md)。
