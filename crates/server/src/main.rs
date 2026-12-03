//! Native PLCloudSim process for Windows, macOS and Linux.
//!
//! For now this runs a built-in demo program for a few seconds and prints
//! the tag table. The WebSocket server that PLCloud connects to will live here.

use std::thread;
use std::time::{Duration, Instant};

use plcloudsim_core::{Plc, Program, ScanContext, Value};

/// Scan cycle time of the demo.
const CYCLE: Duration = Duration::from_millis(10);

/// Demo: blinks `Lamp` with a 1 s period (500 ms on / 500 ms off).
struct Blink {
    elapsed: Duration,
}

impl Program for Blink {
    fn startup(&mut self, ctx: &mut ScanContext<'_>) {
        ctx.tags.set("Lamp", Value::Bool(false));
    }

    fn scan(&mut self, ctx: &mut ScanContext<'_>) {
        self.elapsed += ctx.delta;
        if self.elapsed >= Duration::from_millis(500) {
            self.elapsed = Duration::ZERO;
            let lamp = ctx
                .tags
                .get("Lamp")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            ctx.tags.set("Lamp", Value::Bool(!lamp));
        }
    }
}

fn main() {
    println!("🧪 PLCloudSim {} (native)", env!("CARGO_PKG_VERSION"));

    let mut plc = Plc::new();
    plc.load_program(Box::new(Blink {
        elapsed: Duration::ZERO,
    }));
    plc.start();
    println!("▶️  RUN");

    let mut last = Instant::now();
    let mut last_lamp = None;
    while plc.uptime() < Duration::from_secs(3) {
        let now = Instant::now();
        plc.scan(now - last);
        last = now;

        let lamp = plc.tags().get("Lamp");
        if lamp != last_lamp {
            if let Some(value) = lamp {
                println!("   t={:>5} ms  Lamp = {value}", plc.uptime().as_millis());
            }
            last_lamp = lamp;
        }

        thread::sleep(CYCLE);
    }

    plc.stop();
    println!("⏹️  STOP after {} scans", plc.scan_count());
}
