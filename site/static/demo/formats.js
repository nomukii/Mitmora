// "Copy as" in the formats of crates/mitmora-formats, messages as text, and comparisons.
import { t } from "./text.js";
import { headerText } from "./flows.js";

const quote = (text) => (/^[\w@%+=:,./-]+$/.test(text) ? text : `'${text.replaceAll("'", `'"'"'`)}'`);
const sent = (flow) => flow.request.headers.filter(([name]) => !/^(content-length|transfer-encoding|host|:.*)$/i.test(name));

export function rawRequest(flow) {
  const { headers, body } = flow.request;
  const host = headers.some(([name]) => /^host$/i.test(name)) ? "" : `Host: ${flow.host}\r\n`;
  return `${flow.method} ${flow.path} HTTP/1.1\r\n${host}${headers.map(([name, value]) => `${name}: ${value}\r\n`).join("")}\r\n${body}`;
}
export const rawResponse = ({ response }) =>
  response ? `HTTP/1.1 ${response.status} ${response.reason}\r\n${response.headers.map(([name, value]) => `${name}: ${value}\r\n`).join("")}\r\n${response.body}` : "";

export const formats = {
  curl(flow) {
    const { body } = flow.request;
    const words = ["curl", ...sent(flow).flatMap(([name, value]) => ["-H", `${name}: ${value}`])];
    if (flow.method !== "GET" || body) words.push(...(body ? [] : ["-H", "content-length: 0"]), "-X", flow.method);
    words.push(flow.url, ...(body ? ["--data-raw", body] : []));
    return words.map(quote).join(" ");
  },
  raw: (flow) => [rawRequest(flow), rawResponse(flow)].filter(Boolean).join("\r\n\r\n"),
  raw_request: rawRequest,
  raw_response: rawResponse,
  fetch(flow) {
    const options = { method: flow.method, headers: Object.fromEntries(sent(flow)), ...(flow.request.body && { body: flow.request.body }) };
    return `fetch(${JSON.stringify(flow.url)}, ${JSON.stringify(options, null, 2)});`;
  },
  python_requests(flow) {
    const headers = sent(flow).map(([name, value]) => `        ${JSON.stringify(name)}: ${JSON.stringify(value)},\n`).join("");
    const body = flow.request.body && `    data=${JSON.stringify(flow.request.body)},\n`;
    return `import requests\n\nresponse = requests.request(\n    ${JSON.stringify(flow.method)},\n    ${JSON.stringify(flow.url)},\n    headers={\n${headers}    },\n${body})\nprint(response.text)`;
  },
};

/** What changed between two flows, in the order the app lists it. */
export function compare(left, right) {
  const none = t("diff-none");
  const headers = (a, b) => {
    const read = (message) => new Map((message?.headers ?? []).map(([name, value]) => [name.toLowerCase(), [name, value]]));
    const [before, after] = [read(a), read(b)];
    return [...new Set([...before.keys(), ...after.keys()])]
      .filter((key) => before.get(key)?.[1] !== after.get(key)?.[1])
      .map((key) => `${(before.get(key) ?? after.get(key))[0]}: ${before.get(key)?.[1] ?? none} → ${after.get(key)?.[1] ?? none}`);
  };
  const body = (a = "", b = "") => {
    if (a === b) return [];
    const [before, after] = [a.split("\n"), b.split("\n")];
    return [...before.filter((line) => line && !after.includes(line)).map((line) => `- ${line}`), ...after.filter((line) => line && !before.includes(line)).map((line) => `+ ${line}`)];
  };
  const status = [left, right].map((flow) => String(flow.response?.status ?? none));
  return {
    method: left.method !== right.method && `${left.method} → ${right.method}`,
    url: left.url !== right.url && [`- ${left.url}`, `+ ${right.url}`],
    status: status[0] !== status[1] && status.join(" → "),
    parts: [
      [t("diff-req-headers"), headers(left.request, right.request)],
      [t("diff-req-body"), body(left.request.body, right.request.body)],
      [t("diff-resp-headers"), headers(left.response, right.response)],
      [t("diff-resp-body"), body(left.response?.body, right.response?.body)],
    ],
  };
}

export function parseHeaders(text) {
  return text.split("\n").flatMap((line, index) => {
    if (!line.trim()) return [];
    const at = line.indexOf(":");
    if (at < 1) throw new Error(t("edit-err-header-format", { line: index + 1 }));
    return [[line.slice(0, at).trim(), line.slice(at + 1).trim()]];
  });
}

/** The draft of a request as one text, and back. */
export const joinDraft = (draft) => `${draft.method} ${draft.url} HTTP/2.0\n${draft.headers}\n\n${draft.body}`;
export function splitDraft(text) {
  const at = text.indexOf("\n\n");
  if (at < 0) throw new Error(t("edit-err-missing-blank-line"));
  const [start, ...headers] = text.slice(0, at).split("\n");
  const [method, url, version] = start.split(" ");
  if (!method || !url || !version) throw new Error(t("edit-err-start-line"));
  return { method, url, headers: headers.join("\n"), body: text.slice(at + 2) };
}

export const draftOf = (flow) => ({
  flow, method: flow.method, url: flow.url, headers: headerText(flow.request.headers), body: flow.request.body, raw: null,
  status: String(flow.response?.status ?? ""), reason: flow.response?.reason ?? "", responseHeaders: headerText(flow.response?.headers ?? []), responseBody: flow.response?.body ?? "",
});
