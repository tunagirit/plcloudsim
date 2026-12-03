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
}
