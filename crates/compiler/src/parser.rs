//! Recursive-descent parser. Recovers from errors at `;` so that one
//! mistake does not hide the rest.

use crate::ast::{
    BinaryOp, Expr, ExprKind, Ident, ProgramDecl, Stmt, UnaryOp, VarDecl, VarSection,
};
use crate::diagnostic::{Diagnostics, Span};
use crate::lexer::{Token, TokenKind as T};

/// The error has already been reported to `Diagnostics`.
type PResult<V> = Result<V, ()>;

pub fn parse(tokens: &[Token], d: &mut Diagnostics) -> Option<ProgramDecl> {
    let mut p = Parser { tokens, pos: 0, d };
    p.program().ok()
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
const SYNC: &[T] = &[T::EndIf, T::Elsif, T::Else, T::EndProgram, T::EndVar];

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    d: &'a mut Diagnostics,
}

impl Parser<'_> {
    fn peek(&self) -> &T {
        &self.tokens[self.pos].kind
    }

    fn span(&self) -> Span {
        self.tokens[self.pos].span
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
        while !self.at(&T::Eof) && !self.at_any(SYNC) {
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

    // ── Program structure ────────────────────────────────────────────────

    fn program(&mut self) -> PResult<ProgramDecl> {
        self.expect(T::Program)?;
        let name = self.ident("a program name")?;

        let mut vars = Vec::new();
        loop {
            let section = match self.peek() {
                T::Var => VarSection::Var,
                T::VarInput => VarSection::Input,
                T::VarOutput => VarSection::Output,
                _ => break,
            };
            self.bump();
            self.var_block(section, &mut vars);
        }

        let body = self.statements(&[T::EndProgram]);
        self.expect(T::EndProgram)?;
        if !self.at(&T::Eof) {
            let _ = self.error_expected::<()>("end of file");
        }
        Ok(ProgramDecl { name, vars, body })
    }

    fn var_block(&mut self, section: VarSection, out: &mut Vec<VarDecl>) {
        while !self.at(&T::EndVar) && !self.at(&T::Eof) {
            let start = self.pos;
            if self.var_decl(section, out).is_err() {
                self.recover(start);
            }
        }
        let _ = self.expect(T::EndVar);
    }

    /// `a, b : INT := 5;`
    fn var_decl(&mut self, section: VarSection, out: &mut Vec<VarDecl>) -> PResult<()> {
        let mut names = vec![self.ident("a variable name")?];
        while self.eat(&T::Comma) {
            names.push(self.ident("a variable name")?);
        }
        self.expect(T::Colon)?;
        let ty = self.ident("a type name")?;
        let init = if self.eat(&T::Assign) {
            Some(self.expr()?)
        } else {
            None
        };
        self.expect(T::Semicolon)?;

        for name in names {
            out.push(VarDecl {
                name,
                section,
                ty: ty.clone(),
                init: init.clone(),
            });
        }
        Ok(())
    }

    // ── Statements ───────────────────────────────────────────────────────

    fn statements(&mut self, terminators: &[T]) -> Vec<Stmt> {
        let mut out = Vec::new();
        while !self.at(&T::Eof) && !self.at_any(terminators) {
            if self.eat(&T::Semicolon) {
                continue;
            }
            let start = self.pos;
            match self.stmt() {
                Ok(stmt) => out.push(stmt),
                Err(()) => self.recover(start),
            }
        }
        out
    }

    fn stmt(&mut self) -> PResult<Stmt> {
        match self.peek() {
            T::Ident(_) => {
                let target = self.ident("a variable name")?;
                self.expect(T::Assign)?;
                let value = self.expr()?;
                self.expect(T::Semicolon)?;
                Ok(Stmt::Assign { target, value })
            }
            T::If => self.if_stmt(),
            _ => self.error_expected("a statement"),
        }
    }

    fn if_stmt(&mut self) -> PResult<Stmt> {
        const BRANCH_END: &[T] = &[T::Elsif, T::Else, T::EndIf, T::EndProgram];
        self.bump();

        let cond = self.expr()?;
        self.expect(T::Then)?;
        let mut branches = vec![(cond, self.statements(BRANCH_END))];

        while self.eat(&T::Elsif) {
            let cond = self.expr()?;
            self.expect(T::Then)?;
            branches.push((cond, self.statements(BRANCH_END)));
        }

        let else_body = if self.eat(&T::Else) {
            self.statements(&[T::EndIf, T::EndProgram])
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
            _ => return self.primary(),
        };
        self.bump();

        // Fold `-<literal>` so that e.g. -32768 is a valid INT literal.
        if op == UnaryOp::Neg {
            let literal = match self.peek() {
                T::Int(n) => Some(ExprKind::Int(-n)),
                T::Real(r) => Some(ExprKind::Real(-r)),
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

    fn primary(&mut self) -> PResult<Expr> {
        let span = self.span();
        let kind = match self.peek() {
            T::Int(n) => ExprKind::Int(*n),
            T::Real(r) => ExprKind::Real(*r),
            T::True => ExprKind::Bool(true),
            T::False => ExprKind::Bool(false),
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
                if !self.eat(&T::LParen) {
                    return Ok(Expr {
                        span: name.span,
                        kind: ExprKind::Var(name),
                    });
                }
                let mut args = Vec::new();
                if !self.at(&T::RParen) {
                    loop {
                        args.push(self.expr()?);
                        if !self.eat(&T::Comma) {
                            break;
                        }
                    }
                }
                let end = self.expect(T::RParen)?;
                return Ok(Expr {
                    span: name.span.to(end),
                    kind: ExprKind::Call { name, args },
                });
            }
            _ => return self.error_expected("an expression"),
        };
        self.bump();
        Ok(Expr { kind, span })
    }
}
