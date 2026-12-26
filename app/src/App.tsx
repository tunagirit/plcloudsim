// The PLCloudSim window: a rail of views on the left (instances, device,
// variables, settings), the view in the middle and the properties of the
// virtual PLC on the right.

import { type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import type { ClientInfo, Panel } from "./bridge";
import { Device } from "./Device";
import { Engine, type Status, type TagInfo, type TagValue } from "./engine";
import { type Lang, STRINGS, type Strings, initialLang, saveLang } from "./i18n";
import { Logo } from "./Logo";

const PLCLOUD_URL = "https://tunagirit.github.io/plcloud/";

type View = "home" | "device" | "tags" | "settings";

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
  const [view, setView] = useState<View>("home");
  const [bridgeError, setBridgeError] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    Engine.create({ onClient: setClient, onPanel: setPanel }).then(
      (e) => {
        if (!alive) return e.dispose();
        engine.current = e;
        setReady(true);
        void e.localAddress().then((a) => alive && !a.ok && a.text && setBridgeError(a.text));
      },
      (e: unknown) => setError(String(e)),
    );
    return () => {
      alive = false;
      engine.current?.dispose();
    };
  }, []);

  // Read the state and the values shown ten times a second.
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
        const wanted = new Set(list.filter((t) => !t.name.startsWith("_")).map((t) => t.name));
        for (const c of panel?.channels ?? []) if (known.has(c.tag)) wanted.add(c.tag);
        setValues(wanted.size ? e.read([...wanted]) : {});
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
  const start = () => engine.current?.start();
  const stop = () => engine.current?.stop();
  const clientName = client ? client.name || new URL(client.origin).host : null;
  const instance = { s, status, panel, loaded, clientName, start, stop };

  const rail: { id: View; icon: ReactNode }[] = [
    { id: "home", icon: <HomeIcon /> },
    { id: "device", icon: <CpuIcon /> },
    { id: "tags", icon: <ListIcon /> },
  ];

  let content: ReactNode;
  if (error)
    content = (
      <p className="message error">
        {s.loadFailed}: {error}
      </p>
    );
  else if (!ready) content = <p className="message">{s.loading}</p>;
  else if (view === "home") content = <Home {...instance} open={() => setView("device")} />;
  else if (view === "device")
    content =
      panel && loaded ? (
        <div className="device-view">
          <Device s={s} panel={panel} status={status} values={values} forced={forced} known={known} loaded={loaded} write={write} start={start} stop={stop} />
          <p className="hint">{status.fault ? <span className="fault">{status.fault}</span> : s.inputHint}</p>
        </div>
      ) : (
        <NoProgram s={s} client={!!client} />
      );
  else if (view === "tags") content = loaded ? <TagList s={s} tags={tags} values={values} write={write} /> : <NoProgram s={s} client={!!client} />;
  else
    content = (
      <section className="card settings">
        <h2>{s.views.settings}</h2>
        <label className="field">
          <span>{s.language}</span>
          <select value={lang} onChange={(e) => changeLang(e.target.value as Lang)}>
            <option value="en">English</option>
            <option value="tr">Türkçe</option>
          </select>
        </label>
        <p className="muted">{s.settingsHint}</p>
      </section>
    );

  return (
    <div className="shell">
      <nav className="rail" aria-label="PLCloudSim">
        {rail.map((r) => (
          <button key={r.id} className={`rail-btn${view === r.id ? " active" : ""}`} title={s.views[r.id]} aria-label={s.views[r.id]} onClick={() => setView(r.id)}>
            {r.icon}
          </button>
        ))}
        <span className="rail-gap" />
        <button className={`rail-btn${view === "settings" ? " active" : ""}`} title={s.views.settings} aria-label={s.views.settings} onClick={() => setView("settings")}>
          <GearIcon />
        </button>
      </nav>

      <div className="workspace">
        <header className="topbar">
          <Logo size={30} />
          <div className="topbar-name">
            <strong>PLCloudSim</strong>
            <span>
              v{__APP_VERSION__} <span className="beta-tag">{s.beta}</span>
            </span>
          </div>
          <span className="topbar-view">{s.views[view]}</span>
          <span className={`chip${client ? " ok" : ""}`}>{clientName ? s.connectedTo(clientName) : s.waiting}</span>
        </header>
        <main className="content">
          {bridgeError && <p className="message error">{s.bridgeBusy(bridgeError)}</p>}
          {content}
        </main>
      </div>

      <aside className="props" aria-label={s.properties}>
        <Properties {...instance} disconnect={() => engine.current?.bridge.drop("disconnected in PLCloudSim")} />
      </aside>
    </div>
  );
}

function NoProgram({ s, client }: { s: Strings; client: boolean }) {
  return (
    <div className="message">
      <p>
        <strong>{s.noProgram}</strong> {s.noProgramHint}
      </p>
      {!client && (
        <a className="button primary" href={PLCLOUD_URL} target="_blank" rel="noopener">
          {s.openPlcloud}
        </a>
      )}
    </div>
  );
}

interface InstanceProps {
  s: Strings;
  status: Status;
  panel: Panel | null;
  loaded: boolean;
  clientName: string | null;
  start(): void;
  stop(): void;
}

const cpuName = (s: Strings, panel: Panel | null) => (panel ? `${panel.title}${panel.family ? ` [${panel.family}]` : ""}` : s.noCpu);

/** The communication diagram and the instance card. */
function Home(props: InstanceProps & { open(): void }) {
  const { s, status, panel, loaded, clientName } = props;
  const run = status.state === "RUN";
  const fault = status.state === "FAULT";
  return (
    <>
      <section className="card comm">
        <h2>{s.communication}</h2>
        <div className="comm-diagram">
          <div className={`comm-node${clientName ? " on" : ""}`}>
            <LaptopIcon />
            <strong>PLCloud</strong>
            <span>{s.engineering}</span>
          </div>
          <div className={`comm-link${clientName ? " on" : ""}`}>
            <span className="comm-label">{s.bridge}</span>
            <span className="comm-line" />
            <span className="comm-state">{clientName ? s.connectedTo(clientName) : s.waiting}</span>
          </div>
          <div className={`comm-node${loaded ? " on" : ""}`}>
            <CpuIcon />
            <strong>{s.virtualPlc}</strong>
            <span>{panel?.title ?? s.noCpu}</span>
          </div>
        </div>
        <p className="muted">{s.commHint}</p>
      </section>

      <section className="instances">
        <h2>{s.instances}</h2>
        <div className="instance-grid">
          <article className={`instance selected ${status.state.toLowerCase()}`}>
            <span className="instance-tab">{status.state}</span>
            <header>
              <CpuIcon />
              <div>
                <strong>{s.instance}</strong>
                <span>{cpuName(s, panel)}</span>
              </div>
            </header>
            <ul className="instance-leds">
              <li className={run ? "run" : "stop"}>
                <i /> RUN / STOP
              </li>
              <li className={fault ? "fault" : ""}>
                <i /> {s.error}
              </li>
            </ul>
            <p className="instance-conn">
              <LinkIcon /> {clientName ?? s.notConnected}
            </p>
            <footer>
              <button className="icon-btn" title={s.openDevice} aria-label={s.openDevice} onClick={props.open}>
                <CpuIcon />
              </button>
              <span className="rail-gap" />
              <button className="icon-btn" title={s.stopAction} aria-label={s.stopAction} disabled={!run} onClick={props.stop}>
                <svg viewBox="0 0 16 16" width={14} height={14} aria-hidden>
                  <rect x={3} y={3} width={10} height={10} fill="currentColor" />
                </svg>
              </button>
              <button className="icon-btn run" title={s.run} aria-label={s.run} disabled={run || !loaded} onClick={props.start}>
                <svg viewBox="0 0 16 16" width={14} height={14} aria-hidden>
                  <path d="M4 2.5v11l9-5.5z" fill="currentColor" />
                </svg>
              </button>
            </footer>
          </article>
        </div>
      </section>
    </>
  );
}

function Properties(props: InstanceProps & { disconnect(): void }) {
  const { s, status, panel, loaded, clientName } = props;
  const run = status.state === "RUN";
  const row = (label: string, value: ReactNode) => (
    <div className="prop">
      <span>{label}</span>
      <strong>{value}</strong>
    </div>
  );
  return (
    <>
      <h2>{s.instance}</h2>
      <p className="muted">{cpuName(s, panel)}</p>

      <h3>{s.state}</h3>
      <div className="mode-switch" role="group" aria-label={s.mode}>
        <button className={run ? "active run" : ""} disabled={run || !loaded} onClick={props.start}>
          RUN
        </button>
        <button className={!run ? "active stop" : ""} disabled={!run} onClick={props.stop}>
          STOP
        </button>
      </div>
      {status.fault && <p className="fault">{status.fault}</p>}

      <h3>{s.properties}</h3>
      {row(s.cpu, panel?.title ?? "–")}
      {row(s.family, panel?.family ?? "–")}
      {row(s.program, loaded ? status.program || "–" : "–")}
      {row(s.scans, status.scanCount ?? 0)}
      {row(s.cycle, s.cycleTime)}

      <h3>{s.connection}</h3>
      {row(s.bridge, clientName ?? s.notConnected)}
      {clientName && (
        <button className="wide" onClick={props.disconnect}>
          {s.disconnect}
        </button>
      )}
    </>
  );
}

/** The program's own variables. */
function TagList({ s, tags, values, write }: { s: Strings; tags: TagInfo[]; values: Record<string, TagValue>; write(tag: string, value: TagValue): void }) {
  const shown = tags.filter((t) => !t.name.startsWith("_"));
  return (
    <section className="card">
      <h2>{s.tags}</h2>
      {shown.length === 0 ? (
        <p className="muted">{s.noTags}</p>
      ) : (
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
      )}
    </section>
  );
}

const icon = (children: ReactNode) => (
  <svg viewBox="0 0 24 24" width={20} height={20} fill="none" stroke="currentColor" strokeWidth={1.8} strokeLinecap="round" strokeLinejoin="round" aria-hidden>
    {children}
  </svg>
);
const HomeIcon = () => icon(<path d="M3 11l9-7 9 7M5 9.5V20h5v-6h4v6h5V9.5" />);
const CpuIcon = () =>
  icon(
    <>
      <rect x={4} y={3} width={16} height={18} rx={2} />
      <path d="M8 7h8M8 11h3M8 15h3M14.5 11h1.5M14.5 15h1.5" />
    </>,
  );
const ListIcon = () => icon(<path d="M9 6h11M9 12h11M9 18h11M4 6h1M4 12h1M4 18h1" />);
const GearIcon = () =>
  icon(
    <>
      <circle cx={12} cy={12} r={3} />
      <path d="M12 2.5v3M12 18.5v3M2.5 12h3M18.5 12h3M5.3 5.3l2.1 2.1M16.6 16.6l2.1 2.1M5.3 18.7l2.1-2.1M16.6 7.4l2.1-2.1" />
    </>,
  );
const LaptopIcon = () =>
  icon(
    <>
      <rect x={4} y={5} width={16} height={11} rx={1.5} />
      <path d="M2 19h20" />
    </>,
  );
const LinkIcon = () => icon(<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1" />);
