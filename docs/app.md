# 🧪 The PLCloudSim app

PLCloudSim is also an app of its own: a virtual PLC in its own window, separate from the PLCloud editor, like a simulator next to a programming tool.

- **Web:** <https://tunagirit.github.io/plcloudsim/>
- **Source:** [`app/`](../app) (Vite + React + TypeScript), running the [WebAssembly build](../crates/wasm) of PLCloudSim.

## Using it

1. Open PLCloud, write a program and press **⬇ Download**.
2. PLCloud opens the PLCloudSim window by itself (allow pop-ups if the browser asks), connects to it and loads the program. Keep the window open next to PLCloud.
3. PLCloudSim draws the CPU that PLCloud sent as a compact PLC. The output terminals are on top, with a label strip that shows the symbol names. The front has the SF/DIAG, RUN and STOP LEDs, and the **RUN / TERM / STOP** mode switch behind its door. It also has an LED for every input and output point, one row per byte. The input terminals are at the bottom, with an input simulator module of switches plugged into them. Analog channels are on an expansion module next to the CPU. RUN starts the program and STOP stops it. In TERM, the programming software chooses RUN or STOP.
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

## The desktop app (local bridge)

The desktop app (`app/src-tauri`, built with Tauri) runs the same web app in a native window. Engineering apps on the same computer connect to it at `ws://127.0.0.1:7462/bridge`: each WebSocket text frame carries one message of the window protocol above, as JSON (`connect`, `rpc`, `panel`, `disconnect`; answers `accepted`, `rpc`, `closed`). One more message, `{ "plcloudsim": "focus" }`, brings the window to the front. Only this computer can connect; browser pages only from PLCloud's origins. The PLCloud desktop app starts PLCloudSim when it isn't running and connects to it.

Build it with `npm run wasm`, then `npm run tauri build` in `app/` (needs the Tauri prerequisites).

---

## 🇹🇷 Türkçe Özet

PLCloudSim kendi penceresinde çalışan ayrı bir uygulamadır: <https://tunagirit.github.io/plcloudsim/>. PLCloud'da **⬇ Yükle**'ye bastığınızda PLCloud bu pencereyi kendisi açar (tarayıcı sorarsa açılır pencerelere izin verin), ona bağlanır ve programı yükler. PLCloudSim, PLCloud'un gönderdiği CPU'yu kompakt bir PLC olarak çizer. Çıkış klemensleri üstte, sembol adlarını gösteren bir etiket şeridiyle birlikte durur. Ön yüzde SF/DIAG, RUN ve STOP LED'leri ile kapağın arkasında **RUN / TERM / STOP** mod anahtarı vardır. Her giriş ve çıkış noktası için bir LED bulunur; her bayt kendi sırasındadır. Giriş klemensleri alttadır ve bunlara anahtarlı bir giriş simülatör modülü takılıdır. Analog kanallar CPU'nun yanındaki genişleme modülündedir. RUN programı başlatır, STOP durdurur. TERM konumunda RUN veya STOP'u programlama yazılımı seçer. Bir girişi açıp kapatmak için anahtarına tıklayın; PLCloud aynı PLC'yi görür. Pencere arka plandayken de PLC çalışmaya devam eder; pencereyi kapatmak PLC'yi kapatır.
