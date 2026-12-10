use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mitmora_runtime::{
    Options, PluginId, PluginService, PluginStatus, Runtime, RuntimeConfig, pack_plugin,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("mitmora-rt-ext-{tag}-{nanos}"));
    let _ = fs::create_dir_all(&dir);
    dir
}

async fn start_echo_upstream()
-> std::io::Result<(std::net::SocketAddr, tokio::task::JoinHandle<()>)> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let task = tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                let _ = socket.read(&mut buf).await;
                let resp = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 15\r\nConnection: close\r\n\r\n{\"origin\":true}";
                let _ = socket.write_all(resp).await;
            });
        }
    });
    Ok((addr, task))
}

async fn send_via_proxy(
    proxy_addr: std::net::SocketAddr,
    url: &str,
    host: &str,
) -> std::io::Result<String> {
    let mut stream = TcpStream::connect(proxy_addr).await?;
    let req = format!("GET {url} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).await?;
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).await?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

#[tokio::test]
async fn example_plugins_load_rewrite_and_support_dynamic_lifecycle() {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    let examples = repo_root.join("plugins").join("examples");
    let plugins_dir = temp_dir("managed-plugins");
    let data_dir = temp_dir("plugin-data");

    // Pack the example plugins and list them in a local stand-in for the official index:
    // com.mitmora.* archives install only when the index has their exact SHA-256.
    let archives = temp_dir("archives");
    let mut entries = Vec::new();
    for name in ["api-rewrite", "locale-ja", "theme-sunset"] {
        let archive = archives.join(format!("{name}.mitmora-plugin"));
        let descriptor = pack_plugin(&examples.join(name), &archive).unwrap();
        entries.push(serde_json::json!({
            "id": descriptor.id().as_str(),
            "name": name,
            "version": descriptor.version().to_string(),
            "downloadUrl": format!("https://plugins.mitmora.com/{name}.mitmora-plugin"),
            "sha256": sha256_hex(&fs::read(&archive).unwrap()),
        }));
    }
    let official_index = data_dir.join("official-index.json");
    let index = serde_json::json!({ "schemaVersion": 1, "plugins": entries });
    fs::write(&official_index, index.to_string()).unwrap();

    let runtime = Arc::new(
        Runtime::build(RuntimeConfig {
            options: Options {
                listen_port: Some(0),
                ..Options::default()
            },
            plugins_dir: Some(plugins_dir.clone()),
            plugin_data_dir: Some(data_dir.clone()),
            official_plugin_repository: Some(format!("file://{}", official_index.display())),
            ..RuntimeConfig::default()
        })
        .unwrap(),
    );

    let preview = runtime
        .inspect_plugin_archive(&archives.join("api-rewrite.mitmora-plugin"))
        .unwrap();
    assert_eq!(preview.descriptor.id().as_str(), "com.mitmora.api-rewrite");
    assert!(preview.permissions.storage);

    // Install script + locale + theme example plugins dynamically while proxy is running!
    let proxy = runtime.start().await.unwrap();
    let proxy_addr = proxy.local_addr();

    let installed_script = runtime
        .install_plugin_archive(&archives.join("api-rewrite.mitmora-plugin"))
        .unwrap();
    assert_eq!(installed_script.status, PluginStatus::Loaded);
    // Directories cannot be verified, so official ids only install from listed archives.
    let refused = runtime
        .install_plugin_dir(&examples.join("locale-ja"))
        .unwrap_err();
    assert_eq!(refused.code, "plugin_install_failed");
    for name in ["locale-ja", "theme-sunset"] {
        let archive = archives.join(format!("{name}.mitmora-plugin"));
        runtime.install_plugin_archive(&archive).unwrap();
    }
    // An archive that differs from the listed one is refused.
    let altered = archives.join("altered.mitmora-plugin");
    let mut bytes = fs::read(archives.join("theme-sunset.mitmora-plugin")).unwrap();
    bytes.extend_from_slice(b"trailing");
    fs::write(&altered, bytes).unwrap();
    let refused = runtime.install_plugin_archive(&altered).unwrap_err();
    assert_eq!(refused.code, "plugin_not_official");

    assert_eq!(runtime.plugin_locales().len(), 1);
    assert_eq!(runtime.plugin_locales()[0].decl.code, "ja");
    assert_eq!(runtime.plugin_themes().len(), 1);
    assert_eq!(runtime.plugin_themes()[0].decl.id.as_str(), "sunset");

    // Custom repository manual update check (file:// index).
    let repo_file = data_dir.join("repo-index.json");
    fs::write(
        &repo_file,
        r#"{
            "schemaVersion": 1,
            "name": "Local Test Repo",
            "plugins": [
                {
                    "id": "com.mitmora.api-rewrite",
                    "name": "API Response Rewriter",
                    "version": "1.1.0",
                    "apiVersion": "^1",
                    "downloadUrl": "https://repo.local/api-rewrite-1.1.0.mitmora-plugin"
                }
            ]
        }"#,
    )
    .unwrap();
    runtime.set_plugin_repositories(vec![format!("file://{}", repo_file.display())]);
    let updates = runtime.check_plugin_updates();
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].available.to_string(), "1.1.0");

    // Proxy a request matching `~d api.demo.local` and verify script rewrites it live.
    let (upstream_addr, upstream_task) = start_echo_upstream().await.unwrap();
    let url = format!("http://127.0.0.1:{}/hello", upstream_addr.port());
    let resp = send_via_proxy(proxy_addr, &url, "api.demo.local")
        .await
        .unwrap();
    assert!(resp.contains("X-Mitmora-Rewritten: true"), "resp={resp}");
    assert!(resp.contains(r#""rewriteCount":1"#), "resp={resp}");

    // Verify script MCP tool returns updated count.
    let pid: PluginId = "com.mitmora.api-rewrite".parse().unwrap();
    let stats = runtime
        .call_plugin_extension(&pid, "mcpTool", "stats", &serde_json::json!({}))
        .await
        .unwrap();
    assert_eq!(stats["rewriteCount"], 1);

    // Disable the plugin dynamically without restarting the proxy.
    runtime.set_plugin_enabled(&pid, false).unwrap();
    let resp2 = send_via_proxy(proxy_addr, &url, "api.demo.local")
        .await
        .unwrap();
    assert!(resp2.contains(r#"{"origin":true}"#), "resp2={resp2}");

    // Uninstall dynamically and confirm directory removal.
    assert!(runtime.uninstall_plugin(&pid).unwrap());
    assert!(!plugins_dir.join("com.mitmora.api-rewrite").exists());

    proxy.shutdown().await;
    upstream_task.abort();
    let _ = fs::remove_dir_all(&plugins_dir);
    let _ = fs::remove_dir_all(&data_dir);
    let _ = fs::remove_dir_all(&archives);
}

#[tokio::test]
async fn external_rule_pack_resolves_map_local_files_inside_plugin_dir() {
    let pack_dir = temp_dir("rule-pack");
    fs::create_dir_all(pack_dir.join("responses")).unwrap();
    fs::write(
        pack_dir.join("responses/user.json"),
        r#"{"fromRulePackFile":true}"#,
    )
    .unwrap();
    fs::write(
        pack_dir.join("plugin.json"),
        r#"{
            "id": "com.mitmora.rulepack",
            "name": "Local File Rule Pack",
            "version": "1.0.0",
            "compatibility": { "apiVersion": "^1" },
            "extensions": {
                "mitmora.rule": [
                    {
                        "id": "mockUser",
                        "type": "mapLocal",
                        "match": "~d pack.local",
                        "url": "/user$",
                        "file": "responses/user.json"
                    }
                ]
            }
        }"#,
    )
    .unwrap();

    let runtime = Runtime::build(RuntimeConfig {
        options: Options {
            listen_port: Some(0),
            ..Options::default()
        },
        dev_plugin_dirs: vec![pack_dir.clone()],
        ..RuntimeConfig::default()
    })
    .unwrap();
    let proxy = runtime.start().await.unwrap();
    let resp = send_via_proxy(proxy.local_addr(), "http://pack.local/user", "pack.local")
        .await
        .unwrap();
    assert!(resp.contains("200 OK"), "resp={resp}");
    assert!(resp.contains(r#"{"fromRulePackFile":true}"#), "resp={resp}");

    proxy.shutdown().await;
    let _ = fs::remove_dir_all(&pack_dir);
}

#[tokio::test]
async fn ten_installed_script_plugins_keep_unmatched_forwarding_overhead_low() {
    let plugins_dir = temp_dir("perf-10-plugins");
    for i in 0..10 {
        let dir = plugins_dir.join(format!("com.mitmora.p{i}"));
        fs::create_dir_all(dir.join("dist")).unwrap();
        fs::write(
            dir.join("plugin.json"),
            format!(
                r#"{{
                    "id": "com.mitmora.p{i}",
                    "name": "Perf Plugin {i}",
                    "version": "1.0.0",
                    "compatibility": {{ "apiVersion": "^1" }},
                    "main": "dist/index.js",
                    "permissions": {{ "flows": "write" }},
                    "extensions": {{
                        "mitmora.flowHook": [
                            {{ "id": "hook", "hooks": ["request", "response"], "match": "~d unmatched-{i}.local" }}
                        ]
                    }}
                }}"#
            ),
        )
        .unwrap();
        fs::write(
            dir.join("dist/index.js"),
            r#"mitmora.onFlowHook("hook", () => ({ mark: "hit" }));"#,
        )
        .unwrap();
    }

    let runtime = Runtime::build(RuntimeConfig {
        options: Options {
            listen_port: Some(0),
            ..Options::default()
        },
        plugins_dir: Some(plugins_dir.clone()),
        ..RuntimeConfig::default()
    })
    .unwrap();
    assert_eq!(
        runtime
            .plugins()
            .iter()
            .filter(|p| !p.bundled && p.status == PluginStatus::Loaded)
            .count(),
        10
    );

    let (upstream_addr, upstream_task) = start_echo_upstream().await.unwrap();
    let proxy = runtime.start().await.unwrap();
    let url = format!("http://127.0.0.1:{}/bench", upstream_addr.port());

    // Warm up one request, then time 30 sequential proxied requests with 10 loaded script plugins.
    let _ = send_via_proxy(proxy.local_addr(), &url, "bench.local")
        .await
        .unwrap();
    let start = Instant::now();
    for _ in 0..30 {
        let resp = send_via_proxy(proxy.local_addr(), &url, "bench.local")
            .await
            .unwrap();
        assert!(resp.contains("200 OK"));
    }
    let avg = start.elapsed() / 30;
    // NFR-PERF-001: forwarding overhead remains minimal when `match` filters skip QuickJS.
    assert!(
        avg < Duration::from_millis(50),
        "average proxied request latency with 10 plugins was {avg:?}"
    );

    proxy.shutdown().await;
    upstream_task.abort();
    let _ = fs::remove_dir_all(&plugins_dir);
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    sha2::Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
