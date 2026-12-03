# 📡 PLCloudSim Protocol

> **Version:** 0.1 (draft) · **Status:** Unstable. Breaking changes are expected until 1.0.

This document defines how a client (such as [PLCloud](https://github.com/tunagirit/plcloud)) talks to a PLCloudSim instance. It is the contract between the two repositories: both sides implement exactly what is written here, and any change starts with a change to this file.

> 🇹🇷 **Türkçe özet:** Bu belge, PLCloud'un PLCloudSim ile nasıl konuştuğunu tanımlar. Mesajlar JSON-RPC 2.0 formatındadır. Masaüstünde WebSocket üzerinden, tarayıcıda ise doğrudan WebAssembly fonksiyon çağrısıyla aynı mesajlar gönderilir. İstemci; PLC'yi başlatıp durdurabilir, program yükleyebilir, tag okuyup yazabilir, zorlayabilir (force) ve değişkenleri canlı izlemek için abone olabilir. [Türkçe ayrıntılar aşağıda.](#-türkçe-özet)

---

## 1. Overview

| Aspect | Choice |
|---|---|
| Message format | [JSON-RPC 2.0](https://www.jsonrpc.org/specification), UTF-8 JSON |
| Native transport | WebSocket, one JSON message per text frame |
| Browser transport | Direct call into the WebAssembly module, same JSON messages |
| Default endpoint | `ws://127.0.0.1:7461/v0` |
| Time units | Milliseconds, as JSON numbers |

### Why one protocol for both transports?

PLCloud should not care whether the simulator runs in a browser tab or as a native process on the user's computer. Both transports carry the **same messages**, so the client code is written once:

```
            ┌──────────────── same JSON-RPC messages ────────────────┐
            │                                                        │
┌───────────┴───┐  WebSocket   ┌──────────────────┐                  │
│               │ ───────────► │ plcloudsim       │  native process  │
│   PLCloud     │              │ (server crate)   │                  │
│   (client)    │              └──────────────────┘                  │
│               │  function    ┌──────────────────┐                  │
│               │ ───────────► │ plcloudsim-wasm  │  in the browser  │
└───────────────┘    call      └──────────────────┘ ─────────────────┘
```

In WebAssembly, the module exposes:

```js
sim.handle(requestJson)          // → responseJson (or null for notifications)
sim.onMessage((json) => { ... }) // server-initiated events (Section 6)
```

---

## 2. Message types

All messages follow JSON-RPC 2.0.

**Request** (client → simulator), expects a response:

```json
{ "jsonrpc": "2.0", "id": 1, "method": "plc.start" }
```

**Response** (simulator → client), with either `result` or `error`:

```json
{ "jsonrpc": "2.0", "id": 1, "result": { "state": "RUN" } }
```

```json
{ "jsonrpc": "2.0", "id": 1, "error": { "code": -32003, "message": "No program loaded" } }
```

**Notification** (simulator → client), has no `id` and gets no reply. Used for events such as live monitoring (Section 6).

```json
{ "jsonrpc": "2.0", "method": "plc.stateChanged", "params": { "state": "STOP" } }
```

Batch requests (JSON arrays) are not supported and fail with `-32600`.

Requests may be sent without waiting for earlier responses. The simulator processes requests from one connection **in order** and always between two scans, never in the middle of one.

---

## 3. Data encoding

### 3.1 Values

Every tag value carries its IEC 61131-3 type, so the client never has to guess:

```json
{ "type": "BOOL",   "value": true }
{ "type": "INT",    "value": -120 }
{ "type": "REAL",   "value": 3.14 }
{ "type": "LINT",   "value": "9000000000" }
{ "type": "TIME",   "value": 1500 }
{ "type": "STRING", "value": "Hello" }
```

| Type | JSON `value` | Range |
|---|---|---|
| `BOOL` | boolean | `true` / `false` |
| `SINT`, `INT`, `DINT` | integer number | 8, 16, 32 bit signed |
| `USINT`, `UINT`, `UDINT` | integer number | 8, 16, 32 bit unsigned |
| `BYTE`, `WORD`, `DWORD` | integer number | 8, 16, 32 bit |
| `LINT`, `ULINT`, `LWORD` | decimal **string** | 64 bit (JSON numbers lose precision above 2⁵³) |
| `REAL` | number | IEEE 754 single precision |
| `LREAL` | number | IEEE 754 double precision |
| `TIME` | integer number | milliseconds, may be negative |
| `STRING` | string | up to the declared length (default 254 characters) |

Enumerations are sent as `DINT` holding the value's number. Arrays, structures and function block instances are not sent as one value; each element is its own tag (see 3.2).

### 3.2 Tag names

Every elementary variable is a tag. Tag names are case-sensitive strings and use the declared spelling:

| Variable | Tag names |
|---|---|
| `Motor_On : BOOL` | `Motor_On` |
| `Buffer : ARRAY[1..3] OF INT` | `Buffer[1]`, `Buffer[2]`, `Buffer[3]` |
| `Grid : ARRAY[1..2, 1..2] OF INT` | `Grid[1,1]`, `Grid[1,2]`, ... |
| `Motor : MotorData` (a `STRUCT`) | `Motor.Speed`, `Motor.Running`, ... |
| `T1 : TON` | `T1.IN`, `T1.PT`, `T1.Q`, `T1.ET`, and its internal variables |

### 3.3 PLC state

`"STOP"`, `"RUN"` or `"FAULT"`. The PLC goes to FAULT when the program hits a run-time error (array index out of bounds, a loop that runs more than 1 000 000 iterations in one scan, call depth above 256). `plc.getState` then also returns `"fault": "<message>"`. `plc.start` clears the fault and restarts the program.

---

## 4. Session

### `session.hello`

**Must be the first request** on every connection. Negotiates the protocol version.

```json
→ { "jsonrpc": "2.0", "id": 1, "method": "session.hello",
    "params": { "protocolVersion": "0.1", "client": "PLCloud 0.1.0" } }

← { "jsonrpc": "2.0", "id": 1, "result": {
      "protocolVersion": "0.1",
      "server": "PLCloudSim 0.1.0",
      "capabilities": { "programFormats": ["st"], "force": true, "monitor": true } } }
```

Versioning rules:
- Versions are `MAJOR.MINOR`. While `MAJOR` is `0`, a different `MINOR` is also incompatible.
- If the versions are incompatible, the simulator answers with error `-32004` and closes the connection.
- Any other request before a successful `session.hello` fails with `-32000`.

---

## 5. Methods

### 5.1 PLC control

#### `plc.getState`

```json
→ { "jsonrpc": "2.0", "id": 2, "method": "plc.getState" }
← { "jsonrpc": "2.0", "id": 2, "result": { "state": "RUN", "scanCount": 1520, "uptimeMs": 15200, "program": "Main" } }
```

`program` is present once a program is loaded, `fault` (the error message) while in FAULT.

#### `plc.start`

Switches to RUN and runs the startup routine once, which sets all variables to their initial values (`RETAIN` variables keep theirs after the first start). Values written with `tags.write` while the PLC was not in RUN are applied again after the startup routine, so inputs can be prepared in STOP. Also leaves FAULT. Does nothing if already in RUN.

```json
→ { "jsonrpc": "2.0", "id": 3, "method": "plc.start" }
← { "jsonrpc": "2.0", "id": 3, "result": { "state": "RUN" } }
```

Fails with `-32003` if no program is loaded.

#### `plc.stop`

Switches to STOP. Tag values are kept.

```json
→ { "jsonrpc": "2.0", "id": 4, "method": "plc.stop" }
← { "jsonrpc": "2.0", "id": 4, "result": { "state": "STOP" } }
```

### 5.2 Program

#### `program.load`

Loads a program, like a download to a real PLC. The PLC is put into STOP first, and all forces are removed.

```json
→ { "jsonrpc": "2.0", "id": 5, "method": "program.load",
    "params": { "format": "st", "name": "Main", "source": "PROGRAM Main ... END_PROGRAM" } }
← { "jsonrpc": "2.0", "id": 5, "result": { "state": "STOP", "tags": 12 } }
```

- `format`: one of the `programFormats` from `session.hello`. Version 0.1 defines one format:
  - `"st"`: Structured Text source code. PLCloudSim compiles it itself; see [structured-text.md](structured-text.md) for the supported subset.
- `name` is optional and defaults to the name of the `PROGRAM`.
- After loading, `tags.list` already shows every variable with its initial value.
- On a compile or validation error, fails with `-32005` and lists the problems in `error.data`:

```json
{ "code": -32005, "message": "Program has errors",
  "data": { "diagnostics": [ { "line": 4, "column": 9, "message": "Unknown variable 'Motr_On'" } ] } }
```

### 5.3 Tags

#### `tags.list`

```json
→ { "jsonrpc": "2.0", "id": 6, "method": "tags.list" }
← { "jsonrpc": "2.0", "id": 6, "result": { "tags": [
      { "name": "Lamp", "type": "BOOL", "forced": false },
      { "name": "Speed", "type": "REAL", "forced": true } ] } }
```

#### `tags.read`

```json
→ { "jsonrpc": "2.0", "id": 7, "method": "tags.read", "params": { "names": ["Lamp", "Speed"] } }
← { "jsonrpc": "2.0", "id": 7, "result": { "values": {
      "Lamp":  { "type": "BOOL", "value": true },
      "Speed": { "type": "REAL", "value": 12.5 } } } }
```

Without `names`, all tags are returned. Fails with `-32001` if any name is unknown (`error.data.names` lists them). Values are read between scans, so all values in one response belong to the **same scan**.

#### `tags.write`

Writes values once, before the next scan. The program may overwrite them afterwards. Use this to simulate inputs or set parameters.

```json
→ { "jsonrpc": "2.0", "id": 8, "method": "tags.write",
    "params": { "values": { "Start_Button": { "type": "BOOL", "value": true } } } }
← { "jsonrpc": "2.0", "id": 8, "result": {} }
```

- The `type` must match the tag's type, otherwise `-32002`.
- Writing an unknown name **creates** the tag. (This keeps early testing simple and may become an error once programs declare their variables.)
- Writes are atomic: if one value fails, none are written.

#### `tags.force` / `tags.unforce`

A forced tag keeps its value **on every scan**, regardless of what the program writes, until it is unforced. Same as forcing on a real PLC.

```json
→ { "jsonrpc": "2.0", "id": 9, "method": "tags.force",
    "params": { "values": { "Speed": { "type": "REAL", "value": 0.0 } } } }
← { "jsonrpc": "2.0", "id": 9, "result": {} }

→ { "jsonrpc": "2.0", "id": 10, "method": "tags.unforce", "params": { "names": ["Speed"] } }
← { "jsonrpc": "2.0", "id": 10, "result": {} }
```

`tags.unforce` with no `names` removes all forces.

---

## 6. Live monitoring

#### `monitor.subscribe`

Asks the simulator to push tag values regularly.

```json
→ { "jsonrpc": "2.0", "id": 11, "method": "monitor.subscribe",
    "params": { "names": ["Lamp", "Speed"], "intervalMs": 100 } }
← { "jsonrpc": "2.0", "id": 11, "result": { "subscriptionId": "s1", "intervalMs": 100 } }
```

- `names`: the tags to watch. Without `names`, all tags are watched. Unknown names fail with `-32001`.
- `intervalMs`: the minimum time between updates. The simulator may send updates less often but never more often. Default `100`, smaller values are raised to `10`. The response contains the interval actually used.
- An update is only sent if at least one value changed since the previous update.

The simulator then sends notifications:

```json
← { "jsonrpc": "2.0", "method": "monitor.update", "params": {
      "subscriptionId": "s1", "scanCount": 1530, "uptimeMs": 15300,
      "values": { "Lamp": { "type": "BOOL", "value": false } } } }
```

`values` contains **only the tags that changed**. The first update after subscribing contains all watched tags.

#### `monitor.unsubscribe`

```json
→ { "jsonrpc": "2.0", "id": 12, "method": "monitor.unsubscribe", "params": { "subscriptionId": "s1" } }
← { "jsonrpc": "2.0", "id": 12, "result": {} }
```

Subscriptions end automatically when the connection closes.

### Other notifications

| Method | When | `params` |
|---|---|---|
| `plc.stateChanged` | The PLC goes to RUN, STOP or FAULT, for any reason or from any client | `{ "state": "FAULT", "fault": "array index 5 is out of bounds 0..4" }` |

---

## 7. Errors

Standard JSON-RPC codes:

| Code | Meaning |
|---|---|
| `-32700` | Parse error: invalid JSON |
| `-32600` | Invalid request |
| `-32601` | Method not found |
| `-32602` | Invalid params |
| `-32603` | Internal error |

PLCloudSim codes:

| Code | Name | Meaning |
|---|---|---|
| `-32000` | `NotInitialized` | Request sent before `session.hello` |
| `-32001` | `UnknownTag` | A tag name does not exist. `data.names` lists them |
| `-32002` | `TypeMismatch` | The given type does not match the tag's type |
| `-32003` | `InvalidState` | Not possible in the current state (e.g. `plc.start` with no program) |
| `-32004` | `UnsupportedVersion` | Protocol versions are incompatible |
| `-32005` | `ProgramError` | The program could not be loaded. `data.diagnostics` lists the problems |

---

## 8. Security

- The native server listens on **`127.0.0.1` only** by default. Listening on other interfaces must be enabled explicitly.
- The server checks the WebSocket `Origin` header, so that a random website open in the user's browser cannot connect to the local simulator. Accepted without configuration: no `Origin` header (clients that are not browsers), `http(s)://localhost`, `http(s)://127.0.0.1`, `http(s)://[::1]` on any port, and the Tauri desktop app (`tauri://localhost`, `http(s)://tauri.localhost`). Other origins are rejected with HTTP 403 unless allowed with `--allow-origin <origin>`.
- Connections to any other path than `/v0` are rejected with HTTP 404.
- Authentication (a token in `session.hello`) is planned for when the simulator can run on a shared server.

---

## 9. Open questions

- ~~**Where does compilation happen?**~~ **Decided:** PLCloudSim compiles source code itself. One compiler, written once in Rust, is used by the simulator and (through WebAssembly) by the editor for live error checking.
- **Multiple clients:** Several editors connected to the same simulator: who may write, and how are conflicts handled?
- **Binary encoding:** JSON may become a bottleneck for large monitoring sets. A binary option (e.g. MessagePack) can be negotiated in `session.hello` later.
- **Scan timing control:** Methods to change cycle time, pause, or run single scans step by step for debugging.

---

## 🇹🇷 Türkçe Özet

- **Format:** Tüm mesajlar [JSON-RPC 2.0](https://www.jsonrpc.org/specification) standardındadır. İstek (`id` içerir, cevap bekler), cevap (`result` veya `error`) ve bildirim (`id` yoktur, simülatörden gelir) olmak üzere üç tür mesaj vardır.
- **Taşıma:** Masaüstünde WebSocket (`ws://127.0.0.1:7461/v0`), tarayıcıda doğrudan WebAssembly fonksiyon çağrısı kullanılır. İkisinde de mesajlar aynıdır, yani PLCloud'un istemci kodu bir kez yazılır.
- **Oturum:** Her bağlantıda ilk istek `session.hello` olmalıdır. Bu istek protokol sürümünü ve simülatörün yeteneklerini belirler.
- **PLC kontrolü:** `plc.getState`, `plc.start`, `plc.stop`
- **Program:** `program.load` programı yükler (gerçek PLC'ye download gibi). PLC önce STOP'a alınır. Hatalar satır ve sütun bilgisiyle döner.
- **Tag'ler:** `tags.list`, `tags.read`, `tags.write` (tek seferlik yazma, program sonra üzerine yazabilir), `tags.force` / `tags.unforce` (zorlama: kaldırılana kadar her taramada değer sabit kalır)
- **Canlı izleme:** `monitor.subscribe` ile abone olunur. Simülatör belirtilen aralıkla sadece **değişen** değerleri `monitor.update` bildirimiyle gönderir.
- **Değerler:** Her değer tipiyle birlikte gönderilir, örneğin `{ "type": "BOOL", "value": true }`. 64 bitlik tipler (`LINT`, `ULINT`, `LWORD`) hassasiyet kaybı olmasın diye metin olarak, `TIME` milisaniye olarak gönderilir. Diziler, yapılar ve FB instance'larının her elemanı ayrı bir tag'dir: `Buffer[3]`, `Motor.Speed`, `T1.ET`.
- **PLC durumu:** `STOP`, `RUN` veya `FAULT`. Program çalışırken hata olursa (dizi sınırı aşımı, bir taramada 1 000 000'dan fazla döngü, çok derin çağrı) PLC `FAULT` durumuna geçer ve hata mesajı da gönderilir. `plc.start` hatayı temizler.
- **Güvenlik:** Simülatör varsayılan olarak sadece kendi bilgisayardan (`127.0.0.1`) bağlantı kabul eder ve `Origin` başlığını kontrol eder. Böylece tarayıcıda açık başka bir site simülatöre bağlanamaz. `localhost` sayfaları ve Tauri masaüstü uygulaması her zaman kabul edilir; başka bir adres için `--allow-origin <adres>` kullanılır.
- **STOP'ta yazma:** PLC STOP'tayken `tags.write` ile yazılan değerler `plc.start` sonrasında tekrar uygulanır, böylece girişler önceden hazırlanabilir.
- **Derleme:** PLCloudSim yapar. `program.load` şu an `"st"` (Structured Text kaynak kodu) formatını kabul eder.
- **Açık sorular:** Çoklu istemci desteği, ikili (binary) kodlama ve adım adım tarama kontrolü henüz kararlaştırılmadı.
