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
pub mod located;
mod parser;
mod runtime;

pub use diagnostic::{Diagnostic, Span};
pub use ir::{CompiledProgram, Elem, TagInfo};
pub use runtime::StProgram;

/// Standard function blocks (TON, TOF, TP, CTU, CTD, CTUD, R_TRIG, F_TRIG,
/// SR, RS), written in Structured Text and compiled with every program.
pub const STDLIB: &str = include_str!("stdlib.st");

/// Parses Structured Text without type checking, e.g. to read the
/// interfaces of the units in a file. Syntax errors are skipped: the result
/// holds everything that could be parsed.
pub fn parse(source: &str) -> ast::SourceFile {
    let mut diagnostics = diagnostic::Diagnostics::default();
    let tokens = lexer::lex(source, &mut diagnostics);
    parser::parse(&tokens, &mut diagnostics)
}

/// Compiles Structured Text source code.
///
/// Returns every problem found, sorted by position, if the program is invalid.
pub fn compile(source: &str) -> Result<CompiledProgram, Vec<Diagnostic>> {
    let mut lib_diagnostics = diagnostic::Diagnostics::default();
    let lib_tokens = lexer::lex(STDLIB, &mut lib_diagnostics);
    let lib = parser::parse(&lib_tokens, &mut lib_diagnostics);
    debug_assert!(
        lib_diagnostics.is_empty(),
        "the standard library must parse"
    );

    let mut diagnostics = diagnostic::Diagnostics::default();
    let tokens = lexer::lex(source, &mut diagnostics);
    let user = parser::parse(&tokens, &mut diagnostics);
    let program = check::check(&[&lib, &user], &mut diagnostics);

    match program {
        Some(program) if diagnostics.is_empty() => Ok(program),
        _ => Err(diagnostics.finish(source)),
    }
}
