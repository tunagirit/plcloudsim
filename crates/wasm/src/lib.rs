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

    /// Reads an INT, DINT or REAL tag as a number.
    /// Returns `undefined` if it is missing or a BOOL.
    #[wasm_bindgen(js_name = getNumber)]
    pub fn get_number(&self, name: &str) -> Option<f64> {
        match self.plc.tags().get(name)? {
            Value::Int(v) => Some(v.into()),
            Value::DInt(v) => Some(v.into()),
            Value::Real(v) => Some(v.into()),
            Value::Bool(_) => None,
        }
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
    }

    #[test]
    fn bool_tags_round_trip() {
        let mut sim = Simulator::new();
        sim.set_bool("Start_Button", true);
        assert_eq!(sim.get_bool("Start_Button"), Some(true));
        assert_eq!(sim.get_bool("Missing"), None);
    }
}
