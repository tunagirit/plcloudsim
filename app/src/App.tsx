import { useEffect, useMemo, useRef, useState } from "react";
import type { ClientInfo, Panel } from "./bridge";
import { Device } from "./Device";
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
  const changeLang = (l: Lang) => {
    setLang(l);
    saveLang(l);
  };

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
          {panel ? (
            <Device
              s={s}
              panel={panel}
              status={status}
              values={values}
              forced={forced}
              known={known}
              loaded={loaded}
              write={write}
              start={() => engine.current?.start()}
              stop={() => engine.current?.stop()}
            />
          ) : loaded ? (
            <section className="sim-cpu plain">
              <TagList s={s} tags={tags} values={values} write={write} />
            </section>
          ) : null}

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
