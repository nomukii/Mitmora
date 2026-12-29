// The Mitmora window on the home page. It works on made-up traffic within the browser; words,
// colours and plugins come from the sources of the app, see xtask/src/site.rs.
import { t, say, data, chinese } from "./text.js";
import { make, icon, button, field, fill, setLayer, openMenu, openDialog, toast, copy, save } from "./dom.js";
import { readHar, writeHar, resetNumbers, createFlow, setUrl, kindOf, failed, formatSize, formatTime, bodySize, header } from "./flows.js";
import { parseSearch, parseFilter, isExpression, quickFilters, matchesQuick } from "./filter.js";
import { showDetail, methodBadge, statusBadge } from "./detail.js";
import { formats, draftOf, parseHeaders, splitDraft } from "./formats.js";
import { send, placeOrder } from "./proxy.js";
import { openRules, newRule } from "./rules.js";
import { showPage } from "./pages.js";

const COLUMNS = {
  index: { label: t("col-index"), width: "2.6rem", value: (flow) => flow.index },
  method: { label: t("col-method"), width: "4.1rem", value: (flow) => flow.method },
  status: { label: t("col-status"), width: "4rem", value: (flow) => flow.response?.status ?? 0 },
  url: { label: t("col-url"), width: "minmax(7rem, 1fr)", value: (flow) => flow.host + flow.path },
  source: { label: t("col-source"), width: "6rem", value: (flow) => flow.source },
  type: { label: t("col-type"), width: "8rem", value: (flow) => header(flow.response, "content-type") },
  size: { label: t("col-size"), width: "4.5rem", value: (flow) => bodySize(flow.response) },
  duration: { label: t("col-duration"), width: "4.5rem", value: (flow) => flow.times.total ?? 0 },
};

const app = {
  flows: [], waiting: [], selected: null, baseline: null, draft: null, tab: "response", parts: {}, view: "auto", maximized: false,
  recording: true, frozen: false, proxy: true, lan: false, wireguard: false, capturing: false, processes: new Set(), unfolded: new Set(["DemoApp.exe"]), mcp: false,
  intercept: { active: false, text: "", matches: null },
  plugins: { onboarding: true, rules: true, intercept: true, themes: false },
  rules: [
    newRule({ title: say("支付状态改成已付款", "Mark payments as paid"), enabled: false, filter: "~u /payments", side: "response", field: "json", name: "/status", value: '"paid"' }),
    newRule({ title: say("支付接口变慢", "Slow payments"), enabled: false, kind: "network", filter: "~d pay", effect: "delay", amount: 2000 }),
  ],
  page: "flows", pluginTab: "installed", category: "rules", theme: "system",
  matches: () => true, quick: "", hosts: new Set(), hostQuery: "", byName: false, source: "", saved: [["~m POST", "~m POST"]], columns: new Set(["method", "status", "url"]), sort: null,

  get address() {
    return `${this.lan ? "192.168.1.20" : "127.0.0.1"}:8080`;
  },

  // ---- Traffic -----------------------------------------------------------------------------
  add(flow) {
    if (!this.recording) return;
    (this.frozen ? this.waiting : this.flows).push(flow);
    this.draw();
  },
  update(flow) {
    if (this.selected === flow && this.draft?.flow === flow && !flow.held) this.draft = null;
    this.draw();
  },
  hold(flow) {
    if (!this.flows.includes(flow) && !this.waiting.includes(flow)) return flow.release(true);
    this.tab = flow.held;
    this.select(flow);
  },
  select(flow) {
    this.selected = flow;
    this.draft = flow?.held ? draftOf(flow) : null;
    if (!flow) this.maximized = false;
    this.draw();
  },
  edit(flow) {
    this.draft = flow && draftOf(flow);
    if (flow && this.tab !== "response") this.tab = "request";
    if (flow && !flow.held) this.tab = "request";
    this.draw();
  },
  /** A copy of the request with the changes of the draft. Throws what is wrong with them. */
  drafted(draft) {
    const parts = draft.raw === null ? draft : splitDraft(draft.raw);
    if (!/^[A-Z]+$/i.test(parts.method)) throw new Error(t("edit-err-invalid-method"));
    const flow = { ...draft.flow, method: parts.method.toUpperCase(), request: { headers: parseHeaders(parts.headers), body: parts.body } };
    try {
      setUrl(flow, parts.url);
    } catch {
      throw new Error(t("edit-err-invalid-url"));
    }
    const length = String(bodySize(flow.request));
    flow.request.headers = flow.request.headers.map(([name, value]) => [name, name.toLowerCase() === "content-length" ? length : value]);
    return flow;
  },
  async replay(flow) {
    let from = flow;
    try {
      if (this.draft?.flow === flow) from = this.drafted(this.draft);
    } catch (error) {
      return toast(error.message, true);
    }
    const copyOf = createFlow({ method: from.method, url: from.url, headers: structuredClone(from.request.headers), body: from.request.body, source: flow.source, replay: true });
    if (flow.held) return void send(this, copyOf);
    this.tab = "response";
    const sent = send(this, copyOf);
    if (this.flows.includes(copyOf)) this.select(copyOf);
    await sent;
  },
  resume(flow) {
    if (this.draft?.flow === flow) {
      try {
        if (flow.held === "request") {
          const { method, request, url } = this.drafted(this.draft);
          Object.assign(flow, { method, request });
          setUrl(flow, url);
        } else {
          const status = Number(this.draft.status);
          if (!(status >= 100 && status <= 599)) throw new Error(t("edit-err-invalid-status"));
          Object.assign(flow.response, { status, reason: this.draft.reason, headers: parseHeaders(this.draft.responseHeaders), body: this.draft.responseBody });
        }
      } catch (error) {
        return toast(error.message, true);
      }
      this.draft = null;
    }
    this.tab = "response";
    flow.release(true);
  },
  kill(flow) {
    this.draft = null;
    this.tab = "response";
    flow.release(false);
  },
  held() {
    return [...this.flows, ...this.waiting].filter((flow) => flow.held);
  },
  duplicate(flow) {
    const { index, ...rest } = structuredClone({ ...flow, trace: [], release: undefined, held: "" });
    this.flows.push(Object.assign(createFlow({ url: flow.url }), rest));
    this.select(this.flows.at(-1));
  },
  pin(flow) {
    this.baseline = this.baseline === flow ? null : flow;
    if (flow && this.baseline) toast(t("diff-hint"));
    this.draw();
  },
  remove(flow) {
    if (flow.held) this.kill(flow);
    this.flows = this.flows.filter((other) => other !== flow);
    if (this.baseline === flow) this.baseline = null;
    if (this.selected === flow) this.select(null);
    this.draw();
  },
  clear() {
    const held = this.held().length;
    const hidden = this.flows.length - this.visible().length;
    openDialog(t("toolbar-clear"), "", (close) => [
      make("h3", {}, t("flows-clear-title", { count: this.flows.length })),
      hidden > 0 && make("p", { class: "note" }, t("flows-clear-hidden", { count: hidden })),
      held > 0 && make("p", { class: "note" }, t("flows-clear-intercepted", { count: held })),
      make("p", { class: "note" }, t("flows-clear-warning")),
      make(
        "div",
        { class: "part end" },
        button(t("plugin-cancel"), close),
        button(t("flows-confirm-clear"), () => {
          this.held().forEach((flow) => flow.release(false));
          Object.assign(this, { flows: [], waiting: [], baseline: null });
          close();
          this.select(null);
        }, { kind: "button danger" }),
      ),
    ]);
  },
  load(text) {
    const flows = readHar(text);
    if (!flows.length) throw new Error(t("har-import-failed"));
    this.flows.push(...flows);
    this.draw();
    return flows.length;
  },

  // ---- Settings ----------------------------------------------------------------------------
  toggleIntercept() {
    this.intercept.active = !this.intercept.active;
    if (this.intercept.active && !this.intercept.matches) toast(say("填写过滤条件并按回车，匹配的请求才会停下", "Enter a filter and press Enter to hold the requests it matches"));
  },
  setIntercept(text) {
    try {
      this.intercept.matches = text.trim() ? parseFilter(text) : null;
    } catch (error) {
      return toast(error.message, true);
    }
    Object.assign(this.intercept, { text: text.trim(), active: Boolean(text.trim()) });
    interceptField.value = this.intercept.text;
    this.draw();
  },
  editRules(rule) {
    openRules(this, rule);
  },
  setRules(rules) {
    this.rules = rules;
    this.draw();
  },
  setTheme(id) {
    this.theme = id;
    applyTheme();
    this.draw();
  },
  open(page) {
    this.page = page;
    this.draw();
  },
  maximize() {
    this.maximized = !this.maximized;
    this.draw();
  },

  // ---- Lists -------------------------------------------------------------------------------
  /** The flows the search, the categories and the source let through, before choosing hosts. */
  visible() {
    const list = this.flows.filter(
      (flow) => (!this.source || flow.source === this.source) && (!this.hosts.size || this.hosts.has(flow.host)) && matchesQuick(flow, this.quick, kindOf(flow)) && this.matches(flow),
    );
    if (!this.sort) return list;
    const { value } = COLUMNS[this.sort.column];
    const order = (a, b) => (value(a) > value(b) ? 1 : value(a) < value(b) ? -1 : 0);
    return list.sort((a, b) => order(a, b) * this.sort.direction);
  },
  draw() {
    drawWindow();
  },
};

// ---- The parts of the window ---------------------------------------------------------------
const box = document.querySelector(".demo");
const rail = make("nav", { class: "rail", "aria-label": say("Mitmora 页面", "Pages of Mitmora") });
const controls = make("div", { class: "controls" });
const proxy = make("div", { class: "controls end" });
const search = make("div", { class: "search" });
const hosts = make("div", { class: "hosts" });
const table = make("div", { class: "table" });
const details = make("div", { class: "details" });
const pageBox = make("div", { class: "page" });
const status = make("div", { class: "statusbar" });
const traffic = make("div", { class: "traffic" }, make("div", { class: "toolbar" }, controls, proxy, search), hosts, table, details);

const searchField = field(t("toolbar-search-placeholder"), "", () => runSearch(), { type: "search", placeholder: t("toolbar-search-placeholder") });
const interceptField = field(t("intercept-filter"), "", () => {}, { placeholder: t("intercept-filter"), onkeydown: (event) => event.key === "Enter" && app.setIntercept(event.target.value) });
const hostField = field(t("hosts-search"), "", (text) => { app.hostQuery = text.toLowerCase(); drawHosts(); }, { type: "search", placeholder: t("hosts-search") });
const hostList = make("div", { class: "host-list" });
const hostTop = make("div", {});
hosts.append(hostTop, hostField, hostList);
const list = make("div", { class: "list", role: "listbox", tabindex: "0", "aria-label": t("nav-flows"), onkeydown: moveSelection });
const head = make("div", { class: "row head" });
table.append(head, list);
const quick = make("div", { class: "quick" });
const searchError = make("p", { class: "problem", role: "alert" });
const saved = make("span", {});
search.append(searchField, saved, quick, searchError);

function runSearch() {
  const text = searchField.value.trim();
  let problem = "";
  try {
    app.matches = text ? parseSearch(text) : () => true;
  } catch (error) {
    problem = error.message;
  }
  searchField.classList.toggle("expression", isExpression(text));
  searchField.setAttribute("aria-invalid", String(Boolean(problem)));
  searchError.textContent = problem;
  app.draw();
}

function setSearch(text) {
  searchField.value = text;
  runSearch();
}

function drawRail() {
  const page = (id, symbol, label) => button("", () => app.open(id), { symbol, tip: label, kind: "rail-button", on: app.page === id });
  const dark = currentTheme().dark;
  fill(
    rail,
    make("img", { src: "/images/logo.png", width: "28", height: "28", alt: "" }),
    page("flows", "arrows-left-right", t("nav-flows")),
    page("capture", "broadcast", t("nav-capture")),
    page("plugins", "puzzle-piece", t("nav-plugins")),
    make("span", { class: "gap" }),
    make("a", { class: "rail-button", href: chinese ? "/en/" : "/", title: t("toolbar-lang"), "aria-label": t("toolbar-lang") }, icon("translate")),
    button("", () => app.setTheme(dark ? "light" : "dark"), { symbol: dark ? "moon" : "sun", tip: t(dark ? "toolbar-theme-light" : "toolbar-theme-dark"), kind: "rail-button" }),
    page("settings", "gear-six", t("nav-settings")),
  );
}

function drawToolbar() {
  const { intercept } = app;
  const held = app.held().length;
  const showField = app.plugins.intercept && (intercept.active || intercept.text);
  fill(
    controls,
    button(t(app.recording ? "toolbar-capturing" : "toolbar-paused"), () => { app.recording = !app.recording; app.draw(); }, { kind: "button record", on: app.recording }),
    button("", () => {
      app.frozen = !app.frozen;
      if (!app.frozen) app.flows.push(...app.waiting.splice(0));
      app.draw();
    }, { symbol: app.frozen ? "play" : "pause", tip: t("record-freeze-tip"), on: app.frozen }),
    app.plugins.intercept && button(t("toolbar-intercept"), () => { app.toggleIntercept(); app.draw(); }, { symbol: "hand-palm", kind: "button warn", on: intercept.active }),
    held > 0 && button(`${t("toolbar-resume-all")} (${held})`, () => { app.held().forEach((flow) => (flow === app.selected ? app.resume(flow) : flow.release(true))); toast(t("intercept-resumed-all", { count: held })); }, { symbol: "fast-forward" }),
    showField && interceptField,
    button(t("toolbar-clear"), () => app.clear(), { symbol: "trash" }),
  );
  fill(
    proxy,
    button(t("system-proxy-title"), () => { app.proxy = !app.proxy; toast(t(app.proxy ? "system-proxy-on-toast" : "system-proxy-off-toast")); app.draw(); }, { kind: "button pill", on: app.proxy }),
    button(app.address, () => copy(`http://${app.address}`, t("mcp-copied")), { symbol: "globe-simple", kind: "button address" }),
    button(t("har-menu"), moreMenu, { symbol: "dots-three", menu: true }),
  );
  fill(saved, button("", savedMenu, { symbol: "bookmark-simple", tip: t("saved-filters"), menu: true }));
  fill(quick, quickFilters.map(([label, id]) => button(label, () => { app.quick = id; app.draw(); }, { kind: "quick-button", on: app.quick === id })));
}

function savedMenu(event) {
  const text = searchField.value.trim();
  openMenu(event.currentTarget, [
    [t("saved-add"), () => app.saved.push([text, text]), { disabled: !text || app.saved.some(([, other]) => other === text) }],
    null,
    ...app.saved.map(([name, query]) => [name, () => setSearch(query)]),
  ]);
}

const picker = make("input", { type: "file", accept: ".har,application/json", hidden: true, onchange: (event) => { importFiles(event.target.files); event.target.value = ""; } });

function moreMenu(event) {
  const anchor = event.currentTarget;
  const shown = app.visible();
  const write = (flows) => save("mitmora.har", writeHar(flows), "application/json");
  openMenu(anchor, [
    [t("har-export-selected", { count: app.selected ? 1 : 0 }), () => write([app.selected]), { disabled: !app.selected }],
    [t("har-export-filtered", { count: shown.length }), () => write(shown), { disabled: !shown.length }],
    [t("har-export-all", { count: app.flows.length }), () => write(app.flows), { disabled: !app.flows.length }],
    null,
    [t("har-import"), () => picker.click()],
    [say("重新载入示例", "Load the sample again"), restart],
    null,
    ...Object.entries(COLUMNS).map(([id, { label }]) => [
      `${t("flow-table-columns")}: ${label}`,
      () => { app.columns[app.columns.has(id) ? "delete" : "add"](id); app.draw(); },
      { checked: app.columns.has(id), disabled: id === "url" },
    ]),
  ]);
}

async function importFiles(files) {
  for (const file of files) {
    try {
      const count = app.load(await file.text());
      toast(say(`已导入 ${count} 条请求，文件只在浏览器里读取`, `${count} requests imported. The file stays in your browser`));
    } catch {
      toast(`${t("har-import-failed")}: ${file.name}`, true);
    }
  }
  app.open("flows");
}

function drawHosts() {
  const flows = app.flows.filter((flow) => !app.source || flow.source === app.source);
  const names = [...new Set([...flows.map((flow) => flow.host).reverse(), ...app.hosts])];
  if (app.byName) names.sort();
  const sources = [...new Set(app.flows.map((flow) => flow.source))];
  fill(
    hostTop,
    make(
      "select",
      { "aria-label": t("col-source"), "data-key": "source", onchange: (event) => { app.source = event.target.value; app.draw(); } },
      make("option", { value: "" }, t("source-all")),
      sources.map((source) => make("option", { value: source, selected: source === app.source }, source)),
    ),
    make("p", {}, make("b", {}, t("hosts-title")), ` ${names.length}`, make("span", { class: "gap" }), button(t(app.byName ? "hosts-sort-name" : "hosts-sort-recent"), () => { app.byName = !app.byName; app.draw(); }, { symbol: "sort-descending", kind: "plain", menu: false })),
  );
  const entry = (name, label, own) => {
    const problems = name ? own.filter(failed).length : 0;
    const choose = (event) => {
      const more = event.ctrlKey || event.metaKey;
      const only = app.hosts.has(name) && app.hosts.size === 1;
      if (!more) app.hosts.clear();
      if (name && !only) app.hosts[more && app.hosts.has(name) ? "delete" : "add"](name);
      app.draw();
    };
    return make(
      "button",
      { type: "button", class: "row-button", "data-key": label, "aria-pressed": String(name ? app.hosts.has(name) : !app.hosts.size), onclick: choose },
      make("span", {}, label),
      problems > 0 && make("i", {}, icon("warning-circle"), String(problems)),
      make("small", {}, String(own.length)),
    );
  };
  fill(hostList, entry("", t("hosts-all"), flows), names.filter((name) => name.includes(app.hostQuery)).map((name) => entry(name, name, flows.filter((flow) => flow.host === name))));
}

function drawTable() {
  const columns = Object.entries(COLUMNS).filter(([id]) => app.columns.has(id));
  table.style.setProperty("--columns", columns.map(([, { width }]) => width).join(" "));
  const sortBy = (column) => () => {
    app.sort = app.sort?.column !== column ? { column, direction: 1 } : app.sort.direction === 1 ? { column, direction: -1 } : null;
    app.draw();
  };
  fill(head, columns.map(([id, { label }]) => button(label + (app.sort?.column === id ? (app.sort.direction > 0 ? " ▴" : " ▾") : ""), sortBy(id), { kind: "plain" })));
  const cells = {
    method: methodBadge,
    status: (flow) => statusBadge(flow),
    url: (flow) => [flow.replay && icon("arrow-clockwise"), flow.host, make("span", {}, flow.path)],
    size: (flow) => (flow.response ? formatSize(bodySize(flow.response)) : ""),
    duration: (flow) => formatTime(flow.times.total),
  };
  const shown = app.visible();
  const row = (flow) =>
    make(
      "div",
      {
        class: "row", role: "option", id: `flow-${flow.index}`, "aria-selected": String(flow === app.selected),
        onclick: () => { app.select(flow); list.focus({ preventScroll: true }); },
        oncontextmenu: (event) => { event.preventDefault(); app.select(flow); rowMenu(event, flow); },
      },
      columns.map(([id, { value }]) => make("span", { class: id }, ...[cells[id] ? cells[id](flow) : String(value(flow))].flat().filter(Boolean))),
    );
  fill(
    list,
    shown.map(row),
    !shown.length &&
      make(
        "div",
        { class: "blank" },
        icon(app.flows.length ? "funnel-simple" : "arrows-left-right"),
        make("p", {}, app.flows.length ? t("flows-no-match") : t("empty-title")),
        app.flows.length ? app.hosts.size > 0 && button(t("flows-show-all-hosts"), () => { app.hosts.clear(); app.draw(); }) : button(say("重新载入示例", "Load the sample again"), restart),
      ),
  );
  if (shown.includes(app.selected)) list.setAttribute("aria-activedescendant", `flow-${app.selected.index}`);
  else list.removeAttribute("aria-activedescendant");
}

function rowMenu(event, flow) {
  openMenu({ x: event.clientX, y: event.clientY }, [
    [t("detail-replay"), () => app.replay(flow)],
    [t("detail-edit-replay"), () => app.edit(flow)],
    [t("detail-compare"), () => app.pin(flow)],
    [`${t("detail-copy-as")} curl`, () => copy(formats.curl(flow), t("mcp-copied"))],
    null,
    [t("detail-delete"), () => app.remove(flow)],
  ]);
}

function moveSelection(event) {
  if (event.key === "Delete" && app.selected) return app.remove(app.selected);
  const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
  const shown = app.visible();
  if (!step || !shown.length) return;
  event.preventDefault();
  const at = shown.indexOf(app.selected);
  app.select(shown[at < 0 ? 0 : Math.min(Math.max(at + step, 0), shown.length - 1)]);
  reveal(app.selected);
}

/** Scrolls the list, not the page, to a flow. */
function reveal(flow) {
  const row = document.querySelector(`#flow-${flow.index}`);
  if (!row) return;
  const [inner, outer] = [row.getBoundingClientRect(), list.getBoundingClientRect()];
  if (inner.top < outer.top) list.scrollTop -= outer.top - inner.top;
  if (inner.bottom > outer.bottom) list.scrollTop += inner.bottom - outer.bottom;
}

function drawStatus() {
  const held = app.held().length;
  fill(
    status,
    make("span", { class: "on" }, `${t("status-proxy")} ${app.address}`),
    make("span", {}, `${t("status-flows")} ${app.visible().length} / ${app.flows.length}`),
    app.waiting.length > 0 && make("span", {}, `+${app.waiting.length}`),
    held > 0 && make("span", { class: "problem" }, `${t("status-intercepted")} ${held}`),
    make("span", { class: "gap" }),
    button(t(app.mcp ? "status-mcp-on" : "status-mcp-off"), () => { app.category = "mcp"; app.open("settings"); }, { kind: "plain", tip: t("status-mcp-open") }),
  );
}

function drawWindow() {
  const flows = app.page === "flows";
  traffic.hidden = !flows;
  pageBox.hidden = flows;
  traffic.classList.toggle("maximized", app.maximized);
  drawRail();
  drawStatus();
  if (!flows) {
    pageBox.dataset.page = app.page;
    fill(pageBox, showPage(app));
    return;
  }
  drawToolbar();
  drawHosts();
  drawTable();
  // Typing in the editor must survive requests that arrive meanwhile.
  const state = [app.selected, app.draft, app.tab, app.baseline, app.maximized, app.selected?.response, app.selected?.held, app.selected?.error];
  if (app.draft && state.every((value, index) => value === lastState[index])) return;
  lastState = state;
  showDetail(app, details);
}
let lastState = [];

// ---- Theme ---------------------------------------------------------------------------------
const system = matchMedia("(prefers-color-scheme: dark)");
function currentTheme() {
  const id = app.theme === "system" ? (system.matches ? "dark" : "light") : app.theme;
  return data.themes.find((theme) => theme.id === id);
}
function applyTheme() {
  const { dark, colors } = currentTheme();
  box.style.colorScheme = dark ? "dark" : "light";
  for (const [name, value] of Object.entries(colors)) box.style.setProperty(`--${name.replaceAll("_", "-")}`, value);
}
system.addEventListener("change", () => app.setTheme(app.theme));

// ---- Things to try -------------------------------------------------------------------------
const payment = (code) => app.flows.find((flow) => flow.path === "/v1/payments" && flow.response?.status === code && !flow.replay);
const showAll = () => {
  settle();
  Object.assign(app, { quick: "", source: "", page: "flows", recording: true, frozen: false, proxy: true });
  app.hosts.clear();
  setSearch("");
  if (!payment(402) || !payment(200)) restart();
};
const tasks = {
  edit() {
    showAll();
    const flow = payment(402);
    app.select(flow);
    app.edit(flow);
    reveal(flow);
    const text = details.querySelector("textarea:last-of-type");
    text?.focus({ preventScroll: true });
    text?.setSelectionRange(text.value.indexOf("card"), text.value.indexOf("card") + 4);
    toast(say("把 card 改成 wallet，再点「重放」", "Change card to wallet, then replay"));
  },
  diff() {
    showAll();
    app.baseline = payment(402);
    app.tab = "diff";
    app.select(payment(200));
    reveal(app.selected);
  },
  hold() {
    showAll();
    app.setIntercept("~d pay & ~q");
    placeOrder(app);
  },
};

// ---- Start ---------------------------------------------------------------------------------
let arriving = [];
let timer;
/** The sample comes in request by request, as in a capture, until the visitor takes over. */
function arrive() {
  app.flows.push(arriving.shift());
  if (!arriving.length) settle();
  app.draw();
}
function settle() {
  clearInterval(timer);
  if (arriving.length) app.flows.push(...arriving.splice(0));
}
function restart() {
  settle();
  app.held().forEach((flow) => flow.release(false));
  resetNumbers();
  Object.assign(app, { flows: readHar(sample), waiting: [], baseline: null });
  app.select(payment(402));
}

const sample = await (await fetch("/checkout.har")).text();
applyTheme();
box.replaceChildren(rail, traffic, pageBox, status, picker);
box.classList.add("ready");
setLayer(box);
arriving = readHar(sample);
box.addEventListener("pointerdown", settle, { capture: true });
box.addEventListener("keydown", settle, { capture: true });
box.addEventListener("dragover", (event) => event.preventDefault());
box.addEventListener("drop", (event) => {
  event.preventDefault();
  settle();
  importFiles(event.dataTransfer.files);
});
if (matchMedia("(prefers-reduced-motion: reduce)").matches) settle();
else timer = setInterval(arrive, 90);
app.select([...app.flows, ...arriving].find((flow) => flow.response.status === 402));
for (const element of document.querySelectorAll("[data-task]")) element.addEventListener("click", tasks[element.dataset.task]);
