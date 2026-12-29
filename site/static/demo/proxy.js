// What happens to a request on its way: rules, the breakpoint and a made-up server. Nothing
// leaves the browser.
import { say } from "./text.js";
import { createFlow, respond, bodySize, reason } from "./flows.js";
import { parseFilter } from "./filter.js";

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const between = (low, high) => Math.round(low + Math.random() * (high - low));

/** The answers of the sample shop; other addresses repeat what was recorded for them. */
function answer(flow, flows) {
  let sent = {};
  try {
    sent = JSON.parse(flow.request.body || "{}");
  } catch {
    if (flow.host.endsWith("example.com")) return respond(400, { error: "invalid_json" });
  }
  const at = `${flow.method} ${flow.host}${flow.path}`;
  if (at === "POST pay.example.com/v1/payments") {
    const order = { orderId: sent.orderId ?? null };
    if (sent.method === "wallet") return respond(200, { ...order, status: "paid" });
    if (sent.method === "card") return respond(402, { error: "payment_declined", ...order, amount: sent.amount, currency: "CNY", retryable: true });
    return respond(400, { error: "unknown_method", ...order });
  }
  if (at === "POST api.example.com/v1/orders") return respond(201, { orderId: lastOrder, status: "pending" });
  const order = Number(/^GET api\.example\.com\/v1\/orders\/(\d+)$/.exec(at)?.[1]);
  if (order >= 1042 && order <= lastOrder) return respond(200, { ok: true });
  const recorded = flows.find((other) => other !== flow && other.response && other.method === flow.method && other.url === flow.url);
  if (recorded) return structuredClone(recorded.response);
  if (flow.host.endsWith("example.com")) return respond(404, { error: "not_found" });
  return null;
}

let lastOrder = 1042;

const matches = (rule, flow) => {
  try {
    return parseFilter(rule.filter || "~all")(flow);
  } catch {
    return false;
  }
};

/** Follows a JSON Pointer to the object that holds the last part. */
function pointer(root, path) {
  const parts = path.split("/").slice(1).map((part) => part.replaceAll("~1", "/").replaceAll("~0", "~"));
  const last = parts.pop();
  const holder = parts.reduce((value, part) => value?.[part], root);
  return last !== undefined && holder !== null && typeof holder === "object" ? [holder, last] : [];
}

const fillIn = (text, flow) => {
  const values = { client_ip: flow.source, method: flow.method, scheme: flow.scheme, host: flow.host, origin: `${flow.scheme}://${flow.host}`, url: flow.url, path: flow.path, timestamp: Math.floor(Date.now() / 1000), timestamp_ms: Date.now() };
  return text.replace(/\{\{(\w+)\}\}/g, (whole, name) => values[name] ?? whole);
};

/** Applies a "change a field" rule to `message` and returns the result the trace shows. */
export function applyField(rule, flow, message) {
  if (rule.field === "header") {
    const value = fillIn(rule.value, flow);
    const others = message.headers.filter(([name]) => name.toLowerCase() !== rule.name.toLowerCase());
    if (!rule.name || message.headers.some(([name, old]) => name.toLowerCase() === rule.name.toLowerCase() && old === value)) return "unchanged";
    message.headers = [...others, [rule.name, value]];
    return "applied";
  }
  try {
    const root = JSON.parse(message.body);
    const [holder, key] = pointer(root, rule.name);
    if (!holder) return "invalid";
    holder[key] = JSON.parse(rule.value);
    const body = JSON.stringify(root);
    if (body === message.body) return "unchanged";
    message.body = body;
    message.headers = message.headers.map(([name, value]) => [name, name.toLowerCase() === "content-length" ? String(bodySize(message)) : value]);
    return "applied";
  } catch {
    return "invalid";
  }
}

function applyRules(app, flow, side) {
  if (!app.plugins.rules) return;
  for (const rule of app.rules) {
    if (rule.kind !== "field" || rule.side !== side) continue;
    const result = !rule.enabled ? "disabled" : matches(rule, flow) ? applyField(rule, flow, flow[side]) : "mismatch";
    flow.trace.push({ stage: side, rule, name: rule.title, result });
  }
}

/** Waits at the breakpoint until the user lets the flow go; false if it was dropped. */
async function pause(app, flow, side) {
  const { intercept } = app;
  if (!app.plugins.intercept || !intercept.active || !intercept.matches || flow.replay || !intercept.matches(flow)) return true;
  flow.held = side;
  app.hold(flow);
  const go = await new Promise((done) => (flow.release = done));
  flow.held = "";
  if (!go) flow.error = "Connection killed.";
  app.update(flow);
  return go;
}

/** Sends `flow` through the proxy and returns it when it is finished. */
export async function send(app, flow) {
  app.add(flow);
  const begun = performance.now();
  const connect = between(8, 20);
  const tls = flow.scheme === "http" ? undefined : between(14, 32);
  if (tls) flow.tls = { sni: flow.host.split(":")[0], version: "TLSv1.3", cipher: "TLS_AES_128_GCM_SHA256", alpn: "h2" };
  applyRules(app, flow, "request");
  if (!(await pause(app, flow, "request"))) return flow;

  const active = app.plugins.rules ? app.rules.filter((rule) => rule.kind === "network" && rule.enabled && matches(rule, flow)) : [];
  const effect = (name) => active.find((rule) => rule.effect === name);
  for (const rule of new Set([effect("timeout"), effect("delay"), effect("cut")])) {
    if (rule) flow.trace.push({ stage: rule.effect === "cut" ? "response" : "request", rule, name: rule.title, result: "applied" });
  }
  const upstream = performance.now();
  const timeout = effect("timeout");
  if (timeout) {
    await sleep(timeout.amount);
    flow.error = say(`规则「${timeout.title}」在 ${timeout.amount} ms 后断开了连接`, `The rule "${timeout.title}" closed the connection after ${timeout.amount} ms`);
  } else {
    await sleep((effect("delay")?.amount ?? 0) + connect + (tls ?? 0) + between(60, 160));
    flow.response = answer(flow, app.flows);
    if (!flow.response) flow.error = say("网页演示不会访问真实网络，这个地址也没有录到过的响应", "This demo does not use the network, and no response was recorded for this address");
  }
  flow.times = { connect, tls, wait: performance.now() - upstream - connect - (tls ?? 0), total: performance.now() - begun };
  if (flow.response) {
    applyRules(app, flow, "response");
    const cut = effect("cut");
    if (cut) {
      flow.response.body = flow.response.body.slice(0, cut.amount);
      flow.error = say(`规则「${cut.title}」在传输 ${cut.amount} 字节后断开了连接`, `The rule "${cut.title}" closed the connection after ${cut.amount} bytes`);
    }
  }
  app.update(flow);
  if (flow.response) await pause(app, flow, "response");
  app.update(flow);
  return flow;
}

const json = [["Content-Type", "application/json"]];
const post = (url, value) => createFlow({ method: "POST", url, headers: [...json, ["content-length", String(JSON.stringify(value).length)]], body: JSON.stringify(value) });

/** The sample shop places an order. If the card is declined, it pays with the wallet instead. */
export async function placeOrder(app, options = {}) {
  const orderId = (lastOrder += 1);
  const go = (flow) => send(app, Object.assign(flow, options));
  const order = await go(post("https://api.example.com/v1/orders", { items: [{ sku: "A12", qty: 1 }] }));
  if (order.response?.status !== 201) return;
  for (const method of ["card", "wallet"]) {
    const payment = await go(post("https://pay.example.com/v1/payments", { orderId, amount: 89.5, method }));
    if (payment.response?.status === 200) {
      await go(createFlow({ url: `https://api.example.com/v1/orders/${orderId}` }));
      return;
    }
    if (payment.response?.status !== 402) return;
  }
}

/** What a phone connected over WireGuard sends. */
export async function usePhone(app) {
  const source = "198.19.0.1";
  const finished = (request, response, more) => {
    const connect = between(10, 25);
    const wait = between(30, 120);
    const flow = createFlow({ ...request, source, ...more });
    flow.response = response;
    flow.tls = { sni: flow.host, version: "TLSv1.3", cipher: "TLS_AES_128_GCM_SHA256", alpn: more?.messages ? "http/1.1" : "h2" };
    flow.times = { connect, tls: 24, wait, total: connect + 24 + wait };
    app.add(flow);
  };
  const steps = [
    () => finished({ url: "https://m.example.com/?from=home&lang=zh", headers: [["Cookie", "sid=8f2c; theme=dark"]] }, { ...respond(200, "<title>Shop</title>"), headers: [["Content-Type", "text/html"], ["Set-Cookie", "sid=8f2c; Path=/; HttpOnly"]] }),
    () => finished({ url: "https://img.example.com/logo.png" }, { status: 200, reason: "OK", headers: [["Content-Type", "image/png"], ["content-length", "5709"]], body: "", image: "/images/logo.png", size: 5709 }),
    () => finished({ url: "https://chat.example.com/live", headers: [["Upgrade", "websocket"]] }, { status: 101, reason: reason(101), headers: [["Upgrade", "websocket"]], body: "" }, {
      protocol: "HTTP/1.1",
      messages: [[true, '{"type":"hello","user":7}'], [false, '{"type":"welcome","unread":2}'], [true, '{"type":"ping"}'], [false, '{"type":"pong"}']],
    }),
    () => placeOrder(app, { source }),
  ];
  for (const step of steps) {
    if (!app.wireguard) return;
    step();
    await sleep(350);
  }
}
