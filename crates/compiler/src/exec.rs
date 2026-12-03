//! Executes the typed IR.
//!
//! Arithmetic follows common PLC behaviour:
//! - integer overflow wraps around (32767 + 1 = -32768 for INT),
//! - integer division or MOD by zero gives 0 instead of stopping the PLC,
//! - REAL → integer conversion rounds half to even and saturates.
//!
//! Real run-time errors (array index out of bounds, endless loops, runaway
//! recursion) stop the scan with a fault message.

use plcloudsim_core::Value;

use crate::ast::{BinaryOp, UnaryOp};
use crate::ir::{Addr, Builtin, CompiledProgram, Elem, Expr, ExprKind, OutputBinding, Stmt, Store};

/// Maximum loop iterations per scan before the watchdog stops the PLC.
pub const WATCHDOG_ITERATIONS: u64 = 1_000_000;
/// Maximum nesting of function and function block calls.
pub const MAX_CALL_DEPTH: usize = 256;

pub type Fault = String;

const CHECKED: &str = "the type checker guarantees operand types";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flow {
    Next,
    Exit,
    Continue,
    Return,
}

pub struct Machine<'p> {
    prog: &'p CompiledProgram,
    mem: &'p mut Vec<Value>,
    now_ms: i64,
    iterations: u64,
    depth: usize,
}

impl<'p> Machine<'p> {
    pub fn new(prog: &'p CompiledProgram, mem: &'p mut Vec<Value>, now_ms: i64) -> Self {
        Self {
            prog,
            mem,
            now_ms,
            iterations: 0,
            depth: 0,
        }
    }

    /// Runs the program body once (one scan).
    pub fn run_program(&mut self) -> Result<(), Fault> {
        let prog = self.prog;
        let base = prog.program_base;
        for (offset, value) in &prog.program_temps {
            self.mem[base + offset] = value.clone();
        }
        self.block(&prog.body, base)?;
        self.mem.truncate(prog.static_size);
        Ok(())
    }

    fn tick(&mut self) -> Result<(), Fault> {
        self.iterations += 1;
        if self.iterations > WATCHDOG_ITERATIONS {
            return Err(format!(
                "watchdog: loops ran more than {WATCHDOG_ITERATIONS} iterations in one scan"
            ));
        }
        Ok(())
    }

    fn enter(&mut self) -> Result<(), Fault> {
        self.depth += 1;
        if self.depth > MAX_CALL_DEPTH {
            return Err(format!(
                "call depth exceeded {MAX_CALL_DEPTH} (endless recursion?)"
            ));
        }
        Ok(())
    }

    fn block(&mut self, stmts: &[Stmt], base: usize) -> Result<Flow, Fault> {
        for stmt in stmts {
            let flow = self.stmt(stmt, base)?;
            if flow != Flow::Next {
                return Ok(flow);
            }
        }
        Ok(Flow::Next)
    }

    fn truthy(&mut self, e: &Expr, base: usize) -> Result<bool, Fault> {
        Ok(self.eval(e, base)? == Value::Bool(true))
    }

    /// Runs a loop body and decides whether the loop goes on.
    fn loop_body(&mut self, body: &[Stmt], base: usize) -> Result<Option<Flow>, Fault> {
        self.tick()?;
        Ok(match self.block(body, base)? {
            Flow::Exit => Some(Flow::Next),
            Flow::Return => Some(Flow::Return),
            Flow::Next | Flow::Continue => None,
        })
    }

    fn stmt(&mut self, stmt: &Stmt, base: usize) -> Result<Flow, Fault> {
        match stmt {
            Stmt::Assign {
                target,
                value,
                max_len,
            } => {
                let v = self.eval(value, base)?;
                let at = self.addr(target, base)?;
                self.mem[at] = fit(v, *max_len);
                self.prog.written(at, self.mem);
            }
            Stmt::Copy {
                target,
                source,
                size,
            } => {
                let from = self.addr(source, base)?;
                let to = self.addr(target, base)?;
                let data: Vec<Value> = self.mem[from..from + size].to_vec();
                self.mem[to..to + size].clone_from_slice(&data);
            }
            Stmt::If {
                branches,
                else_body,
            } => {
                for (cond, body) in branches {
                    if self.truthy(cond, base)? {
                        return self.block(body, base);
                    }
                }
                return self.block(else_body, base);
            }
            Stmt::Case {
                selector,
                arms,
                else_body,
            } => {
                let value = to_i128(&self.eval(selector, base)?);
                for (ranges, body) in arms {
                    if ranges.iter().any(|&(lo, hi)| lo <= value && value <= hi) {
                        return self.block(body, base);
                    }
                }
                return self.block(else_body, base);
            }
            Stmt::For {
                var,
                var_ty,
                start,
                end,
                step,
                body,
            } => {
                let first = self.eval(start, base)?;
                let at = self.addr(var, base)?;
                self.mem[at] = first;
                let end = to_i128(&self.eval(end, base)?);
                let step = match step {
                    Some(step) => to_i128(&self.eval(step, base)?),
                    None => 1,
                };
                if step == 0 {
                    return Err("FOR loop step is 0".to_string());
                }
                loop {
                    let at = self.addr(var, base)?;
                    let i = to_i128(&self.mem[at]);
                    if (step > 0 && i > end) || (step < 0 && i < end) {
                        break;
                    }
                    if let Some(flow) = self.loop_body(body, base)? {
                        return Ok(flow);
                    }
                    let at = self.addr(var, base)?;
                    let next = to_i128(&self.mem[at]) + step;
                    let (lo, hi) = var_ty.int_range().expect(CHECKED);
                    if next < lo || next > hi {
                        break;
                    }
                    self.mem[at] = int_value(next, *var_ty);
                }
            }
            Stmt::While { cond, body } => {
                while self.truthy(cond, base)? {
                    if let Some(flow) = self.loop_body(body, base)? {
                        return Ok(flow);
                    }
                }
            }
            Stmt::Repeat { body, until } => loop {
                if let Some(flow) = self.loop_body(body, base)? {
                    return Ok(flow);
                }
                if self.truthy(until, base)? {
                    break;
                }
            },
            Stmt::Exit => return Ok(Flow::Exit),
            Stmt::Continue => return Ok(Flow::Continue),
            Stmt::Return => return Ok(Flow::Return),
            Stmt::CallFb {
                fb,
                instance,
                inputs,
                outputs,
            } => {
                let inst = self.addr(instance, base)?;
                for input in inputs {
                    let v = self.eval(&input.value, base)?;
                    self.mem[inst + input.offset] = fit(v, input.max_len);
                }
                self.call_fb(*fb, inst)?;
                let values: Vec<Value> = outputs
                    .iter()
                    .map(|o| self.mem[inst + o.offset].clone())
                    .collect();
                self.bind_outputs(outputs, values, base)?;
            }
            Stmt::Eval(e) => {
                self.eval(e, base)?;
            }
            Stmt::Block(body) => return self.block(body, base),
        }
        Ok(Flow::Next)
    }

    fn bind_outputs(
        &mut self,
        outputs: &[OutputBinding],
        values: Vec<Value>,
        base: usize,
    ) -> Result<(), Fault> {
        for (output, value) in outputs.iter().zip(values) {
            let at = self.addr(&output.target, base)?;
            self.mem[at] = fit(convert(value, output.elem), output.max_len);
            self.prog.written(at, self.mem);
        }
        Ok(())
    }

    fn call_fb(&mut self, fb: usize, inst: usize) -> Result<(), Fault> {
        let prog = self.prog;
        let code = &prog.function_blocks[fb];
        self.enter()?;
        for (offset, value) in &code.temps {
            self.mem[inst + offset] = value.clone();
        }
        self.block(&code.body, inst)?;
        self.depth -= 1;
        Ok(())
    }

    fn call_function(
        &mut self,
        func: usize,
        inputs: &[Store],
        outputs: &[OutputBinding],
        base: usize,
    ) -> Result<Value, Fault> {
        let prog = self.prog;
        let code = &prog.functions[func];

        // Arguments are evaluated in the caller's frame.
        let mut args = Vec::with_capacity(inputs.len());
        for input in inputs {
            args.push(fit(self.eval(&input.value, base)?, input.max_len));
        }

        self.enter()?;
        let frame = self.mem.len();
        self.mem.extend(code.frame.iter().cloned());
        for (input, value) in inputs.iter().zip(args) {
            self.mem[frame + input.offset] = value;
        }

        let flow = self.block(&code.body, frame);
        let result = code.result.map(|r| self.mem[frame + r].clone());
        let values: Vec<Value> = outputs
            .iter()
            .map(|o| self.mem[frame + o.offset].clone())
            .collect();
        self.mem.truncate(frame);
        self.depth -= 1;
        flow?;

        self.bind_outputs(outputs, values, base)?;
        Ok(result.unwrap_or(Value::Bool(false)))
    }

    fn addr(&mut self, a: &Addr, base: usize) -> Result<usize, Fault> {
        let mut at = if a.global { 0 } else { base } + a.offset;
        for term in &a.index {
            let i = to_i128(&self.eval(&term.expr, base)?);
            if i < term.lower || i > term.upper {
                return Err(format!(
                    "array index {i} is out of bounds {}..{}",
                    term.lower, term.upper
                ));
            }
            at += usize::try_from(i - term.lower).expect("in bounds") * term.stride;
        }
        Ok(at)
    }

    pub fn eval(&mut self, e: &Expr, base: usize) -> Result<Value, Fault> {
        Ok(match &e.kind {
            ExprKind::Const(v) => v.clone(),
            ExprKind::Load(a) => {
                let at = self.addr(a, base)?;
                self.mem[at].clone()
            }
            ExprKind::Convert(inner) => convert(self.eval(inner, base)?, e.ty),
            ExprKind::Unary(op, inner) => unary(*op, self.eval(inner, base)?),
            ExprKind::Binary(op, a, b) => {
                let l = self.eval(a, base)?;
                let r = self.eval(b, base)?;
                binary(*op, l, r)
            }
            ExprKind::TimeScale { op, time, factor } => {
                let Value::Time(t) = self.eval(time, base)? else {
                    unreachable!("{CHECKED}")
                };
                let f = to_f64(&self.eval(factor, base)?);
                let t = t as f64;
                Value::Time(match op {
                    BinaryOp::Mul => (t * f).round() as i64,
                    _ if f == 0.0 => 0,
                    _ => (t / f).round() as i64,
                })
            }
            ExprKind::Call {
                func,
                inputs,
                outputs,
            } => self.call_function(*func, inputs, outputs, base)?,
            ExprKind::Builtin(b, args) => {
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    values.push(self.eval(arg, base)?);
                }
                self.builtin(*b, values)?
            }
        })
    }

    fn builtin(&mut self, b: Builtin, mut v: Vec<Value>) -> Result<Value, Fault> {
        use Builtin as B;
        Ok(match b {
            B::Abs => match v.remove(0) {
                Value::SInt(x) => Value::SInt(x.wrapping_abs()),
                Value::Int(x) => Value::Int(x.wrapping_abs()),
                Value::DInt(x) => Value::DInt(x.wrapping_abs()),
                Value::LInt(x) => Value::LInt(x.wrapping_abs()),
                Value::Real(x) => Value::Real(x.abs()),
                Value::LReal(x) => Value::LReal(x.abs()),
                unsigned => unsigned,
            },
            B::Sqrt => real_map(&v[0], f64::sqrt),
            B::Ln => real_map(&v[0], f64::ln),
            B::Log => real_map(&v[0], f64::log10),
            B::Exp => real_map(&v[0], f64::exp),
            B::Sin => real_map(&v[0], f64::sin),
            B::Cos => real_map(&v[0], f64::cos),
            B::Tan => real_map(&v[0], f64::tan),
            B::Asin => real_map(&v[0], f64::asin),
            B::Acos => real_map(&v[0], f64::acos),
            B::Atan => real_map(&v[0], f64::atan),
            B::Expt => {
                let exponent = to_f64(&v[1]);
                real_map(&v[0], |x| x.powf(exponent))
            }
            B::Trunc => match v[0] {
                Value::Real(x) => Value::DInt(x.trunc() as i32),
                Value::LReal(x) => Value::LInt(x.trunc() as i64),
                _ => unreachable!("{CHECKED}"),
            },
            B::Min => v
                .into_iter()
                .reduce(|a, b| if less(&b, &a) { b } else { a })
                .expect(CHECKED),
            B::Max => v
                .into_iter()
                .reduce(|a, b| if less(&a, &b) { b } else { a })
                .expect(CHECKED),
            B::Limit => {
                let [mn, x, mx]: [Value; 3] = v.try_into().expect(CHECKED);
                let upper = if less(&mx, &x) { mx } else { x };
                if less(&upper, &mn) { mn } else { upper }
            }
            B::Sel => {
                if v[0] == Value::Bool(true) {
                    v.swap_remove(2)
                } else {
                    v.swap_remove(1)
                }
            }
            B::Mux => {
                let k = to_i128(&v[0]);
                let count = v.len() - 1;
                if k < 0 || k >= count as i128 {
                    return Err(format!("MUX selector {k} is out of range 0..{}", count - 1));
                }
                v.swap_remove(k as usize + 1)
            }
            B::Shl | B::Shr | B::Rol | B::Ror => {
                let n = to_i128(&v[1]).clamp(0, 255) as u32;
                shift(b, &v[0], n)
            }
            B::Len => Value::Int(i16::try_from(str_arg(&v[0]).chars().count()).unwrap_or(i16::MAX)),
            B::Left => {
                let s = str_arg(&v[0]);
                let l = count_arg(&v[1]);
                Value::String(s.chars().take(l).collect())
            }
            B::Right => {
                let s = str_arg(&v[0]);
                let l = count_arg(&v[1]);
                let n = s.chars().count();
                Value::String(s.chars().skip(n.saturating_sub(l)).collect())
            }
            B::Mid => {
                let s = str_arg(&v[0]);
                let l = count_arg(&v[1]);
                let p = count_arg(&v[2]).max(1);
                Value::String(s.chars().skip(p - 1).take(l).collect())
            }
            B::Concat => Value::String(v.iter().map(str_arg).collect()),
            B::Find => {
                let haystack = str_arg(&v[0]);
                let needle = str_arg(&v[1]);
                let pos = if needle.is_empty() {
                    0
                } else {
                    haystack
                        .find(needle)
                        .map_or(0, |byte| haystack[..byte].chars().count() + 1)
                };
                Value::Int(i16::try_from(pos).unwrap_or(0))
            }
            B::Insert => {
                let s: Vec<char> = str_arg(&v[0]).chars().collect();
                let p = count_arg(&v[2]).min(s.len());
                let mut out: String = s[..p].iter().collect();
                out.push_str(str_arg(&v[1]));
                out.extend(&s[p..]);
                Value::String(out)
            }
            B::Delete => {
                let s: Vec<char> = str_arg(&v[0]).chars().collect();
                let l = count_arg(&v[1]);
                let p = count_arg(&v[2]).max(1) - 1;
                let p = p.min(s.len());
                let end = (p + l).min(s.len());
                Value::String(s[..p].iter().chain(&s[end..]).collect())
            }
            B::Replace => {
                let s: Vec<char> = str_arg(&v[0]).chars().collect();
                let l = count_arg(&v[2]);
                let p = (count_arg(&v[3]).max(1) - 1).min(s.len());
                let end = (p + l).min(s.len());
                let mut out: String = s[..p].iter().collect();
                out.push_str(str_arg(&v[1]));
                out.extend(&s[end..]);
                Value::String(out)
            }
            B::SystemTime => Value::Time(self.now_ms),
        })
    }
}

/// Evaluates a constant expression (no variables, no calls).
pub fn eval_const(e: &Expr) -> Result<Value, Fault> {
    let prog = CompiledProgram::default();
    let mut mem = Vec::new();
    Machine::new(&prog, &mut mem, 0).eval(e, 0)
}

// ── Value helpers ───────────────────────────────────────────────────────

/// Truncates strings to the declared length.
fn fit(v: Value, max_len: Option<u16>) -> Value {
    match (v, max_len) {
        (Value::String(s), Some(n)) if s.chars().count() > usize::from(n) => {
            Value::String(s.chars().take(usize::from(n)).collect())
        }
        (v, _) => v,
    }
}

fn str_arg(v: &Value) -> &str {
    match v {
        Value::String(s) => s,
        _ => unreachable!("{CHECKED}"),
    }
}

fn count_arg(v: &Value) -> usize {
    usize::try_from(to_i128(v).max(0)).unwrap_or(usize::MAX)
}

/// Integer view of a value (BOOL is 0/1, TIME is milliseconds, REAL truncates).
pub fn to_i128(v: &Value) -> i128 {
    match v {
        Value::Bool(b) => i128::from(*b),
        Value::SInt(x) => (*x).into(),
        Value::Int(x) => (*x).into(),
        Value::DInt(x) => (*x).into(),
        Value::LInt(x) | Value::Time(x) => (*x).into(),
        Value::USInt(x) | Value::Byte(x) => (*x).into(),
        Value::UInt(x) | Value::Word(x) => (*x).into(),
        Value::UDInt(x) | Value::DWord(x) => (*x).into(),
        Value::ULInt(x) | Value::LWord(x) => (*x).into(),
        Value::Real(x) => *x as i128,
        Value::LReal(x) => *x as i128,
        Value::String(s) => parse_int(s).unwrap_or(0),
    }
}

pub fn to_f64(v: &Value) -> f64 {
    match v {
        Value::Real(x) => (*x).into(),
        Value::LReal(x) => *x,
        Value::String(s) => s.trim().parse().unwrap_or(0.0),
        other => to_i128(other) as f64,
    }
}

/// Builds a value of an integer-like type, wrapping like a cast.
pub fn int_value(n: i128, ty: Elem) -> Value {
    match ty {
        Elem::Bool => Value::Bool(n != 0),
        Elem::SInt => Value::SInt(n as i8),
        Elem::Int => Value::Int(n as i16),
        Elem::DInt | Elem::Enum(_) => Value::DInt(n as i32),
        Elem::LInt => Value::LInt(n as i64),
        Elem::USInt => Value::USInt(n as u8),
        Elem::UInt => Value::UInt(n as u16),
        Elem::UDInt => Value::UDInt(n as u32),
        Elem::ULInt => Value::ULInt(n as u64),
        Elem::Byte => Value::Byte(n as u8),
        Elem::Word => Value::Word(n as u16),
        Elem::DWord => Value::DWord(n as u32),
        Elem::LWord => Value::LWord(n as u64),
        Elem::Real => Value::Real(n as f32),
        Elem::LReal => Value::LReal(n as f64),
        Elem::Time => Value::Time(n as i64),
        Elem::String => Value::String(n.to_string()),
    }
}

/// Builds a value from a float, saturating at the type limits.
fn float_value(f: f64, ty: Elem) -> Value {
    match ty {
        Elem::Bool => Value::Bool(f != 0.0),
        Elem::SInt => Value::SInt(f as i8),
        Elem::Int => Value::Int(f as i16),
        Elem::DInt | Elem::Enum(_) => Value::DInt(f as i32),
        Elem::LInt => Value::LInt(f as i64),
        Elem::USInt => Value::USInt(f as u8),
        Elem::UInt => Value::UInt(f as u16),
        Elem::UDInt => Value::UDInt(f as u32),
        Elem::ULInt => Value::ULInt(f as u64),
        Elem::Byte => Value::Byte(f as u8),
        Elem::Word => Value::Word(f as u16),
        Elem::DWord => Value::DWord(f as u32),
        Elem::LWord => Value::LWord(f as u64),
        Elem::Real => Value::Real(f as f32),
        Elem::LReal => Value::LReal(f),
        Elem::Time => Value::Time(f as i64),
        Elem::String => Value::String(f.to_string()),
    }
}

/// Parses an integer the way a PLC user writes it: `42`, `-7`, `16#FF`.
fn parse_int(s: &str) -> Option<i128> {
    let s = s.trim().replace('_', "");
    let (negative, digits) = match s.strip_prefix('-') {
        Some(rest) => (true, rest.to_string()),
        None => (false, s.trim_start_matches('+').to_string()),
    };
    let n = match digits.split_once('#') {
        Some((base, rest)) => i128::from_str_radix(rest, base.parse().ok()?).ok()?,
        None => digits.parse().ok()?,
    };
    Some(if negative { -n } else { n })
}

fn from_string(s: &str, to: Elem) -> Value {
    let t = s.trim();
    match to {
        Elem::String => Value::String(s.to_string()),
        Elem::Bool => Value::Bool(t.eq_ignore_ascii_case("TRUE") || t == "1"),
        Elem::Real | Elem::LReal => float_value(t.parse().unwrap_or(0.0), to),
        Elem::Time => {
            let body = t.split_once('#').map_or(t, |(_, rest)| rest);
            let ms = crate::lexer::parse_duration(body).unwrap_or(0);
            Value::Time(ms)
        }
        _ => int_value(parse_int(t).unwrap_or(0), to),
    }
}

/// Type conversion (`INT_TO_REAL`, implicit widening, …).
pub fn convert(v: Value, to: Elem) -> Value {
    if to.matches(&v) {
        return v;
    }
    match (&v, to) {
        (Value::String(s), _) => from_string(s, to),
        (_, Elem::String) => Value::String(v.to_string()),
        (Value::Real(_) | Value::LReal(_), Elem::Real | Elem::LReal) => float_value(to_f64(&v), to),
        (Value::Real(_) | Value::LReal(_), _) => float_value(to_f64(&v).round_ties_even(), to),
        (_, Elem::Real | Elem::LReal) => float_value(to_i128(&v) as f64, to),
        _ => int_value(to_i128(&v), to),
    }
}

fn real_map(v: &Value, f: impl Fn(f64) -> f64) -> Value {
    match v {
        Value::Real(x) => Value::Real(f(f64::from(*x)) as f32),
        Value::LReal(x) => Value::LReal(f(*x)),
        _ => unreachable!("{CHECKED}"),
    }
}

fn less(a: &Value, b: &Value) -> bool {
    binary(BinaryOp::Lt, a.clone(), b.clone()) == Value::Bool(true)
}

macro_rules! bit_shift {
    ($b:expr, $x:expr, $n:expr, $V:path, $bits:expr) => {{
        let x = $x;
        $V(match $b {
            Builtin::Shl => x.checked_shl($n).unwrap_or(0),
            Builtin::Shr => x.checked_shr($n).unwrap_or(0),
            Builtin::Rol => x.rotate_left($n % $bits),
            _ => x.rotate_right($n % $bits),
        })
    }};
}

fn shift(b: Builtin, v: &Value, n: u32) -> Value {
    match *v {
        Value::Byte(x) => bit_shift!(b, x, n, Value::Byte, 8),
        Value::Word(x) => bit_shift!(b, x, n, Value::Word, 16),
        Value::DWord(x) => bit_shift!(b, x, n, Value::DWord, 32),
        Value::LWord(x) => bit_shift!(b, x, n, Value::LWord, 64),
        _ => unreachable!("{CHECKED}"),
    }
}

fn unary(op: UnaryOp, v: Value) -> Value {
    match (op, v) {
        (UnaryOp::Neg, Value::SInt(x)) => Value::SInt(x.wrapping_neg()),
        (UnaryOp::Neg, Value::Int(x)) => Value::Int(x.wrapping_neg()),
        (UnaryOp::Neg, Value::DInt(x)) => Value::DInt(x.wrapping_neg()),
        (UnaryOp::Neg, Value::LInt(x)) => Value::LInt(x.wrapping_neg()),
        (UnaryOp::Neg, Value::Real(x)) => Value::Real(-x),
        (UnaryOp::Neg, Value::LReal(x)) => Value::LReal(-x),
        (UnaryOp::Neg, Value::Time(x)) => Value::Time(x.wrapping_neg()),
        (UnaryOp::Not, Value::Bool(x)) => Value::Bool(!x),
        (UnaryOp::Not, Value::Byte(x)) => Value::Byte(!x),
        (UnaryOp::Not, Value::Word(x)) => Value::Word(!x),
        (UnaryOp::Not, Value::DWord(x)) => Value::DWord(!x),
        (UnaryOp::Not, Value::LWord(x)) => Value::LWord(!x),
        _ => unreachable!("{CHECKED}"),
    }
}

fn compare<T: PartialOrd>(op: BinaryOp, a: T, b: T) -> bool {
    match op {
        BinaryOp::Eq => a == b,
        BinaryOp::Ne => a != b,
        BinaryOp::Lt => a < b,
        BinaryOp::Le => a <= b,
        BinaryOp::Gt => a > b,
        BinaryOp::Ge => a >= b,
        _ => unreachable!("{CHECKED}"),
    }
}

macro_rules! int_op {
    ($op:expr, $a:expr, $b:expr, $V:path) => {{
        let (a, b) = ($a, $b);
        match $op {
            BinaryOp::Add => $V(a.wrapping_add(b)),
            BinaryOp::Sub => $V(a.wrapping_sub(b)),
            BinaryOp::Mul => $V(a.wrapping_mul(b)),
            BinaryOp::Div => $V(if b == 0 { 0 } else { a.wrapping_div(b) }),
            BinaryOp::Mod => $V(if b == 0 { 0 } else { a.wrapping_rem(b) }),
            op => Value::Bool(compare(op, a, b)),
        }
    }};
}

macro_rules! bit_op {
    ($op:expr, $a:expr, $b:expr, $V:path) => {{
        let (a, b) = ($a, $b);
        match $op {
            BinaryOp::And => $V(a & b),
            BinaryOp::Or => $V(a | b),
            BinaryOp::Xor => $V(a ^ b),
            op => Value::Bool(compare(op, a, b)),
        }
    }};
}

macro_rules! real_op {
    ($op:expr, $a:expr, $b:expr, $V:path) => {{
        let (a, b) = ($a, $b);
        match $op {
            BinaryOp::Add => $V(a + b),
            BinaryOp::Sub => $V(a - b),
            BinaryOp::Mul => $V(a * b),
            BinaryOp::Div => $V(a / b),
            op => Value::Bool(compare(op, a, b)),
        }
    }};
}

fn binary(op: BinaryOp, l: Value, r: Value) -> Value {
    match (l, r) {
        (Value::Bool(a), Value::Bool(b)) => Value::Bool(match op {
            BinaryOp::And => a && b,
            BinaryOp::Or => a || b,
            BinaryOp::Xor => a ^ b,
            op => compare(op, a, b),
        }),
        (Value::SInt(a), Value::SInt(b)) => int_op!(op, a, b, Value::SInt),
        (Value::Int(a), Value::Int(b)) => int_op!(op, a, b, Value::Int),
        (Value::DInt(a), Value::DInt(b)) => int_op!(op, a, b, Value::DInt),
        (Value::LInt(a), Value::LInt(b)) => int_op!(op, a, b, Value::LInt),
        (Value::USInt(a), Value::USInt(b)) => int_op!(op, a, b, Value::USInt),
        (Value::UInt(a), Value::UInt(b)) => int_op!(op, a, b, Value::UInt),
        (Value::UDInt(a), Value::UDInt(b)) => int_op!(op, a, b, Value::UDInt),
        (Value::ULInt(a), Value::ULInt(b)) => int_op!(op, a, b, Value::ULInt),
        (Value::Time(a), Value::Time(b)) => int_op!(op, a, b, Value::Time),
        (Value::Byte(a), Value::Byte(b)) => bit_op!(op, a, b, Value::Byte),
        (Value::Word(a), Value::Word(b)) => bit_op!(op, a, b, Value::Word),
        (Value::DWord(a), Value::DWord(b)) => bit_op!(op, a, b, Value::DWord),
        (Value::LWord(a), Value::LWord(b)) => bit_op!(op, a, b, Value::LWord),
        (Value::Real(a), Value::Real(b)) => real_op!(op, a, b, Value::Real),
        (Value::LReal(a), Value::LReal(b)) => real_op!(op, a, b, Value::LReal),
        (Value::String(a), Value::String(b)) => Value::Bool(compare(op, a, b)),
        _ => unreachable!("{CHECKED}"),
    }
}
