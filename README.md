<div align="center">

# 🧪 PLCloudSim

### Software PLC simulator for PLCloud — run and test your PLC programs without real hardware.

[![License: AGPL v3](https://img.shields.io/badge/License-AGPL_v3-blue.svg)](LICENSE)
[![Status](https://img.shields.io/badge/status-early%20development-orange.svg)](#-roadmap)
[![Rust](https://img.shields.io/badge/built%20with-Rust-dea584.svg?logo=rust)](https://www.rust-lang.org/)
[![WebAssembly](https://img.shields.io/badge/target-WebAssembly-654ff0.svg?logo=webassembly)](https://webassembly.org/)
[![PRs Welcome](https://img.shields.io/badge/PRs-welcome-brightgreen.svg)](#-contributing)
[![Made in Türkiye](https://img.shields.io/badge/Made%20in-T%C3%BCrkiye-red.svg)](#)

**[🇬🇧 English](#-english)** · **[🇹🇷 Türkçe](#-türkçe)**

</div>

---

## 🇬🇧 English

### 💡 What is PLCloudSim?

PLCloudSim is an open-source **virtual PLC** that executes IEC 61131-3 programs in a real scan cycle. It is the simulation engine behind [☁️ PLCloud](https://github.com/tunagirit/plcloud), but it is designed as a standalone project, so you can also use it on its own, for example to test PLC logic in your CI pipeline.

> ⚠️ **Status:** PLCloudSim is in early development. Nothing here is ready for production use yet. Star ⭐ the repo to follow along!

### 🔗 How it works with PLCloud

```
┌─────────────────┐   WebSocket / gRPC    ┌──────────────────┐
│    PLCloud      │ ◄──────────────────►  │   PLCloudSim     │
│ (editor, web)   │  • load program       │ (virtual PLC)    │
│                 │  • RUN / STOP         │ • scan cycle     │
│                 │  • read / write tags  │ • OBs & timers   │
│                 │  • live monitoring    │ • I/O image      │
└─────────────────┘                       └──────────────────┘
```

### ✨ Planned Features

- 🦀 **Written in Rust**: fast, safe and predictable timing
- 🌐 **Runs anywhere**: compiled to WebAssembly for the browser, or as a native server process
- 🔄 **Real scan cycle**: input image → program execution → output image
- ⏱️ **Timers & counters**: TON, TOF, TP, CTU, CTD and more
- 🧱 **Program organization**: cyclic, startup and time-interrupt tasks; function blocks with instance data
- 🏷️ **Tag access**: read, write and force variables at runtime
- 📡 **Open protocol**: a documented API so any client can connect
- 🧪 **Headless mode**: automated testing of PLC logic in CI

### 🗺️ Roadmap

- [x] 🏗️ Rust workspace & project structure
- [x] 📡 PLCloud ↔ PLCloudSim [protocol specification](docs/protocol.md) (draft)
- [x] 📝 [Structured Text](docs/structured-text.md) compiler with type checking and precise error messages
- [x] 🔁 CASE, FOR, WHILE, REPEAT, EXIT, CONTINUE, RETURN
- [x] 🧱 FUNCTION, FUNCTION_BLOCK, instances, global variables, constants, RETAIN
- [x] 🧠 All elementary types (BYTE…LWORD, SINT…ULINT, LREAL, TIME, STRING), arrays, STRUCT, enumerations
- [x] ⏱️ Standard library: TON, TOF, TP, CTU, CTD, CTUD, R_TRIG, F_TRIG, SR, RS, math, string and bit functions
- [x] 🏭 Siemens SCL syntax: `#local`, `"quoted"` names, `REGION`, `BEGIN`
- [x] 💥 FAULT state for run-time errors (array bounds, watchdog, endless recursion)
- [ ] 🔗 VAR_IN_OUT, pointers/references, DATE / TIME_OF_DAY
- [x] 🔌 WebSocket server for PLCloud: JSON-RPC, live monitoring, forcing, several clients, origin check
- [x] 🌐 WebAssembly build for in-browser simulation, speaking the same protocol
- [x] 🧪 PLCloudSim app: the virtual PLC in its own window, with a CPU panel (RUN/STOP, input switches, output LEDs)
- [ ] 🔐 Authentication for shared servers
- [ ] 🧪 Headless test runner

### 🧪 Try it: the PLCloudSim app

Open **<https://tunagirit.github.io/plcloudsim/>**: PLCloudSim as an app of its own, in its own window. It shows the CPU with RUN/STOP, a switch for every input and an LED for every output. You don't open it by hand: press **⬇ Download** in [PLCloud](https://tunagirit.github.io/plcloud/) and PLCloud opens the PLCloudSim window and loads your program into it. See [docs/app.md](docs/app.md).

### 📦 Download

Ready-made builds of the server for Windows, macOS and Linux are on the [Releases](https://github.com/tunagirit/plcloudsim/releases) page. Unpack the archive and run `plcloudsim serve`, then pick *Simulator → PLCloudSim on this computer* in PLCloud. The web version of PLCloud uses the PLCloudSim app above instead; the PLCloud desktop app has PLCloudSim built in.

### 🚀 Getting Started

```
crates/
├── core/     🧠 Runtime core, platform independent
├── compiler/ 📝 Structured Text compiler
├── protocol/ 📡 PLCloud protocol (JSON-RPC), shared by server and wasm
├── server/   🖥️ Native app for Windows, macOS and Linux
└── wasm/     🌐 WebAssembly bindings for the browser
```

Requires [Rust](https://rustup.rs/) 1.88 or newer.

```bash
# Start the WebSocket server for PLCloud on ws://127.0.0.1:7461/v0
cargo run -p plcloudsim-server

# ...with a program loaded and running
cargo run -p plcloudsim-server -- serve examples/traffic_light.st --start

# Run a program in the console and print its tags
cargo run -p plcloudsim-server -- run examples/tank.st

# Only check a program for errors (handy in CI)
cargo run -p plcloudsim-server -- check examples/tank.st

# All options
cargo run -p plcloudsim-server -- --help

# Run all tests
cargo test --workspace

# Build for the browser
rustup target add wasm32-unknown-unknown
cargo build -p plcloudsim-wasm --target wasm32-unknown-unknown --release
```

### 🤝 Contributing

Contributions, ideas and feedback are very welcome! Feel free to open an [issue](../../issues) or submit a pull request.

### 📜 License

PLCloudSim is licensed under the [GNU Affero General Public License v3.0](LICENSE).
If you modify PLCloudSim and offer it to users over a network, you must make your modified source code available under the same license.

---

## 🇹🇷 Türkçe

### 💡 PLCloudSim nedir?

PLCloudSim, IEC 61131-3 programlarını gerçek bir tarama döngüsüyle çalıştıran açık kaynaklı bir **sanal PLC**'dir. [☁️ PLCloud](https://github.com/tunagirit/plcloud)'un simülasyon motorudur, ama bağımsız bir proje olarak tasarlanmıştır. Tek başına da kullanabilirsiniz, örneğin PLC mantığını CI sürecinizde test etmek için.

> ⚠️ **Durum:** PLCloudSim erken geliştirme aşamasındadır. Henüz üretim ortamında kullanıma hazır değildir. Gelişmeleri takip etmek için repoya yıldız ⭐ verin!

### 🔗 PLCloud ile nasıl çalışır?

```
┌─────────────────┐   WebSocket / gRPC    ┌──────────────────┐
│    PLCloud      │ ◄──────────────────►  │   PLCloudSim     │
│ (editör, web)   │  • programı yükle     │ (sanal PLC)      │
│                 │  • RUN / STOP         │ • tarama döngüsü │
│                 │  • tag oku / yaz      │ • OB ve timer    │
│                 │  • canlı izleme       │ • I/O görüntüsü  │
└─────────────────┘                       └──────────────────┘
```

### ✨ Planlanan Özellikler

- 🦀 **Rust ile yazılır**: Hızlı, güvenli ve öngörülebilir zamanlama
- 🌐 **Her yerde çalışır**: Tarayıcı için WebAssembly'ye derlenir ya da sunucuda yerel süreç olarak çalışır
- 🔄 **Gerçek tarama döngüsü**: Giriş görüntüsü → program yürütme → çıkış görüntüsü
- ⏱️ **Zamanlayıcı ve sayıcılar**: TON, TOF, TP, CTU, CTD ve dahası
- 🧱 **Program organizasyonu**: Döngüsel, başlangıç ve zaman kesmesi görevleri; instance verili fonksiyon blokları
- 🏷️ **Tag erişimi**: Çalışma anında değişken okuma, yazma ve zorlama
- 📡 **Açık protokol**: Belgelenmiş API sayesinde her istemci bağlanabilir
- 🧪 **Arayüzsüz mod**: PLC mantığının CI'da otomatik testi

### 🗺️ Yol Haritası

- [x] 🏗️ Rust workspace ve proje yapısı
- [x] 📡 PLCloud ↔ PLCloudSim [protokol tanımı](docs/protocol.md) (taslak)
- [x] 📝 Tip denetimli, net hata mesajları veren [Structured Text](docs/structured-text.md) derleyicisi
- [x] 🔁 CASE, FOR, WHILE, REPEAT, EXIT, CONTINUE, RETURN
- [x] 🧱 FUNCTION, FUNCTION_BLOCK, instance'lar, global değişkenler, sabitler, RETAIN
- [x] 🧠 Tüm temel tipler (BYTE…LWORD, SINT…ULINT, LREAL, TIME, STRING), diziler, STRUCT, enum'lar
- [x] ⏱️ Standart kütüphane: TON, TOF, TP, CTU, CTD, CTUD, R_TRIG, F_TRIG, SR, RS, matematik, metin ve bit fonksiyonları
- [x] 🏭 Siemens SCL sözdizimi: `#yerel`, `"tırnaklı"` isimler, `REGION`, `BEGIN`
- [x] 💥 Çalışma zamanı hataları için FAULT durumu (dizi sınırı, watchdog, sonsuz özyineleme)
- [ ] 🔗 VAR_IN_OUT, pointer/referanslar, DATE / TIME_OF_DAY
- [x] 🔌 PLCloud için WebSocket sunucusu: JSON-RPC, canlı izleme, force, birden çok istemci, origin denetimi
- [x] 🌐 Tarayıcıda simülasyon için aynı protokolü konuşan WebAssembly derlemesi
- [x] 🧪 PLCloudSim uygulaması: kendi penceresinde, CPU paneliyle (RUN/STOP, giriş anahtarları, çıkış LED'leri) sanal PLC
- [ ] 🔐 Paylaşılan sunucular için kimlik doğrulama
- [ ] 🧪 Arayüzsüz test çalıştırıcı

### 🧪 Deneyin: PLCloudSim uygulaması

**<https://tunagirit.github.io/plcloudsim/>** adresini açın: kendi penceresinde çalışan, ayrı bir uygulama olarak PLCloudSim. RUN/STOP'lu CPU'yu, her giriş için bir anahtarı ve her çıkış için bir LED'i gösterir. Elle açmanıza gerek yok: [PLCloud](https://tunagirit.github.io/plcloud/)'da **⬇ Yükle**'ye basın; PLCloud, PLCloudSim penceresini açar ve programınızı ona yükler. Ayrıntılar [docs/app.md](docs/app.md) dosyasında.

### 📦 İndirme

Windows, macOS ve Linux için hazır sunucu dosyaları [Releases](https://github.com/tunagirit/plcloudsim/releases) sayfasındadır. Arşivi açın, `plcloudsim serve` komutunu çalıştırın ve PLCloud'da *Simülatör → Bu bilgisayardaki PLCloudSim* seçin. PLCloud'un web sürümü bunun yerine yukarıdaki PLCloudSim uygulamasını kullanır; PLCloud masaüstü uygulamasında PLCloudSim yerleşiktir.

### 🚀 Başlarken

```
crates/
├── core/     🧠 Çalışma zamanı çekirdeği, platformdan bağımsız
├── compiler/ 📝 Structured Text derleyicisi
├── protocol/ 📡 PLCloud protokolü (JSON-RPC), sunucu ve wasm ortak kullanır
├── server/   🖥️ Windows, macOS ve Linux için yerel uygulama
└── wasm/     🌐 Tarayıcı için WebAssembly bağlantıları
```

[Rust](https://rustup.rs/) 1.88 veya üstü gerekir.

```bash
# PLCloud için WebSocket sunucusunu başlat: ws://127.0.0.1:7461/v0
cargo run -p plcloudsim-server

# ...bir program yükleyip RUN'a alarak
cargo run -p plcloudsim-server -- serve examples/traffic_light.st --start

# Bir programı konsolda çalıştırıp tag'lerini yazdır
cargo run -p plcloudsim-server -- run examples/tank.st

# Programı sadece hatalar için denetle (CI için kullanışlı)
cargo run -p plcloudsim-server -- check examples/tank.st

# Tüm seçenekler
cargo run -p plcloudsim-server -- --help

# Tüm testleri çalıştır
cargo test --workspace

# Tarayıcı için derle
rustup target add wasm32-unknown-unknown
cargo build -p plcloudsim-wasm --target wasm32-unknown-unknown --release
```

### 🤝 Katkıda Bulunma

Katkılarınızı, fikirlerinizi ve geri bildirimlerinizi bekliyoruz! Bir [issue](../../issues) açabilir veya pull request gönderebilirsiniz.

### 📜 Lisans

PLCloudSim, [GNU Affero Genel Kamu Lisansı v3.0](LICENSE) ile lisanslanmıştır.
PLCloudSim'i değiştirip ağ üzerinden kullanıcılara sunarsanız, değiştirdiğiniz kaynak kodu da aynı lisansla paylaşmanız gerekir.

---

<div align="center">

### ™️ Trademark Notice / Marka Bildirimi

<sub>SIMATIC, TIA Portal and PLCSIM are registered trademarks of Siemens AG. PLCloudSim is an independent project and is not affiliated with, endorsed by, or sponsored by Siemens AG. All other trademarks are the property of their respective owners.</sub>

<sub>SIMATIC, TIA Portal ve PLCSIM, Siemens AG'nin tescilli markalarıdır. PLCloudSim bağımsız bir projedir; Siemens AG ile bağlantılı değildir, Siemens AG tarafından onaylanmamış veya desteklenmemektedir. Diğer tüm markalar ilgili sahiplerine aittir.</sub>

<br>

**#PLC #PLCSimulator #SoftPLC #IEC61131 #Rust #WebAssembly #IndustrialAutomation #Industry40 #OpenSource #Simulation**

Made with ❤️ for automation engineers · Otomasyon mühendisleri için ❤️ ile yapıldı

</div>
