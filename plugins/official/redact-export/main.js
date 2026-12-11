// Redacted HAR Export: the selected flows as HAR without credentials, cookies, tokens and
// secret fields, so the file can be attached to a bug report.

const REDACTED = "[REDACTED]";
const SECRET_HEADERS = new Set([
  "authorization", "proxy-authorization", "cookie", "set-cookie", "x-api-key", "api-key",
  "x-auth-token", "x-access-token", "x-refresh-token", "x-csrf-token", "x-xsrf-token",
  "x-amz-security-token", "x-goog-api-key",
]);
// Field and parameter names that hold secrets (`access_token`, `clientSecret`, `pwd`, ...).
const SECRET_NAME = /(pass(word|wd)?|pwd|secret|token|api[-_]?key|access[-_]?key|private[-_]?key|session|sid|signature|sig|auth|otp|cookie|credential)/i;
const JWT = /eyJ[A-Za-z0-9_-]+\.eyJ[A-Za-z0-9_-]*\.[A-Za-z0-9_-]*/g;

const TEXT = {
  en: { none: "No HTTP flows to export", done: (n) => "Redacted " + n + " value" + (n === 1 ? "" : "s") },
  zh: { none: "没有可导出的 HTTP 流量", done: (n) => "已脱敏 " + n + " 处" },
};

function text(locale) {
  return String(locale || "").toLowerCase().startsWith("zh") ? TEXT.zh : TEXT.en;
}

/** Counts replacements while redacting. */
function counter() {
  let count = 0;
  return {
    hit(value) {
      count += 1;
      return value;
    },
    get count() {
      return count;
    },
  };
}

function redactJwts(value, hits) {
  return value.replace(JWT, () => hits.hit(REDACTED));
}

/** Redacts secret-named fields of parsed JSON, and JWTs in any string. */
function redactJson(value, hits) {
  if (Array.isArray(value)) return value.map((item) => redactJson(item, hits));
  if (value && typeof value === "object") {
    const out = {};
    for (const key of Object.keys(value)) {
      const field = value[key];
      out[key] = SECRET_NAME.test(key) && field !== null && typeof field !== "object"
        ? hits.hit(REDACTED)
        : redactJson(field, hits);
    }
    return out;
  }
  return typeof value === "string" ? redactJwts(value, hits) : value;
}

function redactCookieHeader(value, hits) {
  return value
    .split(";")
    .map((part) => {
      const eq = part.indexOf("=");
      if (eq < 0) return part;
      const name = part.slice(0, eq).trim();
      // Attributes of Set-Cookie (Path, Expires, ...) are not secret.
      if (/^(path|domain|expires|max-age|samesite)$/i.test(name)) return part;
      return part.slice(0, eq + 1) + hits.hit(REDACTED);
    })
    .join(";");
}

function redactHeaders(headers, hits) {
  for (const header of headers || []) {
    const name = String(header.name).toLowerCase();
    if (name === "cookie" || name === "set-cookie") header.value = redactCookieHeader(header.value, hits);
    else if (SECRET_HEADERS.has(name) || SECRET_NAME.test(name)) header.value = hits.hit(REDACTED);
    else header.value = redactJwts(String(header.value), hits);
  }
}

function redactPairs(pairs, hits) {
  for (const pair of pairs || []) {
    if (SECRET_NAME.test(pair.name)) pair.value = hits.hit(REDACTED);
    else if (typeof pair.value === "string") pair.value = redactJwts(pair.value, hits);
  }
}

function redactUrl(url, hits) {
  const [base, query] = String(url).split("?");
  if (query === undefined) return redactJwts(url, hits);
  const params = query.split("&").map((part) => {
    const eq = part.indexOf("=");
    if (eq < 0) return part;
    let name = part.slice(0, eq);
    try {
      name = decodeURIComponent(name);
    } catch (_) {
      // Keep the raw name.
    }
    return SECRET_NAME.test(name) ? part.slice(0, eq + 1) + hits.hit(REDACTED) : redactJwts(part, hits);
  });
  return base + "?" + params.join("&");
}

/** A body text: JSON is redacted field by field, form bodies by parameter, others for JWTs. */
function redactBody(body, mimeType, hits) {
  if (typeof body !== "string" || body === "") return body;
  try {
    return JSON.stringify(redactJson(JSON.parse(body), hits));
  } catch (_) {
    // Not JSON.
  }
  if (/x-www-form-urlencoded/i.test(mimeType || "")) return redactUrl("?" + body, hits).slice(1);
  return redactJwts(body, hits);
}

function redactEntry(entry, hits) {
  const request = entry.request || {};
  request.url = redactUrl(request.url || "", hits);
  redactHeaders(request.headers, hits);
  redactPairs(request.queryString, hits);
  redactPairs(request.cookies, hits);
  if (request.postData) {
    redactPairs(request.postData.params, hits);
    request.postData.text = redactBody(request.postData.text, request.postData.mimeType, hits);
  }
  const response = entry.response || {};
  redactHeaders(response.headers, hits);
  redactPairs(response.cookies, hits);
  if (response.content && response.content.encoding !== "base64") {
    response.content.text = redactBody(response.content.text, response.content.mimeType, hits);
  }
  if (response.redirectURL) response.redirectURL = redactUrl(response.redirectURL, hits);
}

/** Redacts a HAR document in place; returns the number of values replaced. */
function redactHar(har) {
  const hits = counter();
  for (const entry of (har.log && har.log.entries) || []) redactEntry(entry, hits);
  return hits.count;
}

mitmora.onAction("exportRedacted", (context) => {
  const t = text(context.locale);
  const har = JSON.parse(mitmora.flows.har(context.flowIds || []));
  const entries = (har.log && har.log.entries) || [];
  if (entries.length === 0) return { notify: t.none };
  const count = redactHar(har);
  const stamp = new Date().toISOString().slice(0, 19).replace(/[-:]/g, "").replace("T", "-");
  return {
    saveFile: { name: "mitmora-redacted-" + stamp + ".har", text: JSON.stringify(har, null, 2) },
    notify: t.done(count),
  };
});

// MCP tool `redact_har`: lets agents redact a HAR before sharing it.
mitmora.onMcpTool("redactHar", (input) => {
  const har = JSON.parse(String(input.har || "{}"));
  const count = redactHar(har);
  return { count, har };
});
