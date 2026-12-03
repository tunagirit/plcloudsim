use std::time::Duration;

use crate::TagTable;

/// Operating state of the virtual PLC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlcState {
    /// Program is loaded (or not) but not executing.
    Stop,
    /// Program executes on every scan.
    Run,
    /// The program hit a runtime error (see [`Plc::fault`]) and stopped.
    /// Calling [`Plc::start`] clears the fault and restarts.
    Fault,
}

/// Data a program can access during one scan.
pub struct ScanContext<'a> {
    /// Tag table of the PLC.
    pub tags: &'a mut TagTable,
    /// Time elapsed since the previous scan.
    pub delta: Duration,
    /// Total runtime since the PLC entered RUN.
    pub uptime: Duration,
}

/// A program the PLC executes cyclically (comparable to a cyclic task).
pub trait Program: Send {
    /// Called when the PLC goes from STOP to RUN (startup task).
    fn startup(&mut self, _ctx: &mut ScanContext<'_>) {}

    /// Called on every scan while the PLC is in RUN (cyclic task).
    ///
    /// Returning an error (e.g. an array index out of bounds) puts the PLC
    /// into [`PlcState::Fault`], like a real CPU going to STOP.
    fn scan(&mut self, ctx: &mut ScanContext<'_>) -> Result<(), String>;
}

/// The virtual PLC.
pub struct Plc {
    state: PlcState,
    tags: TagTable,
    program: Option<Box<dyn Program>>,
    scan_count: u64,
    uptime: Duration,
    fault: Option<String>,
}

impl Default for Plc {
    fn default() -> Self {
        Self::new()
    }
}

impl Plc {
    /// Creates a PLC in STOP with no program loaded.
    pub fn new() -> Self {
        Self {
            state: PlcState::Stop,
            tags: TagTable::new(),
            program: None,
            scan_count: 0,
            uptime: Duration::ZERO,
            fault: None,
        }
    }

    /// Loads a program. The PLC is put into STOP first, like a real download,
    /// and the tag table is cleared.
    pub fn load_program(&mut self, program: Box<dyn Program>) {
        self.stop();
        self.fault = None;
        self.tags = TagTable::new();
        self.program = Some(program);
    }

    /// Switches to RUN and executes the startup routine once.
    /// Clears a previous fault.
    pub fn start(&mut self) {
        if self.state == PlcState::Run {
            return;
        }
        self.state = PlcState::Run;
        self.fault = None;
        self.scan_count = 0;
        self.uptime = Duration::ZERO;

        if let Some(program) = self.program.as_mut() {
            let mut ctx = ScanContext {
                tags: &mut self.tags,
                delta: Duration::ZERO,
                uptime: Duration::ZERO,
            };
            program.startup(&mut ctx);
        }
    }

    /// Switches to STOP. Tag values are kept.
    pub fn stop(&mut self) {
        self.state = PlcState::Stop;
    }

    /// Runs one scan cycle. `delta` is the time since the previous scan,
    /// supplied by the host (native timer or browser animation frame).
    ///
    /// Does nothing unless the PLC is in RUN.
    pub fn scan(&mut self, delta: Duration) {
        if self.state != PlcState::Run {
            return;
        }
        self.uptime += delta;
        self.scan_count += 1;

        if let Some(program) = self.program.as_mut() {
            let mut ctx = ScanContext {
                tags: &mut self.tags,
                delta,
                uptime: self.uptime,
            };
            if let Err(message) = program.scan(&mut ctx) {
                self.state = PlcState::Fault;
                self.fault = Some(message);
            }
        }
    }

    /// Current operating state.
    pub fn state(&self) -> PlcState {
        self.state
    }

    /// The runtime error that caused [`PlcState::Fault`], if any.
    pub fn fault(&self) -> Option<&str> {
        self.fault.as_deref()
    }

    /// Number of scans since the last STOP → RUN transition.
    pub fn scan_count(&self) -> u64 {
        self.scan_count
    }

    /// Runtime since the last STOP → RUN transition.
    pub fn uptime(&self) -> Duration {
        self.uptime
    }

    /// Read access to the tag table.
    pub fn tags(&self) -> &TagTable {
        &self.tags
    }

    /// Write access to the tag table (for forcing values or simulating inputs).
    pub fn tags_mut(&mut self) -> &mut TagTable {
        &mut self.tags
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Value;

    /// Toggles `Lamp` every scan and counts scans in `Counter`.
    struct Toggle;

    impl Program for Toggle {
        fn startup(&mut self, ctx: &mut ScanContext<'_>) {
            ctx.tags.set("Lamp", Value::Bool(false));
            ctx.tags.set("Counter", Value::DInt(0));
        }

        fn scan(&mut self, ctx: &mut ScanContext<'_>) -> Result<(), String> {
            let lamp = ctx
                .tags
                .get("Lamp")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            ctx.tags.set("Lamp", Value::Bool(!lamp));

            if let Some(Value::DInt(n)) = ctx.tags.get("Counter") {
                let n = *n;
                ctx.tags.set("Counter", Value::DInt(n + 1));
            }
            Ok(())
        }
    }

    /// Fails on the third scan.
    struct FailsLater;

    impl Program for FailsLater {
        fn scan(&mut self, ctx: &mut ScanContext<'_>) -> Result<(), String> {
            if ctx.uptime >= Duration::from_millis(30) {
                return Err("boom".into());
            }
            Ok(())
        }
    }

    const MS10: Duration = Duration::from_millis(10);

    #[test]
    fn does_not_scan_in_stop() {
        let mut plc = Plc::new();
        plc.load_program(Box::new(Toggle));
        plc.scan(MS10);

        assert_eq!(plc.state(), PlcState::Stop);
        assert_eq!(plc.scan_count(), 0);
        assert!(plc.tags().is_empty());
    }

    #[test]
    fn runs_startup_then_scans() {
        let mut plc = Plc::new();
        plc.load_program(Box::new(Toggle));
        plc.start();

        assert_eq!(plc.tags().get("Lamp"), Some(&Value::Bool(false)));

        plc.scan(MS10);
        plc.scan(MS10);
        plc.scan(MS10);

        assert_eq!(plc.scan_count(), 3);
        assert_eq!(plc.uptime(), Duration::from_millis(30));
        assert_eq!(plc.tags().get("Lamp"), Some(&Value::Bool(true)));
        assert_eq!(plc.tags().get("Counter"), Some(&Value::DInt(3)));
    }

    #[test]
    fn loading_a_program_stops_the_plc() {
        let mut plc = Plc::new();
        plc.start();
        plc.load_program(Box::new(Toggle));

        assert_eq!(plc.state(), PlcState::Stop);
    }

    #[test]
    fn stop_keeps_tag_values() {
        let mut plc = Plc::new();
        plc.load_program(Box::new(Toggle));
        plc.start();
        plc.scan(MS10);
        plc.stop();

        assert_eq!(plc.tags().get("Counter"), Some(&Value::DInt(1)));
    }

    #[test]
    fn runtime_error_faults_the_plc_and_start_clears_it() {
        let mut plc = Plc::new();
        plc.load_program(Box::new(FailsLater));
        plc.start();
        for _ in 0..5 {
            plc.scan(MS10);
        }

        assert_eq!(plc.state(), PlcState::Fault);
        assert_eq!(plc.fault(), Some("boom"));
        assert_eq!(plc.scan_count(), 3, "no scans after the fault");

        plc.start();
        assert_eq!(plc.state(), PlcState::Run);
        assert_eq!(plc.fault(), None);
    }
}
