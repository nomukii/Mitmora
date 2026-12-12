# Mitmora

English | [中文](README.md)

A native intercepting proxy for debugging, written in Rust. It uses
[mitmproxy](https://github.com/mitmproxy/mitmproxy) as its technical reference, reuses the low-level
components of [mitmproxy_rs](https://github.com/mitmproxy/mitmproxy_rs), ships a modern, Chinese-first
(and English) native GUI with a built-in MCP server for other agents, and runs on Windows as a
single executable.

## Download Mitmora 1.0

Get Mitmora for Windows x64 from [GitHub Releases](https://github.com/nomukii/Mitmora/releases/latest).
Run the portable executable directly or use `_x64-setup.exe` for a per-user installation.
MSI packages are available in English and Chinese for managed deployments. Download the CLI archive
for headless use. See the [user guide](docs/user-guide.md) for setup.

## Features

- HTTPS interception for HTTP/1, HTTP/2 and WebSocket, compatible with mitmproxy's CA files,
  flow files and filter expressions
- Intercept and edit, replay, map local/remote, rewrite rules
- One-click system proxy and certificate installation, phone capture through WireGuard via a QR
  code, per-process local capture
- Native GUI (egui) with a domain filter sidebar. Flow details open beside the list in wide windows
  and below it in narrow windows, with separate Request and Response tabs.
- Export selected, filtered or all flows as HAR 1.2; import HAR files or drop them onto the window
- Native MCP support: other agents can query, mark, resume and replay flows, and the GUI reflects
  their actions live
- Portable single-file exe, NSIS/MSI installers and a command-line build

## Trying the desktop and CLI from source

```powershell
cargo run -p mitmora-desktop                            # launch native egui desktop UI (default 127.0.0.1:8080)
cargo run -p mitmora-cli -- run                         # headless proxy on 127.0.0.1:8080, print flows
cargo run -p mitmora-cli -- run --mcp                   # also enable embedded MCP server (127.0.0.1:8000/mcp with bearer token)
cargo run -p mitmora-cli -- run -w capture.mitm         # save completed flows to a new mitmproxy file
cargo run -p mitmora-cli -- run -r capture.mitm         # read and print the file offline, then exit
cargo run -p mitmora-cli -- run -p 9090 --flow-detail 2 # other port, also print headers
curl -x http://127.0.0.1:8080 http://mitmora.com/
curl -x http://127.0.0.1:8080 --cacert "$env:APPDATA\Mitmora\mitmproxy-ca-cert.pem" --ssl-no-revoke https://mitmora.com/
```

Visit `http://mitmora.local/` through the proxy to open the CA certificate download page (`.pem` / `.cer`; `mitm.it` also works as a silent alias).

MCP flags (in the desktop app, toggle MCP and copy the client config JSON under Settings → MCP Server):
`--mcp`, `--mcp-port PORT` (default 8000, bound to `127.0.0.1`), `--mcp-read-only`,
`--mcp-token TOKEN` (random by default), `--mcp-show-config` (prints client configuration), `--mcp-no-token`.

External plugins (resource packs and sandboxed QuickJS script plugins, managed on the Plugins page and under Settings → Appearance):
- Dev mode with live hot reload: `mitmora run --plugin plugins/examples/api-rewrite`
- Package CLI: `mitmora plugin pack <dir> <out.mitmora-plugin>`, `inspect`, `install`, `uninstall`, `list`, `exec`
- TypeScript SDK definitions and examples live in `plugins/sdk/` and `plugins/examples/` (API rewrite script, Japanese locale pack, Sunset Dark theme).
- Official plugin registry: <https://github.com/nomukii/Mitmora-Plugins>, built into the desktop app's repository list.

In the desktop app, open Settings → About to check for stable updates or click Check for updates.
When a newer version is available, read its release notes and click Update to download, install, and restart Mitmora.

HTTPS: on first start Mitmora creates a mitmproxy-compatible CA (`mitmproxy-ca.pem`,
`mitmproxy-ca-cert.pem/.cer`, and PKCS#12 `.p12` bundles) in its data directory (`%APPDATA%\Mitmora`
for both the installer and the portable exe, or `--data-dir` for CLI). An existing
mitmproxy CA in `~/.mitmproxy` is copied and reused (the original is left in place). In the desktop
app, Settings → System provides one-click current-user CA install/uninstall, system proxy toggle
with crash recovery and upstream chaining detection, tray integration, and the first-run setup
guide; the CLI provides `mitmora cert status|path|export|install|uninstall` and `mitmora selftest`.
The curl bundled with Windows reports `CERT_TRUST_REVOCATION_STATUS_UNKNOWN` for CAs without
revocation information; pass `--ssl-no-revoke`.

Common flags: `--listen HOST:PORT`, `--listen-host`, `-p/--listen-port`, `--data-dir`,
`--ignore-hosts REGEX`, `--allow-hosts REGEX`, `-k/--ssl-insecure`, `--set option=value`
(mitmproxy option names, e.g. `body_size_limit=10m`, `stream_large_bodies=1m`, `upstream_cert=false`, `ignore_hosts=…`),
`--flow-detail 0-3`, `-q`, `--showhost`.

Proxy modes use mitmproxy's `--mode` syntax and can be repeated to run several side by side (one
listening port each): `-m regular` (default, port 8080), `-m socks5` (default port 1080),
`-m upstream:http://127.0.0.1:10809` (everything goes through another proxy; authenticate with
`--set upstream_auth=user:password`), `-m reverse:https://mitmora.com@8443` (reverse proxy),
`-m regular@8081 -m socks5@127.0.0.1:1081`.

Rewrite rules use mitmproxy's syntax (`/` may be any separator; the filter is optional):

```powershell
mitmora run --map-local "|mitmora.com/static|D:\site" `
  -M "|^https://api\.mitmora\.com/|http://localhost:3000/" `
  -H "/~q/X-Debug/1" -B "/~s/foo/bar" `
  --set "block_list=/~d ads.mitmora.com/404" --anticache --anticomp --stickycookie "~d mitmora.com"
```

## Building from source

Requires Rust (version pinned in `rust-toolchain.toml`; rustup installs it automatically).
You also need a C compiler (for the aws-lc-rs TLS crypto library): on Windows, the C++ workload of
Visual Studio Build Tools.

```powershell
cargo build --workspace
cargo xtask ci             # full check: fmt, layering, clippy, tests, cargo-deny
cargo xtask dist portable  # build single-file portable exe into target/dist/
cargo xtask dist cli       # build headless CLI zip into target/dist/
cargo xtask smoke target/dist
cargo xtask checksums target/dist
```

## Documentation

- [User guide (Chinese)](docs/user-guide.md)
- [1.0.1 release notes](docs/release-notes-1.0.1.md) · [1.0.0 release notes](docs/release-notes-1.0.0.md) (Chinese)

Design documents are written in Chinese:
[requirements](docs/REQUIREMENTS.md), [architecture](docs/ARCHITECTURE.md),
[roadmap](docs/ROADMAP.md), [packaging](docs/PACKAGING.md), [ADRs](docs/adr/).
See [CONTRIBUTING.md](CONTRIBUTING.md) to get involved.

## License

[MIT](LICENSE). Contains designs and code derived from mitmproxy / mitmproxy_rs (MIT); see
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
