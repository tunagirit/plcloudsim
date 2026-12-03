# 🧪 The PLCloudSim app

PLCloudSim is also an app of its own: a virtual PLC in its own window, separate from the PLCloud editor, like a simulator next to a programming tool.

- **Web:** <https://tunagirit.github.io/plcloudsim/>
- **Source:** [`app/`](../app) (Vite + React + TypeScript), running the [WebAssembly build](../crates/wasm) of PLCloudSim.

## Using it

1. Open PLCloud, write a program and press **⬇ Download**.
2. PLCloud opens the PLCloudSim window by itself (allow pop-ups if the browser asks), connects to it and loads the program. Keep the window open next to PLCloud.
3. PLCloudSim shows the CPU that PLCloud sent: SF/RUN/STOP LEDs, the **RUN / STOP** switch, an LED for every output, a switch for every input and sliders for analog channels, with the symbol names under them.
4. Click an input switch to turn it on or off. PLCloud sees the same PLC: its status chart and program status show the values, and RUN/STOP in either window switches the CPU.

Without a panel (another client, or a program with no I/O description) the window lists the program's variables instead; BOOL variables can be toggled.

The PLC keeps running while the window is in the background: a worker keeps the 10 ms beat, so browsers don't slow the scan cycle down. Closing the window ends the PLC; PLCloud notices and shows *Not connected*.

## Developing

```bash
cd app
npm install
npm run wasm   # builds crates/wasm into app/src/pkg (needs wasm-bindgen-cli)
npm run dev    # http://localhost:5174
npm test
```

PLCloud's dev server (`npm run dev` in PLCloud, port 5173) opens `http://localhost:5174/` in development; set `VITE_PLCLOUDSIM_URL` to use another address.

## The window protocol

A client page opens PLCloudSim with `window.open(url, "plcloudsim")` and talks to it with `window.postMessage`. Every message is an object with a `plcloudsim` field. The JSON-RPC text inside `rpc` messages is the [PLCloudSim protocol](protocol.md), exactly as over WebSocket.

| From | Message | Meaning |
|---|---|---|
| PLCloudSim | `{ plcloudsim: "ready" }` | Sent to `window.opener` once loaded: connect now. |
| client | `{ plcloudsim: "connect", client: "PLCloud" }` | Asks for a session. Repeat it until accepted (the window may still be loading). |
| PLCloudSim | `{ plcloudsim: "accepted", server }` | The session is open; start with `session.hello`. |
| both | `{ plcloudsim: "rpc", text }` | A JSON-RPC request, response or notification. |
| client | `{ plcloudsim: "panel", panel }` | The CPU to show (below), or `null`. |
| client | `{ plcloudsim: "disconnect" }` | Ends the session. |
| PLCloudSim | `{ plcloudsim: "closed", reason }` | The session ended: another client connected, or the window closes. |

One client is served at a time; a new `connect` replaces the previous client. Messages are only accepted from PLCloud's site (`https://tunagirit.github.io`), the desktop app (`tauri://localhost`) and `localhost`, and PLCloudSim answers only to the origin of the client.

The panel:

```json
{
  "title": "CPU 224 DC/DC/DC",
  "family": "S7-200",
  "analogMax": 32000,
  "channels": [
    { "kind": "di", "label": "I0.0", "tag": "_ldI0_0", "symbol": "Start" },
    { "kind": "dq", "label": "Q0.0", "tag": "_ldQ0_0", "symbol": "Motor" },
    { "kind": "ai", "label": "AIW0", "tag": "_ldAIW0" }
  ]
}
```

`kind` is `di`, `dq` (digital input, output), `ai` or `aq` (analog input, output); `tag` is the variable of the loaded program that holds the value. Inputs are written with `tags.write`.

---

## 🇹🇷 Türkçe Özet

PLCloudSim kendi penceresinde çalışan ayrı bir uygulamadır: <https://tunagirit.github.io/plcloudsim/>. PLCloud'da **⬇ Yükle**'ye bastığınızda PLCloud bu pencereyi kendisi açar (tarayıcı sorarsa açılır pencerelere izin verin), ona bağlanır ve programı yükler. PLCloudSim, PLCloud'un gönderdiği CPU'yu gösterir: SF/RUN/STOP LED'leri, **RUN / STOP** anahtarı, her çıkış için bir LED, her giriş için bir anahtar ve analog kanallar için sürgüler. Bir girişi açıp kapatmak için anahtarına tıklayın; PLCloud aynı PLC'yi görür. Pencere arka plandayken de PLC çalışmaya devam eder; pencereyi kapatmak PLC'yi kapatır.
