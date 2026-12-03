use plcloudsim_core::{Program, ScanContext, Value};

use crate::Diagnostic;
use crate::exec;
use crate::ir::{CompiledProgram, Type};

/// A compiled Structured Text program that runs on a [`plcloudsim_core::Plc`].
///
/// Every declared variable is exposed as a tag with the same name, so it can
/// be monitored, written and (later) forced from outside.
pub struct StProgram {
    program: CompiledProgram,
    slots: Vec<Value>,
}

impl StProgram {
    /// Compiles Structured Text source into a runnable program.
    pub fn compile(source: &str) -> Result<Self, Vec<Diagnostic>> {
        crate::compile(source).map(Self::new)
    }

    pub fn new(program: CompiledProgram) -> Self {
        let slots = program.vars.iter().map(|v| v.init).collect();
        Self { program, slots }
    }

    pub fn program(&self) -> &CompiledProgram {
        &self.program
    }
}

impl Program for StProgram {
    /// Initializes all variables with their declared initial values.
    fn startup(&mut self, ctx: &mut ScanContext<'_>) {
        for (slot, var) in self.slots.iter_mut().zip(&self.program.vars) {
            *slot = var.init;
            ctx.tags.set(var.name.clone(), var.init);
        }
    }

    fn scan(&mut self, ctx: &mut ScanContext<'_>) {
        // Pick up values written from outside since the last scan.
        for (slot, var) in self.slots.iter_mut().zip(&self.program.vars) {
            if let Some(value) = ctx.tags.get(&var.name).filter(|v| Type::of(v) == var.ty) {
                *slot = value;
            }
        }

        exec::run(&self.program.body, &mut self.slots);

        for (slot, var) in self.slots.iter().zip(&self.program.vars) {
            if !ctx.tags.update(&var.name, *slot) {
                ctx.tags.set(var.name.clone(), *slot);
            }
        }
    }
}
