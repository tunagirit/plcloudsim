//! Name resolution and type checking: AST → typed IR.

use std::collections::HashMap;

use plcloudsim_core::Value;

use crate::ast::{self, BinaryOp, ExprKind as A, UnaryOp};
use crate::diagnostic::{Diagnostics, Span};
use crate::exec;
use crate::ir::{self, CompiledProgram, ExprKind, Type, VarInfo};

pub fn check(program: &ast::ProgramDecl, d: &mut Diagnostics) -> CompiledProgram {
    let mut c = Checker {
        d,
        vars: Vec::new(),
        lookup: HashMap::new(),
        in_init: false,
    };
    for decl in &program.vars {
        c.declare(decl);
    }
    let body = c.stmts(&program.body);
    CompiledProgram {
        name: program.name.name.clone(),
        vars: c.vars,
        body,
    }
}

struct Checker<'d> {
    d: &'d mut Diagnostics,
    vars: Vec<VarInfo>,
    /// Upper-cased name → slot. IEC 61131-3 identifiers are case-insensitive.
    lookup: HashMap<String, usize>,
    /// Checking an initial value, where only constants are allowed.
    in_init: bool,
}

fn is_literal(e: &ast::Expr) -> bool {
    matches!(e.kind, A::Int(_) | A::Real(_))
}

impl Checker<'_> {
    // ── Declarations ─────────────────────────────────────────────────────

    fn declare(&mut self, decl: &ast::VarDecl) {
        let ty = Type::from_name(&decl.ty.name).unwrap_or_else(|| {
            self.d.error(
                decl.ty.span,
                format!(
                    "unknown type '{}'; supported types are BOOL, INT, DINT and REAL",
                    decl.ty.name
                ),
            );
            Type::Int
        });

        let key = decl.name.name.to_ascii_uppercase();
        if self.lookup.contains_key(&key) {
            self.d.error(
                decl.name.span,
                format!("'{}' is declared more than once", decl.name.name),
            );
            return;
        }

        let init = match &decl.init {
            Some(e) => {
                self.in_init = true;
                let checked = self
                    .expr(e, Some(ty))
                    .and_then(|x| self.coerce_assign(x, ty, e.span, &decl.name.name));
                self.in_init = false;
                checked.map_or(ty.default_value(), |x| exec::eval(&x, &[]))
            }
            None => ty.default_value(),
        };

        self.lookup.insert(key, self.vars.len());
        self.vars.push(VarInfo {
            name: decl.name.name.clone(),
            ty,
            init,
        });
    }

    fn resolve(&mut self, id: &ast::Ident) -> Option<usize> {
        let slot = self.lookup.get(&id.name.to_ascii_uppercase()).copied();
        if slot.is_none() {
            self.d
                .error(id.span, format!("unknown variable '{}'", id.name));
        }
        slot
    }

    /// Accepts `e` for a target of type `target`, widening if allowed.
    fn coerce_assign(
        &mut self,
        e: ir::Expr,
        target: Type,
        span: Span,
        name: &str,
    ) -> Option<ir::Expr> {
        if e.ty.can_widen_to(target) {
            return Some(e.convert(target));
        }
        let hint = if e.ty.is_numeric() && target.is_numeric() {
            format!(" (use {}_TO_{} to convert)", e.ty.name(), target.name())
        } else {
            String::new()
        };
        self.d.error(
            span,
            format!(
                "cannot assign {} value to '{name}' of type {}{hint}",
                e.ty.with_article(),
                target.name()
            ),
        );
        None
    }

    // ── Statements ───────────────────────────────────────────────────────

    fn stmts(&mut self, body: &[ast::Stmt]) -> Vec<ir::Stmt> {
        body.iter().filter_map(|s| self.stmt(s)).collect()
    }

    fn stmt(&mut self, stmt: &ast::Stmt) -> Option<ir::Stmt> {
        match stmt {
            ast::Stmt::Assign { target, value } => {
                let slot = self.resolve(target);
                let ty = slot.map(|i| self.vars[i].ty);
                let checked = self.expr(value, ty);
                let (slot, ty, checked) = (slot?, ty?, checked?);
                let name = self.vars[slot].name.clone();
                let value = self.coerce_assign(checked, ty, value.span, &name)?;
                Some(ir::Stmt::Assign { slot, value })
            }
            ast::Stmt::If {
                branches,
                else_body,
            } => {
                let mut checked = Vec::new();
                for (cond, body) in branches {
                    let cond = self.condition(cond);
                    let body = self.stmts(body);
                    if let Some(cond) = cond {
                        checked.push((cond, body));
                    }
                }
                Some(ir::Stmt::If {
                    branches: checked,
                    else_body: self.stmts(else_body),
                })
            }
        }
    }

    fn condition(&mut self, e: &ast::Expr) -> Option<ir::Expr> {
        let checked = self.expr(e, Some(Type::Bool))?;
        if checked.ty != Type::Bool {
            self.d.error(
                e.span,
                format!("condition must be BOOL, found {}", checked.ty.name()),
            );
            return None;
        }
        Some(checked)
    }

    // ── Expressions ──────────────────────────────────────────────────────

    /// `hint` is the type the context expects; untyped literals adopt it.
    fn expr(&mut self, e: &ast::Expr, hint: Option<Type>) -> Option<ir::Expr> {
        match &e.kind {
            A::Bool(b) => Some(ir::Expr::constant(Value::Bool(*b))),
            A::Int(n) => self.int_literal(*n, hint, e.span),
            A::Real(r) => Some(ir::Expr::constant(Value::Real(*r as f32))),
            A::Var(id) => {
                if self.in_init {
                    self.d.error(id.span, "initial values must be constants");
                    return None;
                }
                let slot = self.resolve(id)?;
                Some(ir::Expr {
                    kind: ExprKind::Load(slot),
                    ty: self.vars[slot].ty,
                })
            }
            A::Call { name, args } => self.call(name, args, e.span),
            A::Unary(op, inner) => self.unary(*op, inner, hint),
            A::Binary(op, a, b) => self.binary(*op, a, b, hint, e.span),
        }
    }

    fn int_literal(&mut self, n: i64, hint: Option<Type>, span: Span) -> Option<ir::Expr> {
        let as_int = i16::try_from(n).ok();
        let as_dint = i32::try_from(n).ok();
        let value = match (hint, as_int, as_dint) {
            (Some(Type::Real), _, _) => Value::Real(n as f32),
            (Some(Type::DInt), _, Some(v)) => Value::DInt(v),
            (_, Some(v), _) => Value::Int(v),
            (_, None, Some(v)) => Value::DInt(v),
            (_, None, None) => {
                self.d
                    .error(span, format!("integer {n} is out of range for DINT"));
                return None;
            }
        };
        Some(ir::Expr::constant(value))
    }

    /// Type conversion functions such as `INT_TO_REAL(x)`.
    fn call(&mut self, name: &ast::Ident, args: &[ast::Expr], span: Span) -> Option<ir::Expr> {
        let upper = name.name.to_ascii_uppercase();
        let conversion = upper
            .split_once("_TO_")
            .and_then(|(from, to)| Some((Type::from_name(from)?, Type::from_name(to)?)))
            .filter(|(from, to)| from != to);
        let Some((from, to)) = conversion else {
            self.d
                .error(name.span, format!("unknown function '{}'", name.name));
            return None;
        };
        if args.len() != 1 {
            self.d.error(
                span,
                format!(
                    "{} takes exactly 1 argument, found {}",
                    name.name,
                    args.len()
                ),
            );
            return None;
        }

        let arg = self.expr(&args[0], Some(from))?;
        if !arg.ty.can_widen_to(from) {
            self.d.error(
                args[0].span,
                format!(
                    "{} expects {} argument, found {}",
                    name.name,
                    from.with_article(),
                    arg.ty.name()
                ),
            );
            return None;
        }
        Some(arg.convert(from).convert(to))
    }

    fn unary(&mut self, op: UnaryOp, inner: &ast::Expr, hint: Option<Type>) -> Option<ir::Expr> {
        let (operand, ok, message) = match op {
            UnaryOp::Neg => {
                let x = self.expr(inner, hint)?;
                let ok = x.ty.is_numeric();
                (x, ok, "'-' needs a numeric operand")
            }
            UnaryOp::Not => {
                let x = self.expr(inner, Some(Type::Bool))?;
                let ok = x.ty == Type::Bool;
                (
                    x,
                    ok,
                    "NOT needs a BOOL operand (bitwise NOT on integers is not supported yet)",
                )
            }
        };
        if !ok {
            self.d.error(
                inner.span,
                format!("{message}, found {}", operand.ty.name()),
            );
            return None;
        }
        let ty = operand.ty;
        Some(ir::Expr {
            kind: ExprKind::Unary(op, Box::new(operand)),
            ty,
        })
    }

    fn binary(
        &mut self,
        op: BinaryOp,
        a: &ast::Expr,
        b: &ast::Expr,
        hint: Option<Type>,
        span: Span,
    ) -> Option<ir::Expr> {
        use BinaryOp as B;
        let make = |l: ir::Expr, r: ir::Expr, ty: Type| ir::Expr {
            kind: ExprKind::Binary(op, Box::new(l), Box::new(r)),
            ty,
        };

        match op {
            B::And | B::Or | B::Xor => {
                let l = self.expr(a, Some(Type::Bool));
                let r = self.expr(b, Some(Type::Bool));
                let (l, r) = (l?, r?);
                if l.ty != Type::Bool || r.ty != Type::Bool {
                    self.d.error(
                        span,
                        format!(
                            "{} needs BOOL operands, found {} and {} \
                             (bitwise operations on integers are not supported yet)",
                            op.symbol(),
                            l.ty.name(),
                            r.ty.name()
                        ),
                    );
                    return None;
                }
                Some(make(l, r, Type::Bool))
            }
            B::Eq | B::Ne => {
                let (l, r) = self.operands(a, b, None)?;
                if l.ty == Type::Bool && r.ty == Type::Bool {
                    return Some(make(l, r, Type::Bool));
                }
                let (l, r) = self.unify(op, l, r, span)?;
                Some(make(l, r, Type::Bool))
            }
            B::Lt | B::Le | B::Gt | B::Ge => {
                let (l, r) = self.operands(a, b, None)?;
                let (l, r) = self.unify(op, l, r, span)?;
                Some(make(l, r, Type::Bool))
            }
            B::Add | B::Sub | B::Mul | B::Div | B::Mod => {
                let (l, r) = self.operands(a, b, hint)?;
                let (l, r) = self.unify(op, l, r, span)?;
                let ty = l.ty;
                if op == B::Mod && ty == Type::Real {
                    self.d.error(span, "MOD needs integer operands, found REAL");
                    return None;
                }
                Some(make(l, r, ty))
            }
        }
    }

    /// Checks both operands; an untyped literal adopts the other side's type.
    fn operands(
        &mut self,
        a: &ast::Expr,
        b: &ast::Expr,
        hint: Option<Type>,
    ) -> Option<(ir::Expr, ir::Expr)> {
        if is_literal(a) && !is_literal(b) {
            let r = self.expr(b, hint)?;
            let l = self.expr(a, Some(r.ty))?;
            Some((l, r))
        } else {
            let l = self.expr(a, hint)?;
            let r = self.expr(b, Some(l.ty))?;
            Some((l, r))
        }
    }

    /// Brings two numeric operands to a common type by widening one of them.
    fn unify(
        &mut self,
        op: BinaryOp,
        l: ir::Expr,
        r: ir::Expr,
        span: Span,
    ) -> Option<(ir::Expr, ir::Expr)> {
        if !l.ty.is_numeric() || !r.ty.is_numeric() {
            self.d.error(
                span,
                format!(
                    "'{}' needs numeric operands, found {} and {}",
                    op.symbol(),
                    l.ty.name(),
                    r.ty.name()
                ),
            );
            return None;
        }
        let ty = if l.ty.can_widen_to(r.ty) { r.ty } else { l.ty };
        Some((l.convert(ty), r.convert(ty)))
    }
}
