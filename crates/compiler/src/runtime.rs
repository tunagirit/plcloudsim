use plcloudsim_core::{Program, ScanContext, Value};

use crate::Diagnostic;
use crate::exec::Machine;
use crate::ir::CompiledProgram;

/// A compiled Structured Text program that runs on a [`plcloudsim_core::Plc`].
///
/// Every elementary variable (including array elements, structure fields and
/// the inputs/outputs of function block instances) is exposed as a tag, e.g.
/// `Lamp`, `Buffer[3]`, `Motor.Speed` or `Timer1.ET`.
pub struct StProgram {
    program: CompiledProgram,
    mem: Vec<Value>,
    initialized: bool,
    /// The value last written to each tag, to tell writes from outside.
    published: Vec<Value>,
}

impl StProgram {
    /// Compiles Structured Text source into a runnable program.
    pub fn compile(source: &str) -> Result<Self, Vec<Diagnostic>> {
        crate::compile(source).map(Self::new)
    }

    pub fn new(program: CompiledProgram) -> Self {
        let mem = program.image.clone();
        let published = program.tags.iter().map(|t| mem[t.slot].clone()).collect();
        Self {
            program,
            mem,
            initialized: false,
            published,
        }
    }

    pub fn program(&self) -> &CompiledProgram {
        &self.program
    }

    fn write_tags(&mut self, ctx: &mut ScanContext<'_>) {
        for (tag, published) in self.program.tags.iter().zip(&mut self.published) {
            let value = &self.mem[tag.slot];
            if !ctx.tags.update(&tag.name, value.clone()) {
                ctx.tags.set(tag.name.clone(), value.clone());
            }
            published.clone_from(value);
        }
    }

    /// Located variables with an initial value share it with the variables overlapping them.
    fn share_initial_values(&mut self) {
        for (k, l) in self.program.located.iter().enumerate() {
            if self.program.image[l.slot] != l.elem.default_value() {
                crate::located::propagate(&self.program.located, k, &mut self.mem);
            }
        }
    }
}

impl Program for StProgram {
    /// Initializes the variables. `RETAIN` variables keep their values when
    /// the PLC is restarted after the first start.
    fn startup(&mut self, ctx: &mut ScanContext<'_>) {
        if self.initialized {
            for (slot, value) in self.program.image.iter().enumerate() {
                if !self.program.retain[slot] {
                    self.mem[slot] = value.clone();
                }
            }
        } else {
            self.mem = self.program.image.clone();
            self.initialized = true;
        }
        self.share_initial_values();
        self.write_tags(ctx);
    }

    fn scan(&mut self, ctx: &mut ScanContext<'_>) -> Result<(), String> {
        // Pick up values written from outside since the last scan.
        for (tag, published) in self.program.tags.iter().zip(&self.published) {
            if let Some(value) = ctx.tags.get(&tag.name)
                && tag.elem.matches(value)
                && value != published
            {
                self.mem[tag.slot] = value.clone();
                self.program.written(tag.slot, &mut self.mem);
            }
        }

        let now_ms = i64::try_from(ctx.uptime.as_millis()).unwrap_or(i64::MAX);
        let result = Machine::new(&self.program, &mut self.mem, now_ms).run_program();
        self.mem.truncate(self.program.static_size);
        self.write_tags(ctx);
        result
    }
}
