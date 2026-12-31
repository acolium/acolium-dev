//! Statement and expression emission.

use std::rc::Rc;

/// The most elements an array literal stores in consecutive registers before `CreateArray`;
/// a longer one appends them one by one.
const LARGE_ARRAY_LITERAL: usize = 1024;
/// How many properties an object literal makes room for at once.
const MAX_LITERAL_ROOM: usize = 64;

use super::{
    ARGUMENTS, BindingKind, CResult, Compiler, Decl, Escape, FUNCTION, FinallyContext, HOME,
    INITIALIZER, JumpContext, Loc, LoopIterator, NEW_TARGET, Names, ORIGIN, Resolved, Source, THIS,
    WithScope, captured_names, collect_var_names, insert, needs_arguments_object,
    needs_implicit_bindings, push, too_large,
};
use crate::ast::{
    BinOp, Binding, ClassMember, ClassMemberKind, ClassNode, DeclKind, Declarator, Dispose, Expr,
    FieldKey, ForInStmt, ForInTarget, ForInit, FunctionNode, LogicOp, Name, Pattern, Pos,
    PrivateElementKind, PropKey, Stmt, SuperCall, SwitchCase, SwitchStmt, TaggedTemplate, TryStmt,
    UnaryOp, computed_field_name, private_element_name,
};
use crate::bytecode::{CodeTemplate, Compare, Handler, Instr, Reg, TemplateSite};
use crate::error::{SourceError, SourceErrorKind};
use crate::string::FastMap;
use crate::switch_table::{CaseKey, LEAST_CASES, SwitchTable};

/// The next tagged template site id. A site keeps its id for the life of the process, so its
/// template object is the same object on every evaluation.
static NEXT_TEMPLATE_ID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

/// Whether a statement binds a destructuring parameter, which the parser writes as `let pattern =
/// %pN`. A user's own declaration can not use a hidden `%pN` name.
fn is_parameter_binding(stmt: &Stmt) -> bool {
    let Stmt::Decl(DeclKind::Let, declarators) = stmt else {
        return false;
    };
    matches!(
        declarators.as_slice(),
        [Declarator {
            target: Binding::Pattern(_),
            init: Some(Expr::Ident(name, _)),
            ..
        }] if name.starts_with("%p")
    )
}

/// How many statements at the start of a function's body bind its destructured parameters.
pub(super) fn parameter_binding_count(function: &FunctionNode) -> usize {
    let body = function.body.borrow();
    body.iter()
        .take_while(|stmt| is_parameter_binding(stmt))
        .count()
}

/// The parameter whose hidden `%pN` name a destructuring parameter binding reads: N, which is
/// the number of parameters for the rest parameter.
fn parameter_binding_index(stmt: &Stmt) -> Option<usize> {
    let Stmt::Decl(_, declarators) = stmt else {
        return None;
    };
    match declarators.as_slice() {
        [
            Declarator {
                init: Some(Expr::Ident(name, _)),
                ..
            },
        ] => name.strip_prefix("%p")?.parse().ok(),
        _ => None,
    }
}

/// The names that a function's destructured parameters bind, in source order.
pub(super) fn parameter_pattern_names(function: &FunctionNode) -> Vec<(Name, Pos)> {
    let mut names = Vec::new();
    for stmt in &function.body.borrow()[..parameter_binding_count(function)] {
        if let Stmt::Decl(_, declarators) = stmt {
            for declarator in declarators {
                declarator.bound_names(&mut names);
            }
        }
    }
    names
}

/// Whether a function has parameter expressions, defaults or destructured parameters, and so
/// its body declarations get an environment of their own (ECMA-262 10.2.11 step 28).
pub(super) fn has_separate_body_scope(function: &FunctionNode) -> bool {
    function.defaults.iter().any(Option::is_some)
        || function
            .body
            .borrow()
            .first()
            .is_some_and(is_parameter_binding)
}

/// The callee of an `import(...)` call in the syntax tree. It is not an identifier, so no source
/// name can clash.
pub(crate) const IMPORT: &str = "%import";

fn next_template_id() -> u32 {
    NEXT_TEMPLATE_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// The binding of the destructured parameter at `index`.
fn pattern_at<'a>(patterns: &[Option<&'a Stmt>], index: usize) -> Option<&'a Stmt> {
    patterns.get(index).copied().flatten()
}

/// The names of a parameter list so far. Most lists are short, and need no table.
#[derive(Default)]
struct SeenNames<'a> {
    first: [Option<&'a str>; 8],
    rest: std::collections::HashSet<&'a str, super::BuildHasherDefault<super::FastHasher>>,
}

impl<'a> SeenNames<'a> {
    /// The result is `false` if the name was there.
    fn insert(&mut self, name: &'a str) -> bool {
        for place in &mut self.first {
            match place {
                Some(seen) if *seen == name => return false,
                Some(_) => {}
                None => {
                    *place = Some(name);
                    return true;
                }
            }
        }
        self.rest.insert(name)
    }
}

/// The name that `key` is, unless it can be an array index.
fn plain_name(key: &PropKey) -> Option<&str> {
    match key {
        PropKey::Named(name) if !starts_with_digit(name) => Some(name),
        _ => None,
    }
}

/// Whether `name` can be an array index, by its start.
fn starts_with_digit(name: &str) -> bool {
    name.starts_with(|first: char| first.is_ascii_digit())
}

fn syntax(message: &'static str, pos: Pos) -> SourceError {
    SourceError::at(SourceErrorKind::Syntax, message, pos.offset)
}

impl Compiler<'_> {
    /// Calls the function that defines the fields of the class on `this`, if the class has one.
    fn call_initializer(&mut self, pos: Pos) -> CResult<()> {
        let callee = self.temp(pos)?;
        self.load_name(INITIALIZER, pos)?;
        self.emit(Instr::Star(callee));
        // It is undefined or a function.
        let none = self.emit(Instr::JumpIfFalse(0));
        let window = self.temp(pos)?;
        self.load_name(THIS, pos)?;
        self.emit(Instr::Star(window));
        self.emit(Instr::Call {
            callee,
            args: window,
            argc: 0,
        });
        let end = self.pc();
        self.patch(none, end);
        self.release(callee);
        Ok(())
    }

    pub(super) fn script(
        &mut self,
        body: &[Stmt],
        kind: super::ScriptKind,
    ) -> CResult<Box<CodeTemplate>> {
        let captured = captured_names(&mut self.free_cache, body, &[]);
        let strict = kind == super::ScriptKind::StrictScript || super::has_use_strict(body);
        let mut state = self.new_fn(captured, 0, 0, strict);
        state.captures_all = super::body_may_call_eval(&mut self.free_cache, body);
        self.fns.push(state);
        // Strict eval code declares its `var`s and functions in an environment of its own.
        let local = strict && kind == super::ScriptKind::Eval;
        let mut decls = vec![Decl::new(
            super::implicit(THIS),
            BindingKind::Var,
            ORIGIN,
            Source::Reg(0),
        )];
        // Function names come first: they are checked and created before the other `var`
        // names (ECMA-262 16.1.7 steps 8-17).
        let mut vars = Vec::new();
        for stmt in body {
            if let Stmt::Function(function) = stmt {
                if let Some(name) = &function.name {
                    push(&mut vars, (Rc::clone(name), function.pos))?;
                }
            }
        }
        let function_names = vars.len();
        collect_var_names(body, &mut vars);
        self.annex_b_vars(body, strict, &mut vars, |compiler, name, pos| {
            let atom = compiler.intern(name, pos)?;
            Ok(compiler.global_names.lexicals.contains_key(&atom))
        })?;
        let mut seen_globals = FastMap::default();
        let mut global_functions = 0;
        for (index, (name, pos)) in vars.into_iter().enumerate() {
            self.poll(pos)?;
            let atom = self.intern(&name, pos)?;
            if insert(&mut seen_globals, atom, ())?.is_some() {
                continue;
            }
            let source = if local {
                Source::Fresh
            } else {
                push(&mut self.f().globals, atom)?;
                if index < function_names {
                    global_functions += 1;
                }
                Source::Global
            };
            push(&mut decls, Decl::new(name, BindingKind::Var, pos, source))?;
        }
        let lexical_start = decls.len();
        Self::lexical_decls(body, &mut decls, false)?;
        // A lexical declaration of a non-configurable global property such as `undefined` is
        // not an early error: GlobalDeclarationInstantiation throws it when the script runs
        // (ECMA-262 16.1.7 step 3.d), which `declare_globals` does.
        // A `var` may not share a name with a script-scope binding, and a script's lexical
        // declaration may not redeclare a script-scope binding or a script's `var`
        // (ECMA-262 16.1.7 steps 3-4, 19.2.1.3 step 3.a).
        let names = self.global_names;
        if !local && !names.lexicals.is_empty() {
            for decl in &decls[1..lexical_start] {
                let atom = self.intern(&decl.name, decl.pos)?;
                if names.lexicals.contains_key(&atom) {
                    return Err(Self::redeclaration(decl.pos));
                }
            }
        }
        // A script's own lexical declarations become script-scope bindings; eval code keeps
        // its own.
        let mut script_lexicals = Vec::new();
        if kind != super::ScriptKind::Eval {
            let base = names.lexicals.len();
            for decl in &mut decls[lexical_start..] {
                let atom = self.intern(&decl.name, decl.pos)?;
                // A global `var` conflicts only when its property is not configurable, which the
                // runtime checks (ECMA-262 16.1.7 GlobalDeclarationInstantiation step 3.b).
                if names.lexicals.contains_key(&atom) {
                    return Err(Self::redeclaration(decl.pos));
                }
                let slot = u32::try_from(base + script_lexicals.len())
                    .map_err(|_| syntax("too many script bindings", decl.pos))?;
                decl.source = Source::Script(slot);
                script_lexicals.push((atom, decl.kind == BindingKind::Const));
            }
        }
        self.open_scope(decls, ORIGIN)?;
        if local {
            self.f().var_scope = Some((self.fns.len() - 1, 0));
        }
        let completion = self.temp(ORIGIN)?;
        self.f().completion = Some(completion);
        self.emit(Instr::LdaUndefined);
        self.emit(Instr::Star(completion));
        self.f().annex_b_scopes = self.f().scopes.len();
        self.hoist_functions(body)?;
        for stmt in body {
            self.stmt(stmt)?;
        }
        self.emit(Instr::Ldar(completion));
        self.emit(Instr::Return);
        let mut template = self.finish_fn(0, false, false, false);
        if !script_lexicals.is_empty() {
            template.declared.get_or_insert_default().lexicals = script_lexicals;
        }
        if let Some(declared) = &mut template.declared {
            declared.functions = global_functions;
        }
        Ok(template)
    }

    /// Compiles the code of a direct eval. The caller's bindings become the scopes of one
    /// function around it, and its closure starts in the caller's environment (ECMA-262
    /// 19.2.1.1 PerformEval, 19.2.1.3 EvalDeclarationInstantiation).
    pub(super) fn direct_eval_code(
        &mut self,
        body: &[Stmt],
        scope: &super::EvalScope,
    ) -> CResult<Box<CodeTemplate>> {
        let mut outer = self.new_fn(super::NameSet::default(), 0, 0, scope.strict);
        outer
            .scopes
            .extend(scope.scopes.iter().map(super::Scope::shared));
        self.fns.push(outer);
        for (name, at) in &scope.with_scopes {
            self.with_scopes.push(WithScope {
                name: Rc::clone(name),
                fn_index: 0,
                scope_index: *at,
            });
        }
        self.with_count = scope.hidden_names;
        let strict = scope.strict || super::has_use_strict(body);
        let captured = captured_names(&mut self.free_cache, body, &[]);
        let mut state = self.new_fn(captured, scope.level, 0, strict);
        state.captures_all = super::body_may_call_eval(&mut self.free_cache, body);
        state.needs_parent_env = true;
        self.fns.push(state);
        // Function names come first, as in a script.
        let mut vars = Vec::new();
        for stmt in body {
            if let Stmt::Function(function) = stmt {
                if let Some(name) = &function.name {
                    push(&mut vars, (Rc::clone(name), function.pos))?;
                }
            }
        }
        let function_names = vars.len();
        collect_var_names(body, &mut vars);
        // A block function is a `var` only where one could be declared (Annex B.3.2.3).
        self.annex_b_vars(body, strict, &mut vars, |compiler, name, pos| {
            let lexical = scope.blocks_var(name);
            let parameter = scope.in_parameters.is_some_and(|arrow| {
                (!arrow && name == "arguments")
                    || scope.var_scope.is_some_and(|at| {
                        scope.scopes[at].bindings.iter().any(|binding| {
                            &*binding.name == name
                                && matches!(binding.kind, BindingKind::Var | BindingKind::Param)
                        })
                    })
            });
            let global = scope.var_scope.is_none() && {
                let atom = compiler.intern(name, pos)?;
                compiler.global_names.lexicals.contains_key(&atom)
            };
            Ok(lexical || parameter || global)
        })?;
        let mut seen = super::NameSet::default();
        let mut decls = Vec::new();
        let mut eval_vars = Vec::new();
        let mut global_functions = 0;
        for (index, (name, pos)) in vars.into_iter().enumerate() {
            self.poll(pos)?;
            if !seen.insert(Rc::clone(&name)) {
                continue;
            }
            // Eval code in a function's parameters may not redeclare a parameter, nor, in a
            // non-arrow function, `arguments` (ECMA-262 19.2.1.3 step 3).
            if let (Some(arrow), false) = (scope.in_parameters, strict) {
                let parameter = scope.var_scope.is_some_and(|at| {
                    scope.scopes[at].bindings.iter().any(|binding| {
                        binding.name == name
                            && matches!(binding.kind, BindingKind::Var | BindingKind::Param)
                    })
                });
                if parameter || (!arrow && &*name == "arguments") {
                    return Err(Self::redeclaration(pos));
                }
            }
            if strict {
                // Strict eval code has a variable environment of its own.
                decls.push(Decl::new(name, BindingKind::Var, pos, Source::Fresh));
                continue;
            }
            // A `var` may not hoist past a lexical declaration of its name (step 3).
            if scope.blocks_var(&name) {
                return Err(Self::redeclaration(pos));
            }
            match scope.var_scope {
                None => {
                    let atom = self.intern(&name, pos)?;
                    if self.global_names.lexicals.contains_key(&atom) {
                        return Err(Self::redeclaration(pos));
                    }
                    self.f().globals.push(atom);
                    if index < function_names {
                        global_functions += 1;
                    }
                    // A name a caller's `catch` parameter binds stays that binding for the eval
                    // code, so its global `var` is reached by name only.
                    let caught = scope
                        .scopes
                        .iter()
                        .filter(|scope| scope.catch_clause)
                        .flat_map(|scope| scope.bindings.iter())
                        .any(|binding| binding.name == name);
                    if !caught {
                        decls.push(Decl::new(name, BindingKind::Var, pos, Source::Global));
                    }
                }
                Some(var_scope) => {
                    // A name the variable environment declares already keeps its binding.
                    let declared = scope.scopes[var_scope].bindings.iter().any(|binding| {
                        binding.name == name
                            && matches!(binding.kind, BindingKind::Var | BindingKind::Param)
                    });
                    if !declared {
                        eval_vars.push((name, pos));
                    }
                }
            }
        }
        Self::lexical_decls(body, &mut decls, false)?;
        self.open_scope(decls, ORIGIN)?;
        let fn_index = self.fns.len() - 1;
        if strict {
            self.f().var_scope = Some((fn_index, 0));
        } else {
            self.f().var_scope = scope.var_scope.map(|at| (0, at));
            self.f().eval_vars = scope.eval_vars.clone();
            // The variable environment, and the scope of its eval `var` holder after it.
            let holder = scope.eval_vars.as_ref().and_then(|holder| {
                scope
                    .scopes
                    .iter()
                    .position(|scope| scope.bindings.iter().any(|binding| binding.name == *holder))
            });
            let keep = scope
                .var_scope
                .map_or(0, |at| (at + 1).max(holder.map_or(0, |at| at + 1)));
            self.f().eval_var_scopes = Some(keep);
        }
        if !eval_vars.is_empty() {
            let Some(holder) = scope.eval_vars.clone() else {
                return Err(SourceError::at(
                    SourceErrorKind::Unsupported,
                    "eval code cannot declare a var here",
                    0,
                ));
            };
            let object = self.temp(ORIGIN)?;
            self.load_binding_raw(&holder, ORIGIN)?;
            self.emit(Instr::Star(object));
            for (name, pos) in &eval_vars {
                let slot = self.name_slot(name, *pos)?;
                self.emit(Instr::DeclareEvalVar { object, name: slot });
            }
            self.release(object);
        }
        let completion = self.temp(ORIGIN)?;
        self.f().completion = Some(completion);
        self.emit(Instr::LdaUndefined);
        self.emit(Instr::Star(completion));
        self.f().annex_b_scopes = self.f().scopes.len();
        self.hoist_functions_with(body, true)?;
        for stmt in body {
            self.stmt(stmt)?;
        }
        self.emit(Instr::Ldar(completion));
        self.emit(Instr::Return);
        let mut template = self.finish_fn(0, false, false, false);
        if let Some(declared) = &mut template.declared {
            declared.functions = global_functions;
        }
        self.fns.pop();
        Ok(template)
    }

    /// Sets the script's completion value to undefined, when the script tracks one.
    fn reset_completion(&mut self) {
        if let Some(completion) = self.f().completion {
            self.emit(Instr::LdaUndefined);
            self.emit(Instr::Star(completion));
        }
    }

    /// Adds a block's `let` and `const` bindings and, when `functions` is set, its function
    /// declarations (script-level functions are global properties instead).
    pub(super) fn lexical_decls(
        stmts: &[Stmt],
        decls: &mut Vec<Decl>,
        functions: bool,
    ) -> CResult<()> {
        let mut add = |decl| push(decls, decl);
        for stmt in stmts {
            match stmt {
                Stmt::Decl(kind @ (DeclKind::Let | DeclKind::Const), declarators) => {
                    let kind = if *kind == DeclKind::Let {
                        BindingKind::Let
                    } else {
                        BindingKind::Const
                    };
                    for declarator in declarators {
                        let mut names = Vec::new();
                        declarator.bound_names(&mut names);
                        for (name, pos) in names {
                            let mut decl = Decl::new(name, kind, pos, Source::Fresh);
                            decl.initialized_at = declarator.end;
                            add(decl)?;
                        }
                    }
                }
                Stmt::Function(function) if functions => {
                    if let Some(name) = &function.name {
                        let source = Source::Fresh;
                        add(Decl::new(
                            Rc::clone(name),
                            BindingKind::Var,
                            function.pos,
                            source,
                        ))?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Creates closures for a block's function declarations before its statements run.
    pub(super) fn hoist_functions(&mut self, stmts: &[Stmt]) -> CResult<()> {
        self.hoist_functions_with(stmts, false)
    }

    /// Creates the functions that `stmts` declare. With `var_scoped`, for the top level of eval
    /// code, each is stored past the caller's scopes inside its variable environment.
    fn hoist_functions_with(&mut self, stmts: &[Stmt], var_scoped: bool) -> CResult<()> {
        for stmt in stmts {
            if let Stmt::Function(function) = stmt {
                if function.name.as_deref() == Some(crate::ast::DEFAULT_EXPORT) {
                    // An anonymous default export is named `default` (ECMA-262 15.2.4).
                    let units: Rc<[u16]> = super::units("default");
                    self.function_closure_named(function, false, false, Some(units))?;
                } else {
                    self.closure(function)?;
                }
                if let Some(name) = &function.name {
                    if var_scoped {
                        self.store_var_scoped(name, function.pos, true)?;
                    } else {
                        self.store_name(name, function.pos, true)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn closure(&mut self, function: &Rc<FunctionNode>) -> CResult<()> {
        self.function_closure(function, false, false)
    }

    /// Emits the closure of `function`. A class constructor's template is marked, so that calling
    /// it without `new` throws, and a derived one is marked so that `super(...)` binds its `this`.
    fn function_closure(
        &mut self,
        function: &Rc<FunctionNode>,
        is_class_constructor: bool,
        derived: bool,
    ) -> CResult<()> {
        self.function_closure_named(function, is_class_constructor, derived, None)
    }

    /// The code of a function that nothing but the global environment is around.
    pub(super) fn global_function(
        &mut self,
        function: &FunctionNode,
        name: &str,
    ) -> CResult<Box<CodeTemplate>> {
        let outer = self.new_fn(super::NameSet::default(), 0, 0, false);
        self.fns.push(outer);
        // The function takes the place that is kept for the code of the unit.
        self.templates.clear();
        let index = self.function_template(function, false, None)?;
        self.fns.pop();
        let template = self.templates.get_mut(index).and_then(Option::take);
        let mut template = template.ok_or_else(|| syntax("internal compiler error", ORIGIN))?;
        template.name = super::units(name);
        Ok(template)
    }

    /// Emits the closure of `function`, whose `name` is `name` when it is given.
    fn function_closure_named(
        &mut self,
        function: &Rc<FunctionNode>,
        is_class_constructor: bool,
        derived: bool,
        name: Option<Rc<[u16]>>,
    ) -> CResult<()> {
        let template = self.function_template(function, derived, name.as_ref())?;
        if let Some(Some(code)) = self.templates.get_mut(template) {
            code.is_class_constructor = is_class_constructor;
            if let Some(name) = name {
                code.name = name;
            }
        }
        let state = self.f();
        let child = u16::try_from(state.children.len()).map_err(|_| too_large(function.pos))?;
        push(&mut state.children, template)?;
        self.emit(Instr::Closure(child));
        Ok(())
    }

    /// A class: its private names and initializers in a scope of their own, then the constructor,
    /// then each method and accessor on the prototype (or on the constructor itself when static),
    /// then the static initializer, which runs last. Class code is strict. The value is the
    /// constructor.
    fn class(&mut self, class: &ClassNode) -> CResult<()> {
        self.class_named(class, None)
    }

    /// Notes a read of `object.arguments` where `object` is named like the function being
    /// compiled.
    fn note_own_arguments(&mut self, object: &Expr) {
        let name = match object {
            Expr::Ident(name, _) => name,
            Expr::Member(member) => &member.1,
            _ => return,
        };
        let state = self.f();
        if state.own_name.as_ref().is_some_and(|own| own.is(name)) {
            state.reads_own_arguments = true;
        }
    }

    /// Ends the strict code that started at `start` and restores the strictness around it. In
    /// sloppy code the range is recorded, since the instructions there must fail as strict code.
    fn leave_strict_code(&mut self, start: u32, outer: bool) {
        let end = self.pc();
        let state = self.f();
        state.is_strict = outer;
        if !outer {
            state.strict_ranges.push((start, end));
        }
    }

    /// A class whose name, when it has none of its own, is `name`: an anonymous class takes the
    /// name of the binding it initializes.
    fn class_named(&mut self, class: &ClassNode, name: Option<Rc<[u16]>>) -> CResult<()> {
        let constructor_function = class
            .members
            .iter()
            .find_map(|member| match (member.kind, &member.value) {
                (ClassMemberKind::Constructor, Expr::Function(function)) => {
                    Some(Rc::clone(function))
                }
                _ => None,
            })
            .ok_or_else(|| syntax("class without a constructor", ORIGIN))?;
        let mark = self.f().next_reg;
        let outer_strict = std::mem::replace(&mut self.f().is_strict, true);
        let strict_start = self.pc();
        let decorated = class.is_decorated();
        // Class decorators are evaluated first, outside the class scope, in source order.
        let class_decorators = if class.decorators.is_empty() {
            None
        } else {
            let count = u16::try_from(class.decorators.len() * 2).map_err(|_| too_large(ORIGIN))?;
            let start = self.temps(count, ORIGIN)?;
            for (index, decorator) in class.decorators.iter().enumerate() {
                let at = start + (index * 2) as u16;
                self.decorator(decorator, at, at + 1)?;
            }
            Some((start, count))
        };
        let class_name: Rc<[u16]> = match (&class.name, &name) {
            (Some(own), _) => super::units(own),
            (None, Some(given)) => Rc::clone(given),
            (None, None) => Rc::from(Vec::new()),
        };
        // A private name's kind bits. A getter and a setter of one placement may share a name.
        const FIELD: u8 = 1;
        const METHOD: u8 = 2;
        const GETTER: u8 = 4;
        const SETTER: u8 = 8;
        let mut private_names: Vec<(Name, bool, u8)> = Vec::new();
        // Private-name lookup is linear for small classes, indexed for large ones.
        // A large generated class must not make compilation quadratic in its field count.
        let mut private_name_index: Option<FastMap<Name, usize>> = None;
        let mut decls = vec![Decl::new(
            Rc::from(INITIALIZER),
            BindingKind::Var,
            ORIGIN,
            Source::Fresh,
        )];
        if let Some(name) = &class.name {
            // The heritage and computed keys run before the name is bound, so every read of it
            // in this function checks the dead zone (ECMA-262 15.7.14 steps 6 and 27).
            let mut decl = Decl::new(Rc::clone(name), BindingKind::Const, ORIGIN, Source::Fresh);
            decl.initialized_at = u32::MAX;
            decls.push(decl);
        }
        let mut computed_fields = 0;
        for member in &class.members {
            match &member.key {
                PropKey::Private(name) => {
                    let bit = if member.kind == ClassMemberKind::Field {
                        FIELD
                    } else {
                        match PrivateElementKind::of(&member.value) {
                            PrivateElementKind::Method => METHOD,
                            PrivateElementKind::Getter => GETTER,
                            PrivateElementKind::Setter => SETTER,
                        }
                    };
                    let existing = match &private_name_index {
                        Some(index) => index.get(name).copied(),
                        None => private_names.iter().position(|(seen, _, _)| seen == name),
                    };
                    match existing {
                        None => {
                            if let Some(index) = &mut private_name_index {
                                insert(index, Rc::clone(name), private_names.len())?;
                            } else if private_names.len() == 8 {
                                let mut index = FastMap::default();
                                for (position, (seen, _, _)) in private_names.iter().enumerate() {
                                    index.insert(Rc::clone(seen), position);
                                }
                                index.insert(Rc::clone(name), private_names.len());
                                private_name_index = Some(index);
                            }
                            push(&mut private_names, (Rc::clone(name), member.is_static, bit))?;
                            push(
                                &mut decls,
                                Decl::new(
                                    Rc::clone(name),
                                    BindingKind::Const,
                                    ORIGIN,
                                    Source::Fresh,
                                ),
                            )?;
                        }
                        Some(index) => {
                            let entry = &mut private_names[index];
                            let halves = (entry.2 == GETTER && bit == SETTER)
                                || (entry.2 == SETTER && bit == GETTER);
                            if !halves || entry.1 != member.is_static {
                                return Err(syntax("identifier has already been declared", ORIGIN));
                            }
                            entry.2 |= bit;
                        }
                    }
                    if bit != FIELD && !member.is_static {
                        let kind = PrivateElementKind::of(&member.value);
                        push(
                            &mut decls,
                            Decl::new(
                                private_element_name(kind, name),
                                BindingKind::Const,
                                ORIGIN,
                                Source::Fresh,
                            ),
                        )?;
                    }
                }
                PropKey::Computed(_) if member.kind == ClassMemberKind::Field => {
                    push(
                        &mut decls,
                        Decl::new(
                            computed_field_name(computed_fields),
                            BindingKind::Var,
                            ORIGIN,
                            Source::Fresh,
                        ),
                    )?;
                    computed_fields += 1;
                }
                PropKey::Computed(_) if member.kind == ClassMemberKind::ComputedKey => {
                    if let Expr::Ident(hidden, _) = &member.value {
                        push(
                            &mut decls,
                            Decl::new(Rc::clone(hidden), BindingKind::Var, ORIGIN, Source::Fresh),
                        )?;
                    }
                }
                _ => {}
            }
        }
        if decorated {
            for binding in [
                crate::ast::DECORATED_INSTANCE_EXTRA,
                crate::ast::DECORATED_STATIC_EXTRA,
            ] {
                push(
                    &mut decls,
                    Decl::new(Rc::from(binding), BindingKind::Var, ORIGIN, Source::Fresh),
                )?;
            }
            for member in &class.members {
                if let (ClassMemberKind::Field, Expr::Ident(record, _)) =
                    (member.kind, &member.value)
                {
                    push(
                        &mut decls,
                        Decl::new(Rc::clone(record), BindingKind::Var, ORIGIN, Source::Fresh),
                    )?;
                }
            }
        }
        self.open_scope(decls, ORIGIN)?;
        for (name, _, _) in &private_names {
            self.emit(Instr::NewPrivateName);
            self.store_name(name, ORIGIN, true)?;
        }
        let constructor = self.temp(ORIGIN)?;
        let prototype = self.temp(ORIGIN)?;
        let parent = self.temp(ORIGIN)?;
        let derived = class.heritage.is_some();
        if let Some(heritage) = &class.heritage {
            self.expr(heritage)?;
            self.emit(Instr::Star(parent));
        }
        self.function_closure_named(&constructor_function, true, derived, name)?;
        self.emit(Instr::Star(constructor));
        let prototype_units: Rc<[u16]> = super::units("prototype");
        let constant = self.string_constant(&prototype_units, ORIGIN)?;
        self.emit(Instr::LdaConst(constant));
        self.emit(Instr::GetKeyed(constructor));
        self.emit(Instr::Star(prototype));
        if derived {
            self.emit(Instr::SetupDerived {
                constructor,
                prototype,
                parent,
            });
        }
        // `super.name` in the constructor searches from the prototype, as it does in methods.
        self.emit(Instr::SetHome {
            func: constructor,
            home: prototype,
        });
        let static_initializer = self.temp(ORIGIN)?;
        self.emit(Instr::LdaUndefined);
        self.emit(Instr::Star(static_initializer));
        if decorated {
            self.decorated_class_body(
                class,
                constructor,
                prototype,
                static_initializer,
                class_decorators,
                class_name,
            )?;
            self.close_scope();
            self.leave_strict_code(strict_start, outer_strict);
            self.release(mark);
            return Ok(());
        }
        let mut computed_index = 0;
        for member in &class.members {
            match member.kind {
                ClassMemberKind::Constructor => continue,
                ClassMemberKind::Initializer if member.is_static => {
                    // Runs after the class name is bound, once every method is defined.
                    self.expr(&member.value)?;
                    self.emit(Instr::Star(static_initializer));
                    self.emit(Instr::SetHome {
                        func: static_initializer,
                        home: constructor,
                    });
                    continue;
                }
                ClassMemberKind::Initializer => {
                    let initializer = self.temp(ORIGIN)?;
                    self.expr(&member.value)?;
                    self.emit(Instr::Star(initializer));
                    self.emit(Instr::SetHome {
                        func: initializer,
                        home: prototype,
                    });
                    self.emit(Instr::Ldar(initializer));
                    self.store_name(INITIALIZER, ORIGIN, true)?;
                    self.release(initializer);
                    continue;
                }
                ClassMemberKind::Field => {
                    if let PropKey::Computed(key) = &member.key {
                        self.expr(key)?;
                        self.emit(Instr::ToPropertyKey);
                        self.store_name(&computed_field_name(computed_index), ORIGIN, true)?;
                        computed_index += 1;
                    }
                    continue;
                }
                ClassMemberKind::ComputedKey => {
                    if let (PropKey::Computed(key), Expr::Ident(hidden, _)) =
                        (&member.key, &member.value)
                    {
                        self.expr(key)?;
                        self.emit(Instr::ToPropertyKey);
                        self.store_name(hidden, ORIGIN, true)?;
                    }
                    continue;
                }
                ClassMemberKind::StaticBlock | ClassMemberKind::AutoAccessor => {
                    return Err(syntax("a class member that the parser expands", ORIGIN));
                }
                ClassMemberKind::Method | ClassMemberKind::Accessor
                    if matches!(member.key, PropKey::Private(_)) =>
                {
                    self.private_element(member, constructor, prototype)?;
                    continue;
                }
                ClassMemberKind::Method | ClassMemberKind::Accessor => {}
            }
            let target = if member.is_static {
                constructor
            } else {
                prototype
            };
            if let (ClassMemberKind::Method, Some(name)) = (member.kind, plain_name(&member.key)) {
                self.expr(&member.value)?;
                let method = self.temp(ORIGIN)?;
                self.emit(Instr::Star(method));
                self.emit(Instr::SetHome {
                    func: method,
                    home: target,
                });
                self.emit(Instr::Ldar(method));
                let name = self.name_slot(name, ORIGIN)?;
                self.emit(Instr::DefineNamedMethod { obj: target, name });
                self.release(method);
                continue;
            }
            let key_reg = self.temp(ORIGIN)?;
            match &member.key {
                PropKey::Named(name) => {
                    let units = super::units(name);
                    let constant = self.string_constant(&units, ORIGIN)?;
                    self.emit(Instr::LdaConst(constant));
                }
                PropKey::Computed(key) => {
                    self.expr(key)?;
                    self.emit(Instr::ToPropertyKey);
                }
                PropKey::Spread | PropKey::Private(_) => {
                    return Err(syntax("a class member has no key", ORIGIN));
                }
            }
            self.emit(Instr::Star(key_reg));
            let method = self.temp(ORIGIN)?;
            match (member.kind, &member.value) {
                (ClassMemberKind::Accessor, Expr::Accessor { setter, function }) => {
                    self.accessor_closure(function, *setter, &member.key, key_reg)?;
                    self.emit(Instr::Star(method));
                    self.emit(Instr::SetHome {
                        func: method,
                        home: target,
                    });
                    self.emit(Instr::Ldar(method));
                    self.emit(Instr::DefineAccessor {
                        obj: target,
                        key: key_reg,
                        setter: *setter,
                        enumerable: false,
                    });
                }
                (_, value) => {
                    self.expr(value)?;
                    if matches!(member.key, PropKey::Computed(_)) {
                        self.emit(Instr::SetFunctionName {
                            key: key_reg,
                            prefix: 0,
                        });
                    }
                    self.emit(Instr::Star(method));
                    self.emit(Instr::SetHome {
                        func: method,
                        home: target,
                    });
                    self.emit(Instr::Ldar(method));
                    self.emit(Instr::DefineMethod {
                        obj: target,
                        key: key_reg,
                    });
                }
            }
            self.release(method);
            self.release(key_reg);
        }
        if let Some(name) = &class.name {
            self.emit(Instr::Ldar(constructor));
            self.store_name(name, ORIGIN, true)?;
        }
        self.emit(Instr::Ldar(static_initializer));
        self.emit(Instr::RunInitializer { this: constructor });
        self.emit(Instr::Ldar(constructor));
        self.close_scope();
        self.leave_strict_code(strict_start, outer_strict);
        self.release(mark);
        Ok(())
    }

    /// The value of a decorator into `function`, and its receiver into `receiver`: the object of
    /// a member expression, or undefined (DecoratorEvaluation).
    fn decorator(&mut self, decorator: &Expr, function: Reg, receiver: Reg) -> CResult<()> {
        match decorator {
            Expr::Member(member) => {
                let (object, name) = &**member;
                self.expr(object)?;
                self.emit(Instr::Star(receiver));
                let name = self.name_slot(name, ORIGIN)?;
                let ic = self.ic(ORIGIN)?;
                self.emit(Instr::GetNamed {
                    obj: receiver,
                    name,
                    ic,
                });
            }
            Expr::PrivateMember(member) => {
                let (object, name) = &**member;
                self.expr(object)?;
                self.emit(Instr::Star(receiver));
                self.load_name(name, ORIGIN)?;
                let key = self.temp(ORIGIN)?;
                self.emit(Instr::Star(key));
                self.emit(Instr::GetPrivate { obj: receiver, key });
                self.release(key);
            }
            _ => {
                self.expr(decorator)?;
                self.emit(Instr::Star(function));
                self.emit(Instr::LdaUndefined);
                self.emit(Instr::Star(receiver));
                return Ok(());
            }
        }
        self.emit(Instr::Star(function));
        Ok(())
    }

    /// Calls the intrinsic with the arguments in `window + 1 ..`, `this` being undefined.
    fn call_intrinsic(
        &mut self,
        intrinsic: crate::ast::Intrinsic,
        window: Reg,
        argc: u16,
    ) -> CResult<()> {
        let callee = self.temp(ORIGIN)?;
        self.emit(Instr::LdaIntrinsic(intrinsic as u8));
        self.emit(Instr::Star(callee));
        self.emit(Instr::CallUndefined {
            callee,
            args: window,
            argc,
        });
        self.release(callee);
        Ok(())
    }

    /// The elements of a decorated class, after its constructor and prototype exist. Each
    /// method, accessor and decorated field becomes a record (`Intrinsic::AddElement`) after its
    /// decorators and key are evaluated; `Intrinsic::DecorateElements` then applies the
    /// decorators and defines the public elements, the private ones are installed from their
    /// records, the class decorators run, and the class binding, the static initializer and
    /// the class's extra initializers follow (ClassDefinitionEvaluation).
    fn decorated_class_body(
        &mut self,
        class: &ClassNode,
        constructor: Reg,
        prototype: Reg,
        static_initializer: Reg,
        class_decorators: Option<(Reg, u16)>,
        class_name: Rc<[u16]>,
    ) -> CResult<()> {
        use crate::ast::Intrinsic;
        const FIELD: f64 = 0.0;
        const METHOD: f64 = 1.0;
        const GETTER: f64 = 2.0;
        const SETTER: f64 = 3.0;
        const ACCESSOR: f64 = 4.0;
        let records = self.temp(ORIGIN)?;
        self.emit(Instr::CreateArray {
            start: records,
            count: 0,
        });
        self.emit(Instr::Star(records));
        // The private elements to install once decorated: the record's index, its kind (an
        // auto-accessor installs a getter and a setter), its name and whether it is static.
        let mut privates: Vec<(u32, f64, Name, bool)> = Vec::new();
        let mut record_count: u32 = 0;
        let mut computed_index = 0;
        let members = &class.members;
        let mut index = 0;
        while index < members.len() {
            let member = &members[index];
            index += 1;
            match member.kind {
                ClassMemberKind::Constructor => continue,
                ClassMemberKind::Initializer if member.is_static => {
                    self.expr(&member.value)?;
                    self.emit(Instr::Star(static_initializer));
                    self.emit(Instr::SetHome {
                        func: static_initializer,
                        home: constructor,
                    });
                    continue;
                }
                ClassMemberKind::Initializer => {
                    let initializer = self.temp(ORIGIN)?;
                    self.expr(&member.value)?;
                    self.emit(Instr::Star(initializer));
                    self.emit(Instr::SetHome {
                        func: initializer,
                        home: prototype,
                    });
                    self.emit(Instr::Ldar(initializer));
                    self.store_name(INITIALIZER, ORIGIN, true)?;
                    self.release(initializer);
                    continue;
                }
                ClassMemberKind::StaticBlock | ClassMemberKind::AutoAccessor => {
                    return Err(syntax("a class member that the parser expands", ORIGIN));
                }
                ClassMemberKind::ComputedKey => {
                    return Err(syntax("an accessor key outside its accessor", ORIGIN));
                }
                _ => {}
            }
            let home = if member.is_static {
                constructor
            } else {
                prototype
            };
            // An auto-accessor's storage field leads its group: its computed key, then its
            // getter and setter.
            let storage = matches!(
                (&member.kind, &member.key),
                (ClassMemberKind::Field, PropKey::Private(name)) if name.starts_with("#%accessor")
            );
            if member.kind == ClassMemberKind::Field && !storage && member.decorators.is_empty() {
                if let PropKey::Computed(key) = &member.key {
                    self.expr(key)?;
                    self.emit(Instr::ToPropertyKey);
                    self.store_name(&computed_field_name(computed_index), ORIGIN, true)?;
                    computed_index += 1;
                }
                continue;
            }
            // The window of the AddElement call: `this`, the records, the kind, the flags, the
            // key, the name, the value, the second value, then the decorators.
            let decorator_slots =
                u16::try_from(member.decorators.len() * 2).map_err(|_| too_large(ORIGIN))?;
            let window = self.temps(8 + decorator_slots, ORIGIN)?;
            for (at, decorator) in member.decorators.iter().enumerate() {
                let slot = window + 8 + (at * 2) as u16;
                self.decorator(decorator, slot, slot + 1)?;
            }
            self.emit(Instr::LdaUndefined);
            self.emit(Instr::Star(window));
            self.emit(Instr::Ldar(records));
            self.emit(Instr::Star(window + 1));
            self.emit(Instr::LdaUndefined);
            self.emit(Instr::Star(window + 6));
            self.emit(Instr::Star(window + 7));
            let (key_member, kind) = if storage {
                // The group's key is the getter's: its hidden computed binding, its name, or
                // its private name.
                if members.get(index).map(|next| next.kind) == Some(ClassMemberKind::ComputedKey) {
                    let next = &members[index];
                    index += 1;
                    if let (PropKey::Computed(key), Expr::Ident(hidden, _)) =
                        (&next.key, &next.value)
                    {
                        self.expr(key)?;
                        self.emit(Instr::ToPropertyKey);
                        self.store_name(hidden, ORIGIN, true)?;
                    }
                }
                let getter = members
                    .get(index)
                    .ok_or_else(|| syntax("an accessor without its getter", ORIGIN))?;
                (getter, ACCESSOR)
            } else {
                let kind = match (member.kind, &member.value) {
                    (ClassMemberKind::Field, _) => FIELD,
                    (ClassMemberKind::Accessor, Expr::Accessor { setter: true, .. }) => SETTER,
                    (ClassMemberKind::Accessor, _) => GETTER,
                    _ => METHOD,
                };
                (member, kind)
            };
            let private = match &key_member.key {
                PropKey::Private(name) => {
                    self.load_name(name, ORIGIN)?;
                    self.emit(Instr::Star(window + 4));
                    let units = super::units(name);
                    let constant = self.string_constant(&units, ORIGIN)?;
                    self.emit(Instr::LdaConst(constant));
                    self.emit(Instr::Star(window + 5));
                    Some(Rc::clone(name))
                }
                PropKey::Named(name) => {
                    let units = super::units(name);
                    let constant = self.string_constant(&units, ORIGIN)?;
                    self.emit(Instr::LdaConst(constant));
                    self.emit(Instr::Star(window + 4));
                    self.emit(Instr::Star(window + 5));
                    None
                }
                PropKey::Computed(key) => {
                    if kind == FIELD {
                        self.expr(key)?;
                        self.emit(Instr::ToPropertyKey);
                        self.store_name(&computed_field_name(computed_index), ORIGIN, true)?;
                        computed_index += 1;
                    } else {
                        self.expr(key)?;
                        self.emit(Instr::ToPropertyKey);
                    }
                    self.emit(Instr::Star(window + 4));
                    self.emit(Instr::Star(window + 5));
                    None
                }
                PropKey::Spread => return Err(syntax("a class member has no key", ORIGIN)),
            };
            let mut flags = 0.0;
            if member.is_static {
                flags += 1.0;
            }
            if private.is_some() {
                flags += 2.0;
            }
            self.number(kind, ORIGIN)?;
            self.emit(Instr::Star(window + 2));
            self.number(flags, ORIGIN)?;
            self.emit(Instr::Star(window + 3));
            // The functions of the element, with their home object.
            let functions: Vec<&ClassMember> = if storage {
                let pair = members
                    .get(index..index + 2)
                    .ok_or_else(|| syntax("an accessor without its getter and setter", ORIGIN))?;
                index += 2;
                pair.iter().collect()
            } else if kind == FIELD {
                Vec::new()
            } else {
                vec![member]
            };
            for (slot, function_member) in functions.iter().enumerate() {
                let target = window + 6 + slot as u16;
                match (&function_member.value, &private) {
                    (Expr::Accessor { function, .. }, Some(_)) => {
                        self.expr(&Expr::Function(Rc::clone(function)))?;
                    }
                    (Expr::Accessor { setter, function }, None) => {
                        self.accessor_closure(function, *setter, &function_member.key, window + 4)?;
                    }
                    (value, _) => {
                        self.expr(value)?;
                        if matches!(function_member.key, PropKey::Computed(_)) {
                            self.emit(Instr::SetFunctionName {
                                key: window + 4,
                                prefix: 0,
                            });
                        }
                    }
                }
                self.emit(Instr::Star(target));
                self.emit(Instr::SetHome { func: target, home });
            }
            self.call_intrinsic(Intrinsic::AddElement, window, 7 + decorator_slots)?;
            if let Expr::Ident(binding, _) = &member.value {
                if member.kind == ClassMemberKind::Field {
                    self.store_name(binding, ORIGIN, true)?;
                }
            }
            if let Some(name) = private {
                if kind != FIELD {
                    privates.push((record_count, kind, name, member.is_static));
                }
            }
            record_count += 1;
            self.release(window);
        }
        // Apply the element decorators, define the public elements, and keep the method extra
        // initializers.
        let window = self.temps(4, ORIGIN)?;
        self.emit(Instr::LdaUndefined);
        self.emit(Instr::Star(window));
        self.emit(Instr::Ldar(constructor));
        self.emit(Instr::Star(window + 1));
        self.emit(Instr::Ldar(prototype));
        self.emit(Instr::Star(window + 2));
        self.emit(Instr::Ldar(records));
        self.emit(Instr::Star(window + 3));
        self.call_intrinsic(Intrinsic::DecorateElements, window, 3)?;
        self.emit(Instr::Star(window));
        for (at, binding) in [
            crate::ast::DECORATED_INSTANCE_EXTRA,
            crate::ast::DECORATED_STATIC_EXTRA,
        ]
        .into_iter()
        .enumerate()
        {
            self.number(at as f64, ORIGIN)?;
            self.emit(Instr::GetKeyed(window));
            self.store_name(binding, ORIGIN, true)?;
        }
        // Install the private methods and accessors from their records: a static one on the
        // constructor now, an instance one in the hidden binding the instance initializer reads.
        for (record_index, kind, name, is_static) in privates {
            self.number(f64::from(record_index), ORIGIN)?;
            self.emit(Instr::GetKeyed(records));
            self.emit(Instr::Star(window));
            let halves: &[(f64, PrivateElementKind)] = if kind == ACCESSOR {
                &[
                    (4.0, PrivateElementKind::Getter),
                    (5.0, PrivateElementKind::Setter),
                ]
            } else if kind == GETTER {
                &[(4.0, PrivateElementKind::Getter)]
            } else if kind == SETTER {
                &[(4.0, PrivateElementKind::Setter)]
            } else {
                &[(4.0, PrivateElementKind::Method)]
            };
            for &(slot, element) in halves {
                if is_static {
                    self.load_name(&name, ORIGIN)?;
                    self.emit(Instr::Star(window + 1));
                    self.number(slot, ORIGIN)?;
                    self.emit(Instr::GetKeyed(window));
                    self.emit(match element {
                        PrivateElementKind::Method => Instr::DefinePrivateMethod {
                            obj: constructor,
                            key: window + 1,
                        },
                        PrivateElementKind::Getter => Instr::DefinePrivateAccessor {
                            obj: constructor,
                            key: window + 1,
                            setter: false,
                        },
                        PrivateElementKind::Setter => Instr::DefinePrivateAccessor {
                            obj: constructor,
                            key: window + 1,
                            setter: true,
                        },
                    });
                } else {
                    self.number(slot, ORIGIN)?;
                    self.emit(Instr::GetKeyed(window));
                    self.store_name(&private_element_name(element, &name), ORIGIN, true)?;
                }
            }
        }
        self.release(window);
        // The class decorators, last to first, with the list of the class's extra initializers.
        let class_extra = self.temp(ORIGIN)?;
        self.emit(Instr::CreateArray {
            start: class_extra,
            count: 0,
        });
        self.emit(Instr::Star(class_extra));
        let class_value = self.temp(ORIGIN)?;
        self.emit(Instr::Ldar(constructor));
        self.emit(Instr::Star(class_value));
        if let Some((start, count)) = class_decorators {
            let window = self.temps(4 + count, ORIGIN)?;
            self.emit(Instr::LdaUndefined);
            self.emit(Instr::Star(window));
            self.emit(Instr::Ldar(constructor));
            self.emit(Instr::Star(window + 1));
            let constant = self.string_constant(&class_name, ORIGIN)?;
            self.emit(Instr::LdaConst(constant));
            self.emit(Instr::Star(window + 2));
            self.emit(Instr::Ldar(class_extra));
            self.emit(Instr::Star(window + 3));
            for offset in 0..count {
                self.emit(Instr::Ldar(start + offset));
                self.emit(Instr::Star(window + 4 + offset));
            }
            self.call_intrinsic(Intrinsic::DecorateClass, window, 3 + count)?;
            self.emit(Instr::Star(class_value));
            self.release(window);
        }
        if let Some(name) = &class.name {
            self.emit(Instr::Ldar(class_value));
            self.store_name(name, ORIGIN, true)?;
        }
        // The static initializer runs the static method extra initializers first.
        self.emit(Instr::Ldar(static_initializer));
        self.emit(Instr::RunInitializer { this: class_value });
        let window = self.temps(3, ORIGIN)?;
        self.emit(Instr::LdaUndefined);
        self.emit(Instr::Star(window));
        self.emit(Instr::Ldar(class_value));
        self.emit(Instr::Star(window + 1));
        self.emit(Instr::Ldar(class_extra));
        self.emit(Instr::Star(window + 2));
        self.call_intrinsic(Intrinsic::RunInitializers, window, 2)?;
        self.release(window);
        self.emit(Instr::Ldar(class_value));
        Ok(())
    }

    /// A private method or accessor. A static one is defined on the constructor now. An instance
    /// one waits in a hidden class binding until the instance initializer installs it.
    fn private_element(
        &mut self,
        member: &ClassMember,
        constructor: Reg,
        prototype: Reg,
    ) -> CResult<()> {
        let PropKey::Private(name) = &member.key else {
            return Err(syntax("a private element without a name", ORIGIN));
        };
        let kind = PrivateElementKind::of(&member.value);
        let home = if member.is_static {
            constructor
        } else {
            prototype
        };
        match &member.value {
            Expr::Accessor { function, .. } => {
                self.expr(&Expr::Function(Rc::clone(function)))?;
            }
            value => self.expr(value)?,
        }
        let method = self.temp(ORIGIN)?;
        self.emit(Instr::Star(method));
        self.emit(Instr::SetHome { func: method, home });
        if member.is_static {
            let key = self.temp(ORIGIN)?;
            self.load_name(name, ORIGIN)?;
            self.emit(Instr::Star(key));
            self.emit(Instr::Ldar(method));
            self.emit(match kind {
                PrivateElementKind::Method => Instr::DefinePrivateMethod {
                    obj: constructor,
                    key,
                },
                PrivateElementKind::Getter => Instr::DefinePrivateAccessor {
                    obj: constructor,
                    key,
                    setter: false,
                },
                PrivateElementKind::Setter => Instr::DefinePrivateAccessor {
                    obj: constructor,
                    key,
                    setter: true,
                },
            });
        } else {
            self.emit(Instr::Ldar(method));
            self.store_name(&private_element_name(kind, name), ORIGIN, true)?;
        }
        self.release(method);
        Ok(())
    }

    /// Maps each index of the arguments object to the parameter that names it. A name repeated in
    /// the list maps only its last index, as the specification requires.
    fn map_arguments(&mut self, function: &FunctionNode, arguments: Reg) -> CResult<()> {
        let mut seen = super::NameSet::default();
        for (index, (name, pos)) in function.params.iter().enumerate().rev() {
            if !seen.insert(Rc::clone(name)) {
                continue;
            }
            let Resolved::Env { depth: 0, slot, .. } = self.resolve(name, *pos)? else {
                return Err(SourceError::at(
                    SourceErrorKind::Syntax,
                    "internal compiler error: unmapped parameter",
                    pos.offset,
                ));
            };
            self.emit(Instr::MapArgument {
                arguments,
                index: index as u16,
                slot,
            });
        }
        Ok(())
    }

    /// Compiles `function` into a template. `derived` marks a derived class constructor.
    fn function_template(
        &mut self,
        function: &FunctionNode,
        derived: bool,
        name: Option<&Rc<[u16]>>,
    ) -> CResult<usize> {
        let index = self.templates.len();
        push(&mut self.templates, None)?;
        let held_body = function.body.borrow();
        let whole_body = held_body.as_slice();
        // Register zero is reserved for `this`, so a full u16 parameter count is invalid.
        let params = u16::try_from(function.params.len())
            .ok()
            .and_then(|count| count.checked_add(1).map(|_| count))
            .ok_or_else(|| too_large(function.pos))?;
        let mut captured = if super::function_names(&mut self.free_cache, function).nests {
            captured_names(&mut self.free_cache, whole_body, &function.defaults)
        } else {
            super::NameSet::default()
        };
        let base_level = self.current_level();
        // A nested function is strict when its enclosing code is, or when its own body is.
        let is_strict = self.f().is_strict || super::has_use_strict(whole_body);
        // The arguments analysis is shared by mapped-parameter setup and the
        // implicit arguments register. Do not rescan the whole body twice.
        let needs_arguments = needs_arguments_object(&mut self.free_cache, function);
        // A sloppy function with simple parameters maps its arguments object to them, so the
        // parameters live in the function's environment where the object can reach them. A
        // destructured parameter, held under a hidden `%pN` name, makes the list not simple.
        let mapped = !is_strict
            && !function.is_arrow
            && function.rest.is_none()
            && function.defaults.iter().all(Option::is_none)
            && !function
                .params
                .iter()
                .any(|(name, _)| name.starts_with("%p"))
            && needs_arguments;
        if mapped {
            captured.extend(function.params.iter().map(|(name, _)| Rc::clone(name)));
        }
        let mut state = self.new_fn(captured, base_level, params, is_strict);
        state.captures_all = super::may_call_eval(&mut self.free_cache, function);
        self.fns.push(state);
        self.f().derived = derived;
        if !is_strict && !function.is_arrow {
            self.f().own_name = match (&function.name, name) {
                (Some(own), _) => Some(super::OwnName::Declared(Rc::clone(own))),
                (None, given) => given.map(|name| super::OwnName::Given(Rc::clone(name))),
            };
        }
        if derived {
            let value = self.temp(function.pos)?;
            let this = self.temp(function.pos)?;
            self.f().derived_return = Some((value, this));
        }
        self.f().async_generator = function.is_async && function.is_generator;
        self.f().tail_calls = is_strict && !function.is_async && !function.is_generator && !derived;
        let mut decls = core::mem::take(&mut self.spare_decls);
        if !function.is_arrow {
            let (needs_home, needs_function, needs_new_target) =
                needs_implicit_bindings(&mut self.free_cache, function);
            // A derived constructor's `this` is in its temporal dead zone until `super(...)`.
            let this_kind = if derived {
                BindingKind::Let
            } else {
                BindingKind::Var
            };
            let mut this_decl = Decl::new(
                super::implicit(THIS),
                this_kind,
                function.pos,
                Source::Reg(0),
            );
            // `super(...)` binds `this` after the constructor starts, so every read checks it.
            this_decl.unordered = derived;
            decls.push(this_decl);
            if needs_home {
                let home = self.temp(function.pos)?;
                self.f().home_reg = Some(home);
                push(
                    &mut decls,
                    Decl::new(
                        super::implicit(HOME),
                        BindingKind::Var,
                        function.pos,
                        Source::Reg(home),
                    ),
                )?;
            }
            if needs_function {
                push(
                    &mut decls,
                    Decl::new(
                        super::implicit(FUNCTION),
                        BindingKind::Var,
                        function.pos,
                        Source::Callee,
                    ),
                )?;
            }
            if needs_new_target {
                let new_target = self.temp(function.pos)?;
                self.f().new_target_reg = Some(new_target);
                push(
                    &mut decls,
                    Decl::new(
                        super::implicit(NEW_TARGET),
                        BindingKind::Var,
                        function.pos,
                        Source::Reg(new_target),
                    ),
                )?;
            }
        }
        // The first temporary after the parameters receives the arguments object at entry.
        if needs_arguments {
            let arguments = self.temp(function.pos)?;
            self.f().arguments_reg = Some(arguments);
            push(
                &mut decls,
                Decl::new(
                    super::implicit(ARGUMENTS),
                    BindingKind::Var,
                    function.pos,
                    Source::Reg(arguments),
                ),
            )?;
        }
        // In a sloppy simple parameter list the last duplicate owns the binding. Walking
        // backwards also stops a captured copy from reading a shadowed argument register.
        // With defaults, the parameters from the first default on, and the rest parameter, are
        // bound one at a time in order: until then a default that reads them throws. They get
        // their own slots, which start in the dead zone, and the prologue copies the arguments in.
        // A destructured parameter binds its names in order with the defaults, so it starts the
        // dead zone as a default does.
        let binding_count = parameter_binding_count(function);
        let mut pattern_of: Vec<Option<&Stmt>> = Vec::new();
        if binding_count > 0 {
            pattern_of.resize(function.params.len() + 1, None);
        }
        for stmt in &whole_body[..binding_count] {
            if let Some(slot) = parameter_binding_index(stmt).and_then(|i| pattern_of.get_mut(i)) {
                *slot = Some(stmt);
            }
        }
        let default_of = |index: usize| function.defaults.get(index).and_then(Option::as_ref);
        let first_tdz = (0..function.params.len())
            .position(|index| {
                default_of(index).is_some() || pattern_at(&pattern_of, index).is_some()
            })
            .unwrap_or(function.params.len());
        let has_defaults = first_tdz < function.params.len() || binding_count > 0;
        let (param_kind, tdz_source) = (BindingKind::Param, Source::Fresh);
        if let Some((name, pos)) = function.rest.as_deref() {
            let rest = self.temp(*pos)?;
            self.f().rest_reg = Some(rest);
            let (kind, source) = if has_defaults {
                (param_kind, tdz_source)
            } else {
                (BindingKind::Var, Source::Reg(rest))
            };
            let mut decl = Decl::new(Rc::clone(name), kind, *pos, source);
            decl.unordered = has_defaults;
            decls.push(decl);
        }
        let mut seen = SeenNames::default();
        for (position, (name, pos)) in function.params.iter().enumerate().rev() {
            if !seen.insert(name) {
                if function.is_arrow {
                    return Err(syntax("duplicate parameter name", *pos));
                }
                continue;
            }
            let register = Source::Reg(1 + position as u16);
            let (kind, source) = if position >= first_tdz {
                (param_kind, tdz_source)
            } else {
                (BindingKind::Var, register)
            };
            let mut decl = Decl::new(Rc::clone(name), kind, *pos, source);
            decl.unordered = position >= first_tdz;
            decls.push(decl);
        }
        // The names of destructured parameters are parameters too: each starts in the dead zone
        // until its pattern binds it, and a duplicate is an error in a list that is not simple.
        let pattern_names = parameter_pattern_names(function);
        for (name, pos) in &pattern_names {
            if !seen.insert(name) {
                return Err(syntax("duplicate parameter name", *pos));
            }
            let mut decl = Decl::new(Rc::clone(name), BindingKind::Param, *pos, Source::Fresh);
            decl.unordered = true;
            decls.push(decl);
        }
        if binding_count > 0 {
            if let Some((name, pos)) = function.rest.as_deref() {
                if pattern_names.iter().any(|(pattern, _)| pattern == name) {
                    return Err(syntax("duplicate parameter name", *pos));
                }
            }
        }
        let is_parameter_name = |name: &str| {
            function.params.iter().any(|(param, _)| &**param == name)
                || function
                    .rest
                    .as_deref()
                    .is_some_and(|(rest, _)| &**rest == name)
                || pattern_names.iter().any(|(pattern, _)| &**pattern == name)
        };
        let mut body_decls = Vec::new();
        let mut vars = Vec::new();
        collect_var_names(whole_body, &mut vars);
        // A block function is also a `var` unless that would clash with a parameter (Annex
        // B.3.2.1). The implicit `arguments` is not one: like `var arguments`, a block function of
        // that name shares the binding of the arguments object, and replaces it when evaluated.
        self.annex_b_vars(whole_body, is_strict, &mut vars, |_, name, _| {
            Ok(is_parameter_name(name))
        })?;
        for (name, pos) in vars {
            body_decls.push(Decl::new(name, BindingKind::Var, pos, Source::Fresh));
        }
        Self::lexical_decls(&whole_body[binding_count..], &mut body_decls, true)?;
        if function.self_binding {
            if let Some(name) = &function.name {
                // Parameters and body declarations shadow the function's own name.
                let shadowed = decls.iter().chain(&body_decls).any(|d| d.name == *name);
                if !shadowed {
                    push(
                        &mut decls,
                        Decl::new(
                            Rc::clone(name),
                            BindingKind::Callee,
                            function.pos,
                            Source::Callee,
                        ),
                    )?;
                }
            }
        }
        // With parameter expressions the body's declarations live in an environment of their
        // own, so a closure in a default does not see a body `var` (ECMA-262 10.2.11 step 28).
        let separate_body_scope = has_separate_body_scope(function);
        let mut body_vars = Vec::new();
        if separate_body_scope {
            // A lexical declaration of the body may not redeclare a parameter (15.2.1).
            for decl in &body_decls {
                let lexical = matches!(decl.kind, BindingKind::Let | BindingKind::Const);
                if lexical && is_parameter_name(&decl.name) {
                    return Err(Self::redeclaration(decl.pos));
                }
            }
            body_vars.extend(
                body_decls
                    .iter()
                    .filter(|decl| decl.kind == BindingKind::Var)
                    .map(|decl| (Rc::clone(&decl.name), decl.pos)),
            );
        } else {
            decls.append(&mut body_decls);
        }
        self.open_scope(decls, function.pos)?;
        // A sloppy direct eval in the function adds its `var`s to this scope, or to the body's
        // when that is separate.
        let fn_index = self.fns.len() - 1;
        let var_scope = (fn_index, self.f().scopes.len() - 1);
        self.f().var_scope = Some(var_scope);
        if self.f().captures_all {
            // The eval code may name a binding of any enclosing function.
            self.f().needs_parent_env = true;
        }
        if let (true, Some(arguments)) = (mapped, self.f().arguments_reg) {
            self.map_arguments(function, arguments)?;
        }
        let eval_vars = self.f().captures_all
            && !is_strict
            && super::calls_eval_directly(&mut self.free_cache, function);
        if eval_vars {
            self.open_eval_vars(var_scope, function.pos)?;
        }
        self.f().in_parameters = Some(function.is_arrow);
        // A base constructor initializes its fields when it is entered, before its parameters
        // are evaluated (ECMA-262 10.2.2 [[Construct]] step 6.b).
        if has_defaults
            && whole_body
                .iter()
                .any(|stmt| matches!(stmt, Stmt::Expr(Expr::InitFields)))
        {
            self.expr(&Expr::InitFields)?;
            self.f().fields_hoisted = true;
        }
        // An async function's parameters are initialized inside its body's evaluation: an
        // error from a default rejects the returned promise (ECMA-262 15.8.4, 27.7.5.1).
        if function.is_async && !function.is_generator {
            self.emit(Instr::AsyncStart);
        }
        for (index, (name, pos)) in function.params.iter().enumerate().skip(first_tdz) {
            // A default applies only to an undefined argument.
            let argument = 1 + index as u16;
            if let Some(default) = default_of(index) {
                self.emit(Instr::Ldar(argument));
                let given = self.jumps_if_given(*pos)?;
                // An anonymous function default is named after its parameter.
                self.named_expr(default, name)?;
                let end = self.pc();
                for jump in given {
                    self.patch(jump, end);
                }
            } else {
                self.emit(Instr::Ldar(argument));
            }
            self.store_name(name, *pos, true)?;
            // A destructured parameter binds its names before the next parameter's default.
            if let Some(binding) = pattern_at(&pattern_of, index) {
                self.stmt(binding)?;
            }
        }
        if has_defaults {
            if let (Some((name, pos)), Some(rest)) = (function.rest.as_deref(), self.f().rest_reg) {
                self.emit(Instr::Ldar(rest));
                self.store_name(name, *pos, true)?;
            }
            if let Some(binding) = pattern_at(&pattern_of, function.params.len()) {
                self.stmt(binding)?;
            }
            // Every parameter is bound: later reads need no dead-zone check.
            if let Some(scope) = self.f().scopes.get_mut(var_scope.1) {
                for binding in scope.bindings.own() {
                    if binding.kind == BindingKind::Param {
                        binding.kind = BindingKind::Var;
                    }
                }
            }
        }
        if separate_body_scope {
            // A body `var` starts with the value of the parameter (or `arguments`) of its name,
            // and otherwise undefined: its slot may be a register the defaults used.
            let initial: Vec<Option<Loc>> = body_vars
                .iter()
                .map(|(name, _)| {
                    self.f()
                        .scopes
                        .get(var_scope.1)
                        .and_then(|scope| scope.find(name))
                        .map(|binding| binding.loc)
                })
                .collect();
            self.open_scope(body_decls, function.pos)?;
            let level = self.current_level();
            for ((name, pos), loc) in body_vars.iter().zip(initial) {
                match loc {
                    Some(Loc::Reg(reg)) => {
                        self.emit(Instr::Ldar(reg));
                    }
                    Some(Loc::Env { level: outer, slot }) => {
                        let depth = u16::try_from(level - outer).map_err(|_| too_large(*pos))?;
                        self.emit(Instr::LdaEnv { depth, slot });
                    }
                    _ => {
                        self.emit(Instr::LdaUndefined);
                    }
                }
                self.store_name(name, *pos, true)?;
            }
            let body_scope = (fn_index, self.f().scopes.len() - 1);
            self.f().var_scope = Some(body_scope);
            if eval_vars {
                // A direct eval of the body adds its `var`s to the body's environment, where
                // the closures of the parameter expressions do not see them.
                self.open_eval_vars(body_scope, function.pos)?;
            }
        }
        self.f().in_parameters = None;
        self.f().annex_b_scopes = self.f().scopes.len();
        self.hoist_functions(whole_body)?;
        // The parameter patterns were bound with the parameters above, so before a generator
        // object exists: an error from them throws to the caller.
        if function.is_generator {
            let start = if function.is_async {
                Instr::AsyncGeneratorStart
            } else {
                Instr::GeneratorStart
            };
            self.emit(start);
        }
        // Nothing asks for the tree again, and the names of the function stay in the cache.
        let key = core::ptr::from_ref(function) as usize;
        if let Some(names) = self.free_cache.functions.get_mut(&key) {
            debug_assert!(!names.compiled, "a function is compiled once");
            names.compiled = true;
        }
        drop(held_body);
        self.last_statements(function.body.take(), binding_count)?;
        self.emit(Instr::LdaUndefined);
        self.emit_return()?;
        if eval_vars {
            self.with_scopes.pop();
            if separate_body_scope {
                self.with_scopes.pop();
            }
        }
        if let Some((value, this)) = self.f().derived_return {
            // [[Construct]] checks a derived constructor's result after its body has completed,
            // so the errors it throws are not caught by the body's own handlers (ECMA-262
            // 10.2.2 steps 9-12).
            let epilogue = self.pc();
            for at in core::mem::take(&mut self.f().derived_return_jumps) {
                self.patch(at, epilogue);
            }
            self.emit(Instr::Ldar(this));
            self.emit(Instr::CheckDerivedReturn { value });
            self.emit(Instr::Return);
        }
        let mut template = self.finish_fn(
            params,
            function.is_arrow,
            function.is_generator,
            function.is_async,
        );
        template.length = expected_length(function);
        // A simple parameter list has no defaults, rest or patterns (ECMA-262 15.2.1).
        template.unmapped_arguments |= function.rest.is_some()
            || function.defaults.iter().any(Option::is_some)
            || function
                .params
                .iter()
                .any(|(name, _)| name.starts_with("%p"));
        template.is_method = function.is_method;
        template.source = function.source.map(|span| (span.start, span.end));
        if let Some(name) = &function.name {
            template.name = super::units(name);
        }
        if let Some(slot) = self.templates.get_mut(index) {
            *slot = Some(template);
        }
        Ok(index)
    }

    /// Creates the object that holds the `var`s which direct evals add to the variable
    /// environment at `var_scope`. Its hidden binding has a scope of its own, and names are
    /// looked up on it as on a `with` object, after the bindings declared in the variable
    /// environment or inside it (ECMA-262 19.2.1.3 step 16).
    fn open_eval_vars(&mut self, var_scope: (usize, usize), pos: Pos) -> CResult<()> {
        let name: Name = Rc::from(format!("{}{}", super::EVAL_VARS_PREFIX, self.with_count));
        self.with_count += 1;
        let reg = self.temp(pos)?;
        self.emit(Instr::CreateVarObject);
        self.emit(Instr::Star(reg));
        self.f().captured.insert(Rc::clone(&name));
        let decl = Decl::new(Rc::clone(&name), BindingKind::Var, pos, Source::Reg(reg));
        self.open_scope(vec![decl], pos)?;
        self.f().eval_vars = Some(Rc::clone(&name));
        self.with_scopes.push(WithScope {
            name,
            fn_index: var_scope.0,
            scope_index: var_scope.1,
        });
        Ok(())
    }

    /// Records what the code of the direct eval call about to be emitted sees.
    fn eval_scope(&mut self, context: crate::ast::EvalContext) -> Rc<super::EvalScope> {
        let mut index = FastMap::default();
        let mut scopes = Vec::new();
        for (fn_index, state) in self.fns.iter().enumerate() {
            for (scope_index, scope) in state.scopes.iter().enumerate() {
                index.insert((fn_index, scope_index), scopes.len());
                let bindings = scope
                    .bindings
                    .iter()
                    // A binding the eval code cannot reach is left out; with every binding
                    // of a function that may call eval captured, there are none.
                    .filter(|binding| !matches!(binding.loc, Loc::Reg(_) | Loc::Callee))
                    .map(|binding| super::Binding {
                        decl_offset: u32::MAX,
                        ..binding.clone()
                    });
                scopes.push(super::EvalBindings {
                    bindings: bindings.collect(),
                    catch_clause: scope.catch_clause,
                });
            }
        }
        let with_scopes = self
            .with_scopes
            .iter()
            .filter_map(|scope| {
                index
                    .get(&(scope.fn_index, scope.scope_index))
                    .map(|&at| (Rc::clone(&scope.name), at))
            })
            .collect();
        let state = self.fns.last().expect("compiler function state");
        let var_scope = state
            .var_scope
            .and_then(|location| index.get(&location).copied());
        Rc::new(super::EvalScope {
            in_parameters: state.in_parameters,
            strict: state.is_strict,
            level: self.current_level(),
            scopes,
            with_scopes,
            var_scope,
            eval_vars: state.eval_vars.clone(),
            hidden_names: self.with_count,
            context,
        })
    }

    fn block(&mut self, stmts: &[Stmt], pos: Pos) -> CResult<()> {
        self.check_block_scope(&[stmts])?;
        let mut decls = Vec::new();
        Self::lexical_decls(stmts, &mut decls, true)?;
        let scoped = !decls.is_empty();
        if scoped {
            self.open_scope(decls, pos)?;
            self.hoist_functions(stmts)?;
        }
        self.statement_list(stmts)?;
        if scoped {
            self.close_scope();
        }
        Ok(())
    }

    /// Compiles a block's or function body's statements, disposing the values of its `using`
    /// declarations when the list completes (ECMA-262 14.2.2 step 5, 10.2.1.4 step 2).
    pub(super) fn statement_list(&mut self, stmts: &[Stmt]) -> CResult<()> {
        match list_dispose(stmts) {
            Dispose::None => {
                for stmt in stmts {
                    self.stmt(stmt)?;
                }
                Ok(())
            }
            dispose => self.with_disposal(dispose == Dispose::Async, &mut |this| {
                for stmt in stmts {
                    this.stmt(stmt)?;
                }
                Ok(())
            }),
        }
    }

    /// [`Self::statement_list`] without the first `skipped` ones for the last use of the tree. Each
    /// statement is dropped when it is compiled, as its code takes up memory from then on.
    fn last_statements(&mut self, stmts: Vec<Stmt>, skipped: usize) -> CResult<()> {
        let dispose = list_dispose(&stmts[skipped..]);
        let mut stmts = stmts.into_iter().skip(skipped);
        if dispose == Dispose::None {
            return stmts.try_for_each(|stmt| self.stmt(&stmt));
        }
        self.with_disposal(dispose == Dispose::Async, &mut |this| {
            stmts.try_for_each(|stmt| this.stmt(&stmt))
        })
    }

    /// Runs `body` with a new `using` record, whose resources are disposed however `body`
    /// completes: normally, by an exception, or by `break`, `continue` or `return`.
    fn with_disposal(
        &mut self,
        is_async: bool,
        body: &mut dyn FnMut(&mut Self) -> CResult<()>,
    ) -> CResult<()> {
        let scope = self.temp(ORIGIN)?;
        self.emit(Instr::UsingScope(scope));
        self.f().using_scopes.push(scope);
        let result = self.protected(body, &mut |this, kind, value| {
            this.dispose_resources(scope, is_async, kind, value)
        });
        self.f().using_scopes.pop();
        result?;
        self.release(scope);
        Ok(())
    }

    /// DisposeResources (ECMA-262 9.11.1.3) for the `using` record in `scope`, as the finalizer
    /// of its protected region: an exception from the region is the first error, an error from a
    /// dispose method or an await replaces it and suppresses it, and the last error is thrown.
    fn dispose_resources(
        &mut self,
        scope: Reg,
        is_async: bool,
        kind: Reg,
        value: Reg,
    ) -> CResult<()> {
        self.emit(Instr::LdaSmi(1));
        self.emit(Instr::StrictEq(kind));
        let no_error = self.emit(Instr::JumpIfFalse(0));
        self.emit(Instr::Ldar(value));
        self.emit(Instr::DisposeError(scope));
        let step = self.pc();
        self.patch(no_error, step);
        let env_reg = self.temp(ORIGIN)?;
        self.emit(Instr::GetEnv(env_reg));
        let start = self.pc();
        let done = self.emit(Instr::DisposeStep { scope, done: 0 });
        if is_async {
            self.emit(Instr::Await);
        }
        self.emit(Instr::Loop(start));
        let end = self.pc();
        let target = self.pc();
        self.emit(Instr::DisposeError(scope));
        self.emit(Instr::Loop(start));
        self.handle(start..end, target, env_reg);
        let finish = self.pc();
        self.patch(done, finish);
        self.emit(Instr::DisposeEnd(scope));
        self.release(env_reg);
        Ok(())
    }

    /// Adds the value in the accumulator, just bound by a `using` declaration, to the innermost
    /// `using` record.
    fn add_disposable(&mut self, is_async: bool) -> CResult<()> {
        let scope =
            *self.f().using_scopes.last().ok_or_else(|| {
                syntax("internal compiler error: using outside its scope", ORIGIN)
            })?;
        self.emit(Instr::AddDisposable { scope, is_async });
        Ok(())
    }

    /// The early errors of one block scope, whose statement lists `bodies` share it. A name may be
    /// declared once, except that sloppy code may repeat a plain function. No `var` in the scope may
    /// declare a name that the scope declares with `let`, `const` or a function.
    fn check_block_scope(&mut self, bodies: &[&[Stmt]]) -> CResult<()> {
        let strict = self.f().is_strict;
        // Each declared name, with `None` for a lexical name and `Some(plain)` for a function.
        let mut declared: Names<Option<bool>> = Names::default();
        for body in bodies {
            for stmt in body.iter() {
                let entries: Vec<(Name, Pos, Option<bool>)> = match stmt {
                    Stmt::Decl(DeclKind::Let | DeclKind::Const, declarators) => {
                        let mut names = Vec::new();
                        for declarator in declarators {
                            declarator.bound_names(&mut names);
                        }
                        names
                            .into_iter()
                            .map(|(name, pos)| (name, pos, None))
                            .collect()
                    }
                    Stmt::Function(function) => match &function.name {
                        Some(name) => vec![(
                            Rc::clone(name),
                            function.pos,
                            Some(!function.is_async && !function.is_generator),
                        )],
                        None => Vec::new(),
                    },
                    _ => Vec::new(),
                };
                for (name, pos, kind) in entries {
                    match declared.get(&name) {
                        None => {
                            declared.insert(name, kind)?;
                        }
                        Some(previous) => {
                            let repeatable =
                                !strict && *previous == Some(true) && kind == Some(true);
                            if !repeatable {
                                return Err(Self::redeclaration(pos));
                            }
                        }
                    }
                }
            }
        }
        let mut vars = Vec::new();
        for body in bodies {
            collect_var_names(body, &mut vars);
        }
        for (name, pos) in &vars {
            if declared.get(name).is_some() {
                return Err(Self::redeclaration(*pos));
            }
        }
        Ok(())
    }

    /// Binds the value in the accumulator to a declaration's target, initializing its bindings.
    fn bind_target(&mut self, target: &Binding, pos: Pos) -> CResult<()> {
        match target {
            Binding::Name(name) => self.store_name(name, pos, true),
            Binding::Pattern(pattern) => self.bind_pattern(pattern, pos),
        }
    }

    /// Destructures the value in the accumulator into the bindings of `pattern`. Array patterns
    /// step the iterator and object patterns read properties; neither closes the iterator early.
    fn bind_pattern(&mut self, pattern: &Pattern, pos: Pos) -> CResult<()> {
        self.bind_pattern_mode(pattern, pos, true)
    }

    /// Binds the accumulator to `pattern`. A declaration initializes its names, and an assignment
    /// (`initialize` false) stores into them, as a plain assignment does.
    fn bind_pattern_mode(&mut self, pattern: &Pattern, pos: Pos, initialize: bool) -> CResult<()> {
        match pattern {
            Pattern::Name(name, pos) => self.store_name(name, *pos, initialize),
            Pattern::Target(target) => self.assign_to_target(target, pos),
            Pattern::Default(target, value) => {
                self.pattern_default(target, value, pos)?;
                self.bind_pattern_mode(target, pos, initialize)
            }
            Pattern::Array(elements, rest) => {
                // The iterator record: the iterator, then its `next` method.
                let iterator = self.temps(2, pos)?;
                let done = self.temp(pos)?;
                let env_reg = self.temp(pos)?;
                self.emit(Instr::GetEnv(env_reg));
                self.emit(Instr::GetIterator { record: iterator });
                self.emit(Instr::LdaFalse);
                self.emit(Instr::Star(done));
                let start = self.pc();
                // A `return` from a `yield` inside the pattern closes the iterator, as leaving a
                // `for`-`of` loop does. The context takes no labels: no jump targets it.
                let open_envs = self.f().open_envs;
                let (depth, try_depth) = (self.depth(), self.f().try_depth);
                self.f().jumps.push(JumpContext {
                    labels: Vec::new(),
                    is_loop: false,
                    is_switch: false,
                    breaks: Vec::new(),
                    continues: Vec::new(),
                    iterator: Some(LoopIterator {
                        iterator,
                        closing: done,
                        is_async: false,
                        skip_when_closing: true,
                        depth,
                        try_depth,
                    }),
                    open_envs,
                });
                for element in elements {
                    let step = Instr::ArrayPatternStep { iterator, done };
                    match element {
                        Some(element) => self.pattern_element(element, &[step], pos, initialize)?,
                        None => {
                            self.emit(step);
                        }
                    }
                }
                if let Some(rest) = rest {
                    let step = Instr::ArrayPatternRest { iterator, done };
                    self.pattern_element(rest, &[step], pos, initialize)?;
                }
                self.f().jumps.pop();
                let end = self.pc();
                // Leaving the pattern with the iterator not done closes it.
                self.emit(Instr::Ldar(done));
                let skip = self.emit(Instr::JumpIfTrue(0));
                self.emit(Instr::IteratorClose { iterator });
                let normal = self.emit(Instr::Jump(0));
                // An exception from the elements closes the iterator too, and rethrows.
                let target = self.pc();
                let exception = self.temp(pos)?;
                self.emit(Instr::Star(exception));
                self.emit(Instr::Ldar(done));
                let rethrow = self.emit(Instr::JumpIfTrue(0));
                self.emit(Instr::IteratorCloseQuietly { iterator });
                let rethrow_pc = self.pc();
                self.patch(rethrow, rethrow_pc);
                self.emit(Instr::Ldar(exception));
                self.emit(Instr::Throw);
                let after = self.pc();
                self.patch(skip, after);
                self.patch(normal, after);
                self.handle(start..end, target, env_reg);
                self.release(iterator);
                Ok(())
            }
            Pattern::Object(properties, rest) => {
                let object = self.temp(pos)?;
                self.emit(Instr::CheckObjectCoercible);
                self.emit(Instr::Star(object));
                // The keys the rest must leave out, gathered as the properties are read.
                let excluded = self.temp(pos)?;
                if rest.is_some() {
                    self.emit(Instr::CreateArray {
                        start: excluded,
                        count: 0,
                    });
                    self.emit(Instr::Star(excluded));
                }
                for (key, target) in properties {
                    match key {
                        PropKey::Named(name) => {
                            let units = super::units(name);
                            if rest.is_some() {
                                let constant = self.string_constant(&units, pos)?;
                                self.emit(Instr::LdaConst(constant));
                                self.emit(Instr::ArrayAppend { array: excluded });
                            }
                            // Numeric names must use integer-indexed [[Get]]. A named
                            // inline-cache lookup misses dense Array/Arguments elements:
                            // an object rest binding such as [...{0: value}] must read the
                            // collected array's index 0, not a named property slot.
                            let index = name.parse::<u32>().ok().filter(|index| {
                                *index != u32::MAX && index.to_string() == name.as_ref()
                            });
                            let key_reg = self.temp(pos)?;
                            let mut steps = [Instr::Ldar(key_reg), Instr::GetKeyed(object)];
                            let read: &[Instr] = if let Some(index) = index {
                                self.number(f64::from(index), pos)?;
                                self.emit(Instr::Star(key_reg));
                                &steps
                            } else {
                                let slot = self.name_slot(name, pos)?;
                                let ic = self.ic(pos)?;
                                steps[0] = Instr::GetNamed {
                                    obj: object,
                                    name: slot,
                                    ic,
                                };
                                &steps[..1]
                            };
                            self.pattern_element(target, read, pos, initialize)?;
                            self.release(key_reg);
                        }
                        PropKey::Spread | PropKey::Private(_) => {
                            return Err(syntax("spread is not a pattern key", pos));
                        }
                        PropKey::Computed(key) => {
                            // The key is converted before the target is evaluated (ECMA-262
                            // PropertyDestructuringAssignmentEvaluation).
                            let key_reg = self.temp(pos)?;
                            self.expr(key)?;
                            self.emit(Instr::ToKey(object));
                            self.emit(Instr::Star(key_reg));
                            if rest.is_some() {
                                self.emit(Instr::Ldar(key_reg));
                                self.emit(Instr::ArrayAppend { array: excluded });
                            }
                            let steps = [Instr::Ldar(key_reg), Instr::GetKeyed(object)];
                            self.pattern_element(target, &steps, pos, initialize)?;
                            self.release(key_reg);
                        }
                    }
                }
                if let Some(rest) = rest {
                    self.emit(Instr::ObjectRest {
                        source: object,
                        excluded,
                    });
                    self.bind_pattern_mode(rest, pos, initialize)?;
                }
                self.release(object);
                Ok(())
            }
        }
    }

    /// Two jumps, to patch, that leave what follows out unless the accumulator is undefined, and
    /// keep its value.
    ///
    /// Only null takes the slower way. An instruction for this test would save it, but one more in
    /// the interpreter loop made ordinary loops run up to 8% more machine instructions.
    fn jumps_if_given(&mut self, pos: Pos) -> CResult<[usize; 2]> {
        let present = self.emit(Instr::JumpIfNotNullish(0));
        let kept = self.temp(pos)?;
        self.emit(Instr::Star(kept));
        self.emit(Instr::LdaUndefined);
        self.emit(Instr::StrictEq(kept));
        self.release(kept);
        let missing = self.emit(Instr::JumpIfTrue(0));
        self.emit(Instr::LdaNull);
        let null = self.emit(Instr::Jump(0));
        let default = self.pc();
        self.patch(missing, default);
        Ok([present, null])
    }

    /// Replaces an undefined accumulator with `value`, evaluated for `target`: an anonymous
    /// function takes the name of the binding it initializes.
    fn pattern_default(&mut self, target: &Pattern, value: &Expr, pos: Pos) -> CResult<()> {
        let given = self.jumps_if_given(pos)?;
        match target {
            Pattern::Name(name, _) => self.named_expr(value, name)?,
            _ => self.expr(value)?,
        }
        let end = self.pc();
        for jump in given {
            self.patch(jump, end);
        }
        Ok(())
    }

    /// One element of an array or object pattern: `steps` read its value into the accumulator.
    /// A property reference target is evaluated before the read (ECMA-262 13.15.5.5
    /// AssignmentElement step 1, 13.15.5.6 step 1), and stored to after it and the default.
    fn pattern_element(
        &mut self,
        element: &Pattern,
        steps: &[Instr],
        pos: Pos,
        initialize: bool,
    ) -> CResult<()> {
        // Inside `with`, a name is resolved before the value is read (ECMA-262
        // KeyedBindingInitialization and IteratorBindingInitialization step 1).
        let named = match element {
            Pattern::Name(name, name_pos) => Some((name, *name_pos, None)),
            Pattern::Default(inner, value) => match &**inner {
                Pattern::Name(name, name_pos) => Some((name, *name_pos, Some((&**inner, value)))),
                _ => None,
            },
            _ => None,
        };
        let named = named.filter(|(name, _, _)| !self.with_scopes_for(name).is_empty());
        if let Some((name, name_pos, default)) = named {
            let object = self.resolve_reference(name, name_pos)?;
            self.emit_steps(steps);
            if let Some((inner, value)) = default {
                self.pattern_default(inner, value, pos)?;
            }
            self.store_reference(name, name_pos, object)?;
            if let Some(object) = object {
                self.release(object);
            }
            return Ok(());
        }
        let (target, default) = match element {
            Pattern::Target(target) => (&**target, None),
            Pattern::Default(inner, value) => match &**inner {
                Pattern::Target(target) => (&**target, Some(value)),
                _ => {
                    self.emit_steps(steps);
                    return self.bind_pattern_mode(element, pos, initialize);
                }
            },
            _ => {
                self.emit_steps(steps);
                return self.bind_pattern_mode(element, pos, initialize);
            }
        };
        let mark = self.f().next_reg;
        let obj = self.temp(pos)?;
        let key = self.temp(pos)?;
        // A super reference keeps `this` in `obj` and the super base in `super_base`.
        let mut super_base = None;
        match target {
            Expr::SuperMember(key_expr, _) => {
                self.load_name(THIS, pos)?;
                self.emit(Instr::Star(obj));
                let home_reg = self.temp(pos)?;
                self.load_name(HOME, pos)?;
                self.emit(Instr::Star(home_reg));
                self.expr(key_expr)?;
                self.emit(Instr::Star(key));
                self.emit(Instr::SuperBase {
                    home: home_reg,
                    proto: home_reg,
                });
                super_base = Some(home_reg);
            }
            Expr::PrivateMember(member) => {
                let (object, name) = &**member;
                self.expr(object)?;
                self.emit(Instr::Star(obj));
                self.load_name(name, pos)?;
                self.emit(Instr::Star(key));
            }
            Expr::Member(member) => {
                let (object, _) = &**member;
                self.expr(object)?;
                self.emit(Instr::Star(obj));
            }
            Expr::Index(object, key_expr) => {
                self.expr(object)?;
                self.emit(Instr::Star(obj));
                self.expr(key_expr)?;
                self.emit(Instr::Star(key));
            }
            _ => return Err(syntax("invalid assignment target", pos)),
        }
        self.emit_steps(steps);
        if let Some(value) = default {
            self.pattern_default(element, value, pos)?;
        }
        match target {
            Expr::SuperMember(..) => {
                let proto = super_base.ok_or_else(|| syntax("invalid assignment target", pos))?;
                self.emit(Instr::SetSuper {
                    proto,
                    key,
                    this: obj,
                });
            }
            Expr::PrivateMember(..) => {
                self.emit(Instr::SetPrivate { obj, key });
            }
            Expr::Member(member) => {
                let (_, name) = &**member;
                let name = self.name_slot(name, pos)?;
                let ic = self.ic(pos)?;
                self.emit(Instr::SetNamed { obj, name, ic });
            }
            _ => {
                self.emit(Instr::SetKeyed { obj, key });
            }
        }
        self.release(mark);
        Ok(())
    }

    fn emit_steps(&mut self, steps: &[Instr]) {
        for &step in steps {
            self.emit(step);
        }
    }

    /// Assigns the accumulator to a member or index expression, the last step of an assignment
    /// pattern. The object and key are evaluated once the value is known.
    fn assign_to_target(&mut self, target: &Expr, pos: Pos) -> CResult<()> {
        let value = self.temp(pos)?;
        self.emit(Instr::Star(value));
        match target {
            Expr::PrivateMember(member) => {
                let (object, name) = &**member;
                self.expr(object)?;
                let obj = self.temp(pos)?;
                self.emit(Instr::Star(obj));
                self.load_name(name, pos)?;
                let key = self.temp(pos)?;
                self.emit(Instr::Star(key));
                self.emit(Instr::Ldar(value));
                self.emit(Instr::SetPrivate { obj, key });
            }
            Expr::Member(member) => {
                let (object, name) = &**member;
                self.expr(object)?;
                let obj = self.temp(pos)?;
                self.emit(Instr::Star(obj));
                self.emit(Instr::Ldar(value));
                let name = self.name_slot(name, pos)?;
                let ic = self.ic(pos)?;
                self.emit(Instr::SetNamed { obj, name, ic });
            }
            Expr::Index(object, key) => {
                self.expr(object)?;
                let obj = self.temp(pos)?;
                self.emit(Instr::Star(obj));
                self.expr(key)?;
                let key_reg = self.temp(pos)?;
                self.emit(Instr::Star(key_reg));
                self.emit(Instr::Ldar(value));
                self.emit(Instr::SetKeyed { obj, key: key_reg });
            }
            Expr::SuperMember(key, _) => self.store_super_from(value, key, pos)?,
            _ => return Err(syntax("invalid assignment target", pos)),
        }
        self.release(value);
        Ok(())
    }

    /// Stores register `value` into `super[key]`: `this`, the home object and the key are read
    /// in that order, then the value is set with `this` as the receiver.
    fn store_super_from(&mut self, value: Reg, key: &Expr, pos: Pos) -> CResult<()> {
        let mark = self.f().next_reg;
        let this = self.temp(pos)?;
        self.load_name(THIS, pos)?;
        self.emit(Instr::Star(this));
        let home = self.temp(pos)?;
        self.load_name(HOME, pos)?;
        self.emit(Instr::Star(home));
        let key_reg = self.temp(pos)?;
        self.expr(key)?;
        self.emit(Instr::Star(key_reg));
        let proto = self.temp(pos)?;
        self.emit(Instr::SuperBase { home, proto });
        self.emit(Instr::Ldar(value));
        self.emit(Instr::SetSuper {
            proto,
            key: key_reg,
            this,
        });
        self.release(mark);
        Ok(())
    }

    /// `#name in object`: whether the object has the private name.
    fn private_in(&mut self, name: &Expr, object: &Expr) -> CResult<()> {
        let Expr::PrivateName(name) = name else {
            return Err(syntax("a private name is only valid before `in`", ORIGIN));
        };
        let mark = self.f().next_reg;
        self.expr(object)?;
        let target = self.temp(ORIGIN)?;
        self.emit(Instr::Star(target));
        self.load_name(name, ORIGIN)?;
        let key = self.temp(ORIGIN)?;
        self.emit(Instr::Star(key));
        self.emit(Instr::Ldar(target));
        self.emit(Instr::PrivateIn { key });
        self.release(mark);
        Ok(())
    }

    /// Evaluates `value` for a binding of `name`. An anonymous function takes the name, as the
    /// spec's NamedEvaluation gives it.
    /// The closure of a getter or setter, named `get key` or `set key`: from the key's text when
    /// it is a name, and at run time from the property key in `key_reg` when it is computed.
    fn accessor_closure(
        &mut self,
        function: &Rc<FunctionNode>,
        setter: bool,
        key: &PropKey,
        key_reg: Reg,
    ) -> CResult<()> {
        let prefix = if setter { "set " } else { "get " };
        match key {
            PropKey::Named(name) => {
                let units: Rc<[u16]> = prefix
                    .encode_utf16()
                    .chain(name.encode_utf16())
                    .collect::<Vec<u16>>()
                    .into();
                self.function_closure_named(function, false, false, Some(units))
            }
            _ => {
                self.function_closure(function, false, false)?;
                self.emit(Instr::SetFunctionName {
                    key: key_reg,
                    prefix: if setter { 2 } else { 1 },
                });
                Ok(())
            }
        }
    }

    fn named_expr(&mut self, value: &Expr, name: &str) -> CResult<()> {
        // An anonymous default export is named `default` (ECMA-262 16.2.3.7).
        let name = if name == crate::ast::DEFAULT_EXPORT {
            "default"
        } else {
            name
        };
        match value {
            Expr::Function(function) if function.name.is_none() => {
                let units = super::units(name);
                self.function_closure_named(function, false, false, Some(units))
            }
            Expr::Class(class) if class.name.is_none() => {
                let units = super::units(name);
                self.class_named(class, Some(units))
            }
            _ => self.expr(value),
        }
    }

    fn declarators(&mut self, kind: DeclKind, declarators: &[Declarator]) -> CResult<()> {
        for declarator in declarators {
            // Inside `with`, a `var` initializer writes to the object that provides the name
            // when the reference is resolved, before the value is evaluated.
            if let (Some(init), DeclKind::Var, Binding::Name(name)) =
                (&declarator.init, kind, &declarator.target)
            {
                if let Some(object) = self.resolve_reference(name, declarator.pos)? {
                    self.named_expr(init, name)?;
                    self.store_reference(name, declarator.pos, Some(object))?;
                    self.release(object);
                    continue;
                }
            }
            match (&declarator.init, kind) {
                (Some(init), _) => {
                    match &declarator.target {
                        Binding::Name(name) => self.named_expr(init, name)?,
                        Binding::Pattern(_) => self.expr(init)?,
                    }
                    self.bind_target(&declarator.target, declarator.pos)?;
                    if declarator.dispose != Dispose::None {
                        self.add_disposable(declarator.dispose == Dispose::Async)?;
                    }
                }
                (None, DeclKind::Let) => {
                    self.emit(Instr::LdaUndefined);
                    self.bind_target(&declarator.target, declarator.pos)?;
                }
                (None, _) => {}
            }
        }
        Ok(())
    }

    fn stmt(&mut self, stmt: &Stmt) -> CResult<()> {
        if self.stack.exhausted() {
            return Err(syntax(crate::parser::NESTING_TOO_DEEP, ORIGIN));
        }
        self.poll(ORIGIN)?;
        // These statements complete with undefined when their body produces no value, so the
        // completion of an earlier statement does not survive them.
        if matches!(
            stmt,
            Stmt::If(..)
                | Stmt::With(..)
                | Stmt::While(..)
                | Stmt::DoWhile(..)
                | Stmt::For(_)
                | Stmt::ForIn(_)
                | Stmt::Try(_)
        ) {
            self.reset_completion();
        }
        match stmt {
            Stmt::Decl(kind, declarators) => self.declarators(*kind, declarators),
            Stmt::Expr(expr) => {
                if let Some(completion) = self.f().completion {
                    self.expr(expr)?;
                    self.emit(Instr::Star(completion));
                } else {
                    self.effect(expr)?;
                }
                Ok(())
            }
            Stmt::Block(body) => self.block(body, ORIGIN),
            Stmt::If(test, consequent, alternate) => {
                let to_else = self.branch_unless(test)?;
                self.stmt(consequent)?;
                if let Some(alternate) = alternate {
                    let to_end = self.emit(Instr::Jump(0));
                    let else_pc = self.pc();
                    self.patch(to_else, else_pc);
                    self.stmt(alternate)?;
                    let end = self.pc();
                    self.patch(to_end, end);
                } else {
                    let end = self.pc();
                    self.patch(to_else, end);
                }
                Ok(())
            }
            Stmt::With(object, body, pos) => {
                if self.f().is_strict {
                    return Err(SourceError::at(
                        SourceErrorKind::Syntax,
                        "strict mode code may not include a with statement",
                        pos.offset,
                    ));
                }
                self.expr(object)?;
                self.emit(Instr::ToObject);
                let reg = self.temp(*pos)?;
                self.emit(Instr::Star(reg));
                // The object lives in a hidden binding that closures in the body can reach.
                let name: Name = Rc::from(format!("%with{}", self.with_count));
                self.with_count += 1;
                self.f().captured.insert(Rc::clone(&name));
                let decl = Decl::new(Rc::clone(&name), BindingKind::Var, *pos, Source::Reg(reg));
                self.open_scope(vec![decl], *pos)?;
                let fn_index = self.fns.len() - 1;
                let scope_index = self.f().scopes.len() - 1;
                self.with_scopes.push(WithScope {
                    name,
                    fn_index,
                    scope_index,
                });
                self.stmt(body)?;
                self.with_scopes.pop();
                self.close_scope();
                self.release(reg);
                Ok(())
            }
            Stmt::While(test, body) => {
                let start = self.pc();
                let exit = self.branch_unless(test)?;
                self.push_jump_context(true);
                self.stmt(body)?;
                self.emit(Instr::Loop(start));
                let end = self.pc();
                self.patch(exit, end);
                self.pop_jump_context(start, end);
                Ok(())
            }
            Stmt::DoWhile(body, test) => {
                let start = self.pc();
                self.push_jump_context(true);
                self.stmt(body)?;
                let continue_pc = self.pc();
                let exit = self.branch_unless(test)?;
                self.emit(Instr::Loop(start));
                let end = self.pc();
                self.patch(exit, end);
                self.pop_jump_context(continue_pc, end);
                Ok(())
            }
            Stmt::For(node) => {
                let dispose = match &node.init {
                    Some(ForInit::Decl(_, declarators)) => declarators
                        .first()
                        .map_or(Dispose::None, |declarator| declarator.dispose),
                    _ => Dispose::None,
                };
                let mut compile = |this: &mut Self| {
                    this.for_loop(
                        node.init.as_ref(),
                        node.test.as_ref(),
                        node.update.as_ref(),
                        &node.body,
                    )
                };
                // A loop that declares `using` bindings disposes them once it completes.
                match dispose {
                    Dispose::None => compile(self),
                    dispose => self.with_disposal(dispose == Dispose::Async, &mut compile),
                }
            }
            Stmt::Return(Some(value)) if self.in_tail_position() => self.tail_return(value),
            Stmt::Return(value) => {
                match value {
                    Some(value) => {
                        self.expr(value)?;
                        if self.f().async_generator {
                            self.emit(Instr::Await);
                        }
                    }
                    None => {
                        self.emit(Instr::LdaUndefined);
                    }
                }
                self.return_value()
            }
            Stmt::Break(label, pos) => self.jump_out(label.as_ref(), true, *pos),
            Stmt::Continue(label, pos) => self.jump_out(label.as_ref(), false, *pos),
            Stmt::Throw(value) => {
                self.expr(value)?;
                self.emit(Instr::Throw);
                Ok(())
            }
            Stmt::Try(node) => match (&node.handler, &node.finalizer) {
                (_, Some(finalizer)) => self.try_finally(node, finalizer),
                (Some(handler), None) => self.try_catch(&node.block, node.param.as_ref(), handler),
                (None, None) => self.block(&node.block, ORIGIN),
            },
            Stmt::Switch(node) => self.switch(node),
            Stmt::ForIn(node) => self.for_in(node),
            Stmt::Function(function) if function.annex_b.get() => {
                let Some(name) = &function.name else {
                    return Ok(());
                };
                self.load_name(name, function.pos)?;
                self.store_var_scoped(name, function.pos, false)
            }
            Stmt::Function(_) | Stmt::Empty => Ok(()),
            Stmt::Labeled(name, body) => {
                self.f().pending_labels.push(Rc::clone(name));
                if matches!(
                    &**body,
                    Stmt::While(..)
                        | Stmt::DoWhile(..)
                        | Stmt::For(_)
                        | Stmt::ForIn(_)
                        | Stmt::Labeled(..)
                ) {
                    self.stmt(body)
                } else {
                    self.push_jump_context(false);
                    self.stmt(body)?;
                    let end = self.pc();
                    self.pop_jump_context(end, end);
                    Ok(())
                }
            }
        }
    }

    /// Starts the jump context of a `for`-`of` loop, which records the iterator that a jump out of
    /// the loop closes.
    fn push_iterator_context(&mut self, loop_iterator: LoopIterator) {
        self.push_jump_context(true);
        if let Some(context) = self.f().jumps.last_mut() {
            context.iterator = Some(loop_iterator);
        }
    }

    fn push_jump_context(&mut self, is_loop: bool) {
        self.push_context(is_loop, false);
    }

    fn push_context(&mut self, is_loop: bool, is_switch: bool) {
        let state = self.f();
        let labels = core::mem::take(&mut state.pending_labels);
        let open_envs = state.open_envs;
        state.jumps.push(JumpContext {
            labels,
            is_loop,
            is_switch,
            breaks: Vec::new(),
            continues: Vec::new(),
            iterator: None,
            open_envs,
        });
    }

    fn pop_jump_context(&mut self, continue_target: u32, break_target: u32) {
        let Some(context) = self.f().jumps.pop() else {
            return;
        };
        for at in context.breaks {
            self.patch(at, break_target);
        }
        for at in context.continues {
            self.patch(at, continue_target);
        }
    }

    fn jump_out(&mut self, label: Option<&Name>, is_break: bool, pos: Pos) -> CResult<()> {
        let index = self.f().jumps.iter().rposition(|context| match label {
            Some(label) => context.labels.contains(label) && (is_break || context.is_loop),
            None => context.is_loop || (is_break && context.is_switch),
        });
        let Some(index) = index else {
            return Err(syntax("illegal break or continue target", pos));
        };
        // A target that opened before the innermost `try` leaves its `finally` block, which runs
        // first. The loops inside that `try` close now, and the rest close when the jump is
        // replayed after the block.
        let boundary = self.f().finallies.last().map(|context| context.jump_depth);
        if let Some(boundary) = boundary.filter(|boundary| index < *boundary) {
            let loops = self.exited_loops(index, is_break, boundary);
            self.close_loops(&loops);
            let escape = Escape::Jump {
                label: label.cloned(),
                is_break,
                pos,
            };
            return self.leave_through_finally(escape);
        }
        let loops = self.exited_loops(index, is_break, 0);
        self.close_loops(&loops);
        let pops = self.f().open_envs - self.f().jumps[index].open_envs;
        for _ in 0..pops {
            self.emit(Instr::PopEnv);
        }
        let at = self.emit(Instr::Jump(0));
        let context = &mut self.f().jumps[index];
        if is_break {
            push(&mut context.breaks, at)?;
        } else {
            push(&mut context.continues, at)?;
        }
        Ok(())
    }

    /// The `for`-`of` loops that a jump to the context at `index` leaves, from context `from`
    /// outward, innermost first. A `break` also leaves the loop it targets.
    fn exited_loops(&mut self, index: usize, is_break: bool, from: usize) -> Vec<LoopIterator> {
        let jumps = &self.f().jumps;
        let mut targets: Vec<usize> = ((index + 1)..jumps.len()).rev().collect();
        if is_break {
            targets.push(index);
        }
        targets
            .into_iter()
            .filter(|&target| target >= from)
            .filter_map(|target| jumps[target].iterator)
            .collect()
    }

    /// The `for`-`of` loops at context `from` or outward, innermost first.
    fn loops_from(&mut self, from: usize) -> Vec<LoopIterator> {
        let jumps = &self.f().jumps;
        (from..jumps.len())
            .rev()
            .filter_map(|target| jumps[target].iterator)
            .collect()
    }

    /// Closes the iterators of the loops that a jump leaves, innermost first. Each loop's flag is
    /// set first, so its handler does not close the iterator again when `return` throws. An async
    /// loop awaits the result of `return`.
    fn close_loops(&mut self, loops: &[LoopIterator]) {
        for (index, loop_iterator) in loops.iter().enumerate() {
            let LoopIterator {
                iterator,
                closing,
                is_async,
                skip_when_closing,
                depth,
                try_depth,
            } = *loop_iterator;
            let start = self.pc();
            let done = skip_when_closing.then(|| {
                self.emit(Instr::Ldar(closing));
                self.emit(Instr::JumpIfTrue(0))
            });
            self.emit(Instr::LdaTrue);
            self.emit(Instr::Star(closing));
            if is_async {
                let skip = self.emit(Instr::AsyncIteratorReturn { iterator, skip: 0 });
                self.emit(Instr::Await);
                self.emit(Instr::IteratorResultCheck);
                let after = self.pc();
                self.patch(skip, after);
            } else {
                self.emit(Instr::IteratorClose { iterator });
            }
            if let Some(done) = done {
                let after = self.pc();
                self.patch(done, after);
            }
            // A `try` block or another loop that the jump leaves as well has a handler, which must
            // not get the errors of this close.
            if index > 0 || self.f().try_depth > try_depth {
                let end = self.pc();
                self.add_handler(Handler {
                    start,
                    end,
                    target: Handler::CLOSE,
                    env_reg: 0,
                    depth,
                });
            }
        }
    }

    /// How many jump contexts are open. The nesting that the parser allows is far below 65,535.
    fn depth(&mut self) -> u16 {
        self.f().jumps.len().min(usize::from(u16::MAX)) as u16
    }

    /// If there is no memory for it, the end of the unit reports that.
    fn add_handler(&mut self, handler: Handler) {
        if push(&mut self.f().handlers, handler).is_err() {
            self.out_of_memory = true;
        }
    }

    /// Sends exceptions from the instructions in `region` to `target`, with the environment that
    /// `env_reg` holds. The handler counts as nested in the jump contexts that are open now.
    fn handle(&mut self, region: core::ops::Range<u32>, target: u32, env_reg: Reg) {
        let depth = self.depth();
        self.add_handler(Handler {
            start: region.start,
            end: region.end,
            target,
            env_reg,
            depth,
        });
    }

    /// `for (target in object)`. The keys are snapshotted when the loop starts, and a key that
    /// is deleted before its turn is skipped. A `let` or `const` binding is one scope for the
    /// whole loop, so closures in the body share it, unlike the per-iteration spec binding.
    fn for_in(&mut self, node: &ForInStmt) -> CResult<()> {
        let mark = self.f().next_reg;
        if let Some(init) = &node.init {
            self.expr(init)?;
        }
        // The head expression sees the loop's lexical names in their dead zone (ECMA-262
        // 14.7.5.6 ForIn/OfHeadEvaluation step 2).
        let mut head_names = Vec::new();
        match &node.target {
            ForInTarget::Decl(DeclKind::Let | DeclKind::Const, name, pos) => {
                head_names.push((Rc::clone(name), *pos));
            }
            ForInTarget::Pattern(DeclKind::Let | DeclKind::Const, pattern) => {
                pattern.bound_names(&mut head_names);
            }
            _ => {}
        }
        let head_scope = !head_names.is_empty();
        if head_scope {
            let decls = head_names
                .into_iter()
                .map(|(name, pos)| {
                    let mut decl = Decl::new(name, BindingKind::Let, pos, Source::Fresh);
                    decl.initialized_at = u32::MAX;
                    decl
                })
                .collect();
            self.open_scope(decls, ORIGIN)?;
        }
        self.expr(&node.object)?;
        if head_scope {
            self.close_scope();
        }
        let sync_of = node.of && !node.is_await;
        // A sync `for`-`of` keeps an iterator record: the iterator, then its `next` method.
        let state = self.temps(if sync_of { 2 } else { 1 }, ORIGIN)?;
        if sync_of {
            self.emit(Instr::GetIterator { record: state });
        } else {
            self.emit(if node.is_await {
                Instr::AsyncIterator
            } else {
                Instr::ForInStart
            });
            self.emit(Instr::Star(state));
        }
        // A `for`-`of` loop closes its iterator when it exits early. The flag records that a close
        // has begun, so that its handler does not close the iterator again.
        let closing = if node.of {
            let closing = self.temp(ORIGIN)?;
            self.emit(Instr::LdaFalse);
            self.emit(Instr::Star(closing));
            Some(closing)
        } else {
            None
        };
        // A `for await` loop reads its `next` method once, as GetIterator does, and calls it
        // through a window whose first slot is the iterator.
        let await_next = if node.is_await {
            let next = self.temp(ORIGIN)?;
            let name = self.name_slot("next", ORIGIN)?;
            let ic = self.ic(ORIGIN)?;
            self.emit(Instr::GetNamed {
                obj: state,
                name,
                ic,
            });
            self.emit(Instr::Star(next));
            Some((next, self.temp(ORIGIN)?))
        } else {
            None
        };
        let mut decls = Vec::new();
        if let ForInTarget::Decl(kind @ (DeclKind::Let | DeclKind::Const), name, pos) = &node.target
        {
            let binding = if *kind == DeclKind::Let {
                BindingKind::Let
            } else {
                BindingKind::Const
            };
            decls.push(Decl::new(Rc::clone(name), binding, *pos, Source::Fresh));
        }
        if let ForInTarget::Pattern(kind @ (DeclKind::Let | DeclKind::Const), pattern) =
            &node.target
        {
            let binding = if *kind == DeclKind::Let {
                BindingKind::Let
            } else {
                BindingKind::Const
            };
            let mut names = Vec::new();
            pattern.bound_names(&mut names);
            for (name, pos) in names {
                decls.push(
                    Decl::new(name, binding, pos, Source::Fresh).checked_unless_name(pattern),
                );
            }
        }
        let scoped = !decls.is_empty();
        let mut clone_iteration_env = false;
        let mut iteration_lexicals = Vec::new();
        if scoped {
            self.open_scope(decls, ORIGIN)?;
            if let Some(scope) = self.f().scopes.last() {
                clone_iteration_env = scope.env_level.is_some();
                // An uncaptured simple name is immediately overwritten, but a
                // destructuring default can read a later binding before it is set.
                if clone_iteration_env
                    || matches!(
                        &node.target,
                        ForInTarget::Pattern(DeclKind::Let | DeclKind::Const, _)
                    )
                {
                    iteration_lexicals.extend(
                        scope
                            .bindings
                            .iter()
                            .filter(|binding| {
                                matches!(binding.kind, BindingKind::Let | BindingKind::Const)
                            })
                            .map(|binding| binding.loc),
                    );
                }
            }
        }
        // The body's handler restores the loop's environment, which is the one in place here.
        let env_reg = match closing {
            Some(_) => {
                let env_reg = self.temp(ORIGIN)?;
                self.emit(Instr::GetEnv(env_reg));
                Some(env_reg)
            }
            None => None,
        };
        let start = self.pc();
        let exit = if let Some((next, window)) = await_next {
            self.emit(Instr::Ldar(state));
            self.emit(Instr::Star(window));
            self.emit(Instr::Call {
                callee: next,
                args: window,
                argc: 0,
            });
            self.emit(Instr::Await);
            self.emit(Instr::AsyncIteratorResult { exit: 0 })
        } else if node.of {
            self.emit(Instr::IteratorNext {
                iterator: state,
                exit: 0,
            })
        } else {
            self.emit(Instr::ForInNext { state, exit: 0 })
        };
        let region_start = self.pc();
        let (depth, try_depth) = (self.depth(), self.f().try_depth);
        if node.dispose == Dispose::None {
            self.bind_for_in_target(&node.target)?;
        }
        match closing {
            Some(closing) => self.push_iterator_context(LoopIterator {
                iterator: state,
                closing,
                is_async: node.is_await,
                skip_when_closing: false,
                depth,
                try_depth,
            }),
            None => self.push_jump_context(true),
        }
        if node.dispose == Dispose::None {
            self.stmt(&node.body)?;
        } else {
            // Each value of `for (using x of …)` is disposed after its iteration, before the
            // loop continues or the iterator is closed (ECMA-262 14.7.5.7 step 6.j-l).
            let is_async = node.dispose == Dispose::Async;
            self.with_disposal(is_async, &mut |this| {
                this.bind_for_in_target(&node.target)?;
                this.add_disposable(is_async)?;
                this.stmt(&node.body)
            })?;
        }
        let continue_pc = self.pc();
        if clone_iteration_env {
            // Keep the preceding iteration's closure captures intact. The clone
            // has the same parent, rather than nesting a new environment each time.
            self.emit(Instr::CloneEnv);
        }
        self.reset_lexical_bindings(&iteration_lexicals);
        let region_end = self.pc();
        self.emit(Instr::Loop(start));
        let mut end = self.pc();
        if let (Some(closing), Some(env_reg)) = (closing, env_reg) {
            // An exception from the binding or the body closes the iterator, unless a close has
            // already begun, and then rethrows. An error from `next` is not covered: it leaves the
            // iterator done.
            let target = self.pc();
            let exception = self.temp(ORIGIN)?;
            self.emit(Instr::Star(exception));
            self.emit(Instr::Ldar(closing));
            let skip_close = self.emit(Instr::JumpIfTrue(0));
            // The close here drops its own error, and an async one awaits its `return` result.
            let quiet_start = self.pc();
            let pending_return = if node.is_await {
                let at = self.emit(Instr::AsyncIteratorReturn {
                    iterator: state,
                    skip: 0,
                });
                self.emit(Instr::Await);
                Some(at)
            } else {
                self.emit(Instr::IteratorCloseQuietly { iterator: state });
                None
            };
            let quiet_end = self.pc();
            if let Some(at) = pending_return {
                self.patch(at, quiet_end);
            }
            let rethrow = self.pc();
            self.patch(skip_close, rethrow);
            self.emit(Instr::Ldar(exception));
            self.emit(Instr::Throw);
            end = self.pc();
            self.release(exception);
            self.handle(region_start..region_end, target, env_reg);
            if let Some(own) = self.f().handlers.last_mut() {
                // The context of the loop itself is still open.
                own.depth = depth;
            }
            if node.is_await {
                self.handle(quiet_start..quiet_end, rethrow, env_reg);
            }
        }
        self.patch(exit, end);
        self.pop_jump_context(continue_pc, end);
        if scoped {
            self.close_scope();
        }
        self.release(mark);
        Ok(())
    }

    /// Stores the key in the accumulator into the target of a `for`-`in` loop. The key is kept
    /// in a register while the target's object and key expressions are evaluated.
    fn bind_for_in_target(&mut self, target: &ForInTarget) -> CResult<()> {
        match target {
            ForInTarget::Decl(_, name, pos) => self.store_name(name, *pos, true)?,
            ForInTarget::Pattern(_, pattern) => self.bind_pattern(pattern, ORIGIN)?,
            ForInTarget::Destructure(pattern) => self.bind_pattern_mode(pattern, ORIGIN, false)?,
            ForInTarget::Target(Expr::Ident(name, pos)) => self.store_name(name, *pos, false)?,
            ForInTarget::Target(call @ Expr::Call(_)) => self.assign_to_call(call)?,
            ForInTarget::Target(Expr::Member(member)) => {
                let (object, name) = &**member;
                let mark = self.f().next_reg;
                let key = self.temp(ORIGIN)?;
                self.emit(Instr::Star(key));
                let obj = self.temp(ORIGIN)?;
                self.expr(object)?;
                self.emit(Instr::Star(obj));
                self.emit(Instr::Ldar(key));
                let name = self.name_slot(name, ORIGIN)?;
                let ic = self.ic(ORIGIN)?;
                self.emit(Instr::SetNamed { obj, name, ic });
                self.release(mark);
            }
            ForInTarget::Target(Expr::PrivateMember(member)) => {
                let (object, name) = &**member;
                let mark = self.f().next_reg;
                let key = self.temp(ORIGIN)?;
                self.emit(Instr::Star(key));
                let obj = self.temp(ORIGIN)?;
                self.expr(object)?;
                self.emit(Instr::Star(obj));
                self.load_name(name, ORIGIN)?;
                let name_reg = self.temp(ORIGIN)?;
                self.emit(Instr::Star(name_reg));
                self.emit(Instr::Ldar(key));
                self.emit(Instr::SetPrivate { obj, key: name_reg });
                self.release(mark);
            }
            ForInTarget::Target(Expr::Index(object, index)) => {
                let mark = self.f().next_reg;
                let key = self.temp(ORIGIN)?;
                self.emit(Instr::Star(key));
                let obj = self.temp(ORIGIN)?;
                self.expr(object)?;
                self.emit(Instr::Star(obj));
                let index_reg = self.temp(ORIGIN)?;
                self.expr(index)?;
                self.emit(Instr::Star(index_reg));
                self.emit(Instr::Ldar(key));
                self.emit(Instr::SetKeyed {
                    obj,
                    key: index_reg,
                });
                self.release(mark);
            }
            ForInTarget::Target(Expr::SuperMember(key_expr, pos)) => {
                let mark = self.f().next_reg;
                let key = self.temp(*pos)?;
                self.emit(Instr::Star(key));
                self.store_super_from(key, key_expr, *pos)?;
                self.release(mark);
            }
            ForInTarget::Target(_) => return Err(syntax("invalid assignment target", ORIGIN)),
        }
        Ok(())
    }

    /// Case tests run in source order, skipping `default`, which matches the spec's A-then-B
    /// clause order. Bodies follow in source order so a clause without `break` falls through.
    fn switch(&mut self, node: &SwitchStmt) -> CResult<()> {
        self.expr(&node.discriminant)?;
        let mark = self.f().next_reg;
        let discriminant = self.temp(ORIGIN)?;
        self.emit(Instr::Star(discriminant));
        if let Some(completion) = self.f().completion {
            self.emit(Instr::LdaUndefined);
            self.emit(Instr::Star(completion));
        }
        // The case block is one scope, and its early errors are those of any block scope.
        let bodies: Vec<&[Stmt]> = node.cases.iter().map(|case| case.body.as_slice()).collect();
        self.check_block_scope(&bodies)?;
        let mut decls = Vec::new();
        for case in &node.cases {
            Self::lexical_decls(&case.body, &mut decls, true)?;
        }
        for decl in &mut decls {
            decl.unordered = true;
        }
        let scoped = !decls.is_empty();
        if scoped {
            self.open_scope(decls, ORIGIN)?;
            for case in &node.cases {
                self.hoist_functions(&case.body)?;
            }
        }
        self.push_context(false, true);
        let mut matches = Vec::new();
        let mut default = None;
        let mut tables = Vec::new();
        let mut tabled = 0;
        for (index, case) in node.cases.iter().enumerate() {
            if index >= tabled {
                let run = self.constant_cases(&node.cases[index..])?;
                if run.len() >= LEAST_CASES {
                    tabled = index + run.last().map_or(0, |&(_, last)| last) + 1;
                    // A switch in one of the bodies has a table after this one.
                    let table = self.f().switches.len();
                    self.f().switches.push(SwitchTable::new(Vec::new()));
                    self.emit(Instr::Ldar(discriminant));
                    self.emit(Instr::Switch(table as u32));
                    tables.push((table, index, run));
                }
            }
            match &case.test {
                Some(_) if index < tabled => {}
                Some(test) => {
                    self.expr(test)?;
                    self.emit(Instr::StrictEq(discriminant));
                    push(&mut matches, (self.emit(Instr::JumpIfTrue(0)), index))?;
                }
                None => default = Some(index),
            }
        }
        let to_fallback = self.emit(Instr::Jump(0));
        let mut body_starts = Vec::with_capacity(node.cases.len());
        for case in &node.cases {
            body_starts.push(self.pc());
            for stmt in &case.body {
                self.stmt(stmt)?;
            }
        }
        let end = self.pc();
        for (at, index) in matches {
            self.patch(at, body_starts[index]);
        }
        for (table, first, run) in tables {
            // The cases with their targets, and what `SwitchTable::new` makes of them.
            let bytes = run.len() * 2 * size_of::<(u64, CaseKey, u32)>();
            crate::string::room(bytes).ok_or_else(SourceError::out_of_memory)?;
            let cases = run
                .into_iter()
                .map(|(key, index)| (key, body_starts[first + index]))
                .collect();
            self.f().switches[table] = SwitchTable::new(cases);
        }
        self.patch(to_fallback, default.map_or(end, |index| body_starts[index]));
        self.pop_jump_context(end, end);
        if scoped {
            self.close_scope();
        }
        self.release(mark);
        Ok(())
    }

    /// The constant tests at the start of `cases`, with the places of their cases. A `default`
    /// between them does not end them.
    fn constant_cases(&mut self, cases: &[SwitchCase]) -> CResult<Vec<(CaseKey, usize)>> {
        let mut keys = Vec::new();
        for (index, case) in cases.iter().enumerate() {
            let key = match &case.test {
                None => continue,
                Some(Expr::Str(units, _)) => {
                    let constant = self.wide_string_constant(units, ORIGIN)?;
                    CaseKey::Text(Rc::clone(units), constant)
                }
                Some(test) => match whole_number(test) {
                    Some(number) => CaseKey::Number(number),
                    None => break,
                },
            };
            push(&mut keys, (key, index))?;
        }
        Ok(keys)
    }

    fn for_loop(
        &mut self,
        init: Option<&ForInit>,
        test: Option<&Expr>,
        update: Option<&Expr>,
        body: &Stmt,
    ) -> CResult<()> {
        let mut scoped = false;
        let mut per_iteration = false;
        match init {
            Some(ForInit::Decl(kind @ (DeclKind::Let | DeclKind::Const), declarators)) => {
                let binding_kind = if *kind == DeclKind::Let {
                    BindingKind::Let
                } else {
                    BindingKind::Const
                };
                let decls = declarators
                    .iter()
                    .flat_map(|d| {
                        let mut names = Vec::new();
                        d.bound_names(&mut names);
                        names
                            .into_iter()
                            .map(move |(name, pos)| {
                                let mut decl = Decl::new(name, binding_kind, pos, Source::Fresh);
                                decl.initialized_at = d.end;
                                decl
                            })
                            .collect::<Vec<_>>()
                    })
                    .collect();
                let first_pos = declarators.first().map_or(ORIGIN, |d| d.pos);
                self.open_scope(decls, first_pos)?;
                scoped = true;
                per_iteration = self
                    .f()
                    .scopes
                    .last()
                    .is_some_and(|scope| scope.env_level.is_some());
                self.declarators(*kind, declarators)?;
            }
            Some(ForInit::Decl(kind, declarators)) => self.declarators(*kind, declarators)?,
            Some(ForInit::Expr(expr)) => self.expr(expr)?,
            None => {}
        }
        if per_iteration {
            // The first iteration gets its own copy too, so closures created by the initializer
            // keep the initial bindings (ECMA-262 14.7.4.2 ForLoopEvaluation step 1.k).
            self.emit(Instr::CloneEnv);
        }
        let start = self.pc();
        let exit = match test {
            Some(test) => Some(self.branch_unless(test)?),
            None => None,
        };
        self.push_jump_context(true);
        self.stmt(body)?;
        let continue_pc = self.pc();
        if per_iteration {
            // Closures created in this iteration keep their own copy of the loop bindings.
            self.emit(Instr::CloneEnv);
        }
        if let Some(update) = update {
            self.effect(update)?;
        }
        self.emit(Instr::Loop(start));
        let end = self.pc();
        if let Some(exit) = exit {
            self.patch(exit, end);
        }
        self.pop_jump_context(continue_pc, end);
        if scoped {
            self.close_scope();
        }
        Ok(())
    }

    fn try_catch(
        &mut self,
        block: &[Stmt],
        param: Option<&Pattern>,
        handler: &[Stmt],
    ) -> CResult<()> {
        let env_reg = self.temp(ORIGIN)?;
        self.emit(Instr::GetEnv(env_reg));
        let start = self.pc();
        self.f().try_depth += 1;
        // After an error the current function can be one inside, and nothing goes on.
        self.block(block, ORIGIN)?;
        self.f().try_depth -= 1;
        let end = self.pc();
        let skip = self.emit(Instr::Jump(0));
        let target = self.pc();
        match param {
            Some(pattern) => {
                // The handler starts with the exception in the accumulator; the scope prologue
                // below overwrites the accumulator, so keep the exception in a register.
                let exception = self.temp(ORIGIN)?;
                self.emit(Instr::Star(exception));
                // The try statement completes with the catch block's value, undefined when it
                // has none (UpdateEmpty(C, undefined)), not with the try block's.
                self.reset_completion();
                let mut names = Vec::new();
                pattern.bound_names(&mut names);
                let decls = names
                    .into_iter()
                    .map(|(name, pos)| {
                        Decl::new(name, BindingKind::Let, pos, Source::Fresh)
                            .checked_unless_name(pattern)
                    })
                    .collect();
                self.open_scope(decls, ORIGIN)?;
                if let Some(scope) = self.f().scopes.last_mut() {
                    scope.catch_clause = true;
                }
                self.emit(Instr::Ldar(exception));
                self.bind_pattern(pattern, ORIGIN)?;
                self.block(handler, ORIGIN)?;
                self.close_scope();
                self.release(exception);
            }
            None => {
                self.reset_completion();
                self.block(handler, ORIGIN)?;
            }
        }
        let after = self.pc();
        self.patch(skip, after);
        self.handle(start..end, target, env_reg);
        self.release(env_reg);
        Ok(())
    }

    /// A `try` with a `finally` block. The protected region holds the `try` block and any `catch`
    /// block. An exception and every exit that leaves the region run the finally block, and then
    /// the completion kind decides what follows it.
    fn try_finally(&mut self, node: &TryStmt, finalizer: &[Stmt]) -> CResult<()> {
        self.protected(
            &mut |this| match &node.handler {
                Some(handler) => this.try_catch(&node.block, node.param.as_ref(), handler),
                None => this.block(&node.block, ORIGIN),
            },
            &mut |this, _, _| {
                // A finally block that completes normally leaves the completion of the try or
                // catch block. One that leaves by `break` or `continue` completes with its own
                // value, which starts undefined (ECMA-262 14.15.3 TryStatement : try Block
                // Finally, steps 3-4).
                let saved = match this.f().completion {
                    Some(completion) => {
                        let saved = this.temp(ORIGIN)?;
                        this.emit(Instr::Ldar(completion));
                        this.emit(Instr::Star(saved));
                        this.emit(Instr::LdaUndefined);
                        this.emit(Instr::Star(completion));
                        Some((completion, saved))
                    }
                    None => None,
                };
                this.block(finalizer, ORIGIN)?;
                if let Some((completion, saved)) = saved {
                    this.emit(Instr::Ldar(saved));
                    this.emit(Instr::Star(completion));
                }
                Ok(())
            },
        )
    }

    /// Runs `body` as a protected region with a finalizer. An exception, a normal completion
    /// and every exit that leaves the region run `finalizer` (given the completion kind and
    /// value registers), and then the completion kind decides what follows it.
    fn protected(
        &mut self,
        body: &mut dyn FnMut(&mut Self) -> CResult<()>,
        finalizer: &mut dyn FnMut(&mut Self, Reg, Reg) -> CResult<()>,
    ) -> CResult<()> {
        let mark = self.f().next_reg;
        let kind = self.temp(ORIGIN)?;
        let value = self.temp(ORIGIN)?;
        let env_reg = self.temp(ORIGIN)?;
        let jump_depth = self.f().jumps.len();
        let open_envs = self.f().open_envs;
        self.f().finallies.push(FinallyContext {
            kind,
            value,
            jump_depth,
            open_envs,
            escapes: Vec::new(),
            entry_jumps: Vec::new(),
        });
        self.emit(Instr::GetEnv(env_reg));
        let start = self.pc();
        body(self)?;
        let end = self.pc();
        // Normal completion sets the kind to 0 and skips the exception entry.
        self.emit(Instr::LdaSmi(0));
        self.emit(Instr::Star(kind));
        let normal = self.emit(Instr::Jump(0));
        // An exception arrives with the exception in the accumulator.
        let target = self.pc();
        self.emit(Instr::Star(value));
        self.emit(Instr::LdaSmi(1));
        self.emit(Instr::Star(kind));
        self.handle(start..end, target, env_reg);
        let mut context = self.f().finallies.pop().expect("finally context");
        context.entry_jumps.push(normal);
        let entry = self.pc();
        for at in context.entry_jumps {
            self.patch(at, entry);
        }
        finalizer(self, kind, value)?;
        // Dispatch on the completion kind. The finally block's own exits go to the enclosing
        // contexts, because this one is no longer on the stack. The kind of a normal completion is
        // the only falsy one, and what is left after the exits is an exception.
        self.emit(Instr::Ldar(kind));
        let normal = self.emit(Instr::JumpIfFalse(0));
        for (index, escape) in context.escapes.into_iter().enumerate() {
            // The accumulator still has the kind where the test before this one jumps to.
            let skip = match i16::try_from(index + 2) {
                Ok(value) => self.emit(Instr::JumpUnlessCompareSmi {
                    op: Compare::StrictEq,
                    value,
                    target: 0,
                }),
                Err(_) => {
                    self.emit(Instr::LdaSmi((index + 2) as i32));
                    self.emit(Instr::StrictEq(kind));
                    self.emit(Instr::JumpIfFalse(0))
                }
            };
            match escape {
                Escape::Jump {
                    label,
                    is_break,
                    pos,
                } => self.jump_out(label.as_ref(), is_break, pos)?,
                Escape::Return => {
                    self.emit(Instr::Ldar(value));
                    self.return_value()?;
                }
            }
            let next = self.pc();
            self.patch(skip, next);
        }
        self.emit(Instr::Ldar(value));
        self.emit(Instr::Throw);
        let after = self.pc();
        self.patch(normal, after);
        self.release(mark);
        Ok(())
    }

    /// Leaves the innermost `finally` block for `escape`. The block runs first, and its
    /// completion kind resumes the exit afterwards.
    fn leave_through_finally(&mut self, escape: Escape) -> CResult<()> {
        let is_return = matches!(escape, Escape::Return);
        let (kind, value, open_envs) = {
            let context = self.f().finallies.last().expect("finally context");
            (context.kind, context.value, context.open_envs)
        };
        if is_return {
            self.emit(Instr::Star(value));
        }
        let context = self.f().finallies.last_mut().expect("finally context");
        let id = (context.escapes.len() + 2) as i32;
        push(&mut context.escapes, escape)?;
        self.emit(Instr::LdaSmi(id));
        self.emit(Instr::Star(kind));
        let pops = self.f().open_envs - open_envs;
        for _ in 0..pops {
            self.emit(Instr::PopEnv);
        }
        let at = self.emit(Instr::Jump(0));
        self.f()
            .finallies
            .last_mut()
            .expect("finally context")
            .entry_jumps
            .push(at);
        Ok(())
    }

    /// Returns the accumulator, through the innermost `finally` block when one is open. The
    /// `for`-`of` loops that the return leaves close first, innermost first, and the value
    /// survives the closes.
    fn return_value(&mut self) -> CResult<()> {
        let boundary = self
            .f()
            .finallies
            .last()
            .map_or(0, |context| context.jump_depth);
        let loops = self.loops_from(boundary);
        if !loops.is_empty() {
            let value = self.temp(ORIGIN)?;
            self.emit(Instr::Star(value));
            self.close_loops(&loops);
            self.emit(Instr::Ldar(value));
            self.release(value);
        }
        if self.f().finallies.is_empty() {
            self.emit_return()?;
            return Ok(());
        }
        self.leave_through_finally(Escape::Return)
    }

    /// Whether a `return` here is in tail position (ECMA-262 15.10.1 IsInTailPosition): in a
    /// function that allows tail calls, outside every `try` block, `finally` block, `using`
    /// scope and `for`-`of` loop, which all have work left once the call returns.
    fn in_tail_position(&mut self) -> bool {
        let state = self.f();
        state.tail_calls
            && state.try_depth == 0
            && state.finallies.is_empty()
            && state.using_scopes.is_empty()
            && state.jumps.iter().all(|context| context.iterator.is_none())
    }

    /// `return value` in tail position. The calls in tail position within `value` (ECMA-262
    /// 15.10.2 HasCallInTailPosition) become tail calls, each followed by its own return.
    fn tail_return(&mut self, value: &Expr) -> CResult<()> {
        match value {
            Expr::Conditional(parts) => {
                let (test, consequent, alternate) = &**parts;
                let to_else = self.branch_unless(test)?;
                self.tail_return(consequent)?;
                let else_pc = self.pc();
                self.patch(to_else, else_pc);
                self.tail_return(alternate)
            }
            Expr::Logical(op, left, right) => {
                self.expr(left)?;
                let jump = self.emit(match op {
                    LogicOp::And => Instr::JumpIfFalse(0),
                    LogicOp::Or => Instr::JumpIfTrue(0),
                    LogicOp::Nullish => Instr::JumpIfNotNullish(0),
                });
                self.tail_return(right)?;
                let end = self.pc();
                self.patch(jump, end);
                self.emit_return()
            }
            Expr::Sequence(items) if !items.is_empty() => {
                let (last, rest) = items.split_last().expect("a non-empty sequence");
                for item in rest {
                    self.expr(item)?;
                }
                self.tail_return(last)
            }
            _ => {
                self.expr(value)?;
                if matches!(value, Expr::Call(_) | Expr::TaggedTemplate(_)) {
                    if let Some(last) = self.f().instrs.last_mut() {
                        *last = match *last {
                            Instr::Call { callee, args, argc } => {
                                Instr::TailCall { callee, args, argc }
                            }
                            Instr::CallUndefined { callee, args, argc } => {
                                Instr::TailCallUndefined { callee, args, argc }
                            }
                            Instr::CallEval { callee, args, argc } => {
                                Instr::TailCallEval { callee, args, argc }
                            }
                            other => other,
                        };
                    }
                }
                self.emit_return()
            }
        }
    }

    /// Returns the accumulator from the running function. A derived constructor first resolves
    /// the result against its `this`: an object is returned as it is, and undefined returns
    /// `this`, which throws when `super(...)` has not bound it.
    pub(super) fn emit_return(&mut self) -> CResult<()> {
        if let Some((value, this)) = self.f().derived_return {
            // `this` is read here, where its environment depth is known, and checked in the
            // epilogue.
            self.emit(Instr::Star(value));
            self.load_binding_raw(THIS, ORIGIN)?;
            self.emit(Instr::Star(this));
            let at = self.emit(Instr::Jump(0));
            self.f().derived_return_jumps.push(at);
            return Ok(());
        }
        self.emit(Instr::Return);
        Ok(())
    }

    /// `yield* operand`. The loop calls the operand's iterator with the completion that the last
    /// resumption sent (see `Instr::DelegateStart`), yields each result that is not done, and ends
    /// with the value of a done result. Its state lives in four registers, and a throw resumed at
    /// the `yield` arrives in the handler after it.
    fn yield_star(&mut self, operand: &Expr) -> CResult<()> {
        let is_async = self.f().async_generator;
        let state = self.temps(4, ORIGIN)?;
        let kind = state + 2;
        let value = state + 3;
        let env_reg = self.temp(ORIGIN)?;
        self.emit(Instr::GetEnv(env_reg));
        self.expr(operand)?;
        self.emit(Instr::DelegateStart { state, is_async });
        let start = self.pc();
        self.emit(Instr::DelegateCall { state });
        if is_async {
            self.emit(Instr::Await);
        }
        let check = self.emit(Instr::DelegateCheck {
            state,
            done: 0,
            raw: !is_async,
        });
        self.emit(Instr::Ldar(value));
        let yielded = self.pc();
        self.emit(if is_async {
            Instr::Yield
        } else {
            Instr::YieldRaw
        });
        let yield_end = self.pc();
        self.emit(Instr::Star(value));
        let not_returning = self.emit(Instr::JumpUnlessReturning(0));
        self.emit(Instr::LdaSmi(2));
        self.emit(Instr::Star(kind));
        self.emit(Instr::Loop(start));
        let normal = self.pc();
        self.patch(not_returning, normal);
        self.emit(Instr::LdaSmi(0));
        self.emit(Instr::Star(kind));
        self.emit(Instr::Loop(start));
        let thrown = self.pc();
        self.handle(yielded..yield_end, thrown, env_reg);
        self.emit(Instr::Star(value));
        self.emit(Instr::LdaSmi(1));
        self.emit(Instr::Star(kind));
        self.emit(Instr::Loop(start));
        let done = self.pc();
        if let Some(Instr::DelegateCheck { done: target, .. }) = self.f().instrs.get_mut(check) {
            *target = done;
        }
        self.emit(Instr::LdaSmi(4));
        let to_value = self.emit(Instr::JumpUnlessCompare {
            op: Compare::StrictEq,
            reg: kind,
            target: 0,
        });
        self.emit(Instr::Ldar(value));
        self.return_value()?;
        let value_pc = self.pc();
        self.patch(to_value, value_pc);
        self.emit(Instr::Ldar(value));
        self.release(state);
        Ok(())
    }

    /// Makes `home` the home object of the function in the accumulator, leaving the accumulator as it
    /// was. Methods of an object literal use this, so that `super` searches from the literal.
    fn set_method_home(&mut self, home: Reg) -> CResult<()> {
        let method = self.temp(ORIGIN)?;
        self.emit(Instr::Star(method));
        self.emit(Instr::SetHome { func: method, home });
        self.emit(Instr::Ldar(method));
        self.release(method);
        Ok(())
    }

    /// `typeof name` for a global name inside a `with` statement: the object of each enclosing
    /// `with` is checked first, and a name that no object has is typed as a global.
    fn typeof_in_with(&mut self, name: &str, pos: Pos, scopes: &[Name]) -> CResult<()> {
        let object = self.temp(pos)?;
        let mut hits = Vec::new();
        for scope in scopes {
            self.load_binding_raw(scope, pos)?;
            self.emit(Instr::Star(object));
            let slot = self.name_slot(name, pos)?;
            self.emit(Instr::WithHas { object, name: slot });
            let miss = self.emit(Instr::JumpIfFalse(0));
            self.emit(Instr::WithGet { object, name: slot });
            self.emit(Instr::TypeOf);
            hits.push(self.emit(Instr::Jump(0)));
            let next = self.pc();
            self.patch(miss, next);
        }
        let slot = self.name_slot(name, pos)?;
        let ic = self.ic(pos)?;
        self.emit(Instr::TypeofGlobal { name: slot, ic });
        let end = self.pc();
        for hit in hits {
            self.patch(hit, end);
        }
        self.release(object);
        Ok(())
    }

    /// Loads `name` for a read that a write to the same name follows, as in `x += y` and `x++`.
    /// Inside a `with` statement the object that supplies the name is chosen here and returned, so
    /// the write goes to that object even when the read removes the name, as a Reference does.
    pub(super) fn load_reference(&mut self, name: &str, pos: Pos) -> CResult<Option<Reg>> {
        let Some(object) = self.resolve_reference(name, pos)? else {
            self.load_name_static(name, pos)?;
            return Ok(None);
        };
        let slot = self.name_slot(name, pos)?;
        self.emit(Instr::Ldar(object));
        let found = self.emit(Instr::JumpIfNotNullish(0));
        self.load_name_static(name, pos)?;
        let done = self.emit(Instr::Jump(0));
        let found_pc = self.pc();
        self.patch(found, found_pc);
        self.emit(Instr::WithGet { object, name: slot });
        let end = self.pc();
        self.patch(done, end);
        Ok(Some(object))
    }

    /// Resolves `name` against the objects of enclosing `with` statements, before the value of
    /// a write is evaluated (ECMA-262 13.15.2 step 1.a). The register holds the object that
    /// provides the name, or undefined; there is none when no `with` statement may provide it.
    pub(super) fn resolve_reference(&mut self, name: &str, pos: Pos) -> CResult<Option<Reg>> {
        let scopes = self.with_scopes_for(name);
        if scopes.is_empty() {
            return Ok(None);
        }
        let object = self.temp(pos)?;
        self.emit(Instr::LdaUndefined);
        self.emit(Instr::Star(object));
        let slot = self.name_slot(name, pos)?;
        let mut hits = Vec::new();
        for scope in &scopes {
            self.load_binding_raw(scope, pos)?;
            let holder = self.temp(pos)?;
            self.emit(Instr::Star(holder));
            self.emit(Instr::WithHas {
                object: holder,
                name: slot,
            });
            let miss = self.emit(Instr::JumpIfFalse(0));
            self.emit(Instr::Ldar(holder));
            self.emit(Instr::Star(object));
            hits.push(self.emit(Instr::Jump(0)));
            let next = self.pc();
            self.patch(miss, next);
            self.release(holder);
        }
        // `object` is undefined when no `with` object has the name.
        let chain_end = self.pc();
        for hit in hits {
            self.patch(hit, chain_end);
        }
        Ok(Some(object))
    }

    /// Stores the accumulator into `name` for a write that follows `load_reference`. The object
    /// that the read chose takes the write when there is one.
    pub(super) fn store_reference(
        &mut self,
        name: &str,
        pos: Pos,
        object: Option<Reg>,
    ) -> CResult<()> {
        let Some(object) = object else {
            return self.store_name(name, pos, false);
        };
        let value = self.temp(pos)?;
        self.emit(Instr::Star(value));
        self.emit(Instr::Ldar(object));
        let found = self.emit(Instr::JumpIfNotNullish(0));
        self.emit(Instr::Ldar(value));
        self.store_name_static(name, pos, false)?;
        let done = self.emit(Instr::Jump(0));
        let found_pc = self.pc();
        self.patch(found, found_pc);
        let slot = self.name_slot(name, pos)?;
        // SetMutableBinding asks the object again whether it has the name, without
        // `@@unscopables` (ECMA-262 9.1.1.2.5). A strict write to a name that has since been
        // removed is a ReferenceError, since the binding no longer exists.
        let key = self.temp(pos)?;
        let units = super::units(name);
        let constant = self.string_constant(&units, pos)?;
        self.emit(Instr::LdaConst(constant));
        self.emit(Instr::Star(key));
        self.emit(Instr::Ldar(object));
        self.emit(Instr::In(key));
        self.release(key);
        if self.f().is_strict {
            let present = self.emit(Instr::JumpIfTrue(0));
            self.emit(Instr::ThrowUnresolved(slot));
            let here = self.pc();
            self.patch(present, here);
        }
        let ic = self.ic(pos)?;
        self.emit(Instr::Ldar(value));
        self.emit(Instr::SetNamed {
            obj: object,
            name: slot,
            ic,
        });
        let end = self.pc();
        self.patch(done, end);
        self.release(value);
        Ok(())
    }

    /// Loads an imported binding: the module's index, then the binding it resolves to.
    pub(super) fn load_import(&mut self, cell: u16, pos: Pos) -> CResult<()> {
        self.load_binding_raw(super::MODULE_ID, pos)?;
        self.emit(Instr::LdaImport(cell));
        Ok(())
    }

    /// Loads a binding without its temporal dead zone check, to test whether it is initialized.
    pub(super) fn load_binding_raw(&mut self, name: &str, pos: Pos) -> CResult<()> {
        match self.resolve(name, pos)? {
            Resolved::Reg(reg, _) => {
                self.emit(Instr::Ldar(reg));
            }
            Resolved::Env { depth, slot, .. } => {
                self.emit(Instr::LdaEnv { depth, slot });
            }
            Resolved::Callee => {
                self.emit(Instr::LdaCallee);
            }
            Resolved::Script { slot, .. } => {
                self.emit(Instr::LdaScript { slot });
            }
            Resolved::Import(cell) => self.load_import(cell, pos)?,
            Resolved::Global => {
                return Err(syntax(
                    "internal compiler error: unbound implicit binding",
                    pos,
                ));
            }
        }
        Ok(())
    }

    /// `super[key]`, reading from the prototype of the home object with `this` as the receiver.
    /// The caller loads `this` first, since the spec checks it before it evaluates the key.
    fn super_get(&mut self, key: &Expr, pos: Pos, this: Reg) -> CResult<()> {
        let mark = self.f().next_reg;
        let home = self.temp(pos)?;
        self.load_name(HOME, pos)?;
        self.emit(Instr::Star(home));
        let key_reg = self.temp(pos)?;
        self.expr(key)?;
        self.emit(Instr::Star(key_reg));
        self.emit(Instr::GetSuper {
            home,
            key: key_reg,
            this,
        });
        self.release(mark);
        Ok(())
    }

    /// `super(...args)`: constructs the parent of the active function with `new.target`, then
    /// binds the result as `this`, which must still be uninitialized. The value is the result.
    fn super_call(&mut self, call: &SuperCall) -> CResult<()> {
        let pos = call.pos;
        let mark = self.f().next_reg;
        // The parent constructor is read before the arguments are evaluated, and checked to be
        // a constructor after (ECMA-262 13.3.7.1 SuperCall).
        let function = self.temp(pos)?;
        self.load_name(FUNCTION, pos)?;
        self.emit(Instr::SuperConstructor);
        self.emit(Instr::Star(function));
        let new_target = self.temp(pos)?;
        self.load_name(NEW_TARGET, pos)?;
        self.emit(Instr::Star(new_target));
        if call.args.iter().any(|arg| matches!(arg, Expr::Spread(_))) {
            let array = self.spread_array(Args::of(&call.args))?;
            self.note(pos);
            self.emit(Instr::SuperNewArray {
                callee: function,
                new_target,
                array,
            });
        } else {
            let argc = u16::try_from(call.args.len()).map_err(|_| too_large(pos))?;
            let window_size = argc.checked_add(1).ok_or_else(|| too_large(pos))?;
            let window = self.temps(window_size, pos)?;
            // The window's first slot, which a call leaves unused, carries `new.target`.
            self.emit(Instr::Ldar(new_target));
            self.emit(Instr::Star(window));
            for (index, arg) in call.args.iter().enumerate() {
                self.expr(arg)?;
                self.emit(Instr::Star(window + 1 + index as u16));
            }
            self.note(pos);
            self.emit(Instr::SuperNew {
                callee: function,
                args: window,
                argc,
            });
        }
        let result = self.temp(pos)?;
        self.emit(Instr::Star(result));
        self.load_binding_raw(THIS, pos)?;
        self.emit(Instr::ThrowIfInitialized);
        self.emit(Instr::Ldar(result));
        self.store_name(THIS, pos, true)?;
        self.call_initializer(pos)?;
        self.emit(Instr::Ldar(result));
        self.release(mark);
        Ok(())
    }
}

// ---------------------------------------------------------------------- expressions

/// A function's `length`: the parameters before the first one with a default value. A rest
/// parameter is not counted.
fn expected_length(function: &FunctionNode) -> u16 {
    let count = function
        .defaults
        .iter()
        .position(Option::is_some)
        .unwrap_or(function.params.len());
    u16::try_from(count).unwrap_or(u16::MAX)
}

/// The arguments of a call. A tagged template passes its template object before the rest.
#[derive(Clone, Copy)]
struct Args<'a> {
    first: Option<&'a Expr>,
    rest: &'a [Expr],
}

impl<'a> Args<'a> {
    fn of(rest: &'a [Expr]) -> Self {
        Self { first: None, rest }
    }

    fn len(self) -> usize {
        usize::from(self.first.is_some()) + self.rest.len()
    }

    fn iter(self) -> impl Iterator<Item = &'a Expr> {
        self.first.into_iter().chain(self.rest)
    }
}

/// Whether evaluating `expr` can assign the binding `name` of the current function. Nested
/// functions are excluded: they cannot write a register-resident binding of this frame.
///
/// Iterative: expression depth is bounded only by source size (left-associative chains).
fn assigns_name(root: &Expr, name: &str) -> bool {
    let targets = |target: &Expr| matches!(target, Expr::Ident(target, _) if &**target == name);
    let mut pending = Vec::new();
    if pending.try_reserve(root.most_children()).is_err() {
        return true;
    }
    root.push_children(&mut pending);
    let mut next = Some(root);
    while let Some(expr) = next {
        match expr {
            Expr::Assign { target, .. }
            | Expr::LogicalAssign { target, .. }
            | Expr::Update { target, .. }
                if targets(target) =>
            {
                return true;
            }
            _ => {}
        }
        next = pending.pop();
        if let Some(child) = next {
            if pending.try_reserve(child.most_children()).is_err() {
                // It may, and not to know costs one move.
                return true;
            }
            child.push_children(&mut pending);
        }
    }
    false
}

impl Compiler<'_> {
    /// Places `expr` in a register for a following instruction. A local that needs no dead-zone
    /// check and that none of `later` (evaluated before the register is read) can reassign is
    /// used in place; anything else is evaluated into a new temporary. Returns whether a
    /// temporary was allocated, which the caller must release.
    fn operand(&mut self, expr: &Expr, later: &[&Expr]) -> CResult<(Reg, bool)> {
        let named = match expr {
            Expr::Ident(name, pos) => Some((&**name, *pos)),
            Expr::This(pos) => Some((THIS, *pos)),
            _ => None,
        };
        if let Some((name, pos)) = named {
            if let Resolved::Reg(reg, false) = self.resolve(name, pos)? {
                if !later.iter().any(|later| assigns_name(later, name)) {
                    self.note(pos);
                    return Ok((reg, false));
                }
            }
        }
        let reg = self.temp(ORIGIN)?;
        self.expr(expr)?;
        self.emit(Instr::Star(reg));
        Ok((reg, true))
    }

    /// Compiles an expression whose value is discarded.
    fn effect(&mut self, expr: &Expr) -> CResult<()> {
        match expr {
            Expr::Update {
                increment, target, ..
            } => self.update(*increment, true, false, target),
            _ => self.expr(expr),
        }
    }

    /// Evaluates a branch condition and emits a jump taken when it is false, returning the
    /// jump to patch. Comparisons fuse into one compare-and-branch instruction.
    fn branch_unless(&mut self, test: &Expr) -> CResult<usize> {
        if let Expr::Binary(op, left, right) = test {
            let compare = match op {
                BinOp::Lt => Some(Compare::Lt),
                BinOp::Gt => Some(Compare::Gt),
                BinOp::Le => Some(Compare::Le),
                BinOp::Ge => Some(Compare::Ge),
                BinOp::StrictEq => Some(Compare::StrictEq),
                BinOp::StrictNe => Some(Compare::StrictNe),
                _ => None,
            };
            if let (Some(op), Some(Ok(value))) = (compare, small_number(right).map(i16::try_from)) {
                self.expr(left)?;
                return Ok(self.emit(Instr::JumpUnlessCompareSmi {
                    op,
                    value,
                    target: 0,
                }));
            }
            if let Some(op) = compare {
                let (reg, temp) = self.operand(left, &[right])?;
                self.expr(right)?;
                let jump = self.emit(Instr::JumpUnlessCompare { op, reg, target: 0 });
                if temp {
                    self.release(reg);
                }
                return Ok(jump);
            }
        }
        self.expr(test)?;
        Ok(self.emit(Instr::JumpIfFalse(0)))
    }
}

/// The value of a literal that is a whole number of 32 bits, other than -0.
fn small_number(expr: &Expr) -> Option<i32> {
    let Expr::Number(number) = expr else {
        return None;
    };
    let value = *number as i32;
    (f64::from(value).to_bits() == number.to_bits()).then_some(value)
}

/// The value of a whole number of 32 bits, with or without a sign. -0 is 0.
fn whole_number(expr: &Expr) -> Option<i32> {
    match expr {
        Expr::Unary(UnaryOp::Neg, operand) => small_number(operand)?.checked_neg(),
        _ => small_number(expr),
    }
}

/// The instruction for `acc <op> right`, when `right` is a small number.
fn small_number_instr(op: BinOp, right: &Expr) -> Option<Instr> {
    let instr = match op {
        BinOp::Add => Instr::AddSmi,
        BinOp::Sub => Instr::SubSmi,
        BinOp::Mul => Instr::MulSmi,
        BinOp::Mod => Instr::ModSmi,
        BinOp::BitAnd => Instr::BitAndSmi,
        BinOp::BitOr => Instr::BitOrSmi,
        BinOp::Shl => Instr::ShlSmi,
        BinOp::Shr => Instr::ShrSmi,
        BinOp::UShr => Instr::UShrSmi,
        _ => return None,
    };
    small_number(right).map(instr)
}

fn binary_instr(op: BinOp, reg: Reg) -> Instr {
    match op {
        BinOp::Add => Instr::Add(reg),
        BinOp::Sub => Instr::Sub(reg),
        BinOp::Mul => Instr::Mul(reg),
        BinOp::Div => Instr::Div(reg),
        BinOp::Mod => Instr::Mod(reg),
        BinOp::Exp => Instr::Exp(reg),
        BinOp::Shl => Instr::Shl(reg),
        BinOp::Shr => Instr::Shr(reg),
        BinOp::UShr => Instr::UShr(reg),
        BinOp::BitAnd => Instr::BitAnd(reg),
        BinOp::BitOr => Instr::BitOr(reg),
        BinOp::BitXor => Instr::BitXor(reg),
        BinOp::Lt => Instr::Lt(reg),
        BinOp::Gt => Instr::Gt(reg),
        BinOp::Le => Instr::Le(reg),
        BinOp::Ge => Instr::Ge(reg),
        BinOp::Eq => Instr::Eq(reg),
        BinOp::Ne => Instr::Ne(reg),
        BinOp::StrictEq => Instr::StrictEq(reg),
        BinOp::StrictNe => Instr::StrictNe(reg),
        BinOp::In => Instr::In(reg),
        BinOp::InstanceOf => Instr::InstanceOf(reg),
    }
}

impl Compiler<'_> {
    fn expr(&mut self, expr: &Expr) -> CResult<()> {
        if self.stack.exhausted() {
            return Err(syntax(crate::parser::NESTING_TOO_DEEP, ORIGIN));
        }
        self.poll(ORIGIN)?;
        match expr {
            Expr::Number(value) => self.number(*value, ORIGIN)?,
            Expr::BigInt(digits) => self.bigint(digits, ORIGIN)?,
            Expr::Str(units, _) => self.string(units, ORIGIN)?,
            Expr::RegExp(literal) => self.regexp(literal, ORIGIN)?,
            Expr::Bool(true) => {
                self.emit(Instr::LdaTrue);
            }
            Expr::Bool(false) => {
                self.emit(Instr::LdaFalse);
            }
            Expr::Null(pos) => {
                self.note(*pos);
                self.emit(Instr::LdaNull);
            }
            Expr::This(pos) => {
                self.note(*pos);
                self.load_name(THIS, *pos)?;
            }
            Expr::NewTarget(pos) => self.load_name(NEW_TARGET, *pos)?,
            Expr::SuperMember(key, pos) => {
                self.note(*pos);
                let this = self.temp(*pos)?;
                self.load_name(THIS, *pos)?;
                self.emit(Instr::Star(this));
                self.super_get(key, *pos, this)?;
                self.release(this);
            }
            Expr::SuperCall(call) => self.super_call(call)?,
            Expr::Ident(name, pos) => {
                self.note(*pos);
                self.load_name(name, *pos)?;
            }
            Expr::Hole => {
                self.emit(Instr::LdaHole);
            }
            // A literal with a spread, or too many elements to hold each in its own register,
            // appends its elements one by one.
            Expr::Array(items, _)
                if items.len() > LARGE_ARRAY_LITERAL
                    || items.iter().any(|item| matches!(item, Expr::Spread(_))) =>
            {
                let array = self.spread_array(Args::of(items))?;
                self.emit(Instr::Ldar(array));
                self.release(array);
            }
            Expr::Array(items, _) => {
                let count = u16::try_from(items.len()).map_err(|_| too_large(ORIGIN))?;
                let start = self.temps(count, ORIGIN)?;
                for (index, item) in items.iter().enumerate() {
                    self.expr(item)?;
                    self.emit(Instr::Star(start + index as u16));
                }
                self.emit(Instr::CreateArray { start, count });
                self.release(start);
            }
            Expr::Object(properties, _) => {
                let object = self.temp(ORIGIN)?;
                let named = |(key, value): &&(PropKey, Expr)| {
                    matches!(key, PropKey::Named(name) if &**name != "__proto__")
                        && !matches!(value, Expr::Accessor { .. })
                };
                let count = properties.iter().filter(named).count();
                self.emit(Instr::CreateObject(count.min(MAX_LITERAL_ROOM) as u16));
                self.emit(Instr::Star(object));
                for (key, value) in properties {
                    if let PropKey::Spread = key {
                        self.expr(value)?;
                        self.emit(Instr::CopyDataProperties { target: object });
                        continue;
                    }
                    if let Expr::Accessor { setter, function } = value {
                        let key_reg = self.temp(ORIGIN)?;
                        match key {
                            PropKey::Spread | PropKey::Private(_) => {
                                return Err(syntax("spread is not an accessor key", ORIGIN));
                            }
                            PropKey::Named(name) => {
                                let units = super::units(name);
                                let constant = self.string_constant(&units, ORIGIN)?;
                                self.emit(Instr::LdaConst(constant));
                            }
                            PropKey::Computed(key) => {
                                self.expr(key)?;
                                self.emit(Instr::ToPropertyKey);
                            }
                        }
                        self.emit(Instr::Star(key_reg));
                        self.accessor_closure(function, *setter, key, key_reg)?;
                        self.set_method_home(object)?;
                        self.emit(Instr::DefineAccessor {
                            obj: object,
                            key: key_reg,
                            setter: *setter,
                            enumerable: true,
                        });
                        self.release(key_reg);
                        continue;
                    }
                    // `__proto__: value` sets the prototype through the inherited accessor, as
                    // the spec's literal rule does for a non-computed key. The parser gives a
                    // shorthand or method of that name a computed key instead.
                    if let PropKey::Named(name) = key {
                        if &**name == "__proto__" {
                            self.expr(value)?;
                            self.emit(Instr::SetLiteralPrototype { obj: object });
                            continue;
                        }
                    }
                    // A literal's data property is defined, not assigned, so an inherited setter
                    // or read-only property of the same key does not affect it.
                    if let Some(name) = plain_name(key) {
                        self.named_expr(value, name)?;
                        if matches!(value, Expr::Function(function) if function.is_method) {
                            self.set_method_home(object)?;
                        }
                        let name = self.name_slot(name, ORIGIN)?;
                        let ic = self.ic(ORIGIN)?;
                        self.emit(Instr::DefineNamed {
                            obj: object,
                            name,
                            ic,
                        });
                        continue;
                    }
                    let key_reg = self.temp(ORIGIN)?;
                    match key {
                        PropKey::Spread | PropKey::Private(_) => {
                            return Err(syntax("spread is not a method key", ORIGIN));
                        }
                        PropKey::Named(name) => {
                            let units = super::units(name);
                            let constant = self.string_constant(&units, ORIGIN)?;
                            self.emit(Instr::LdaConst(constant));
                        }
                        PropKey::Computed(key) => {
                            self.expr(key)?;
                            self.emit(Instr::ToPropertyKey);
                        }
                    }
                    self.emit(Instr::Star(key_reg));
                    match key {
                        PropKey::Named(name) => self.named_expr(value, name)?,
                        PropKey::Computed(_) => {
                            self.expr(value)?;
                            if is_anonymous_function_definition(value) {
                                self.emit(Instr::SetFunctionName {
                                    key: key_reg,
                                    prefix: 0,
                                });
                            }
                        }
                        PropKey::Spread | PropKey::Private(_) => self.expr(value)?,
                    }
                    // A method of the literal has the literal as its home object, so `super` in its
                    // body searches from the literal's prototype.
                    if matches!(value, Expr::Function(function) if function.is_method) {
                        self.set_method_home(object)?;
                    }
                    self.emit(Instr::DefineField {
                        obj: object,
                        key: key_reg,
                    });
                    self.release(key_reg);
                }
                self.emit(Instr::Ldar(object));
                self.release(object);
            }
            Expr::Function(function) => self.closure(function)?,
            Expr::Class(class) => self.class(class)?,
            Expr::Unary(op, operand) => self.unary(*op, operand)?,
            Expr::Update {
                increment,
                prefix,
                target,
            } => self.update(*increment, *prefix, true, target)?,
            Expr::Binary(BinOp::In, left, right) if matches!(**left, Expr::PrivateName(_)) => {
                self.private_in(left, right)?
            }
            Expr::Binary(..) => self.binary_chain(expr)?,
            Expr::Logical(..) => self.logical_chain(expr)?,
            Expr::Conditional(parts) => {
                let (test, consequent, alternate) = &**parts;
                let to_else = self.branch_unless(test)?;
                self.expr(consequent)?;
                let to_end = self.emit(Instr::Jump(0));
                let else_pc = self.pc();
                self.patch(to_else, else_pc);
                self.expr(alternate)?;
                let end = self.pc();
                self.patch(to_end, end);
            }
            Expr::Assign { op, target, value } => self.assign(*op, target, value)?,
            Expr::LogicalAssign { op, target, value } => self.logical_assign(*op, target, value)?,
            Expr::Spread(_) => {
                return Err(syntax(
                    "spread outside an array literal or argument list",
                    ORIGIN,
                ));
            }
            Expr::Accessor { function, .. } => {
                return Err(syntax("accessor outside an object literal", function.pos));
            }
            Expr::Template(template) => {
                // The parts are kept in registers and joined at once. A long template joins what it
                // has when `MAX_PARTS` are together.
                const MAX_PARTS: u16 = 16;
                let start = self.f().next_reg;
                let mut count = 0;
                let mut substitutions = template.substitutions.iter();
                for quasi in &template.quasis {
                    if !quasi.is_empty() {
                        let constant = self.string_constant(quasi, ORIGIN)?;
                        self.emit(Instr::LdaConst(constant));
                        count = self.template_part(start, count, MAX_PARTS)?;
                    }
                    if let Some(substitution) = substitutions.next() {
                        self.expr(substitution)?;
                        self.emit(Instr::ToStringValue);
                        count = self.template_part(start, count, MAX_PARTS)?;
                    }
                }
                self.release(start);
                if count == 0 {
                    let constant = self.string_constant(&Rc::from([]), ORIGIN)?;
                    self.emit(Instr::LdaConst(constant));
                } else if count > 1 || !template.substitutions.is_empty() {
                    self.emit(Instr::JoinTemplate {
                        parts: start,
                        count,
                    });
                }
            }
            Expr::Await(operand) => {
                self.expr(operand)?;
                self.emit(Instr::Await);
            }
            Expr::YieldStar(operand) => {
                self.yield_star(operand)?;
            }
            Expr::DestructuringAssign {
                pattern,
                value: source,
            } => {
                self.expr(source)?;
                let keep = self.temp(ORIGIN)?;
                self.emit(Instr::Star(keep));
                self.bind_pattern_mode(pattern, ORIGIN, false)?;
                self.emit(Instr::Ldar(keep));
                self.release(keep);
            }
            Expr::PrivateMember(member) => {
                let (object, name) = &**member;
                self.expr(object)?;
                let obj = self.temp(ORIGIN)?;
                self.emit(Instr::Star(obj));
                self.load_name(name, ORIGIN)?;
                let key = self.temp(ORIGIN)?;
                self.emit(Instr::Star(key));
                self.emit(Instr::GetPrivate { obj, key });
                self.release(obj);
            }
            Expr::PrivateName(_) => {
                return Err(syntax("a private name is only valid before `in`", ORIGIN));
            }
            Expr::InitField(field) => {
                let (key, value) = &**field;
                let this = self.temp(ORIGIN)?;
                self.load_name(THIS, ORIGIN)?;
                self.emit(Instr::Star(this));
                if let FieldKey::Named(name) = key {
                    if !starts_with_digit(name) {
                        match value {
                            Expr::Hole => {
                                self.emit(Instr::LdaUndefined);
                            }
                            value => self.named_expr(value, name)?,
                        }
                        let name = self.name_slot(name, ORIGIN)?;
                        let ic = self.ic(ORIGIN)?;
                        self.emit(Instr::DefineNamed {
                            obj: this,
                            name,
                            ic,
                        });
                        self.release(this);
                        return Ok(());
                    }
                }
                let key_reg = self.temp(ORIGIN)?;
                let private = match key {
                    FieldKey::Named(name) => {
                        let units = super::units(name);
                        let constant = self.string_constant(&units, ORIGIN)?;
                        self.emit(Instr::LdaConst(constant));
                        false
                    }
                    FieldKey::Computed(binding) => {
                        self.load_name(binding, ORIGIN)?;
                        false
                    }
                    FieldKey::Private(name) => {
                        self.load_name(name, ORIGIN)?;
                        true
                    }
                };
                self.emit(Instr::Star(key_reg));
                // An anonymous function initializer takes the field's name (ECMA-262 15.7.10
                // ClassFieldDefinitionEvaluation step 1.b, via NamedEvaluation).
                match (key, value) {
                    (_, Expr::Hole) => {
                        self.emit(Instr::LdaUndefined);
                    }
                    (FieldKey::Named(name) | FieldKey::Private(name), value) => {
                        self.named_expr(value, name)?;
                    }
                    (FieldKey::Computed(_), value) => {
                        self.expr(value)?;
                        if is_anonymous_function_definition(value) {
                            self.emit(Instr::SetFunctionName {
                                key: key_reg,
                                prefix: 0,
                            });
                        }
                    }
                }
                if private {
                    self.emit(Instr::DefinePrivate {
                        obj: this,
                        key: key_reg,
                    });
                } else {
                    self.emit(Instr::DefineField {
                        obj: this,
                        key: key_reg,
                    });
                }
                self.release(this);
            }
            Expr::InitPrivate(element) => {
                let (kind, key, value) = &**element;
                let this = self.temp(ORIGIN)?;
                self.load_name(THIS, ORIGIN)?;
                self.emit(Instr::Star(this));
                self.load_name(key, ORIGIN)?;
                let key_reg = self.temp(ORIGIN)?;
                self.emit(Instr::Star(key_reg));
                self.load_name(value, ORIGIN)?;
                self.emit(match kind {
                    PrivateElementKind::Method => Instr::DefinePrivateMethod {
                        obj: this,
                        key: key_reg,
                    },
                    PrivateElementKind::Getter => Instr::DefinePrivateAccessor {
                        obj: this,
                        key: key_reg,
                        setter: false,
                    },
                    PrivateElementKind::Setter => Instr::DefinePrivateAccessor {
                        obj: this,
                        key: key_reg,
                        setter: true,
                    },
                });
                self.release(this);
            }
            Expr::Intrinsic(intrinsic) => {
                self.emit(Instr::LdaIntrinsic(*intrinsic as u8));
            }
            Expr::InitFields if self.f().fields_hoisted => {}
            Expr::InitFields => {
                self.call_initializer(ORIGIN)?;
            }
            Expr::InvokeStatic(callee) => {
                self.expr(callee)?;
                let callee_reg = self.temp(ORIGIN)?;
                self.emit(Instr::Star(callee_reg));
                // A static block's `super` searches from the class, the home object of the static
                // initializer that runs it.
                let home = self.temp(ORIGIN)?;
                self.load_name(HOME, ORIGIN)?;
                self.emit(Instr::Star(home));
                self.emit(Instr::SetHome {
                    func: callee_reg,
                    home,
                });
                let window = self.temps(1, ORIGIN)?;
                self.load_name(THIS, ORIGIN)?;
                self.emit(Instr::Star(window));
                self.emit(Instr::Call {
                    callee: callee_reg,
                    args: window,
                    argc: 0,
                });
            }
            Expr::Sloppy(literal) => {
                if self.f().is_strict {
                    return Err(syntax(
                        "legacy octal literals and escapes are not allowed in strict mode",
                        ORIGIN,
                    ));
                }
                self.expr(literal)?;
            }
            Expr::Yield(argument) => {
                match argument {
                    Some(value) => self.expr(value)?,
                    None => {
                        self.emit(Instr::LdaUndefined);
                    }
                }
                // The operand of a yield in an async generator is awaited before it is yielded.
                if self.f().async_generator {
                    self.emit(Instr::Await);
                }
                self.emit(Instr::Yield);
                // A `return()` resumes here as a `return` of the sent value, which runs the finally
                // blocks around the yield.
                let resumed = self.emit(Instr::JumpUnlessReturning(0));
                self.return_value()?;
                let next = self.pc();
                self.patch(resumed, next);
            }
            Expr::Sequence(items) => {
                for item in items {
                    self.expr(item)?;
                }
            }
            Expr::Member(member) => {
                let (object, name) = &**member;
                if &**name == ARGUMENTS {
                    self.note_own_arguments(object);
                }
                let (reg, temp) = self.operand(object, &[])?;
                let name = self.name_slot(name, ORIGIN)?;
                let ic = self.ic(ORIGIN)?;
                self.emit(Instr::GetNamed { obj: reg, name, ic });
                if temp {
                    self.release(reg);
                }
            }
            Expr::Index(object, key) => {
                let (reg, temp) = self.operand(object, &[key])?;
                self.expr(key)?;
                self.emit(Instr::GetKeyed(reg));
                if temp {
                    self.release(reg);
                }
            }
            Expr::Call(call)
                if matches!(&call.callee, Expr::Ident(name, _)
                    if matches!(&**name, IMPORT | crate::ast::IMPORT_SOURCE | crate::ast::IMPORT_DEFER)) =>
            {
                // `import(specifier, options)`: both are evaluated before either is used.
                let specifier = self.temp(call.pos)?;
                let options = self.temp(call.pos)?;
                self.expr(&call.args[0])?;
                self.emit(Instr::Star(specifier));
                match call.args.get(1) {
                    Some(arg) => self.expr(arg)?,
                    None => {
                        self.emit(Instr::LdaUndefined);
                    }
                }
                self.emit(Instr::Star(options));
                let phase = match &call.callee {
                    Expr::Ident(name, _) if &**name == crate::ast::IMPORT_SOURCE => 1,
                    Expr::Ident(name, _) if &**name == crate::ast::IMPORT_DEFER => 2,
                    _ => 0,
                };
                // The referrer: the module the call is in, or undefined in a script.
                if self.binding_kind(super::MODULE_ID).is_some() {
                    self.load_binding_raw(super::MODULE_ID, call.pos)?;
                } else {
                    self.emit(Instr::LdaUndefined);
                }
                self.emit(Instr::ImportCall {
                    specifier,
                    options,
                    phase,
                });
                self.release(options);
                self.release(specifier);
            }
            Expr::Call(call) => {
                self.pending_eval = call.eval;
                let result = self.call(&call.callee, Args::of(&call.args), call.pos, false);
                self.pending_eval = None;
                result?;
            }
            Expr::OptCall(call) => {
                self.call_with(&call.callee, Args::of(&call.args), call.pos, false, true)?;
            }
            Expr::OptMember(member) => {
                let (object, name) = &**member;
                self.expr(object)?;
                let obj = self.temp(ORIGIN)?;
                self.emit(Instr::Star(obj));
                self.short_circuit_if_nullish();
                let name = self.name_slot(name, ORIGIN)?;
                let ic = self.ic(ORIGIN)?;
                self.emit(Instr::GetNamed { obj, name, ic });
                self.release(obj);
            }
            Expr::OptPrivateMember(member) => {
                let (object, name) = &**member;
                self.expr(object)?;
                let obj = self.temp(ORIGIN)?;
                self.emit(Instr::Star(obj));
                self.short_circuit_if_nullish();
                self.load_name(name, ORIGIN)?;
                let key = self.temp(ORIGIN)?;
                self.emit(Instr::Star(key));
                self.emit(Instr::GetPrivate { obj, key });
                self.release(obj);
            }
            Expr::OptIndex(object, key) => {
                self.expr(object)?;
                let obj = self.temp(ORIGIN)?;
                self.emit(Instr::Star(obj));
                self.short_circuit_if_nullish();
                self.expr(key)?;
                self.emit(Instr::GetKeyed(obj));
                self.release(obj);
            }
            Expr::Chain(inner) => {
                self.chain_exits.push(Vec::new());
                self.expr(inner)?;
                let exits = self.chain_exits.pop().unwrap_or_default();
                let end = self.pc();
                for exit in exits {
                    self.patch(exit, end);
                }
            }
            Expr::New(call) => {
                self.call(&call.callee, Args::of(&call.args), call.pos, true)?;
            }
            Expr::TaggedTemplate(template) => self.tagged_template(template)?,
            Expr::TemplateObject(index) => {
                let index = u16::try_from(*index).map_err(|_| too_large(ORIGIN))?;
                self.emit(Instr::TemplateObject(index));
            }
        }
        Ok(())
    }

    /// Emits a left-associative binary chain such as `a + b - c + d` along its left spine
    /// without recursing per operator: the parser builds these chains iteratively, so their
    /// depth is bounded only by source size. Evaluation order and register use match the
    /// nested emission this replaces.
    fn binary_chain(&mut self, root: &Expr) -> CResult<()> {
        if let Expr::Binary(op, left, right) = root {
            if !matches!(**left, Expr::Binary(..)) {
                return self.binary(*op, left, right);
            }
        }
        let mut spine: Vec<(BinOp, &Expr)> = Vec::new();
        let mut leaf = root;
        while let Expr::Binary(op, left, right) = leaf {
            push(&mut spine, (*op, right))?;
            leaf = left;
        }
        let mut levels = spine.iter().rev();
        let Some(&(op, right)) = levels.next() else {
            return Err(syntax(
                "internal compiler error: empty binary chain",
                ORIGIN,
            ));
        };
        self.binary(op, leaf, right)?;
        for &(op, right) in levels {
            self.operate(op, right)?;
        }
        Ok(())
    }

    /// `left <op> right`, where the value of `left` may be used in the register it is in.
    fn binary(&mut self, op: BinOp, left: &Expr, right: &Expr) -> CResult<()> {
        if let Some(instr) = small_number_instr(op, right) {
            self.expr(left)?;
            self.emit(instr);
            return Ok(());
        }
        let (reg, temp) = self.operand(left, &[right])?;
        self.expr(right)?;
        self.emit(binary_instr(op, reg));
        if temp {
            self.release(reg);
        }
        Ok(())
    }

    /// `acc = acc <op> right`.
    fn operate(&mut self, op: BinOp, right: &Expr) -> CResult<()> {
        if let Some(instr) = small_number_instr(op, right) {
            self.emit(instr);
            return Ok(());
        }
        let reg = self.temp(ORIGIN)?;
        self.emit(Instr::Star(reg));
        self.expr(right)?;
        self.emit(binary_instr(op, reg));
        self.release(reg);
        Ok(())
    }

    /// Emits a left-associative `&&`, `||` or `??` chain along its left spine iteratively.
    fn logical_chain(&mut self, root: &Expr) -> CResult<()> {
        let mut spine: Vec<(LogicOp, &Expr)> = Vec::new();
        let mut leaf = root;
        while let Expr::Logical(op, left, right) = leaf {
            push(&mut spine, (*op, right))?;
            leaf = left;
        }
        self.expr(leaf)?;
        for &(op, right) in spine.iter().rev() {
            let jump = self.emit(match op {
                LogicOp::And => Instr::JumpIfFalse(0),
                LogicOp::Or => Instr::JumpIfTrue(0),
                LogicOp::Nullish => Instr::JumpIfNotNullish(0),
            });
            self.expr(right)?;
            let end = self.pc();
            self.patch(jump, end);
        }
        Ok(())
    }

    fn unary(&mut self, op: UnaryOp, operand: &Expr) -> CResult<()> {
        if op == UnaryOp::Delete {
            match operand {
                Expr::Chain(inner)
                    if matches!(
                        &**inner,
                        Expr::OptMember(..)
                            | Expr::OptIndex(..)
                            | Expr::Member(..)
                            | Expr::Index(..)
                    ) =>
                {
                    // A nullish object at any link makes `delete a?.b.c` true, without deleting
                    // anything.
                    let mark = self.f().next_reg;
                    let target = self.temp(ORIGIN)?;
                    self.chain_exits.push(Vec::new());
                    let (object, key) = match &**inner {
                        Expr::OptMember(member) | Expr::Member(member) => {
                            let (object, name) = &**member;
                            (object, Err(name))
                        }
                        Expr::OptIndex(object, key) | Expr::Index(object, key) => {
                            (&**object, Ok(key))
                        }
                        _ => return Err(syntax("invalid delete of an optional chain", ORIGIN)),
                    };
                    self.expr(object)?;
                    self.emit(Instr::Star(target));
                    if is_optional_link(inner) {
                        self.short_circuit_if_nullish();
                    }
                    match key {
                        Ok(key) => self.expr(key)?,
                        Err(name) => {
                            let units = super::units(name);
                            self.string(&units, ORIGIN)?;
                        }
                    }
                    self.emit(Instr::DeleteKeyed(target));
                    let done = self.emit(Instr::Jump(0));
                    let exits = self.chain_exits.pop().unwrap_or_default();
                    let absent = self.pc();
                    for exit in exits {
                        self.patch(exit, absent);
                    }
                    self.emit(Instr::LdaTrue);
                    let end = self.pc();
                    self.patch(done, end);
                    self.release(mark);
                    return Ok(());
                }
                Expr::Member(member) => {
                    let (object, name) = &**member;
                    let mark = self.f().next_reg;
                    let target = self.temp(ORIGIN)?;
                    self.expr(object)?;
                    self.emit(Instr::Star(target));
                    let units = super::units(name);
                    self.string(&units, ORIGIN)?;
                    self.emit(Instr::DeleteKeyed(target));
                    self.release(mark);
                    return Ok(());
                }
                Expr::Index(object, key) => {
                    let mark = self.f().next_reg;
                    let target = self.temp(ORIGIN)?;
                    self.expr(object)?;
                    self.emit(Instr::Star(target));
                    self.expr(key)?;
                    self.emit(Instr::DeleteKeyed(target));
                    self.release(mark);
                    return Ok(());
                }
                Expr::SuperMember(key, _) => {
                    // The key is evaluated, and then the delete fails, since a super reference
                    // cannot be deleted.
                    let mark = self.f().next_reg;
                    self.load_name(THIS, ORIGIN)?;
                    self.expr(key)?;
                    self.emit(Instr::ThrowSuperReference);
                    self.release(mark);
                    return Ok(());
                }
                Expr::Ident(name, pos) => {
                    // A declared binding cannot be deleted; an undeclared global can, except
                    // for the non-configurable globals the compiler folds into constants.
                    let foldable = matches!(&**name, "undefined" | "NaN" | "Infinity");
                    let scopes = self.with_scopes_for(name);
                    if !scopes.is_empty() {
                        // The first `with` object that has the name loses it.
                        let object = self.temp(*pos)?;
                        let mut hits = Vec::new();
                        for scope in &scopes {
                            self.load_binding_raw(scope, *pos)?;
                            self.emit(Instr::Star(object));
                            let slot = self.name_slot(name, *pos)?;
                            self.emit(Instr::WithHas { object, name: slot });
                            let miss = self.emit(Instr::JumpIfFalse(0));
                            let units = super::units(name);
                            let constant = self.string_constant(&units, *pos)?;
                            self.emit(Instr::LdaConst(constant));
                            self.emit(Instr::DeleteKeyed(object));
                            hits.push(self.emit(Instr::Jump(0)));
                            let next = self.pc();
                            self.patch(miss, next);
                        }
                        // No `with` object has the name, so the binding decides, as without `with`.
                        if !foldable && matches!(self.resolve(name, *pos)?, Resolved::Global) {
                            let slot = self.name_slot(name, *pos)?;
                            self.emit(Instr::DeleteGlobal { name: slot });
                        } else {
                            self.emit(Instr::LdaFalse);
                        }
                        let end = self.pc();
                        for hit in hits {
                            self.patch(hit, end);
                        }
                        self.release(object);
                        return Ok(());
                    }
                    if !foldable && matches!(self.resolve(name, *pos)?, Resolved::Global) {
                        let name = self.name_slot(name, *pos)?;
                        self.emit(Instr::DeleteGlobal { name });
                    } else {
                        self.emit(Instr::LdaFalse);
                    }
                    return Ok(());
                }
                _ => {}
            }
        }
        if op == UnaryOp::TypeOf {
            if let Expr::Ident(name, pos) = operand {
                if matches!(self.resolve(name, *pos)?, Resolved::Global)
                    && !matches!(&**name, "undefined" | "NaN" | "Infinity")
                {
                    let scopes = self.with_scopes_for(name);
                    if !scopes.is_empty() {
                        return self.typeof_in_with(name, *pos, &scopes);
                    }
                    let name = self.name_slot(name, *pos)?;
                    let ic = self.ic(*pos)?;
                    self.emit(Instr::TypeofGlobal { name, ic });
                    return Ok(());
                }
            }
        }
        self.expr(operand)?;
        self.emit(match op {
            UnaryOp::Neg => Instr::Neg,
            UnaryOp::Plus => Instr::ToNumber,
            UnaryOp::Not => Instr::Not,
            UnaryOp::BitNot => Instr::BitNot,
            UnaryOp::TypeOf => Instr::TypeOf,
            UnaryOp::Void => Instr::LdaUndefined,
            // Any other operand has been evaluated for its effects, and `delete` yields true.
            UnaryOp::Delete => Instr::LdaTrue,
        });
        Ok(())
    }

    /// `++`/`--`. With `value_needed` false the accumulator is left unspecified.
    fn update(
        &mut self,
        increment: bool,
        prefix: bool,
        value_needed: bool,
        target: &Expr,
    ) -> CResult<()> {
        if matches!(target, Expr::Call(_)) {
            return self.assign_to_call(target);
        }
        let step = if increment { Instr::Inc } else { Instr::Dec };
        match target {
            Expr::PrivateMember(member) => {
                let (object, name) = &**member;
                let mark = self.f().next_reg;
                let (obj, _) = self.operand(object, &[])?;
                self.load_name(name, ORIGIN)?;
                let key = self.temp(ORIGIN)?;
                self.emit(Instr::Star(key));
                self.emit(Instr::GetPrivate { obj, key });
                self.emit(Instr::ToNumeric);
                let old = self.temp(ORIGIN)?;
                self.emit(Instr::Star(old));
                self.emit(step);
                self.emit(Instr::SetPrivate { obj, key });
                if !prefix {
                    self.emit(Instr::Ldar(old));
                }
                self.release(mark);
            }
            Expr::SuperMember(key, pos) => {
                let mark = self.f().next_reg;
                let this = self.temp(*pos)?;
                self.load_name(THIS, *pos)?;
                self.emit(Instr::Star(this));
                let home = self.temp(*pos)?;
                self.load_name(HOME, *pos)?;
                self.emit(Instr::Star(home));
                let key_reg = self.temp(*pos)?;
                self.expr(key)?;
                self.emit(Instr::Star(key_reg));
                let proto = self.temp(*pos)?;
                self.emit(Instr::SuperBase { home, proto });
                self.emit(Instr::GetSuper {
                    home,
                    key: key_reg,
                    this,
                });
                self.emit(Instr::ToNumeric);
                let old = self.temp(*pos)?;
                self.emit(Instr::Star(old));
                self.emit(step);
                self.emit(Instr::SetSuper {
                    proto,
                    key: key_reg,
                    this,
                });
                if !prefix {
                    self.emit(Instr::Ldar(old));
                }
                self.release(mark);
            }
            Expr::Ident(name, pos)
                if (prefix || !value_needed) && self.with_scopes_for(name).is_empty() =>
            {
                let writable_local = matches!(
                    self.binding_kind(name),
                    Some(BindingKind::Var | BindingKind::Let)
                );
                match self.resolve(name, *pos)? {
                    Resolved::Reg(reg, false) if writable_local => {
                        self.emit(if increment {
                            Instr::IncReg(reg)
                        } else {
                            Instr::DecReg(reg)
                        });
                        if value_needed {
                            self.emit(Instr::Ldar(reg));
                        }
                    }
                    _ => {
                        self.load_name(name, *pos)?;
                        self.emit(Instr::ToNumeric);
                        self.emit(step);
                        self.store_name(name, *pos, false)?;
                    }
                }
            }
            Expr::Ident(name, pos) => {
                let object = self.load_reference(name, *pos)?;
                self.emit(Instr::ToNumeric);
                if prefix {
                    self.emit(step);
                    self.store_reference(name, *pos, object)?;
                } else {
                    let old = self.temp(*pos)?;
                    self.emit(Instr::Star(old));
                    self.emit(step);
                    self.store_reference(name, *pos, object)?;
                    self.emit(Instr::Ldar(old));
                    self.release(old);
                }
                if let Some(object) = object {
                    self.release(object);
                }
            }
            Expr::Member(member) => {
                let (object, name) = &**member;
                let (obj, obj_temp) = self.operand(object, &[])?;
                let name = self.name_slot(name, ORIGIN)?;
                let get_ic = self.ic(ORIGIN)?;
                let set_ic = self.ic(ORIGIN)?;
                self.emit(Instr::GetNamed {
                    obj,
                    name,
                    ic: get_ic,
                });
                self.emit(Instr::ToNumeric);
                let old = self.temp(ORIGIN)?;
                self.emit(Instr::Star(old));
                self.emit(step);
                self.emit(Instr::SetNamed {
                    obj,
                    name,
                    ic: set_ic,
                });
                if !prefix {
                    self.emit(Instr::Ldar(old));
                }
                self.release(if obj_temp { obj } else { old });
            }
            Expr::Index(object, key) => {
                let obj = self.temp(ORIGIN)?;
                let key_reg = self.temp(ORIGIN)?;
                self.expr(object)?;
                self.emit(Instr::Star(obj));
                self.expr(key)?;
                self.emit(Instr::Star(key_reg));
                self.emit(Instr::Ldar(key_reg));
                self.emit(Instr::ToKey(obj));
                self.emit(Instr::Star(key_reg));
                self.emit(Instr::GetKeyed(obj));
                self.emit(Instr::ToNumeric);
                let old = self.temp(ORIGIN)?;
                self.emit(Instr::Star(old));
                self.emit(step);
                self.emit(Instr::SetKeyed { obj, key: key_reg });
                if !prefix {
                    self.emit(Instr::Ldar(old));
                }
                self.release(obj);
            }
            _ => return Err(syntax("invalid update target", ORIGIN)),
        }
        Ok(())
    }

    /// Puts the accumulator after the `count` parts of a template from `start` on, and gives the
    /// new number of parts.
    fn template_part(&mut self, start: Reg, mut count: u16, most: u16) -> CResult<u16> {
        let part = self.temp(ORIGIN)?;
        self.emit(Instr::Star(part));
        count += 1;
        if count == most {
            self.emit(Instr::JoinTemplate {
                parts: start,
                count,
            });
            self.emit(Instr::Star(start));
            self.release(start + 1);
            count = 1;
        }
        Ok(count)
    }

    /// `target &&= value`, `||=` and `??=`. The target's value is kept when the operator does not
    /// assign, and otherwise becomes the value of `value`.
    fn logical_assign(&mut self, op: LogicOp, target: &Expr, value: &Expr) -> CResult<()> {
        let keep_when = |op: LogicOp| match op {
            LogicOp::And => Instr::JumpIfFalse(0),
            LogicOp::Or => Instr::JumpIfTrue(0),
            LogicOp::Nullish => Instr::JumpIfNotNullish(0),
        };
        match target {
            Expr::Ident(name, pos) => {
                self.load_name(name, *pos)?;
                let keep = self.emit(keep_when(op));
                self.named_expr(value, name)?;
                self.store_name(name, *pos, false)?;
                let end = self.pc();
                self.patch(keep, end);
            }
            Expr::Member(member) => {
                let (object, name) = &**member;
                let (obj, obj_temp) = self.operand(object, &[value])?;
                let name = self.name_slot(name, ORIGIN)?;
                let ic = self.ic(ORIGIN)?;
                self.emit(Instr::GetNamed { obj, name, ic });
                let keep = self.emit(keep_when(op));
                self.expr(value)?;
                let ic = self.ic(ORIGIN)?;
                self.emit(Instr::SetNamed { obj, name, ic });
                let end = self.pc();
                self.patch(keep, end);
                if obj_temp {
                    self.release(obj);
                }
            }
            Expr::Index(object, key) => {
                // The key is converted once, and the converted key serves both the read and the
                // store (ECMA-262 GetValue updates the reference's name).
                let mark = self.f().next_reg;
                let (obj, _) = self.operand(object, &[key, value])?;
                let key_reg = self.temp(ORIGIN)?;
                self.expr(key)?;
                self.emit(Instr::ToKey(obj));
                self.emit(Instr::Star(key_reg));
                self.emit(Instr::GetKeyed(obj));
                let keep = self.emit(keep_when(op));
                self.expr(value)?;
                self.emit(Instr::SetKeyed { obj, key: key_reg });
                let end = self.pc();
                self.patch(keep, end);
                self.release(mark);
            }
            Expr::PrivateMember(member) => {
                let (object, name) = &**member;
                let mark = self.f().next_reg;
                let (obj, _) = self.operand(object, &[value])?;
                self.load_name(name, ORIGIN)?;
                let key = self.temp(ORIGIN)?;
                self.emit(Instr::Star(key));
                self.emit(Instr::GetPrivate { obj, key });
                let keep = self.emit(keep_when(op));
                self.expr(value)?;
                self.emit(Instr::SetPrivate { obj, key });
                let end = self.pc();
                self.patch(keep, end);
                self.release(mark);
            }
            Expr::SuperMember(key, pos) => {
                let mark = self.f().next_reg;
                let this = self.temp(*pos)?;
                self.load_name(THIS, *pos)?;
                self.emit(Instr::Star(this));
                let home = self.temp(*pos)?;
                self.load_name(HOME, *pos)?;
                self.emit(Instr::Star(home));
                let key_reg = self.temp(*pos)?;
                self.expr(key)?;
                self.emit(Instr::Star(key_reg));
                let proto = self.temp(*pos)?;
                self.emit(Instr::SuperBase { home, proto });
                self.emit(Instr::GetSuper {
                    home,
                    key: key_reg,
                    this,
                });
                let keep = self.emit(keep_when(op));
                self.expr(value)?;
                self.emit(Instr::SetSuper {
                    proto,
                    key: key_reg,
                    this,
                });
                let end = self.pc();
                self.patch(keep, end);
                self.release(mark);
            }
            _ => return Err(syntax("invalid assignment target", ORIGIN)),
        }
        Ok(())
    }

    /// Whether a strict `name = value` writes a global that no declaration this code can see
    /// provides, with a value that may run code first, so the name must be resolved before the
    /// value is evaluated. Script `var` bindings stay resolvable, so their writes skip the check.
    fn strict_free_global_write(&mut self, name: &str, pos: Pos, value: &Expr) -> CResult<bool> {
        if !self.f().is_strict
            || name.starts_with('%')
            || !matches!(self.resolve(name, pos)?, Resolved::Global)
            || self.binding_location(name).is_some()
        {
            return Ok(false);
        }
        let mut value = value;
        while let Expr::Sloppy(inner) = value {
            value = inner;
        }
        Ok(match value {
            Expr::Number(_)
            | Expr::BigInt(_)
            | Expr::Str(..)
            | Expr::RegExp(_)
            | Expr::Bool(_)
            | Expr::Null(_)
            | Expr::This(_)
            | Expr::Function(_) => false,
            Expr::Ident(other, other_pos) => {
                matches!(self.resolve(other, *other_pos)?, Resolved::Global)
                    || !self.with_scopes_for(other).is_empty()
            }
            _ => true,
        })
    }

    /// A sloppy assignment to a call: the call is evaluated, then a ReferenceError is thrown
    /// before anything else, the value or the old value included (Annex B).
    fn assign_to_call(&mut self, call: &Expr) -> CResult<()> {
        self.expr(call)?;
        self.emit(Instr::ThrowCallAssignment);
        Ok(())
    }

    fn assign(&mut self, op: Option<BinOp>, target: &Expr, value: &Expr) -> CResult<()> {
        if matches!(target, Expr::Call(_)) {
            return self.assign_to_call(target);
        }
        match target {
            Expr::PrivateMember(member) => {
                let (object, name) = &**member;
                let mark = self.f().next_reg;
                let (obj, _) = self.operand(object, &[value])?;
                self.load_name(name, ORIGIN)?;
                let key = self.temp(ORIGIN)?;
                self.emit(Instr::Star(key));
                if let Some(op) = op {
                    self.emit(Instr::GetPrivate { obj, key });
                    self.operate(op, value)?;
                } else {
                    self.expr(value)?;
                }
                self.emit(Instr::SetPrivate { obj, key });
                self.release(mark);
            }
            Expr::SuperMember(key, pos) => {
                // `this` and the home object are read first, then the key, then the value is stored.
                let mark = self.f().next_reg;
                let this = self.temp(*pos)?;
                self.load_name(THIS, *pos)?;
                self.emit(Instr::Star(this));
                let home = self.temp(*pos)?;
                self.load_name(HOME, *pos)?;
                self.emit(Instr::Star(home));
                let key_reg = self.temp(*pos)?;
                self.expr(key)?;
                self.emit(Instr::Star(key_reg));
                let proto = self.temp(*pos)?;
                self.emit(Instr::SuperBase { home, proto });
                if let Some(op) = op {
                    self.emit(Instr::GetSuper {
                        home,
                        key: key_reg,
                        this,
                    });
                    self.operate(op, value)?;
                } else {
                    self.expr(value)?;
                }
                self.emit(Instr::SetSuper {
                    proto,
                    key: key_reg,
                    this,
                });
                self.release(mark);
            }
            Expr::Ident(name, pos) => {
                if let (Some(op), false) = (op, self.with_scopes_for(name).is_empty()) {
                    // Inside `with`, the read chooses the object that the write updates.
                    let object = self.load_reference(name, *pos)?;
                    self.operate(op, value)?;
                    self.store_reference(name, *pos, object)?;
                    if let Some(object) = object {
                        self.release(object);
                    }
                    return Ok(());
                }
                if let Some(op) = op {
                    self.binary(op, target, value)?;
                    self.store_name(name, *pos, false)?;
                    return Ok(());
                }
                // Inside `with`, the object that provides the name is chosen before the value
                // is evaluated, and takes the write even if the value removes the name.
                let object = self.resolve_reference(name, *pos)?;
                if object.is_none() && self.strict_free_global_write(name, *pos, value)? {
                    // PutValue throws for a reference that was unresolvable when it was
                    // evaluated, before the value, even if the value then creates the global.
                    let slot = self.name_slot(name, *pos)?;
                    let resolvable = self.temp(*pos)?;
                    self.emit(Instr::HasGlobal(slot));
                    self.emit(Instr::Star(resolvable));
                    self.named_expr(value, name)?;
                    let result = self.temp(*pos)?;
                    self.emit(Instr::Star(result));
                    self.emit(Instr::Ldar(resolvable));
                    let found = self.emit(Instr::JumpIfTrue(0));
                    self.emit(Instr::ThrowUnresolved(slot));
                    let here = self.pc();
                    self.patch(found, here);
                    self.emit(Instr::Ldar(result));
                    self.store_name(name, *pos, false)?;
                    self.release(resolvable);
                    return Ok(());
                }
                self.named_expr(value, name)?;
                self.store_reference(name, *pos, object)?;
                if let Some(object) = object {
                    self.release(object);
                }
            }
            Expr::Member(member) => {
                let (object, name) = &**member;
                let (obj, obj_temp) = self.operand(object, &[value])?;
                let name = self.name_slot(name, ORIGIN)?;
                if let Some(op) = op {
                    let ic = self.ic(ORIGIN)?;
                    self.emit(Instr::GetNamed { obj, name, ic });
                    self.operate(op, value)?;
                } else {
                    self.expr(value)?;
                }
                let ic = self.ic(ORIGIN)?;
                self.emit(Instr::SetNamed { obj, name, ic });
                if obj_temp {
                    self.release(obj);
                }
            }
            Expr::Index(object, key) => {
                let (obj, obj_temp) = self.operand(object, &[key, value])?;
                let (key_reg, key_temp) = self.operand(key, &[value])?;
                let mut set_key = key_reg;
                let mut converted_key = None;
                if let Some(op) = op {
                    // The key is converted once, into a temporary, so the read and the write use
                    // the same key. The variable that holds the key is left as it was.
                    let converted = self.temp(ORIGIN)?;
                    self.emit(Instr::Ldar(key_reg));
                    self.emit(Instr::ToKey(obj));
                    self.emit(Instr::Star(converted));
                    set_key = converted;
                    converted_key = Some(converted);
                    self.emit(Instr::Ldar(converted));
                    self.emit(Instr::GetKeyed(obj));
                    self.operate(op, value)?;
                } else {
                    self.expr(value)?;
                }
                self.emit(Instr::SetKeyed { obj, key: set_key });
                if let Some(converted) = converted_key {
                    self.release(converted);
                }
                if key_temp {
                    self.release(key_reg);
                }
                if obj_temp {
                    self.release(obj);
                }
            }
            _ => return Err(syntax("invalid assignment target", ORIGIN)),
        }
        Ok(())
    }

    /// Builds an array from items that may spread: the array stays in the returned register.
    fn spread_array(&mut self, items: Args) -> CResult<Reg> {
        let array = self.temp(ORIGIN)?;
        // A default derived constructor passes its rest array on as is: its `super(...args)`
        // does not iterate, so a patched `Array.prototype[Symbol.iterator]` is not observed
        // (ECMA-262 15.7.14 step 10.a).
        if let [Expr::Spread(value)] = items.rest {
            if let Expr::Ident(name, pos) = &**value {
                if &**name == super::FORWARDED_ARGUMENTS {
                    self.load_name(name, *pos)?;
                    self.emit(Instr::Star(array));
                    return Ok(array);
                }
            }
        }
        self.emit(Instr::CreateArray {
            start: array,
            count: 0,
        });
        self.emit(Instr::Star(array));
        for item in items.iter() {
            match item {
                Expr::Spread(value) => {
                    self.expr(value)?;
                    self.emit(Instr::ArraySpread { array });
                }
                Expr::Hole => {
                    self.emit(Instr::LdaHole);
                    self.emit(Instr::ArrayAppend { array });
                }
                other => {
                    self.expr(other)?;
                    self.emit(Instr::ArrayAppend { array });
                }
            }
        }
        Ok(array)
    }

    /// A tagged template: the tag is called with the template object of this site, which the VM
    /// creates once, and then with the substitutions.
    fn tagged_template(&mut self, template: &TaggedTemplate) -> CResult<()> {
        let index = self.f().templates.len();
        let id = next_template_id();
        let parts = template.raw.len() * size_of::<Option<Rc<[u16]>>>();
        crate::string::room(parts * 2).ok_or_else(SourceError::out_of_memory)?;
        self.f().templates.push(TemplateSite {
            id,
            cooked: template.cooked.clone(),
            raw: template.raw.clone(),
        });
        let object = Expr::TemplateObject(u32::try_from(index).map_err(|_| too_large(ORIGIN))?);
        let args = Args {
            first: Some(&object),
            rest: &template.substitutions,
        };
        self.call(&template.tag, args, template.pos, false)
    }

    fn call(&mut self, callee: &Expr, args: Args, pos: Pos, construct: bool) -> CResult<()> {
        self.call_with(callee, args, pos, construct, false)
    }

    /// Leaves the optional chain being compiled when the accumulator is nullish, with undefined.
    /// Otherwise the accumulator is unchanged.
    fn short_circuit_if_nullish(&mut self) {
        let present = self.emit(Instr::JumpIfNotNullish(0));
        self.emit(Instr::LdaUndefined);
        let exit = self.emit(Instr::Jump(0));
        if let Some(exits) = self.chain_exits.last_mut() {
            exits.push(exit);
        }
        let after = self.pc();
        self.patch(present, after);
    }

    /// A call. `optional` makes it `callee?.(args)`, which short-circuits on a nullish callee.
    fn call_with(
        &mut self,
        callee: &Expr,
        args: Args,
        pos: Pos,
        construct: bool,
        optional: bool,
    ) -> CResult<()> {
        // Taken before the callee and arguments, which may hold calls of their own.
        let eval_context = self.pending_eval.take().filter(|_| !construct && !optional);
        let argc = u16::try_from(args.len()).map_err(|_| too_large(pos))?;
        let callee_temp = self.temp(pos)?;
        let mut callee_reg = callee_temp;
        let window_size = argc.checked_add(1).ok_or_else(|| too_large(pos))?;
        let window = self.temps(window_size, pos)?;
        let mut receiver = false;
        match callee {
            Expr::Member(member) if !construct => {
                let (object, name) = &**member;
                self.expr(object)?;
                self.emit(Instr::Star(window));
                let name = self.name_slot(name, pos)?;
                let ic = self.ic(pos)?;
                self.emit(Instr::GetNamed {
                    obj: window,
                    name,
                    ic,
                });
                self.emit(Instr::Star(callee_reg));
                receiver = true;
            }
            Expr::Index(object, key) if !construct => {
                self.expr(object)?;
                self.emit(Instr::Star(window));
                self.expr(key)?;
                self.emit(Instr::GetKeyed(window));
                self.emit(Instr::Star(callee_reg));
                receiver = true;
            }
            Expr::PrivateMember(member) if !construct => {
                let (object, name) = &**member;
                self.expr(object)?;
                self.emit(Instr::Star(window));
                self.load_name(name, pos)?;
                let key = self.temp(pos)?;
                self.emit(Instr::Star(key));
                self.emit(Instr::GetPrivate { obj: window, key });
                self.emit(Instr::Star(callee_reg));
                self.release(key);
                receiver = true;
            }
            Expr::OptMember(member) if !construct => {
                let (object, name) = &**member;
                self.expr(object)?;
                self.emit(Instr::Star(window));
                self.short_circuit_if_nullish();
                let name = self.name_slot(name, pos)?;
                let ic = self.ic(pos)?;
                self.emit(Instr::GetNamed {
                    obj: window,
                    name,
                    ic,
                });
                self.emit(Instr::Star(callee_reg));
                receiver = true;
            }
            Expr::OptIndex(object, key) if !construct => {
                self.expr(object)?;
                self.emit(Instr::Star(window));
                self.short_circuit_if_nullish();
                self.expr(key)?;
                self.emit(Instr::GetKeyed(window));
                self.emit(Instr::Star(callee_reg));
                receiver = true;
            }
            Expr::OptPrivateMember(member) if !construct => {
                let (object, name) = &**member;
                self.expr(object)?;
                self.emit(Instr::Star(window));
                self.short_circuit_if_nullish();
                self.load_name(name, pos)?;
                let key = self.temp(pos)?;
                self.emit(Instr::Star(key));
                self.emit(Instr::GetPrivate { obj: window, key });
                self.emit(Instr::Star(callee_reg));
                self.release(key);
                receiver = true;
            }
            // A parenthesized optional chain that ends in a member is still a reference, so its call
            // keeps the object as the receiver. A nullish object leaves an undefined callee, which
            // the call rejects.
            Expr::Chain(inner)
                if !construct
                    && matches!(
                        &**inner,
                        Expr::OptMember(..)
                            | Expr::OptIndex(..)
                            | Expr::OptPrivateMember(..)
                            | Expr::Member(..)
                            | Expr::Index(..)
                            | Expr::PrivateMember(..)
                    ) =>
            {
                self.chain_exits.push(Vec::new());
                let optional_link = is_optional_link(inner);
                match &**inner {
                    Expr::OptPrivateMember(member) | Expr::PrivateMember(member) => {
                        let (object, name) = &**member;
                        self.expr(object)?;
                        self.emit(Instr::Star(window));
                        if optional_link {
                            self.short_circuit_if_nullish();
                        }
                        self.load_name(name, pos)?;
                        let key = self.temp(pos)?;
                        self.emit(Instr::Star(key));
                        self.emit(Instr::GetPrivate { obj: window, key });
                        self.release(key);
                    }
                    Expr::OptMember(member) | Expr::Member(member) => {
                        let (object, name) = &**member;
                        self.expr(object)?;
                        self.emit(Instr::Star(window));
                        if optional_link {
                            self.short_circuit_if_nullish();
                        }
                        let name = self.name_slot(name, pos)?;
                        let ic = self.ic(pos)?;
                        self.emit(Instr::GetNamed {
                            obj: window,
                            name,
                            ic,
                        });
                    }
                    Expr::OptIndex(object, key) | Expr::Index(object, key) => {
                        self.expr(object)?;
                        self.emit(Instr::Star(window));
                        if optional_link {
                            self.short_circuit_if_nullish();
                        }
                        self.expr(key)?;
                        self.emit(Instr::GetKeyed(window));
                    }
                    _ => {}
                }
                let exits = self.chain_exits.pop().unwrap_or_default();
                let end = self.pc();
                for exit in exits {
                    self.patch(exit, end);
                }
                self.emit(Instr::Star(callee_reg));
                receiver = true;
            }
            // A name that a `with` object may provide is called with that object as `this`.
            Expr::Ident(name, name_pos) if !construct && self.may_resolve_in_with(name) => {
                self.load_name_with_receiver(name, *name_pos, Some(window))?;
                self.emit(Instr::Star(callee_reg));
                receiver = true;
            }
            Expr::SuperMember(key, key_pos) if !construct => {
                // A super method is called with the current `this` as its receiver.
                self.load_name(THIS, *key_pos)?;
                self.emit(Instr::Star(window));
                self.super_get(key, *key_pos, window)?;
                self.emit(Instr::Star(callee_reg));
                receiver = true;
            }
            _ => {
                // The window's `this` slot is written by the interpreter for plain calls and
                // replaced by the new object for `new`, so it is not initialised here.
                let direct = match callee {
                    Expr::Ident(name, pos) => match self.resolve(name, *pos)? {
                        Resolved::Reg(reg, false)
                            if !args.iter().any(|arg| assigns_name(arg, name)) =>
                        {
                            Some(reg)
                        }
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(reg) = direct {
                    callee_reg = reg;
                } else {
                    self.expr(callee)?;
                    self.emit(Instr::Star(callee_reg));
                }
            }
        }
        if optional {
            self.emit(Instr::Ldar(callee_reg));
            self.short_circuit_if_nullish();
        }
        if args.iter().any(|arg| matches!(arg, Expr::Spread(_))) {
            let array = self.spread_array(args)?;
            self.note(pos);
            if construct {
                self.emit(Instr::NewArray {
                    callee: callee_reg,
                    array,
                });
            } else {
                if !receiver {
                    self.emit(Instr::LdaUndefined);
                    self.emit(Instr::Star(window));
                }
                if let Some(context) = eval_context {
                    let scope = self.eval_scope(context);
                    let pc = self.pc();
                    self.f().eval_scopes.push((pc, scope));
                    self.emit(Instr::CallEvalArray {
                        callee: callee_reg,
                        this: window,
                        array,
                    });
                } else {
                    self.emit(Instr::CallArray {
                        callee: callee_reg,
                        this: window,
                        array,
                    });
                }
            }
            self.release(array);
            self.release(callee_temp);
            return Ok(());
        }
        for (index, arg) in args.iter().enumerate() {
            self.expr(arg)?;
            self.emit(Instr::Star(window + 1 + index as u16));
        }
        // `eval(...)` is a direct eval when it calls %eval% (ECMA-262 13.3.6.1 step 6). Its
        // code runs in the scope of the call.
        if let Some(context) = eval_context {
            if !receiver {
                self.emit(Instr::LdaUndefined);
                self.emit(Instr::Star(window));
            }
            let scope = self.eval_scope(context);
            let pc = self.pc();
            self.f().eval_scopes.push((pc, scope));
        }
        let direct_eval = eval_context.is_some();
        self.note(pos);
        self.emit(if construct {
            Instr::New {
                callee: callee_reg,
                args: window,
                argc,
            }
        } else if direct_eval {
            Instr::CallEval {
                callee: callee_reg,
                args: window,
                argc,
            }
        } else if receiver {
            Instr::Call {
                callee: callee_reg,
                args: window,
                argc,
            }
        } else {
            Instr::CallUndefined {
                callee: callee_reg,
                args: window,
                argc,
            }
        });
        self.release(callee_temp);
        Ok(())
    }
}

/// Whether a statement list declares `using` bindings: `Async` when any is `await using`.
fn list_dispose(stmts: &[Stmt]) -> Dispose {
    let mut found = Dispose::None;
    for stmt in stmts {
        if let Stmt::Decl(_, declarators) = stmt {
            for declarator in declarators {
                match declarator.dispose {
                    Dispose::Async => return Dispose::Async,
                    Dispose::Sync => found = Dispose::Sync,
                    Dispose::None => {}
                }
            }
        }
    }
    found
}

/// IsAnonymousFunctionDefinition (ECMA-262 8.4.3) for a value that SetFunctionName names at run
/// time. A class with a static `name` member keeps that member instead.
fn is_anonymous_function_definition(value: &Expr) -> bool {
    match value {
        Expr::Function(function) => function.name.is_none(),
        Expr::Class(class) => {
            class.name.is_none()
                && !class.members.iter().any(|member| {
                    member.is_static
                        && !matches!(&member.key, PropKey::Named(name) if &**name != "name")
                })
        }
        _ => false,
    }
}

/// Whether the last link of an optional chain is itself `?.`, which short-circuits on a nullish
/// object.
fn is_optional_link(link: &Expr) -> bool {
    matches!(
        link,
        Expr::OptMember(..) | Expr::OptIndex(..) | Expr::OptPrivateMember(..)
    )
}
