//! Native PLCloudSim process for Windows, macOS and Linux.
//!
//! ```text
//! plcloudsim                  run the built-in blink demo
//! plcloudsim program.st       compile and run a Structured Text program
//! ```
//!
//! For now it runs the program for a few seconds, prints BOOL tag changes and
//! the final tag table. The WebSocket server that PLCloud connects to will
//! live here.

use std::process::ExitCode;
use std::time::{Duration, Instant};
use std::{env, fs, thread};

use plcloudsim_compiler::StProgram;
use plcloudsim_core::{Plc, Value};

/// Scan cycle time.
const CYCLE: Duration = Duration::from_millis(10);
/// How long to run before stopping.
const RUN_TIME: Duration = Duration::from_secs(3);

const DEMO: &str = include_str!("../../../examples/blink.st");

fn main() -> ExitCode {
    println!("🧪 PLCloudSim {} (native)", env!("CARGO_PKG_VERSION"));

    let (path, source) = match env::args().nth(1) {
        Some(path) => match fs::read_to_string(&path) {
            Ok(source) => (path, source),
            Err(err) => {
                eprintln!("❌ cannot read {path}: {err}");
                return ExitCode::FAILURE;
            }
        },
        None => {
            println!("ℹ️  No program given, running the built-in demo.");
            println!("   Usage: plcloudsim <program.st>");
            ("blink.st (built-in)".to_string(), DEMO.to_string())
        }
    };

    let program = match StProgram::compile(&source) {
        Ok(program) => program,
        Err(errors) => {
            for error in &errors {
                eprintln!("{path}:{error}");
            }
            eprintln!("❌ {} error(s)", errors.len());
            return ExitCode::FAILURE;
        }
    };
    println!(
        "✅ Compiled {path}: PROGRAM {} with {} variables",
        program.program().name,
        program.program().vars.len()
    );

    run(program);
    ExitCode::SUCCESS
}

fn run(program: StProgram) {
    let mut plc = Plc::new();
    plc.load_program(Box::new(program));
    plc.start();
    println!("▶️  RUN");

    let mut previous = plc.tags().clone();
    let mut last = Instant::now();

    while plc.uptime() < RUN_TIME {
        thread::sleep(CYCLE);
        let now = Instant::now();
        plc.scan(now - last);
        last = now;

        for (name, value) in plc.tags().iter() {
            if matches!(value, Value::Bool(_)) && previous.get(name) != Some(value) {
                println!("   t={:>5} ms  {name} = {value}", plc.uptime().as_millis());
            }
        }
        previous = plc.tags().clone();
    }

    plc.stop();
    println!("⏹️  STOP after {} scans", plc.scan_count());
    println!("📋 Tags:");
    for (name, value) in plc.tags().iter() {
        println!("   {name:<12} {:<5} {value}", value.type_name());
    }
}
