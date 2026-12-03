//! Name resolution, memory layout and type checking: AST → typed IR.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use plcloudsim_core::Value;

use crate::ast::{
    self, BinaryOp, ExprKind as A, Init, Item, PouKind, TypeSpec, UnaryOp, VarSection,
};
use crate::diagnostic::{Diagnostics, Span};
use crate::exec;
use crate::ir::{
    self, Addr, Builtin, CompiledProgram, Elem, ExprKind, FbCode, FunctionCode, IndexTerm,
    OutputBinding, Store, TagInfo,
};

const DEFAULT_STRING_LEN: u16 = 254;
const MAX_ARRAY_ELEMENTS: usize = 1_000_000;

// ── Types and symbols ───────────────────────────────────────────────────

/// The full type of a variable (expressions only ever have an [`Elem`] type).
#[derive(Debug, Clone, PartialEq)]
enum Ty {
    Elem(Elem),
    String(u16),
    Array(Rc<ArrayTy>),
    Struct(usize),
    Fb(usize),
}

#[derive(Debug, PartialEq)]
struct ArrayTy {
    dims: Vec<(i128, i128)>,
    elem: Ty,
}

impl ArrayTy {
    fn count(&self) -> usize {
        self.dims
            .iter()
            .map(|&(lo, hi)| usize::try_from(hi - lo + 1).unwrap_or(0))
            .product()
    }
}

/// Elementary type and maximum string length of a scalar type.
fn leaf(ty: &Ty) -> Option<(Elem, Option<u16>)> {
    match ty {
        Ty::Elem(e) => Some((*e, None)),
        Ty::String(n) => Some((Elem::String, Some(*n))),
        _ => None,
    }
}

#[derive(Debug, Clone)]
enum Sym {
    Var {
        offset: usize,
        ty: Ty,
        section: VarSection,
    },
    Const {
        value: Value,
        elem: Elem,
    },
}

#[derive(Debug, Clone)]
struct VarEntry {
    name: String,
    offset: usize,
    ty: Ty,
    section: VarSection,
    span: Span,
}

#[derive(Default)]
struct Scope {
    parent: Option<usize>,
    global: bool,
    syms: HashMap<String, Sym>,
    /// Variables in declaration order.
    vars: Vec<VarEntry>,
}

struct EnumInfo {
    name: String,
    values: Vec<(String, i128)>,
}

struct StructInfo {
    name: String,
    fields: Vec<VarEntry>,
    lookup: HashMap<String, usize>,
    size: usize,
    image: Vec<Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Pending,
    InProgress,
    Done,
}

struct FbInfo<'a> {
    decl: &'a ast::Pou,
    state: State,
    scope: usize,
    size: usize,
    image: Vec<Value>,
    temps: Vec<(usize, Value)>,
}

struct FnInfo<'a> {
    decl: &'a ast::Pou,
    done: bool,
    scope: usize,
    frame: Vec<Value>,
    params: Vec<VarEntry>,
    result: Option<(usize, Ty)>,
}

struct TypeEntry<'a> {
    decl: &'a ast::TypeDecl,
    state: State,
    ty: Option<Ty>,
}

/// Memory being laid out for one scope.
#[derive(Default)]
struct Builder {
    size: usize,
    image: Vec<Value>,
    retain: Vec<bool>,
    temps: Vec<(usize, Value)>,
}

/// A resolved variable reference.
struct Place {
    addr: Addr,
    ty: Ty,
    writable: bool,
    text: String,
}

fn upper(s: &str) -> String {
    s.to_ascii_uppercase()
}

fn is_literal(e: &ast::Expr) -> bool {
    matches!(e.kind, A::Int(_) | A::Real(_))
}

/// `INT_TO_REAL` → (Some(INT), REAL); `TO_REAL` → (None, REAL).
fn conversion(key: &str) -> Option<(Option<Elem>, Elem)> {
    if let Some(to) = key.strip_prefix("TO_") {
        return Some((None, Elem::from_name(to)?));
    }
    let (from, to) = key.split_once("_TO_")?;
    let (from, to) = (Elem::from_name(from)?, Elem::from_name(to)?);
    (from != to).then_some((Some(from), to))
}

fn builtin_name(b: Builtin) -> String {
    match b {
        Builtin::SystemTime => "__SYSTEM_TIME".to_string(),
        other => format!("{other:?}").to_ascii_uppercase(),
    }
}

// ── Entry point ─────────────────────────────────────────────────────────

pub fn check(files: &[&ast::SourceFile], d: &mut Diagnostics) -> Option<CompiledProgram> {
    let mut c = Checker {
        d,
        names: HashSet::new(),
        types: HashMap::new(),
        enums: Vec::new(),
        structs: Vec::new(),
        fbs: Vec::new(),
        fb_lookup: HashMap::new(),
        functions: Vec::new(),
        fn_lookup: HashMap::new(),
        programs: Vec::new(),
        global_blocks: Vec::new(),
        scopes: vec![Scope {
            global: true,
            ..Scope::default()
        }],
        cur: 0,
        globals: Builder::default(),
        const_ctx: None,
        loop_depth: 0,
        located: Vec::new(),
    };
    c.collect(files);
    c.run()
}

struct Checker<'a, 'd> {
    d: &'d mut Diagnostics,
    /// Upper-cased names of types, function blocks and functions.
    names: HashSet<String>,
    types: HashMap<String, TypeEntry<'a>>,
    enums: Vec<EnumInfo>,
    structs: Vec<StructInfo>,
    fbs: Vec<FbInfo<'a>>,
    fb_lookup: HashMap<String, usize>,
    functions: Vec<FnInfo<'a>>,
    fn_lookup: HashMap<String, usize>,
    programs: Vec<&'a ast::Pou>,
    global_blocks: Vec<&'a ast::VarBlock>,
    /// Scope 0 holds the global variables and constants.
    scopes: Vec<Scope>,
    cur: usize,
    globals: Builder,
    /// Set while checking something that must be constant; holds the error message.
    const_ctx: Option<&'static str>,
    loop_depth: usize,
    /// Global variables located at direct addresses.
    located: Vec<crate::located::Located>,
}

impl<'a> Checker<'a, '_> {
    // ── Collecting declarations ──────────────────────────────────────────

    fn define(&mut self, id: &ast::Ident) -> bool {
        let key = upper(&id.name);
        if Elem::from_name(&key).is_some()
            || Builtin::from_name(&key).is_some()
            || conversion(&key).is_some()
        {
            self.d.error(
                id.span,
                format!("'{}' is a built-in name and cannot be redefined", id.name),
            );
            return false;
        }
        if !self.names.insert(key) {
            self.d
                .error(id.span, format!("'{}' is already defined", id.name));
            return false;
        }
        true
    }

    fn collect(&mut self, files: &[&'a ast::SourceFile]) {
        for file in files {
            for item in &file.items {
                match item {
                    Item::Pou(pou) => match &pou.kind {
                        PouKind::Program => self.programs.push(pou),
                        PouKind::FunctionBlock => {
                            if self.define(&pou.name) {
                                self.fb_lookup.insert(upper(&pou.name.name), self.fbs.len());
                                self.fbs.push(FbInfo {
                                    decl: pou,
                                    state: State::Pending,
                                    scope: 0,
                                    size: 0,
                                    image: Vec::new(),
                                    temps: Vec::new(),
                                });
                            }
                        }
                        PouKind::Function { .. } => {
                            if self.define(&pou.name) {
                                self.fn_lookup
                                    .insert(upper(&pou.name.name), self.functions.len());
                                self.functions.push(FnInfo {
                                    decl: pou,
                                    done: false,
                                    scope: 0,
                                    frame: Vec::new(),
                                    params: Vec::new(),
                                    result: None,
                                });
                            }
                        }
                    },
                    Item::Types(decls) => {
                        for decl in decls {
                            if self.define(&decl.name) {
                                self.types.insert(
                                    upper(&decl.name.name),
                                    TypeEntry {
                                        decl,
                                        state: State::Pending,
                                        ty: None,
                                    },
                                );
                            }
                        }
                    }
                    Item::Globals(block) => self.global_blocks.push(block),
                }
            }
        }
    }

    fn run(mut self) -> Option<CompiledProgram> {
        // Resolve every TYPE, so that errors in unused types are reported too.
        let mut keys: Vec<(String, Span)> = self
            .types
            .iter()
            .map(|(k, t)| (k.clone(), t.decl.name.span))
            .collect();
        keys.sort_by_key(|(_, span)| span.start);
        for (key, span) in keys {
            self.resolve_type(&key, span);
        }

        // Globals: constants first so that everything else can use them.
        let blocks = self.global_blocks.clone();
        let mut globals = std::mem::take(&mut self.globals);
        for block in blocks.iter().filter(|b| b.constant) {
            self.declare_block(block, 0, &mut globals);
        }
        for block in blocks.iter().filter(|b| !b.constant) {
            self.declare_block(block, 0, &mut globals);
        }
        self.globals = globals;

        for id in 0..self.fbs.len() {
            self.fb_layout(id);
        }
        for id in 0..self.functions.len() {
            self.fn_layout(id);
        }

        let program = match self.programs.as_slice() {
            [] => {
                self.d.error(
                    Span::new(0, 0),
                    "no PROGRAM found; write PROGRAM Main ... END_PROGRAM",
                );
                None
            }
            [first, rest @ ..] => {
                for extra in rest {
                    self.d
                        .error(extra.name.span, "only one PROGRAM is supported for now");
                }
                Some(*first)
            }
        };

        // Bodies
        let mut function_blocks = Vec::new();
        for id in 0..self.fbs.len() {
            let decl = self.fbs[id].decl;
            self.cur = self.fbs[id].scope;
            let body = self.stmts(&decl.body);
            function_blocks.push(FbCode {
                name: decl.name.name.clone(),
                temps: self.fbs[id].temps.clone(),
                body,
            });
        }
        let mut functions = Vec::new();
        for id in 0..self.functions.len() {
            let decl = self.functions[id].decl;
            self.cur = self.functions[id].scope;
            let body = self.stmts(&decl.body);
            functions.push(FunctionCode {
                name: decl.name.name.clone(),
                frame: self.functions[id].frame.clone(),
                result: self.functions[id]
                    .result
                    .as_ref()
                    .map(|(offset, _)| *offset),
                body,
            });
        }

        let program = program?;
        let (layout, scope) = self.layout_pou(program);
        for var in &self.scopes[scope].vars {
            if self.scopes[0].syms.contains_key(&upper(&var.name)) {
                self.d.error(
                    var.span,
                    format!("'{}' is also declared as a global variable", var.name),
                );
            }
        }
        self.cur = scope;
        let body = self.stmts(&program.body);

        let program_base = self.globals.size;
        let mut tags = Vec::new();
        for var in &self.scopes[0].vars {
            self.flatten(var.name.clone(), &var.ty, var.offset, &mut tags);
        }
        for var in &self.scopes[scope].vars {
            if var.section != VarSection::Temp {
                self.flatten(
                    var.name.clone(),
                    &var.ty,
                    program_base + var.offset,
                    &mut tags,
                );
            }
        }

        let mut image = std::mem::take(&mut self.globals.image);
        image.extend(layout.image);
        let mut retain = std::mem::take(&mut self.globals.retain);
        retain.extend(layout.retain);

        let mut located = std::mem::take(&mut self.located);
        crate::located::link(&mut located);
        let mut located_at = vec![usize::MAX; image.len()];
        for (i, l) in located.iter().enumerate() {
            located_at[l.slot] = i;
        }

        Some(CompiledProgram {
            located,
            located_at,
            name: program.name.name.clone(),
            static_size: image.len(),
            image,
            retain,
            tags,
            program_base,
            program_temps: layout.temps,
            body,
            function_blocks,
            functions,
        })
    }

    // ── Names in messages ────────────────────────────────────────────────

    fn tname(&self, e: Elem) -> String {
        match e {
            Elem::Enum(id) => self.enums[id].name.clone(),
            other => other.name().to_string(),
        }
    }

    fn with_article(&self, e: Elem) -> String {
        let name = self.tname(e);
        let vowel = match e {
            // Elementary type names are read letter by letter: "an LREAL", "an SINT".
            Elem::Enum(_) => name.starts_with(['A', 'E', 'I', 'O', 'U', 'a', 'e', 'i', 'o', 'u']),
            _ => name.starts_with(['A', 'E', 'I', 'O', 'L', 'S']),
        };
        format!("{} {name}", if vowel { "an" } else { "a" })
    }

    fn ty_name(&self, ty: &Ty) -> String {
        match ty {
            Ty::Elem(e) => self.tname(*e),
            Ty::String(n) => format!("STRING[{n}]"),
            Ty::Array(a) => {
                let dims: Vec<_> = a
                    .dims
                    .iter()
                    .map(|(lo, hi)| format!("{lo}..{hi}"))
                    .collect();
                format!("ARRAY[{}] OF {}", dims.join(", "), self.ty_name(&a.elem))
            }
            Ty::Struct(id) => self.structs[*id].name.clone(),
            Ty::Fb(id) => self.fbs[*id].decl.name.name.clone(),
        }
    }

    // ── Types and layout ─────────────────────────────────────────────────

    fn size_of(&self, ty: &Ty) -> usize {
        match ty {
            Ty::Elem(_) | Ty::String(_) => 1,
            Ty::Array(a) => a.count() * self.size_of(&a.elem),
            Ty::Struct(id) => self.structs[*id].size,
            Ty::Fb(id) => self.fbs[*id].size,
        }
    }

    fn default_image(&self, ty: &Ty) -> Vec<Value> {
        match ty {
            Ty::Elem(Elem::Enum(id)) => {
                let first = self.enums[*id].values.first().map_or(0, |(_, v)| *v);
                vec![exec::int_value(first, Elem::DInt)]
            }
            Ty::Elem(e) => vec![e.default_value()],
            Ty::String(_) => vec![Value::String(String::new())],
            Ty::Array(a) => {
                let one = self.default_image(&a.elem);
                let mut out = Vec::with_capacity(one.len() * a.count());
                for _ in 0..a.count() {
                    out.extend(one.iter().cloned());
                }
                out
            }
            Ty::Struct(id) => self.structs[*id].image.clone(),
            Ty::Fb(id) => self.fbs[*id].image.clone(),
        }
    }

    fn resolve_spec(&mut self, spec: &'a TypeSpec) -> Option<Ty> {
        match spec {
            TypeSpec::Named(id) => {
                let key = upper(&id.name);
                if let Some(e) = Elem::from_name(&key) {
                    return Some(if e == Elem::String {
                        Ty::String(DEFAULT_STRING_LEN)
                    } else {
                        Ty::Elem(e)
                    });
                }
                if self.types.contains_key(&key) {
                    return self.resolve_type(&key, id.span);
                }
                if let Some(&fb) = self.fb_lookup.get(&key) {
                    if self.fb_layout(fb) {
                        return Some(Ty::Fb(fb));
                    }
                    self.d.error(
                        id.span,
                        format!(
                            "function block '{}' cannot contain an instance of itself",
                            id.name
                        ),
                    );
                    return None;
                }
                if self.fn_lookup.contains_key(&key) {
                    self.d
                        .error(id.span, format!("'{}' is a function, not a type", id.name));
                    return None;
                }
                if key == "VOID" {
                    self.d
                        .error(id.span, "VOID can only be a function return type");
                    return None;
                }
                self.d.error(id.span, format!("unknown type '{}'", id.name));
                None
            }
            TypeSpec::String { len, span } => {
                let n = match len {
                    Some(e) => self.const_int(e, "string lengths must be constants")?,
                    None => DEFAULT_STRING_LEN.into(),
                };
                match u16::try_from(n) {
                    Ok(n) if n > 0 => Some(Ty::String(n)),
                    _ => {
                        self.d
                            .error(*span, "string length must be between 1 and 65535");
                        None
                    }
                }
            }
            TypeSpec::Array { ranges, elem, span } => {
                let mut dims = Vec::new();
                for (lo, hi) in ranges {
                    let l = self.const_int(lo, "array bounds must be constants");
                    let h = self.const_int(hi, "array bounds must be constants");
                    let (l, h) = (l?, h?);
                    if h < l {
                        self.d.error(
                            lo.span.to(hi.span),
                            format!("array range {l}..{h} is empty"),
                        );
                        return None;
                    }
                    dims.push((l, h));
                }
                let elem = self.resolve_spec(elem)?;
                let array = ArrayTy { dims, elem };
                let total = array
                    .dims
                    .iter()
                    .try_fold(1_usize, |acc, &(lo, hi)| {
                        acc.checked_mul(usize::try_from(hi - lo + 1).ok()?)
                    })
                    .and_then(|n| n.checked_mul(self.size_of(&array.elem)));
                if total.is_none_or(|n| n > MAX_ARRAY_ELEMENTS) {
                    self.d.error(
                        *span,
                        format!("array is too large (limit: {MAX_ARRAY_ELEMENTS} elements)"),
                    );
                    return None;
                }
                Some(Ty::Array(Rc::new(array)))
            }
            TypeSpec::Struct { fields, span } => {
                self.make_struct("STRUCT", fields, *span).map(Ty::Struct)
            }
            TypeSpec::Enum { values, .. } => self
                .make_enum("enumeration", values)
                .map(|id| Ty::Elem(Elem::Enum(id))),
        }
    }

    fn resolve_type(&mut self, key: &str, span: Span) -> Option<Ty> {
        let entry = self.types.get_mut(key).expect("checked by caller");
        match entry.state {
            State::Done => return entry.ty.clone(),
            State::InProgress => {
                let name = entry.decl.name.name.clone();
                self.d
                    .error(span, format!("type '{name}' refers to itself"));
                return None;
            }
            State::Pending => entry.state = State::InProgress,
        }
        let decl = entry.decl;

        let saved = self.cur;
        self.cur = 0;
        let ty = match &decl.spec {
            TypeSpec::Struct { fields, span } => self
                .make_struct(&decl.name.name, fields, *span)
                .map(Ty::Struct),
            TypeSpec::Enum { values, .. } => self
                .make_enum(&decl.name.name, values)
                .map(|id| Ty::Elem(Elem::Enum(id))),
            other => self.resolve_spec(other),
        };
        if let Some(init) = &decl.init {
            self.d.error(
                init.span(),
                "initial values in TYPE declarations are only supported for STRUCT fields",
            );
        }
        self.cur = saved;

        let entry = self.types.get_mut(key).expect("checked by caller");
        entry.state = State::Done;
        entry.ty = ty.clone();
        ty
    }

    fn make_struct(&mut self, name: &str, fields: &'a [ast::VarDecl], span: Span) -> Option<usize> {
        let mut entries: Vec<VarEntry> = Vec::new();
        let mut lookup = HashMap::new();
        let mut image = Vec::new();
        for field in fields {
            let Some(ty) = self.resolve_spec(&field.ty) else {
                continue;
            };
            let key = upper(&field.name.name);
            if lookup.contains_key(&key) {
                self.d.error(
                    field.name.span,
                    format!("field '{}' is declared more than once", field.name.name),
                );
                continue;
            }
            let mut init = self.default_image(&ty);
            if let Some(value) = &field.init {
                self.apply_init(&mut init, &ty, value, &field.name.name);
            }
            lookup.insert(key, entries.len());
            entries.push(VarEntry {
                name: field.name.name.clone(),
                offset: image.len(),
                ty,
                section: VarSection::Var,
                span: field.name.span,
            });
            image.extend(init);
        }
        if fields.is_empty() {
            self.d.error(span, "STRUCT needs at least one field");
            return None;
        }
        self.structs.push(StructInfo {
            name: name.to_string(),
            fields: entries,
            lookup,
            size: image.len(),
            image,
        });
        Some(self.structs.len() - 1)
    }

    fn make_enum(
        &mut self,
        name: &str,
        values: &'a [(ast::Ident, Option<ast::Expr>)],
    ) -> Option<usize> {
        let mut out: Vec<(String, i128)> = Vec::new();
        let mut next = 0_i128;
        for (id, value) in values {
            if out.iter().any(|(n, _)| n.eq_ignore_ascii_case(&id.name)) {
                self.d.error(
                    id.span,
                    format!("enumeration value '{}' is declared more than once", id.name),
                );
                continue;
            }
            let n = match value {
                Some(e) => match self.const_int(e, "enumeration values must be constants") {
                    Some(n) => n,
                    None => continue,
                },
                None => next,
            };
            if i32::try_from(n).is_err() {
                self.d.error(
                    id.span,
                    format!("enumeration value {n} is out of range for DINT"),
                );
                continue;
            }
            out.push((id.name.clone(), n));
            next = n + 1;
        }
        self.enums.push(EnumInfo {
            name: name.to_string(),
            values: out,
        });
        Some(self.enums.len() - 1)
    }

    fn new_scope(&mut self) -> usize {
        self.scopes.push(Scope {
            parent: Some(0),
            ..Scope::default()
        });
        self.scopes.len() - 1
    }

    fn declare_block(&mut self, block: &'a ast::VarBlock, scope: usize, b: &mut Builder) {
        let saved = self.cur;
        self.cur = scope;
        for decl in &block.decls {
            let Some(ty) = self.resolve_spec(&decl.ty) else {
                continue;
            };
            let key = upper(&decl.name.name);
            if self.scopes[scope].syms.contains_key(&key) {
                self.d.error(
                    decl.name.span,
                    format!("'{}' is declared more than once", decl.name.name),
                );
                continue;
            }

            if block.constant {
                let Some((elem, _)) = leaf(&ty) else {
                    self.d.error(
                        decl.name.span,
                        "constants must have an elementary type or STRING",
                    );
                    continue;
                };
                let Some(init) = &decl.init else {
                    self.d.error(
                        decl.name.span,
                        format!("constant '{}' needs a value", decl.name.name),
                    );
                    continue;
                };
                let mut image = self.default_image(&ty);
                if self.apply_init(&mut image, &ty, init, &decl.name.name) {
                    let value = image.remove(0);
                    self.scopes[scope]
                        .syms
                        .insert(key, Sym::Const { value, elem });
                }
                continue;
            }

            let offset = b.size;
            if let Some((text, span)) = &decl.location {
                let located = if block.section != VarSection::Global {
                    Err(
                        "only global variables (VAR_GLOBAL) can be located at a direct address"
                            .to_string(),
                    )
                } else if let Ty::Elem(elem) = &ty {
                    crate::located::parse_location(text)
                        .and_then(|at| crate::located::check_type(&at, *elem).map(|()| (at, *elem)))
                } else {
                    Err("only elementary variables can be located at a direct address".to_string())
                };
                match located {
                    Ok((at, elem)) => self.located.push(crate::located::Located {
                        slot: offset,
                        elem,
                        at,
                        overlaps: Vec::new(),
                    }),
                    Err(message) => self.d.error(*span, message),
                }
            }
            let mut image = self.default_image(&ty);
            if let Some(init) = &decl.init {
                self.apply_init(&mut image, &ty, init, &decl.name.name);
            }
            if block.section == VarSection::Temp {
                b.temps.extend(
                    image
                        .iter()
                        .cloned()
                        .enumerate()
                        .map(|(i, v)| (offset + i, v)),
                );
            }
            b.size += image.len();
            b.retain
                .extend(std::iter::repeat_n(block.retain, image.len()));
            b.image.extend(image);
            self.scopes[scope].syms.insert(
                key,
                Sym::Var {
                    offset,
                    ty: ty.clone(),
                    section: block.section,
                },
            );
            self.scopes[scope].vars.push(VarEntry {
                name: decl.name.name.clone(),
                offset,
                ty,
                section: block.section,
                span: decl.name.span,
            });
        }
        self.cur = saved;
    }

    /// Lays out the variables of a PROGRAM, FUNCTION or FUNCTION_BLOCK.
    fn layout_pou(&mut self, decl: &'a ast::Pou) -> (Builder, usize) {
        let scope = self.new_scope();
        let mut b = Builder::default();

        if let PouKind::Function { ret: Some(spec) } = &decl.kind {
            let saved = self.cur;
            self.cur = scope;
            let ty = self.resolve_spec(spec);
            self.cur = saved;
            match ty {
                Some(ty) if leaf(&ty).is_some() => {
                    b.image.extend(self.default_image(&ty));
                    b.retain.push(false);
                    b.size = 1;
                    self.scopes[scope].syms.insert(
                        upper(&decl.name.name),
                        Sym::Var {
                            offset: 0,
                            ty,
                            section: VarSection::Var,
                        },
                    );
                }
                Some(_) => self.d.error(
                    spec.span(),
                    "functions can only return elementary types or STRING for now",
                ),
                None => {}
            }
        }

        for block in &decl.blocks {
            match block.section {
                VarSection::InOut => {
                    self.d.error(block.span, "VAR_IN_OUT is not supported yet");
                    continue;
                }
                VarSection::Global => {
                    self.d.error(
                        block.span,
                        "VAR_GLOBAL must be declared outside of PROGRAM, FUNCTION and FUNCTION_BLOCK",
                    );
                    continue;
                }
                _ => {}
            }
            self.declare_block(block, scope, &mut b);
        }
        (b, scope)
    }

    fn fb_layout(&mut self, id: usize) -> bool {
        match self.fbs[id].state {
            State::Done => true,
            State::InProgress => false,
            State::Pending => {
                self.fbs[id].state = State::InProgress;
                let decl = self.fbs[id].decl;
                let (b, scope) = self.layout_pou(decl);
                let fb = &mut self.fbs[id];
                fb.scope = scope;
                fb.size = b.size;
                fb.image = b.image;
                fb.temps = b.temps;
                fb.state = State::Done;
                true
            }
        }
    }

    fn fn_layout(&mut self, id: usize) {
        if self.functions[id].done {
            return;
        }
        let decl = self.functions[id].decl;
        let (b, scope) = self.layout_pou(decl);
        let params = self.scopes[scope]
            .vars
            .iter()
            .filter(|v| matches!(v.section, VarSection::Input | VarSection::Output))
            .cloned()
            .collect();
        let result = match self.scopes[scope].syms.get(&upper(&decl.name.name)) {
            Some(Sym::Var { offset, ty, .. }) => Some((*offset, ty.clone())),
            _ => None,
        };
        let f = &mut self.functions[id];
        f.scope = scope;
        f.frame = b.image;
        f.params = params;
        f.result = result;
        f.done = true;
    }

    fn flatten(&self, name: String, ty: &Ty, slot: usize, out: &mut Vec<TagInfo>) {
        match ty {
            Ty::Elem(e) => out.push(TagInfo {
                name,
                slot,
                elem: *e,
            }),
            Ty::String(_) => out.push(TagInfo {
                name,
                slot,
                elem: Elem::String,
            }),
            Ty::Array(a) => {
                let elem_size = self.size_of(&a.elem);
                for k in 0..a.count() {
                    let mut rest = k;
                    let mut index = vec![0_i128; a.dims.len()];
                    for (d, &(lo, hi)) in a.dims.iter().enumerate().rev() {
                        let len = usize::try_from(hi - lo + 1).unwrap_or(1);
                        index[d] = lo + (rest % len) as i128;
                        rest /= len;
                    }
                    let label: Vec<_> = index.iter().map(i128::to_string).collect();
                    self.flatten(
                        format!("{name}[{}]", label.join(",")),
                        &a.elem,
                        slot + k * elem_size,
                        out,
                    );
                }
            }
            Ty::Struct(id) => {
                for f in &self.structs[*id].fields {
                    self.flatten(format!("{name}.{}", f.name), &f.ty, slot + f.offset, out);
                }
            }
            Ty::Fb(id) => {
                for v in &self.scopes[self.fbs[*id].scope].vars {
                    if v.section != VarSection::Temp {
                        self.flatten(format!("{name}.{}", v.name), &v.ty, slot + v.offset, out);
                    }
                }
            }
        }
    }

    // ── Constants and initial values ─────────────────────────────────────

    fn const_expr(
        &mut self,
        e: &'a ast::Expr,
        hint: Option<Elem>,
        ctx: &'static str,
    ) -> Option<ir::Expr> {
        let saved = self.const_ctx.replace(ctx);
        let x = self.expr(e, hint);
        self.const_ctx = saved;
        x
    }

    fn eval_const(&mut self, x: &ir::Expr, span: Span) -> Option<Value> {
        match exec::eval_const(x) {
            Ok(v) => Some(v),
            Err(message) => {
                self.d.error(span, message);
                None
            }
        }
    }

    fn const_int(&mut self, e: &'a ast::Expr, ctx: &'static str) -> Option<i128> {
        let x = self.const_expr(e, Some(Elem::LInt), ctx)?;
        if !(x.ty.is_int() || x.ty.is_bits()) {
            self.d.error(
                e.span,
                format!("expected an integer, found {}", self.with_article(x.ty)),
            );
            return None;
        }
        let v = self.eval_const(&x, e.span)?;
        Some(exec::to_i128(&v))
    }

    /// Writes an initializer into `image` (the default image of `ty`).
    /// Returns `false` if it reported an error.
    fn apply_init(&mut self, image: &mut [Value], ty: &Ty, init: &'a Init, name: &str) -> bool {
        match (ty, init) {
            (Ty::Elem(_) | Ty::String(_), Init::Expr(e)) => {
                let (elem, max_len) = leaf(ty).expect("scalar");
                let x = self
                    .const_expr(e, Some(elem), "initial values must be constants")
                    .and_then(|x| self.coerce(x, elem, e.span, &format!("'{name}'")));
                let Some(x) = x else { return false };
                let Some(v) = self.eval_const(&x, e.span) else {
                    return false;
                };
                image[0] = match (v, max_len) {
                    (Value::String(s), Some(n)) => {
                        Value::String(s.chars().take(n.into()).collect())
                    }
                    (v, _) => v,
                };
                true
            }
            (Ty::Array(a), Init::Array { items, .. }) => {
                let a = a.clone();
                let elem_size = self.size_of(&a.elem);
                let count = a.count();
                let mut index = 0;
                let mut ok = true;
                for item in items {
                    let repeat = match &item.repeat {
                        Some(e) => match self.const_int(e, "repeat counts must be constants") {
                            Some(n) => usize::try_from(n).unwrap_or(0),
                            None => {
                                ok = false;
                                continue;
                            }
                        },
                        None => 1,
                    };
                    for _ in 0..repeat {
                        if index >= count {
                            self.d.error(
                                item.span,
                                format!("too many initial values: '{name}' has {count} elements"),
                            );
                            return false;
                        }
                        if let Some(value) = &item.value {
                            let slice = &mut image[index * elem_size..(index + 1) * elem_size];
                            ok &= self.apply_init(slice, &a.elem, value, name);
                        }
                        index += 1;
                    }
                }
                ok
            }
            (Ty::Struct(id), Init::Struct { fields, .. }) => {
                let mut ok = true;
                for (field, value) in fields {
                    let info = &self.structs[*id];
                    let Some(&i) = info.lookup.get(&upper(&field.name)) else {
                        let message = format!("'{}' has no field '{}'", info.name, field.name);
                        self.d.error(field.span, message);
                        ok = false;
                        continue;
                    };
                    let f = info.fields[i].clone();
                    let size = self.size_of(&f.ty);
                    let label = format!("{name}.{}", f.name);
                    ok &= self.apply_init(
                        &mut image[f.offset..f.offset + size],
                        &f.ty,
                        value,
                        &label,
                    );
                }
                ok
            }
            (Ty::Fb(id), Init::Struct { fields, .. }) => {
                let mut ok = true;
                let scope = self.fbs[*id].scope;
                for (field, value) in fields {
                    let member = self.scopes[scope]
                        .vars
                        .iter()
                        .find(|v| {
                            v.section != VarSection::Temp
                                && v.name.eq_ignore_ascii_case(&field.name)
                        })
                        .cloned();
                    let Some(m) = member else {
                        let message = format!(
                            "'{}' has no variable '{}'",
                            self.fbs[*id].decl.name.name, field.name
                        );
                        self.d.error(field.span, message);
                        ok = false;
                        continue;
                    };
                    let size = self.size_of(&m.ty);
                    let label = format!("{name}.{}", m.name);
                    ok &= self.apply_init(
                        &mut image[m.offset..m.offset + size],
                        &m.ty,
                        value,
                        &label,
                    );
                }
                ok
            }
            (_, init) => {
                let message = format!(
                    "this initial value does not match the type of '{name}' ({})",
                    self.ty_name(ty)
                );
                self.d.error(init.span(), message);
                false
            }
        }
    }

    /// Accepts `x` for a target of type `to`, widening if allowed.
    fn coerce(&mut self, x: ir::Expr, to: Elem, span: Span, target: &str) -> Option<ir::Expr> {
        if x.ty.widens_to(to) {
            return Some(x.convert(to));
        }
        let convertible = ![x.ty, to]
            .iter()
            .any(|t| matches!(t, Elem::Bool | Elem::Enum(_)));
        let hint = if convertible {
            format!(" (use {}_TO_{} to convert)", x.ty.name(), to.name())
        } else {
            String::new()
        };
        let message = format!(
            "cannot assign {} value to {target} of type {}{hint}",
            self.with_article(x.ty),
            self.tname(to)
        );
        self.d.error(span, message);
        None
    }

    // ── Names and places ─────────────────────────────────────────────────

    fn lookup(&self, name: &str) -> Option<(Sym, bool)> {
        let key = upper(name);
        let mut scope = Some(self.cur);
        while let Some(i) = scope {
            if let Some(sym) = self.scopes[i].syms.get(&key) {
                return Some((sym.clone(), self.scopes[i].global));
            }
            scope = self.scopes[i].parent;
        }
        None
    }

    fn find_enum_value(&self, name: &str) -> Vec<(usize, i128)> {
        self.enums
            .iter()
            .enumerate()
            .filter_map(|(id, e)| {
                e.values
                    .iter()
                    .find(|(n, _)| n.eq_ignore_ascii_case(name))
                    .map(|(_, v)| (id, *v))
            })
            .collect()
    }

    fn place(&mut self, e: &'a ast::Expr) -> Option<Place> {
        match &e.kind {
            A::Name(id) => match self.lookup(&id.name) {
                Some((Sym::Var { offset, ty, .. }, global)) => {
                    if let Some(ctx) = self.const_ctx {
                        self.d.error(id.span, ctx);
                        return None;
                    }
                    Some(Place {
                        addr: Addr {
                            global,
                            offset,
                            index: Vec::new(),
                        },
                        ty,
                        writable: true,
                        text: id.name.clone(),
                    })
                }
                Some((Sym::Const { .. }, _)) => {
                    self.d.error(
                        id.span,
                        format!("'{}' is a constant and cannot be changed", id.name),
                    );
                    None
                }
                None => {
                    self.d
                        .error(id.span, format!("unknown variable '{}'", id.name));
                    None
                }
            },
            A::Member(base, field) => {
                let mut p = self.place(base)?;
                let key = upper(&field.name);
                match p.ty.clone() {
                    Ty::Struct(id) => {
                        let info = &self.structs[id];
                        let Some(&i) = info.lookup.get(&key) else {
                            let message = format!("'{}' has no field '{}'", p.text, field.name);
                            self.d.error(field.span, message);
                            return None;
                        };
                        p.addr.offset += info.fields[i].offset;
                        p.ty = info.fields[i].ty.clone();
                    }
                    Ty::Fb(id) => {
                        let fb_name = self.fbs[id].decl.name.name.clone();
                        let sym = self.scopes[self.fbs[id].scope].syms.get(&key).cloned();
                        match sym {
                            Some(Sym::Var {
                                offset,
                                ty,
                                section,
                            }) => {
                                match section {
                                    VarSection::Input => {}
                                    VarSection::Output => p.writable = false,
                                    _ => {
                                        self.d.error(
                                            field.span,
                                            format!(
                                                "'{}' is internal to {fb_name}; only its inputs and outputs can be used from outside",
                                                field.name
                                            ),
                                        );
                                        return None;
                                    }
                                }
                                p.addr.offset += offset;
                                p.ty = ty;
                            }
                            _ => {
                                self.d.error(
                                    field.span,
                                    format!("{fb_name} has no input or output '{}'", field.name),
                                );
                                return None;
                            }
                        }
                    }
                    other => {
                        let message = format!(
                            "'{}' is {} and has no members",
                            p.text,
                            self.ty_name(&other)
                        );
                        self.d.error(field.span, message);
                        return None;
                    }
                }
                p.text = format!("{}.{}", p.text, field.name);
                Some(p)
            }
            A::Index(base, indexes) => {
                let mut p = self.place(base)?;
                let Ty::Array(a) = p.ty.clone() else {
                    let message = format!("'{}' is not an array", p.text);
                    self.d.error(base.span, message);
                    return None;
                };
                if indexes.len() != a.dims.len() {
                    self.d.error(
                        e.span,
                        format!(
                            "'{}' needs {} index(es), found {}",
                            p.text,
                            a.dims.len(),
                            indexes.len()
                        ),
                    );
                    return None;
                }
                let elem_size = self.size_of(&a.elem);
                let mut stride = elem_size * a.count();
                for (index, &(lo, hi)) in indexes.iter().zip(&a.dims) {
                    stride /= usize::try_from(hi - lo + 1).unwrap_or(1);
                    let x = self.expr(index, Some(Elem::DInt))?;
                    if !x.ty.is_int() {
                        let message = format!(
                            "array indexes must be integers, found {}",
                            self.with_article(x.ty)
                        );
                        self.d.error(index.span, message);
                        return None;
                    }
                    if let Some(v) = x.as_const() {
                        let n = exec::to_i128(v);
                        if n < lo || n > hi {
                            self.d.error(
                                index.span,
                                format!("index {n} is out of bounds {lo}..{hi}"),
                            );
                            return None;
                        }
                        p.addr.offset += usize::try_from(n - lo).expect("in bounds") * stride;
                    } else {
                        p.addr.index.push(IndexTerm {
                            expr: x,
                            lower: lo,
                            upper: hi,
                            stride,
                        });
                    }
                }
                p.ty = a.elem.clone();
                p.text = format!("{}[...]", p.text);
                Some(p)
            }
            _ => {
                self.d.error(e.span, "expected a variable");
                None
            }
        }
    }

    // ── Statements ───────────────────────────────────────────────────────

    fn stmts(&mut self, body: &'a [ast::Stmt]) -> Vec<ir::Stmt> {
        body.iter().filter_map(|s| self.stmt(s)).collect()
    }

    fn in_loop<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        self.loop_depth += 1;
        let out = f(self);
        self.loop_depth -= 1;
        out
    }

    fn stmt(&mut self, stmt: &'a ast::Stmt) -> Option<ir::Stmt> {
        match stmt {
            ast::Stmt::Assign { target, value } => self.assign(target, value),
            ast::Stmt::Call { callee, args, span } => self.call_stmt(callee, args, *span),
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
            ast::Stmt::Case {
                selector,
                arms,
                else_body,
            } => self.case_stmt(selector, arms, else_body),
            ast::Stmt::For {
                var,
                start,
                end,
                step,
                body,
            } => self.for_stmt(var, start, end, step.as_ref(), body),
            ast::Stmt::While { cond, body } => {
                let cond = self.condition(cond);
                let body = self.in_loop(|c| c.stmts(body));
                Some(ir::Stmt::While { cond: cond?, body })
            }
            ast::Stmt::Repeat { body, until } => {
                let body = self.in_loop(|c| c.stmts(body));
                let until = self.condition(until)?;
                Some(ir::Stmt::Repeat { body, until })
            }
            ast::Stmt::Exit(span) | ast::Stmt::Continue(span) => {
                let exit = matches!(stmt, ast::Stmt::Exit(_));
                if self.loop_depth == 0 {
                    let word = if exit { "EXIT" } else { "CONTINUE" };
                    self.d
                        .error(*span, format!("{word} can only be used inside a loop"));
                    return None;
                }
                Some(if exit {
                    ir::Stmt::Exit
                } else {
                    ir::Stmt::Continue
                })
            }
            ast::Stmt::Return(_) => Some(ir::Stmt::Return),
            ast::Stmt::Block(body) => Some(ir::Stmt::Block(self.stmts(body))),
        }
    }

    fn condition(&mut self, e: &'a ast::Expr) -> Option<ir::Expr> {
        let x = self.expr(e, Some(Elem::Bool))?;
        if x.ty != Elem::Bool {
            let message = format!("condition must be BOOL, found {}", self.tname(x.ty));
            self.d.error(e.span, message);
            return None;
        }
        Some(x)
    }

    fn assign(&mut self, target: &'a ast::Expr, value: &'a ast::Expr) -> Option<ir::Stmt> {
        let Some(t) = self.place(target) else {
            // Still check the value so that its errors are reported too.
            self.expr(value, None);
            return None;
        };
        if !t.writable {
            self.d.error(
                target.span,
                format!("'{}' is an output and can only be read", t.text),
            );
            return None;
        }
        match leaf(&t.ty) {
            Some((elem, max_len)) => {
                let x = self.expr(value, Some(elem))?;
                let x = self.coerce(x, elem, value.span, &format!("'{}'", t.text))?;
                Some(ir::Stmt::Assign {
                    target: t.addr,
                    value: x,
                    max_len,
                })
            }
            None => {
                let s = self.place(value)?;
                if s.ty != t.ty {
                    let message = format!(
                        "cannot assign '{}' ({}) to '{}' ({}): the types differ",
                        s.text,
                        self.ty_name(&s.ty),
                        t.text,
                        self.ty_name(&t.ty)
                    );
                    self.d.error(value.span, message);
                    return None;
                }
                Some(ir::Stmt::Copy {
                    target: t.addr,
                    source: s.addr,
                    size: self.size_of(&t.ty),
                })
            }
        }
    }

    fn call_stmt(
        &mut self,
        callee: &'a ast::Expr,
        args: &'a [ast::Arg],
        span: Span,
    ) -> Option<ir::Stmt> {
        let is_instance = match &callee.kind {
            A::Name(id) => matches!(
                self.lookup(&id.name),
                Some((Sym::Var { ty: Ty::Fb(_), .. }, _))
            ),
            _ => true,
        };
        if !is_instance {
            return self
                .call_expr(callee, args, span, None, false)
                .map(ir::Stmt::Eval);
        }

        let p = self.place(callee)?;
        let Ty::Fb(fb) = p.ty else {
            let message = format!("'{}' is not a function block instance", p.text);
            self.d.error(callee.span, message);
            return None;
        };
        let fb_name = self.fbs[fb].decl.name.name.clone();
        let params = self.scopes[self.fbs[fb].scope].vars.clone();
        let (inputs, outputs) = self.bind_args(&params, args, &fb_name, span, true)?;
        Some(ir::Stmt::CallFb {
            fb,
            instance: p.addr,
            inputs,
            outputs,
        })
    }

    fn case_stmt(
        &mut self,
        selector: &'a ast::Expr,
        arms: &'a [ast::CaseArm],
        else_body: &'a [ast::Stmt],
    ) -> Option<ir::Stmt> {
        let sel = self.expr(selector, None);
        let sel_ty = sel.as_ref().map(|s| s.ty);
        if let Some(t) = sel_ty
            && !(t.is_int() || t.is_bits() || matches!(t, Elem::Enum(_)))
        {
            let message = format!(
                "CASE needs an integer or enumeration selector, found {}",
                self.tname(t)
            );
            self.d.error(selector.span, message);
        }

        let mut used: Vec<(i128, i128)> = Vec::new();
        let mut out = Vec::new();
        for arm in arms {
            let mut ranges = Vec::new();
            for label in &arm.labels {
                let lo = self.case_value(&label.lo, sel_ty);
                let hi = match &label.hi {
                    Some(h) => self.case_value(h, sel_ty),
                    None => lo,
                };
                let (Some(lo), Some(hi)) = (lo, hi) else {
                    continue;
                };
                let span = label
                    .hi
                    .as_ref()
                    .map_or(label.lo.span, |h| label.lo.span.to(h.span));
                if hi < lo {
                    self.d
                        .error(span, format!("case range {lo}..{hi} is empty"));
                    continue;
                }
                if used.iter().any(|&(a, b)| lo <= b && a <= hi) {
                    let what = if lo == hi {
                        format!("case value {lo} is")
                    } else {
                        format!("case values in {lo}..{hi} are")
                    };
                    self.d.error(span, format!("{what} already used"));
                    continue;
                }
                used.push((lo, hi));
                ranges.push((lo, hi));
            }
            let body = self.stmts(&arm.body);
            out.push((ranges, body));
        }
        let else_body = self.stmts(else_body);
        Some(ir::Stmt::Case {
            selector: sel?,
            arms: out,
            else_body,
        })
    }

    fn case_value(&mut self, e: &'a ast::Expr, sel_ty: Option<Elem>) -> Option<i128> {
        let x = self.const_expr(e, sel_ty, "case labels must be constants")?;
        let ok = match sel_ty {
            Some(Elem::Enum(id)) => x.ty == Elem::Enum(id),
            Some(_) => x.ty.is_int() || x.ty.is_bits(),
            None => true,
        };
        if !ok {
            let expected = sel_ty.map_or_else(String::new, |t| self.tname(t));
            let message = format!(
                "case label must match the selector type ({expected}), found {}",
                self.with_article(x.ty)
            );
            self.d.error(e.span, message);
            return None;
        }
        let v = self.eval_const(&x, e.span)?;
        Some(exec::to_i128(&v))
    }

    fn for_stmt(
        &mut self,
        var: &'a ast::Expr,
        start: &'a ast::Expr,
        end: &'a ast::Expr,
        step: Option<&'a ast::Expr>,
        body: &'a [ast::Stmt],
    ) -> Option<ir::Stmt> {
        let p = self.place(var);
        let elem = match p.as_ref().and_then(|p| leaf(&p.ty)) {
            Some((e, _)) if e.is_int() => Some(e),
            Some(_) => {
                self.d
                    .error(var.span, "the FOR control variable must be an integer");
                None
            }
            None => None,
        };
        let name = p
            .as_ref()
            .map_or_else(String::new, |p| format!("'{}'", p.text));
        let bound = |c: &mut Self, e: &'a ast::Expr| {
            let x = c.expr(e, elem)?;
            c.coerce(x, elem?, e.span, &name)
        };
        let start = bound(self, start);
        let end = bound(self, end);
        let step = step.map(|s| bound(self, s));
        let body = self.in_loop(|c| c.stmts(body));

        let p = p?;
        if !p.writable {
            self.d.error(
                var.span,
                format!("'{}' is an output and can only be read", p.text),
            );
            return None;
        }
        let step = match step {
            Some(Some(s)) => Some(s),
            Some(None) => return None,
            None => None,
        };
        Some(ir::Stmt::For {
            var: p.addr,
            var_ty: elem?,
            start: start?,
            end: end?,
            step,
            body,
        })
    }

    // ── Calls ────────────────────────────────────────────────────────────

    fn bind_args(
        &mut self,
        params: &[VarEntry],
        args: &'a [ast::Arg],
        callee: &str,
        span: Span,
        is_fb: bool,
    ) -> Option<(Vec<Store>, Vec<OutputBinding>)> {
        let positional = args.iter().all(|a| a.name.is_none());
        let named = args.iter().all(|a| a.name.is_some());
        if !positional && !named {
            self.d.error(
                span,
                format!("do not mix positional and named arguments in a call to {callee}"),
            );
            return None;
        }

        let mut inputs = Vec::new();
        let mut outputs = Vec::new();
        let mut ok = true;

        if positional && !args.is_empty() {
            if is_fb {
                self.d.error(
                    span,
                    format!("function block calls need named arguments, e.g. {callee}(IN := x)"),
                );
                return None;
            }
            let ins: Vec<&VarEntry> = params
                .iter()
                .filter(|p| p.section == VarSection::Input)
                .collect();
            if args.len() != ins.len() {
                self.d.error(
                    span,
                    format!(
                        "{callee} takes {} argument(s), found {}",
                        ins.len(),
                        args.len()
                    ),
                );
                return None;
            }
            for (arg, param) in args.iter().zip(ins) {
                match self.input_store(param, &arg.value, callee) {
                    Some(store) => inputs.push(store),
                    None => ok = false,
                }
            }
        } else {
            let mut seen = HashSet::new();
            for arg in args {
                let name = arg.name.as_ref().expect("named");
                let key = upper(&name.name);
                if !seen.insert(key.clone()) {
                    self.d.error(
                        name.span,
                        format!("'{}' is passed more than once", name.name),
                    );
                    ok = false;
                    continue;
                }
                let Some(param) = params.iter().find(|p| upper(&p.name) == key) else {
                    self.d.error(
                        name.span,
                        format!("{callee} has no parameter '{}'", name.name),
                    );
                    ok = false;
                    continue;
                };
                let result = if arg.output {
                    if param.section != VarSection::Output {
                        self.d.error(
                            name.span,
                            format!(
                                "'{}' is not an output of {callee}; pass inputs with ':='",
                                name.name
                            ),
                        );
                        None
                    } else {
                        self.output_binding(param, &arg.value, callee)
                            .map(|o| outputs.push(o))
                    }
                } else if param.section != VarSection::Input {
                    self.d.error(
                        name.span,
                        format!(
                            "'{}' is not an input of {callee}; read outputs with '=>'",
                            name.name
                        ),
                    );
                    None
                } else {
                    self.input_store(param, &arg.value, callee)
                        .map(|s| inputs.push(s))
                };
                ok &= result.is_some();
            }
        }
        ok.then_some((inputs, outputs))
    }

    fn input_store(
        &mut self,
        param: &VarEntry,
        value: &'a ast::Expr,
        callee: &str,
    ) -> Option<Store> {
        let Some((elem, max_len)) = leaf(&param.ty) else {
            self.d.error(
                value.span,
                "arrays, structures and instances cannot be passed as parameters yet",
            );
            return None;
        };
        let x = self.expr(value, Some(elem))?;
        let x = self.coerce(
            x,
            elem,
            value.span,
            &format!("parameter '{}' of {callee}", param.name),
        )?;
        Some(Store {
            offset: param.offset,
            value: x,
            max_len,
        })
    }

    fn output_binding(
        &mut self,
        param: &VarEntry,
        target: &'a ast::Expr,
        callee: &str,
    ) -> Option<OutputBinding> {
        let (elem, _) = leaf(&param.ty)?;
        let t = self.place(target)?;
        let Some((target_elem, max_len)) = leaf(&t.ty) else {
            self.d.error(
                target.span,
                "outputs can only be stored in elementary variables",
            );
            return None;
        };
        if !t.writable {
            let message = format!("'{}' is an output and can only be read", t.text);
            self.d.error(target.span, message);
            return None;
        }
        if !elem.widens_to(target_elem) {
            let message = format!(
                "cannot store output '{}' of {callee} ({}) in '{}' of type {}",
                param.name,
                self.tname(elem),
                t.text,
                self.tname(target_elem)
            );
            self.d.error(target.span, message);
            return None;
        }
        Some(OutputBinding {
            offset: param.offset,
            target: t.addr,
            elem: target_elem,
            max_len,
        })
    }

    fn call_expr(
        &mut self,
        callee: &'a ast::Expr,
        args: &'a [ast::Arg],
        span: Span,
        hint: Option<Elem>,
        needs_value: bool,
    ) -> Option<ir::Expr> {
        let A::Name(id) = &callee.kind else {
            self.d.error(
                callee.span,
                "only functions can be called inside expressions; call function blocks as a statement",
            );
            return None;
        };
        if let Some((Sym::Var { ty: Ty::Fb(_), .. }, _)) = self.lookup(&id.name) {
            self.d.error(
                span,
                format!(
                    "function block instances are called as a statement, e.g. {}(...);",
                    id.name
                ),
            );
            return None;
        }

        let key = upper(&id.name);
        if let Some(&f) = self.fn_lookup.get(&key) {
            return self.user_call(f, args, span, needs_value);
        }
        if let Some(b) = Builtin::from_name(&key) {
            let exprs = self.positional(args, &id.name)?;
            return self.builtin_call(b, &exprs, hint, span);
        }
        if let Some((from, to)) = conversion(&key) {
            let exprs = self.positional(args, &id.name)?;
            let [arg] = exprs.as_slice() else {
                self.d.error(
                    span,
                    format!(
                        "{} takes exactly 1 argument, found {}",
                        id.name,
                        exprs.len()
                    ),
                );
                return None;
            };
            let x = self.expr(arg, from)?;
            if matches!(x.ty, Elem::Enum(_)) {
                self.d
                    .error(arg.span, "enumeration values cannot be converted");
                return None;
            }
            if let Some(from) = from
                && !x.ty.widens_to(from)
            {
                let message = format!(
                    "{} expects {} argument, found {}",
                    id.name,
                    self.with_article(from),
                    self.tname(x.ty)
                );
                self.d.error(arg.span, message);
                return None;
            }
            let x = match from {
                Some(from) => x.convert(from),
                None => x,
            };
            return Some(x.convert(to));
        }
        self.d
            .error(id.span, format!("unknown function '{}'", id.name));
        None
    }

    fn positional(&mut self, args: &'a [ast::Arg], name: &str) -> Option<Vec<&'a ast::Expr>> {
        if let Some(arg) = args.iter().find(|a| a.name.is_some()) {
            self.d.error(
                arg.name.as_ref().expect("named").span,
                format!("{name} takes positional arguments only"),
            );
            return None;
        }
        Some(args.iter().map(|a| &a.value).collect())
    }

    fn user_call(
        &mut self,
        f: usize,
        args: &'a [ast::Arg],
        span: Span,
        needs_value: bool,
    ) -> Option<ir::Expr> {
        let name = self.functions[f].decl.name.name.clone();
        if let Some(ctx) = self.const_ctx {
            self.d.error(span, ctx);
            return None;
        }
        let result = self.functions[f].result.clone();
        if needs_value && result.is_none() {
            self.d
                .error(span, format!("'{name}' does not return a value"));
            return None;
        }
        let params = self.functions[f].params.clone();
        let (inputs, outputs) = self.bind_args(&params, args, &name, span, false)?;
        let ty = result
            .and_then(|(_, ty)| leaf(&ty))
            .map_or(Elem::Bool, |(e, _)| e);
        Some(ir::Expr {
            kind: ExprKind::Call {
                func: f,
                inputs,
                outputs,
            },
            ty,
        })
    }

    fn arity(&mut self, b: Builtin, args: usize, expected: usize, span: Span) -> bool {
        if args == expected {
            return true;
        }
        self.d.error(
            span,
            format!(
                "{} takes {expected} argument(s), found {args}",
                builtin_name(b)
            ),
        );
        false
    }

    fn typed_arg(
        &mut self,
        b: Builtin,
        e: &'a ast::Expr,
        hint: Option<Elem>,
        ok: fn(Elem) -> bool,
        expected: &str,
    ) -> Option<ir::Expr> {
        let x = self.expr(e, hint)?;
        if !ok(x.ty) {
            let message = format!(
                "{} expects {expected}, found {}",
                builtin_name(b),
                self.with_article(x.ty)
            );
            self.d.error(e.span, message);
            return None;
        }
        Some(x)
    }

    fn real_arg(&mut self, b: Builtin, e: &'a ast::Expr, hint: Option<Elem>) -> Option<ir::Expr> {
        let hint = hint.filter(|h| h.is_real()).or(Some(Elem::Real));
        self.typed_arg(
            b,
            e,
            hint,
            Elem::is_real,
            "a REAL or LREAL (convert integers with INT_TO_REAL)",
        )
    }

    fn int_arg(&mut self, b: Builtin, e: &'a ast::Expr) -> Option<ir::Expr> {
        self.typed_arg(b, e, Some(Elem::DInt), Elem::is_int, "an integer")
    }

    fn string_arg(&mut self, b: Builtin, e: &'a ast::Expr) -> Option<ir::Expr> {
        self.typed_arg(b, e, Some(Elem::String), |t| t == Elem::String, "a STRING")
    }

    /// Checks arguments that must share one type (MIN, MAX, LIMIT, SEL, MUX).
    fn unify_args(
        &mut self,
        b: Builtin,
        args: &[&'a ast::Expr],
        hint: Option<Elem>,
    ) -> Option<(Vec<ir::Expr>, Elem)> {
        let mut checked: Vec<Option<ir::Expr>> = vec![None; args.len()];
        let mut ty: Option<Elem> = None;
        let order: Vec<usize> = (0..args.len())
            .filter(|&i| !is_literal(args[i]))
            .chain((0..args.len()).filter(|&i| is_literal(args[i])))
            .collect();
        for i in order {
            let x = self.expr(args[i], ty.or(hint))?;
            ty = Some(match ty {
                None => x.ty,
                Some(t) => match self.comparable(t, x.ty) {
                    Some(common) => common,
                    None => {
                        let message = format!(
                            "{} arguments must have compatible types, found {} and {}",
                            builtin_name(b),
                            self.tname(t),
                            self.tname(x.ty)
                        );
                        self.d.error(args[i].span, message);
                        return None;
                    }
                },
            });
            checked[i] = Some(x);
        }
        let ty = ty?;
        Some((
            checked
                .into_iter()
                .map(|x| x.expect("checked").convert(ty))
                .collect(),
            ty,
        ))
    }

    fn builtin_call(
        &mut self,
        b: Builtin,
        args: &[&'a ast::Expr],
        hint: Option<Elem>,
        span: Span,
    ) -> Option<ir::Expr> {
        use Builtin as B;
        let make = |args: Vec<ir::Expr>, ty: Elem| ir::Expr {
            kind: ExprKind::Builtin(b, args),
            ty,
        };
        match b {
            B::SystemTime => {
                if let Some(ctx) = self.const_ctx {
                    self.d.error(span, ctx);
                    return None;
                }
                self.arity(b, args.len(), 0, span)
                    .then(|| make(vec![], Elem::Time))
            }
            B::Abs => {
                if !self.arity(b, args.len(), 1, span) {
                    return None;
                }
                let x = self.typed_arg(
                    b,
                    args[0],
                    hint.filter(|h| h.is_num()),
                    Elem::is_num,
                    "a number",
                )?;
                let ty = x.ty;
                Some(make(vec![x], ty))
            }
            B::Sqrt
            | B::Ln
            | B::Log
            | B::Exp
            | B::Sin
            | B::Cos
            | B::Tan
            | B::Asin
            | B::Acos
            | B::Atan => {
                if !self.arity(b, args.len(), 1, span) {
                    return None;
                }
                let x = self.real_arg(b, args[0], hint)?;
                let ty = x.ty;
                Some(make(vec![x], ty))
            }
            B::Expt => {
                if !self.arity(b, args.len(), 2, span) {
                    return None;
                }
                let x = self.real_arg(b, args[0], hint);
                let y = self.typed_arg(b, args[1], None, Elem::is_num, "a numeric exponent");
                let (x, y) = (x?, y?);
                let ty = x.ty;
                Some(make(vec![x, y], ty))
            }
            B::Trunc => {
                if !self.arity(b, args.len(), 1, span) {
                    return None;
                }
                let x = self.real_arg(b, args[0], None)?;
                let ty = if x.ty == Elem::Real {
                    Elem::DInt
                } else {
                    Elem::LInt
                };
                Some(make(vec![x], ty))
            }
            B::Min | B::Max => {
                if args.len() < 2 {
                    self.d.error(
                        span,
                        format!("{} needs at least 2 arguments", builtin_name(b)),
                    );
                    return None;
                }
                let (xs, ty) = self.unify_args(b, args, hint)?;
                Some(make(xs, ty))
            }
            B::Limit => {
                if !self.arity(b, args.len(), 3, span) {
                    return None;
                }
                let (xs, ty) = self.unify_args(b, args, hint)?;
                Some(make(xs, ty))
            }
            B::Sel | B::Mux => {
                if b == B::Sel && !self.arity(b, args.len(), 3, span) {
                    return None;
                }
                if args.len() < 2 {
                    self.d
                        .error(span, "MUX needs a selector and at least one input");
                    return None;
                }
                let selector = if b == B::Sel {
                    self.typed_arg(
                        b,
                        args[0],
                        Some(Elem::Bool),
                        |t| t == Elem::Bool,
                        "a BOOL selector",
                    )
                } else {
                    self.int_arg(b, args[0])
                };
                let rest = self.unify_args(b, &args[1..], hint);
                let (selector, (xs, ty)) = (selector?, rest?);
                let mut all = vec![selector];
                all.extend(xs);
                Some(make(all, ty))
            }
            B::Shl | B::Shr | B::Rol | B::Ror => {
                if !self.arity(b, args.len(), 2, span) {
                    return None;
                }
                let hint = hint.filter(|h| h.is_bits()).or(Some(Elem::DWord));
                let x = self.typed_arg(
                    b,
                    args[0],
                    hint,
                    Elem::is_bits,
                    "a BYTE, WORD, DWORD or LWORD",
                );
                let n = self.int_arg(b, args[1]);
                let (x, n) = (x?, n?);
                let ty = x.ty;
                Some(make(vec![x, n], ty))
            }
            B::Len
            | B::Left
            | B::Right
            | B::Mid
            | B::Concat
            | B::Find
            | B::Insert
            | B::Delete
            | B::Replace => {
                // (kinds of arguments: S = string, I = integer), result type
                let (pattern, ty): (&str, Elem) = match b {
                    B::Len => ("S", Elem::Int),
                    B::Left | B::Right => ("SI", Elem::String),
                    B::Mid => ("SII", Elem::String),
                    B::Find => ("SS", Elem::Int),
                    B::Insert => ("SSI", Elem::String),
                    B::Delete => ("SII", Elem::String),
                    B::Replace => ("SSII", Elem::String),
                    _ => ("", Elem::String),
                };
                if b == B::Concat {
                    if args.is_empty() {
                        self.d.error(span, "CONCAT needs at least 1 argument");
                        return None;
                    }
                } else if !self.arity(b, args.len(), pattern.len(), span) {
                    return None;
                }
                let mut xs = Vec::new();
                let mut ok = true;
                for (i, arg) in args.iter().enumerate() {
                    let is_int = pattern.as_bytes().get(i) == Some(&b'I');
                    let x = if is_int {
                        self.int_arg(b, arg)
                    } else {
                        self.string_arg(b, arg)
                    };
                    match x {
                        Some(x) => xs.push(x),
                        None => ok = false,
                    }
                }
                ok.then(|| make(xs, ty))
            }
        }
    }

    // ── Expressions ──────────────────────────────────────────────────────

    /// `hint` is the type the context expects; untyped literals adopt it.
    fn expr(&mut self, e: &'a ast::Expr, hint: Option<Elem>) -> Option<ir::Expr> {
        match &e.kind {
            A::Bool(b) => Some(ir::Expr::constant(Value::Bool(*b), Elem::Bool)),
            A::Int(n) => self.int_literal(*n, hint, e.span),
            A::Real(r) => Some(if hint == Some(Elem::LReal) {
                ir::Expr::constant(Value::LReal(*r), Elem::LReal)
            } else {
                ir::Expr::constant(Value::Real(*r as f32), Elem::Real)
            }),
            A::Str(s) => Some(ir::Expr::constant(Value::String(s.clone()), Elem::String)),
            A::Duration(ms) => Some(ir::Expr::constant(Value::Time(*ms), Elem::Time)),
            A::Typed { ty, value } => self.typed_literal(ty, value),
            A::Name(id) => self.name_expr(e, id),
            A::Member(..) | A::Index(..) => self.load(e),
            A::Call { callee, args } => self.call_expr(callee, args, e.span, hint, true),
            A::Unary(op, inner) => self.unary(*op, inner, hint),
            A::Binary(op, a, b) => self.binary(*op, a, b, hint, e.span),
        }
    }

    fn load(&mut self, e: &'a ast::Expr) -> Option<ir::Expr> {
        let p = self.place(e)?;
        match leaf(&p.ty) {
            Some((elem, _)) => Some(ir::Expr {
                kind: ExprKind::Load(p.addr),
                ty: elem,
            }),
            None => {
                let message = format!(
                    "'{}' is {} and cannot be used as a single value",
                    p.text,
                    self.ty_name(&p.ty)
                );
                self.d.error(e.span, message);
                None
            }
        }
    }

    fn name_expr(&mut self, e: &'a ast::Expr, id: &ast::Ident) -> Option<ir::Expr> {
        match self.lookup(&id.name) {
            Some((Sym::Const { value, elem }, _)) => Some(ir::Expr::constant(value, elem)),
            Some(_) => self.load(e),
            None => match self.find_enum_value(&id.name).as_slice() {
                [(enum_id, v)] => Some(ir::Expr::constant(
                    exec::int_value(*v, Elem::DInt),
                    Elem::Enum(*enum_id),
                )),
                [] => {
                    self.d
                        .error(id.span, format!("unknown variable '{}'", id.name));
                    None
                }
                [(first, _), ..] => {
                    let message = format!(
                        "'{}' is a value of several enumerations; write {}#{}",
                        id.name, self.enums[*first].name, id.name
                    );
                    self.d.error(id.span, message);
                    None
                }
            },
        }
    }

    fn int_literal(&mut self, n: i128, hint: Option<Elem>, span: Span) -> Option<ir::Expr> {
        let fits = |t: Elem| t.int_range().is_some_and(|(lo, hi)| lo <= n && n <= hi);
        let ty = match hint {
            Some(h) if h.is_real() => h,
            Some(h) if h.is_int() || h.is_bits() => {
                if !fits(h) {
                    self.d
                        .error(span, format!("{n} is out of range for {}", h.name()));
                    return None;
                }
                h
            }
            _ => match [Elem::Int, Elem::DInt, Elem::LInt, Elem::ULInt]
                .into_iter()
                .find(|&t| fits(t))
            {
                Some(t) => t,
                None => {
                    self.d.error(span, format!("integer {n} is too large"));
                    return None;
                }
            },
        };
        Some(ir::Expr::constant(exec::int_value(n, ty), ty))
    }

    fn typed_literal(&mut self, ty: &ast::Ident, value: &'a ast::Expr) -> Option<ir::Expr> {
        let key = upper(&ty.name);
        if let Some(elem) = Elem::from_name(&key) {
            if !matches!(
                value.kind,
                A::Int(_) | A::Real(_) | A::Bool(_) | A::Str(_) | A::Duration(_)
            ) {
                self.d
                    .error(value.span, format!("expected a literal after {key}#"));
                return None;
            }
            if elem == Elem::Bool
                && let A::Int(n @ (0 | 1)) = value.kind
            {
                return Some(ir::Expr::constant(Value::Bool(n == 1), Elem::Bool));
            }
            let x = self.expr(value, Some(elem))?;
            if x.ty == elem || (x.ty.is_int() && elem.is_real()) {
                return Some(x.convert(elem));
            }
            self.d
                .error(value.span, format!("this literal is not a valid {key}"));
            return None;
        }

        let resolved = if self.types.contains_key(&key) {
            self.resolve_type(&key, ty.span)
        } else {
            self.d.error(ty.span, format!("unknown type '{}'", ty.name));
            return None;
        };
        let Some(Ty::Elem(Elem::Enum(enum_id))) = resolved else {
            self.d.error(
                ty.span,
                format!("'{}' is not an enumeration; typed literals need an elementary or enumeration type", ty.name),
            );
            return None;
        };
        let A::Name(name) = &value.kind else {
            self.d.error(
                value.span,
                format!("expected a value of {} after '#'", ty.name),
            );
            return None;
        };
        let found = self.enums[enum_id]
            .values
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(&name.name))
            .map(|(_, v)| *v);
        match found {
            Some(v) => Some(ir::Expr::constant(
                exec::int_value(v, Elem::DInt),
                Elem::Enum(enum_id),
            )),
            None => {
                self.d.error(
                    name.span,
                    format!("'{}' is not a value of {}", name.name, ty.name),
                );
                None
            }
        }
    }

    fn unary(&mut self, op: UnaryOp, inner: &'a ast::Expr, hint: Option<Elem>) -> Option<ir::Expr> {
        let x = match op {
            UnaryOp::Neg => {
                let x = self.expr(inner, hint)?;
                if !(x.ty.is_signed() || x.ty.is_real() || x.ty == Elem::Time) {
                    let message = format!(
                        "'-' needs a signed number or TIME, found {}",
                        self.tname(x.ty)
                    );
                    self.d.error(inner.span, message);
                    return None;
                }
                x
            }
            UnaryOp::Not => {
                let hint = hint
                    .filter(|h| *h == Elem::Bool || h.is_bits())
                    .or(Some(Elem::Bool));
                let x = self.expr(inner, hint)?;
                if !(x.ty == Elem::Bool || x.ty.is_bits()) {
                    let message = format!(
                        "NOT needs a BOOL or bit string operand, found {}",
                        self.tname(x.ty)
                    );
                    self.d.error(inner.span, message);
                    return None;
                }
                x
            }
        };
        let ty = x.ty;
        Some(ir::Expr {
            kind: ExprKind::Unary(op, Box::new(x)),
            ty,
        })
    }

    /// Checks both operands; an untyped literal adopts the other side's type.
    fn operands(
        &mut self,
        a: &'a ast::Expr,
        b: &'a ast::Expr,
        hint: Option<Elem>,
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

    /// Common type for comparisons and MIN/MAX-style functions.
    fn comparable(&self, a: Elem, b: Elem) -> Option<Elem> {
        if a == b {
            return Some(a);
        }
        if (a.is_num() && b.is_num()) || (a.is_bits() && b.is_bits()) {
            return Elem::common(a, b);
        }
        None
    }

    fn binary(
        &mut self,
        op: BinaryOp,
        a: &'a ast::Expr,
        b: &'a ast::Expr,
        hint: Option<Elem>,
        span: Span,
    ) -> Option<ir::Expr> {
        use BinaryOp as B;
        let make = |l: ir::Expr, r: ir::Expr, ty: Elem| ir::Expr {
            kind: ExprKind::Binary(op, Box::new(l), Box::new(r)),
            ty,
        };

        match op {
            B::Pow => self.builtin_call(Builtin::Expt, &[a, b], hint, span),
            B::And | B::Or | B::Xor => {
                let hint = hint.filter(|h| *h == Elem::Bool || h.is_bits());
                let (l, r) = self.operands(a, b, hint)?;
                let ty = if l.ty == Elem::Bool && r.ty == Elem::Bool {
                    Elem::Bool
                } else if l.ty.is_bits() && r.ty.is_bits() {
                    Elem::common(l.ty, r.ty).expect("bit strings widen")
                } else {
                    let message = format!(
                        "{} needs BOOL or bit string (BYTE, WORD, ...) operands, found {} and {}",
                        op.symbol(),
                        self.tname(l.ty),
                        self.tname(r.ty)
                    );
                    self.d.error(span, message);
                    return None;
                };
                Some(make(l.convert(ty), r.convert(ty), ty))
            }
            B::Eq | B::Ne | B::Lt | B::Le | B::Gt | B::Ge => {
                let (l, r) = self.operands(a, b, None)?;
                let Some(ty) = self.comparable(l.ty, r.ty) else {
                    let message = format!(
                        "cannot compare {} with {}",
                        self.with_article(l.ty),
                        self.with_article(r.ty)
                    );
                    self.d.error(span, message);
                    return None;
                };
                Some(make(l.convert(ty), r.convert(ty), Elem::Bool))
            }
            B::Add | B::Sub | B::Mul | B::Div | B::Mod => {
                let (l, r) = self.operands(a, b, hint)?;
                let time = Elem::Time;
                match (op, l.ty == time, r.ty == time) {
                    (B::Add | B::Sub, true, true) => return Some(make(l, r, time)),
                    (B::Mul | B::Div, true, false) if r.ty.is_num() => {
                        return Some(ir::Expr {
                            kind: ExprKind::TimeScale {
                                op,
                                time: Box::new(l),
                                factor: Box::new(r.convert(Elem::LReal)),
                            },
                            ty: time,
                        });
                    }
                    (B::Mul, false, true) if l.ty.is_num() => {
                        return Some(ir::Expr {
                            kind: ExprKind::TimeScale {
                                op,
                                time: Box::new(r),
                                factor: Box::new(l.convert(Elem::LReal)),
                            },
                            ty: time,
                        });
                    }
                    (_, false, false) => {}
                    _ => {
                        self.d.error(
                            span,
                            "TIME values can be added to or subtracted from TIME, and multiplied or divided by a number",
                        );
                        return None;
                    }
                }
                if !l.ty.is_num() || !r.ty.is_num() {
                    let message = format!(
                        "'{}' needs numeric operands, found {} and {}",
                        op.symbol(),
                        self.tname(l.ty),
                        self.tname(r.ty)
                    );
                    self.d.error(span, message);
                    return None;
                }
                let Some(ty) = Elem::common(l.ty, r.ty) else {
                    let message = format!(
                        "cannot combine {} and {} with '{}'; convert one of them first",
                        self.with_article(l.ty),
                        self.with_article(r.ty),
                        op.symbol()
                    );
                    self.d.error(span, message);
                    return None;
                };
                if op == B::Mod && !ty.is_int() {
                    self.d.error(
                        span,
                        format!("MOD needs integer operands, found {}", self.tname(ty)),
                    );
                    return None;
                }
                Some(make(l.convert(ty), r.convert(ty), ty))
            }
        }
    }
}
