// The details of the selected request on the right.
import { t, say } from "./text.js";
import { make, icon, button, fill, openMenu, toast, copy, save, field, area } from "./dom.js";
import { bodySize, bytes, formatSize, formatTime, header, headerText } from "./flows.js";
import { formats, compare, joinDraft, splitDraft, rawRequest, rawResponse } from "./formats.js";

export const badge = (text, kind) => make("span", { class: `badge ${kind}` }, text);
export const methodBadge = (flow) => badge(flow.method, flow.method === "GET" ? "s2" : "s3");

export function statusBadge(flow, long) {
  if (flow.held) return badge(t("badge-held"), "s4");
  if (flow.error && !(long && flow.response)) return badge(t("badge-error"), "s5");
  if (!flow.response) return badge("…", "s0");
  const { status, reason } = flow.response;
  return badge(long ? `${status} ${reason}`.trim() : String(status), `s${String(status)[0]}`);
}

const card = (title, ...children) => make("section", { class: "card" }, title && make("h4", {}, title), ...children);
const rows = (pairs, kind = "") => make("dl", { class: kind }, ...pairs.flatMap(([name, value]) => [make("dt", {}, name), make("dd", {}, value)]));
const note = (text) => make("p", { class: "note" }, text);
const cookies = (text) => text.split(/;\s*/).filter(Boolean).map((pair) => [pair.split("=")[0], pair.split("=").slice(1).join("=")]);

export function showDetail(app, box) {
  const flow = app.selected;
  if (!flow) {
    fill(box, make("div", { class: "blank" }, icon("cursor-click"), make("b", {}, t("detail-empty-title")), note(t("detail-empty"))));
    return;
  }
  const redraw = () => showDetail(app, box);
  const editing = app.draft?.flow === flow;
  const tabs = [
    ["request", t("detail-tab-request")],
    ["response", t("detail-tab-response")],
    ["cookies", t("detail-tab-cookies")],
    ["timeline", t("detail-tab-timeline")],
    ["tls", t("detail-tab-tls")],
    flow.messages && ["messages", t("detail-tab-websocket")],
    app.baseline && ["diff", t("detail-tab-diff")],
    flow.trace.length > 0 && ["rules", t("detail-tab-rules")],
    ["overview", t("detail-tab-overview")],
  ].filter(Boolean);
  if (!tabs.some(([id]) => id === app.tab)) app.tab = "request";

  const copyAs = (event) =>
    openMenu(event.currentTarget, Object.entries(formats).map(([name, format]) => [name, () => copy(format(flow), t("mcp-copied"))]));

  fill(
    box,
    make(
      "div",
      { class: "summary" },
      methodBadge(flow),
      statusBadge(flow, true),
      make("small", {}, `${formatTime(flow.times.total)} · ${formatSize(bodySize(flow.response))}`),
      button("", () => app.maximize(), { symbol: app.maximized ? "arrows-in" : "arrows-out", tip: app.maximized ? t("detail-restore") : t("detail-maximize"), kind: "plain" }),
      button("", () => app.select(null), { symbol: "x", tip: t("detail-close"), kind: "plain" }),
    ),
    make("p", { class: "url" }, flow.url),
    flow.held &&
      make(
        "div",
        { class: "banner" },
        make("p", {}, icon("hand-palm"), t("intercept-banner")),
        button(t("intercept-resume"), () => app.resume(flow), { symbol: "play", kind: "button primary" }),
        button(t("intercept-kill"), () => app.kill(flow), { symbol: "x-circle" }),
      ),
    make(
      "div",
      { class: "actions" },
      button(t("detail-replay"), () => app.replay(flow), { symbol: "arrow-clockwise" }),
      button(t("detail-edit-replay"), () => app.edit(editing && !flow.held ? null : flow), { symbol: "pencil-simple", on: editing }),
      button(t("detail-duplicate"), () => app.duplicate(flow), { symbol: "copy-simple" }),
      button(t("detail-compare"), () => app.pin(flow), { symbol: "git-diff", on: app.baseline === flow }),
      button(t(editing ? "edit-copy-original" : "detail-copy-as"), copyAs, { symbol: "export", menu: true }),
    ),
    make("div", { class: "tabs" }, tabs.map(([id, label]) => button(label, () => { app.tab = id; redraw(); }, { kind: "tab", on: app.tab === id }))),
    VIEWS[app.tab](app, flow, redraw),
  );
}

const VIEWS = {
  request: (app, flow, redraw) => (app.draft?.flow === flow ? editor(app, false, redraw) : message(app, flow, "request", redraw)),
  response: (app, flow, redraw) => (app.draft?.flow === flow ? editor(app, true, redraw) : message(app, flow, "response", redraw)),

  cookies: (app, flow) => {
    const set = (flow.response?.headers ?? []).filter(([name]) => name.toLowerCase() === "set-cookie").map(([, value]) => cookies(value)[0]);
    const sent = cookies(header(flow.request, "cookie"));
    return [
      sent.length > 0 && make("div", { class: "part" }, button(t("cookie-copy"), () => copy(header(flow.request, "cookie"), t("mcp-copied")))),
      card(t("cookies-request"), sent.length ? rows(sent, "keys") : note(t("detail-none"))),
      card(t("cookies-response"), set.length ? rows(set, "keys") : note(t("detail-none"))),
    ];
  },

  timeline: (app, flow) => {
    const { connect, tls, wait, total } = flow.times;
    const lines = [[t("timeline-connect"), connect], [t("timeline-tls"), tls], [t("timeline-wait"), wait], [t("timeline-total"), total]];
    return card(
      t("detail-tab-timeline"),
      make("div", { class: "times" }, lines.flatMap(([name, ms]) => [make("span", {}, name), make("i", {}, make("b", { style: `width: max(2px, ${Math.min(((ms ?? 0) / (total || 1)) * 100, 100)}%)` })), make("code", {}, formatTime(ms))])),
    );
  },

  tls: (app, flow) => {
    const names = flow.tls && [[t("tls-sni"), flow.tls.sni], [t("tls-version"), flow.tls.version], [t("tls-cipher"), flow.tls.cipher]];
    const port = flow.host.includes(":") ? "" : flow.scheme === "http" ? ":80" : ":443";
    return [
      card(t("tls-client"), rows([[t("tls-peer"), flow.tls ? `${flow.source}:${49152 + flow.index}` : "0.0.0.0:0"], ...(names ? [...names, [t("tls-alpn"), flow.tls.alpn]] : [])])),
      card(t("tls-server"), rows([[t("tls-address"), flow.host + port], ...(names ?? [])]), !names && note(say("导入的文件里没有连接信息", "Imported files hold no connection details"))),
    ];
  },

  messages: (app, flow) =>
    card(t("ws-messages"), make("div", { class: "messages" }, flow.messages.map(([client, text]) => make("p", { class: client ? "client" : "" }, make("small", {}, t(client ? "ws-client" : "ws-server")), make("code", {}, text))))),

  diff: (app, flow) => {
    const clear = button(t("diff-clear"), () => app.pin(null));
    if (app.baseline === flow) return [make("div", { class: "part" }, clear), note(t("diff-hint"))];
    const diff = compare(app.baseline, flow);
    const name = (one) => `#${one.index} ${one.method} ${one.host}${one.path}`;
    const line = (text) => make("code", { class: /^[-+] /.test(text) ? (text[0] === "-" ? "gone" : "new") : "" }, text);
    return card(
      t("detail-tab-diff"),
      clear,
      rows([[t("diff-left"), name(app.baseline)], [t("diff-right"), name(flow)], ...(diff.method ? [[t("edit-method"), diff.method]] : []), ...(diff.status ? [[t("ov-status"), diff.status]] : [])]),
      diff.url && make("div", { class: "changes" }, diff.url.map(line)),
      diff.parts.filter(([, lines]) => lines.length).map(([title, lines]) => make("div", { class: "changes" }, make("h5", {}, title), lines.map(line))),
    );
  },

  rules: (app, flow) => {
    const results = { applied: t("rule-applied"), disabled: t("rule-disabled"), mismatch: t("rule-filter-mismatch"), unchanged: t("rule-unchanged"), invalid: t("rule-invalid-value") };
    return flow.trace.map((step) =>
      card(
        step.name,
        rows([[t(step.stage === "request" ? "rule-request" : "rule-response"), make("span", { class: step.result === "applied" ? "good" : "" }, results[step.result])]]),
        app.rules.includes(step.rule) ? button(t("rule-locate"), () => app.editRules(step.rule)) : note(t("rule-changed")),
      ),
    );
  },

  overview: (app, flow) => {
    const { response } = flow;
    return [
      card(
        t("detail-tab-overview"),
        rows([
          [t("ov-url"), flow.url],
          [t("ov-protocol"), `${flow.method} ${flow.protocol}`],
          [t("ov-status"), flow.error || (response ? `${response.status} ${response.reason}` : t("detail-pending"))],
          ...(flow.times.connect ? [[t("ov-route"), t("route-direct")]] : []),
          [t("ov-size"), `${t("detail-req-short")} ${formatSize(bodySize(flow.request))} · ${t("detail-resp-short")} ${formatSize(bodySize(response))}`],
        ]),
      ),
      card(
        t("detail-notes"),
        make("label", {}, t("detail-mark"), field(t("detail-mark"), flow.mark, (text) => (flow.mark = text))),
        make("label", {}, t("detail-comment"), area(t("detail-comment"), flow.comment, 2, (text) => (flow.comment = text))),
      ),
    ];
  },
};

function message(app, flow, side, redraw) {
  const content = flow[side];
  if (!content) return flow.error ? make("p", { class: "problem" }, flow.error) : note(t(flow.held ? "detail-no-response" : "detail-pending"));
  const query = side === "request" ? [...new URL(flow.url).searchParams] : [];
  const has = Boolean(content.body || content.image);
  let part = app.parts[side] ?? (has ? "body" : query.length ? "query" : "headers");
  if (part === "query" && !query.length) part = "body";
  const choose = (id, label) => button(label, () => { app.parts[side] = id; redraw(); }, { kind: "part-button", on: part === id });
  const download = (event) =>
    openMenu(event.currentTarget, [
      [t("payload-stored"), () => save("body.bin", content.body), { disabled: !content.body }],
      [t("payload-message"), () => save(`${side}.http`, side === "request" ? rawRequest(flow) : rawResponse(flow))],
      [t("payload-exchange"), () => save("exchange.http", formats.raw(flow))],
    ]);
  const view = make(
    "select",
    { "aria-label": say("显示方式", "View"), "data-key": "view", onchange: (event) => { app.view = event.target.value; redraw(); } },
    [["auto", t("detail-view-auto")], ["json", "JSON"], ["raw", "Raw"], ["hex", "Hex"]].map(([value, label]) => make("option", { value, selected: app.view === value }, label)),
  );
  const controls = {
    query: [button(t("detail-copy-query"), () => copy(new URL(flow.url).search.slice(1), t("mcp-copied")))],
    headers: [button(t("detail-copy-headers"), () => copy(headerText(content.headers), t("mcp-copied")), { disabled: !content.headers.length })],
    body: [button(t("detail-copy-body"), () => copy(content.body, t("mcp-copied")), { disabled: !content.body }), view],
  };
  const body = {
    query: () => rows(query, "keys"),
    headers: () => (content.headers.length ? rows(content.headers, "keys") : note(t("detail-none"))),
    body: () => (content.image ? make("img", { class: "picture", src: content.image, alt: flow.path }) : content.body ? show(content.body, app.view) : note(t("detail-body-empty"))),
  };
  return [
    make(
      "div",
      { class: "part" },
      query.length > 0 && choose("query", `${t("detail-tab-query")} (${query.length})`),
      choose("body", t("detail-body")),
      choose("headers", `${t("detail-headers")} (${content.headers.length})`),
      make("span", { class: "gap" }),
      controls[part],
      button("", download, { symbol: "download-simple", tip: t("payload-save"), menu: true }),
    ),
    flow.error && side === "response" && make("p", { class: "problem" }, flow.error),
    body[part](),
  ];
}

/** A body as a foldable tree, as text or as hexadecimal bytes. */
function show(body, view) {
  if (view === "hex") {
    const all = bytes(body);
    const lines = [];
    for (let at = 0; at < all.length; at += 16) {
      const part = [...all.slice(at, at + 16)];
      const hex = part.map((byte) => byte.toString(16).padStart(2, "0")).join(" ").padEnd(48);
      lines.push(`${at.toString(16).padStart(6, "0")}  ${hex} ${part.map((byte) => (byte > 31 && byte < 127 ? String.fromCharCode(byte) : ".")).join("")}`);
    }
    return make("pre", { tabindex: "0" }, make("code", {}, lines.join("\n")));
  }
  let value;
  try {
    value = JSON.parse(body);
  } catch {
    return make("pre", { tabindex: "0" }, make("code", {}, body));
  }
  if (view === "raw" || value === null || typeof value !== "object") return make("pre", { tabindex: "0" }, make("code", {}, body));
  const tree = make("div", { class: "tree" }, node(value));
  const all = (open) => tree.querySelectorAll("details").forEach((details) => (details.open = open));
  return [make("div", { class: "part small" }, button(t("json-expand"), () => all(true)), button(t("json-collapse"), () => all(false))), tree];
}

function node(value, name, last = true) {
  const key = name === undefined ? [] : [make("span", { class: "key" }, JSON.stringify(name)), ": "];
  const comma = last ? "" : ",";
  if (value === null || typeof value !== "object") {
    const kind = value === null || typeof value === "boolean" ? "keyword" : typeof value;
    return make("p", {}, ...key, make("span", { class: kind }, JSON.stringify(value)), comma);
  }
  const list = Array.isArray(value);
  const entries = Object.entries(value);
  const [open, close] = list ? "[]" : "{}";
  if (!entries.length) return make("p", {}, ...key, open + close + comma);
  return make(
    "details",
    { open: true },
    make("summary", {}, icon("caret-down"), ...key, open, make("span", { class: "folded" }, `… ${close}${comma}`)),
    ...entries.map(([child, inner], index) => node(inner, list ? undefined : child, index === entries.length - 1)),
    make("p", { class: "end" }, close + comma),
  );
}

/** The editor for a replay and for requests held at the breakpoint. */
function editor(app, response, redraw) {
  const { draft } = app;
  if (response && !draft.flow.response) return note(t("detail-no-response"));
  const set = (name) => (text) => (draft[name] = text);
  const raw = () => {
    try {
      if (draft.raw === null) draft.raw = joinDraft(draft);
      else Object.assign(draft, splitDraft(draft.raw), { raw: null });
      redraw();
    } catch (error) {
      toast(error.message, true);
    }
  };
  const exportDraft = (event) =>
    openMenu(event.currentTarget, Object.entries(formats).filter(([name]) => !["raw", "raw_response"].includes(name)).map(([name, format]) => [
      name,
      () => {
        try {
          copy(format(app.drafted(draft)), t("mcp-copied"));
        } catch (error) {
          toast(error.message, true);
        }
      },
    ]));
  if (response) {
    return card(
      t("edit-title"),
      make("div", { class: "line" }, field(t("edit-status"), draft.status, set("status"), { size: 4, inputmode: "numeric" }), field(t("ov-status"), draft.reason, set("reason"))),
      area(t("edit-resp-headers"), draft.responseHeaders, 4, set("responseHeaders")),
      area(t("edit-resp-body"), draft.responseBody, 8, set("responseBody")),
    );
  }
  return card(
    t("edit-title"),
    make("div", { class: "part" }, button(t("edit-raw"), raw, { kind: "part-button", on: draft.raw !== null }), make("span", { class: "gap" }), button(t("edit-copy-draft"), exportDraft, { menu: true })),
    draft.raw !== null
      ? area(t("edit-raw"), draft.raw, 14, set("raw"))
      : [
          make("div", { class: "line" }, field(t("edit-method"), draft.method, set("method"), { size: 6 }), field(t("edit-url"), draft.url, set("url"))),
          area(t("edit-req-headers"), draft.headers, 4, set("headers")),
          area(t("edit-req-body"), draft.body, 8, set("body")),
        ],
    !draft.flow.held && button(say("发送修改后的请求", "Send the changed request"), () => app.replay(draft.flow), { symbol: "arrow-clockwise", kind: "button primary" }),
  );
}

