// The window bridge: PLCloud (or any other client page) opens PLCloudSim in
// its own window and talks to it with window.postMessage. The messages carry
// the same JSON-RPC text as the WebSocket server (docs/protocol.md); the
// envelope is described in docs/app.md.

/** What a client can send. */
export type ClientMessage =
  | { plcloudsim: "connect"; client?: string }
  | { plcloudsim: "rpc"; text: string }
  | { plcloudsim: "panel"; panel: Panel | null }
  | { plcloudsim: "disconnect" };

/** What PLCloudSim sends to its client. */
export type SimMessage =
  | { plcloudsim: "ready" }
  | { plcloudsim: "accepted"; server: string }
  | { plcloudsim: "rpc"; text: string }
  | { plcloudsim: "closed"; reason: string };

/** One input or output on the CPU panel. */
export interface PanelChannel {
  kind: "di" | "dq" | "ai" | "aq";
  /** Shown on the panel, e.g. "I0.0" or "AIW0". */
  label: string;
  /** Tag that holds the value in the loaded program. */
  tag: string;
  /** Symbolic name, e.g. "Start". */
  symbol?: string;
}

/** The CPU that the client wants the panel to show. */
export interface Panel {
  /** E.g. "CPU 224 DC/DC/DC". */
  title: string;
  /** E.g. "S7-200". */
  family?: string;
  /** Largest value of an analog channel (default 32000). */
  analogMax?: number;
  channels: PanelChannel[];
}

/** The part of the WebAssembly `Protocol` that the bridge uses. */
export interface Hub {
  connect(): number;
  disconnect(client: number): void;
  handleFrom(client: number, request: string): string | undefined;
}

/** Pages that may control PLCloudSim. */
export function allowedOrigin(origin: string, own: string): boolean {
  if (origin === own) return true;
  if (origin === "https://tunagirit.github.io") return true;
  if (origin === "tauri://localhost" || /^https?:\/\/tauri\.localhost$/.test(origin)) return true;
  return /^https?:\/\/(localhost|127\.0\.0\.1|\[::1\])(:\d+)?$/.test(origin);
}

export interface Peer {
  post(message: SimMessage): void;
  /** True once the client window is gone. */
  gone(): boolean;
}

export interface ClientInfo {
  origin: string;
  name: string;
}

/**
 * Serves one client at a time. A new client replaces the previous one,
 * which is told that it was disconnected.
 */
export class Bridge {
  private current: { number: number; peer: Peer; source: unknown; info: ClientInfo } | null = null;

  constructor(
    private readonly hub: Hub,
    private readonly server: string,
    private readonly events: { onClient(info: ClientInfo | null): void; onPanel(panel: Panel | null): void },
  ) {}

  get client(): ClientInfo | null {
    return this.current?.info ?? null;
  }

  /** Handles a message from a window. `source` identifies the sender. */
  receive(data: unknown, origin: string, source: unknown, peer: Peer): void {
    if (!isClientMessage(data)) return;
    if (data.plcloudsim === "connect") {
      this.drop(this.current?.source === source ? null : "another client connected");
      const number = this.hub.connect();
      const info = { origin, name: typeof data.client === "string" ? data.client.slice(0, 80) : "" };
      this.current = { number, peer, source, info };
      peer.post({ plcloudsim: "accepted", server: this.server });
      this.events.onClient(info);
      return;
    }
    // Everything else only from the connected client.
    if (!this.current || this.current.source !== source) return;
    if (data.plcloudsim === "rpc") {
      if (typeof data.text !== "string") return;
      const response = this.hub.handleFrom(this.current.number, data.text);
      if (response !== undefined) this.current.peer.post({ plcloudsim: "rpc", text: response });
    } else if (data.plcloudsim === "panel") {
      this.events.onPanel(validPanel(data.panel));
    } else if (data.plcloudsim === "disconnect") {
      this.drop(null);
    }
  }

  /** A notification of the hub for `client`. */
  notify(text: string, client: number): void {
    if (this.current?.number === client) this.current.peer.post({ plcloudsim: "rpc", text });
  }

  /** Drops the client if its window was closed. */
  check(): void {
    if (this.current?.peer.gone()) this.drop(null);
  }

  /** Disconnects the client; tells it why unless `reason` is null. */
  drop(reason: string | null): void {
    const c = this.current;
    if (!c) return;
    this.current = null;
    this.hub.disconnect(c.number);
    if (reason !== null) c.peer.post({ plcloudsim: "closed", reason });
    this.events.onClient(null);
  }
}

function isClientMessage(data: unknown): data is ClientMessage {
  return typeof data === "object" && data !== null && typeof (data as { plcloudsim?: unknown }).plcloudsim === "string";
}

/** Checks a panel from a client; returns null if it is not usable. */
export function validPanel(value: unknown): Panel | null {
  if (typeof value !== "object" || value === null) return null;
  const p = value as Partial<Panel>;
  if (typeof p.title !== "string" || !Array.isArray(p.channels)) return null;
  const channels = p.channels
    .filter(
      (c): c is PanelChannel =>
        typeof c === "object" &&
        c !== null &&
        ["di", "dq", "ai", "aq"].includes(c.kind) &&
        typeof c.label === "string" &&
        typeof c.tag === "string",
    )
    .slice(0, 256)
    .map((c) => ({ kind: c.kind, label: c.label.slice(0, 16), tag: c.tag, ...(typeof c.symbol === "string" && c.symbol ? { symbol: c.symbol.slice(0, 40) } : {}) }));
  return {
    title: p.title.slice(0, 60),
    ...(typeof p.family === "string" ? { family: p.family.slice(0, 30) } : {}),
    analogMax: typeof p.analogMax === "number" && p.analogMax > 0 ? p.analogMax : 32000,
    channels,
  };
}
