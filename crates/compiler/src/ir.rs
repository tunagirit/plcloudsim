//! Typed intermediate representation produced by the type checker.
//!
//! Variables are resolved to slot indices and every expression knows its
//! type, so execution needs no name lookups or type checks.

use plcloudsim_core::Value;

pub use crate::ast::{BinaryOp, UnaryOp};

/// IEC 61131-3 elementary types supported so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    Bool,
    Int,
    DInt,
    Real,
}

impl Type {
    /// Looks up a type by name, ignoring case.
    pub fn from_name(name: &str) -> Option<Type> {
        match name.to_ascii_uppercase().as_str() {
            "BOOL" => Some(Type::Bool),
            "INT" => Some(Type::Int),
            "DINT" => Some(Type::DInt),
            "REAL" => Some(Type::Real),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Type::Bool => "BOOL",
            Type::Int => "INT",
            Type::DInt => "DINT",
            Type::Real => "REAL",
        }
    }

    /// The name with its English article, e.g. "an INT", "a REAL".
    pub fn with_article(self) -> String {
        let article = if self == Type::Int { "an" } else { "a" };
        format!("{article} {}", self.name())
    }

    pub fn of(value: &Value) -> Type {
        match value {
            Value::Bool(_) => Type::Bool,
            Value::Int(_) => Type::Int,
            Value::DInt(_) => Type::DInt,
            Value::Real(_) => Type::Real,
        }
    }

    pub fn is_numeric(self) -> bool {
        self != Type::Bool
    }

    /// `true` if a value of this type converts implicitly to `to`
    /// (same type, or a widening INT → DINT → REAL).
    pub fn can_widen_to(self, to: Type) -> bool {
        self == to || (self.is_numeric() && to.is_numeric() && self.rank() < to.rank())
    }

    fn rank(self) -> u8 {
        match self {
            Type::Bool => 0,
            Type::Int => 1,
            Type::DInt => 2,
            Type::Real => 3,
        }
    }

    pub fn default_value(self) -> Value {
        match self {
            Type::Bool => Value::Bool(false),
            Type::Int => Value::Int(0),
            Type::DInt => Value::DInt(0),
            Type::Real => Value::Real(0.0),
        }
    }
}

/// A type-checked program, ready to run.
#[derive(Debug, Clone)]
pub struct CompiledProgram {
    pub name: String,
    /// Variables in declaration order; `Expr::Load(i)` refers to `vars[i]`.
    pub vars: Vec<VarInfo>,
    pub body: Vec<Stmt>,
}

#[derive(Debug, Clone)]
pub struct VarInfo {
    /// Name as written in the declaration (used as the tag name).
    pub name: String,
    pub ty: Type,
    pub init: Value,
}

#[derive(Debug, Clone)]
pub enum Stmt {
    Assign {
        slot: usize,
        value: Expr,
    },
    If {
        branches: Vec<(Expr, Vec<Stmt>)>,
        else_body: Vec<Stmt>,
    },
}

#[derive(Debug, Clone)]
pub struct Expr {
    pub kind: ExprKind,
    pub ty: Type,
}

#[derive(Debug, Clone)]
pub enum ExprKind {
    Const(Value),
    Load(usize),
    /// Converts the inner value to `Expr::ty`.
    Convert(Box<Expr>),
    Unary(UnaryOp, Box<Expr>),
    Binary(BinaryOp, Box<Expr>, Box<Expr>),
}

impl Expr {
    pub fn constant(value: Value) -> Expr {
        Expr {
            ty: Type::of(&value),
            kind: ExprKind::Const(value),
        }
    }

    /// Wraps `self` in a conversion to `ty`, unless it already has that type.
    pub fn convert(self, ty: Type) -> Expr {
        if self.ty == ty {
            self
        } else {
            Expr {
                kind: ExprKind::Convert(Box::new(self)),
                ty,
            }
        }
    }
}
