//! Module code: the module environment and the function that evaluates the module body.
//!
//! A module compiles to two functions. The outer one is InitializeEnvironment (ECMA-262
//! 16.2.1.6.4): it creates the module environment, holding every top-level binding, starts the
//! lexical bindings in their dead zone, instantiates the function declarations, and returns the
//! inner one, a closure over that environment. Calling the inner function evaluates the module
//! body (ExecuteModule); it is an async function when the module awaits at its top level.
//!
//! The outer function takes the module's index and its `import.meta` object as its arguments.
//! An imported binding has no slot: a read loads the module's index and looks the binding up in
//! the module's resolved imports (`Instr::LdaImport`).

use std::rc::Rc;

use super::{
    BindingKind, CResult, Compiler, Decl, Loc, MODULE_ID, NameSet, ORIGIN, Source, THIS,
    body_may_call_eval, captured_names, collect_var_names, lexical_names,
};
use crate::ast::{IMPORT_META, Module, Name};
use crate::bytecode::{CodeTemplate, Instr};

/// Where a binding of the module scope lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModuleBinding {
    /// A slot of the module environment.
    Env(u16),
    /// The import entry with this index.
    Import(u16),
}

impl Compiler<'_> {
    pub(super) fn module_code(
        &mut self,
        module: &Module,
        layout: &mut Vec<(Name, ModuleBinding)>,
    ) -> CResult<CodeTemplate> {
        let body = &module.body;
        // At the top level of a module, function declarations are lexical (ECMA-262 16.2.1.1):
        // no lexically declared name may repeat or be a `var` name too.
        let mut lexical: Vec<(Name, crate::ast::Pos)> = module
            .imports
            .iter()
            .map(|entry| (Rc::clone(&entry.local), entry.pos))
            .collect();
        lexical.extend(lexical_names(body).into_iter().map(|name| (name, ORIGIN)));
        let mut vars = Vec::new();
        collect_var_names(body, &mut vars);
        let mut seen = NameSet::default();
        for (name, pos) in &lexical {
            if !seen.insert(Rc::clone(name)) {
                return Err(Self::redeclaration(*pos));
            }
        }
        if let Some((_, pos)) = vars.iter().find(|(name, _)| seen.contains(name)) {
            return Err(Self::redeclaration(*pos));
        }
        let mut state = Self::new_fn(NameSet::default(), 0, 2, true);
        state.captures_all = true;
        self.fns.push(state);
        let mut decls = vec![
            Decl::new(Rc::from(THIS), BindingKind::Var, ORIGIN, Source::Reg(0)),
            Decl::new(
                Rc::from(MODULE_ID),
                BindingKind::Var,
                ORIGIN,
                Source::Reg(1),
            ),
            Decl::new(
                Rc::from(IMPORT_META),
                BindingKind::Var,
                ORIGIN,
                Source::Reg(2),
            ),
        ];
        for (index, entry) in module.imports.iter().enumerate() {
            let cell = u16::try_from(index).map_err(|_| super::too_large(entry.pos))?;
            decls.push(Decl::new(
                Rc::clone(&entry.local),
                BindingKind::Const,
                entry.pos,
                Source::Import(cell),
            ));
        }
        for (name, pos) in vars {
            decls.push(Decl::new(name, BindingKind::Var, pos, Source::Fresh));
        }
        Self::lexical_decls(body, &mut decls, true);
        self.open_scope(decls, ORIGIN)?;
        for binding in self.f().scopes[0].bindings.iter() {
            let place = match binding.loc {
                Loc::Env { slot, .. } => ModuleBinding::Env(slot),
                Loc::Import(cell) => ModuleBinding::Import(cell),
                _ => continue,
            };
            layout.push((Rc::clone(&binding.name), place));
        }
        self.hoist_functions(body)?;
        let index = self.templates.len();
        self.templates.push(None);
        let evaluate = self.module_body(module)?;
        self.templates[index] = Some(Box::new(evaluate));
        let state = self.f();
        let child = u16::try_from(state.children.len()).map_err(|_| super::too_large(ORIGIN))?;
        state.children.push(index);
        self.emit(Instr::Closure(child));
        self.emit(Instr::Return);
        Ok(self.finish_fn(2, false, false, false))
    }

    /// The function that evaluates the module body in the module environment.
    fn module_body(&mut self, module: &Module) -> CResult<CodeTemplate> {
        let body = &module.body;
        let captured = captured_names(&mut self.free_cache, body, &[]);
        let level = self.current_level();
        let mut state = Self::new_fn(captured, level, 0, true);
        state.captures_all = body_may_call_eval(&mut self.free_cache, body);
        state.needs_parent_env = true;
        self.fns.push(state);
        self.open_scope(Vec::new(), ORIGIN)?;
        if module.has_await {
            self.emit(Instr::AsyncStart);
        }
        self.statement_list(body)?;
        self.emit(Instr::LdaUndefined);
        self.emit_return()?;
        Ok(self.finish_fn(0, true, false, module.has_await))
    }
}
