//! # plcloudsim-core
//!
//! Platform-independent runtime core of PLCloudSim.
//!
//! This crate has no platform-specific dependencies, so the same code runs
//! natively (Windows, macOS, Linux) and in the browser through WebAssembly.
//!
//! Time is never read from the system clock here. Every scan receives the
//! elapsed time from the host, which keeps the simulation deterministic and
//! portable (there is no `std::time::Instant` on `wasm32-unknown-unknown`).

mod plc;
mod tags;
mod value;

pub use plc::{Plc, PlcState, Program, ScanContext};
pub use tags::TagTable;
pub use value::{Value, format_duration};
