//! WebAssembly bindings for running PLCloudSim in the browser.
//!
//! Build with:
//!
//! ```text
//! wasm-pack build crates/wasm --target web
//! ```
//!
//! Then from JavaScript:
//!
//! ```js
//! import init, { Simulator } from "./pkg/plcloudsim_wasm.js";
//! await init();
//! const sim = new Simulator();
//! sim.loadSt("PROGRAM Main VAR Lamp : BOOL; END_VAR Lamp := NOT Lamp; END_PROGRAM");
//! sim.start();
//! sim.scan(10); // milliseconds since previous scan
//! ```
//!
//! [`Protocol`] speaks the same JSON-RPC messages as the native WebSocket
//! server (`docs/protocol.md`), so PLCloud can use one client for both:
//!
//! ```js
//! const sim = new Protocol();
//! sim.onMessage((json) => console.log(JSON.parse(json))); // notifications
//! sim.handle('{"jsonrpc":"2.0","id":1,"method":"session.hello","params":{"protocolVersion":"0.1"}}');
//! setInterval(() => sim.tick(10), 10); // the page drives the scan cycle
//! ```

use std::time::Duration;

use plcloudsim_compiler::StProgram;
use plcloudsim_core::{Plc, PlcState, Value};
use wasm_bindgen::prelude::*;

/// A virtual PLC usable from JavaScript.
#[wasm_bindgen]
pub struct Simulator {
    plc: Plc,
}

impl Default for Simulator {
    fn default() -> Self {
        Self::new()
    }
}

#[wasm_bindgen]
impl Simulator {
    /// Creates a simulator in STOP with no program loaded.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self { plc: Plc::new() }
    }

    /// Library version.
    pub fn version() -> String {
        env!("CARGO_PKG_VERSION").to_string()
    }

    /// Compiles Structured Text source and loads it. The PLC goes to STOP.
    ///
    /// Throws an error listing every problem as `line:column: message`
    /// (one per line) if the program is invalid.
    #[wasm_bindgen(js_name = loadSt)]
    pub fn load_st(&mut self, source: &str) -> Result<(), JsError> {
        let program = StProgram::compile(source).map_err(|errors| {
            let lines: Vec<_> = errors.iter().map(ToString::to_string).collect();
            JsError::new(&lines.join("\n"))
        })?;
        self.plc.load_program(Box::new(program));
        Ok(())
    }

    /// Switches the PLC to RUN.
    pub fn start(&mut self) {
        self.plc.start();
    }

    /// Switches the PLC to STOP.
    pub fn stop(&mut self) {
        self.plc.stop();
    }

    /// Runs one scan; `delta_ms` is the time since the previous scan.
    pub fn scan(&mut self, delta_ms: f64) {
        let delta = Duration::from_secs_f64(delta_ms.max(0.0) / 1000.0);
        self.plc.scan(delta);
    }

    /// `true` while the PLC is in RUN.
    #[wasm_bindgen(getter, js_name = isRunning)]
    pub fn is_running(&self) -> bool {
        self.plc.state() == PlcState::Run
    }

    /// Number of scans since the last start.
    #[wasm_bindgen(getter, js_name = scanCount)]
    pub fn scan_count(&self) -> f64 {
        self.plc.scan_count() as f64
    }

    /// Reads a BOOL tag. Returns `undefined` if it is missing or not a BOOL.
    #[wasm_bindgen(js_name = getBool)]
    pub fn get_bool(&self, name: &str) -> Option<bool> {
        self.plc.tags().get(name).and_then(|v| v.as_bool())
    }

    /// `"RUN"`, `"STOP"` or `"FAULT"`.
    #[wasm_bindgen(getter)]
    pub fn state(&self) -> String {
        match self.plc.state() {
            PlcState::Run => "RUN",
            PlcState::Stop => "STOP",
            PlcState::Fault => "FAULT",
        }
        .to_string()
    }

    /// The run-time error that stopped the PLC, if it is in FAULT.
    #[wasm_bindgen(getter)]
    pub fn fault(&self) -> Option<String> {
        self.plc.fault().map(str::to_string)
    }

    /// Reads a numeric tag (integers, bit strings, REAL/LREAL, TIME in
    /// milliseconds) as a number. Returns `undefined` if it is missing or a
    /// BOOL or STRING. 64-bit values above 2^53 lose precision; use
    /// `getText` for those.
    #[wasm_bindgen(js_name = getNumber)]
    pub fn get_number(&self, name: &str) -> Option<f64> {
        Some(match *self.plc.tags().get(name)? {
            Value::SInt(v) => v.into(),
            Value::Int(v) => v.into(),
            Value::DInt(v) => v.into(),
            Value::LInt(v) => v as f64,
            Value::USInt(v) | Value::Byte(v) => v.into(),
            Value::UInt(v) | Value::Word(v) => v.into(),
            Value::UDInt(v) | Value::DWord(v) => v.into(),
            Value::ULInt(v) | Value::LWord(v) => v as f64,
            Value::Real(v) => v.into(),
            Value::LReal(v) => v,
            Value::Time(ms) => ms as f64,
            Value::Bool(_) | Value::String(_) => return None,
        })
    }

    /// Reads any tag as text in IEC notation (`TRUE`, `42`, `16#00FF`,
    /// `T#1s500ms`, ...). Returns `undefined` if it is missing.
    #[wasm_bindgen(js_name = getText)]
    pub fn get_text(&self, name: &str) -> Option<String> {
        self.plc.tags().get(name).map(ToString::to_string)
    }

    /// Writes a numeric tag, keeping its type (the value is rounded and
    /// saturated for integer tags). Returns `false` if the tag is missing or
    /// not numeric.
    #[wasm_bindgen(js_name = setNumber)]
    pub fn set_number(&mut self, name: &str, value: f64) -> bool {
        let Some(old) = self.plc.tags().get(name) else {
            return false;
        };
        let r = value.round_ties_even();
        let new = match old {
            // `as` saturates float → integer conversions.
            Value::SInt(_) => Value::SInt(r as i8),
            Value::Int(_) => Value::Int(r as i16),
            Value::DInt(_) => Value::DInt(r as i32),
            Value::LInt(_) => Value::LInt(r as i64),
            Value::USInt(_) => Value::USInt(r as u8),
            Value::UInt(_) => Value::UInt(r as u16),
            Value::UDInt(_) => Value::UDInt(r as u32),
            Value::ULInt(_) => Value::ULInt(r as u64),
            Value::Byte(_) => Value::Byte(r as u8),
            Value::Word(_) => Value::Word(r as u16),
            Value::DWord(_) => Value::DWord(r as u32),
            Value::LWord(_) => Value::LWord(r as u64),
            Value::Real(_) => Value::Real(value as f32),
            Value::LReal(_) => Value::LReal(value),
            Value::Time(_) => Value::Time(r as i64),
            Value::Bool(_) | Value::String(_) => return false,
        };
        self.plc.tags_mut().set(name, new);
        true
    }

    /// Writes a STRING tag. Returns `false` if the tag is missing or not a STRING.
    #[wasm_bindgen(js_name = setText)]
    pub fn set_text(&mut self, name: &str, value: &str) -> bool {
        if !matches!(self.plc.tags().get(name), Some(Value::String(_))) {
            return false;
        }
        self.plc
            .tags_mut()
            .set(name, Value::String(value.to_string()));
        true
    }

    /// Writes a BOOL tag (e.g. to simulate an input).
    #[wasm_bindgen(js_name = setBool)]
    pub fn set_bool(&mut self, name: &str, value: bool) {
        self.plc.tags_mut().set(name, Value::Bool(value));
    }
}

/// UTF-16 offset of a byte offset (JavaScript strings count UTF-16 units).
fn utf16_offset(source: &str, byte: usize) -> usize {
    let mut byte = byte.min(source.len());
    while !source.is_char_boundary(byte) {
        byte -= 1;
    }
    source[..byte].encode_utf16().count()
}

/// Compiles Structured Text without running it, for live error checking in
/// an editor. Returns a JSON array (empty if the program is valid):
///
/// ```json
/// [{ "from": 41, "to": 45, "line": 3, "column": 5, "message": "unknown variable 'Motr'" }]
/// ```
///
/// `from` and `to` are offsets in JavaScript string units (UTF-16), `line`
/// and `column` start at 1.
#[wasm_bindgen]
pub fn check(source: &str) -> String {
    let diagnostics = match plcloudsim_compiler::compile(source) {
        Ok(_) => Vec::new(),
        Err(errors) => errors
            .iter()
            .map(|d| {
                let from = utf16_offset(source, d.span.start);
                let to = utf16_offset(source, d.span.end).max(from);
                serde_json::json!({
                    "from": from,
                    "to": to,
                    "line": d.line,
                    "column": d.column,
                    "message": d.message,
                })
            })
            .collect(),
    };
    serde_json::Value::Array(diagnostics).to_string()
}

/// Lists the units, types and global variables declared in Structured Text,
/// without type checking, so an editor can show the interface of a block.
/// Parts with syntax errors are left out. Returns JSON:
///
/// ```json
/// { "units": [{ "kind": "function_block", "name": "Motor", "returnType": null,
///               "from": 15, "to": 20,
///               "variables": [{ "name": "Start", "type": "BOOL", "section": "input" }] }],
///   "types": ["Color"],
///   "globals": [{ "name": "Speed", "type": "INT", "section": "global" }] }
/// ```
///
/// `kind` is `program`, `function` or `function_block`; `section` is `var`,
/// `input`, `output`, `in_out`, `temp` or `global`; types are written as in
/// the source. `from`/`to` (UTF-16) is the unit's name.
#[wasm_bindgen]
pub fn outline(source: &str) -> String {
    use plcloudsim_compiler::ast::{Item, PouKind, TypeSpec, VarBlock, VarSection};
    let text = |spec: &TypeSpec| {
        let span = spec.span();
        source
            .get(span.start..span.end)
            .unwrap_or_default()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let variables = |blocks: &[VarBlock]| {
        let mut out = Vec::new();
        for block in blocks {
            let section = match block.section {
                VarSection::Var => "var",
                VarSection::Input => "input",
                VarSection::Output => "output",
                VarSection::InOut => "in_out",
                VarSection::Temp => "temp",
                VarSection::Global => "global",
            };
            for decl in &block.decls {
                out.push(serde_json::json!({
                    "name": decl.name.name,
                    "type": text(&decl.ty),
                    "section": section,
                    "constant": block.constant,
                }));
            }
        }
        out
    };
    let (mut units, mut types, mut globals) = (Vec::new(), Vec::new(), Vec::new());
    for item in plcloudsim_compiler::parse(source).items {
        match item {
            Item::Pou(pou) => {
                let (kind, ret) = match &pou.kind {
                    PouKind::Program => ("program", None),
                    PouKind::Function { ret } => ("function", ret.as_ref().map(text)),
                    PouKind::FunctionBlock => ("function_block", None),
                };
                units.push(serde_json::json!({
                    "kind": kind,
                    "name": pou.name.name,
                    "returnType": ret,
                    "from": utf16_offset(source, pou.name.span.start),
                    "to": utf16_offset(source, pou.name.span.end),
                    "variables": variables(&pou.blocks),
                }));
            }
            Item::Types(decls) => types.extend(decls.into_iter().map(|t| t.name.name)),
            Item::Globals(block) => globals.extend(variables(std::slice::from_ref(&block))),
        }
    }
    serde_json::json!({ "units": units, "types": types, "globals": globals }).to_string()
}

/// The PLCloudSim protocol (JSON-RPC 2.0) in the browser: same messages as
/// the WebSocket server, without a network connection.
///
/// `handle` talks for the default client (number 0). A page that serves
/// several clients, like the PLCloudSim app, calls `connect` for each one and
/// `handleFrom` with its number; the notification listener gets the message
/// and the number of the client it is for.
#[wasm_bindgen]
pub struct Protocol {
    hub: plcloudsim_protocol::Hub,
    clients: Vec<(u32, plcloudsim_protocol::SessionId)>,
    next_client: u32,
    listener: Option<js_sys::Function>,
}

impl Default for Protocol {
    fn default() -> Self {
        Self::new()
    }
}

#[wasm_bindgen]
impl Protocol {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        let mut hub = plcloudsim_protocol::Hub::new();
        let session = hub.connect();
        Self {
            hub,
            clients: vec![(0, session)],
            next_client: 1,
            listener: None,
        }
    }

    /// Handles one JSON-RPC message of the default client. Returns the
    /// response, or `undefined` for a notification.
    pub fn handle(&mut self, request: &str) -> Option<String> {
        self.handle_from(0, request)
    }

    /// Registers another client and returns its number.
    pub fn connect(&mut self) -> u32 {
        let number = self.next_client;
        self.next_client += 1;
        let session = self.hub.connect();
        self.clients.push((number, session));
        number
    }

    /// Removes a client; its subscriptions end.
    pub fn disconnect(&mut self, client: u32) {
        if let Some(i) = self.clients.iter().position(|(n, _)| *n == client) {
            let (_, session) = self.clients.remove(i);
            self.hub.disconnect(session);
        }
    }

    /// Handles one JSON-RPC message of `client`. A client that is not
    /// connected gets `undefined`.
    #[wasm_bindgen(js_name = handleFrom)]
    pub fn handle_from(&mut self, client: u32, request: &str) -> Option<String> {
        let session = self.clients.iter().find(|(n, _)| *n == client)?.1;
        let reply = self.hub.handle(session, request);
        self.deliver();
        reply.response
    }

    /// Sets the function that receives notifications (`monitor.update`,
    /// `plc.stateChanged`) as JSON strings, with the number of the client
    /// they are for as the second argument.
    #[wasm_bindgen(js_name = onMessage)]
    pub fn on_message(&mut self, listener: js_sys::Function) {
        self.listener = Some(listener);
    }

    /// Advances time by `delta_ms`: runs one scan in RUN and sends due
    /// notifications. Call it once per cycle, e.g. every 10 ms.
    pub fn tick(&mut self, delta_ms: f64) {
        let delta = Duration::from_secs_f64(delta_ms.max(0.0) / 1000.0);
        self.hub.tick(delta);
        self.deliver();
    }

    fn deliver(&mut self) {
        let messages = self.hub.drain();
        if let Some(listener) = &self.listener {
            for (session, message) in messages {
                let Some((client, _)) = self.clients.iter().find(|(_, s)| *s == session) else {
                    continue;
                };
                // A throwing listener must not break the simulator.
                let _ = listener.call2(
                    &JsValue::NULL,
                    &JsValue::from_str(&message),
                    &JsValue::from(*client),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_scan_stop() {
        let mut sim = Simulator::new();
        assert!(!sim.is_running());

        sim.start();
        sim.scan(10.0);
        sim.scan(10.0);
        assert!(sim.is_running());
        assert_eq!(sim.scan_count(), 2.0);

        sim.stop();
        assert!(!sim.is_running());
    }

    #[test]
    fn runs_structured_text() {
        let mut sim = Simulator::new();
        sim.load_st(
            "PROGRAM Main VAR N : INT; Lamp : BOOL; END_VAR \
             N := N + 1; Lamp := NOT Lamp; END_PROGRAM",
        )
        .expect("valid program");
        sim.start();
        sim.scan(10.0);
        sim.scan(10.0);
        sim.scan(10.0);
        assert_eq!(sim.get_number("N"), Some(3.0));
        assert_eq!(sim.get_bool("Lamp"), Some(true));
        assert_eq!(sim.get_text("N").as_deref(), Some("3"));
        assert!(sim.set_number("N", 10.0));
        sim.scan(10.0);
        assert_eq!(sim.get_number("N"), Some(11.0));
    }

    #[test]
    fn runtime_errors_fault_the_plc() {
        let mut sim = Simulator::new();
        sim.load_st(
            "PROGRAM Main VAR A : ARRAY[1..3] OF INT; I : INT := 5; END_VAR \
             A[I] := 1; END_PROGRAM",
        )
        .expect("valid program");
        sim.start();
        sim.scan(10.0);
        assert_eq!(sim.state(), "FAULT");
        assert!(sim.fault().expect("fault").contains("out of bounds"));
    }

    #[test]
    fn bool_tags_round_trip() {
        let mut sim = Simulator::new();
        sim.set_bool("Start_Button", true);
        assert_eq!(sim.get_bool("Start_Button"), Some(true));
        assert_eq!(sim.get_bool("Missing"), None);
    }

    #[test]
    fn protocol_handles_json_rpc() {
        let mut p = Protocol::new();
        let hello = p
            .handle(r#"{"jsonrpc":"2.0","id":1,"method":"session.hello","params":{"protocolVersion":"0.1"}}"#)
            .expect("response");
        assert!(hello.contains(r#""protocolVersion":"0.1""#));
        let load = p
            .handle(r#"{"jsonrpc":"2.0","id":2,"method":"program.load","params":{"format":"st","source":"PROGRAM Main VAR N : INT; END_VAR N := N + 1; END_PROGRAM"}}"#)
            .expect("response");
        assert!(load.contains(r#""tags":1"#), "{load}");
        p.handle(r#"{"jsonrpc":"2.0","id":3,"method":"plc.start"}"#);
        p.tick(10.0);
        p.tick(10.0);
        let read = p
            .handle(r#"{"jsonrpc":"2.0","id":4,"method":"tags.read","params":{"names":["N"]}}"#)
            .expect("response");
        assert!(read.contains(r#""value":2"#), "{read}");
        assert!(
            p.handle(r#"{"jsonrpc":"2.0","method":"plc.stop"}"#)
                .is_none()
        );
    }

    #[test]
    fn protocol_serves_several_clients() {
        let mut p = Protocol::new();
        let hello = r#"{"jsonrpc":"2.0","id":1,"method":"session.hello","params":{"protocolVersion":"0.1"}}"#;
        let state = r#"{"jsonrpc":"2.0","id":2,"method":"plc.getState"}"#;
        assert!(p.handle(hello).unwrap().contains("result"));
        let other = p.connect();
        assert_ne!(other, 0);
        // The new client has to say hello itself.
        assert!(p.handle_from(other, state).unwrap().contains("error"));
        assert!(p.handle_from(other, hello).unwrap().contains("result"));
        assert!(p.handle_from(other, state).unwrap().contains("STOP"));
        p.disconnect(other);
        assert_eq!(p.handle_from(other, state), None);
        assert!(p.handle(state).unwrap().contains("STOP"));
    }

    #[test]
    fn outline_lists_interfaces() {
        let src = "TYPE Color : (Red, Green); END_TYPE
            VAR_GLOBAL Speed : INT; END_VAR
            FUNCTION_BLOCK Motor
            VAR_INPUT Start, Stop : BOOL; END_VAR
            VAR_OUTPUT Running : BOOL; END_VAR
            VAR Buf : ARRAY [1..3]  OF INT; END_VAR
            Running := (Start OR Running) AND NOT Stop;
            END_FUNCTION_BLOCK
            FUNCTION Scale : REAL VAR_INPUT X : INT; END_VAR Scale := X; END_FUNCTION
            PROGRAM Main VAR M1 : Motor; END_VAR M1(Start := TRUE); END_PROGRAM";
        let out: serde_json::Value = serde_json::from_str(&outline(src)).unwrap();
        assert_eq!(out["types"], serde_json::json!(["Color"]));
        assert_eq!(out["globals"][0]["name"], "Speed");
        let motor = &out["units"][0];
        assert_eq!(motor["kind"], "function_block");
        assert_eq!(motor["variables"][1]["name"], "Stop");
        assert_eq!(motor["variables"][1]["section"], "input");
        assert_eq!(motor["variables"][3]["type"], "ARRAY [1..3] OF INT");
        assert_eq!(out["units"][1]["returnType"], "REAL");
        assert_eq!(out["units"][2]["kind"], "program");
        // Broken parts are left out, the rest is still listed.
        let out: serde_json::Value = serde_json::from_str(&outline(
            "FUNCTION_BLOCK A VAR_INPUT X : BOOL; END_VAR X := ; END_FUNCTION_BLOCK",
        ))
        .unwrap();
        assert_eq!(out["units"][0]["variables"][0]["name"], "X");
    }

    #[test]
    fn check_reports_utf16_ranges() {
        assert_eq!(check("PROGRAM Main END_PROGRAM"), "[]");
        // 'ş', 'ı' and 'ğ' are 2 bytes in UTF-8 but 1 unit in UTF-16.
        let src = "PROGRAM Main // yaşlı değil\nX := 1;\nEND_PROGRAM";
        let out: serde_json::Value = serde_json::from_str(&check(src)).unwrap();
        let start = src.find('X').unwrap() - 3;
        assert_eq!(out[0]["from"], serde_json::json!(start));
        assert_eq!(out[0]["to"], serde_json::json!(start + 1));
        assert_eq!(out[0]["line"], serde_json::json!(2));
        assert_eq!(out[0]["message"], serde_json::json!("unknown variable 'X'"));
    }
}
