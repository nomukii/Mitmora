/**
 * Mitmora Plugin API v1 — TypeScript type definitions (ADR-0010, FR-PLUG-015).
 *
 * Plugins run inside a sandboxed QuickJS runtime with no direct filesystem, process or raw socket
 * access. Every privileged capability must be declared under `permissions` in `plugin.json`.
 */

export type HookStage =
  | "httpConnect"
  | "tlsClienthello"
  | "requestHeaders"
  | "request"
  | "responseHeaders"
  | "response"
  | "error"
  | "websocketStart"
  | "websocketMessage"
  | "websocketEnd"
  | "tcpStart"
  | "tcpMessage"
  | "tcpEnd"
  | "tcpError";

export type HeaderPair = [name: string, value: string];

export interface RequestSnapshot {
  method: string;
  scheme: string;
  host: string;
  port: number;
  path: string;
  url: string;
  headers: HeaderPair[];
  /** The body decoded from its Content-Encoding, when it is UTF-8 text (up to 2 MiB). */
  bodyText?: string;
  /** The decoded body in base64, when it is binary (up to 2 MiB). */
  bodyBase64?: string;
  bodySize: number;
}

export interface ResponseSnapshot {
  statusCode: number;
  reason: string;
  headers: HeaderPair[];
  /** The body decoded from its Content-Encoding, when it is UTF-8 text (up to 2 MiB). */
  bodyText?: string;
  /** The decoded body in base64, when it is binary (up to 2 MiB). */
  bodyBase64?: string;
  bodySize: number;
}

export interface MessageSnapshot {
  fromClient: boolean;
  text: string;
  size: number;
}

export interface HttpFlowSnapshot {
  stage: HookStage;
  id: string;
  request: RequestSnapshot;
  response: ResponseSnapshot | null;
  mark: string;
  comment: string;
  intercepted: boolean;
  websocketMessage: MessageSnapshot | null;
}

export interface RequestPatch {
  method?: string;
  url?: string;
  setHeaders?: HeaderPair[];
  removeHeaders?: string[];
  bodyText?: string;
}

export interface ResponsePatch {
  statusCode?: number;
  reason?: string;
  setHeaders?: HeaderPair[];
  removeHeaders?: string[];
  bodyText?: string;
}

export interface SyntheticResponse {
  statusCode: number;
  reason?: string;
  headers?: HeaderPair[];
  bodyText?: string;
}

export interface FlowHookPatch {
  request?: RequestPatch;
  response?: ResponsePatch;
  /** Short-circuit the upstream request and answer immediately with a synthetic response. */
  respond?: SyntheticResponse;
  kill?: boolean;
  intercept?: boolean;
  mark?: string;
  comment?: string;
  dropMessage?: boolean;
  messageText?: string;
}

export interface PluginFetchOptions {
  method?: string;
  headers?: Record<string, string>;
  body?: string;
}

export interface PluginFetchResponse {
  status: number;
  headers: Record<string, string>;
  body: string;
}

export type TextTone =
  | "normal"
  | "muted"
  | "strong"
  | "accent"
  | "success"
  | "warning"
  | "error";

export type UiNode =
  | { type: "text"; text: string; tone?: TextTone }
  | { type: "code"; language?: string; content: string }
  | { type: "keyValue"; rows: [string, string][] }
  | { type: "table"; columns: string[]; rows: string[][] }
  | { type: "badge"; label: string; tone?: TextTone }
  | { type: "button"; label: string; action: string }
  | { type: "divider" }
  | { type: "column"; children: UiNode[] }
  | { type: "row"; children: UiNode[] };

export interface ContentSpan {
  kind?:
    | "plain"
    | "key"
    | "string"
    | "number"
    | "bool"
    | "null"
    | "punctuation"
    | "keyword"
    | "comment"
    | "tag"
    | "attr"
    | "header"
    | "offset"
    | "hex"
    | "error";
  text: string;
}

export interface ContentViewOutput {
  description: string;
  lines: { spans: ContentSpan[] }[];
}

/** One flow in `mitmora.flows.list()`. */
export interface FlowSummary {
  id: string;
  type: "http" | "tcp" | "udp" | "dns";
  method?: string;
  url?: string;
  host?: string;
  statusCode?: number | null;
  contentType?: string | null;
  size?: number;
  timestamp?: number;
  mark?: string;
  comment?: string;
  error?: string | null;
}

/** A message in `mitmora.flows.get()`, with its decoded body. */
export interface FlowMessage {
  headers: HeaderPair[];
  httpVersion: string;
  bodySize: number;
  bodyText?: string;
  bodyBase64?: string;
}

/** One flow in full, from `mitmora.flows.get()`. */
export interface FlowDetail extends FlowSummary {
  request?: FlowMessage & { method: string; url: string };
  response?: (FlowMessage & { statusCode: number; reason: string }) | null;
}

/** What an action handler may ask the interface to do. */
export interface ActionResult {
  /** Shown as a toast. */
  notify?: string;
  /** Put on the clipboard. */
  copy?: string;
  /** Offered for saving through a file dialog. */
  saveFile?: { name: string; text: string };
}

/** Input of a content view: the body, already decoded. */
export interface ContentViewInput {
  contentType: string;
  bodyText?: string;
  bodyBase64?: string;
  size: number;
}

export interface MitmoraApi {
  log(level: "info" | "warn" | "error", message: string): void;
  storage: {
    get<T = unknown>(key: string): T | null;
    set(key: string, value: unknown): void;
    delete(key: string): boolean;
    keys(): string[];
  };
  fetch(url: string, options?: PluginFetchOptions): PluginFetchResponse;
  notify(title: string, body: string): void;
  /** Captured flows; needs the `flows` permission (`read` or `write`). */
  flows: {
    /** The newest flows matching a mitmproxy filter (all if omitted), oldest first; at most 1000. */
    list(filter?: string | null, limit?: number): FlowSummary[];
    /** One flow with headers and decoded bodies, or `null`. */
    get(id: string): FlowDetail | null;
    /** The HTTP flows among `ids` as a HAR 1.2 JSON string. */
    har(ids: string[]): string;
  };
  clipboard: {
    write(text: string): void;
  };
  onFlowHook(id: string, handler: (flow: HttpFlowSnapshot) => FlowHookPatch | null | void): void;
  onRuleType(id: string, handler: (input: Record<string, unknown>) => unknown): void;
  onBodyCodec(id: string, handler: (input: Record<string, unknown>) => unknown): void;
  onContentView(
    id: string,
    handler: (input: ContentViewInput) => ContentViewOutput,
  ): void;
  onFilterPredicate(id: string, handler: (input: Record<string, unknown>) => boolean): void;
  onExporter(id: string, handler: (input: Record<string, unknown>) => string): void;
  onImporter(id: string, handler: (input: Record<string, unknown>) => unknown): void;
  onCodeGenerator(id: string, handler: (input: Record<string, unknown>) => string): void;
  /**
   * An action from `plugin.json` (groups `FlowContextMenu`, `FlowDetailToolbar`), or a button in
   * one of the plugin's detail tabs. `flowIds` are the flows it applies to; `locale` is the
   * interface language (`zh-CN`, `en`, ...).
   */
  onAction(id: string, handler: (context: { flowIds: string[]; locale: string }) => ActionResult | void): void;
  /** Draws a `mitmora.flowDetailTab` for the selected flow. */
  onUiRender(id: string, handler: (context: { flowId: string; locale: string }) => UiNode): void;
  onMcpTool(id: string, handler: (args: Record<string, unknown>) => unknown): void;
  onMcpPrompt(id: string, handler: (args: Record<string, unknown>) => unknown): void;
  onMcpResource(id: string, handler: (args: { uri: string }) => unknown): void;
  onCliCommand(id: string, handler: (args: Record<string, unknown>) => unknown): void;
  onEvent(topic: string, handler: (event: Record<string, unknown>) => void): void;
}

declare global {
  const mitmora: MitmoraApi;
}
