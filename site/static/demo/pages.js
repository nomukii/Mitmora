// The pages next to the traffic: capture, plugins and settings.
import { t, say, data, chinese } from "./text.js";
import { make, icon, button, toggle, copy, toast, openDialog } from "./dom.js";
import { usePhone, send } from "./proxy.js";
import { createFlow } from "./flows.js";

const card = (...children) => make("section", { class: "card" }, ...children);
const line = (title, text, ...controls) => make("div", { class: "setting" }, make("div", {}, make("b", {}, title), text && make("p", { class: "note" }, text)), ...controls);
const start = (label, onclick) => button(label, onclick, { symbol: "play", kind: "button primary" });
const PROCESSES = [["Code.exe", [4180]], ["DemoApp.exe", [2236, 2392]], ["msedge.exe", [6012, 6044]], ["node.exe", [7320]]];

function capture(app) {
  const wireguard = () => {
    app.wireguard = !app.wireguard;
    app.draw();
    if (!app.wireguard) return;
    openDialog(t("capture-wg-scan"), "", (close) => [
      make("h3", {}, t("capture-wg-scan")),
      make("img", { class: "qr", src: "/demo/qr.svg", width: "180", height: "180", alt: say("示意二维码", "Sample QR code") }),
      make("p", { class: "note" }, say("这是示意图，扫开是使用指南。在 Mitmora 里，这里是手机的 WireGuard 配置。", "This one only opens the user guide. In Mitmora it holds the WireGuard configuration for your phone.")),
      make("div", { class: "part end" }, button(say("模拟手机接入", "Pretend a phone connects"), () => { close(); app.open("flows"); usePhone(app); }, { kind: "button primary" })),
    ]);
  };
  const processes = async () => {
    if (!app.capturing && !app.processes.size) return toast(t("capture-local-empty-target"), true);
    app.capturing = !app.capturing;
    app.draw();
    toast(app.capturing ? t("capture-started") : t("capture-stopped"));
    if (!app.capturing) return;
    app.open("flows");
    for (const pid of app.processes) {
      const [name] = PROCESSES.find(([, pids]) => pids.includes(pid));
      await send(app, createFlow({ url: `https://${name.split(".")[0].toLowerCase()}.example.com/v1/status?pid=${pid}`, headers: [["User-Agent", name]] }));
    }
  };
  const pick = (pid, on) => {
    app.processes[on ? "add" : "delete"](pid);
    app.draw();
  };
  const box = (label, on, onchange) => make("input", { type: "checkbox", checked: on, "aria-label": label, "data-key": label, disabled: app.capturing, onchange: (event) => onchange(event.target.checked) });
  return [
    make("h3", {}, t("settings-capture")),
    make(
      "div",
      { class: "pair" },
      card(
        line(t("capture-allow-lan"), t(app.lan ? "capture-lan-on-desc" : "capture-lan-off-desc"), toggle(t("capture-allow-lan"), app.lan, (on) => { app.lan = on; app.draw(); })),
        line(t("empty-proxy-addr"), make("code", {}, app.address), button(t("copy-btn"), () => copy(app.address, t("mcp-copied")), { symbol: "copy-simple" })),
      ),
      card(
        line(t("capture-wg-title"), t("capture-wg-desc"), app.wireguard ? button(t("capture-stop"), wireguard) : start(t("capture-start"), wireguard)),
        line(t("capture-wg-bind"), make("code", {}, "192.168.1.20:51820")),
      ),
    ),
    make("p", { class: "hint" }, icon("shield-check"), t("capture-cert-hint"), " ", make("code", {}, "http://c.mitmora.com/")),
    card(
      line(t("capture-local-title"), t("capture-local-desc"), app.capturing ? button(t("capture-stop"), processes) : start(t("capture-start"), processes)),
      make("p", { class: "note" }, t("capture-local-select-hint")),
      make(
        "div",
        { class: "processes" },
        PROCESSES.map(([name, pids]) => {
          const all = pids.every((pid) => app.processes.has(pid));
          return make(
            "details",
            { open: app.unfolded.has(name), ontoggle: (event) => app.unfolded[event.target.open ? "add" : "delete"](name) },
            make("summary", {}, icon("caret-down"), box(name, all, (on) => { pids.forEach((pid) => app.processes[on ? "add" : "delete"](pid)); app.draw(); }), name, make("small", {}, t("capture-local-process-count", { count: pids.length }))),
            pids.map((pid) => make("label", {}, box(`PID ${pid}`, app.processes.has(pid), (on) => pick(pid, on)), make("code", {}, `PID ${pid}`))),
          );
        }),
      ),
    ),
  ];
}

function plugins(app) {
  const builtin = [
    ["onboarding", t("plugin-builtin-onboarding-name"), t("plugin-builtin-onboarding-desc")],
    ["rules", t("plugin-builtin-rules-name"), t("plugin-builtin-rules-desc")],
    ["intercept", t("plugin-builtin-intercept-name"), t("plugin-builtin-intercept-desc")],
  ];
  const installed = () => [
    ...builtin.map(([id, name, text]) => line(name, text, make("small", { class: "tag" }, t("plugin-kind-bundled")), toggle(name, app.plugins[id], (on) => { app.plugins[id] = on; app.draw(); }))),
    app.plugins.themes && line(themes.name, themes.description, make("small", { class: "tag" }, t("plugin-kind-resource")), button(t("detail-delete"), () => { app.plugins.themes = false; app.setTheme("system"); })),
  ];
  const themes = data.plugins.find((plugin) => plugin.id === "com.mitmora.themes");
  const repository = () =>
    data.plugins.map((plugin) =>
      line(
        plugin.name,
        plugin.description,
        make("small", { class: "tag" }, `v${plugin.version}`),
        plugin === themes &&
          (app.plugins.themes
            ? make("small", { class: "tag" }, t("plugin-tab-installed"))
            : button(say("安装试试", "Try it"), () => { app.plugins.themes = true; app.category = "appearance"; app.open("settings"); toast(t("plugin-installed-ok")); }, { kind: "button primary" })),
      ),
    );
  const tab = (id, label) => button(label, () => { app.pluginTab = id; app.draw(); }, { kind: "tab", on: app.pluginTab === id });
  return [
    make("h3", {}, t("settings-plugins")),
    make("div", { class: "tabs" }, tab("installed", `${t("plugin-tab-installed")} · ${3 + Number(app.plugins.themes)}`), tab("repository", t("plugin-tab-repository"))),
    card(...(app.pluginTab === "installed" ? installed() : repository())),
    app.pluginTab === "repository" && make("p", { class: "note" }, say("网页里只有主题包可以装上试用，其他插件请在 Mitmora 里安装。", "Only the themes can be tried here. Install the other plugins in Mitmora.")),
  ];
}

const CATEGORIES = [
  ["interception", "hand-palm", t("settings-group-interception")],
  ["rules", "list-checks", t("settings-group-rules")],
  ["appearance", "palette", t("settings-appearance")],
  ["mcp", "plugs-connected", t("mcp-title")],
  ["about", "info", t("settings-about")],
];

const settings = {
  interception: (app) =>
    card(
      line(t("toolbar-intercept"), t("settings-group-interception-desc"), toggle(t("toolbar-intercept"), app.intercept.active, () => { app.toggleIntercept(); app.draw(); })),
      line(t("intercept-filter"), make("code", {}, app.intercept.text || t("detail-none"))),
    ),
  rules: (app) =>
    card(
      make("div", { class: "part" }, button(t("groups-title"), () => app.editRules()), make("span", { class: "note" }, t("rule-count", { total: app.rules.length, enabled: app.rules.filter((rule) => rule.enabled).length }))),
      ...app.rules.map((rule) => line(rule.title, make("code", {}, rule.filter), button(t("rule-edit"), () => app.editRules(rule), { symbol: "pencil-simple", tip: `${t("rule-edit")} ${rule.title}` }), toggle(rule.title, rule.enabled, (on) => { rule.enabled = on; app.draw(); }))),
    ),
  appearance: (app) => {
    const choice = (id, name, from) => line(name, from, app.theme === id ? make("small", { class: "tag" }, t("appearance-current")) : button(t("appearance-use"), () => app.setTheme(id), { tip: `${t("appearance-use")} ${name}` }));
    return [
      card(
        make("h4", {}, t("appearance-theme")),
        choice("system", t("toolbar-theme-system"), t("appearance-builtin")),
        choice("light", t("toolbar-theme-light"), t("appearance-builtin")),
        choice("dark", t("toolbar-theme-dark"), t("appearance-builtin")),
        ...(app.plugins.themes ? data.themes.filter((theme) => theme.plugin).map((theme) => choice(theme.id, theme.name, t("appearance-from-plugin"))) : []),
      ),
      card(
        make("h4", {}, t("appearance-language")),
        line("简体中文", "zh-CN", chinese ? make("small", { class: "tag" }, t("appearance-current")) : make("a", { class: "button", href: "/" }, t("appearance-use"))),
        line("English", "en", chinese ? make("a", { class: "button", href: "/en/" }, t("appearance-use")) : make("small", { class: "tag" }, t("appearance-current"))),
      ),
    ];
  },
  mcp: (app) => {
    const config = JSON.stringify({ mcpServers: { mitmora: { type: "http", url: "http://127.0.0.1:8000/mcp", headers: { Authorization: "Bearer <token>" } } } }, null, 2);
    const flip = () => { app.mcp = !app.mcp; app.draw(); };
    return [
      card(line(t(app.mcp ? "mcp-running" : "mcp-stopped"), t("mcp-subtitle"), app.mcp ? button(t("mcp-stop"), flip) : start(t("mcp-start"), flip))),
      app.mcp && card(line(t("mcp-config-title"), t("mcp-config-desc"), button(t("mcp-copy-config"), () => copy(config, t("mcp-copied")), { symbol: "copy-simple" })), make("pre", {}, make("code", {}, config))),
      app.mcp && make("p", { class: "note" }, say("网页演示不会真的启动服务，令牌由 Mitmora 生成。", "The demo does not start a server. Mitmora creates the token.")),
    ];
  },
  about: () => card(line("Mitmora", t("about-version", { version: data.version }), make("a", { class: "button", href: "https://github.com/nomukii/Mitmora" }, "GitHub"))),
};

function preferences(app) {
  const [, , title] = CATEGORIES.find(([id]) => id === app.category);
  return [
    make("nav", { "aria-label": t("settings-title") }, make("b", {}, t("settings-title")), CATEGORIES.map(([id, symbol, label]) => button(label, () => { app.category = id; app.draw(); }, { symbol, kind: "row-button", on: app.category === id })), make("p", { class: "note" }, say("其余设置见桌面版", "The desktop app has more"))),
    make("div", { class: "column" }, make("h3", {}, title), settings[app.category](app)),
  ];
}

export function showPage(app) {
  if (app.page === "settings") return preferences(app);
  return [make("div", { class: "column" }, (app.page === "capture" ? capture : plugins)(app))];
}

