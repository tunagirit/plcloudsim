<p align="center">
  <img src="docs/afis.png" alt="Renstek PLCloudSim">
</p>

<p align="center">
  <a href="https://tunagirit.github.io/plcloudsim/"><img src="https://img.shields.io/badge/▶_Open_in_your_browser-F26B1F?style=for-the-badge" alt="▶ Open in your browser"></a>
  &nbsp;
  <a href="https://github.com/tunagirit/plcloudsim/releases/latest"><img src="https://img.shields.io/badge/⬇_Download-111827?style=for-the-badge" alt="⬇ Download"></a>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white" alt="Rust">
  <img src="https://img.shields.io/badge/WebAssembly-654FF0?style=for-the-badge&logo=webassembly&logoColor=white" alt="WebAssembly">
  <img src="https://img.shields.io/badge/TypeScript-3178C6?style=for-the-badge&logo=typescript&logoColor=white" alt="TypeScript">
  <img src="https://img.shields.io/badge/React-20232A?style=for-the-badge&logo=react&logoColor=61DAFB" alt="React">
  <img src="https://img.shields.io/badge/Tauri-24C8DB?style=for-the-badge&logo=tauri&logoColor=white" alt="Tauri">
</p>

<p align="center">
  <a href="https://github.com/tunagirit/plcloudsim/releases/latest"><img src="https://img.shields.io/github/v/release/tunagirit/plcloudsim?label=version&color=F26B1F" alt="Latest version"></a>
  <img src="https://img.shields.io/badge/Windows_%7C_macOS_%7C_Linux_%7C_Web-455a64" alt="Windows | macOS | Linux | Web">
  <img src="https://img.shields.io/badge/license-All%20rights%20reserved-b71c1c" alt="All rights reserved">
</p>

<p align="center"><a href="#english">English</a> · <a href="#türkçe">Türkçe</a></p>

<p align="center">
  <img src="docs/device.png" width="49%" alt="Virtual S7-200 CPU">
  <img src="docs/instances.png" width="49%" alt="Instances">
</p>

---

<a id="english"></a>

## 🇬🇧 English

### 💡 What is PLCloudSim?

PLCloudSim is a **virtual PLC**: it runs PLC programs in a real scan cycle (read inputs → run the program → write outputs). It is the simulator behind [PLCloud](https://github.com/tunagirit/plcloud). The engine is written in **Rust** and runs in the browser as WebAssembly or natively as a server.

PLCloudSim is a **Renstek** product, designed and developed by Renstek alone.

### ✨ What it does today

- 🦀 **Rust engine:** an IEC 61131-3 Structured Text compiler and a virtual PLC with a real scan cycle
- ⏱️ **Standard library:** timers, counters, edge detection, math, string and bit functions
- 🏭 **S7-200 memory:** I, Q, M, V, SM, T, C and analog areas
- 🪟 **Its own window:** instances, communication with PLCloud, the CPU with RUN/STOP, input switches and output LEDs, and the program's variables
- 🌐 **Runs anywhere:** in the browser (WebAssembly) or as a native server for Windows, macOS and Linux

### 📦 Try it

- **Web:** <https://tunagirit.github.io/plcloudsim/>. You don't open it by hand: press **⬇ Download** in [PLCloud](https://tunagirit.github.io/plcloud/) and PLCloud opens the PLCloudSim window and loads your program.
- **Desktop app:** installers for Windows, macOS and Linux on the [Releases](https://github.com/tunagirit/plcloudsim/releases) page. The PLCloud desktop app starts it and connects to it on your computer.
- **Server:** command-line builds for Windows, macOS and Linux on the same page.

### 🗺️ Roadmap

- [x] 📝 Structured Text compiler with precise error messages
- [x] 🔁 Virtual PLC: scan cycle, RUN / STOP, FAULT state
- [x] ⏱️ Timers, counters and the standard library
- [x] 🏭 S7-200 memory areas
- [x] 🌐 WebAssembly build and window bridge to PLCloud
- [x] 🪟 PLCloudSim app: instances, device view, variables
- [x] 💡 Live values for the power flow in PLCloud
- [x] 🖥️ Desktop app for Windows, macOS and Linux, connected to the PLCloud desktop app
- [ ] 🧮 More instances side by side
- [ ] 📈 Trend: values over time
- [ ] 🕒 Virtual time: faster or slower than real time
- [ ] 🔌 Network access for other clients

---

<a id="türkçe"></a>

## 🇹🇷 Türkçe

### 💡 PLCloudSim nedir?

PLCloudSim bir **sanal PLC**'dir: PLC programlarını gerçek bir tarama döngüsüyle çalıştırır (girişleri oku → programı çalıştır → çıkışları yaz). [PLCloud](https://github.com/tunagirit/plcloud)'un simülatörüdür. Motoru **Rust** ile yazıldı; tarayıcıda WebAssembly olarak ya da sunucu olarak yerel çalışır.

PLCloudSim bir **Renstek** ürünüdür; tasarımı ve geliştirmesi yalnızca Renstek tarafından yapılır.

### ✨ Bugün neler yapıyor?

- 🦀 **Rust motoru:** IEC 61131-3 Structured Text derleyicisi ve gerçek tarama döngülü sanal PLC
- ⏱️ **Standart kütüphane:** zamanlayıcılar, sayıcılar, kenar algılama, matematik, metin ve bit fonksiyonları
- 🏭 **S7-200 belleği:** I, Q, M, V, SM, T, C ve analog alanlar
- 🪟 **Kendi penceresi:** örnekler, PLCloud ile iletişim, RUN/STOP'lu CPU, giriş anahtarları, çıkış LED'leri ve programın değişkenleri
- 🌐 **Her yerde çalışır:** tarayıcıda (WebAssembly) ya da Windows, macOS ve Linux'ta yerel sunucu olarak

### 📦 Deneyin

- **Web:** <https://tunagirit.github.io/plcloudsim/>. Elle açmanız gerekmez: [PLCloud](https://tunagirit.github.io/plcloud/)'da **⬇ Cihaza yükle**'ye basınca PLCloud, PLCloudSim penceresini açar ve programınızı yükler.
- **Masaüstü uygulaması:** Windows, macOS ve Linux kurulum dosyaları [Releases](https://github.com/tunagirit/plcloudsim/releases) sayfasında. PLCloud masaüstü uygulaması onu açar ve bilgisayarınızda ona bağlanır.
- **Sunucu:** Windows, macOS ve Linux için komut satırı sürümleri aynı sayfada.

### 🗺️ Yol Haritası

- [x] 📝 Anlaşılır hata mesajlı Structured Text derleyicisi
- [x] 🔁 Sanal PLC: tarama döngüsü, RUN / STOP, FAULT durumu
- [x] ⏱️ Zamanlayıcılar, sayıcılar ve standart kütüphane
- [x] 🏭 S7-200 bellek alanları
- [x] 🌐 WebAssembly sürümü ve PLCloud'a pencere köprüsü
- [x] 🪟 PLCloudSim uygulaması: örnekler, cihaz görünümü, değişkenler
- [x] 💡 PLCloud'daki canlı akış için canlı değerler
- [x] 🖥️ Windows, macOS ve Linux için masaüstü uygulaması, PLCloud masaüstü uygulamasına bağlı
- [ ] 🧮 Yan yana birden fazla örnek
- [ ] 📈 Trend: değerlerin zamanla değişimi
- [ ] 🕒 Sanal zaman: gerçek zamandan hızlı veya yavaş
- [ ] 🔌 Diğer istemciler için ağ erişimi

---

<div align="center">

<sub>SIMATIC, TIA Portal and PLCSIM are registered trademarks of Siemens AG. PLCloudSim is an independent Renstek product and is not affiliated with, endorsed by, or sponsored by Siemens AG.</sub>

<sub>SIMATIC, TIA Portal ve PLCSIM, Siemens AG'nin tescilli markalarıdır. PLCloudSim bağımsız bir Renstek ürünüdür; Siemens AG ile bağlantılı değildir ve Siemens AG tarafından onaylanmamıştır.</sub>

</div>

---

<p align="center">
  © 2026 Renstek · <b>All rights reserved / Tüm hakları saklıdır.</b><br/>
  The source is public for viewing only — see <a href="LICENSE">LICENSE</a>. · Kaynak kodu yalnızca incelenmek için açıktır — <a href="LICENSE">LICENSE</a>.
</p>
