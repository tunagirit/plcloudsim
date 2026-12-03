import { describe, expect, it } from "vitest";
import { Bridge, type Hub, type Panel, type SimMessage, allowedOrigin, validPanel } from "./bridge";

function setup() {
  const log: string[] = [];
  let next = 1;
  const hub: Hub = {
    connect: () => next++,
    disconnect: (n) => void log.push(`disconnect ${n}`),
    handleFrom: (n, text) => `${n}:${text}`,
  };
  const clients: (ClientInfoLike | null)[] = [];
  const panels: (Panel | null)[] = [];
  const bridge = new Bridge(hub, "PLCloudSim test", { onClient: (c) => clients.push(c), onPanel: (p) => panels.push(p) });
  const peer = () => {
    const got: SimMessage[] = [];
    let closed = false;
    return { got, close: () => (closed = true), peer: { post: (m: SimMessage) => void got.push(m), gone: () => closed } };
  };
  return { bridge, log, clients, panels, peer };
}
type ClientInfoLike = { origin: string; name: string };

describe("bridge", () => {
  it("accepts a client and forwards JSON-RPC", () => {
    const { bridge, peer, clients } = setup();
    const a = peer();
    bridge.receive({ plcloudsim: "connect", client: "PLCloud" }, "https://x", "A", a.peer);
    expect(a.got[0]).toEqual({ plcloudsim: "accepted", server: "PLCloudSim test" });
    expect(clients.at(-1)).toEqual({ origin: "https://x", name: "PLCloud" });
    bridge.receive({ plcloudsim: "rpc", text: "hi" }, "https://x", "A", a.peer);
    expect(a.got[1]).toEqual({ plcloudsim: "rpc", text: "1:hi" });
    bridge.notify("update", 1);
    bridge.notify("other", 0);
    expect(a.got.slice(2)).toEqual([{ plcloudsim: "rpc", text: "update" }]);
  });

  it("replaces the client and ignores the old one", () => {
    const { bridge, peer, log } = setup();
    const a = peer();
    const b = peer();
    bridge.receive({ plcloudsim: "connect" }, "o", "A", a.peer);
    bridge.receive({ plcloudsim: "connect" }, "o", "B", b.peer);
    expect(a.got.at(-1)).toEqual({ plcloudsim: "closed", reason: "another client connected" });
    expect(log).toEqual(["disconnect 1"]);
    bridge.receive({ plcloudsim: "rpc", text: "x" }, "o", "A", a.peer);
    expect(a.got.length).toBe(2);
    bridge.receive({ plcloudsim: "rpc", text: "x" }, "o", "B", b.peer);
    expect(b.got.at(-1)).toEqual({ plcloudsim: "rpc", text: "2:x" });
  });

  it("reconnecting from the same window starts a new session quietly", () => {
    const { bridge, peer, log } = setup();
    const a = peer();
    bridge.receive({ plcloudsim: "connect" }, "o", "A", a.peer);
    bridge.receive({ plcloudsim: "connect" }, "o", "A", a.peer);
    expect(log).toEqual(["disconnect 1"]);
    expect(a.got.filter((m) => m.plcloudsim === "closed")).toEqual([]);
  });

  it("drops a client whose window is gone", () => {
    const { bridge, peer, clients } = setup();
    const a = peer();
    bridge.receive({ plcloudsim: "connect" }, "o", "A", a.peer);
    a.close();
    bridge.check();
    expect(bridge.client).toBeNull();
    expect(clients.at(-1)).toBeNull();
  });

  it("checks panels", () => {
    const { bridge, peer, panels } = setup();
    const a = peer();
    bridge.receive({ plcloudsim: "connect" }, "o", "A", a.peer);
    bridge.receive(
      {
        plcloudsim: "panel",
        panel: { title: "CPU 222", channels: [{ kind: "di", label: "I0.0", tag: "_ldI0_0", symbol: "Start" }, { kind: "zz", label: "x", tag: "y" }] },
      },
      "o",
      "A",
      a.peer,
    );
    expect(panels.at(-1)).toEqual({ title: "CPU 222", analogMax: 32000, channels: [{ kind: "di", label: "I0.0", tag: "_ldI0_0", symbol: "Start" }] });
    expect(validPanel({ channels: [] })).toBeNull();
  });

  it("allows only known origins", () => {
    const own = "https://tunagirit.github.io";
    expect(allowedOrigin("https://tunagirit.github.io", own)).toBe(true);
    expect(allowedOrigin("http://localhost:5173", own)).toBe(true);
    expect(allowedOrigin("tauri://localhost", own)).toBe(true);
    expect(allowedOrigin("https://evil.example", own)).toBe(false);
    expect(allowedOrigin("http://localhost.evil.example", own)).toBe(false);
  });
});
