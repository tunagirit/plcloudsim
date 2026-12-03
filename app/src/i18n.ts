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
  port: "Programming port (connected through the window bridge)",
  analogModule: "Analog module",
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
  port: "Programlama portu (pencere köprüsüyle bağlı)",
  analogModule: "Analog modül",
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
