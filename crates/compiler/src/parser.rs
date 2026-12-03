//! Recursive-descent parser. Recovers from errors at `;` and block keywords
//! so that one mistake does not hide the rest.

use crate::ast::*;
use crate::diagnostic::{Diagnostics, Span};
use crate::lexer::{Token, TokenKind as T};

/// The error has already been reported to `Diagnostics`.
type PResult<V> = Result<V, ()>;

pub fn parse(tokens: &[Token], d: &mut Diagnostics) -> SourceFile {
    let mut p = Parser { tokens, pos: 0, d };
    p.source()
}

/// Binding strength, from loosest to tightest (IEC 61131-3 operator precedence).
fn binary_op(level: usize, token: &T) -> Option<BinaryOp> {
    use BinaryOp as B;
    Some(match (level, token) {
        (0, T::Or) => B::Or,
        (1, T::Xor) => B::Xor,
        (2, T::And | T::Ampersand) => B::And,
        (3, T::Eq) => B::Eq,
        (3, T::Ne) => B::Ne,
        (4, T::Lt) => B::Lt,
        (4, T::Le) => B::Le,
        (4, T::Gt) => B::Gt,
        (4, T::Ge) => B::Ge,
        (5, T::Plus) => B::Add,
        (5, T::Minus) => B::Sub,
        (6, T::Star) => B::Mul,
        (6, T::Slash) => B::Div,
        (6, T::Mod) => B::Mod,
        _ => return None,
    })
}
const UNARY_LEVEL: usize = 7;

/// Tokens where error recovery stops, so enclosing blocks can continue.
const SYNC: &[T] = &[
    T::EndIf,
    T::Elsif,
    T::Else,
    T::EndCase,
    T::EndFor,
    T::EndWhile,
    T::Until,
    T::EndRepeat,
    T::EndRegion,
    T::EndProgram,
    T::EndFunction,
    T::EndFunctionBlock,
    T::EndVar,
    T::EndType,
    T::EndStruct,
];

const TOP_LEVEL: &[T] = &[
    T::Program,
    T::Function,
    T::FunctionBlock,
    T::Type,
    T::VarGlobal,
];

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    d: &'a mut Diagnostics,
}

impl Parser<'_> {
    fn peek(&self) -> &T {
        self.peek_n(0)
    }

    fn peek_n(&self, n: usize) -> &T {
        let i = (self.pos + n).min(self.tokens.len() - 1);
        &self.tokens[i].kind
    }

    fn span(&self) -> Span {
        self.tokens[self.pos].span
    }

    fn prev_span(&self) -> Span {
        self.tokens[self.pos.saturating_sub(1)].span
    }

    /// Advances, but never past the final `Eof`.
    fn bump(&mut self) -> Token {
        let token = self.tokens[self.pos].clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        token
    }

    fn at(&self, kind: &T) -> bool {
        self.peek() == kind
    }

    fn at_any(&self, kinds: &[T]) -> bool {
        kinds.iter().any(|k| self.at(k))
    }

    fn eat(&mut self, kind: &T) -> bool {
        let found = self.at(kind);
        if found {
            self.bump();
        }
        found
    }

    fn expect(&mut self, kind: T) -> PResult<Span> {
        if self.at(&kind) {
            Ok(self.bump().span)
        } else {
            self.error_expected(&kind.describe())
        }
    }

    fn error_expected<V>(&mut self, what: &str) -> PResult<V> {
        let message = format!("expected {what}, found {}", self.peek().describe());
        self.d.error(self.span(), message);
        Err(())
    }

    fn ident(&mut self, what: &str) -> PResult<Ident> {
        if let T::Ident(name) = self.peek() {
            let name = name.clone();
            let span = self.bump().span;
            Ok(Ident { name, span })
        } else {
            self.error_expected(what)
        }
    }

    /// Skips to just after the next `;`, or to a block keyword.
    fn sync(&mut self) {
        while !self.at(&T::Eof) && !self.at_any(SYNC) && !self.at_any(TOP_LEVEL) {
            if self.bump().kind == T::Semicolon {
                return;
            }
        }
    }

    fn recover(&mut self, start: usize) {
        self.sync();
        if self.pos == start {
            self.bump();
        }
    }

    // ── Top level ────────────────────────────────────────────────────────

    fn source(&mut self) -> SourceFile {
        let mut items = Vec::new();
        while !self.at(&T::Eof) {
            let start = self.pos;
            let item = match self.peek() {
                T::Program => self.pou(PouKind::Program, T::EndProgram).map(Item::Pou),
                T::Function => self.function().map(Item::Pou),
                T::FunctionBlock => self
                    .pou(PouKind::FunctionBlock, T::EndFunctionBlock)
                    .map(Item::Pou),
                T::Type => Ok(Item::Types(self.type_block())),
                T::VarGlobal => Ok(Item::Globals(self.var_block())),
                _ => {
                    let _ = self.error_expected::<()>(
                        "PROGRAM, FUNCTION, FUNCTION_BLOCK, TYPE or VAR_GLOBAL",
                    );
                    Err(())
                }
            };
            match item {
                Ok(item) => items.push(item),
                Err(()) => {
                    // Skip to the next top-level declaration.
                    if self.pos == start {
                        self.bump();
                    }
                    while !self.at(&T::Eof) && !self.at_any(TOP_LEVEL) {
                        self.bump();
                    }
                }
            }
        }
        SourceFile { items }
    }

    fn function(&mut self) -> PResult<Pou> {
        self.pou(PouKind::Function { ret: None }, T::EndFunction)
    }

    fn pou(&mut self, mut kind: PouKind, end: T) -> PResult<Pou> {
        self.bump();
        let name = self.ident("a name")?;
        if let PouKind::Function { ret } = &mut kind
            && self.eat(&T::Colon)
        {
            let spec = self.type_spec()?;
            let is_void =
                matches!(&spec, TypeSpec::Named(id) if id.name.eq_ignore_ascii_case("VOID"));
            if !is_void {
                *ret = Some(spec);
            }
        }

        let mut blocks = Vec::new();
        while self.at_any(&[
            T::Var,
            T::VarInput,
            T::VarOutput,
            T::VarInOut,
            T::VarTemp,
            T::VarGlobal,
        ]) {
            blocks.push(self.var_block());
        }
        self.eat(&T::Begin);

        let body = self.statements(std::slice::from_ref(&end), false);
        self.expect(end)?;
        self.eat(&T::Semicolon);
        Ok(Pou {
            kind,
            name,
            blocks,
            body,
        })
    }

    fn var_block(&mut self) -> VarBlock {
        let start = self.span();
        let section = match self.bump().kind {
            T::VarInput => VarSection::Input,
            T::VarOutput => VarSection::Output,
            T::VarInOut => VarSection::InOut,
            T::VarTemp => VarSection::Temp,
            T::VarGlobal => VarSection::Global,
            _ => VarSection::Var,
        };
        let mut constant = false;
        let mut retain = false;
        loop {
            if self.eat(&T::Constant) {
                constant = true;
            } else if self.eat(&T::Retain) {
                retain = true;
            } else if !self.eat(&T::NonRetain) {
                break;
            }
        }

        let mut decls = Vec::new();
        while !self.at(&T::EndVar) && !self.at(&T::Eof) && !self.at_any(TOP_LEVEL) {
            let pos = self.pos;
            if self.var_decl(&mut decls).is_err() {
                self.recover(pos);
                if self.at_any(SYNC) && !self.at(&T::EndVar) {
                    break;
                }
            }
        }
        let _ = self.expect(T::EndVar);
        VarBlock {
            section,
            constant,
            retain,
            decls,
            span: start.to(self.prev_span()),
        }
    }

    /// `a, b : INT := 5;`
    fn var_decl(&mut self, out: &mut Vec<VarDecl>) -> PResult<()> {
        let mut names = vec![self.ident("a variable name")?];
        while self.eat(&T::Comma) {
            names.push(self.ident("a variable name")?);
        }
        let mut location = None;
        if matches!(self.peek(), T::Ident(w) if w.eq_ignore_ascii_case("AT")) {
            self.bump();
            if let T::Direct(text) = self.peek() {
                let text = text.clone();
                let span = self.bump().span;
                location = Some((text, span));
            } else {
                return self.error_expected("a direct address such as %IX0.0");
            }
        }
        self.expect(T::Colon)?;
        let ty = self.type_spec()?;
        let init = if self.eat(&T::Assign) {
            Some(self.init()?)
        } else {
            None
        };
        self.expect(T::Semicolon)?;

        for name in names {
            out.push(VarDecl {
                name,
                ty: ty.clone(),
                init: init.clone(),
                location: location.clone(),
            });
        }
        Ok(())
    }

    fn type_block(&mut self) -> Vec<TypeDecl> {
        self.bump();
        let mut decls = Vec::new();
        while !self.at(&T::EndType) && !self.at(&T::Eof) && !self.at_any(TOP_LEVEL) {
            let pos = self.pos;
            match self.type_decl() {
                Ok(decl) => decls.push(decl),
                Err(()) => self.recover(pos),
            }
        }
        let _ = self.expect(T::EndType);
        self.eat(&T::Semicolon);
        decls
    }

    fn type_decl(&mut self) -> PResult<TypeDecl> {
        let name = self.ident("a type name")?;
        self.expect(T::Colon)?;
        let spec = self.type_spec()?;
        let init = if self.eat(&T::Assign) {
            Some(self.init()?)
        } else {
            None
        };
        // The semicolon after END_STRUCT is optional in Siemens SCL.
        if !(matches!(spec, TypeSpec::Struct { .. }) && !self.at(&T::Semicolon)) {
            self.expect(T::Semicolon)?;
        }
        Ok(TypeDecl { name, spec, init })
    }

    fn type_spec(&mut self) -> PResult<TypeSpec> {
        let start = self.span();
        match self.peek() {
            T::Struct => {
                self.bump();
                let mut fields = Vec::new();
                while !self.at(&T::EndStruct) && !self.at(&T::Eof) {
                    let pos = self.pos;
                    if self.var_decl(&mut fields).is_err() {
                        self.recover(pos);
                        if self.at_any(SYNC) && !self.at(&T::EndStruct) {
                            break;
                        }
                    }
                }
                self.expect(T::EndStruct)?;
                Ok(TypeSpec::Struct {
                    fields,
                    span: start.to(self.prev_span()),
                })
            }
            T::Array => {
                self.bump();
                self.expect(T::LBracket)?;
                let mut ranges = Vec::new();
                loop {
                    let lo = self.expr()?;
                    self.expect(T::DotDot)?;
                    let hi = self.expr()?;
                    ranges.push((lo, hi));
                    if !self.eat(&T::Comma) {
                        break;
                    }
                }
                self.expect(T::RBracket)?;
                self.expect(T::Of)?;
                let elem = self.type_spec()?;
                Ok(TypeSpec::Array {
                    ranges,
                    span: start.to(elem.span()),
                    elem: Box::new(elem),
                })
            }
            T::LParen => {
                self.bump();
                let mut values = Vec::new();
                loop {
                    let name = self.ident("an enumeration value")?;
                    let value = if self.eat(&T::Assign) {
                        Some(self.expr()?)
                    } else {
                        None
                    };
                    values.push((name, value));
                    if !self.eat(&T::Comma) {
                        break;
                    }
                }
                let end = self.expect(T::RParen)?;
                Ok(TypeSpec::Enum {
                    values,
                    span: start.to(end),
                })
            }
            T::Ident(name) if name.eq_ignore_ascii_case("STRING") => {
                self.bump();
                let len = if self.eat(&T::LBracket) {
                    let len = self.expr()?;
                    self.expect(T::RBracket)?;
                    Some(len)
                } else {
                    None
                };
                Ok(TypeSpec::String {
                    len,
                    span: start.to(self.prev_span()),
                })
            }
            T::Ident(_) => Ok(TypeSpec::Named(self.ident("a type")?)),
            _ => self.error_expected("a type"),
        }
    }

    fn init(&mut self) -> PResult<Init> {
        let start = self.span();
        if self.eat(&T::LBracket) {
            let mut items = Vec::new();
            if !self.at(&T::RBracket) {
                loop {
                    items.push(self.array_item()?);
                    if !self.eat(&T::Comma) {
                        break;
                    }
                }
            }
            let end = self.expect(T::RBracket)?;
            return Ok(Init::Array {
                items,
                span: start.to(end),
            });
        }
        if self.at(&T::LParen)
            && matches!(self.peek_n(1), T::Ident(_))
            && *self.peek_n(2) == T::Assign
        {
            self.bump();
            let mut fields = Vec::new();
            loop {
                let name = self.ident("a member name")?;
                self.expect(T::Assign)?;
                fields.push((name, self.init()?));
                if !self.eat(&T::Comma) {
                    break;
                }
            }
            let end = self.expect(T::RParen)?;
            return Ok(Init::Struct {
                fields,
                span: start.to(end),
            });
        }
        Ok(Init::Expr(self.expr()?))
    }

    fn array_item(&mut self) -> PResult<ArrayItem> {
        let start = self.span();
        // Repetition: 3(0) or 3()
        if matches!(self.peek(), T::Int(_)) && *self.peek_n(1) == T::LParen {
            let count = self.primary()?;
            self.expect(T::LParen)?;
            let value = if self.at(&T::RParen) {
                None
            } else {
                Some(self.init()?)
            };
            let end = self.expect(T::RParen)?;
            return Ok(ArrayItem {
                repeat: Some(count),
                value,
                span: start.to(end),
            });
        }
        let value = self.init()?;
        Ok(ArrayItem {
            repeat: None,
            span: value.span(),
            value: Some(value),
        })
    }

    // ── Statements ───────────────────────────────────────────────────────

    /// `in_case`: stop at the next `label:` of a CASE statement.
    fn statements(&mut self, terminators: &[T], in_case: bool) -> Vec<Stmt> {
        let mut out = Vec::new();
        while !self.at(&T::Eof) && !self.at_any(terminators) {
            if in_case && self.at_case_label() {
                break;
            }
            if self.eat(&T::Semicolon) {
                continue;
            }
            if self.at_any(TOP_LEVEL) {
                break;
            }
            let start = self.pos;
            match self.stmt() {
                Ok(stmt) => out.push(stmt),
                Err(()) => self.recover(start),
            }
        }
        out
    }

    fn at_case_label(&self) -> bool {
        let i = usize::from(*self.peek() == T::Minus);
        match self.peek_n(i) {
            T::Int(_) | T::Ident(_) => {
                matches!(self.peek_n(i + 1), T::Colon | T::Comma | T::DotDot)
            }
            T::TypePrefix(_) => true,
            _ => false,
        }
    }

    fn stmt(&mut self) -> PResult<Stmt> {
        match self.peek() {
            T::Ident(_) => self.assign_or_call(),
            T::If => self.if_stmt(),
            T::Case => self.case_stmt(),
            T::For => self.for_stmt(),
            T::While => {
                self.bump();
                let cond = self.expr()?;
                self.expect(T::Do)?;
                let body = self.statements(&[T::EndWhile], false);
                self.expect(T::EndWhile)?;
                self.expect(T::Semicolon)?;
                Ok(Stmt::While { cond, body })
            }
            T::Repeat => {
                self.bump();
                let body = self.statements(&[T::Until], false);
                self.expect(T::Until)?;
                let until = self.expr()?;
                self.expect(T::EndRepeat)?;
                self.expect(T::Semicolon)?;
                Ok(Stmt::Repeat { body, until })
            }
            T::Exit | T::Continue | T::Return => {
                let token = self.bump();
                self.expect(T::Semicolon)?;
                Ok(match token.kind {
                    T::Exit => Stmt::Exit(token.span),
                    T::Continue => Stmt::Continue(token.span),
                    _ => Stmt::Return(token.span),
                })
            }
            T::Region => {
                self.bump();
                let body = self.statements(&[T::EndRegion], false);
                self.expect(T::EndRegion)?;
                self.eat(&T::Semicolon);
                Ok(Stmt::Block(body))
            }
            _ => self.error_expected("a statement"),
        }
    }

    fn assign_or_call(&mut self) -> PResult<Stmt> {
        let target = self.postfix()?;
        if self.eat(&T::Assign) {
            let value = self.expr()?;
            self.expect(T::Semicolon)?;
            return Ok(Stmt::Assign { target, value });
        }
        if let ExprKind::Call { callee, args } = target.kind {
            self.expect(T::Semicolon)?;
            return Ok(Stmt::Call {
                callee: *callee,
                args,
                span: target.span,
            });
        }
        self.error_expected("':=' or a call")
    }

    fn if_stmt(&mut self) -> PResult<Stmt> {
        const BRANCH_END: &[T] = &[T::Elsif, T::Else, T::EndIf];
        self.bump();

        let cond = self.expr()?;
        self.expect(T::Then)?;
        let mut branches = vec![(cond, self.statements(BRANCH_END, false))];

        while self.eat(&T::Elsif) {
            let cond = self.expr()?;
            self.expect(T::Then)?;
            branches.push((cond, self.statements(BRANCH_END, false)));
        }

        let else_body = if self.eat(&T::Else) {
            self.statements(&[T::EndIf], false)
        } else {
            Vec::new()
        };

        self.expect(T::EndIf)?;
        self.expect(T::Semicolon)?;
        Ok(Stmt::If {
            branches,
            else_body,
        })
    }

    fn case_stmt(&mut self) -> PResult<Stmt> {
        self.bump();
        let selector = self.expr()?;
        self.expect(T::Of)?;

        let mut arms = Vec::new();
        while !self.at_any(&[T::Else, T::EndCase, T::Eof]) {
            let start = self.pos;
            let mut labels = Vec::new();
            let parsed: PResult<()> = (|| {
                loop {
                    let lo = self.expr()?;
                    let hi = if self.eat(&T::DotDot) {
                        Some(self.expr()?)
                    } else {
                        None
                    };
                    labels.push(CaseLabel { lo, hi });
                    if !self.eat(&T::Comma) {
                        break;
                    }
                }
                self.expect(T::Colon)?;
                Ok(())
            })();
            if parsed.is_err() {
                self.recover(start);
                continue;
            }
            let body = self.statements(&[T::Else, T::EndCase], true);
            arms.push(CaseArm { labels, body });
        }

        let else_body = if self.eat(&T::Else) {
            self.statements(&[T::EndCase], false)
        } else {
            Vec::new()
        };
        self.expect(T::EndCase)?;
        self.expect(T::Semicolon)?;
        Ok(Stmt::Case {
            selector,
            arms,
            else_body,
        })
    }

    fn for_stmt(&mut self) -> PResult<Stmt> {
        self.bump();
        let var = self.postfix()?;
        self.expect(T::Assign)?;
        let start = self.expr()?;
        self.expect(T::To)?;
        let end = self.expr()?;
        let step = if self.eat(&T::By) {
            Some(self.expr()?)
        } else {
            None
        };
        self.expect(T::Do)?;
        let body = self.statements(&[T::EndFor], false);
        self.expect(T::EndFor)?;
        self.expect(T::Semicolon)?;
        Ok(Stmt::For {
            var,
            start,
            end,
            step,
            body,
        })
    }

    // ── Expressions ──────────────────────────────────────────────────────

    fn expr(&mut self) -> PResult<Expr> {
        self.binary(0)
    }

    fn binary(&mut self, level: usize) -> PResult<Expr> {
        if level == UNARY_LEVEL {
            return self.unary();
        }
        let mut lhs = self.binary(level + 1)?;
        while let Some(op) = binary_op(level, self.peek()) {
            self.bump();
            let rhs = self.binary(level + 1)?;
            let span = lhs.span.to(rhs.span);
            lhs = Expr {
                kind: ExprKind::Binary(op, Box::new(lhs), Box::new(rhs)),
                span,
            };
        }
        Ok(lhs)
    }

    fn unary(&mut self) -> PResult<Expr> {
        let start = self.span();
        let op = match self.peek() {
            T::Minus => UnaryOp::Neg,
            T::Not => UnaryOp::Not,
            T::Plus => {
                self.bump();
                return self.unary();
            }
            _ => return self.power(),
        };
        self.bump();

        // Fold `-<literal>` so that e.g. -32768 is a valid INT literal,
        // unless `**` binds tighter: -2**2 = -(2**2).
        if op == UnaryOp::Neg && *self.peek_n(1) != T::Power {
            let literal = match self.peek() {
                T::Int(n) => Some(ExprKind::Int(-n)),
                T::Real(r) => Some(ExprKind::Real(-r)),
                T::Duration(ms) => Some(ExprKind::Duration(-ms)),
                _ => None,
            };
            if let Some(kind) = literal {
                let end = self.bump().span;
                return Ok(Expr {
                    kind,
                    span: start.to(end),
                });
            }
        }

        let inner = self.unary()?;
        Ok(Expr {
            span: start.to(inner.span),
            kind: ExprKind::Unary(op, Box::new(inner)),
        })
    }

    fn power(&mut self) -> PResult<Expr> {
        let mut lhs = self.postfix()?;
        while self.eat(&T::Power) {
            let rhs = self.unary()?;
            let span = lhs.span.to(rhs.span);
            lhs = Expr {
                kind: ExprKind::Binary(BinaryOp::Pow, Box::new(lhs), Box::new(rhs)),
                span,
            };
        }
        Ok(lhs)
    }

    /// A primary followed by `.member`, `[index]` and `(args)`.
    fn postfix(&mut self) -> PResult<Expr> {
        let mut e = self.primary()?;
        loop {
            if self.eat(&T::Dot) {
                let member = self.ident("a member name")?;
                e = Expr {
                    span: e.span.to(member.span),
                    kind: ExprKind::Member(Box::new(e), member),
                };
            } else if self.eat(&T::LBracket) {
                let mut indexes = vec![self.expr()?];
                while self.eat(&T::Comma) {
                    indexes.push(self.expr()?);
                }
                let end = self.expect(T::RBracket)?;
                e = Expr {
                    span: e.span.to(end),
                    kind: ExprKind::Index(Box::new(e), indexes),
                };
            } else if self.at(&T::LParen) && !matches!(e.kind, ExprKind::Call { .. }) {
                self.bump();
                let args = self.args()?;
                let end = self.expect(T::RParen)?;
                e = Expr {
                    span: e.span.to(end),
                    kind: ExprKind::Call {
                        callee: Box::new(e),
                        args,
                    },
                };
            } else {
                return Ok(e);
            }
        }
    }

    fn args(&mut self) -> PResult<Vec<Arg>> {
        let mut args = Vec::new();
        if self.at(&T::RParen) {
            return Ok(args);
        }
        loop {
            let named = matches!(self.peek(), T::Ident(_))
                && matches!(self.peek_n(1), T::Assign | T::Arrow);
            if named {
                let name = self.ident("a parameter name")?;
                let output = self.bump().kind == T::Arrow;
                let value = self.expr()?;
                args.push(Arg {
                    name: Some(name),
                    output,
                    value,
                });
            } else {
                args.push(Arg {
                    name: None,
                    output: false,
                    value: self.expr()?,
                });
            }
            if !self.eat(&T::Comma) {
                return Ok(args);
            }
        }
    }

    fn primary(&mut self) -> PResult<Expr> {
        let span = self.span();
        let kind = match self.peek() {
            T::Int(n) => ExprKind::Int(*n),
            T::Real(r) => ExprKind::Real(*r),
            T::Str(s) => ExprKind::Str(s.clone()),
            T::Duration(ms) => ExprKind::Duration(*ms),
            T::True => ExprKind::Bool(true),
            T::False => ExprKind::Bool(false),
            T::TypePrefix(ty) => {
                let ty = Ident {
                    name: ty.clone(),
                    span,
                };
                self.bump();
                let value = self.unary()?;
                return Ok(Expr {
                    span: span.to(value.span),
                    kind: ExprKind::Typed {
                        ty,
                        value: Box::new(value),
                    },
                });
            }
            T::LParen => {
                self.bump();
                let inner = self.expr()?;
                let end = self.expect(T::RParen)?;
                return Ok(Expr {
                    kind: inner.kind,
                    span: span.to(end),
                });
            }
            T::Ident(_) => {
                let name = self.ident("an expression")?;
                return Ok(Expr {
                    span: name.span,
                    kind: ExprKind::Name(name),
                });
            }
            _ => return self.error_expected("an expression"),
        };
        self.bump();
        Ok(Expr { kind, span })
    }
}
