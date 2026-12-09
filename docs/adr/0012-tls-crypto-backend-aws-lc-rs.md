# ADR-0012 TLS 与证书统一使用 rustls + aws-lc-rs 加密后端

- 状态：已接受
- 日期：2026-12-09
- 相关：FR-TLS-001/002/003、NFR-SEC-004、ARCHITECTURE.md §5（mitmora-tls）、§7

## 背景

M2 需要：生成 CA、读取 mitmproxy 写出的 CA（`mitmproxy-ca.pem`，PKCS#1 `RSA PRIVATE KEY`
+ 证书）、按主机签发证书、作为 TLS 服务端和客户端握手。rustls 与 rcgen 都支持两种加密后端：
`ring` 和 `aws-lc-rs`。mitmproxy_rs 通过 boringtun 依赖 ring。

实际对比：

- rustls 0.23.48 起把 `crypto::ring::default_provider()` 标记为废弃（不支持后量子密钥交换），
  上游的默认和长期方向是 aws-lc-rs。
- rcgen 在 ring 后端下不能生成 RSA 密钥，也只能读取 PKCS#8 私钥；读 mitmproxy 的 PKCS#1 密钥
  需要我们自己做 DER 转换。aws-lc-rs 后端直接支持 RSA 生成和 PKCS#1/SEC1 读取。
- aws-lc-sys 0.47 对 Windows x86_64 等常见目标自带 cc 构建脚本和预编译汇编，无需 CMake、NASM，
  本机首次构建约 30 秒；许可证（ISC、Apache-2.0、
  MIT、BSD-3-Clause 的组合）都在 `deny.toml` 白名单内。

## 决策

1. `rustls`、`tokio-rustls`、`rcgen` 一律启用 `aws_lc_rs` 后端、关闭默认特性，不启用 `ring`。
   `mitmora-capture` 经 mitmproxy_rs 间接带入的 ring 不受此约束（ADR-0003 的隔离范围内）。
2. 新生成的 CA 与 mitmproxy 一致：RSA-2048、SHA-256，CN/O 为产品名，有效期 10 年并回拨 2 天；
   站点证书复用 CA 密钥（与 mitmproxy 相同，签发只需一次签名），有效期 199 天，随机 128 位序列号。
3. 读取 CA 时保留私钥原格式（PKCS#1/PKCS#8/SEC1），写回时格式不变：载入 mitmproxy 的 CA 再写出与原文件
   逐字节相同（有对照测试）。

## 备选方案

- **ring**：与 mitmproxy_rs 同一套，但已被 rustls 废弃，且需要自己实现 PKCS#1→PKCS#8 转换、
  只能生成 ECDSA CA（与 mitmproxy 的 RSA CA 不一致）。
- **OpenSSL**：被 `deny.toml` 禁止（ARCHITECTURE §7）。

## 后果

- 构建需要 C 编译器（GitHub Actions 的 Windows/Ubuntu 镜像自带），README 已写明。
- 依赖树里可能同时存在 ring（capture）和 aws-lc-rs，二进制体积会增加，打包时关注。
