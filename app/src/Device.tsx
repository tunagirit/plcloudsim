// The virtual CPU drawn as a compact PLC: output terminals on top, the front
// with status LEDs, the mode switch behind its door and one LED per I/O
// point, input terminals at the bottom and an input simulator module of
// switches plugged into them. Analog channels sit on an expansion module.

import { useState } from "react";
import type { Panel, PanelChannel } from "./bridge";
import type { Status, TagValue } from "./engine";
import type { Strings } from "./i18n";

export type ModeSwitch = "RUN" | "TERM" | "STOP";

interface Props {
  s: Strings;
  panel: Panel;
  status: Status;
  values: Record<string, TagValue>;
  forced: Set<string>;
  known: Set<string>;
  loaded: boolean;
  write(tag: string, value: TagValue): void;
  start(): void;
  stop(): void;
}

/** "I0.3" → ["I0", "3"]; channels of one byte share a row. */
function byteOf(label: string): [string, string] {
  const m = /^([A-Z]+\d+)\.(\d)$/.exec(label);
  return m ? [m[1], m[2]] : [label, ""];
}

function bytes(list: PanelChannel[]): [string, PanelChannel[]][] {
  const out = new Map<string, PanelChannel[]>();
  for (const c of list) {
    const [b] = byteOf(c.label);
    out.set(b, [...(out.get(b) ?? []), c]);
  }
  return [...out];
}

export function Device(props: Props) {
  const { s, panel, status, values, forced, known } = props;
  const [mode, setMode] = useState<ModeSwitch>("TERM");
  const run = status.state === "RUN";
  const fault = status.state === "FAULT";
  const on = (c: PanelChannel) => values[c.tag]?.value === true;
  const of = (kind: PanelChannel["kind"]) => panel.channels.filter((c) => c.kind === kind);
  const inputs = of("di");
  const outputs = of("dq");
  const analogs = panel.channels.filter((c) => c.kind === "ai" || c.kind === "aq");
  const title = (c: PanelChannel) => `${c.label}${c.symbol ? ` – ${c.symbol}` : ""}${forced.has(c.tag) ? ` (${s.forced})` : ""}`;

  const switchTo = (m: ModeSwitch) => {
    setMode(m);
    if (m === "RUN" && !run && props.loaded) props.start();
    if (m === "STOP" && run) props.stop();
  };

  const terminals = (list: PanelChannel[], common: string, supply: string) => (
    <div className="plc-terminals" aria-hidden>
      <span className="plc-screw named">
        <i />
        <b>{common}</b>
      </span>
      {bytes(list).map(([b, cs]) => (
        <span key={b} className="plc-terminal-group">
          {cs.map((c) => (
            <span key={c.tag} className="plc-screw">
              <i />
              <b>{byteOf(c.label)[1] ? `.${byteOf(c.label)[1]}` : c.label}</b>
            </span>
          ))}
        </span>
      ))}
      <span className="plc-screw named">
        <i />
        <b>{supply}</b>
      </span>
    </div>
  );

  const leds = (list: PanelChannel[], kind: "in" | "out") => (
    <div className={`plc-io ${kind}`}>
      {bytes(list).map(([b, cs]) => (
        <div key={b} className="plc-io-row">
          <span className="plc-io-byte">{b}.</span>
          {cs.map((c) => (
            <span
              key={c.tag}
              className={`${kind === "out" ? "sim-output " : ""}plc-io-led${on(c) ? " on" : ""}${forced.has(c.tag) ? " forced" : ""}`}
              title={title(c)}
            >
              <span className="sim-led" />
              <span className="plc-io-bit">{byteOf(c.label)[1] || c.label}</span>
            </span>
          ))}
        </div>
      ))}
    </div>
  );

  return (
    <div className="plc-rack">
      <section className="plc sim-cpu" aria-label={panel.title}>
        {terminals(outputs, "1M", "L+")}
        {outputs.some((c) => c.symbol) && (
          <div className="plc-labels" aria-label={s.digitalOutputs}>
            {outputs.map((c) => (
              <span key={c.tag} title={title(c)}>
                <b>{c.label}</b> {c.symbol ?? ""}
              </span>
            ))}
          </div>
        )}
        <div className="plc-face">
          <div className="plc-status" aria-label={s.state}>
            <span className={`plc-status-led sf${fault ? " on" : ""}`}>
              <i />
              SF/DIAG
            </span>
            <span className={`plc-status-led run${run ? " on" : ""}`}>
              <i />
              RUN
            </span>
            <span className={`plc-status-led stop${!run ? " on" : ""}`}>
              <i />
              STOP
            </span>
          </div>
          <div className="plc-door">
            <div className="plc-mode" role="radiogroup" aria-label={s.mode}>
              {(["RUN", "TERM", "STOP"] as ModeSwitch[]).map((m) => (
                <button
                  key={m}
                  role="radio"
                  aria-checked={mode === m}
                  className={`plc-mode-pos sim-mode-btn ${m.toLowerCase()}${mode === m ? " active" : ""}`}
                  disabled={m === "RUN" && !props.loaded}
                  title={s.modeHint[m]}
                  onClick={() => switchTo(m)}
                >
                  {m}
                </button>
              ))}
              <span className={`plc-mode-lever at-${mode.toLowerCase()}`} aria-hidden />
            </div>
            <span className="plc-port" title={s.port} aria-hidden>
              PORT 0
            </span>
          </div>
          <div className="plc-ios">
            {leds(outputs, "out")}
            {leds(inputs, "in")}
          </div>
          <div className="plc-brand">
            <strong>PLCloudSim</strong>
            <span className="plc-family">{panel.family ?? s.subtitle}</span>
            <span className="plc-model">{panel.title}</span>
          </div>
        </div>
        {terminals(inputs, "1M", "M L+")}
        <div className="plc-simulator" aria-label={s.digitalInputs}>
          {inputs.map((c) => {
            const v = on(c);
            return (
              <button
                key={c.tag}
                className={`sim-switch${v ? " on" : ""}${forced.has(c.tag) ? " forced" : ""}`}
                title={title(c)}
                aria-label={title(c)}
                aria-pressed={v}
                disabled={!known.has(c.tag)}
                onClick={() => props.write(c.tag, { type: "BOOL", value: !v })}
              >
                <span className="sim-lever" />
                <span className="sim-label">{c.label}</span>
                <span className="sim-symbol">{c.symbol ?? ""}</span>
              </button>
            );
          })}
        </div>
      </section>

      {analogs.length > 0 && (
        <section className="plc plc-module" aria-label={s.analog}>
          <div className="plc-module-head">
            <span className="plc-status-led run on">
              <i />
              {s.analogModule}
            </span>
          </div>
          <div className="sim-analogs">
            {analogs.map((c) => {
              const raw = values[c.tag]?.value;
              const v = typeof raw === "number" ? raw : 0;
              const max = panel.analogMax ?? 32000;
              return (
                <label key={c.tag} className={`sim-analog ${c.kind}`} title={title(c)}>
                  <span className="sim-label">
                    {c.label}
                    {c.symbol && <span className="sim-symbol"> {c.symbol}</span>}
                  </span>
                  <input
                    type="range"
                    min={0}
                    max={max}
                    value={v}
                    disabled={!known.has(c.tag) || c.kind === "aq"}
                    aria-label={c.label}
                    onChange={(e) => props.write(c.tag, { type: "INT", value: Number(e.target.value) })}
                  />
                  <span className="sim-value">{v}</span>
                  <span className="plc-gauge" aria-hidden>
                    <i style={{ width: `${Math.min(100, Math.max(0, (v / max) * 100))}%` }} />
                  </span>
                </label>
              );
            })}
          </div>
        </section>
      )}
    </div>
  );
}
