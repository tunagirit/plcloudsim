//! Executes the typed IR.
//!
//! Arithmetic follows common PLC behaviour:
//! - integer overflow wraps around (32767 + 1 = -32768 for INT),
//! - integer division or MOD by zero gives 0 instead of stopping the PLC,
//! - REAL → integer conversion rounds to the nearest value and saturates.

use plcloudsim_core::Value;

use crate::ast::{BinaryOp, UnaryOp};
use crate::ir::{Expr, ExprKind, Stmt, Type};

const CHECKED: &str = "the type checker guarantees matching operand types";

pub fn run(stmts: &[Stmt], slots: &mut [Value]) {
    for stmt in stmts {
        match stmt {
            Stmt::Assign { slot, value } => {
                slots[*slot] = eval(value, slots);
            }
            Stmt::If {
                branches,
                else_body,
            } => {
                let taken = branches
                    .iter()
                    .find(|(cond, _)| eval(cond, slots) == Value::Bool(true));
                match taken {
                    Some((_, body)) => run(body, slots),
                    None => run(else_body, slots),
                }
            }
        }
    }
}

pub fn eval(e: &Expr, slots: &[Value]) -> Value {
    match &e.kind {
        ExprKind::Const(v) => *v,
        ExprKind::Load(slot) => slots[*slot],
        ExprKind::Convert(inner) => convert(eval(inner, slots), e.ty),
        ExprKind::Unary(op, inner) => unary(*op, eval(inner, slots)),
        ExprKind::Binary(op, a, b) => binary(*op, eval(a, slots), eval(b, slots)),
    }
}

fn convert(v: Value, to: Type) -> Value {
    match to {
        Type::Bool => Value::Bool(match v {
            Value::Bool(b) => b,
            Value::Int(i) => i != 0,
            Value::DInt(i) => i != 0,
            Value::Real(r) => r != 0.0,
        }),
        Type::Int => Value::Int(match v {
            Value::Bool(b) => i16::from(b),
            Value::Int(i) => i,
            Value::DInt(i) => i as i16,
            Value::Real(r) => r.round() as i16,
        }),
        Type::DInt => Value::DInt(match v {
            Value::Bool(b) => i32::from(b),
            Value::Int(i) => i32::from(i),
            Value::DInt(i) => i,
            Value::Real(r) => r.round() as i32,
        }),
        Type::Real => Value::Real(match v {
            Value::Bool(b) => f32::from(u8::from(b)),
            Value::Int(i) => f32::from(i),
            Value::DInt(i) => i as f32,
            Value::Real(r) => r,
        }),
    }
}

fn unary(op: UnaryOp, v: Value) -> Value {
    match (op, v) {
        (UnaryOp::Neg, Value::Int(i)) => Value::Int(i.wrapping_neg()),
        (UnaryOp::Neg, Value::DInt(i)) => Value::DInt(i.wrapping_neg()),
        (UnaryOp::Neg, Value::Real(r)) => Value::Real(-r),
        (UnaryOp::Not, Value::Bool(b)) => Value::Bool(!b),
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

macro_rules! integer_op {
    ($op:expr, $a:expr, $b:expr, $wrap:path) => {
        match $op {
            BinaryOp::Add => $wrap($a.wrapping_add($b)),
            BinaryOp::Sub => $wrap($a.wrapping_sub($b)),
            BinaryOp::Mul => $wrap($a.wrapping_mul($b)),
            BinaryOp::Div => $wrap(if $b == 0 { 0 } else { $a.wrapping_div($b) }),
            BinaryOp::Mod => $wrap(if $b == 0 { 0 } else { $a.wrapping_rem($b) }),
            op => Value::Bool(compare(op, $a, $b)),
        }
    };
}

fn binary(op: BinaryOp, l: Value, r: Value) -> Value {
    match (l, r) {
        (Value::Bool(a), Value::Bool(b)) => Value::Bool(match op {
            BinaryOp::And => a && b,
            BinaryOp::Or => a || b,
            BinaryOp::Xor => a ^ b,
            op => compare(op, a, b),
        }),
        (Value::Int(a), Value::Int(b)) => integer_op!(op, a, b, Value::Int),
        (Value::DInt(a), Value::DInt(b)) => integer_op!(op, a, b, Value::DInt),
        (Value::Real(a), Value::Real(b)) => match op {
            BinaryOp::Add => Value::Real(a + b),
            BinaryOp::Sub => Value::Real(a - b),
            BinaryOp::Mul => Value::Real(a * b),
            BinaryOp::Div => Value::Real(a / b),
            op => Value::Bool(compare(op, a, b)),
        },
        _ => unreachable!("{CHECKED}"),
    }
}
