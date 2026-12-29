// Captured requests: reading and writing HAR files, sizes and names.
import { say } from "./text.js";

let count = 0;
export const resetNumbers = () => (count = 0);

export function createFlow({ method = "GET", url, headers = [], body = "", ...more }) {
  const flow = {
    index: (count += 1), method, request: { headers, body }, response: null, error: "", held: "", source: "127.0.0.1",
    started: Date.now(), times: {}, trace: [], mark: "", comment: "", protocol: "HTTP/2.0", tls: null, messages: null, ...more,
  };
  setUrl(flow, url);
  return flow;
}

export function setUrl(flow, text) {
  const url = new URL(text);
  Object.assign(flow, { url: url.href, host: url.host, path: url.pathname + url.search, scheme: url.protocol.slice(0, -1) });
}

export const bytes = (text) => new TextEncoder().encode(text);
export const bodySize = (message) => message?.size ?? bytes(message?.body ?? "").length;
export const header = (message, name) => message?.headers.find(([key]) => key.toLowerCase() === name)?.[1] ?? "";
export const headerText = (headers) => headers.map(([name, value]) => `${name}: ${value}`).join("\n");
export const failed = (flow) => Boolean(flow.error) || flow.response?.status >= 400;

export function formatSize(size) {
  if (size < 1024) return `${size} B`;
  return size < 1024 ** 2 ? `${(size / 1024).toFixed(1)} KB` : `${(size / 1024 ** 2).toFixed(1)} MB`;
}
export const formatTime = (ms) => (ms === undefined ? "-" : ms < 1000 ? `${Math.round(ms)} ms` : `${(ms / 1000).toFixed(2)} s`);

/** The category the buttons next to the search box select. */
export function kindOf(flow) {
  const type = header(flow.response, "content-type");
  if (flow.messages) return "ws";
  if (type.startsWith("image/")) return "img";
  if (type.includes("javascript")) return "js";
  if (type.includes("css")) return "css";
  return type.includes("json") ? "xhr" : "";
}

const REASONS = { 101: "Switching Protocols", 200: "OK", 201: "Created", 204: "No Content", 304: "Not Modified", 400: "Bad Request", 402: "Payment Required", 404: "Not Found", 500: "Internal Server Error", 502: "Bad Gateway" };
export const reason = (status) => REASONS[status] ?? "";

export function respond(status, value) {
  const body = value === undefined ? "" : typeof value === "string" ? value : JSON.stringify(value);
  const type = body.startsWith("<") ? "text/html" : "application/json";
  return { status, reason: reason(status), headers: [["Content-Type", type], ["content-length", String(bytes(body).length)]], body };
}

/** Reads a HAR file. Like the app, it leaves out what is not HTTP. */
export function readHar(text) {
  const { entries } = JSON.parse(text).log;
  const pairs = (headers = []) => headers.map(({ name, value }) => [name, value]);
  const withLength = (message) => {
    if (message.body && !header(message, "content-length")) message.headers.push(["content-length", String(bodySize(message))]);
    return message;
  };
  return entries
    .filter((entry) => /^https?:/.test(entry.request?.url))
    .map(({ request, response, time, timings = {}, startedDateTime }) => {
      const flow = createFlow({ method: request.method, url: request.url, headers: pairs(request.headers), body: request.postData?.text ?? "" });
      withLength(flow.request);
      const { content = {} } = response ?? {};
      if (response?.status) {
        const binary = content.encoding === "base64";
        const image = binary && content.mimeType?.startsWith("image/") && `data:${content.mimeType};base64,${content.text}`;
        flow.response = withLength({
          status: response.status, reason: response.statusText || reason(response.status), headers: pairs(response.headers),
          body: binary ? (image ? "" : atob(content.text)) : content.text ?? "", image, size: binary ? atob(content.text).length : undefined,
        });
      }
      flow.protocol = request.httpVersion || flow.protocol;
      flow.started = Date.parse(startedDateTime) || flow.started;
      flow.times = { wait: timings.wait >= 0 ? timings.wait : undefined, total: Math.round(time) };
      return flow;
    });
}

export function writeHar(flows) {
  const pairs = (headers) => headers.map(([name, value]) => ({ name, value }));
  const entries = flows.map((flow) => ({
    startedDateTime: new Date(flow.started).toISOString(),
    time: flow.times.total ?? 0,
    request: {
      method: flow.method, url: flow.url, httpVersion: flow.protocol, cookies: [], headers: pairs(flow.request.headers),
      queryString: [...new URL(flow.url).searchParams].map(([name, value]) => ({ name, value })), headersSize: -1, bodySize: bodySize(flow.request),
      ...(flow.request.body && { postData: { mimeType: header(flow.request, "content-type"), text: flow.request.body } }),
    },
    response: {
      status: flow.response?.status ?? 0, statusText: flow.response?.reason ?? "", httpVersion: flow.protocol, cookies: [], headers: pairs(flow.response?.headers ?? []),
      content: { size: bodySize(flow.response), mimeType: header(flow.response, "content-type"), text: flow.response?.body ?? "" }, redirectURL: "", headersSize: -1, bodySize: bodySize(flow.response),
    },
    cache: {},
    timings: { send: 0, wait: flow.times.wait ?? 0, receive: 0 },
  }));
  return JSON.stringify({ log: { version: "1.2", creator: { name: say("Mitmora 网页演示", "Mitmora web demo"), version: "1" }, entries } }, null, 2);
}
