// The filter expressions of the app, as described in crates/mitmora-filter.
import { t, say } from "./text.js";
import { failed, headerText, header } from "./flows.js";

const headers = (message) => headerText(message?.headers ?? []);
const PLAIN = {
  "~all": () => true,
  "~q": (flow) => !flow.response,
  "~s": (flow) => Boolean(flow.response),
  "~e": (flow) => Boolean(flow.error),
  "~websocket": (flow) => Boolean(flow.messages),
  "~marked": (flow) => Boolean(flow.mark),
};
const WITH_REGEX = {
  "~m": (flow, rex) => rex.test(flow.method),
  "~d": (flow, rex) => rex.test(flow.host),
  "~u": (flow, rex) => rex.test(flow.url),
  "~h": (flow, rex) => rex.test(headers(flow.request)) || rex.test(headers(flow.response)),
  "~hq": (flow, rex) => rex.test(headers(flow.request)),
  "~hs": (flow, rex) => rex.test(headers(flow.response)),
  "~t": (flow, rex) => rex.test(header(flow.request, "content-type")) || rex.test(header(flow.response, "content-type")),
  "~b": (flow, rex) => rex.test(flow.request.body) || rex.test(flow.response?.body ?? ""),
  "~bq": (flow, rex) => rex.test(flow.request.body),
  "~bs": (flow, rex) => rex.test(flow.response?.body ?? ""),
};

export const isExpression = (text) => /^[~!(]/.test(text.trim());

/** Text of the search box: an expression, or words to look for. Throws a message for the user. */
export function parseSearch(text) {
  const words = text.trim().toLowerCase();
  if (isExpression(text)) return parseFilter(text);
  return (flow) => [flow.url, headers(flow.request), headers(flow.response), flow.request.body, flow.response?.body].join("\n").toLowerCase().includes(words);
}

export function parseFilter(text) {
  const tokens = text.match(/[()&|!]|"[^"]*"|[^\s()&|!"]+/g) ?? [];
  const invalid = () => new Error(t("filter-error"));
  const next = () => {
    if (!tokens.length) throw invalid();
    return tokens.shift();
  };
  const word = (token) => {
    if (/^[()&|!]$/.test(token)) throw invalid();
    return token.replace(/^"|"$/g, "");
  };
  const regex = (source) => {
    try {
      return new RegExp(source, "i");
    } catch {
      throw invalid();
    }
  };
  const both = (a, b) => (flow) => a(flow) && b(flow);
  const either = (a, b) => (flow) => a(flow) || b(flow);
  const chain = (operator, operand, combine) => () => {
    let left = operand();
    while (tokens[0] === operator) {
      tokens.shift();
      left = combine(left, operand());
    }
    return left;
  };
  const unary = () => {
    const token = next();
    if (token === "!") {
      const inner = unary();
      return (flow) => !inner(flow);
    }
    if (token === "(") {
      const inner = sequence();
      if (next() !== ")") throw invalid();
      return inner;
    }
    if (PLAIN[token]) return PLAIN[token];
    if (token === "~c") {
      const code = word(next());
      if (!/^\d+$/.test(code)) throw invalid();
      return (flow) => flow.response?.status === Number(code);
    }
    if (WITH_REGEX[token]) {
      const rex = regex(word(next()));
      return (flow) => WITH_REGEX[token](flow, rex);
    }
    if (token.startsWith("~")) throw new Error(say(`网页演示不支持 ${token}`, `This demo does not know ${token}`));
    const rex = regex(word(token));
    return (flow) => rex.test(flow.url);
  };
  const alternatives = chain("|", chain("&", unary, both), either);
  // Filters next to each other must all match; this binds weaker than `|`.
  const sequence = () => {
    let left = alternatives();
    while (tokens.length && tokens[0] !== ")") left = both(left, alternatives());
    return left;
  };
  const result = sequence();
  if (tokens.length) throw invalid();
  return result;
}

export const quickFilters = [
  [t("quick-all"), ""],
  [t("quick-xhr"), "xhr"],
  [t("quick-js"), "js"],
  [t("quick-css"), "css"],
  [t("quick-img"), "img"],
  [t("quick-ws"), "ws"],
  [t("quick-err"), "err"],
];
export const matchesQuick = (flow, quick, kind) => !quick || (quick === "err" ? failed(flow) : kind === quick);
