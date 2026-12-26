import { IN_APP } from "./platform";
export type Lang = "en" | "tr";

const en = {
  subtitle: "Virtual PLC",
  loading: "Starting the virtual PLC…",
  loadFailed: "The virtual PLC could not start",
  waiting: "Waiting for PLCloud",
  connectedTo: (who: string) => `Connected to ${who}`,
  disconnect: "Disconnect",
  noProgram: "No program loaded.",
  noProgramHint: "Open PLCloud, write a program and press ⬇ Download. PLCloud opens this window by itself; keep it open next to PLCloud.",
  openPlcloud: "Open PLCloud",
  digitalOutputs: "Digital outputs",
  digitalInputs: "Digital inputs",
  analog: "Analog inputs / outputs",
  inputHint: "Click an input switch to turn it on or off.",
  tags: "Variables",
  program: "Program",
  scans: "Scans",
  mode: "Operating mode",
  forced: "forced",
  language: "Language",
  state: "Operating state",
  modeHint: {
    RUN: "RUN: the program runs",
    TERM: "TERM: the programming software chooses RUN or STOP",
    STOP: "STOP: the program stops",
  },
  port: IN_APP ? "Programming port (connected through the local bridge)" : "Programming port (connected through the window bridge)",
  analogModule: "Analog module",
  views: { home: "Instances", device: "Device", tags: "Variables", settings: "Settings" },
  communication: "Communication",
  commHint: IN_APP
    ? "The PLCloud desktop app connects to this virtual PLC on this computer (local bridge): no network, no drivers."
    : "PLCloud talks to the virtual PLC through the window bridge: no network, no drivers.",
  bridge: IN_APP ? "Local bridge" : "Window bridge",
  bridgeBusy: (why: string) => `The local bridge could not start (${why}). Is PLCloudSim already open?`,
  engineering: "Engineering",
  virtualPlc: "Virtual PLC",
  instances: "Instances",
  instance: "Instance_1",
  noCpu: "No CPU configured",
  error: "ERROR",
  run: "Run",
  stopAction: "Stop",
  openDevice: "Open the device view",
  properties: "Properties",
  cpu: "CPU",
  family: "Family",
  connection: "Connection",
  notConnected: "Not connected",
  cycle: "Cycle",
  cycleTime: "Scan cycle: 10 ms",
  noTags: "The loaded program has no variables yet.",
  settingsHint: "These settings are kept in this browser.",
  beta: "BETA",
};

export type Strings = typeof en;

const tr: Strings = {
  subtitle: "Sanal PLC",
  loading: "Sanal PLC başlatılıyor…",
  loadFailed: "Sanal PLC başlatılamadı",
  waiting: "PLCloud bekleniyor",
  connectedTo: (who) => `${who} bağlı`,
  disconnect: "Bağlantıyı kes",
  noProgram: "Yüklü program yok.",
  noProgramHint: "PLCloud'u açın, bir program yazın ve ⬇ Yükle'ye basın. PLCloud bu pencereyi kendisi açar; onu PLCloud'un yanında açık tutun.",
  openPlcloud: "PLCloud'u aç",
  digitalOutputs: "Dijital çıkışlar",
  digitalInputs: "Dijital girişler",
  analog: "Analog girişler / çıkışlar",
  inputHint: "Bir girişi açıp kapatmak için anahtarına tıklayın.",
  tags: "Değişkenler",
  program: "Program",
  scans: "Tarama",
  mode: "Çalışma modu",
  forced: "zorlanmış",
  language: "Dil",
  state: "Çalışma durumu",
  modeHint: {
    RUN: "RUN: program çalışır",
    TERM: "TERM: RUN veya STOP'u programlama yazılımı seçer",
    STOP: "STOP: program durur",
  },
  port: IN_APP ? "Programlama portu (yerel köprüyle bağlı)" : "Programlama portu (pencere köprüsüyle bağlı)",
  analogModule: "Analog modül",
  views: { home: "Örnekler", device: "Cihaz", tags: "Değişkenler", settings: "Ayarlar" },
  communication: "İletişim",
  commHint: IN_APP
    ? "PLCloud masaüstü uygulaması bu bilgisayardaki sanal PLC'ye yerel köprüyle bağlanır: ağ ya da sürücü gerekmez."
    : "PLCloud sanal PLC ile pencere köprüsü üzerinden konuşur: ağ ya da sürücü gerekmez.",
  bridge: IN_APP ? "Yerel köprü" : "Pencere köprüsü",
  bridgeBusy: (why: string) => `Yerel köprü başlatılamadı (${why}). PLCloudSim zaten açık mı?`,
  engineering: "Mühendislik",
  virtualPlc: "Sanal PLC",
  instances: "Örnekler",
  instance: "Instance_1",
  noCpu: "CPU ayarlanmadı",
  error: "HATA",
  run: "Çalıştır",
  stopAction: "Durdur",
  openDevice: "Cihaz görünümünü aç",
  properties: "Özellikler",
  cpu: "CPU",
  family: "Aile",
  connection: "Bağlantı",
  notConnected: "Bağlı değil",
  cycle: "Döngü",
  cycleTime: "Tarama döngüsü: 10 ms",
  noTags: "Yüklenen programda henüz değişken yok.",
  settingsHint: "Bu ayarlar bu tarayıcıda saklanır.",
  beta: "BETA",
};

export const STRINGS: Record<Lang, Strings> = { en, tr };

export function initialLang(): Lang {
  try {
    const saved = localStorage.getItem("plcloudsim.lang");
    if (saved === "en" || saved === "tr") return saved;
  } catch {
    // No storage.
  }
  return navigator.language.toLowerCase().startsWith("tr") ? "tr" : "en";
}

export function saveLang(lang: Lang): void {
  try {
    localStorage.setItem("plcloudsim.lang", lang);
  } catch {
    // No storage.
  }
}
