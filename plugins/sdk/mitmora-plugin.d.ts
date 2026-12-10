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
  bodyText: string | null;
  bodySize: number;
}

export interface ResponseSnapshot {
  statusCode: number;
  reason: string;
  headers: HeaderPair[];
  bodyText: string | null;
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
  clipboard: {
    write(text: string): void;
  };
  onFlowHook(id: string, handler: (flow: HttpFlowSnapshot) => FlowHookPatch | null | void): void;
  onRuleType(id: string, handler: (input: Record<string, unknown>) => unknown): void;
  onBodyCodec(id: string, handler: (input: Record<string, unknown>) => unknown): void;
  onContentView(
    id: string,
    handler: (input: { contentType: string; bodyText: string; size: number }) => ContentViewOutput,
  ): void;
  onFilterPredicate(id: string, handler: (input: Record<string, unknown>) => boolean): void;
  onExporter(id: string, handler: (input: Record<string, unknown>) => string): void;
  onImporter(id: string, handler: (input: Record<string, unknown>) => unknown): void;
  onCodeGenerator(id: string, handler: (input: Record<string, unknown>) => string): void;
  onAction(id: string, handler: (context: Record<string, unknown>) => unknown): void;
  onUiRender(id: string, handler: (context: Record<string, unknown>) => UiNode): void;
  onMcpTool(id: string, handler: (args: Record<string, unknown>) => unknown): void;
  onMcpPrompt(id: string, handler: (args: Record<string, unknown>) => unknown): void;
  onMcpResource(id: string, handler: (args: { uri: string }) => unknown): void;
  onCliCommand(id: string, handler: (args: Record<string, unknown>) => unknown): void;
  onEvent(topic: string, handler: (event: Record<string, unknown>) => void): void;
}

declare global {
  const mitmora: MitmoraApi;
}
