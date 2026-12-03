// Runs the virtual PLC in this page: loads the WebAssembly module, drives the
// scan cycle and serves the client window through the bridge.

import init, { Protocol } from "./pkg/plcloudsim_wasm.js";
import { Bridge, type ClientInfo, type Panel, allowedOrigin } from "./bridge";

export type PlcState = "STOP" | "RUN" | "FAULT";

export interface TagValue {
  type: string;
  value: boolean | number | string | null;
}

export interface Status {
  state: PlcState;
  scanCount?: number;
  program?: string;
  fault?: string;
}

export interface TagInfo {
  name: string;
  type: string;
  forced: boolean;
}

export const SERVER = `PLCloudSim web ${__APP_VERSION__}`;

export class Engine {
  private nextId = 1;
  readonly bridge: Bridge;
  private stopTicker: () => void = () => {};

  private constructor(
    private readonly protocol: Protocol,
    events: { onClient(info: ClientInfo | null): void; onPanel(panel: Panel | null): void },
  ) {
    this.bridge = new Bridge(protocol, SERVER, events);
    protocol.onMessage((text: string, client: number) => this.bridge.notify(text, client));
    // The panel itself is the default client (number 0).
    this.call("session.hello", { protocolVersion: "0.1", client: "PLCloudSim panel" });
  }

  static async create(events: { onClient(info: ClientInfo | null): void; onPanel(panel: Panel | null): void }): Promise<Engine> {
    await init();
    const engine = new Engine(new Protocol(), events);
    engine.startTicker();
    engine.listen();
    return engine;
  }

  /** A JSON-RPC call of the panel. Throws with the error message. */
  call<T = unknown>(method: string, params?: object): T {
    const id = this.nextId++;
    const text = this.protocol.handle(JSON.stringify({ jsonrpc: "2.0", id, method, ...(params ? { params } : {}) }));
    const reply = JSON.parse(text ?? "{}") as { result?: T; error?: { message: string } };
    if (reply.error) throw new Error(reply.error.message);
    return reply.result as T;
  }

  status(): Status {
    return this.call("plc.getState");
  }

  tags(): TagInfo[] {
    return this.call<{ tags: TagInfo[] }>("tags.list").tags;
  }

  read(names?: string[]): Record<string, TagValue> {
    return this.call<{ values: Record<string, TagValue> }>("tags.read", names ? { names } : {}).values;
  }

  write(name: string, value: TagValue): void {
    this.call("tags.write", { values: { [name]: value } });
  }

  start(): void {
    this.call("plc.start");
  }

  stop(): void {
    this.call("plc.stop");
  }

  /**
   * Ticks the PLC every 10 ms. A worker keeps the beat, because browsers slow
   * down timers of windows in the background.
   */
  private startTicker(): void {
    let last = performance.now();
    const tick = () => {
      const now = performance.now();
      this.protocol.tick(now - last);
      last = now;
    };
    try {
      const url = URL.createObjectURL(new Blob(["setInterval(() => postMessage(0), 10);"], { type: "text/javascript" }));
      const worker = new Worker(url);
      worker.onmessage = tick;
      this.stopTicker = () => worker.terminate();
    } catch {
      const timer = setInterval(tick, 10);
      this.stopTicker = () => clearInterval(timer);
    }
  }

  private listen(): void {
    window.addEventListener("message", (e) => {
      if (!allowedOrigin(e.origin, location.origin) || !e.source) return;
      const source = e.source as Window;
      const origin = e.origin;
      this.bridge.receive(e.data, origin, source, {
        post: (m) => {
          try {
            source.postMessage(m, origin);
          } catch {
            // The client window is gone.
          }
        },
        gone: () => {
          try {
            return source.closed;
          } catch {
            return true;
          }
        },
      });
    });
    setInterval(() => this.bridge.check(), 1000);
    window.addEventListener("pagehide", () => this.bridge.drop("PLCloudSim was closed"));
    // Tell the page that opened this window that it can connect now.
    try {
      window.opener?.postMessage({ plcloudsim: "ready" }, "*");
    } catch {
      // No opener or a different one.
    }
  }

  dispose(): void {
    this.stopTicker();
  }
}
