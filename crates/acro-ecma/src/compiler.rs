//! Single-pass bytecode compiler with static scope resolution.
//!
//! Bindings referenced by nested functions live in heap environments; every other binding is a
//! frame register. Capture analysis is per name within one function: if any nested function
//! references `x` freely, every binding named `x` in the enclosing function is placed in an
//! environment. This is conservative but keeps resolution exact.

use std::cell::Cell;
use std::collections::HashSet;
use std::hash::BuildHasherDefault;
use std::rc::Rc;

use crate::ast::{
    DeclKind, Expr, FieldKey, ForInTarget, ForInit, ForStmt, FunctionNode, Name, Pos,
    RegExpLiteral, Stmt, TryStmt,
};
use crate::bytecode::{CodeTemplate, Constant, Handler, Instr, Reg};
use crate::error::{InterruptReason, SourceError, SourceErrorKind};
use crate::heap::{Atom, AtomTable};
use crate::parser::StackGuard;
use crate::string::{FastHasher, FastMap, JsStr};
use crate::value::{SmallBigInt, Value};
use crate::vm::Cancellation;

mod emit;
mod module;

pub use module::ModuleBinding;

type NameSet = HashSet<Name, BuildHasherDefault<FastHasher>>;

/// A `with` statement's hidden binding, which holds its object, and where that binding lives.
#[derive(Clone)]
struct WithScope {
    name: Name,
    fn_index: usize,
    scope_index: usize,
}
type CResult<T> = Result<T, SourceError>;

/// The start of the hidden name of the object that holds a function's direct eval `var`s.
const EVAL_VARS_PREFIX: &str = "%evalvars";

const THIS: &str = "this";
/// The hidden binding of a class's instance initializer, which the constructor runs on `this`.
const INITIALIZER: &str = "%init";
const ARGUMENTS: &str = "arguments";
/// The rest parameter of a default derived constructor, whose `super(...)` call forwards it
/// without iterating it. It is not an identifier, so no source name can clash.
pub(crate) const FORWARDED_ARGUMENTS: &str = "%args";
/// The implicit bindings of a non-arrow function: its method's home object, the running
/// function, and `new.target`. Their names are not identifiers, so no source name can clash.
const HOME: &str = "%home";
const FUNCTION: &str = "%function";
const NEW_TARGET: &str = "%new.target";
const EVAL: &str = "eval";
/// A free-name marker for a call of `eval` through a binding of the code itself, such as a
/// parameter named `eval`: the binding may hold %eval%, so the call may still be a direct eval.
/// It is never bound, so it reaches every enclosing function.
const BOUND_EVAL_CALL: &str = "%eval-call";
/// The hidden binding of a module's index in the module records, which imported bindings are
/// looked up with. It is not an identifier, so no source name can clash.
const MODULE_ID: &str = "%module";

fn too_large(pos: Pos) -> SourceError {
    SourceError::at(
        SourceErrorKind::Unsupported,
        "function too large",
        pos.offset,
    )
}

// ---------------------------------------------------------------------- free-name analysis

pub(crate) fn collect_var_names(stmts: &[Stmt], out: &mut Vec<(Name, Pos)>) {
    for stmt in stmts {
        collect_var_names_stmt(stmt, out);
    }
}

pub(crate) fn collect_var_names_stmt(stmt: &Stmt, out: &mut Vec<(Name, Pos)>) {
    match stmt {
        Stmt::Decl(DeclKind::Var, declarators) => {
            for declarator in declarators {
                declarator.bound_names(out);
            }
        }
        Stmt::Block(body) => collect_var_names(body, out),
        Stmt::If(_, consequent, alternate) => {
            collect_var_names_stmt(consequent, out);
            if let Some(alternate) = alternate {
                collect_var_names_stmt(alternate, out);
            }
        }
        Stmt::While(_, body) | Stmt::DoWhile(body, _) | Stmt::Labeled(_, body) => {
            collect_var_names_stmt(body, out);
        }
        Stmt::With(_, body, _) => collect_var_names_stmt(body, out),
        Stmt::For(node) => {
            if let Some(ForInit::Decl(DeclKind::Var, declarators)) = &node.init {
                for declarator in declarators {
                    declarator.bound_names(out);
                }
            }
            collect_var_names_stmt(&node.body, out);
        }
        Stmt::Try(node) => {
            collect_var_names(&node.block, out);
            if let Some(handler) = &node.handler {
                collect_var_names(handler, out);
            }
            if let Some(finalizer) = &node.finalizer {
                collect_var_names(finalizer, out);
            }
        }
        Stmt::Switch(node) => {
            for case in &node.cases {
                collect_var_names(&case.body, out);
            }
        }
        Stmt::ForIn(node) => {
            if let ForInTarget::Decl(DeclKind::Var, name, pos) = &node.target {
                out.push((Rc::clone(name), *pos));
            }
            if let ForInTarget::Pattern(DeclKind::Var, pattern) = &node.target {
                pattern.bound_names(out);
            }
            collect_var_names_stmt(&node.body, out);
        }
        _ => {}
    }
}

/// The block-level function declarations of sloppy `body`, outside nested functions, that Annex
/// B.3.2 also binds as a `var` of the body: plain functions (not generators or async ones) that
/// replacing with `var F` would not make an early error, so that no `let`, `const` or block
/// function of an enclosing scope, nor a destructured `catch` parameter, has the name. The body
/// kind then excludes the names it must (parameters, or names lexically declared outside it).
pub(crate) fn annex_b_candidates(body: &[Stmt]) -> Vec<Rc<FunctionNode>> {
    let mut lexical = let_const_names(body);
    let mut out = Vec::new();
    for stmt in body {
        annex_b_stmt(stmt, &mut lexical, &mut out);
    }
    out
}

fn let_const_names(stmts: &[Stmt]) -> Vec<Name> {
    let mut out = Vec::new();
    for stmt in stmts {
        if let Stmt::Decl(DeclKind::Let | DeclKind::Const, declarators) = stmt {
            declarators.iter().for_each(|d| d.names(&mut out));
        }
    }
    out
}

/// A block's statements (or a `switch` statement's clauses, which share one scope).
fn annex_b_scope<'a>(
    stmts: impl Iterator<Item = &'a Stmt> + Clone,
    lexical: &mut Vec<Name>,
    out: &mut Vec<Rc<FunctionNode>>,
) {
    let base = lexical.len();
    for stmt in stmts.clone() {
        if let Stmt::Decl(DeclKind::Let | DeclKind::Const, declarators) = stmt {
            declarators.iter().for_each(|d| d.names(lexical));
        }
    }
    let mut functions = Vec::new();
    for stmt in stmts.clone() {
        if let Stmt::Function(function) = stmt {
            if let Some(name) = &function.name {
                if !function.is_generator && !function.is_async && !lexical.contains(name) {
                    out.push(Rc::clone(function));
                }
                functions.push(Rc::clone(name));
            }
        }
    }
    // The block's own functions are lexical declarations for the blocks inside it.
    lexical.extend(functions);
    for stmt in stmts {
        annex_b_stmt(stmt, lexical, out);
    }
    lexical.truncate(base);
}

fn annex_b_stmt(stmt: &Stmt, lexical: &mut Vec<Name>, out: &mut Vec<Rc<FunctionNode>>) {
    let base = lexical.len();
    match stmt {
        Stmt::Block(body) => annex_b_scope(body.iter(), lexical, out),
        Stmt::If(_, consequent, alternate) => {
            annex_b_stmt(consequent, lexical, out);
            if let Some(alternate) = alternate {
                annex_b_stmt(alternate, lexical, out);
            }
        }
        Stmt::While(_, body)
        | Stmt::DoWhile(body, _)
        | Stmt::Labeled(_, body)
        | Stmt::With(_, body, _) => annex_b_stmt(body, lexical, out),
        Stmt::For(node) => {
            if let Some(ForInit::Decl(DeclKind::Let | DeclKind::Const, declarators)) = &node.init {
                declarators.iter().for_each(|d| d.names(lexical));
            }
            annex_b_stmt(&node.body, lexical, out);
        }
        Stmt::ForIn(node) => {
            match &node.target {
                ForInTarget::Decl(DeclKind::Let | DeclKind::Const, name, _) => {
                    lexical.push(Rc::clone(name));
                }
                ForInTarget::Pattern(DeclKind::Let | DeclKind::Const, pattern) => {
                    let mut names = Vec::new();
                    pattern.bound_names(&mut names);
                    lexical.extend(names.into_iter().map(|(name, _)| name));
                }
                _ => {}
            }
            annex_b_stmt(&node.body, lexical, out);
        }
        Stmt::Try(node) => {
            annex_b_scope(node.block.iter(), lexical, out);
            if let Some(handler) = &node.handler {
                // A simple `catch` parameter may share its name with a `var` (Annex B.3.4).
                if let Some(param) = node
                    .param
                    .as_ref()
                    .filter(|param| !matches!(param, crate::ast::Pattern::Name(..)))
                {
                    let mut names = Vec::new();
                    param.bound_names(&mut names);
                    lexical.extend(names.into_iter().map(|(name, _)| name));
                }
                annex_b_scope(handler.iter(), lexical, out);
                lexical.truncate(base);
            }
            if let Some(finalizer) = &node.finalizer {
                annex_b_scope(finalizer.iter(), lexical, out);
            }
        }
        Stmt::Switch(node) => {
            annex_b_scope(node.cases.iter().flat_map(|case| &case.body), lexical, out);
        }
        _ => {}
    }
    lexical.truncate(base);
}

pub(crate) fn lexical_names(stmts: &[Stmt]) -> Vec<Name> {
    let mut out = Vec::new();
    add_lexical_names(stmts, &mut out);
    out
}

fn add_lexical_names(stmts: &[Stmt], out: &mut Vec<Name>) {
    for stmt in stmts {
        match stmt {
            Stmt::Decl(DeclKind::Let | DeclKind::Const, declarators) => {
                declarators.iter().for_each(|d| d.names(out));
            }
            Stmt::Function(function) => {
                if let Some(name) = &function.name {
                    out.push(Rc::clone(name));
                }
            }
            _ => {}
        }
    }
}

/// Names with something about each. There are mostly few, and a list serves these well.
struct Names<T> {
    list: Vec<(Name, T)>,
    index: FastMap<Name, u32>,
}

impl<T> Default for Names<T> {
    fn default() -> Self {
        Self {
            list: Vec::new(),
            index: FastMap::default(),
        }
    }
}

impl<T> Names<T> {
    fn get(&self, name: &Name) -> Option<&T> {
        let found = if self.list.len() > SCOPE_INDEX_THRESHOLD {
            let place = self.index.get(name).copied();
            place.and_then(|place| self.list.get(place as usize))
        } else {
            self.list.iter().find(|(known, _)| known == name)
        };
        found.map(|(_, value)| value)
    }

    /// Adds a name that is not there yet.
    fn insert(&mut self, name: Name, value: T) -> CResult<()> {
        push(&mut self.list, (name, value))?;
        if self.list.len() > SCOPE_INDEX_THRESHOLD {
            for (place, (name, _)) in self.list.iter().enumerate().skip(self.index.len()) {
                insert(&mut self.index, Rc::clone(name), place as u32)?;
            }
        }
        Ok(())
    }
}

/// Temporary binding lookup for free-name analysis. Most lexical blocks have only a few
/// declarations; larger minified-framework scopes use an index to avoid repeated linear scans
/// for every identifier and nested closure reference.
struct BoundScope {
    names: Vec<Name>,
    index: Option<NameSet>,
}

impl BoundScope {
    fn new(cache: &mut NameCache, names: Vec<Name>) -> Self {
        let index = (names.len() > SCOPE_INDEX_THRESHOLD).then(|| {
            let mut index = NameSet::default();
            if index.try_reserve(names.len()).is_ok() {
                index.extend(names.iter().cloned());
            } else {
                cache.out_of_memory = true;
            }
            index
        });
        Self { names, index }
    }

    fn contains(&self, name: &str) -> bool {
        match &self.index {
            Some(index) => index.contains(name),
            None => self.names.iter().any(|bound| &**bound == name),
        }
    }
}

struct FreeNames<'c, 'a> {
    cache: &'c mut NameCache,
    scopes: Vec<BoundScope>,
    free: NameSet,
    /// Leaves out the names that nested functions reference.
    skip_nested: bool,
    /// Whether there are nested functions.
    nests: bool,
    /// The list that `expr` works through, kept from one expression to the next.
    pending: Vec<&'a Expr>,
}

impl<'a> FreeNames<'_, 'a> {
    fn bound(&self, name: &str) -> bool {
        self.scopes.iter().rev().any(|scope| scope.contains(name))
    }

    fn reference(&mut self, name: &Name) {
        if !self.bound(name) {
            self.cache.add(&mut self.free, name);
        }
    }

    fn push_scope(&mut self, names: Vec<Name>) {
        let scope = BoundScope::new(self.cache, names);
        self.scopes.push(scope);
    }

    fn function(&mut self, function: &FunctionNode) {
        self.nests = true;
        if self.skip_nested {
            return;
        }
        let inner = free_names(self.cache, function);
        // A nested function's `eval` that a binding here provides may still be %eval%, so a
        // direct eval there may name the bindings here.
        if inner.contains(EVAL) && self.bound(EVAL) {
            self.free.insert(Rc::from(BOUND_EVAL_CALL));
        }
        for name in inner.iter() {
            self.reference(name);
        }
    }

    fn stmts(&mut self, stmts: &'a [Stmt]) {
        self.push_scope(lexical_names(stmts));
        for stmt in stmts {
            self.stmt(stmt);
        }
        self.scopes.pop();
    }

    fn stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::Decl(_, declarators) => {
                for declarator in declarators {
                    if let Some(init) = &declarator.init {
                        self.expr(init);
                    }
                    let mut inner = Vec::new();
                    if let crate::ast::Binding::Pattern(pattern) = &declarator.target {
                        pattern.expressions(&mut inner);
                    }
                    for expr in inner {
                        self.expr(expr);
                    }
                }
            }
            Stmt::Expr(expr) | Stmt::Throw(expr) => self.expr(expr),
            Stmt::Block(body) => self.stmts(body),
            Stmt::If(test, consequent, alternate) => {
                self.expr(test);
                self.stmt(consequent);
                if let Some(alternate) = alternate {
                    self.stmt(alternate);
                }
            }
            Stmt::While(test, body) | Stmt::DoWhile(body, test) => {
                self.expr(test);
                self.stmt(body);
            }
            Stmt::With(object, body, _) => {
                self.expr(object);
                self.stmt(body);
            }
            Stmt::For(node) => {
                let ForStmt {
                    init,
                    test,
                    update,
                    body,
                } = &**node;
                let mut names = Vec::new();
                if let Some(ForInit::Decl(DeclKind::Let | DeclKind::Const, declarators)) = init {
                    declarators.iter().for_each(|d| d.names(&mut names));
                }
                self.push_scope(names);
                match init {
                    Some(ForInit::Decl(_, declarators)) => {
                        for declarator in declarators {
                            if let Some(init) = &declarator.init {
                                self.expr(init);
                            }
                        }
                    }
                    Some(ForInit::Expr(expr)) => self.expr(expr),
                    None => {}
                }
                if let Some(test) = test {
                    self.expr(test);
                }
                if let Some(update) = update {
                    self.expr(update);
                }
                self.stmt(body);
                self.scopes.pop();
            }
            Stmt::Return(value) => {
                if let Some(value) = value {
                    self.expr(value);
                }
            }
            Stmt::Try(node) => {
                let TryStmt {
                    block,
                    param,
                    handler,
                    finalizer,
                } = &**node;
                self.stmts(block);
                if let Some(handler) = handler {
                    let mut bound = Vec::new();
                    if let Some(param) = param {
                        param.bound_names(&mut bound);
                    }
                    self.push_scope(bound.into_iter().map(|(name, _)| name).collect());
                    self.stmts(handler);
                    self.scopes.pop();
                }
                if let Some(finalizer) = finalizer {
                    self.stmts(finalizer);
                }
            }
            Stmt::Switch(node) => {
                self.expr(&node.discriminant);
                let names = node
                    .cases
                    .iter()
                    .flat_map(|case| lexical_names(&case.body))
                    .collect();
                self.push_scope(names);
                for case in &node.cases {
                    if let Some(test) = &case.test {
                        self.expr(test);
                    }
                    for stmt in &case.body {
                        self.stmt(stmt);
                    }
                }
                self.scopes.pop();
            }
            Stmt::ForIn(node) => {
                if let Some(init) = &node.init {
                    self.expr(init);
                }
                self.expr(&node.object);
                let names = match &node.target {
                    ForInTarget::Decl(DeclKind::Let | DeclKind::Const, name, _) => {
                        vec![Rc::clone(name)]
                    }
                    ForInTarget::Pattern(DeclKind::Let | DeclKind::Const, pattern) => {
                        let mut bound = Vec::new();
                        pattern.bound_names(&mut bound);
                        bound.into_iter().map(|(name, _)| name).collect()
                    }
                    ForInTarget::Decl(..) | ForInTarget::Pattern(..) => Vec::new(),
                    ForInTarget::Target(target) => {
                        self.expr(target);
                        Vec::new()
                    }
                    ForInTarget::Destructure(pattern) => {
                        let mut names = Vec::new();
                        pattern.bound_names(&mut names);
                        for (name, _) in &names {
                            self.reference(name);
                        }
                        let mut inner = Vec::new();
                        pattern.expressions(&mut inner);
                        for expr in inner {
                            self.expr(expr);
                        }
                        Vec::new()
                    }
                };
                self.push_scope(names);
                self.stmt(&node.body);
                self.scopes.pop();
            }
            Stmt::Function(function) => self.function(function),
            Stmt::Labeled(_, body) => self.stmt(body),
            Stmt::Break(..) | Stmt::Continue(..) | Stmt::Empty => {}
        }
    }

    /// Iterative: expression depth is bounded only by source size (left-associative chains).
    fn expr(&mut self, root: &'a Expr) {
        let mut pending = core::mem::take(&mut self.pending);
        let mut next = Some(root);
        while let Some(expr) = next {
            match expr {
                Expr::Ident(name, _) => self.reference(name),
                Expr::Call(call)
                    if call.eval.is_some()
                        && matches!(&call.callee, Expr::Ident(name, _) if &**name == EVAL)
                        && self.bound(EVAL) =>
                {
                    self.free.insert(Rc::from(BOUND_EVAL_CALL));
                    self.cache.push_children(expr, &mut pending);
                }
                Expr::This(_) => self.reference(&implicit(THIS)),
                Expr::NewTarget(_) => self.reference(&implicit(NEW_TARGET)),
                Expr::SuperCall(_) => {
                    self.reference(&implicit(FUNCTION));
                    self.reference(&implicit(NEW_TARGET));
                    self.reference(&implicit(THIS));
                    self.reference(&Rc::from(INITIALIZER));
                    self.cache.push_children(expr, &mut pending);
                }
                Expr::PrivateMember(member) | Expr::OptPrivateMember(member) => {
                    self.reference(&member.1);
                    self.cache.push_children(expr, &mut pending);
                }
                Expr::PrivateName(name) => self.reference(name),
                Expr::InitField(field) => {
                    if let FieldKey::Computed(name) | FieldKey::Private(name) = &field.0 {
                        self.reference(name);
                    }
                    self.reference(&implicit(THIS));
                    self.cache.push_children(expr, &mut pending);
                }
                Expr::InitFields => {
                    self.reference(&implicit(THIS));
                    self.reference(&Rc::from(INITIALIZER));
                }
                Expr::DestructuringAssign { pattern, .. } => {
                    // The names an assignment pattern writes are references to outer bindings.
                    let mut names = Vec::new();
                    pattern.bound_names(&mut names);
                    for (name, _) in &names {
                        self.reference(name);
                    }
                    self.cache.push_children(expr, &mut pending);
                }
                Expr::InvokeStatic(_) => {
                    self.reference(&implicit(THIS));
                    self.reference(&implicit(HOME));
                    self.cache.push_children(expr, &mut pending);
                }
                Expr::InitPrivate(element) => {
                    self.reference(&element.1);
                    self.reference(&element.2);
                    self.reference(&implicit(THIS));
                }
                Expr::SuperMember(..) => {
                    self.reference(&implicit(HOME));
                    self.reference(&implicit(THIS));
                    self.cache.push_children(expr, &mut pending);
                }
                Expr::Function(function) | Expr::Accessor { function, .. } => {
                    self.function(function)
                }
                // Few operands are more than a name or a literal, for which no list is needed.
                Expr::Binary(_, left, right)
                    if left.is_name_or_literal() || right.is_name_or_literal() =>
                {
                    let (leaf, rest) = if right.is_name_or_literal() {
                        (right, left)
                    } else {
                        (left, right)
                    };
                    if let Expr::Ident(name, _) = &**leaf {
                        self.reference(name);
                    }
                    next = Some(rest);
                    continue;
                }
                _ => self.cache.push_children(expr, &mut pending),
            }
            next = pending.pop();
        }
        self.pending = pending;
    }
}

thread_local! {
    /// The names that every non-arrow function binds. One allocation of each serves all analyses.
    static IMPLICIT_NAMES: [Name; 5] = [
        Rc::from(THIS),
        // Every non-arrow function binds its own `arguments`, so a nested function's use of it
        // does not count as a free reference of the enclosing function.
        Rc::from(ARGUMENTS),
        Rc::from(HOME),
        Rc::from(FUNCTION),
        Rc::from(NEW_TARGET),
    ];
}

/// One of these names.
fn implicit(name: &str) -> Name {
    let known = |names: &[Name; 5]| names.iter().find(|known| ***known == *name).cloned();
    IMPLICIT_NAMES.with(known).unwrap_or_else(|| Rc::from(name))
}

/// The code units of a name.
fn units(name: &str) -> Rc<[u16]> {
    if name.is_ascii() {
        // This makes one allocation, as the length is known.
        return name.bytes().map(u16::from).collect();
    }
    name.encode_utf16().collect::<Vec<u16>>().into()
}

/// Fills `names` with the names that `function` binds. Those that are only there if it needs them
/// are left out without `with_implicit`.
fn function_scope_names(function: &FunctionNode, with_implicit: bool, names: &mut Vec<Name>) {
    // Room for the parameters, the implicit names and that of the function.
    names.reserve(function.params.len() + 6);
    names.extend(function.params.iter().map(|(n, _)| Rc::clone(n)));
    let mut vars = Vec::new();
    collect_var_names(&function.body.borrow(), &mut vars);
    names.extend(vars.into_iter().map(|(name, _)| name));
    add_lexical_names(&function.body.borrow(), names);
    if !function.is_arrow {
        let count = if with_implicit { 5 } else { 1 };
        IMPLICIT_NAMES.with(|implicit| names.extend_from_slice(&implicit[..count]));
    }
    if function.self_binding {
        if let Some(name) = &function.name {
            names.push(Rc::clone(name));
        }
    }
}

/// Whether a non-arrow function refers to its implicit `arguments` object. A parameter, function
/// or lexical declaration of that name takes precedence over the implicit object; a `var` of
/// that name does not, and starts with the object as its value (ECMA-262 10.2.11 steps 15-18).
fn needs_arguments_object(cache: &mut NameCache, function: &FunctionNode) -> bool {
    if function.is_arrow {
        return false;
    }
    // A direct eval may name the arguments object.
    let names = function_names(cache, function);
    if !(names.arguments || names.free.contains(EVAL) || names.free.contains(BOUND_EVAL_CALL)) {
        return false;
    }
    let mut declared: Vec<Name> = function
        .params
        .iter()
        .map(|(name, _)| Rc::clone(name))
        .collect();
    // With parameter expressions the body's declarations are in a scope of their own, so they
    // do not hide the object from the defaults (step 18 applies only without them).
    declared.extend(
        emit::parameter_pattern_names(function)
            .into_iter()
            .map(|(name, _)| name),
    );
    if !emit::has_separate_body_scope(function) {
        declared.extend(lexical_names(&function.body.borrow()));
    }
    !declared.iter().any(|name| &**name == ARGUMENTS)
}

/// Which hidden bindings a non-arrow function references, directly or from nested arrows: those
/// of `super`, the running function and `new.target`.
fn needs_implicit_bindings(cache: &mut NameCache, function: &FunctionNode) -> (bool, bool, bool) {
    if function.is_arrow {
        return (false, false, false);
    }
    let names = function_names(cache, function);
    // A direct eval may use all of them.
    let eval = names.free.contains(EVAL) || names.free.contains(BOUND_EVAL_CALL);
    (
        eval || names.home,
        eval || names.function,
        eval || names.new_target,
    )
}

/// What a function refers to. One walk of its body finds all of this.
#[derive(Clone)]
struct FunctionNames {
    /// The names that are not bound inside it.
    free: Rc<NameSet>,
    /// Whether a non-arrow function uses the implicit bindings `arguments`, `%home`, `%function`
    /// and `%new.target`.
    arguments: bool,
    home: bool,
    function: bool,
    new_target: bool,
    /// Whether there are functions in it.
    nests: bool,
    /// Whether its code exists, so that its body is gone.
    compiled: bool,
}

/// Adds `item` to a list that can be as long as the source.
#[inline]
fn push<T>(list: &mut Vec<T>, item: T) -> CResult<()> {
    if !crate::string::can_grow(list) {
        return Err(SourceError::out_of_memory());
    }
    list.push(item);
    Ok(())
}

/// The same for a table.
#[inline]
fn insert<K: Eq + std::hash::Hash, V, S: std::hash::BuildHasher>(
    table: &mut std::collections::HashMap<K, V, S>,
    key: K,
    value: V,
) -> CResult<Option<V>> {
    if !crate::string::can_insert(table) {
        return Err(SourceError::out_of_memory());
    }
    Ok(table.insert(key, value))
}

/// The names of each function by the address of its node, which does not move.
#[derive(Default)]
struct NameCache {
    functions: FastMap<usize, FunctionNames>,
    /// Set when `functions` could not grow. Names are then wrong, and nothing may be compiled.
    out_of_memory: bool,
    /// What the many functions without free names share.
    none: Rc<NameSet>,
    /// Empty lists of functions that are analyzed, for the next ones: as many as were nested.
    spare: Vec<(Vec<BoundScope>, Vec<Name>)>,
}

impl NameCache {
    fn add(&mut self, names: &mut NameSet, name: &Name) {
        if names.len() == names.capacity() && names.try_reserve(1).is_err() {
            self.out_of_memory = true;
            return;
        }
        names.insert(Rc::clone(name));
    }

    fn push_children<'a>(&mut self, expr: &'a Expr, pending: &mut Vec<&'a Expr>) {
        if pending.try_reserve(expr.most_children()).is_err() {
            self.out_of_memory = true;
            return;
        }
        expr.push_children(pending);
    }
}

/// Names a function references that are not bound inside it.
fn free_names(cache: &mut NameCache, function: &FunctionNode) -> Rc<NameSet> {
    function_names(cache, function).free
}

fn function_names(cache: &mut NameCache, function: &FunctionNode) -> FunctionNames {
    let key = core::ptr::from_ref(function) as usize;
    if let Some(names) = cache.functions.get(&key) {
        return names.clone();
    }
    if cache.out_of_memory {
        return FunctionNames {
            free: Rc::clone(&cache.none),
            arguments: false,
            home: false,
            function: false,
            new_target: false,
            nests: false,
            compiled: false,
        };
    }
    // Without the implicit bindings in scope, the walk finds the references to them.
    let (mut scopes, mut scope) = cache.spare.pop().unwrap_or_default();
    function_scope_names(function, false, &mut scope);
    if !function.is_arrow {
        scope.retain(|name| !matches!(&**name, ARGUMENTS | HOME | FUNCTION | NEW_TARGET));
    }
    let body = function.body.borrow();
    scopes.push(BoundScope::new(cache, scope));
    let mut analyzer = FreeNames {
        cache: &mut *cache,
        scopes,
        free: NameSet::default(),
        skip_nested: false,
        nests: false,
        pending: Vec::new(),
    };
    for stmt in body.iter() {
        analyzer.stmt(stmt);
    }
    // Parameter defaults run before the body and can refer to the same bindings.
    for default in function.defaults.iter().flatten() {
        analyzer.expr(default);
    }
    let nests = analyzer.nests;
    let mut free = analyzer.free;
    let mut scopes = analyzer.scopes;
    if let Some(mut scope) = scopes.pop() {
        scope.names.clear();
        cache.spare.push((scopes, scope.names));
    }
    let mut implicit = |name: &str| !function.is_arrow && !free.is_empty() && free.remove(name);
    let names = FunctionNames {
        arguments: implicit(ARGUMENTS),
        home: implicit(HOME),
        function: implicit(FUNCTION),
        new_target: implicit(NEW_TARGET),
        free: if free.is_empty() {
            Rc::clone(&cache.none)
        } else {
            Rc::new(free)
        },
        nests,
        compiled: false,
    };
    if !crate::string::can_insert(&mut cache.functions) {
        cache.out_of_memory = true;
        return names;
    }
    cache.functions.insert(key, names.clone());
    names
}

/// Whether `function` may make a direct eval call: it, or a function nested in it, references
/// `eval` freely. The eval code can then name any binding in scope, so every binding of the
/// function lives in its environment.
fn may_call_eval(cache: &mut NameCache, function: &FunctionNode) -> bool {
    let free = free_names(cache, function);
    free.contains(EVAL) || free.contains(BOUND_EVAL_CALL)
}

/// Whether the body or parameters of `function` itself, outside nested functions, reference
/// `eval` freely: a direct eval there declares its `var`s in the function's variable
/// environment.
fn calls_eval_directly(cache: &mut NameCache, function: &FunctionNode) -> bool {
    if !may_call_eval(cache, function) {
        return false;
    }
    let mut names = Vec::new();
    function_scope_names(function, true, &mut names);
    let body = function.body.borrow();
    let scope = BoundScope::new(cache, names);
    let mut analyzer = FreeNames {
        cache,
        scopes: vec![scope],
        free: NameSet::default(),
        skip_nested: true,
        nests: false,
        pending: Vec::new(),
    };
    for stmt in body.iter() {
        analyzer.stmt(stmt);
    }
    for default in function.defaults.iter().flatten() {
        analyzer.expr(default);
    }
    analyzer.free.contains(EVAL) || analyzer.free.contains(BOUND_EVAL_CALL)
}

/// Whether a script body references `eval` freely, directly or from a nested function.
fn body_may_call_eval(cache: &mut NameCache, body: &[Stmt]) -> bool {
    let scope = BoundScope::new(cache, Vec::new());
    let mut analyzer = FreeNames {
        cache,
        scopes: vec![scope],
        free: NameSet::default(),
        skip_nested: false,
        nests: false,
        pending: Vec::new(),
    };
    for stmt in body {
        analyzer.stmt(stmt);
    }
    analyzer.free.contains(EVAL) || analyzer.free.contains(BOUND_EVAL_CALL)
}

/// Names that nested functions of `body` reference freely.
fn captured_names(cache: &mut NameCache, body: &[Stmt], defaults: &[Option<Expr>]) -> NameSet {
    struct Collector<'c, 'a> {
        cache: &'c mut NameCache,
        out: NameSet,
        pending: Vec<&'a Expr>,
    }
    impl<'a> Collector<'_, 'a> {
        fn function(&mut self, function: &FunctionNode) {
            let free = free_names(self.cache, function);
            for name in free.iter() {
                self.cache.add(&mut self.out, name);
            }
        }
        fn stmt(&mut self, stmt: &'a Stmt) {
            match stmt {
                Stmt::Decl(_, declarators) => {
                    for d in declarators {
                        if let Some(init) = &d.init {
                            self.expr(init);
                        }
                        let mut inner = Vec::new();
                        if let crate::ast::Binding::Pattern(pattern) = &d.target {
                            pattern.expressions(&mut inner);
                        }
                        for expr in inner {
                            self.expr(expr);
                        }
                    }
                }
                Stmt::Expr(e) | Stmt::Throw(e) => self.expr(e),
                Stmt::Block(body) => body.iter().for_each(|s| self.stmt(s)),
                Stmt::If(test, consequent, alternate) => {
                    self.expr(test);
                    self.stmt(consequent);
                    if let Some(alternate) = alternate {
                        self.stmt(alternate);
                    }
                }
                Stmt::While(test, body) | Stmt::DoWhile(body, test) => {
                    self.expr(test);
                    self.stmt(body);
                }
                Stmt::With(object, body, _) => {
                    self.expr(object);
                    self.stmt(body);
                }
                Stmt::For(node) => {
                    let ForStmt {
                        init,
                        test,
                        update,
                        body,
                    } = &**node;
                    match init {
                        Some(ForInit::Decl(_, declarators)) => {
                            for d in declarators {
                                if let Some(init) = &d.init {
                                    self.expr(init);
                                }
                            }
                        }
                        Some(ForInit::Expr(e)) => self.expr(e),
                        None => {}
                    }
                    if let Some(test) = test {
                        self.expr(test);
                    }
                    if let Some(update) = update {
                        self.expr(update);
                    }
                    self.stmt(body);
                }
                Stmt::Return(Some(e)) => self.expr(e),
                Stmt::Try(node) => {
                    node.block.iter().for_each(|s| self.stmt(s));
                    if let Some(handler) = &node.handler {
                        handler.iter().for_each(|s| self.stmt(s));
                    }
                    if let Some(finalizer) = &node.finalizer {
                        finalizer.iter().for_each(|s| self.stmt(s));
                    }
                }
                Stmt::ForIn(node) => {
                    if let Some(init) = &node.init {
                        self.expr(init);
                    }
                    self.expr(&node.object);
                    if let ForInTarget::Target(target) = &node.target {
                        self.expr(target);
                    }
                    if let ForInTarget::Destructure(pattern) = &node.target {
                        let mut names = Vec::new();
                        pattern.bound_names(&mut names);
                        for (name, _) in names {
                            self.out.insert(name);
                        }
                        let mut inner = Vec::new();
                        pattern.expressions(&mut inner);
                        for expr in inner {
                            self.expr(expr);
                        }
                    }
                    if let ForInTarget::Pattern(_, pattern) = &node.target {
                        let mut inner = Vec::new();
                        pattern.expressions(&mut inner);
                        for expr in inner {
                            self.expr(expr);
                        }
                    }
                    self.stmt(&node.body);
                }
                Stmt::Switch(node) => {
                    self.expr(&node.discriminant);
                    for case in &node.cases {
                        if let Some(test) = &case.test {
                            self.expr(test);
                        }
                        case.body.iter().for_each(|s| self.stmt(s));
                    }
                }
                Stmt::Function(function) => self.function(function),
                Stmt::Labeled(_, body) => self.stmt(body),
                _ => {}
            }
        }
        fn expr(&mut self, root: &'a Expr) {
            let mut pending = core::mem::take(&mut self.pending);
            let mut next = Some(root);
            while let Some(expr) = next {
                match expr {
                    Expr::Function(function) | Expr::Accessor { function, .. } => {
                        self.function(function)
                    }
                    _ => self.cache.push_children(expr, &mut pending),
                }
                next = pending.pop();
            }
            self.pending = pending;
        }
    }
    let mut collector = Collector {
        cache,
        out: NameSet::default(),
        pending: Vec::new(),
    };
    for stmt in body {
        collector.stmt(stmt);
    }
    for default in defaults.iter().flatten() {
        collector.expr(default);
    }
    collector.out
}

// ---------------------------------------------------------------------- emission state

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BindingKind {
    Var,
    /// A parameter of a list with defaults while the defaults run: var-like, but in its
    /// temporal dead zone until its own initializer has run (ECMA-262 10.2.11 step 26). The
    /// function prologue turns it into `Var` once every parameter is bound.
    Param,
    Let,
    Const,
    Callee,
}

#[derive(Clone, Copy, Debug)]
enum Loc {
    Reg(Reg),
    Env {
        level: u32,
        slot: u16,
    },
    Global,
    Callee,
    /// A slot of the realm's script scope.
    Script(u32),
    /// The import entry of the module with this index.
    Import(u16),
}

#[derive(Clone)]
struct Binding {
    name: Name,
    loc: Loc,
    kind: BindingKind,
    decl_offset: u32,
}

/// Where a declared binding's initial value comes from.
#[derive(Clone, Copy, Debug)]
enum Source {
    /// A new register or environment slot.
    Fresh,
    /// Already in a frame register (`this` and parameters).
    Reg(Reg),
    /// The running function (named function expression).
    Callee,
    /// A property of the global object (script-level `var` and functions).
    Global,
    /// A slot of the realm's script scope (script-level `let`, `const` and `class`), which
    /// the global declaration step creates in the dead zone.
    Script(u32),
    /// An imported binding of a module: the import entry with this index.
    Import(u16),
}

struct Decl {
    name: Name,
    kind: BindingKind,
    pos: Pos,
    source: Source,
    /// The declaration can be jumped over, as in a `switch` case, so reads must always check it.
    unordered: bool,
    /// The source offset from which reads in the same function need no dead-zone check: the end
    /// of a lexical declaration's initializer, or the name itself for other bindings.
    initialized_at: u32,
}

impl Decl {
    fn new(name: Name, kind: BindingKind, pos: Pos, source: Source) -> Self {
        Self {
            name,
            kind,
            pos,
            source,
            unordered: false,
            initialized_at: pos.offset,
        }
    }

    /// Makes every read check the dead zone when the binding comes from a destructuring
    /// pattern, whose defaults and computed keys can read its names before they are bound.
    fn checked_unless_name(mut self, pattern: &crate::ast::Pattern) -> Self {
        if !matches!(pattern, crate::ast::Pattern::Name(..)) {
            self.initialized_at = u32::MAX;
        }
        self
    }
}

/// The bindings of a [`Scope`].
#[derive(Default)]
struct Bindings {
    own: Vec<Binding>,
    /// Those of a scope around eval code, in place of its own.
    shared: Option<Rc<[Binding]>>,
}

impl core::ops::Deref for Bindings {
    type Target = [Binding];

    fn deref(&self) -> &[Binding] {
        self.shared.as_deref().unwrap_or(&self.own)
    }
}

impl Bindings {
    /// The bindings to change, for which a shared list is copied.
    fn own(&mut self) -> &mut Vec<Binding> {
        if let Some(shared) = self.shared.take() {
            self.own = shared.to_vec();
        }
        &mut self.own
    }
}

struct Scope {
    /// Unique by name: `open_scope` skips or rejects duplicates.
    bindings: Bindings,
    /// Name index, built once the scope is large enough that linear search would make
    /// declaration and resolution quadratic.
    index: Option<FastMap<Name, u32>>,
    env_level: Option<u32>,
    env_size: u16,
    reg_start: Reg,
    /// The scope of a `catch` parameter, whose names eval code may redeclare as `var`s and
    /// functions (Annex B.3.4).
    catch_clause: bool,
}

/// Scopes up to this many bindings are searched linearly.
const SCOPE_INDEX_THRESHOLD: usize = 8;

impl Scope {
    fn new(reg_start: Reg) -> Self {
        Self {
            bindings: Bindings::default(),
            index: None,
            env_level: None,
            env_size: 0,
            reg_start,
            catch_clause: false,
        }
    }

    fn find(&self, name: &str) -> Option<&Binding> {
        match &self.index {
            Some(index) => index
                .get(name)
                .and_then(|&position| self.bindings.get(position as usize)),
            None => self.bindings.iter().find(|binding| &*binding.name == name),
        }
    }

    /// A scope around eval code.
    fn shared(from: &EvalBindings) -> Self {
        let mut scope = Self::new(0);
        scope.bindings.shared = Some(Rc::clone(&from.bindings));
        scope.catch_clause = from.catch_clause;
        scope.make_index();
        scope
    }

    fn push(&mut self, binding: Binding) -> CResult<()> {
        let position = self.bindings.len() as u32;
        if let Some(index) = &mut self.index {
            insert(index, Rc::clone(&binding.name), position)?;
        }
        push(self.bindings.own(), binding)?;
        self.make_index();
        Ok(())
    }

    fn make_index(&mut self) {
        if self.index.is_none() && self.bindings.len() > SCOPE_INDEX_THRESHOLD {
            self.index = Some(
                self.bindings
                    .iter()
                    .enumerate()
                    .map(|(position, binding)| (Rc::clone(&binding.name), position as u32))
                    .collect(),
            );
        }
    }
}

/// A `for`-`of` loop's iterator, the flag that marks its close as begun, and whether its steps are
/// awaited, which makes the close an async one.
#[derive(Clone, Copy)]
struct LoopIterator {
    iterator: Reg,
    closing: Reg,
    is_async: bool,
    /// An array destructuring pattern's iterator, whose flag is its `done` register: a jump
    /// out of the pattern closes the iterator only when it is not done already.
    skip_when_closing: bool,
    /// How many jump contexts and how many `try` blocks with a `catch` are around the loop.
    depth: u16,
    try_depth: u32,
}

struct JumpContext {
    labels: Vec<Name>,
    is_loop: bool,
    /// An unlabeled `break` leaves a `switch` as well as a loop; `continue` never targets it.
    is_switch: bool,
    breaks: Vec<usize>,
    continues: Vec<usize>,
    /// For a `for`-`of` loop, the iterator that a jump out of the loop closes.
    iterator: Option<LoopIterator>,
    open_envs: u32,
}

/// The name of a function: that of its declaration, or what it was assigned to.
enum OwnName {
    Declared(Name),
    Given(Rc<[u16]>),
}

impl OwnName {
    fn is(&self, name: &str) -> bool {
        match self {
            Self::Declared(own) => **own == *name,
            Self::Given(own) => own.iter().copied().eq(name.encode_utf16()),
        }
    }
}

#[derive(Default)]
struct FnState {
    /// Whether code reads `this`, or an environment holds it.
    reads_this: bool,
    /// A reference resolved to an environment in an enclosing function (or
    /// the same reference made by a descendant) needs this function to carry
    /// its parent's environment into later calls.
    needs_parent_env: bool,
    /// The register that the prologue fills with the implicit `arguments` object.
    arguments_reg: Option<u16>,
    /// The function's name, and whether its body reads `arguments` through it, as in
    /// `f.arguments` inside `f`. The frame then makes an arguments object for that read.
    own_name: Option<OwnName>,
    reads_own_arguments: bool,
    rest_reg: Option<u16>,
    /// The registers that the frame fills with the implicit `%home` and `%new.target`.
    home_reg: Option<u16>,
    new_target_reg: Option<u16>,
    /// Whether this is a derived class constructor, whose `this` `super(...)` binds.
    derived: bool,
    /// A derived constructor's return value and `this` registers, and the jumps of its returns
    /// to the shared epilogue that checks them after the body, outside every handler range.
    derived_return: Option<(Reg, Reg)>,
    derived_return_jumps: Vec<usize>,
    /// Whether this is an async generator, whose `yield` operand and `return` value are awaited.
    async_generator: bool,
    /// The tagged template sites of this function, indexed by `TemplateObject`.
    templates: Vec<crate::bytecode::TemplateSite>,
    instrs: Vec<Instr>,
    /// Instructions with the source offset that they and those after them come from.
    notes: Vec<(u32, u32)>,
    constants: Vec<Constant>,
    number_constants: FastMap<u64, u32>,
    string_constants: FastMap<Rc<[u16]>, u32>,
    names: Vec<Atom>,
    name_index: FastMap<Atom, u16>,
    children: Vec<usize>,
    handlers: Vec<Handler>,
    ic_count: u16,
    next_reg: Reg,
    max_reg: Reg,
    scopes: Vec<Scope>,
    captured: NameSet,
    /// Every binding is captured, because a direct eval in the function may name any of them.
    captures_all: bool,
    base_level: u32,
    open_envs: u32,
    jumps: Vec<JumpContext>,
    pending_labels: Vec<Name>,
    completion: Option<Reg>,
    globals: Vec<Atom>,
    is_strict: bool,
    /// The `finally` blocks around the code being compiled, innermost last.
    finallies: Vec<FinallyContext>,
    /// The registers holding the `using` records of the scopes around the code being compiled,
    /// innermost last.
    using_scopes: Vec<Reg>,
    /// The function and scope index of the variable environment that a sloppy direct eval here
    /// declares its `var`s in, or `None` for the global environment.
    var_scope: Option<(usize, usize)>,
    /// The scopes open when the body's statements start: an Annex B block function's `var`
    /// binding is found below the block scopes opened after them.
    annex_b_scopes: usize,
    /// For non-strict direct eval code, how many scopes of the caller (the function state
    /// below) are its variable environment and the scopes outside it.
    eval_var_scopes: Option<usize>,
    /// The hidden binding of the object that holds the `var`s which direct evals add to that
    /// variable environment, when it has one.
    eval_vars: Option<Name>,
    /// The scope of each direct eval call, by the pc of its `CallEval`.
    eval_scopes: Vec<(u32, Rc<EvalScope>)>,
    /// The strict parts, by pc range, of a function that is not strict itself: its classes.
    strict_ranges: Vec<(u32, u32)>,
    switches: Vec<crate::switch_table::SwitchTable>,
    /// The parameters are being compiled: `Some(true)` for an arrow function's.
    in_parameters: Option<bool>,
    /// Whether a call in tail position may reuse this function's frame: the function is strict
    /// and is neither async, a generator nor a derived constructor.
    tail_calls: bool,
    /// A base class constructor whose instance fields were initialized before its parameter
    /// defaults ran, so its body's `InitFields` does nothing.
    fields_hoisted: bool,
    /// How many `try` blocks with a `catch` enclose the code being compiled.
    try_depth: u32,
}

impl FnState {
    /// Makes the state of a compiled function that of a new one, with its buffers. It names every
    /// field, so that a new one is not forgotten.
    fn reset(&mut self) {
        let Self {
            reads_this,
            needs_parent_env,
            arguments_reg,
            own_name,
            reads_own_arguments,
            rest_reg,
            home_reg,
            new_target_reg,
            derived,
            derived_return,
            derived_return_jumps,
            async_generator,
            templates,
            instrs,
            notes,
            constants,
            number_constants,
            string_constants,
            names,
            name_index,
            children,
            handlers,
            ic_count,
            next_reg,
            max_reg,
            scopes,
            captured,
            captures_all,
            base_level,
            open_envs,
            jumps,
            pending_labels,
            completion,
            globals,
            is_strict,
            finallies,
            using_scopes,
            var_scope,
            annex_b_scopes,
            eval_var_scopes,
            eval_vars,
            eval_scopes,
            strict_ranges,
            switches,
            in_parameters,
            tail_calls,
            fields_hoisted,
            try_depth,
        } = self;
        derived_return_jumps.clear();
        templates.clear();
        instrs.clear();
        notes.clear();
        constants.clear();
        number_constants.clear();
        string_constants.clear();
        names.clear();
        name_index.clear();
        children.clear();
        handlers.clear();
        scopes.clear();
        captured.clear();
        jumps.clear();
        pending_labels.clear();
        globals.clear();
        finallies.clear();
        using_scopes.clear();
        eval_scopes.clear();
        strict_ranges.clear();
        switches.clear();
        *arguments_reg = None;
        *own_name = None;
        *rest_reg = None;
        *home_reg = None;
        *new_target_reg = None;
        *derived_return = None;
        *completion = None;
        *var_scope = None;
        *eval_var_scopes = None;
        *eval_vars = None;
        *in_parameters = None;
        *reads_this = false;
        *needs_parent_env = false;
        *reads_own_arguments = false;
        *derived = false;
        *async_generator = false;
        *captures_all = false;
        *is_strict = false;
        *tail_calls = false;
        *fields_hoisted = false;
        *ic_count = 0;
        *next_reg = 0;
        *max_reg = 0;
        *base_level = 0;
        *open_envs = 0;
        *annex_b_scopes = 0;
        *try_depth = 0;
    }

    fn is_small(&self) -> bool {
        let capacities = [
            self.instrs.capacity(),
            self.scopes.capacity(),
            self.notes.capacity(),
            self.names.capacity(),
            self.name_index.capacity(),
            self.constants.capacity(),
            self.children.capacity(),
        ];
        capacities.iter().all(|&capacity| capacity <= SPARE_ENTRIES)
    }
}

/// What the code of a direct eval sees: the bindings in scope at the call, recorded when the
/// caller is compiled and used when the eval code is (ECMA-262 19.2.1.1 PerformEval).
pub(crate) struct EvalScope {
    /// The call is in a function's parameters: `Some(true)` in an arrow function's.
    in_parameters: Option<bool>,
    strict: bool,
    /// The environment level at the call: the eval code's closure starts there.
    level: u32,
    /// The bindings in scope, outermost scope first.
    scopes: Vec<EvalBindings>,
    /// The hidden bindings of the `with` objects in scope, each with the index of the scope a
    /// name must be declared inside to shadow the object.
    with_scopes: Vec<(Name, usize)>,
    /// The scope of the variable environment, or `None` for the global one.
    var_scope: Option<usize>,
    eval_vars: Option<Name>,
    /// How many hidden `with` names were given out before the call, so new ones stay distinct.
    hidden_names: u32,
    context: crate::ast::EvalContext,
}

/// The bindings of a scope around a direct eval, which every run of the eval code shares.
struct EvalBindings {
    bindings: Rc<[Binding]>,
    /// The scope is that of a `catch` parameter.
    catch_clause: bool,
}

impl EvalScope {
    /// Whether a `var` or function `name` of non-strict eval code may not pass the scopes between
    /// it and its variable environment: there is a lexical binding of the name other than a
    /// `catch` parameter (ECMA-262 19.2.1.3 step 3, Annex B.3.4).
    fn blocks_var(&self, name: &str) -> bool {
        self.scopes[self.var_scope.unwrap_or(0)..]
            .iter()
            .filter(|scope| !scope.catch_clause)
            .flat_map(|scope| scope.bindings.iter())
            .any(|binding| {
                &*binding.name == name
                    && matches!(binding.kind, BindingKind::Let | BindingKind::Const)
            })
    }

    pub(crate) fn is_strict(&self) -> bool {
        self.strict
    }

    pub(crate) fn context(&self) -> crate::ast::EvalContext {
        self.context
    }

    /// The private names of the class bodies around the call, which the eval code may use.
    pub(crate) fn private_names(&self) -> Option<Vec<Name>> {
        let mut names: Vec<Name> = Vec::new();
        for binding in self.scopes.iter().flat_map(|scope| scope.bindings.iter()) {
            let name = &*binding.name;
            let private = ["%get", "%set", "%"]
                .iter()
                .find_map(|prefix| {
                    name.strip_prefix(prefix)
                        .filter(|rest| rest.starts_with('#'))
                })
                .or_else(|| name.starts_with('#').then_some(name));
            if let Some(private) = private {
                if !names.iter().any(|known| &**known == private) {
                    names.push(Rc::from(private));
                }
            }
        }
        (!names.is_empty()).then_some(names)
    }
}

/// A `try` statement with a `finally` block, which every exit from its protected region passes
/// through. The completion kind selects what runs after the block: 0 falls through, 1 rethrows the
/// value, and `2 + i` continues the exit in `escapes[i]`.
struct FinallyContext {
    kind: Reg,
    value: Reg,
    /// How many jump contexts were open when the `try` began. A jump to an earlier one leaves it.
    jump_depth: usize,
    open_envs: u32,
    escapes: Vec<Escape>,
    /// Jumps to the start of the finally block, patched once the block is emitted.
    entry_jumps: Vec<usize>,
}

/// An exit that a `finally` block must run before it completes.
enum Escape {
    Jump {
        label: Option<Name>,
        is_break: bool,
        pos: Pos,
    },
    Return,
}

/// Whether the directive prologue contains an unescaped Use Strict Directive. A legacy
/// string in the prologue still counts as a directive for scanning purposes; it becomes an
/// early error if strictness is established by a later directive.
fn has_use_strict(body: &[Stmt]) -> bool {
    for stmt in body {
        let raw_strict = match stmt {
            Stmt::Expr(Expr::Str(_, raw)) => Some(*raw),
            Stmt::Expr(Expr::Sloppy(literal)) => match &**literal {
                Expr::Str(_, raw) => Some(*raw),
                _ => None,
            },
            _ => None,
        };
        match raw_strict {
            Some(true) => return true,
            Some(false) => {}
            None => return false,
        }
    }
    false
}

enum Resolved {
    Reg(Reg, bool),
    Env { depth: u16, slot: u16, check: bool },
    Global,
    Callee,
    Script { slot: u32, check: bool },
    Import(u16),
}

pub struct Compiler<'a> {
    atoms: &'a mut AtomTable,
    /// The global environment's names before this unit, which free names resolve against.
    global_names: &'a GlobalNames,
    /// Total atom bytes this compilation may reach; nothing else allocates on the heap while
    /// compiling, so this is exactly the heap limit.
    atom_cap: usize,
    /// Set when interning hit `atom_cap`; the source error it returns is then reported as
    /// out of memory.
    out_of_memory: bool,
    cancellation: Cancellation,
    /// Steps until the next cancellation check.
    poll_countdown: u32,
    /// Set when compilation was cancelled; the source error it returns is then reported as
    /// an interruption.
    interrupted: Option<InterruptReason>,
    /// Each in a box, so that a unit of many functions needs no large blocks and gives the memory
    /// of each function back when it is installed.
    templates: Vec<Option<Box<CodeTemplate>>>,
    /// The states of the functions being compiled, outermost first. A state is large, so each is in
    /// a box that does not move.
    #[allow(clippy::vec_box)]
    fns: Vec<Box<FnState>>,
    /// The states of functions that are compiled, for the next ones: as many as were nested.
    #[allow(clippy::vec_box)]
    spare: Vec<Box<FnState>>,
    /// A buffer for the table of positions of a function.
    table_buffer: Vec<u8>,
    lines: crate::positions::Lines,
    /// The bindings of the last scope, of which there are none.
    spare_bindings: Vec<Binding>,
    /// The list of declarations of the last function, of which there are none.
    spare_decls: Vec<Decl>,
    /// The name of the functions without one.
    no_name: Rc<[u16]>,
    /// Whether to leave the buffers in [`SPARE_BUFFERS`].
    leaves_buffers: bool,
    /// The `with` statements around the code being compiled, outermost first.
    with_scopes: Vec<WithScope>,
    /// The jumps out of each optional chain being compiled, to the end of the chain.
    chain_exits: Vec<Vec<usize>>,
    /// The number of `with` statements compiled so far, which names their hidden bindings.
    with_count: u32,
    /// The context of the eval code of the `eval(...)` call being compiled.
    pending_eval: Option<crate::ast::EvalContext>,
    free_cache: NameCache,
    stack: StackGuard,
}

/// The empty buffers that the code of an `eval` or a `new Function` leaves to the next unit of its
/// thread, if they are small. The records of functions are large, and to allocate them anew takes
/// long. A script leaves none, as others may never follow.
#[derive(Default)]
struct SpareBuffers {
    #[allow(clippy::vec_box)]
    functions: Vec<Box<FnState>>,
    lines: Vec<u32>,
    table: Vec<u8>,
    bindings: Vec<Binding>,
}

thread_local! {
    static SPARE_BUFFERS: Cell<SpareBuffers> = Cell::default();
}

/// The most room that the buffers for functions and for instructions, scopes or bindings keep.
const SPARE_FNS: usize = 4;
const SPARE_ENTRIES: usize = 64;

/// The most instructions of a function that leaves its buffer to the next one.
const SPARE_INSTRS: usize = 1024;

/// The code of a compiled unit. Each is in a box for the reason that `Compiler::templates` gives.
#[allow(clippy::vec_box)]
pub type Templates = Vec<Box<CodeTemplate>>;

#[derive(Debug)]
pub enum CompileError {
    Source(SourceError),
    OutOfMemory,
    Interrupted(InterruptReason),
}

/// Compilation steps (statements, expressions, declarations) between cancellation checks.
const POLL_INTERVAL: u32 = 256;

/// Compiles a script. Template 0 is the script's top-level code. New names are interned
/// only while they fit in `available_bytes` of heap headroom, and `cancellation` is polled
/// every `POLL_INTERVAL` steps.
/// A script-scope binding: a top-level `let`, `const` or `class` of a script, which every later
/// script, indirect eval and dynamic function sees (the declarative record of the global
/// environment, ECMA-262 9.1.1.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScriptLexical {
    /// The binding's slot in the realm's script scope object.
    pub slot: u32,
    pub constant: bool,
}

/// The script-scope lexical bindings that scripts declared in the global environment. Global
/// `var` and function names are only the global object's properties.
#[derive(Default)]
pub struct GlobalNames {
    pub lexicals: FastMap<Atom, ScriptLexical>,
}

/// What a top-level compilation unit is: its `var` and function declarations are global
/// bindings, except in strict eval code, which has a variable environment of its own
/// (ECMA-262 19.2.1.3 step 13).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptKind {
    Script,
    /// A script that the host runs as strict code, whatever directives it has.
    StrictScript,
    /// A script that runs inside another one, such as that of `new Function`.
    Nested,
    /// Indirect eval code, whose global bindings are configurable.
    Eval,
}

/// Compiles a module: template 0 initializes its environment and returns the closure that
/// evaluates its body. `layout` receives where each binding of the module scope lives.
pub fn compile_module(
    module: &crate::ast::Module,
    atoms: &mut AtomTable,
    available_bytes: usize,
    cancellation: Cancellation,
    global_names: &GlobalNames,
    layout: &mut Vec<(Name, ModuleBinding)>,
    source: &str,
) -> Result<Templates, CompileError> {
    compile_unit(
        atoms,
        available_bytes,
        cancellation,
        global_names,
        source,
        |compiler| compiler.module_code(module, layout),
    )
}

pub fn compile_script(
    body: &[Stmt],
    atoms: &mut AtomTable,
    available_bytes: usize,
    cancellation: Cancellation,
    kind: ScriptKind,
    global_names: &GlobalNames,
    source: &str,
) -> Result<Templates, CompileError> {
    compile_unit(
        atoms,
        available_bytes,
        cancellation,
        global_names,
        source,
        |compiler| {
            compiler.leaves_buffers = matches!(kind, ScriptKind::Nested | ScriptKind::Eval);
            compiler.script(body, kind)
        },
    )
}

/// Compiles `function` alone, as a function of the global environment that is named `name`.
/// Template 0 is the function.
pub(crate) fn compile_function(
    function: &FunctionNode,
    name: &str,
    atoms: &mut AtomTable,
    available_bytes: usize,
    cancellation: Cancellation,
    global_names: &GlobalNames,
    source: &str,
) -> Result<Templates, CompileError> {
    compile_unit(
        atoms,
        available_bytes,
        cancellation,
        global_names,
        source,
        |compiler| {
            compiler.leaves_buffers = true;
            compiler.global_function(function, name)
        },
    )
}

/// Compiles the code of a direct eval, which runs in the scope that `scope` records.
pub(crate) fn compile_direct_eval(
    body: &[Stmt],
    atoms: &mut AtomTable,
    available_bytes: usize,
    cancellation: Cancellation,
    scope: &EvalScope,
    global_names: &GlobalNames,
    source: &str,
) -> Result<Templates, CompileError> {
    compile_unit(
        atoms,
        available_bytes,
        cancellation,
        global_names,
        source,
        |compiler| {
            compiler.leaves_buffers = true;
            compiler.direct_eval_code(body, scope)
        },
    )
}

/// Compiles a unit. When that fails, the names it interned are forgotten: nothing else uses them.
fn compile_unit(
    atoms: &mut AtomTable,
    available_bytes: usize,
    cancellation: Cancellation,
    global_names: &GlobalNames,
    source: &str,
    unit: impl FnOnce(&mut Compiler<'_>) -> CResult<Box<CodeTemplate>>,
) -> Result<Templates, CompileError> {
    let known = atoms.begin_unit();
    let result = compile_templates(
        atoms,
        available_bytes,
        cancellation,
        global_names,
        source,
        unit,
    );
    if result.is_err() {
        atoms.forget_from(known);
    }
    atoms.end_unit();
    result
}

fn compile_templates(
    atoms: &mut AtomTable,
    available_bytes: usize,
    cancellation: Cancellation,
    global_names: &GlobalNames,
    source: &str,
    unit: impl FnOnce(&mut Compiler<'_>) -> CResult<Box<CodeTemplate>>,
) -> Result<Templates, CompileError> {
    let atom_cap = atoms.bytes().saturating_add(available_bytes);
    let spare = SPARE_BUFFERS.take();
    let mut compiler = Compiler {
        atoms,
        global_names,
        atom_cap,
        out_of_memory: false,
        stack: cancellation.stack,
        cancellation,
        poll_countdown: POLL_INTERVAL,
        interrupted: None,
        templates: vec![None],
        fns: Vec::new(),
        spare: spare.functions,
        table_buffer: spare.table,
        lines: crate::positions::Lines::new(source, spare.lines),
        spare_bindings: spare.bindings,
        spare_decls: Vec::new(),
        no_name: Rc::from([]),
        leaves_buffers: false,
        with_scopes: Vec::new(),
        chain_exits: Vec::new(),
        pending_eval: None,
        with_count: 0,
        free_cache: NameCache::default(),
    };
    let script = match unit(&mut compiler) {
        Err(_) if compiler.interrupted.is_some() => {
            return Err(CompileError::Interrupted(
                compiler.interrupted.unwrap_or(InterruptReason::Terminated),
            ));
        }
        Ok(_) | Err(_) if compiler.out_of_memory || compiler.free_cache.out_of_memory => {
            return Err(CompileError::OutOfMemory);
        }
        Err(error) if error.is_out_of_memory() => return Err(CompileError::OutOfMemory),
        Ok(script) => script,
        Err(error) => return Err(CompileError::Source(error)),
    };
    compiler.templates[0] = Some(script);
    fn keep<T>(mut buffer: Vec<T>, most: usize) -> Vec<T> {
        buffer.clear();
        if buffer.capacity() > most {
            return Vec::new();
        }
        buffer
    }
    if compiler.leaves_buffers {
        SPARE_BUFFERS.set(SpareBuffers {
            functions: {
                compiler.spare.truncate(SPARE_FNS);
                compiler.spare.retain(|state| state.is_small());
                compiler.spare
            },
            lines: keep(compiler.lines.0, SPARE_ENTRIES),
            table: keep(compiler.table_buffer, SPARE_ENTRIES),
            bindings: keep(compiler.spare_bindings, SPARE_ENTRIES),
        });
    }
    compiler
        .templates
        .into_iter()
        .map(|template| {
            template.ok_or(CompileError::Source(SourceError {
                kind: SourceErrorKind::Syntax,
                message: "internal compiler error",
                line: 0,
                column: 0,
            }))
        })
        .collect()
}

const ORIGIN: Pos = Pos { offset: 0 };

impl Compiler<'_> {
    fn f(&mut self) -> &mut FnState {
        // A function state is always pushed before emission begins.
        self.fns.last_mut().expect("compiler function state")
    }

    /// The state of a new function, which takes the buffers of one that is compiled.
    fn new_fn(
        &mut self,
        captured: NameSet,
        base_level: u32,
        params: u16,
        is_strict: bool,
    ) -> Box<FnState> {
        let mut state = self.spare.pop().unwrap_or_default();
        // Every function frame has a `this` slot before its parameters. Callers check that
        // `params` leaves space for it before constructing this state.
        state.next_reg = params + 1;
        state.max_reg = params + 1;
        state.captured = captured;
        state.base_level = base_level;
        state.is_strict = is_strict;
        state
    }

    fn finish_fn(
        &mut self,
        param_count: u16,
        is_arrow: bool,
        is_generator: bool,
        is_async: bool,
    ) -> Box<CodeTemplate> {
        let mut state = self.fns.pop().expect("compiler function state");
        crate::bytecode::fuse_load_store(&mut state.instrs);
        if state.reads_own_arguments && state.arguments_reg.is_none() {
            // The object takes a register of its own above all others, since the prologue is
            // compiled before the read is seen.
            if let Some(size) = state.max_reg.checked_add(1) {
                state.arguments_reg = Some(state.max_reg);
                state.max_reg = size;
            }
        }
        let plain = state.eval_scopes.is_empty()
            && state.strict_ranges.is_empty()
            && state.switches.is_empty();
        let extra = (!plain).then(|| {
            Box::new(crate::bytecode::CodeExtra {
                eval_scopes: core::mem::take(&mut state.eval_scopes).into(),
                strict_ranges: core::mem::take(&mut state.strict_ranges).into(),
                switches: core::mem::take(&mut state.switches).into(),
            })
        });
        let positions =
            crate::positions::Positions::new(&state.notes, &self.lines, &mut self.table_buffer);
        // A long function keeps its buffer, so that its code is not in memory twice.
        let is_long = state.instrs.len() >= SPARE_INSTRS;
        let instrs = if is_long {
            core::mem::take(&mut state.instrs).into()
        } else {
            Box::from(state.instrs.as_slice())
        };
        let names = Box::from(state.names.as_slice());
        let children = Box::from(state.children.as_slice());
        let template = Box::new(CodeTemplate {
            instrs,
            constants: state.constants.drain(..).collect(),
            names,
            children,
            handlers: Box::from(state.handlers.as_slice()),
            frame_size: state.max_reg,
            param_count,
            arguments_reg: state.arguments_reg,
            rest_reg: state.rest_reg,
            home_reg: state.home_reg,
            new_target_reg: state.new_target_reg,
            templates: core::mem::take(&mut state.templates).into(),
            ic_count: state.ic_count,
            is_arrow,
            is_method: false,
            is_generator,
            is_async,
            is_strict: state.is_strict,
            unmapped_arguments: state.is_strict,
            is_class_constructor: false,
            is_derived: state.derived,
            needs_parent_env: state.needs_parent_env,
            reads_this: state.reads_this,
            length: 0,
            name: Rc::clone(&self.no_name),
            declared: (!state.globals.is_empty()).then(|| {
                Box::new(crate::bytecode::GlobalDeclarations {
                    globals: core::mem::take(&mut state.globals),
                    ..Default::default()
                })
            }),
            extra,
            source: None,
            positions,
        });
        if !is_long {
            if let Some(scope) = state.scopes.pop() {
                self.recycle(scope);
            }
            state.reset();
            self.spare.push(state);
        }
        template
    }

    /// Notes that the instructions from here on come from `pos`.
    fn note(&mut self, pos: Pos) {
        let state = self.f();
        let pc = state.instrs.len() as u32;
        if !crate::string::can_grow(&mut state.notes) {
            self.out_of_memory = true;
            return;
        }
        state.notes.push((pc, pos.offset));
    }

    /// Appends an instruction, and returns its index. If there is no memory for it, the next
    /// [`Self::poll`] or the end of the unit reports that.
    fn emit(&mut self, instr: Instr) -> usize {
        let instrs = &mut self.f().instrs;
        if !crate::string::can_grow(instrs) {
            let end = instrs.len();
            self.out_of_memory = true;
            return end;
        }
        instrs.push(instr);
        instrs.len() - 1
    }

    fn pc(&mut self) -> u32 {
        self.f().instrs.len() as u32
    }

    fn patch(&mut self, at: usize, target: u32) {
        let instr = match self.f().instrs.get(at).copied() {
            Some(Instr::Jump(_)) => {
                if (target as usize) <= at {
                    Instr::Loop(target)
                } else {
                    Instr::Jump(target)
                }
            }
            Some(Instr::JumpIfTrue(_)) => Instr::JumpIfTrue(target),
            Some(Instr::JumpIfFalse(_)) => Instr::JumpIfFalse(target),
            Some(Instr::JumpIfNotNullish(_)) => Instr::JumpIfNotNullish(target),
            Some(Instr::JumpIfNotUndefined(_)) => Instr::JumpIfNotUndefined(target),
            Some(Instr::JumpUnlessReturning(_)) => Instr::JumpUnlessReturning(target),
            Some(Instr::ForInNext { state, .. }) => Instr::ForInNext {
                state,
                exit: target,
            },
            Some(Instr::IteratorNext { iterator, .. }) => Instr::IteratorNext {
                iterator,
                exit: target,
            },
            Some(Instr::AsyncIteratorResult { .. }) => Instr::AsyncIteratorResult { exit: target },
            Some(Instr::AsyncIteratorReturn { iterator, .. }) => Instr::AsyncIteratorReturn {
                iterator,
                skip: target,
            },
            Some(Instr::DisposeStep { scope, .. }) => Instr::DisposeStep {
                scope,
                done: target,
            },
            Some(Instr::JumpUnlessCompare { op, reg, .. }) => {
                Instr::JumpUnlessCompare { op, reg, target }
            }
            Some(Instr::JumpUnlessCompareSmi { op, value, .. }) => {
                Instr::JumpUnlessCompareSmi { op, value, target }
            }
            _ => return,
        };
        if let Some(slot) = self.f().instrs.get_mut(at) {
            *slot = instr;
        }
    }

    fn temp(&mut self, pos: Pos) -> CResult<Reg> {
        self.temps(1, pos)
    }

    fn temps(&mut self, count: u16, pos: Pos) -> CResult<Reg> {
        let state = self.f();
        let start = state.next_reg;
        let end = start
            .checked_add(count)
            .filter(|&end| end < u16::MAX - 1)
            .ok_or_else(|| too_large(pos))?;
        state.next_reg = end;
        state.max_reg = state.max_reg.max(end);
        Ok(start)
    }

    fn release(&mut self, start: Reg) {
        self.f().next_reg = start;
    }

    /// Counts one compilation step and checks for cancellation every `POLL_INTERVAL` steps.
    fn poll(&mut self, pos: Pos) -> CResult<()> {
        if self.out_of_memory || self.free_cache.out_of_memory {
            return Err(SourceError::out_of_memory());
        }
        self.poll_countdown -= 1;
        if self.poll_countdown > 0 {
            return Ok(());
        }
        self.poll_countdown = POLL_INTERVAL;
        match self.cancellation.check() {
            None => Ok(()),
            Some(reason) => {
                self.interrupted = Some(reason);
                Err(SourceError::at(
                    SourceErrorKind::Unsupported,
                    "compilation interrupted",
                    pos.offset,
                ))
            }
        }
    }

    /// Interns `name` within this compilation's atom budget.
    fn intern(&mut self, name: &str, pos: Pos) -> CResult<Atom> {
        let available = self.atom_cap.saturating_sub(self.atoms.bytes());
        self.atoms
            .intern_within(JsStr::from_str_lossless(name), available)
            .map_err(|_| {
                self.out_of_memory = true;
                SourceError::at(SourceErrorKind::Unsupported, "out of memory", pos.offset)
            })
    }

    fn name_slot(&mut self, name: &str, pos: Pos) -> CResult<u16> {
        let atom = self.intern(name, pos)?;
        let state = self.f();
        if let Some(&index) = state.name_index.get(&atom) {
            return Ok(index);
        }
        let index = u16::try_from(state.names.len()).map_err(|_| too_large(pos))?;
        push(&mut state.names, atom)?;
        insert(&mut state.name_index, atom, index)?;
        Ok(index)
    }

    /// A fresh inline cache index. Past the last one, every further site gets `u16::MAX`, the one
    /// index no feedback entry has, so those sites run uncached rather than fail to compile.
    fn ic(&mut self, _pos: Pos) -> CResult<u16> {
        let state = self.f();
        let index = state.ic_count;
        if index < u16::MAX {
            state.ic_count = index + 1;
        }
        Ok(index)
    }

    fn number(&mut self, value: f64, pos: Pos) -> CResult<()> {
        if value.fract() == 0.0
            && value.abs() <= f64::from(i32::MAX)
            && !(value == 0.0 && value.is_sign_negative())
        {
            self.emit(Instr::LdaSmi(value as i32));
            return Ok(());
        }
        self.shared_constant(value.to_bits(), Constant::Number(value), pos)
    }

    /// Loads a constant that has no heap storage, which is added on first use. `bits` are those of
    /// its value.
    fn shared_constant(&mut self, bits: u64, constant: Constant, pos: Pos) -> CResult<()> {
        let state = self.f();
        let index = if let Some(&index) = state.number_constants.get(&bits) {
            index
        } else {
            let index = u32::try_from(state.constants.len()).map_err(|_| too_large(pos))?;
            push(&mut state.constants, constant)?;
            insert(&mut state.number_constants, bits, index)?;
            index
        };
        self.load_constant(index);
        Ok(())
    }

    fn string(&mut self, units: &Rc<[u16]>, pos: Pos) -> CResult<()> {
        let index = self.wide_string_constant(units, pos)?;
        self.load_constant(index);
        Ok(())
    }

    /// Loads constant `index` into the accumulator, with the wide form past `u16::MAX`.
    fn load_constant(&mut self, index: u32) {
        match u16::try_from(index) {
            Ok(index) => self.emit(Instr::LdaConst(index)),
            Err(_) => self.emit(Instr::LdaConstWide(index)),
        };
    }

    /// A regular expression literal: its pattern and flags are constants, and each evaluation
    /// makes a new RegExp object from them.
    fn regexp(&mut self, literal: &RegExpLiteral, pos: Pos) -> CResult<()> {
        let pattern = self.string_constant(&literal.pattern, pos)?;
        let flags = self.string_constant(&literal.flags, pos)?;
        self.emit(Instr::NewRegExp { pattern, flags });
        Ok(())
    }

    /// A BigInt literal. A small one is a constant. A larger one has a constant of its own, which
    /// `BigIntLiteral` turns from a string into the value.
    fn bigint(&mut self, digits: &str, pos: Pos) -> CResult<()> {
        if let Some(small) = digits.parse().ok().and_then(SmallBigInt::new) {
            let bits = Value::small_bigint(small).bits();
            return self.shared_constant(bits, Constant::BigInt(small), pos);
        }
        let units = crate::bigint::literal_units(digits);
        let constants = &mut self.f().constants;
        let index = u32::try_from(constants.len()).map_err(|_| too_large(pos))?;
        push(constants, Constant::String(JsStr::from_units(&units)))?;
        self.emit(Instr::BigIntLiteral(index));
        Ok(())
    }

    /// The constant index of a string, added on first use, for an instruction that holds a
    /// 16-bit index.
    fn string_constant(&mut self, units: &Rc<[u16]>, pos: Pos) -> CResult<u16> {
        let index = self.wide_string_constant(units, pos)?;
        u16::try_from(index).map_err(|_| too_large(pos))
    }

    /// The constant index of a string, added on first use.
    fn wide_string_constant(&mut self, units: &Rc<[u16]>, pos: Pos) -> CResult<u32> {
        let state = self.f();
        let index = if let Some(&index) = state.string_constants.get(units) {
            index
        } else {
            let index = u32::try_from(state.constants.len()).map_err(|_| too_large(pos))?;
            crate::string::room(units.len() * 2).ok_or_else(SourceError::out_of_memory)?;
            let constant = Constant::String(JsStr::from_units(units));
            push(&mut state.constants, constant)?;
            insert(&mut state.string_constants, Rc::clone(units), index)?;
            index
        };
        Ok(index)
    }

    // ------------------------------------------------------------------ scopes

    fn current_level(&self) -> u32 {
        self.fns
            .last()
            .map_or(0, |state| state.base_level + state.open_envs)
    }

    fn redeclaration(pos: Pos) -> SourceError {
        SourceError::at(
            SourceErrorKind::Syntax,
            "identifier has already been declared",
            pos.offset,
        )
    }

    /// Opens a scope declaring `bindings`, placing captured names in a new environment.
    fn open_scope(&mut self, mut bindings: Vec<Decl>, pos: Pos) -> CResult<()> {
        let reg_start = self.f().next_reg;
        let mut scope = Scope::new(reg_start);
        scope.bindings.own = core::mem::take(&mut self.spare_bindings);
        let level = self.current_level() + 1;
        let mut copies: Vec<(Source, u16)> = Vec::new();
        for decl in bindings.drain(..) {
            self.poll(decl.pos)?;
            if let Some(existing) = scope.find(&decl.name) {
                let var_like = |kind| {
                    matches!(
                        kind,
                        BindingKind::Var | BindingKind::Param | BindingKind::Callee
                    )
                };
                if var_like(existing.kind) && var_like(decl.kind) {
                    continue;
                }
                return Err(Self::redeclaration(decl.pos));
            }
            let captured = self.f().captures_all || self.f().captured.contains(&decl.name);
            let loc = match decl.source {
                Source::Global => Loc::Global,
                Source::Script(slot) => Loc::Script(slot),
                Source::Import(cell) => Loc::Import(cell),
                Source::Reg(reg) if !captured => Loc::Reg(reg),
                Source::Callee if !captured => Loc::Callee,
                source if captured => {
                    let slot = scope.env_size;
                    scope.env_size = slot.checked_add(1).ok_or_else(|| too_large(pos))?;
                    copies.push((source, slot));
                    if &*decl.name == THIS {
                        self.f().reads_this = true;
                    }
                    Loc::Env { level, slot }
                }
                _ => Loc::Reg(self.temp(pos)?),
            };
            scope.push(Binding {
                name: decl.name,
                loc,
                kind: decl.kind,
                // `u32::MAX` is past every reference offset, so all reads of the binding check it.
                decl_offset: if decl.unordered {
                    u32::MAX
                } else {
                    decl.initialized_at
                },
            })?;
        }
        if bindings.capacity() <= SPARE_ENTRIES {
            self.spare_decls = bindings;
        }
        if scope.env_size > 0 {
            self.emit(Instr::PushEnv(scope.env_size));
            self.f().open_envs += 1;
            scope.env_level = Some(level);
        }
        let lexical: Vec<Loc> = scope
            .bindings
            .iter()
            .filter(|b| {
                matches!(
                    b.kind,
                    BindingKind::Param | BindingKind::Let | BindingKind::Const
                )
            })
            .map(|b| b.loc)
            .collect();
        self.f().scopes.push(scope);
        for (source, slot) in copies {
            match source {
                Source::Reg(reg) => {
                    self.emit(Instr::Ldar(reg));
                    self.emit(Instr::StaEnv { depth: 0, slot });
                }
                Source::Callee => {
                    self.emit(Instr::LdaCallee);
                    self.emit(Instr::StaEnv { depth: 0, slot });
                }
                Source::Fresh | Source::Global | Source::Script(_) | Source::Import(_) => {}
            }
        }
        // Lexical bindings start in the temporal dead zone on every scope entry.
        self.reset_lexical_bindings(&lexical);
        Ok(())
    }

    /// Reinitializes a scope's let/const slots to the temporal dead zone. Also used
    /// between iterations of for-in/of lexical destructuring declarations.
    fn reset_lexical_bindings(&mut self, lexical: &[Loc]) {
        for &loc in lexical {
            match loc {
                Loc::Reg(reg) => {
                    self.emit(Instr::LdaHole);
                    self.emit(Instr::Star(reg));
                }
                Loc::Env { slot, .. } => {
                    self.emit(Instr::LdaHole);
                    self.emit(Instr::StaEnv { depth: 0, slot });
                }
                // The global declaration step creates script-scope slots in the dead zone.
                Loc::Global | Loc::Callee | Loc::Script(_) | Loc::Import(_) => {}
            }
        }
    }

    fn close_scope(&mut self) {
        let Some(scope) = self.f().scopes.pop() else {
            return;
        };
        if scope.env_level.is_some() {
            self.emit(Instr::PopEnv);
            self.f().open_envs -= 1;
        }
        self.release(scope.reg_start);
        self.recycle(scope);
    }

    /// Leaves the list of a closed scope to the next one.
    fn recycle(&mut self, scope: Scope) {
        let mut bindings = scope.bindings.own;
        if bindings.len() <= SCOPE_INDEX_THRESHOLD {
            bindings.clear();
            self.spare_bindings = bindings;
        }
    }

    fn resolve(&mut self, name: &str, pos: Pos) -> CResult<Resolved> {
        let current_level = self.current_level();
        let fn_count = self.fns.len();
        for (fn_index, state) in self.fns.iter().enumerate().rev() {
            let same_fn = fn_index + 1 == fn_count;
            for scope in state.scopes.iter().rev() {
                let Some(binding) = scope.find(name) else {
                    continue;
                };
                let lexical = matches!(
                    binding.kind,
                    BindingKind::Param | BindingKind::Let | BindingKind::Const
                );
                let check = lexical && !(same_fn && binding.decl_offset < pos.offset);
                let resolved = match binding.loc {
                    Loc::Reg(reg) if same_fn => Ok(Resolved::Reg(reg, check)),
                    Loc::Callee if same_fn => Ok(Resolved::Callee),
                    Loc::Env { level, slot } => Ok(Resolved::Env {
                        depth: u16::try_from(current_level - level).map_err(|_| too_large(pos))?,
                        slot,
                        check,
                    }),
                    Loc::Global => Ok(Resolved::Global),
                    Loc::Script(slot) => Ok(Resolved::Script { slot, check }),
                    Loc::Import(cell) => Ok(Resolved::Import(cell)),
                    _ => Err(SourceError::at(
                        SourceErrorKind::Syntax,
                        "internal compiler error: uncaptured outer binding",
                        pos.offset,
                    )),
                };
                if !same_fn && matches!(binding.loc, Loc::Env { .. }) {
                    // All intermediate closures must carry this environment:
                    // a grandchild may be created only after the middle
                    // closure returns to its caller. Do not mark sibling
                    // functions or unrelated locally captured bindings.
                    for enclosing_child in &mut self.fns[fn_index + 1..] {
                        enclosing_child.needs_parent_env = true;
                    }
                }
                if same_fn && name == THIS {
                    self.f().reads_this = true;
                }
                return resolved;
            }
        }
        // An earlier script's lexical binding may be in its dead zone still: its declaration
        // can throw, so it is checked on every access.
        Ok(match self.script_lexical(name) {
            Some(lexical) => Resolved::Script {
                slot: lexical.slot,
                check: true,
            },
            None => Resolved::Global,
        })
    }

    /// The script-scope binding of an earlier script that a free `name` refers to.
    fn script_lexical(&self, name: &str) -> Option<ScriptLexical> {
        if self.global_names.lexicals.is_empty() {
            return None;
        }
        let atom = self.atoms.lookup(&JsStr::from_str_lossless(name))?;
        self.global_names.lexicals.get(&atom).copied()
    }

    fn binding_kind(&self, name: &str) -> Option<BindingKind> {
        for state in self.fns.iter().rev() {
            for scope in state.scopes.iter().rev() {
                if let Some(binding) = scope.find(name) {
                    return Some(binding.kind);
                }
            }
        }
        self.script_lexical(name).map(|lexical| {
            if lexical.constant {
                BindingKind::Const
            } else {
                BindingKind::Let
            }
        })
    }

    /// Loads `name`. Inside a `with` statement, the object of each enclosing `with` that the name
    /// may come from is checked first, innermost first.
    fn load_name(&mut self, name: &str, pos: Pos) -> CResult<()> {
        self.load_name_with_receiver(name, pos, None)
    }

    /// Whether a reference to `name` may resolve to the object of an enclosing `with` statement.
    fn may_resolve_in_with(&self, name: &str) -> bool {
        !self.with_scopes_for(name).is_empty()
    }

    /// `load_name`, and with `receiver`, also stores the `this` value of a call through the
    /// reference there: the `with` object that provides the name, or undefined (ECMA-262
    /// 9.1.1.2.10 WithBaseObject).
    fn load_name_with_receiver(
        &mut self,
        name: &str,
        pos: Pos,
        receiver: Option<Reg>,
    ) -> CResult<()> {
        let scopes = self.with_scopes_for(name);
        if scopes.is_empty() {
            if let Some(receiver) = receiver {
                self.emit(Instr::LdaUndefined);
                self.emit(Instr::Star(receiver));
            }
            return self.load_name_static(name, pos);
        }
        let object = match receiver {
            Some(receiver) => receiver,
            None => self.temp(pos)?,
        };
        let mut hits = Vec::new();
        for scope in &scopes {
            self.load_binding_raw(scope, pos)?;
            self.emit(Instr::Star(object));
            let slot = self.name_slot(name, pos)?;
            self.emit(Instr::WithHas { object, name: slot });
            let miss = self.emit(Instr::JumpIfFalse(0));
            self.emit(Instr::WithGet { object, name: slot });
            if receiver.is_some() && scope.starts_with(EVAL_VARS_PREFIX) {
                // The object that holds a direct eval's `var`s stands for a declarative
                // environment, whose WithBaseObject is undefined.
                let value = self.temp(pos)?;
                self.emit(Instr::Star(value));
                self.emit(Instr::LdaUndefined);
                self.emit(Instr::Star(object));
                self.emit(Instr::Ldar(value));
                self.release(value);
            }
            hits.push(self.emit(Instr::Jump(0)));
            let next = self.pc();
            self.patch(miss, next);
        }
        if receiver.is_some() {
            self.emit(Instr::LdaUndefined);
            self.emit(Instr::Star(object));
        }
        self.load_name_static(name, pos)?;
        let end = self.pc();
        for hit in hits {
            self.patch(hit, end);
        }
        if receiver.is_none() {
            self.release(object);
        }
        Ok(())
    }

    /// Stores the accumulator into `name`, checking the objects of enclosing `with` statements
    /// first, as `load_name` does. The accumulator is preserved.
    fn store_name(&mut self, name: &str, pos: Pos, initialize: bool) -> CResult<()> {
        let scopes = self.with_scopes_for(name);
        if scopes.is_empty() {
            return self.store_name_static(name, pos, initialize);
        }
        let value = self.temp(pos)?;
        let object = self.temp(pos)?;
        self.emit(Instr::Star(value));
        let mut hits = Vec::new();
        for scope in &scopes {
            self.load_binding_raw(scope, pos)?;
            self.emit(Instr::Star(object));
            let slot = self.name_slot(name, pos)?;
            self.emit(Instr::WithHas { object, name: slot });
            let miss = self.emit(Instr::JumpIfFalse(0));
            self.emit(Instr::Ldar(value));
            let ic = self.ic(pos)?;
            self.emit(Instr::SetNamed {
                obj: object,
                name: slot,
                ic,
            });
            hits.push(self.emit(Instr::Jump(0)));
            let next = self.pc();
            self.patch(miss, next);
        }
        self.emit(Instr::Ldar(value));
        self.store_name_static(name, pos, initialize)?;
        let end = self.pc();
        for hit in hits {
            self.patch(hit, end);
        }
        self.release(value);
        Ok(())
    }

    /// Annex B.3.2: when a sloppy block function declaration is evaluated, its `var` binding
    /// takes the value of the block binding, which is in the accumulator. The store sees the
    /// body's scopes only, not the blocks (nor their `with` statements) around the declaration.
    /// Marks the sloppy-mode block functions of `body` that are also bound as `var`s and appends
    /// their names to `vars`; `blocked` says whether a name cannot be (Annex B.3.2).
    fn annex_b_vars(
        &mut self,
        body: &[Stmt],
        strict: bool,
        vars: &mut Vec<(Name, Pos)>,
        mut blocked: impl FnMut(&mut Self, &str, Pos) -> CResult<bool>,
    ) -> CResult<()> {
        if strict {
            return Ok(());
        }
        for function in annex_b_candidates(body) {
            let Some(name) = &function.name else { continue };
            let annex_b = !blocked(self, name, function.pos)?;
            function.annex_b.set(annex_b);
            if annex_b {
                vars.push((Rc::clone(name), function.pos));
            }
        }
        Ok(())
    }

    /// Stores the accumulator in the `var` binding of `name`, past any block, `catch` or `with`
    /// scope inside the variable environment that also binds it: the Annex B.3.2 copy of a block
    /// function, and the functions of non-strict eval code (ECMA-262 19.2.1.3 step 17).
    fn store_var_scoped(&mut self, name: &str, pos: Pos, initialize: bool) -> CResult<()> {
        let fn_index = self.fns.len() - 1;
        let keep = self.f().annex_b_scopes;
        // Eval code also skips the scopes of its caller inside the caller's variable environment.
        let outer = self.f().eval_var_scopes.map(|keep| (fn_index - 1, keep));
        let hidden = self.f().scopes.split_off(keep);
        let hidden_outer = outer.map(|(at, keep)| self.fns[at].scopes.split_off(keep));
        let with_keep = self
            .with_scopes
            .iter()
            .position(|scope| {
                (scope.fn_index == fn_index && scope.scope_index >= keep)
                    || outer
                        .is_some_and(|(at, keep)| scope.fn_index == at && scope.scope_index >= keep)
            })
            .unwrap_or(self.with_scopes.len());
        let hidden_with = self.with_scopes.split_off(with_keep);
        let result = self.store_name(name, pos, initialize);
        self.with_scopes.extend(hidden_with);
        if let (Some((at, _)), Some(scopes)) = (outer, hidden_outer) {
            self.fns[at].scopes.extend(scopes);
        }
        self.f().scopes.extend(hidden);
        result
    }

    /// The `with` statements whose objects a reference to `name` checks, innermost first. A
    /// binding declared inside a `with` shadows its object, so only the `with` statements outside
    /// the binding are checked.
    fn with_scopes_for(&self, name: &str) -> Vec<Name> {
        if name.starts_with('%') || self.with_scopes.is_empty() {
            return Vec::new();
        }
        let found = self.binding_location(name);
        self.with_scopes
            .iter()
            .rev()
            .filter(|scope| {
                found.is_none_or(|location| (scope.fn_index, scope.scope_index) > location)
            })
            .map(|scope| Rc::clone(&scope.name))
            .collect()
    }

    /// The function and scope index of the innermost declaration of `name`, if there is one.
    fn binding_location(&self, name: &str) -> Option<(usize, usize)> {
        for (fn_index, state) in self.fns.iter().enumerate().rev() {
            for (scope_index, scope) in state.scopes.iter().enumerate().rev() {
                if scope.find(name).is_some() {
                    return Some((fn_index, scope_index));
                }
            }
        }
        None
    }

    fn load_name_static(&mut self, name: &str, pos: Pos) -> CResult<()> {
        match self.resolve(name, pos)? {
            Resolved::Reg(reg, check) => {
                self.emit(Instr::Ldar(reg));
                if check {
                    let slot = self.name_slot(name, pos)?;
                    self.emit(Instr::ThrowIfHole(slot));
                }
            }
            Resolved::Env { depth, slot, check } => {
                self.emit(Instr::LdaEnv { depth, slot });
                if check {
                    let slot = self.name_slot(name, pos)?;
                    self.emit(Instr::ThrowIfHole(slot));
                }
            }
            Resolved::Callee => {
                self.emit(Instr::LdaCallee);
            }
            Resolved::Import(cell) => self.load_import(cell, pos)?,
            Resolved::Script { slot, check } => {
                self.emit(Instr::LdaScript { slot });
                if check {
                    let slot = self.name_slot(name, pos)?;
                    self.emit(Instr::ThrowIfHole(slot));
                }
            }
            Resolved::Global => match name {
                "undefined" => {
                    self.emit(Instr::LdaUndefined);
                }
                "NaN" => self.number(f64::NAN, pos)?,
                "Infinity" => self.number(f64::INFINITY, pos)?,
                _ => {
                    let slot = self.name_slot(name, pos)?;
                    let ic = self.ic(pos)?;
                    self.emit(Instr::LdaGlobal { name: slot, ic });
                }
            },
        }
        Ok(())
    }

    /// Stores the accumulator into `name`; the accumulator is preserved.
    fn store_name_static(&mut self, name: &str, pos: Pos, initialize: bool) -> CResult<()> {
        let kind = self.binding_kind(name);
        let resolved = self.resolve(name, pos)?;
        if !initialize {
            let check = match resolved {
                Resolved::Reg(_, check)
                | Resolved::Env { check, .. }
                | Resolved::Script { check, .. } => check,
                _ => false,
            };
            if check {
                let saved = self.temp(pos)?;
                self.emit(Instr::Star(saved));
                match resolved {
                    Resolved::Reg(reg, _) => self.emit(Instr::Ldar(reg)),
                    Resolved::Env { depth, slot, .. } => self.emit(Instr::LdaEnv { depth, slot }),
                    Resolved::Script { slot, .. } => self.emit(Instr::LdaScript { slot }),
                    _ => 0,
                };
                let slot = self.name_slot(name, pos)?;
                self.emit(Instr::ThrowIfHole(slot));
                self.emit(Instr::Ldar(saved));
                self.release(saved);
            }
            if kind == Some(BindingKind::Const) {
                let slot = self.name_slot(name, pos)?;
                self.emit(Instr::ThrowConstAssign(slot));
                return Ok(());
            }
            // A named function expression's own binding is immutable: a write throws in strict
            // code and is ignored otherwise (ECMA-262 9.1.1.1.5).
            if kind == Some(BindingKind::Callee) {
                if self.f().is_strict {
                    let slot = self.name_slot(name, pos)?;
                    self.emit(Instr::ThrowConstAssign(slot));
                }
                return Ok(());
            }
        }
        match resolved {
            Resolved::Reg(reg, _) => {
                self.emit(Instr::Star(reg));
            }
            Resolved::Env { depth, slot, .. } => {
                self.emit(Instr::StaEnv { depth, slot });
            }
            Resolved::Global => {
                let slot = self.name_slot(name, pos)?;
                let ic = self.ic(pos)?;
                self.emit(Instr::StaGlobal { name: slot, ic });
            }
            Resolved::Script { slot, .. } => {
                self.emit(Instr::StaScript { slot });
            }
            Resolved::Callee => {}
            // An imported binding is immutable; the write above has thrown already.
            Resolved::Import(_) => {
                let slot = self.name_slot(name, pos)?;
                self.emit(Instr::ThrowConstAssign(slot));
            }
        }
        Ok(())
    }
}
