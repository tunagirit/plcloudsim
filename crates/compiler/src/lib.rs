//! # plcloudsim-compiler
//!
//! IEC 61131-3 Structured Text (ST / SCL) compiler for PLCloudSim.
//!
//! The pipeline is:
//!
//! ```text
//! source ──► lexer ──► parser ──► type checker ──► CompiledProgram ──► StProgram (runs on the PLC)
//!            tokens     AST        typed IR
//! ```
//!
//! All stages collect errors instead of stopping at the first one, and every
//! error carries a line and column so editors can underline it.
//!
//! ```
//! use plcloudsim_compiler::StProgram;
//!
//! let program = StProgram::compile(
//!     "PROGRAM Main
//!      VAR Lamp : BOOL; END_VAR
//!          Lamp := NOT Lamp;
//!      END_PROGRAM",
//! )
//! .expect("valid program");
//! assert_eq!(program.program().name, "Main");
//! ```
//!
//! See `docs/structured-text.md` for the supported language subset.

pub mod ast;
mod check;
mod diagnostic;
mod exec;
pub mod ir;
mod lexer;
mod parser;
mod runtime;

pub use diagnostic::{Diagnostic, Span};
pub use ir::{CompiledProgram, Type};
pub use runtime::StProgram;

/// Compiles Structured Text source code.
///
/// Returns every problem found, sorted by position, if the program is invalid.
pub fn compile(source: &str) -> Result<CompiledProgram, Vec<Diagnostic>> {
    let mut diagnostics = diagnostic::Diagnostics::default();
    let tokens = lexer::lex(source, &mut diagnostics);
    let ast = parser::parse(&tokens, &mut diagnostics);
    let program = ast.map(|ast| check::check(&ast, &mut diagnostics));

    match program {
        Some(program) if diagnostics.is_empty() => Ok(program),
        _ => Err(diagnostics.finish(source)),
    }
}
