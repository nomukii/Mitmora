# Changelog

All notable changes to this project are documented in this file. It is generated from
[Conventional Commits](https://www.conventionalcommits.org/) by [git-cliff](https://git-cliff.org/)
(`cliff.toml`); do not edit released sections by hand.

## [1.0.3] - 2026-12-12

### Features

- **ui**: Request and response each have Body and Headers tabs, opening on the body; bodies copy whole or by selection; the flow table shows method, status and URL by default

### Bug Fixes

- **plugins**: One availability rule for every plugin: disabled, auto-disabled or dependency-less plugins withdraw their actions, tabs, tools, columns, views, languages, themes, MCP tools and rules, and results of calls made before a change are dropped
- **ui**: Disabling the MCP, interception, rules or certificate page plugin removes its settings and entries and stops its service
- **ui**: The built-in Chinese and English languages and light and dark themes are no longer listed as plugins that could not actually be disabled

## [1.0.2] - 2026-12-11

### Features

- Plugin workspaces, settings pages, global action search, and background tasks
- Flow comparison, GraphQL operation columns, and live previews for SSE and NDJSON
- Redacted HAR previews before export

### Bug Fixes

- **plugins**: Reject packages whose entries differ only in case; keep the previous version when an update fails
- **proxy**: Never retry non-idempotent requests on a stale connection; read the client's body with the framing it sent; end a relay as soon as one side fails; tcp_hosts win over HTTP/2; close clients that send no request head
- **proxy**: Changed options (including ssl_insecure) apply to new connections at once
- **runtime**: Header-only edits keep the original body; failed patches commit nothing; cancelled replays settle
- **platform**: The system proxy restore record survives partial failures and never overwrites settings changed by others; the system proxy needs a running listener
- **plugins**: Script calls share one end-to-end budget with a bounded queue; KV writes are atomic and report failures; reloads are serialized; dependency resolution no longer depends on scan order; a failed script start stops required dependents
- **mcp**: Plugin prompts and resources can be read; read-only sessions verify plugin permissions; invalid patch fields are rejected; new `list_exporters` and `export_with_plugin` tools
- **ui**: Pause hides new flows; the intercept filter applies on Enter; large bodies render off the UI thread; long message lists are virtualized; settings save errors are shown
- **official plugins**: Redacted HAR masks additional sensitive fields and omits binary content; GraphQL skips large non-GraphQL JSON; Token Decoder and SSE viewer handle out-of-range input

## [1.0.1] - 2026-12-11

### Features

- In-app updates with release notes; move About into Settings

### Miscellaneous

- Release 1.0.1

## [1.0.0] - 2026-12-11

### Miscellaneous

- **release**: Prepare Mitmora 1.0.0

## [1.0.0-rc.3] - 2026-12-11

### Features

- **ui**: Visible toasts, foldable TLS notices, grouped process picker; fix upstream chaining

### Bug Fixes

- Show streamed response heads live and expose transport payloads over MCP
- **mcp**: Keep idle sessions alive while the server runs

### Documentation

- **roadmap**: Mark the first release workflow run done

### Miscellaneous

- Release 1.0.0-rc.3

## [1.0.0-rc.2] - 2026-12-11

### Features

- Browse and install plugins from the repositories

### Miscellaneous

- Release 1.0.0-rc.2

## [1.0.0-rc.1] - 2026-12-10

### Features

- **xtask**: Add ci and check-layers commands
- **web**: Scaffold Vite + React + TypeScript frontend with i18n
- **model**: Add HTTP flow, message, header and connection types
- **proto**: Add sans-IO HTTP/1 parser, framing, body decoder and assembler
- **proxy**: Add regular-mode HTTP/1 proxy with addon hooks and keep-alive
- **store**: Add in-memory flow store with eviction and change events
- **addons**: Add mitmdump-style console_dump addon
- **runtime**: Assemble proxy, flow store recorder and console dump
- **cli**: Add mitmora run command
- **tls**: Add mitmproxy-compatible certificate authority and certificate issuing
- **tls**: Add certificate cache and ClientHello parser
- **tls**: Derive leaf names from connection and add rustls configs
- **model**: Record TLS details on client and server connections
- **proxy**: Intercept TLS inside CONNECT tunnels
- M3 protocols (content coding, streaming, WebSocket, HTTP/2, raw TCP) (#4)
- **plugin-api**: Parse and validate plugin descriptors
- **model**: Add Request::pretty_host, as mitmproxy's
- **filter**: Parse and match mitmproxy filter expressions
- **plugins**: Load bundled plugins and dispatch their flow hooks
- **proxy**: Let addons kill HTTP flows
- **proxy**: Route each request to its own destination
- **addons**: Add mitmproxy-compatible rewrite rules
- **plugins**: Apply rules that plugins provide
- **proxy**: Hold intercepted flows until resumed or killed
- **proxy**: Replay client requests
- **proxy**: Parse mode specs and run one server per mode
- **proxy**: Add SOCKS5 mode
- **proxy**: Add upstream proxy mode
- **proxy**: Add reverse proxy mode
- **contentview**: Add built-in body views and gRPC/Protobuf/MsgPack decoders
- **formats**: Add cURL, raw HTTP, fetch and Python requests exporters
- **store**: Support large-body disk spilling, revert and duplicate
- **plugins**: Add message bus, TLS failure hook, onboarding page and font discovery
- **runtime**: Finalize service traits and implementations
- **mcp**: Add rmcp Streamable HTTP server plugin with auth and host/origin guards
- **cli**: Add --mcp flags to expose embedded MCP server
- **ui**: Add native egui UI with extension points, Fluent i18n, themes and kittest
- **desktop**: Assemble native desktop app with runtime, UI and MCP
- **addons**: Brand certificate onboarding page at mitmora.local
- **ui**: Redesign modern layout, icon, toggle switches and fix settings overlap
- **ui**: Fix layout misalignment, refine Linear/Raycast theme and remove test hints
- **ui**: Move MCP server controls into Settings category
- **plugins**: Add resource loader, QuickJS sandbox runtime and .mitmora-plugin packaging
- **runtime**: Wire dynamic external plugins, MCP tool dispatch, CLI plugin commands and SDK examples
- **ui**: Add M6 plugin manager, external themes/locales and declarative plugin UI
- **platform**: Add Windows system proxy recovery, cert trust, PKCS#12, tray, single-instance and CLI cert/selftest
- **ui,desktop**: Add M7 system integration UI, onboarding guide and DesktopHost tray bridge
- **dist,release**: Add xtask dist/smoke/checksums, NSIS installer script, release workflow and M7 docs
- **model**: Record capture source and process metadata on connections
- **platform**: Add network interface listing and window helpers for capture
- **capture**: Wrap mitmproxy_rs WireGuard and local process capture
- **proxy**: Serve transparently captured connections without CONNECT
- **runtime**: Add WireGuard and local capture modes to the mode service
- **ui,desktop**: Add capture settings with process and bind pickers that size to their lists
- **platform,ui**: Keep data in %APPDATA%\Mitmora and offer one-click CA install wherever the CA is mentioned
- **formats**: Add HAR 1.2 export and import with mitmproxy compatibility fixtures
- **runtime**: Export and import HAR files through FlowService
- **ui**: Add host sidebar, multi-select, HAR export/import and a full-width detail pane
- Read and write mitmproxy flow files, harden 1.0 packaging and check app updates
- **ui**: Split the activity bar into pages and add the About page
- **desktop**: Embed the application icon in the executable
- **plugins**: Reserve the com.mitmora namespace for official plugins
- Keep user settings across restarts in settings.json

### Bug Fixes

- **tls,desktop**: Export PKCS#12 for PKCS#1 RSA CA keys and show startup errors in a dialog
- **runtime**: Announce HAR-imported flows on the event bus
- **packaging**: Give the MSI an install wizard and a Start menu shortcut
- **packaging**: Use the .ico for the MSI product icon
- **ui**: Show flow and log times in the local time zone
- **desktop**: Only drop the tray explicitly on Windows
- **ci**: Download NSIS with curl in the release workflow
- **ci**: Pass --prerelease to gh as one argument

### Performance

- **proxy,store**: Pipeline streamed bodies and benchmark against an ideal relay

### Refactor

- Replace web frontend and mitmora-api with native mitmora-ui crate
- **model**: Parse query strings and cookies in the model

### Documentation

- Add requirements, architecture, roadmap and packaging drafts
- Add license, contributing guide, security policy and third-party notices
- Add ADR-0001 to ADR-0005 and mark milestone M0 done
- **adr**: Switch to a native egui UI with MCP as the external interface (ADR-0009)
- **roadmap**: Move MCP server from M8 to M5 alongside the native UI
- **adr**: Define plugin extension points (ADR-0010) and add plugin crate skeletons
- Document HTTPS interception and complete M2
- **adr**: Record M5 egui backend, font, IME and tray spike
- Document M8 capture, the Windows capture helper ADR and manual tests

### Build and CI

- Add CI workflow, Dependabot, issue and PR templates
- Add coverage job with cargo llvm-cov
- Pin mitmproxy_rs v0.12.16 and raise MSRV to 1.95 for M8 capture

### Miscellaneous

- Add workspace configuration and empty crate skeletons
- Drop redundant homepage manifest field
- Point repository links to nomukii/Mitmora
- Declare M1 workspace dependencies and the mitmora-tests crate
- Add end-to-end HTTP proxy tests with hyper upstream and reqwest client
- Write fixture VERSION file with LF line endings
- Remove insta pending-snap file and ignore pending snapshots
- Use the project's own com.mitmora namespace for example plugin IDs
- Use the project's mitmora.com domain instead of example.com
- Release 1.0.0-rc.1
