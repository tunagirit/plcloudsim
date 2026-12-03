//! Typed intermediate representation produced by the type checker.
//!
//! ## Memory model
//!
//! All data lives in one flat array of [`Value`] slots:
//!
//! ```text
//! [ globals | program instance | function frames (stack) ... ]
//!   0         program_base       static_size
//! ```
//!
//! Every elementary variable takes one slot. Arrays, structures and function
//! block instances are laid out as consecutive slots, so an element address
//! is `base + offset + Σ (index - lower) * stride`.
//!
//! Function block bodies and function bodies address their own variables
//! relative to a *frame base*: the instance address for a function block,
//! the stack frame for a function.

use plcloudsim_core::Value;

pub use crate::ast::{BinaryOp, UnaryOp};

/// IEC 61131-3 elementary types as seen by expressions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Elem {
    Bool,
    SInt,
    Int,
    DInt,
    LInt,
    USInt,
    UInt,
    UDInt,
    ULInt,
    Byte,
    Word,
    DWord,
    LWord,
    Real,
    LReal,
    Time,
    String,
    /// A user-defined enumeration (index into the checker's enum table).
    /// Stored at runtime as a `DINT`.
    Enum(usize),
}

/// Integer types in the order used to find a common type.
const NUMERIC_ORDER: &[Elem] = &[
    Elem::SInt,
    Elem::USInt,
    Elem::Int,
    Elem::UInt,
    Elem::DInt,
    Elem::UDInt,
    Elem::LInt,
    Elem::ULInt,
    Elem::Real,
    Elem::LReal,
];

impl Elem {
    /// Looks up an elementary type by name, ignoring case.
    pub fn from_name(name: &str) -> Option<Elem> {
        Some(match name.to_ascii_uppercase().as_str() {
            "BOOL" => Elem::Bool,
            "SINT" => Elem::SInt,
            "INT" => Elem::Int,
            "DINT" => Elem::DInt,
            "LINT" => Elem::LInt,
            "USINT" => Elem::USInt,
            "UINT" => Elem::UInt,
            "UDINT" => Elem::UDInt,
            "ULINT" => Elem::ULInt,
            "BYTE" => Elem::Byte,
            "WORD" => Elem::Word,
            "DWORD" => Elem::DWord,
            "LWORD" => Elem::LWord,
            "REAL" => Elem::Real,
            "LREAL" => Elem::LReal,
            "TIME" => Elem::Time,
            "STRING" => Elem::String,
            _ => return None,
        })
    }

    /// Name of an elementary type (`"ENUM"` for enumerations; the checker
    /// substitutes the real name in messages).
    pub fn name(self) -> &'static str {
        match self {
            Elem::Bool => "BOOL",
            Elem::SInt => "SINT",
            Elem::Int => "INT",
            Elem::DInt => "DINT",
            Elem::LInt => "LINT",
            Elem::USInt => "USINT",
            Elem::UInt => "UINT",
            Elem::UDInt => "UDINT",
            Elem::ULInt => "ULINT",
            Elem::Byte => "BYTE",
            Elem::Word => "WORD",
            Elem::DWord => "DWORD",
            Elem::LWord => "LWORD",
            Elem::Real => "REAL",
            Elem::LReal => "LREAL",
            Elem::Time => "TIME",
            Elem::String => "STRING",
            Elem::Enum(_) => "ENUM",
        }
    }

    pub fn is_signed(self) -> bool {
        matches!(self, Elem::SInt | Elem::Int | Elem::DInt | Elem::LInt)
    }

    pub fn is_unsigned(self) -> bool {
        matches!(self, Elem::USInt | Elem::UInt | Elem::UDInt | Elem::ULInt)
    }

    /// `ANY_INT`
    pub fn is_int(self) -> bool {
        self.is_signed() || self.is_unsigned()
    }

    /// `ANY_REAL`
    pub fn is_real(self) -> bool {
        matches!(self, Elem::Real | Elem::LReal)
    }

    /// `ANY_NUM`
    pub fn is_num(self) -> bool {
        self.is_int() || self.is_real()
    }

    /// Bit strings except BOOL: BYTE, WORD, DWORD, LWORD.
    pub fn is_bits(self) -> bool {
        matches!(self, Elem::Byte | Elem::Word | Elem::DWord | Elem::LWord)
    }

    /// Value range of an integer or bit string type.
    pub fn int_range(self) -> Option<(i128, i128)> {
        Some(match self {
            Elem::SInt => (i8::MIN.into(), i8::MAX.into()),
            Elem::Int => (i16::MIN.into(), i16::MAX.into()),
            Elem::DInt | Elem::Enum(_) => (i32::MIN.into(), i32::MAX.into()),
            Elem::LInt | Elem::Time => (i64::MIN.into(), i64::MAX.into()),
            Elem::USInt | Elem::Byte => (0, u8::MAX.into()),
            Elem::UInt | Elem::Word => (0, u16::MAX.into()),
            Elem::UDInt | Elem::DWord => (0, u32::MAX.into()),
            Elem::ULInt | Elem::LWord => (0, u64::MAX.into()),
            _ => return None,
        })
    }

    /// `true` if `self` converts implicitly to `to` (IEC 61131-3 widening rules).
    pub fn widens_to(self, to: Elem) -> bool {
        use Elem::*;
        self == to
            || matches!(
                (self, to),
                (SInt, Int | DInt | LInt | Real | LReal)
                    | (Int, DInt | LInt | Real | LReal)
                    | (DInt, LInt | LReal)
                    | (
                        USInt,
                        UInt | UDInt | ULInt | Int | DInt | LInt | Real | LReal
                    )
                    | (UInt, UDInt | ULInt | DInt | LInt | Real | LReal)
                    | (UDInt, ULInt | LInt | LReal)
                    | (Real, LReal)
                    | (Byte, Word | DWord | LWord)
                    | (Word, DWord | LWord)
                    | (DWord, LWord)
            )
    }

    /// The smallest type both operands widen to, if any.
    pub fn common(a: Elem, b: Elem) -> Option<Elem> {
        if a.widens_to(b) {
            return Some(b);
        }
        if b.widens_to(a) {
            return Some(a);
        }
        NUMERIC_ORDER
            .iter()
            .copied()
            .find(|&t| a.widens_to(t) && b.widens_to(t))
    }

    /// `true` if a runtime value has this type.
    pub fn matches(self, value: &Value) -> bool {
        matches!(
            (self, value),
            (Elem::Bool, Value::Bool(_))
                | (Elem::SInt, Value::SInt(_))
                | (Elem::Int, Value::Int(_))
                | (Elem::DInt | Elem::Enum(_), Value::DInt(_))
                | (Elem::LInt, Value::LInt(_))
                | (Elem::USInt, Value::USInt(_))
                | (Elem::UInt, Value::UInt(_))
                | (Elem::UDInt, Value::UDInt(_))
                | (Elem::ULInt, Value::ULInt(_))
                | (Elem::Byte, Value::Byte(_))
                | (Elem::Word, Value::Word(_))
                | (Elem::DWord, Value::DWord(_))
                | (Elem::LWord, Value::LWord(_))
                | (Elem::Real, Value::Real(_))
                | (Elem::LReal, Value::LReal(_))
                | (Elem::Time, Value::Time(_))
                | (Elem::String, Value::String(_))
        )
    }

    /// Default initial value (enumerations start at their first value,
    /// which the checker supplies).
    pub fn default_value(self) -> Value {
        match self {
            Elem::Bool => Value::Bool(false),
            Elem::SInt => Value::SInt(0),
            Elem::Int => Value::Int(0),
            Elem::DInt | Elem::Enum(_) => Value::DInt(0),
            Elem::LInt => Value::LInt(0),
            Elem::USInt => Value::USInt(0),
            Elem::UInt => Value::UInt(0),
            Elem::UDInt => Value::UDInt(0),
            Elem::ULInt => Value::ULInt(0),
            Elem::Byte => Value::Byte(0),
            Elem::Word => Value::Word(0),
            Elem::DWord => Value::DWord(0),
            Elem::LWord => Value::LWord(0),
            Elem::Real => Value::Real(0.0),
            Elem::LReal => Value::LReal(0.0),
            Elem::Time => Value::Time(0),
            Elem::String => Value::String(String::new()),
        }
    }

    pub fn of(value: &Value) -> Elem {
        match value {
            Value::Bool(_) => Elem::Bool,
            Value::SInt(_) => Elem::SInt,
            Value::Int(_) => Elem::Int,
            Value::DInt(_) => Elem::DInt,
            Value::LInt(_) => Elem::LInt,
            Value::USInt(_) => Elem::USInt,
            Value::UInt(_) => Elem::UInt,
            Value::UDInt(_) => Elem::UDInt,
            Value::ULInt(_) => Elem::ULInt,
            Value::Byte(_) => Elem::Byte,
            Value::Word(_) => Elem::Word,
            Value::DWord(_) => Elem::DWord,
            Value::LWord(_) => Elem::LWord,
            Value::Real(_) => Elem::Real,
            Value::LReal(_) => Elem::LReal,
            Value::Time(_) => Elem::Time,
            Value::String(_) => Elem::String,
        }
    }
}

/// A type-checked program, ready to run.
#[derive(Debug, Clone, Default)]
pub struct CompiledProgram {
    pub name: String,
    /// Size of globals + program instance; function frames are stacked after it.
    pub static_size: usize,
    /// Initial values of the static area.
    pub image: Vec<Value>,
    /// `true` for slots declared `RETAIN` (kept on a STOP → RUN restart).
    pub retain: Vec<bool>,
    /// Every elementary variable visible as a tag.
    pub tags: Vec<TagInfo>,
    pub program_base: usize,
    /// `VAR_TEMP` slots of the program, reset before every scan
    /// (offsets relative to `program_base`).
    pub program_temps: Vec<(usize, Value)>,
    pub body: Vec<Stmt>,
    pub function_blocks: Vec<FbCode>,
    pub functions: Vec<FunctionCode>,
    /// Global variables located at direct addresses (`AT %QB0`).
    pub located: Vec<crate::located::Located>,
    /// For every static slot: its index in `located`, or `usize::MAX`.
    pub located_at: Vec<usize>,
}

impl CompiledProgram {
    /// After slot `at` was written: updates located variables sharing its memory.
    pub fn written(&self, at: usize, mem: &mut [Value]) {
        if let Some(&k) = self.located_at.get(at)
            && k != usize::MAX
            && !self.located[k].overlaps.is_empty()
        {
            crate::located::propagate(&self.located, k, mem);
        }
    }
}

#[derive(Debug, Clone)]
pub struct TagInfo {
    /// e.g. `Motor.Speed`, `Buffer[3]`, `Timer1.ET`
    pub name: String,
    /// Absolute slot.
    pub slot: usize,
    pub elem: Elem,
}

#[derive(Debug, Clone)]
pub struct FbCode {
    pub name: String,
    /// `VAR_TEMP` slots, reset on every call (relative to the instance).
    pub temps: Vec<(usize, Value)>,
    pub body: Vec<Stmt>,
}

#[derive(Debug, Clone)]
pub struct FunctionCode {
    pub name: String,
    /// Initial frame contents, copied onto the stack on every call.
    pub frame: Vec<Value>,
    /// Frame offset of the return value.
    pub result: Option<usize>,
    pub body: Vec<Stmt>,
}

/// Inclusive value ranges of one CASE arm and its statements.
pub type CaseArm = (Vec<(i128, i128)>, Vec<Stmt>);

#[derive(Debug, Clone)]
pub enum Stmt {
    Assign {
        target: Addr,
        value: Expr,
        max_len: Option<u16>,
    },
    /// Whole array / structure / instance assignment.
    Copy {
        target: Addr,
        source: Addr,
        size: usize,
    },
    If {
        branches: Vec<(Expr, Vec<Stmt>)>,
        else_body: Vec<Stmt>,
    },
    Case {
        selector: Expr,
        /// Each arm matches any of its inclusive ranges.
        arms: Vec<CaseArm>,
        else_body: Vec<Stmt>,
    },
    For {
        var: Addr,
        var_ty: Elem,
        start: Expr,
        end: Expr,
        step: Option<Expr>,
        body: Vec<Stmt>,
    },
    While {
        cond: Expr,
        body: Vec<Stmt>,
    },
    Repeat {
        body: Vec<Stmt>,
        until: Expr,
    },
    Exit,
    Continue,
    Return,
    CallFb {
        fb: usize,
        instance: Addr,
        inputs: Vec<Store>,
        outputs: Vec<OutputBinding>,
    },
    /// Evaluates an expression for its side effects (a function call statement).
    Eval(Expr),
    Block(Vec<Stmt>),
}

/// Writes an argument into the callee's frame or instance.
#[derive(Debug, Clone)]
pub struct Store {
    pub offset: usize,
    pub value: Expr,
    pub max_len: Option<u16>,
}

/// Copies an output (`Q => Lamp`) from the callee after the call.
#[derive(Debug, Clone)]
pub struct OutputBinding {
    pub offset: usize,
    pub target: Addr,
    pub elem: Elem,
    pub max_len: Option<u16>,
}

#[derive(Debug, Clone)]
pub struct Addr {
    /// Relative to slot 0 (globals) instead of the current frame.
    pub global: bool,
    pub offset: usize,
    pub index: Vec<IndexTerm>,
}

/// A run-time array index: adds `(index - lower) * stride` after a bounds check.
#[derive(Debug, Clone)]
pub struct IndexTerm {
    pub expr: Expr,
    pub lower: i128,
    pub upper: i128,
    pub stride: usize,
}

#[derive(Debug, Clone)]
pub struct Expr {
    pub kind: ExprKind,
    pub ty: Elem,
}

#[derive(Debug, Clone)]
pub enum ExprKind {
    Const(Value),
    Load(Addr),
    /// Converts the inner value to `Expr::ty`.
    Convert(Box<Expr>),
    Unary(UnaryOp, Box<Expr>),
    Binary(BinaryOp, Box<Expr>, Box<Expr>),
    /// `TIME * number` or `TIME / number`; the factor is an LREAL.
    TimeScale {
        op: BinaryOp,
        time: Box<Expr>,
        factor: Box<Expr>,
    },
    Call {
        func: usize,
        inputs: Vec<Store>,
        outputs: Vec<OutputBinding>,
    },
    Builtin(Builtin, Vec<Expr>),
}

/// Standard functions implemented natively.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Builtin {
    Abs,
    Sqrt,
    Ln,
    Log,
    Exp,
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Expt,
    Trunc,
    Min,
    Max,
    Limit,
    Sel,
    Mux,
    Shl,
    Shr,
    Rol,
    Ror,
    Len,
    Left,
    Right,
    Mid,
    Concat,
    Find,
    Insert,
    Delete,
    Replace,
    /// Milliseconds since the PLC entered RUN; used by the standard timers.
    SystemTime,
}

impl Builtin {
    pub fn from_name(upper: &str) -> Option<Builtin> {
        use Builtin as B;
        Some(match upper {
            "ABS" => B::Abs,
            "SQRT" => B::Sqrt,
            "LN" => B::Ln,
            "LOG" => B::Log,
            "EXP" => B::Exp,
            "SIN" => B::Sin,
            "COS" => B::Cos,
            "TAN" => B::Tan,
            "ASIN" => B::Asin,
            "ACOS" => B::Acos,
            "ATAN" => B::Atan,
            "EXPT" => B::Expt,
            "TRUNC" => B::Trunc,
            "MIN" => B::Min,
            "MAX" => B::Max,
            "LIMIT" => B::Limit,
            "SEL" => B::Sel,
            "MUX" => B::Mux,
            "SHL" => B::Shl,
            "SHR" => B::Shr,
            "ROL" => B::Rol,
            "ROR" => B::Ror,
            "LEN" => B::Len,
            "LEFT" => B::Left,
            "RIGHT" => B::Right,
            "MID" => B::Mid,
            "CONCAT" => B::Concat,
            "FIND" => B::Find,
            "INSERT" => B::Insert,
            "DELETE" => B::Delete,
            "REPLACE" => B::Replace,
            "__SYSTEM_TIME" => B::SystemTime,
            _ => return None,
        })
    }
}

impl Expr {
    pub fn constant(value: Value, ty: Elem) -> Expr {
        Expr {
            kind: ExprKind::Const(value),
            ty,
        }
    }

    /// Wraps `self` in a conversion to `ty`, unless it already has that type.
    pub fn convert(self, ty: Elem) -> Expr {
        if self.ty == ty {
            return self;
        }
        // Fold conversions of constants right away.
        if let ExprKind::Const(v) = &self.kind {
            return Expr::constant(crate::exec::convert(v.clone(), ty), ty);
        }
        Expr {
            kind: ExprKind::Convert(Box::new(self)),
            ty,
        }
    }

    pub fn as_const(&self) -> Option<&Value> {
        match &self.kind {
            ExprKind::Const(v) => Some(v),
            _ => None,
        }
    }
}
