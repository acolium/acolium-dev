//! The Module goal: import and export declarations and their early errors (ECMA-262 16.2).

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::{PResult, Parser};
use crate::ast::{
    Binding, DEFAULT_EXPORT, DeclKind, Declarator, Dispose, ExportEntry, ExportImportName, Expr,
    ImportEntry, ImportName, ImportPhase, Module, ModuleRequest, Name, Pos, Stmt,
};
use crate::lexer::{Kw, P, Tok};

impl Parser<'_> {
    /// Parses a Module. Module code is strict, `await` is reserved in it, and its top level may
    /// await (ECMA-262 16.2.1.6 ParseModule).
    pub fn parse_module(self) -> PResult<Module> {
        let text = self.lexer.text();
        self.parse_module_code().map_err(|error| error.placed(text))
    }

    fn parse_module_code(mut self) -> PResult<Module> {
        // The first token was scanned as script code; scan it again as module code.
        self.lexer.restart_as_module();
        self.ahead.clear();
        self.exhausted = false;
        self.lex_error = None;
        self.fill(1);
        self.strict = true;
        self.module = true;
        self.in_async = true;
        self.using_allowed = true;
        let mut module = Module::default();
        let mut exports = Vec::new();
        let mut result = Ok(());
        while !self.at(&Tok::Eof) {
            let item = if self.at_kw(Kw::Import)
                && !matches!(self.peek_tok(1), Tok::Punct(P::LParen | P::Dot))
            {
                self.import_declaration(&mut module)
            } else if self.at_kw(Kw::Export) {
                self.export_declaration(&mut module, &mut exports)
            } else if self.at_punct(P::At) {
                self.decorated_module_item(&mut module, &mut exports)
            } else {
                self.statement()
                    .map(|statement| module.body.push(statement))
            };
            if let Err(error) = item {
                result = Err(error);
                break;
            }
        }
        if let Err(error) = result {
            // A lexer error later in the source takes precedence over this parse error.
            while !self.exhausted {
                self.ahead.clear();
                self.fill(0);
            }
            return Err(self.lex_error.take().unwrap_or(error));
        }
        if let Some(error) = self.lex_error.take() {
            return Err(error);
        }
        if let Some(error) = self.cover_errors.first() {
            return Err(error.clone());
        }
        module.has_await = self.module_await;
        self.module_entries(&mut module, exports)?;
        Ok(module)
    }

    /// Checks the exported names and bindings, then sorts the export entries into local,
    /// indirect and star exports (ECMA-262 16.2.1.1 and 16.2.1.6 step 10).
    fn module_entries(&self, module: &mut Module, exports: Vec<ExportEntry>) -> PResult<()> {
        let mut names: Vec<(&str, Pos)> = exports
            .iter()
            .filter_map(|entry| entry.export_name.as_deref().map(|name| (name, entry.pos)))
            .collect();
        names.sort_by(|left, right| left.0.cmp(right.0));
        if let Some(pair) = names.windows(2).find(|pair| pair[0].0 == pair[1].0) {
            return Err(error_at(pair[1].1, "duplicate export name"));
        }
        let mut declared = Vec::new();
        crate::compiler::collect_var_names(&module.body, &mut declared);
        let mut declared: HashSet<Name> = declared.into_iter().map(|(name, _)| name).collect();
        declared.extend(crate::compiler::lexical_names(&module.body));
        declared.extend(module.imports.iter().map(|entry| Rc::clone(&entry.local)));
        for entry in &exports {
            if let (None, Some(local)) = (entry.request, &entry.local) {
                if !declared.contains(local) {
                    return Err(error_at(entry.pos, "an exported binding is not declared"));
                }
            }
        }
        let imports: HashMap<&Name, &ImportEntry> = module
            .imports
            .iter()
            .map(|import| (&import.local, import))
            .collect();
        for mut entry in exports {
            match (entry.request, &entry.local) {
                (None, Some(local)) => {
                    let import = imports.get(local);
                    match import.map(|import| (import.request, &import.import_name)) {
                        Some((request, ImportName::Name(name))) => {
                            entry.request = Some(request);
                            entry.import_name = Some(ExportImportName::Name(Rc::clone(name)));
                            entry.local = None;
                            module.indirect_exports.push(entry);
                        }
                        // Re-exporting a namespace import exports the imported module's
                        // namespace, as `export * as name from` does, so two such re-exports of
                        // one module through `export *` are not ambiguous.
                        // A re-exported source import likewise exports the module's source.
                        Some((request, ImportName::Namespace)) => {
                            entry.request = Some(request);
                            entry.import_name = Some(ExportImportName::All);
                            entry.local = None;
                            module.indirect_exports.push(entry);
                        }
                        Some((request, ImportName::Source)) => {
                            entry.request = Some(request);
                            entry.import_name = Some(ExportImportName::Source);
                            entry.local = None;
                            module.indirect_exports.push(entry);
                        }
                        _ => module.local_exports.push(entry),
                    }
                }
                _ if entry.import_name == Some(ExportImportName::AllButDefault) => {
                    module.star_exports.push(entry);
                }
                _ => module.indirect_exports.push(entry),
            }
        }
        Ok(())
    }

    /// `import ...;`: a module request, with the bindings its clause declares.
    fn import_declaration(&mut self, module: &mut Module) -> PResult<()> {
        self.advance();
        if let Tok::Str(_) = self.current().tok {
            self.module_request(module, ImportPhase::Evaluation)?;
            return self.consume_semicolon();
        }
        let mut entries: Vec<(ImportName, Name, Pos)> = Vec::new();
        // `import source x from` and `import defer * as x from`; `source` and `defer` are
        // binding names when `from` or `,` follows them.
        self.fill(2);
        let phase = if (self.at_word("source") || self.at_word("defer"))
            && !matches!(self.peek_tok(1), Tok::Punct(P::Comma))
            && !(matches!(self.peek_tok(1), Tok::Ident(word) if &**word == "from")
                && matches!(self.peek_tok(2), Tok::Str(_)))
        {
            let source = self.at_word("source");
            self.fill(2);
            if source {
                self.advance();
                let (local, pos) = self.binding_identifier()?;
                entries.push((ImportName::Source, local, pos));
            } else {
                self.advance();
                if !self.at_punct(P::Star) {
                    return Err(self.syntax("a deferred import must be a namespace import"));
                }
                let (local, pos) = self.namespace_import()?;
                entries.push((ImportName::DeferredNamespace, local, pos));
            }
            true
        } else {
            false
        };
        if !phase {
            let mut named = true;
            if !self.at_punct(P::Star) && !self.at_punct(P::LBrace) {
                let (local, pos) = self.binding_identifier()?;
                entries.push((ImportName::Name(Rc::from("default")), local, pos));
                named = self.eat_punct(P::Comma);
            }
            if named {
                if self.at_punct(P::Star) {
                    let (local, pos) = self.namespace_import()?;
                    entries.push((ImportName::Namespace, local, pos));
                } else if self.eat_punct(P::LBrace) {
                    while !self.eat_punct(P::RBrace) {
                        let pos = self.pos();
                        let token = self.current().tok.clone();
                        let (imported, _) = self.module_export_name()?;
                        let local = if self.at_word("as") {
                            self.advance();
                            self.binding_identifier()?.0
                        } else if let Tok::Ident(_) = token {
                            self.check_binding_name(&imported, pos)?;
                            Rc::clone(&imported)
                        } else {
                            return Err(error_at(pos, "this import name needs 'as'"));
                        };
                        entries.push((ImportName::Name(imported), local, pos));
                        if !self.eat_punct(P::Comma) {
                            self.expect_punct(P::RBrace, "expected '}'")?;
                            break;
                        }
                    }
                } else {
                    return Err(self.syntax("expected an import clause"));
                }
            }
        }
        if !self.at_word("from") {
            return Err(self.syntax("expected 'from'"));
        }
        self.advance();
        let phase = match entries.as_slice() {
            [(ImportName::DeferredNamespace, _, _)] => ImportPhase::Defer,
            [(ImportName::Source, _, _)] => ImportPhase::Source,
            _ => ImportPhase::Evaluation,
        };
        let request = self.module_request(module, phase)?;
        self.consume_semicolon()?;
        for (import_name, local, pos) in entries {
            module.imports.push(ImportEntry {
                request,
                import_name,
                local,
                pos,
            });
        }
        Ok(())
    }

    /// `* as local`.
    fn namespace_import(&mut self) -> PResult<(Name, Pos)> {
        self.expect_punct(P::Star, "expected '*'")?;
        if !self.at_word("as") {
            return Err(self.syntax("expected 'as'"));
        }
        self.advance();
        self.binding_identifier()
    }

    /// A BindingIdentifier of an import: strict code, where `await` is reserved too.
    fn binding_identifier(&mut self) -> PResult<(Name, Pos)> {
        let (name, pos) = self.identifier()?;
        self.check_binding_name(&name, pos)?;
        Ok((name, pos))
    }

    /// The early errors of an identifier bound by an import in strict module code.
    fn check_binding_name(&self, name: &str, pos: Pos) -> PResult<()> {
        let reserved = Self::is_strict_reserved(name)
            || matches!(name, "eval" | "arguments" | "await" | "enum");
        if reserved {
            return Err(error_at(pos, "invalid binding name"));
        }
        Ok(())
    }

    /// A ModuleExportName: an IdentifierName, or a string literal that is well-formed Unicode.
    /// Reports whether it was a string.
    fn module_export_name(&mut self) -> PResult<(Name, bool)> {
        if let Tok::Str(units) = &self.current().tok {
            let Ok(text) = String::from_utf16(units) else {
                return Err(self.syntax("an export name must be well-formed Unicode"));
            };
            self.advance();
            return Ok((Rc::from(text), true));
        }
        let name: Name = match &self.current().tok {
            Tok::Ident(name) | Tok::EscapedWord(name) => Rc::from(&**name),
            Tok::Keyword(keyword) => Rc::from(super::kw_text(*keyword)),
            _ => return Err(self.syntax("expected an export name")),
        };
        self.advance();
        Ok((name, false))
    }

    /// The `'specifier' with { ... }` of a declaration, as the index of its request, merged with
    /// an equal earlier request of the same phase. A deferred or source request stays apart from
    /// an evaluation request for the module, so that one still evaluates it in its place.
    fn module_request(&mut self, module: &mut Module, phase: ImportPhase) -> PResult<u32> {
        let Tok::Str(units) = &self.current().tok else {
            return Err(self.syntax("expected a module specifier"));
        };
        let specifier: Rc<str> = Rc::from(String::from_utf16_lossy(units));
        self.advance();
        let mut attributes: Vec<(Rc<str>, Rc<str>)> = Vec::new();
        let mut keys = HashSet::new();
        if self.at_kw(Kw::With) {
            self.advance();
            self.expect_punct(P::LBrace, "expected '{'")?;
            while !self.eat_punct(P::RBrace) {
                let key: Rc<str> = match &self.current().tok {
                    Tok::Str(units) => Rc::from(String::from_utf16_lossy(units)),
                    Tok::Ident(name) | Tok::EscapedWord(name) => Rc::from(&**name),
                    Tok::Keyword(keyword) => Rc::from(super::kw_text(*keyword)),
                    _ => return Err(self.syntax("expected an attribute key")),
                };
                self.advance();
                self.expect_punct(P::Colon, "expected ':'")?;
                let Tok::Str(units) = &self.current().tok else {
                    return Err(self.syntax("an attribute value must be a string"));
                };
                let value: Rc<str> = Rc::from(String::from_utf16_lossy(units));
                self.advance();
                if !keys.insert(Rc::clone(&key)) {
                    return Err(self.syntax("duplicate import attribute"));
                }
                attributes.push((key, value));
                if !self.eat_punct(P::Comma) {
                    self.expect_punct(P::RBrace, "expected '}'")?;
                    break;
                }
            }
        }
        let request = ModuleRequest {
            specifier,
            attributes,
            phase,
        };
        if let Some(&index) = self.requests.get(&request) {
            return Ok(index);
        }
        let index =
            u32::try_from(module.requests.len()).map_err(|_| self.syntax("too many imports"))?;
        self.requests.insert(request.clone(), index);
        module.requests.push(request);
        Ok(index)
    }

    /// A decorator list at the start of a module item, before `class` or before an export of
    /// a class (`@dec export class` and `@dec export default class`).
    fn decorated_module_item(
        &mut self,
        module: &mut Module,
        exports: &mut Vec<ExportEntry>,
    ) -> PResult<()> {
        let decorators = self.decorator_list()?;
        if self.at_kw(Kw::Class) {
            self.pending_decorators = decorators;
            let statement = self.statement()?;
            module.body.push(statement);
            return Ok(());
        }
        if !self.at_kw(Kw::Export) {
            return Err(self.syntax("decorators must precede a class"));
        }
        self.pending_decorators = decorators;
        self.export_declaration(module, exports)?;
        if !self.pending_decorators.is_empty() {
            return Err(self.syntax("decorators must precede a class"));
        }
        Ok(())
    }

    /// `export ...`.
    fn export_declaration(
        &mut self,
        module: &mut Module,
        exports: &mut Vec<ExportEntry>,
    ) -> PResult<()> {
        let pos = self.pos();
        self.advance();
        match self.current().tok.clone() {
            Tok::Punct(P::Star) => {
                self.advance();
                let export_name = if self.at_word("as") {
                    self.advance();
                    Some(self.module_export_name()?.0)
                } else {
                    None
                };
                if !self.at_word("from") {
                    return Err(self.syntax("expected 'from'"));
                }
                self.advance();
                let request = self.module_request(module, ImportPhase::Evaluation)?;
                self.consume_semicolon()?;
                let import_name = if export_name.is_some() {
                    ExportImportName::All
                } else {
                    ExportImportName::AllButDefault
                };
                exports.push(ExportEntry {
                    export_name,
                    request: Some(request),
                    import_name: Some(import_name),
                    local: None,
                    pos,
                });
                Ok(())
            }
            Tok::Punct(P::LBrace) => {
                self.advance();
                let mut specifiers = Vec::new();
                while !self.eat_punct(P::RBrace) {
                    let at = self.pos();
                    let reference = self.current().tok.clone();
                    let (local, string) = self.module_export_name()?;
                    let exported = if self.at_word("as") {
                        self.advance();
                        self.module_export_name()?.0
                    } else {
                        Rc::clone(&local)
                    };
                    specifiers.push((local, exported, string, reference, at));
                    if !self.eat_punct(P::Comma) {
                        self.expect_punct(P::RBrace, "expected '}'")?;
                        break;
                    }
                }
                if self.at_word("from") {
                    self.advance();
                    let request = self.module_request(module, ImportPhase::Evaluation)?;
                    self.consume_semicolon()?;
                    for (imported, exported, _, _, at) in specifiers {
                        exports.push(ExportEntry {
                            export_name: Some(exported),
                            request: Some(request),
                            import_name: Some(ExportImportName::Name(imported)),
                            local: None,
                            pos: at,
                        });
                    }
                    return Ok(());
                }
                self.consume_semicolon()?;
                for (local, exported, string, reference, at) in specifiers {
                    // Without `from`, each local name is an IdentifierReference.
                    let reserved = string
                        || matches!(reference, Tok::Keyword(_) | Tok::EscapedWord(_))
                        || Self::is_strict_reserved(&local)
                        || matches!(&*local, "await" | "enum");
                    if reserved {
                        return Err(error_at(at, "an export must name a local binding"));
                    }
                    exports.push(ExportEntry {
                        export_name: Some(exported),
                        request: None,
                        import_name: None,
                        local: Some(local),
                        pos: at,
                    });
                }
                Ok(())
            }
            Tok::Keyword(Kw::Default) => {
                self.advance();
                self.export_default(module, exports, pos)
            }
            Tok::Keyword(Kw::Var | Kw::Const | Kw::Class | Kw::Function | Kw::Let)
            | Tok::Punct(P::At) => {
                let statement = self.statement()?;
                self.export_statement(module, exports, statement, pos)
            }
            Tok::Ident(name) if &*name == "async" && self.at_async_function() => {
                let statement = self.statement()?;
                self.export_statement(module, exports, statement, pos)
            }
            _ => Err(self.syntax("unexpected token after 'export'")),
        }
    }

    /// Adds an exported declaration to the body, exporting each name it binds.
    fn export_statement(
        &mut self,
        module: &mut Module,
        exports: &mut Vec<ExportEntry>,
        statement: Stmt,
        pos: Pos,
    ) -> PResult<()> {
        let mut names = Vec::new();
        match &statement {
            Stmt::Decl(_, declarators) => {
                for declarator in declarators {
                    if declarator.dispose != Dispose::None {
                        return Err(error_at(pos, "a using declaration cannot be exported"));
                    }
                    declarator.bound_names(&mut names);
                }
            }
            Stmt::Function(function) => {
                if let Some(name) = &function.name {
                    names.push((Rc::clone(name), function.pos));
                }
            }
            _ => return Err(error_at(pos, "expected a declaration")),
        }
        for (name, at) in names {
            exports.push(ExportEntry {
                export_name: Some(Rc::clone(&name)),
                request: None,
                import_name: None,
                local: Some(name),
                pos: at,
            });
        }
        module.body.push(statement);
        Ok(())
    }

    /// `export default ...`: a function or class declaration, which may be anonymous, or an
    /// expression bound to `*default*`.
    fn export_default(
        &mut self,
        module: &mut Module,
        exports: &mut Vec<ExportEntry>,
        pos: Pos,
    ) -> PResult<()> {
        let default: Name = Rc::from(DEFAULT_EXPORT);
        if self.at_punct(P::At) {
            self.class_decorators()?;
        }
        let is_async_function = self.at_async_function();
        let local = if self.at_kw(Kw::Function) || is_async_function {
            if is_async_function {
                self.advance();
            }
            self.default_export = true;
            let function = self.function(false, is_async_function);
            self.default_export = false;
            let function = function?;
            let local = function.name.clone().unwrap_or_else(|| Rc::clone(&default));
            let function = if function.name.is_some() {
                function
            } else {
                let mut node = Rc::try_unwrap(function)
                    .map_err(|_| error_at(pos, "internal parser error: shared function"))?;
                node.name = Some(Rc::clone(&default));
                Rc::new(node)
            };
            module.body.push(Stmt::Function(function));
            local
        } else if self.at_kw(Kw::Class) {
            self.advance();
            let start = self.prev_start;
            let at = self.pos();
            let name = if matches!(self.current().tok, Tok::Ident(_) | Tok::Keyword(Kw::Yield)) {
                Some(self.class_name()?)
            } else {
                None
            };
            let class = self.class_tail(name.clone(), start)?;
            let end = self.pos().offset;
            let local = name.unwrap_or_else(|| Rc::clone(&default));
            module.body.push(Stmt::Decl(
                DeclKind::Let,
                vec![Declarator {
                    target: Binding::Name(Rc::clone(&local)),
                    init: Some(Expr::Class(Box::new(class))),
                    pos: at,
                    end,
                    dispose: Dispose::None,
                }],
            ));
            local
        } else {
            let at = self.pos();
            let value = self.assignment(true)?;
            self.consume_semicolon()?;
            let end = self.pos().offset;
            module.body.push(Stmt::Decl(
                DeclKind::Const,
                vec![Declarator {
                    target: Binding::Name(Rc::clone(&default)),
                    init: Some(value),
                    pos: at,
                    end,
                    dispose: Dispose::None,
                }],
            ));
            Rc::clone(&default)
        };
        exports.push(ExportEntry {
            export_name: Some(Rc::from("default")),
            request: None,
            import_name: None,
            local: Some(local),
            pos,
        });
        Ok(())
    }
}

fn error_at(pos: Pos, message: &'static str) -> crate::error::SourceError {
    crate::error::SourceError::at(crate::error::SourceErrorKind::Syntax, message, pos.offset)
}
