//! Syntax tree produced by the parser, before type checking.

use crate::Span;

#[derive(Debug, Clone, Default)]
pub struct SourceFile {
    pub items: Vec<Item>,
}

#[derive(Debug, Clone)]
pub enum Item {
    Pou(Pou),
    Types(Vec<TypeDecl>),
    Globals(VarBlock),
}

#[derive(Debug, Clone)]
pub enum PouKind {
    Program,
    /// `ret` is `None` for a function without a return value.
    Function {
        ret: Option<TypeSpec>,
    },
    FunctionBlock,
}

/// A program organization unit: PROGRAM, FUNCTION or FUNCTION_BLOCK.
#[derive(Debug, Clone)]
pub struct Pou {
    pub kind: PouKind,
    pub name: Ident,
    pub blocks: Vec<VarBlock>,
    pub body: Vec<Stmt>,
}

#[derive(Debug, Clone)]
pub struct Ident {
    pub name: String,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VarSection {
    Var,
    Input,
    Output,
    InOut,
    Temp,
    Global,
}

#[derive(Debug, Clone)]
pub struct VarBlock {
    pub section: VarSection,
    pub constant: bool,
    pub retain: bool,
    pub decls: Vec<VarDecl>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct VarDecl {
    pub name: Ident,
    pub ty: TypeSpec,
    pub init: Option<Init>,
    /// `AT %IX0.0`: the direct address the variable is located at.
    pub location: Option<(String, Span)>,
}

#[derive(Debug, Clone)]
pub struct TypeDecl {
    pub name: Ident,
    pub spec: TypeSpec,
    pub init: Option<Init>,
}

#[derive(Debug, Clone)]
pub enum TypeSpec {
    Named(Ident),
    String {
        len: Option<Expr>,
        span: Span,
    },
    Array {
        ranges: Vec<(Expr, Expr)>,
        elem: Box<TypeSpec>,
        span: Span,
    },
    Struct {
        fields: Vec<VarDecl>,
        span: Span,
    },
    Enum {
        values: Vec<(Ident, Option<Expr>)>,
        span: Span,
    },
}

impl TypeSpec {
    pub fn span(&self) -> Span {
        match self {
            TypeSpec::Named(id) => id.span,
            TypeSpec::String { span, .. }
            | TypeSpec::Array { span, .. }
            | TypeSpec::Struct { span, .. }
            | TypeSpec::Enum { span, .. } => *span,
        }
    }
}

/// Initial value of a declaration.
#[derive(Debug, Clone)]
pub enum Init {
    Expr(Expr),
    /// `[1, 2, 3(0)]`
    Array {
        items: Vec<ArrayItem>,
        span: Span,
    },
    /// `(Field := 1, Other := TRUE)`
    Struct {
        fields: Vec<(Ident, Init)>,
        span: Span,
    },
}

impl Init {
    pub fn span(&self) -> Span {
        match self {
            Init::Expr(e) => e.span,
            Init::Array { span, .. } | Init::Struct { span, .. } => *span,
        }
    }
}

/// One element of an array initializer; `3(0)` repeats `0` three times.
#[derive(Debug, Clone)]
pub struct ArrayItem {
    pub repeat: Option<Expr>,
    pub value: Option<Init>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum Stmt {
    Assign {
        target: Expr,
        value: Expr,
    },
    /// A function or function block call used as a statement.
    Call {
        callee: Expr,
        args: Vec<Arg>,
        span: Span,
    },
    If {
        /// `IF` and `ELSIF` branches, in order.
        branches: Vec<(Expr, Vec<Stmt>)>,
        else_body: Vec<Stmt>,
    },
    Case {
        selector: Expr,
        arms: Vec<CaseArm>,
        else_body: Vec<Stmt>,
    },
    For {
        var: Expr,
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
    Exit(Span),
    Continue(Span),
    Return(Span),
    /// `REGION ... END_REGION`
    Block(Vec<Stmt>),
}

#[derive(Debug, Clone)]
pub struct CaseArm {
    pub labels: Vec<CaseLabel>,
    pub body: Vec<Stmt>,
}

#[derive(Debug, Clone)]
pub struct CaseLabel {
    pub lo: Expr,
    pub hi: Option<Expr>,
}

#[derive(Debug, Clone)]
pub struct Arg {
    /// `None` for a positional argument.
    pub name: Option<Ident>,
    /// `true` for `name => target` (output binding).
    pub output: bool,
    pub value: Expr,
}

#[derive(Debug, Clone)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum ExprKind {
    Bool(bool),
    Int(i128),
    Real(f64),
    Str(String),
    /// Milliseconds.
    Duration(i64),
    /// `INT#5`, `WORD#16#FF`, `Color#Red`
    Typed {
        ty: Ident,
        value: Box<Expr>,
    },
    Name(Ident),
    Member(Box<Expr>, Ident),
    Index(Box<Expr>, Vec<Expr>),
    Call {
        callee: Box<Expr>,
        args: Vec<Arg>,
    },
    Unary(UnaryOp, Box<Expr>),
    Binary(BinaryOp, Box<Expr>, Box<Expr>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Neg,
    Not,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Pow,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
    Xor,
}

impl BinaryOp {
    pub fn symbol(self) -> &'static str {
        match self {
            BinaryOp::Add => "+",
            BinaryOp::Sub => "-",
            BinaryOp::Mul => "*",
            BinaryOp::Div => "/",
            BinaryOp::Mod => "MOD",
            BinaryOp::Pow => "**",
            BinaryOp::Eq => "=",
            BinaryOp::Ne => "<>",
            BinaryOp::Lt => "<",
            BinaryOp::Le => "<=",
            BinaryOp::Gt => ">",
            BinaryOp::Ge => ">=",
            BinaryOp::And => "AND",
            BinaryOp::Or => "OR",
            BinaryOp::Xor => "XOR",
        }
    }
}
