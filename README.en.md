# Mitmora

English | [中文](README.md)

A native intercepting proxy for debugging, written in Rust. It uses
[mitmproxy](https://github.com/mitmproxy/mitmproxy) as its technical reference, reuses the low-level
components of [mitmproxy_rs](https://github.com/mitmproxy/mitmproxy_rs), ships a Chinese-first
(and English) GUI, and runs on Windows as a single executable.

> Early development (milestone M0: repository skeleton). There is no usable release yet.

## Planned features

- HTTPS interception for HTTP/1, HTTP/2 and WebSocket, compatible with mitmproxy's CA files,
  flow files and filter expressions
- Intercept and edit, replay, map local/remote, rewrite rules
- One-click system proxy and certificate installation, phone capture through WireGuard via a QR
  code, per-process local capture
- Built-in MCP server so AI clients can query and act on flows
- Portable single-file exe, NSIS/MSI installers and a command-line build

## Building from source

Requires Rust (version pinned in `rust-toolchain.toml`; rustup installs it automatically),
Node.js 22+ and pnpm. On Windows you also need the C++ workload of Visual Studio Build Tools.

```powershell
cargo build --workspace
pnpm -C web install
pnpm -C web build
cargo xtask ci        # full check: fmt, layering, clippy, tests, cargo-deny, frontend
```

## Documentation

Design documents are written in Chinese:
[requirements](docs/REQUIREMENTS.md), [architecture](docs/ARCHITECTURE.md),
[roadmap](docs/ROADMAP.md), [packaging](docs/PACKAGING.md), [ADRs](docs/adr/).
See [CONTRIBUTING.md](CONTRIBUTING.md) to get involved.

## License

[MIT](LICENSE). Contains designs and code derived from mitmproxy / mitmproxy_rs (MIT); see
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
