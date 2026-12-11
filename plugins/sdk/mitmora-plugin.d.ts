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

export type FormField = { id: string; label: string } & (
  | { type: "text"; value: string }
  | { type: "checkbox"; value: boolean }
  | { type: "select"; value: string; options: { value: string; label: string }[] }
);

export type UiNode =
  | { type: "text"; text: string; tone?: TextTone }
  | { type: "code"; language?: string; content: string }
  | { type: "keyValue"; rows: [string, string][] }
  | { type: "table"; columns: string[]; rows: string[][] }
  | { type: "actionTable"; columns: string[]; rows: { cells: string[]; value: string }[]; label: string; action: string }
  | { type: "badge"; label: string; tone?: TextTone }
  | { type: "button"; label: string; action: string }
  | { type: "form"; id: string; fields: FormField[]; label: string; action: string }
  | { type: "divider" }
  | { type: "column"; children: UiNode[] }
  | { type: "row"; children: UiNode[] };

/** Optional entry in the descriptor's `extensions["mitmora.toolWindow"]` array. */
export interface ToolWindowContribution {
  id: string;
  title?: string | { key: string; default: string };
  icon?: "chart" | "code" | "shield" | "stream" | "search";
}

/** Optional plugin settings page listed on the installed plugin's card. */
export type SettingsPageContribution = Omit<ToolWindowContribution, "icon">;
/** Optional filterable traffic column. */
export type FlowColumnContribution = Pick<ToolWindowContribution, "id" | "title">;
/** Optional detail tab; live tabs are refreshed as selected flow snapshots arrive. */
export interface FlowDetailTabContribution {
  id: string;
  title?: string;
  live?: boolean;
}

export type UiRenderContext =
  | { flowId: string; locale: string }
  | { toolWindowId: string; flowIds: string[]; locale: string }
  | { settingsPageId: string; flowIds: string[]; locale: string };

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
  durationMs?: number | null;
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

export interface ActionContext {
  flowIds: string[];
  locale: string;
  toolWindowId?: string;
  settingsPageId?: string;
  detailTabId?: string;
  /** Form fields by id or a clicked action table row under `row`. */
  values?: Record<string, string | boolean>;
}

export interface PluginJob {
  label: string;
  /** Id registered with onJobStep. */
  step: string;
  /** The host invokes the step once per item, with at most 500 items. */
  items: unknown[];
  /** Optional id registered with onJobFinish; only called on successful completion. */
  finish?: string;
}

/** What an action handler may ask the interface to do. */
export interface ActionResult {
  /** Shown as a toast. */
  notify?: string;
  /** Put on the clipboard. */
  copy?: string;
  /** Offered for saving through a file dialog. */
  saveFile?: { name: string; text: string };
  navigate?:
    | { type: "flow"; id: string }
    | { type: "filter"; query: string }
    | { type: "tool"; id: string };
  job?: PluginJob;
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
    get(id: string, options?: { body?: "all" | "request" | "none" }): FlowDetail | null;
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
   * An action from `plugin.json` (groups `FlowContextMenu`, `FlowDetailToolbar`, `MainToolbar`),
   * or an interaction in a plugin view. A manifest action can require a selection.
   */
  onAction(id: string, handler: (context: ActionContext) => ActionResult | void): void;
  /** Draws a detail tab, tool window or settings page. */
  onUiRender(id: string, handler: (context: UiRenderContext) => UiNode): void;
  /** Return one string or null per id, in the same order as the input batch. */
  onFlowColumn(id: string, handler: (input: { flowIds: string[]; locale: string }) => (string | null)[]): void;
  /** A summary is kept in Background tasks, including after cancellation. */
  onJobStep(id: string, handler: (input: { context: ActionContext; item: unknown; index: number }) =>
    { summary?: string; value?: unknown } | void): void;
  /** Receives ordered step values, with an aggregate serialized limit of 8 MiB. */
  onJobFinish(id: string, handler: (input: { context: ActionContext; results: unknown[] }) => ActionResult | void): void;
  onMcpTool(id: string, handler: (args: Record<string, unknown>) => unknown): void;
  onMcpPrompt(id: string, handler: (args: Record<string, unknown>) => unknown): void;
  onMcpResource(id: string, handler: (args: { uri: string }) => unknown): void;
  onCliCommand(id: string, handler: (args: Record<string, unknown>) => unknown): void;
  onEvent(topic: string, handler: (event: Record<string, unknown>) => void): void;
}

declare global {
  const mitmora: MitmoraApi;
}
