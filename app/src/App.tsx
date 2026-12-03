import { useEffect, useMemo, useRef, useState } from "react";
import type { ClientInfo, Panel, PanelChannel } from "./bridge";
import { Engine, type Status, type TagInfo, type TagValue } from "./engine";
import { type Lang, STRINGS, initialLang, saveLang } from "./i18n";

const PLCLOUD_URL = "https://tunagirit.github.io/plcloud/";

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const s = STRINGS[lang];
  const engine = useRef<Engine | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [ready, setReady] = useState(false);
  const [client, setClient] = useState<ClientInfo | null>(null);
  const [panel, setPanel] = useState<Panel | null>(null);
  const [status, setStatus] = useState<Status>({ state: "STOP" });
  const [tags, setTags] = useState<TagInfo[]>([]);
  const [values, setValues] = useState<Record<string, TagValue>>({});

  useEffect(() => {
    let alive = true;
    Engine.create({ onClient: setClient, onPanel: setPanel }).then(
      (e) => {
        if (!alive) return e.dispose();
        engine.current = e;
        setReady(true);
      },
      (e: unknown) => setError(String(e)),
    );
    return () => {
      alive = false;
      engine.current?.dispose();
    };
  }, []);

  // Read the state and the values shown on the panel ten times a second.
  useEffect(() => {
    if (!ready) return;
    const timer = setInterval(() => {
      const e = engine.current;
      if (!e) return;
      try {
        const st = e.status();
        const list = e.tags();
        setStatus(st);
        setTags(list);
        if (list.length === 0) return setValues({});
        const known = new Set(list.map((t) => t.name));
        const wanted = panel ? panel.channels.map((c) => c.tag).filter((t) => known.has(t)) : list.filter((t) => !t.name.startsWith("_")).map((t) => t.name);
        setValues(wanted.length ? e.read(wanted) : {});
      } catch (err) {
        console.warn(err);
      }
    }, 100);
    return () => clearInterval(timer);
  }, [ready, panel]);

  useEffect(() => {
    document.title = status.state === "RUN" ? "▶ PLCloudSim" : "PLCloudSim";
  }, [status.state]);

  const loaded = tags.length > 0;
  const forced = useMemo(() => new Set(tags.filter((t) => t.forced).map((t) => t.name)), [tags]);
  const known = useMemo(() => new Set(tags.map((t) => t.name)), [tags]);
  const write = (tag: string, value: TagValue) => {
    try {
      engine.current?.write(tag, value);
    } catch (err) {
      console.warn(err);
    }
  };
  const run = status.state === "RUN";
  const changeLang = (l: Lang) => {
    setLang(l);
    saveLang(l);
  };

  const led = (cls: string, on: boolean, label: string) => (
    <span className={`cpu-led ${cls}${on ? " on" : ""}`}>
      <span className="cpu-led-dot" />
      {label}
    </span>
  );

  const bit = (c: PanelChannel) => {
    const v = values[c.tag]?.value === true;
    const f = forced.has(c.tag);
    const title = `${c.label}${c.symbol ? ` – ${c.symbol}` : ""}${f ? ` (${s.forced})` : ""}`;
    const usable = known.has(c.tag);
    if (c.kind === "di")
      return (
        <button
          key={c.tag}
          className={`sim-switch${v ? " on" : ""}${f ? " forced" : ""}`}
          title={title}
          aria-label={title}
          aria-pressed={v}
          disabled={!usable}
          onClick={() => write(c.tag, { type: "BOOL", value: !v })}
        >
          <span className="sim-led" />
          <span className="sim-lever" />
          <span className="sim-label">{c.label}</span>
          <span className="sim-symbol">{c.symbol ?? ""}</span>
        </button>
      );
    return (
      <span key={c.tag} className={`sim-output${v ? " on" : ""}${f ? " forced" : ""}`} title={title}>
        <span className="sim-led" />
        <span className="sim-label">{c.label}</span>
        <span className="sim-symbol">{c.symbol ?? ""}</span>
      </span>
    );
  };

  const analog = (c: PanelChannel) => {
    const raw = values[c.tag]?.value;
    const v = typeof raw === "number" ? raw : 0;
    return (
      <label key={c.tag} className="sim-analog" title={`${c.label}${c.symbol ? ` – ${c.symbol}` : ""}`}>
        <span className="sim-label">
          {c.label}
          {c.symbol && <span className="sim-symbol"> {c.symbol}</span>}
        </span>
        <input
          type="range"
          min={0}
          max={panel?.analogMax ?? 32000}
          value={v}
          disabled={!known.has(c.tag) || c.kind === "aq"}
          aria-label={c.label}
          onChange={(e) => write(c.tag, { type: "INT", value: Number(e.target.value) })}
        />
        <span className="sim-value">{v}</span>
      </label>
    );
  };

  const channels = (kind: PanelChannel["kind"][]) => panel?.channels.filter((c) => kind.includes(c.kind)) ?? [];

  return (
    <div className="app">
      <header className="app-header">
        <div className="app-brand">
          <span className="app-logo">🧪</span>
          <div>
            <strong>PLCloudSim</strong>
            <span>{s.subtitle}</span>
          </div>
        </div>
        <span className={`chip${client ? " ok" : ""}`}>{client ? s.connectedTo(client.name || new URL(client.origin).host) : s.waiting}</span>
        <select value={lang} onChange={(e) => changeLang(e.target.value as Lang)} aria-label={s.language}>
          <option value="en">EN</option>
          <option value="tr">TR</option>
        </select>
      </header>

      {error ? (
        <p className="message error">
          {s.loadFailed}: {error}
        </p>
      ) : !ready ? (
        <p className="message">{s.loading}</p>
      ) : (
        <main>
          <section className="sim-cpu" aria-label={panel?.title ?? "CPU"}>
            <div className="sim-row sim-top">
              <div className="sim-brand">
                <strong>PLCloudSim</strong>
                <span>{panel?.family ?? s.subtitle}</span>
              </div>
              <div className="sim-status">
                {led("sf", status.state === "FAULT", "SF")}
                {led("run", run, "RUN")}
                {led("stop", !run, "STOP")}
              </div>
              <div className="sim-mode" role="group" aria-label={s.mode}>
                <button className={`sim-mode-btn run${run ? " active" : ""}`} disabled={!loaded || run} onClick={() => engine.current?.start()}>
                  RUN
                </button>
                <button className={`sim-mode-btn stop${!run ? " active" : ""}`} disabled={!run} onClick={() => engine.current?.stop()}>
                  STOP
                </button>
              </div>
              <span className="sim-model">{panel?.title ?? ""}</span>
            </div>
            {panel ? (
              <>
                <div className="sim-group">
                  <span className="sim-group-title">{s.digitalOutputs} (Q)</span>
                  <div className="sim-bits">{channels(["dq"]).map(bit)}</div>
                </div>
                <div className="sim-group">
                  <span className="sim-group-title">{s.digitalInputs} (I)</span>
                  <div className="sim-bits">{channels(["di"]).map(bit)}</div>
                </div>
                {channels(["ai", "aq"]).length > 0 && (
                  <div className="sim-group">
                    <span className="sim-group-title">{s.analog}</span>
                    <div className="sim-analogs">{channels(["ai", "aq"]).map(analog)}</div>
                  </div>
                )}
              </>
            ) : loaded ? (
              <TagList s={s} tags={tags} values={values} write={write} />
            ) : null}
          </section>

          {!loaded ? (
            <div className="message">
              <p>
                <strong>{s.noProgram}</strong> {s.noProgramHint}
              </p>
              {!client && (
                <a className="button" href={PLCLOUD_URL} target="_blank" rel="noopener">
                  {s.openPlcloud}
                </a>
              )}
            </div>
          ) : (
            <p className="hint">{status.fault ? <span className="fault">{status.fault}</span> : s.inputHint}</p>
          )}
        </main>
      )}

      <footer className="app-footer">
        <span>
          {s.program}: {loaded ? status.program || "–" : "–"}
        </span>
        <span>
          {s.scans}: {status.scanCount ?? 0}
        </span>
        <span className={`state ${status.state.toLowerCase()}`}>{status.state}</span>
        {client && (
          <button className="small" onClick={() => engine.current?.bridge.drop("disconnected in PLCloudSim")}>
            {s.disconnect}
          </button>
        )}
        <span className="muted">v{__APP_VERSION__}</span>
      </footer>
    </div>
  );
}

/** Without a panel from the client: the program's own variables. */
function TagList({
  s,
  tags,
  values,
  write,
}: {
  s: (typeof STRINGS)["en"];
  tags: TagInfo[];
  values: Record<string, TagValue>;
  write(tag: string, value: TagValue): void;
}) {
  const shown = tags.filter((t) => !t.name.startsWith("_"));
  return (
    <div className="sim-group">
      <span className="sim-group-title">{s.tags}</span>
      <table className="tag-list">
        <tbody>
          {shown.map((t) => {
            const v = values[t.name];
            return (
              <tr key={t.name}>
                <td className="mono">{t.name}</td>
                <td className="muted">{t.type}</td>
                <td>
                  {t.type === "BOOL" ? (
                    <button className={`small bool${v?.value === true ? " on" : ""}`} onClick={() => write(t.name, { type: "BOOL", value: v?.value !== true })}>
                      {v?.value === true ? "TRUE" : "FALSE"}
                    </button>
                  ) : (
                    <span className="mono">{v ? String(v.value) : ""}</span>
                  )}
                  {t.forced && <span className="forced-badge">F</span>}
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}
