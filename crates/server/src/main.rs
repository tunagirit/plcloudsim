//! Native PLCloudSim process for Windows, macOS and Linux.
//!
//! ```text
//! plcloudsim [serve] [options] [program.st]   WebSocket server for PLCloud (default)
//! plcloudsim run <program.st> [--seconds N]   run a program in the console
//! plcloudsim check <program.st>               only compile, report errors
//! ```

mod server;

use std::net::IpAddr;
use std::process::ExitCode;
use std::time::{Duration, Instant};
use std::{env, fs, thread};

use plcloudsim_compiler::StProgram;
use plcloudsim_core::{Plc, PlcState, Value};

const DEMO: &str = include_str!("../../../examples/blink.st");

const HELP: &str = "\
PLCloudSim - virtual PLC for IEC 61131-3 programs

USAGE:
    plcloudsim [serve] [OPTIONS] [PROGRAM.st]   start the WebSocket server (default)
    plcloudsim run [PROGRAM.st] [--seconds N]   run a program in the console
    plcloudsim check <PROGRAM.st>               compile only and report errors

SERVE OPTIONS:
    --port <PORT>            port to listen on [default: 7461]
    --host <ADDRESS>         address to listen on [default: 127.0.0.1]
                             (0.0.0.0 accepts other computers - there is no authentication yet!)
    --allow-origin <ORIGIN>  also accept browser connections from this origin,
                             e.g. https://plcloud.example.com (repeatable, '*' allows all)
    --cycle <MS>             scan cycle time in milliseconds [default: 10]
    --start                  switch to RUN right after loading PROGRAM.st

    -h, --help               print this help
    -V, --version            print the version

Endpoint: ws://<host>:<port>/v0 (protocol: docs/protocol.md)
";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("-h" | "--help" | "help") => {
            print!("{HELP}");
            Ok(())
        }
        Some("-V" | "--version") => {
            println!("plcloudsim {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("run") => run_command(&args[1..]),
        Some("check") => check_command(&args[1..]),
        Some("serve") => serve_command(&args[1..]),
        _ => serve_command(&args),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("❌ {message}");
            ExitCode::FAILURE
        }
    }
}

fn read_source(path: &str) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))
}

/// Prints compile errors as `file:line:column: message`.
fn print_errors(path: &str, errors: &[impl std::fmt::Display]) -> String {
    for error in errors {
        eprintln!("{path}:{error}");
    }
    format!("{} error(s)", errors.len())
}

fn value_of<'a>(args: &'a [String], i: &mut usize, flag: &str) -> Result<&'a str, String> {
    *i += 1;
    args.get(*i)
        .map(String::as_str)
        .ok_or_else(|| format!("{flag} needs a value (see --help)"))
}

fn serve_command(args: &[String]) -> Result<(), String> {
    let mut config = server::Config::default();
    let mut program: Option<String> = None;
    let mut start = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--port" => {
                let v = value_of(args, &mut i, "--port")?;
                config.port = v.parse().map_err(|_| format!("invalid port '{v}'"))?;
            }
            "--host" => {
                let v = value_of(args, &mut i, "--host")?;
                config.host = v
                    .parse::<IpAddr>()
                    .map_err(|_| format!("invalid address '{v}'"))?;
            }
            "--allow-origin" => {
                let v = value_of(args, &mut i, "--allow-origin")?;
                config
                    .allowed_origins
                    .push(v.trim_end_matches('/').to_string());
            }
            "--cycle" => {
                let v = value_of(args, &mut i, "--cycle")?;
                let ms: u64 = v
                    .parse()
                    .ok()
                    .filter(|ms| (1..=10_000).contains(ms))
                    .ok_or_else(|| format!("invalid cycle time '{v}' (1 to 10000 ms)"))?;
                config.cycle = Duration::from_millis(ms);
            }
            "--start" => start = true,
            flag if flag.starts_with('-') => {
                return Err(format!("unknown option '{flag}' (see --help)"));
            }
            path if program.is_none() => program = Some(path.to_string()),
            extra => return Err(format!("unexpected argument '{extra}' (see --help)")),
        }
        i += 1;
    }

    let mut hub = plcloudsim_protocol::Hub::new();
    if let Some(path) = &program {
        let source = read_source(path)?;
        let tags = hub
            .load_st(None, &source)
            .map_err(|errors| print_errors(path, &errors))?;
        println!("✅ Loaded {path} ({tags} tags)");
        if start {
            hub.start();
            println!("▶️  RUN");
        }
    } else if start {
        return Err("--start needs a program".to_string());
    }

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("cannot start the async runtime: {e}"))?;
    runtime.block_on(server::serve(config, hub))
}

fn check_command(args: &[String]) -> Result<(), String> {
    let [path] = args else {
        return Err("usage: plcloudsim check <PROGRAM.st>".to_string());
    };
    let source = read_source(path)?;
    let program = StProgram::compile(&source).map_err(|errors| print_errors(path, &errors))?;
    println!(
        "✅ {path}: PROGRAM {} with {} tags",
        program.program().name,
        program.program().tags.len()
    );
    Ok(())
}

/// Runs a program for a few seconds and prints BOOL changes and the final tags.
fn run_command(args: &[String]) -> Result<(), String> {
    let mut path: Option<&str> = None;
    let mut seconds = 3.0_f64;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--seconds" => {
                let v = value_of(args, &mut i, "--seconds")?;
                seconds = v
                    .parse()
                    .ok()
                    .filter(|s: &f64| *s > 0.0 && s.is_finite())
                    .ok_or_else(|| format!("invalid duration '{v}'"))?;
            }
            p if path.is_none() && !p.starts_with('-') => path = Some(p),
            other => return Err(format!("unexpected argument '{other}' (see --help)")),
        }
        i += 1;
    }

    println!("🧪 PLCloudSim {} (native)", env!("CARGO_PKG_VERSION"));
    let (path, source) = match path {
        Some(p) => (p.to_string(), read_source(p)?),
        None => {
            println!("ℹ️  No program given, running the built-in blink demo.");
            ("blink.st (built-in)".to_string(), DEMO.to_string())
        }
    };
    let program = StProgram::compile(&source).map_err(|errors| print_errors(&path, &errors))?;
    println!(
        "✅ Compiled {path}: PROGRAM {} with {} tags",
        program.program().name,
        program.program().tags.len()
    );

    const CYCLE: Duration = Duration::from_millis(10);
    let run_time = Duration::from_secs_f64(seconds);
    let mut plc = Plc::new();
    plc.load_program(Box::new(program));
    plc.start();
    println!("▶️  RUN");

    let mut previous = plc.tags().clone();
    let mut last = Instant::now();
    while plc.uptime() < run_time && plc.state() == PlcState::Run {
        thread::sleep(CYCLE);
        let now = Instant::now();
        plc.scan(now - last);
        last = now;

        for (name, value) in plc.tags().iter() {
            // Only top-level BOOLs, to keep the output short.
            let top_level = !name.contains(['.', '[']);
            if top_level && matches!(value, Value::Bool(_)) && previous.get(name) != Some(value) {
                println!("   t={:>5} ms  {name} = {value}", plc.uptime().as_millis());
            }
        }
        previous = plc.tags().clone();
    }

    if let Some(fault) = plc.fault() {
        println!("💥 FAULT after {} scans: {fault}", plc.scan_count());
    } else {
        plc.stop();
        println!("⏹️  STOP after {} scans", plc.scan_count());
    }
    println!("📋 Tags:");
    for (name, value) in plc.tags().iter() {
        println!("   {name:<16} {:<6} {value}", value.type_name());
    }
    Ok(())
}
