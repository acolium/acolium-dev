//! Module records: loading, linking and evaluation of module graphs, module namespace objects,
//! and dynamic `import()` (ECMA-262 16.2.1).
//!
//! Modules are loaded synchronously through the host's loader. Each record lives in
//! `Vm::modules` for the life of the runtime, as the host's module map keeps it.

use std::collections::HashSet;
use std::rc::Rc;

use crate::ast::{self, ExportImportName, ImportName, Name};
use crate::builtins::Native;
use crate::compiler::ModuleBinding;
use crate::heap::{ATTR_ENUMERABLE, ATTR_WRITABLE, Kind, NO_OBJECT};
use crate::ops::{Key, PropertyDescriptor};
use crate::promise::{FULFILLED, REJECTED};
use crate::string::JsStr;
use crate::value::{ObjRef, Value};
use crate::vm::{ErrorKind, Exn, Failure, Vm, VmResult};

/// The realm of module map entries every realm shares: module sources the host registered.
pub(crate) const ANY_REALM: u16 = u16::MAX;

/// The module map: the index of the record of each module key, module type and realm.
pub(crate) type ModuleMap = std::collections::HashMap<(Rc<str>, Option<Rc<str>>, u16), u32>;

/// What the host's loader returns for a module request: the module's key, which identifies it
/// in the module map and is the referrer of its own requests, and its bytes. JavaScript, JSON
/// and text modules decode the bytes as UTF-8, replacing invalid sequences; a bytes module
/// keeps them as they are.
pub struct ModuleSource {
    pub key: String,
    pub source: Vec<u8>,
}

/// The host hook that loads a module (HostLoadImportedModule): the specifier, and the key of the
/// requesting module, or `None` for a request from a script.
pub type ModuleLoader = Box<dyn FnMut(&str, Option<&str>) -> Result<ModuleSource, String>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    New,
    Unlinked,
    Linking,
    Linked,
    Evaluating,
    EvaluatingAsync,
    Evaluated,
}

/// A module whose requests a graph traversal is visiting, and the next request to visit.
struct GraphFrame {
    index: u32,
    children: Vec<u32>,
    next: usize,
}

/// [[AsyncEvaluationOrder]].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AsyncOrder {
    Unset,
    Order(u64),
    Done,
}

/// Where the value of a resolved binding is read from.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Cell {
    /// Not resolved yet.
    Unresolved,
    /// A slot of a module's environment.
    Slot { module: u32, slot: u16 },
    /// A fixed value: a module namespace object.
    Value(Value),
}

/// The result of ResolveExport.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Resolution {
    NotFound,
    Ambiguous,
    Binding { module: u32, name: Name },
    Namespace { module: u32 },
    Source { module: u32 },
}

pub(crate) struct ModuleRecord {
    pub(crate) key: Rc<str>,
    /// The realm that evaluates the module, which it is freed with, or `ANY_REALM`.
    pub(crate) realm: u16,
    /// A synthetic module (JSON, text or bytes) whose only export is `default`.
    synthetic: bool,
    pub(crate) status: Status,
    requests: Vec<ast::ModuleRequest>,
    /// The module each request resolved to.
    loaded: Vec<u32>,
    imports: Vec<ast::ImportEntry>,
    local_exports: Vec<ast::ExportEntry>,
    indirect_exports: Vec<ast::ExportEntry>,
    star_exports: Vec<ast::ExportEntry>,
    layout: Vec<(Name, ModuleBinding)>,
    /// The code that initializes the environment, as registered.
    init_code: u32,
    has_await: bool,
    /// The module environment, once initialized.
    env: Value,
    /// The function that evaluates the body.
    body: Value,
    cells: Vec<Cell>,
    namespace: Value,
    /// The deferred namespace object of `import defer`, once made.
    deferred_namespace: Value,
    /// [[ModuleSource]]: the module source object of a module the host made from one, which
    /// `import source` binds; undefined for a module without one.
    source_object: Value,
    /// The sorted exported names of the namespace, with where each is read from.
    namespace_exports: Vec<(JsStr, Cell)>,
    meta: Value,
    dfs_index: u32,
    dfs_ancestor_index: u32,
    cycle_root: u32,
    async_order: AsyncOrder,
    capability: Value,
    async_parents: Vec<u32>,
    pending_async: u32,
    error: Option<Value>,
}

impl ModuleRecord {
    fn new(key: Rc<str>) -> Self {
        Self {
            key,
            realm: ANY_REALM,
            synthetic: false,
            status: Status::New,
            requests: Vec::new(),
            loaded: Vec::new(),
            imports: Vec::new(),
            local_exports: Vec::new(),
            indirect_exports: Vec::new(),
            star_exports: Vec::new(),
            layout: Vec::new(),
            init_code: u32::MAX,
            has_await: false,
            env: Value::UNDEFINED,
            body: Value::UNDEFINED,
            cells: Vec::new(),
            namespace: Value::UNDEFINED,
            deferred_namespace: Value::UNDEFINED,
            source_object: Value::UNDEFINED,
            namespace_exports: Vec::new(),
            meta: Value::UNDEFINED,
            dfs_index: 0,
            dfs_ancestor_index: 0,
            cycle_root: u32::MAX,
            async_order: AsyncOrder::Unset,
            capability: Value::UNDEFINED,
            async_parents: Vec::new(),
            pending_async: 0,
            error: None,
        }
    }

    /// Leaves an empty record in its place.
    pub(crate) fn free(&mut self) {
        *self = Self::new(Rc::from(""));
    }

    /// The code that initializes the environment while it has not run yet. Once it has, the
    /// body closure keeps the code it needs alive; before then nothing else refers to it.
    pub(crate) fn pending_init_code(&self) -> Option<u32> {
        (self.init_code != u32::MAX && self.body.is_undefined()).then_some(self.init_code)
    }

    /// Visits every value the record keeps, for the collector.
    pub(crate) fn visit_values(&mut self, visitor: &mut dyn FnMut(&mut Value)) {
        visitor(&mut self.env);
        visitor(&mut self.body);
        visitor(&mut self.namespace);
        visitor(&mut self.deferred_namespace);
        visitor(&mut self.source_object);
        visitor(&mut self.meta);
        visitor(&mut self.capability);
        if let Some(error) = &mut self.error {
            visitor(error);
        }
        for cell in &mut self.cells {
            if let Cell::Value(value) = cell {
                visitor(value);
            }
        }
        for (_, cell) in &mut self.namespace_exports {
            if let Cell::Value(value) = cell {
                visitor(value);
            }
        }
    }
}

/// The supported import attribute keys (HostGetSupportedImportAttributes).
fn attributes_supported(attributes: &[(Rc<str>, Rc<str>)]) -> bool {
    attributes.iter().all(|(key, _)| &**key == "type")
}

/// The module type that a request's attributes ask for: `json`, `text` or `bytes`, or none for
/// JavaScript.
fn module_type(attributes: &[(Rc<str>, Rc<str>)]) -> Option<Rc<str>> {
    attributes
        .iter()
        .find(|(key, _)| &**key == "type")
        .map(|(_, value)| Rc::clone(value))
}

impl Vm {
    fn module(&self, index: u32) -> VmResult<&ModuleRecord> {
        self.modules
            .get(index as usize)
            .ok_or(Exn(&Failure::Internal("module index")))
    }

    fn module_mut(&mut self, index: u32) -> VmResult<&mut ModuleRecord> {
        self.modules
            .get_mut(index as usize)
            .ok_or(Exn(&Failure::Internal("module index")))
    }

    fn add_module(&mut self, record: ModuleRecord) -> VmResult<u32> {
        if let Some(index) = self.free_modules.pop() {
            *self.module_mut(index)? = record;
            return Ok(index);
        }
        let index = u32::try_from(self.modules.len()).map_err(|_| Exn::OUT_OF_MEMORY)?;
        self.modules
            .try_reserve(1)
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        self.modules.push(record);
        // The collector allocates nothing when it frees modules.
        self.free_modules
            .try_reserve(self.modules.len())
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        Ok(index)
    }

    fn syntax_error(&mut self, message: &str) -> Exn {
        self.throw_error(ErrorKind::Syntax, message)
    }

    /// Parses and compiles module source text into a new record with `key`. A syntax error is
    /// thrown as a SyntaxError.
    pub(crate) fn create_module(&mut self, key: Rc<str>, source: &str) -> VmResult<u32> {
        if source.len() > self.limits.source_bytes {
            return Err(self.throw_error(ErrorKind::Range, "module source too large"));
        }
        self.need(source.len().saturating_mul(crate::SOURCE_WORK))?;
        let parsed = crate::parser::Parser::new(source)
            .with_stack(self.stack_guard())
            .parse_module();
        let module = match parsed {
            Ok(module) => module,
            Err(error) => return Err(self.source_error(&error)),
        };
        self.create_module_from(key, module, source)
    }

    fn source_error(&mut self, error: &crate::error::SourceError) -> Exn {
        let message = format!("{} ({}:{})", error.message, error.line, error.column);
        self.throw_error(ErrorKind::Syntax, &message)
    }

    /// Compiles a parsed module into a new record with `key`.
    pub(crate) fn create_module_from(
        &mut self,
        key: Rc<str>,
        module: ast::Module,
        text: &str,
    ) -> VmResult<u32> {
        // Unsupported import attributes are not an error of the module's own source: loading
        // its requests reports them (ECMA-262 16.2.1.5.1.1 InnerModuleLoading, step 2.c.ii).
        let available = self.heap.available_bytes();
        let cancellation = self.cancellation();
        let mut layout = Vec::new();
        let compiled = crate::compiler::compile_module(
            &module,
            &mut self.heap.atoms,
            available,
            cancellation,
            &self.global_names,
            &mut layout,
            text,
        );
        let templates = match compiled {
            Ok(templates) => templates,
            Err(crate::compiler::CompileError::Source(error)) => {
                return Err(self.source_error(&error.placed(text)));
            }
            Err(crate::compiler::CompileError::OutOfMemory) => return Err(Exn::OUT_OF_MEMORY),
            Err(crate::compiler::CompileError::Interrupted(reason)) => {
                return Err(Exn::interrupted(reason));
            }
        };
        let source = crate::function_source(&templates, text);
        let code = crate::register(self, templates, source, &key).map_err(Exn::from)?;
        let mut record = ModuleRecord::new(key);
        record.status = Status::New;
        record.requests = module.requests;
        record.imports = module.imports;
        record.local_exports = module.local_exports;
        record.indirect_exports = module.indirect_exports;
        record.star_exports = module.star_exports;
        record.layout = layout;
        record.init_code = code;
        record.has_await = module.has_await;
        record.cells = vec![Cell::Unresolved; record.imports.len()];
        record.realm = self.realm_id;
        self.add_module(record)
    }

    /// A JSON module: its source parsed as JSON is the value of its `default` export.
    /// CreateDefaultExportSyntheticModule: an evaluated module whose only export, `default`, is
    /// `value`. A JSON module holds the parsed value, a text module the text, and a bytes module a
    /// Uint8Array over an immutable ArrayBuffer of the bytes.
    fn create_synthetic_module(&mut self, key: Rc<str>, kind: &str, bytes: &[u8]) -> VmResult<u32> {
        let value = match kind {
            "bytes" => self.module_bytes(bytes)?,
            _ => {
                let text = String::from_utf8_lossy(bytes);
                let text = crate::string::JsStr::from_str_lossless(&text);
                if kind == "json" {
                    crate::json::parse(self, &text)?
                } else {
                    self.alloc_string_value(text)?
                }
            }
        };
        self.native_roots.push(value);
        let env = self.heap.alloc_env(NO_OBJECT, 1);
        let value = self.native_roots.pop().unwrap_or(Value::UNDEFINED);
        let env = env.map_err(Exn::from)?;
        self.heap.env_set(env, 0, value).map_err(Exn::from)?;
        let mut record = ModuleRecord::new(key);
        record.synthetic = true;
        record.status = Status::Evaluated;
        record.layout = vec![(Rc::from("default"), ModuleBinding::Env(0))];
        record.local_exports = vec![ast::ExportEntry {
            export_name: Some(Rc::from("default")),
            request: None,
            import_name: None,
            local: Some(Rc::from("default")),
            pos: ast::Pos { offset: 0 },
        }];
        record.env = Value::object(env);
        record.async_order = AsyncOrder::Done;
        record.realm = self.realm_id;
        self.add_module(record)
    }

    /// The default export of a bytes module: a Uint8Array over an immutable ArrayBuffer that
    /// holds `bytes`.
    fn module_bytes(&mut self, bytes: &[u8]) -> VmResult<Value> {
        let proto = self.realm.array_buffer_proto;
        let buffer = crate::typed_array::allocate_buffer(self, bytes.len(), None, proto, false)?;
        self.native_roots.push(Value::object(buffer));
        let filled = bytes.chunks(8).enumerate().try_for_each(|(index, chunk)| {
            let mut raw = [0; 8];
            raw[..chunk.len()].copy_from_slice(chunk);
            crate::typed_array::write_bytes(self, buffer, index * 8, chunk.len(), raw)
        });
        let array = filled
            .and_then(|()| crate::typed_array_builtins::make_immutable(self, buffer))
            .and_then(|()| {
                let element = crate::typed_array::Element::Uint8;
                let proto = self.realm.typed_protos[usize::from(element.index())];
                self.new_typed_array(element, buffer, 0, Some(bytes.len()), proto)
            });
        self.native_roots.pop();
        Ok(Value::object(array?))
    }

    /// HostLoadImportedModule: the module that `specifier` with `attributes` names from the
    /// module `referrer`, or from a script when `None`, loading and parsing it when the module
    /// map does not hold it yet.
    fn load_imported_module(
        &mut self,
        referrer: Option<u32>,
        specifier: &str,
        attributes: &[(Rc<str>, Rc<str>)],
    ) -> VmResult<u32> {
        if !attributes_supported(attributes) {
            return Err(self.syntax_error("unsupported import attribute"));
        }
        let kind = module_type(attributes);
        if let Some(kind) = &kind {
            if !matches!(&**kind, "json" | "text" | "bytes") {
                return Err(self.throw_error(ErrorKind::Type, "unsupported module type"));
            }
        }
        let referrer_key = match referrer {
            Some(index) => Some(Rc::clone(&self.module(index)?.key)),
            None => None,
        };
        let Some(loader) = self.module_loader.as_mut() else {
            return Err(self.throw_error(ErrorKind::Type, "modules cannot be loaded by this host"));
        };
        let loaded = loader(specifier, referrer_key.as_deref());
        let source = match loaded {
            Ok(source) => source,
            Err(message) => return Err(self.throw_error(ErrorKind::Type, &message)),
        };
        let key: Rc<str> = Rc::from(source.key);
        let map_key = (Rc::clone(&key), kind.clone(), self.realm_id);
        if let Some(&index) = self.module_map.get(&map_key) {
            return Ok(index);
        }
        if let Some(&index) = self
            .module_map
            .get(&(Rc::clone(&key), kind.clone(), ANY_REALM))
        {
            return Ok(index);
        }
        let index = match &kind {
            Some(kind) => self.create_synthetic_module(Rc::clone(&key), kind, &source.source)?,
            None => {
                let text = String::from_utf8_lossy(&source.source);
                self.create_module(Rc::clone(&key), &text)?
            }
        };
        self.module_map.insert(map_key, index);
        Ok(index)
    }

    /// GetModuleSource: the module source object of a module, or a SyntaxError for a module
    /// without one, as every JavaScript module is.
    fn module_source(&mut self, index: u32) -> VmResult<Value> {
        let source = self.module(index)?.source_object;
        if source.as_object().is_none() {
            return Err(self.syntax_error("a JavaScript module has no source object"));
        }
        Ok(source)
    }

    /// Registers under `key` a module the host made from a module source object of the class
    /// `class_name`: a module without exports that `import source` takes the object from. The
    /// object inherits from a prototype of its class, which inherits from
    /// %AbstractModuleSource%.prototype.
    pub(crate) fn register_module_source(&mut self, key: &str, class_name: &str) -> VmResult<()> {
        let name = self.text_value(class_name)?;
        self.native_roots.push(name);
        // The object's class, as WebAssembly.Module is, has a prototype of its own.
        let class_proto = self.heap.alloc_object(
            Value::object(self.realm.abstract_module_source_proto),
            Kind::Ordinary,
        );
        let class_proto = match class_proto {
            Ok(proto) => proto,
            Err(error) => {
                self.native_roots.pop();
                return Err(error.into());
            }
        };
        let object = self
            .heap
            .alloc_object(Value::object(class_proto), Kind::Ordinary);
        let name = self.native_roots.pop().unwrap_or(Value::UNDEFINED);
        let object = object.map_err(Exn::from)?;
        self.heap
            .add_property_with(object, crate::heap::names::MODULE_SOURCE_CLASS, name, 0)
            .map_err(Exn::from)?;
        let key: Rc<str> = Rc::from(key);
        let mut record = ModuleRecord::new(Rc::clone(&key));
        record.synthetic = true;
        record.status = Status::Evaluated;
        record.async_order = AsyncOrder::Done;
        record.source_object = Value::object(object);
        let index = self.add_module(record)?;
        self.module_map.insert((key, None, ANY_REALM), index);
        Ok(())
    }

    /// Registers a root module of the host under `key`.
    pub(crate) fn register_root_module(&mut self, key: Rc<str>, index: u32) {
        self.module_map.insert((key, None, self.realm_id), index);
    }

    /// LoadRequestedModules: loads every module the graph of `root` requests.
    pub(crate) fn load_requested_modules(&mut self, root: u32) -> VmResult<()> {
        let mut pending = vec![root];
        let mut visited = std::collections::HashSet::from([root]);
        while let Some(index) = pending.pop() {
            let record = self.module(index)?;
            if record.synthetic {
                continue;
            }
            match record.status {
                Status::New => {}
                // A module that an earlier, failed load finished loading may still request
                // modules that did not load, so its loaded requests are visited again.
                Status::Unlinked => {
                    for &target in &record.loaded {
                        if visited.insert(target) {
                            pending.push(target);
                        }
                    }
                    continue;
                }
                _ => continue,
            }
            let requests = record.requests.clone();
            let mut loaded = Vec::with_capacity(requests.len());
            for request in &requests {
                let target = self.load_imported_module(
                    Some(index),
                    &request.specifier,
                    &request.attributes,
                )?;
                loaded.push(target);
                if visited.insert(target) {
                    pending.push(target);
                }
            }
            let record = self.module_mut(index)?;
            record.loaded = loaded;
            record.status = Status::Unlinked;
        }
        Ok(())
    }

    // ------------------------------------------------------------------ linking

    /// Link(): links the graph of `root`. On an error, every module it began linking is unlinked
    /// again.
    pub(crate) fn link_module(&mut self, root: u32) -> VmResult<()> {
        let mut stack = Vec::new();
        match self.inner_link(root, &mut stack) {
            Ok(()) => Ok(()),
            Err(error) => {
                for index in stack {
                    if let Ok(record) = self.module_mut(index) {
                        record.status = Status::Unlinked;
                    }
                }
                Err(error)
            }
        }
    }

    /// InnerModuleLinking over the graph from `root`, with explicit frames in place of native
    /// recursion so that a long chain of imports cannot exhaust the native stack.
    fn inner_link(&mut self, root: u32, stack: &mut Vec<u32>) -> VmResult<()> {
        let mut dfs = 0;
        let mut frames: Vec<GraphFrame> = Vec::new();
        if let Some(frame) = self.enter_link(root, stack, &mut dfs)? {
            frames.push(frame);
        }
        while let Some(frame) = frames.last_mut() {
            let index = frame.index;
            if let Some(required) = frame.children.get(frame.next).copied() {
                frame.next += 1;
                if let Some(child) = self.enter_link(required, stack, &mut dfs)? {
                    frames.push(child);
                } else {
                    self.after_linking(index, required)?;
                }
                continue;
            }
            frames.pop();
            self.initialize_environment(index)?;
            let record = self.module(index)?;
            if record.dfs_ancestor_index == record.dfs_index {
                while let Some(done) = stack.pop() {
                    self.module_mut(done)?.status = Status::Linked;
                    if done == index {
                        break;
                    }
                }
            }
            if let Some(parent) = frames.last() {
                self.after_linking(parent.index, index)?;
            }
        }
        Ok(())
    }

    /// The first steps of InnerModuleLinking for `index`: a frame over its requests when it
    /// still needs linking, or `None` when it is synthetic or already linking or linked.
    fn enter_link(
        &mut self,
        index: u32,
        stack: &mut Vec<u32>,
        dfs: &mut u32,
    ) -> VmResult<Option<GraphFrame>> {
        let record = self.module(index)?;
        if record.synthetic {
            return Ok(None);
        }
        if matches!(
            record.status,
            Status::Linking
                | Status::Linked
                | Status::EvaluatingAsync
                | Status::Evaluated
                | Status::Evaluating
        ) {
            return Ok(None);
        }
        if record.status != Status::Unlinked {
            return Err(Exn(&Failure::Internal("linking an unloaded module")));
        }
        let children = record.loaded.clone();
        let record = self.module_mut(index)?;
        record.status = Status::Linking;
        record.dfs_index = *dfs;
        record.dfs_ancestor_index = *dfs;
        *dfs += 1;
        stack.push(index);
        Ok(Some(GraphFrame {
            index,
            children,
            next: 0,
        }))
    }

    /// The steps of InnerModuleLinking for `index` after linking its request `required`.
    fn after_linking(&mut self, index: u32, required: u32) -> VmResult<()> {
        let target = self.module(required)?;
        if !target.synthetic && target.status == Status::Linking {
            let ancestor = target.dfs_ancestor_index;
            let record = self.module_mut(index)?;
            record.dfs_ancestor_index = record.dfs_ancestor_index.min(ancestor);
        }
        Ok(())
    }

    /// InitializeEnvironment: checks the indirect exports, resolves the imports, then creates the
    /// environment and its functions.
    fn initialize_environment(&mut self, index: u32) -> VmResult<()> {
        let indirect = self.module(index)?.indirect_exports.clone();
        for entry in &indirect {
            let name = entry.export_name.clone().unwrap_or_else(|| Rc::from(""));
            let resolution = self.resolve_export(index, &name, &mut Vec::new())?;
            if matches!(resolution, Resolution::NotFound | Resolution::Ambiguous) {
                let message = format!("the export '{name}' cannot be resolved");
                return Err(self.syntax_error(&message));
            }
        }
        let record = self.module(index)?;
        let imports = record.imports.clone();
        let loaded = record.loaded.clone();
        for (cell, entry) in imports.iter().enumerate() {
            let target = loaded[entry.request as usize];
            let value = match &entry.import_name {
                ImportName::Namespace => Cell::Value(self.module_namespace(target)?),
                ImportName::DeferredNamespace => Cell::Value(self.deferred_namespace(target)?),
                ImportName::Source => Cell::Value(self.module_source(target)?),
                ImportName::Name(name) => {
                    match self.resolve_export(target, name, &mut Vec::new())? {
                        Resolution::NotFound | Resolution::Ambiguous => {
                            let message = format!("the import '{name}' cannot be resolved");
                            return Err(self.syntax_error(&message));
                        }
                        resolution => self.resolution_cell(&resolution)?,
                    }
                }
            };
            self.module_mut(index)?.cells[cell] = value;
        }
        let meta = self
            .heap
            .alloc_object(Value::NULL, Kind::Ordinary)
            .map_err(Exn::from)?;
        self.module_mut(index)?.meta = Value::object(meta);
        let code = self.module(index)?.init_code;
        let body = self.run_module_init(code, index, Value::object(meta))?;
        let env = match body
            .as_object()
            .map(|object| self.heap.object(object).map(|o| o.kind))
        {
            Some(Ok(Kind::Closure { env, .. })) => env,
            _ => return Err(Exn(&Failure::Internal("module body closure"))),
        };
        let record = self.module_mut(index)?;
        record.body = body;
        record.env = Value::object(ObjRef(env));
        Ok(())
    }

    /// Where a resolved binding is read from.
    fn resolution_cell(&mut self, resolution: &Resolution) -> VmResult<Cell> {
        match resolution {
            Resolution::Namespace { module } => Ok(Cell::Value(self.module_namespace(*module)?)),
            Resolution::Source { module } => Ok(Cell::Value(self.module_source(*module)?)),
            Resolution::Binding { module, name } => {
                let bindings = self.module(*module)?.layout.len();
                self.charge_native_work(bindings as u64)?;
                let record = self.module(*module)?;
                let place = record
                    .layout
                    .iter()
                    .find(|(binding, _)| binding == name)
                    .map(|(_, place)| *place)
                    .ok_or(Exn(&Failure::Internal("module binding")))?;
                match place {
                    ModuleBinding::Env(slot) => Ok(Cell::Slot {
                        module: *module,
                        slot,
                    }),
                    // A local export of a namespace import, which only a deferred one is.
                    ModuleBinding::Import(cell) => {
                        let entry = &record.imports[usize::from(cell)];
                        let target = record.loaded[entry.request as usize];
                        let namespace = match entry.import_name {
                            ImportName::DeferredNamespace => self.deferred_namespace(target)?,
                            _ => self.module_namespace(target)?,
                        };
                        Ok(Cell::Value(namespace))
                    }
                }
            }
            _ => Err(Exn(&Failure::Internal("unresolved binding"))),
        }
    }

    /// ResolveExport(exportName, resolveSet).
    fn resolve_export(
        &mut self,
        index: u32,
        name: &str,
        resolve_set: &mut Vec<(u32, Name)>,
    ) -> VmResult<Resolution> {
        self.check_native_stack()?;
        let record = self.module(index)?;
        if record.synthetic {
            return Ok(if name == "default" {
                Resolution::Binding {
                    module: index,
                    name: Rc::from("default"),
                }
            } else {
                Resolution::NotFound
            });
        }
        if resolve_set
            .iter()
            .any(|(module, seen)| *module == index && &**seen == name)
        {
            // A circular import request.
            return Ok(Resolution::NotFound);
        }
        resolve_set.push((index, Rc::from(name)));
        let entries = record.local_exports.len() + record.indirect_exports.len();
        self.charge_native_work(entries as u64 + 1)?;
        let record = self.module(index)?;
        for entry in &record.local_exports {
            if entry.export_name.as_deref() == Some(name) {
                let local = entry
                    .local
                    .clone()
                    .ok_or(Exn(&Failure::Internal("local export")))?;
                return Ok(Resolution::Binding {
                    module: index,
                    name: local,
                });
            }
        }
        let indirect = record
            .indirect_exports
            .iter()
            .find(|entry| entry.export_name.as_deref() == Some(name))
            .cloned();
        if let Some(entry) = indirect {
            let target = record.loaded[entry.request.unwrap_or(0) as usize];
            return match entry.import_name {
                Some(ExportImportName::All) => Ok(Resolution::Namespace { module: target }),
                Some(ExportImportName::Source) => Ok(Resolution::Source { module: target }),
                Some(ExportImportName::Name(imported)) => {
                    self.resolve_export(target, &imported, resolve_set)
                }
                _ => Err(Exn(&Failure::Internal("indirect export"))),
            };
        }
        if name == "default" {
            return Ok(Resolution::NotFound);
        }
        let stars: Vec<u32> = record
            .star_exports
            .iter()
            .map(|entry| record.loaded[entry.request.unwrap_or(0) as usize])
            .collect();
        let mut star_resolution = Resolution::NotFound;
        for target in stars {
            let resolution = self.resolve_export(target, name, resolve_set)?;
            match resolution {
                Resolution::Ambiguous => return Ok(Resolution::Ambiguous),
                Resolution::NotFound => {}
                found => {
                    if star_resolution == Resolution::NotFound {
                        star_resolution = found;
                    } else if star_resolution != found {
                        return Ok(Resolution::Ambiguous);
                    }
                }
            }
        }
        Ok(star_resolution)
    }

    /// GetExportedNames(exportStarSet).
    fn exported_names(&self, index: u32, star_set: &mut Vec<u32>) -> VmResult<Vec<Name>> {
        let mut names: Vec<Name> = Vec::new();
        let mut seen: HashSet<Name> = HashSet::new();
        let mut pending = vec![index];
        while let Some(module) = pending.pop() {
            if star_set.contains(&module) {
                continue;
            }
            star_set.push(module);
            let record = self.module(module)?;
            let own = record.local_exports.iter().chain(&record.indirect_exports);
            for name in own.filter_map(|entry| entry.export_name.as_ref()) {
                // A star export leaves out `default`.
                if (module == index || &**name != "default") && seen.insert(name.clone()) {
                    names.push(name.clone());
                }
            }
            let stars = record.star_exports.iter().rev();
            pending.extend(stars.map(|entry| record.loaded[entry.request.unwrap_or(0) as usize]));
        }
        Ok(names)
    }

    /// GetModuleNamespace: the module's namespace object, created on first use.
    pub(crate) fn module_namespace(&mut self, index: u32) -> VmResult<Value> {
        let existing = self.module(index)?.namespace;
        if existing.as_object().is_some() {
            return Ok(existing);
        }
        let namespace = self
            .heap
            .alloc_object(Value::NULL, Kind::ModuleNamespace(index))
            .map_err(Exn::from)?;
        let tag = self.intern_value("Module")?;
        self.heap
            .add_property_with(namespace, crate::heap::names::TO_STRING_TAG, tag, 0)
            .map_err(Exn::from)?;
        // Not extensible, so it takes no private member either.
        self.heap
            .object_mut(namespace)
            .map_err(Exn::from)?
            .set_non_extensible();
        // Published before its exports are resolved, which may need it again.
        self.module_mut(index)?.namespace = Value::object(namespace);
        let names = self.exported_names(index, &mut Vec::new())?;
        let mut exports = Vec::new();
        for name in names {
            let resolution = self.resolve_export(index, &name, &mut Vec::new())?;
            if matches!(resolution, Resolution::NotFound | Resolution::Ambiguous) {
                continue;
            }
            let cell = self.resolution_cell(&resolution)?;
            exports.push((JsStr::from_str_lossless(&name), cell));
        }
        exports.sort_by(|(left, _), (right, _)| left.cmp_units(right));
        self.module_mut(index)?.namespace_exports = exports;
        Ok(Value::object(namespace))
    }

    /// GetModuleNamespace for `import defer`: the deferred namespace object of the module, whose
    /// exports are those of its namespace and whose property accesses evaluate it.
    pub(crate) fn deferred_namespace(&mut self, index: u32) -> VmResult<Value> {
        let existing = self.module(index)?.deferred_namespace;
        if existing.as_object().is_some() {
            return Ok(existing);
        }
        if index & DEFERRED_NAMESPACE != 0 {
            return Err(Exn::OUT_OF_MEMORY);
        }
        self.module_namespace(index)?;
        let namespace = self
            .heap
            .alloc_object(
                Value::NULL,
                Kind::ModuleNamespace(index | DEFERRED_NAMESPACE),
            )
            .map_err(Exn::from)?;
        self.native_roots.push(Value::object(namespace));
        let tag = self.intern_value("Deferred Module");
        let namespace = self
            .native_roots
            .pop()
            .and_then(|value| value.as_object())
            .ok_or(Exn(&Failure::Internal("deferred namespace")))?;
        self.heap
            .add_property_with(namespace, crate::heap::names::TO_STRING_TAG, tag?, 0)
            .map_err(Exn::from)?;
        self.heap
            .object_mut(namespace)
            .map_err(Exn::from)?
            .set_non_extensible();
        self.module_mut(index)?.deferred_namespace = Value::object(namespace);
        Ok(Value::object(namespace))
    }

    /// IsModuleSCCEvaluated: a module in a cycle is evaluated only once its whole cycle is,
    /// which the cycle root's status records.
    fn scc_evaluated(&self, index: u32) -> VmResult<bool> {
        let record = self.module(index)?;
        let status = if record.cycle_root == u32::MAX {
            record.status
        } else {
            self.module(record.cycle_root)?.status
        };
        Ok(status == Status::Evaluated)
    }

    /// ReadyForSyncExecution: whether the module's graph can be evaluated now without waiting,
    /// because no module of it is being evaluated or has top-level await.
    fn ready_for_sync_execution(&self, index: u32, seen: &mut Vec<u32>) -> VmResult<bool> {
        let mut pending = vec![index];
        while let Some(index) = pending.pop() {
            if seen.contains(&index) {
                continue;
            }
            seen.push(index);
            let record = self.module(index)?;
            if record.synthetic || self.scc_evaluated(index)? {
                continue;
            }
            if matches!(record.status, Status::Evaluating | Status::EvaluatingAsync)
                || record.has_await
            {
                return Ok(false);
            }
            pending.extend(record.loaded.iter().rev());
        }
        Ok(true)
    }

    /// EnsureDeferredNamespaceEvaluation: evaluates the module of a deferred namespace on its
    /// first property access, throwing its evaluation error, or a TypeError when it cannot be
    /// evaluated synchronously now.
    fn ensure_deferred_evaluation(&mut self, index: u32) -> VmResult<()> {
        let record = self.module(index)?;
        if record.synthetic {
            return Ok(());
        }
        if !self.ready_for_sync_execution(index, &mut Vec::new())? {
            return Err(self.throw_error(
                ErrorKind::Type,
                "a deferred module cannot be evaluated while its graph is evaluating",
            ));
        }
        let promise = self
            .evaluate_module(index)?
            .as_object()
            .ok_or(Exn(&Failure::Internal("evaluation promise")))?;
        match self.promise_state(promise)? {
            FULFILLED => Ok(()),
            REJECTED => {
                let reason =
                    self.private_slot(Value::object(promise), crate::heap::names::PROMISE_RESULT)?;
                Err(self.throw_value(reason))
            }
            _ => Err(Exn(&Failure::Internal("deferred evaluation pending"))),
        }
    }

    /// GatherAsynchronousTransitiveDependencies: the modules with top-level await that the
    /// module's graph reaches without passing through one, which `import defer` evaluates
    /// eagerly.
    fn gather_async_dependencies(
        &self,
        index: u32,
        seen: &mut Vec<u32>,
        result: &mut Vec<u32>,
    ) -> VmResult<()> {
        let mut pending = vec![index];
        while let Some(index) = pending.pop() {
            if seen.contains(&index) {
                continue;
            }
            seen.push(index);
            let record = self.module(index)?;
            if record.synthetic
                || record.status == Status::Evaluating
                || self.scc_evaluated(index)?
            {
                continue;
            }
            if record.has_await {
                if !result.contains(&index) {
                    result.push(index);
                }
                continue;
            }
            pending.extend(record.loaded.iter().rev());
        }
        Ok(())
    }

    /// The value in a cell, or `None` while its binding is uninitialized.
    fn cell_value(&self, cell: Cell) -> VmResult<Option<Value>> {
        match cell {
            Cell::Value(value) => Ok(Some(value)),
            Cell::Slot { module, slot } => {
                let Some(env) = self.module(module)?.env.as_object() else {
                    return Ok(None);
                };
                let value = self.heap.env_get(env, slot).map_err(Exn::from)?;
                Ok((!value.is_hole()).then_some(value))
            }
            Cell::Unresolved => Err(Exn(&Failure::Internal("unresolved import"))),
        }
    }

    /// `LdaImport`: the value of the import entry `cell` of the module `module`.
    #[inline(never)]
    pub(crate) fn load_import(&mut self, module: Value, cell: u16) -> VmResult<Value> {
        let index = module
            .as_number()
            .map(|number| number as u32)
            .ok_or(Exn(&Failure::Internal("module index")))?;
        let record = self.module(index)?;
        let value = record
            .cells
            .get(usize::from(cell))
            .copied()
            .ok_or(Exn(&Failure::Internal("import cell")))?;
        if let Some(value) = self.cell_value(value)? {
            return Ok(value);
        }
        let name = self.module(index)?.imports[usize::from(cell)].local.clone();
        let message = format!("Cannot access '{name}' before initialization");
        Err(self.throw_error(ErrorKind::Reference, &message))
    }

    // ------------------------------------------------------------------ evaluation

    /// Evaluate(): evaluates the graph of a linked module, returning the promise of its
    /// evaluation.
    pub(crate) fn evaluate_module(&mut self, root: u32) -> VmResult<Value> {
        let mut module = root;
        let record = self.module(module)?;
        if record.synthetic {
            let promise = self.new_promise(self.realm.promise_proto)?;
            self.settle_promise(promise, FULFILLED, Value::UNDEFINED)?;
            return Ok(Value::object(promise));
        }
        // An evaluation that failed before its cycle was complete left no cycle root.
        if matches!(record.status, Status::EvaluatingAsync | Status::Evaluated)
            && record.cycle_root != u32::MAX
        {
            module = record.cycle_root;
        }
        let capability = self.module(module)?.capability;
        if capability.as_object().is_some() {
            return Ok(capability);
        }
        let promise = self.new_promise(self.realm.promise_proto)?;
        self.module_mut(module)?.capability = Value::object(promise);
        let mut stack = Vec::new();
        let result = self.inner_evaluate(module, &mut stack);
        // Evaluation ran script, which may have moved the promise.
        let promise = self
            .module(module)?
            .capability
            .as_object()
            .ok_or(Exn(&Failure::Internal("module capability")))?;
        match result {
            Ok(_) => {
                let record = self.module(module)?;
                if !matches!(record.async_order, AsyncOrder::Order(_)) {
                    self.settle_promise(promise, FULFILLED, Value::UNDEFINED)?;
                }
            }
            Err(Exn::THROWN) => {
                let error = self.thrown_value(Exn::THROWN)?;
                for index in stack {
                    let record = self.module_mut(index)?;
                    record.status = Status::Evaluated;
                    record.error = Some(error);
                }
                self.settle_promise(promise, REJECTED, error)?;
            }
            Err(other) => return Err(other),
        }
        Ok(Value::object(promise))
    }

    /// InnerModuleEvaluation over the graph from `root`, with explicit frames in place of
    /// native recursion so that a long chain of imports cannot exhaust the native stack.
    fn inner_evaluate(&mut self, root: u32, stack: &mut Vec<u32>) -> VmResult<()> {
        let mut dfs = 0;
        let mut frames: Vec<GraphFrame> = Vec::new();
        if let Some(frame) = self.enter_evaluation(root, stack, &mut dfs)? {
            frames.push(frame);
        }
        while let Some(frame) = frames.last_mut() {
            let index = frame.index;
            if let Some(required) = frame.children.get(frame.next).copied() {
                frame.next += 1;
                if let Some(child) = self.enter_evaluation(required, stack, &mut dfs)? {
                    frames.push(child);
                } else {
                    self.after_evaluating(index, required)?;
                }
                continue;
            }
            frames.pop();
            self.finish_evaluation(index, stack)?;
            if let Some(parent) = frames.last() {
                self.after_evaluating(parent.index, index)?;
            }
        }
        Ok(())
    }

    /// The first steps of InnerModuleEvaluation for `index`: a frame over the requests it
    /// evaluates when it still needs evaluating, `None` when it is synthetic, evaluating or
    /// evaluated, or its earlier evaluation error.
    fn enter_evaluation(
        &mut self,
        index: u32,
        stack: &mut Vec<u32>,
        dfs: &mut u32,
    ) -> VmResult<Option<GraphFrame>> {
        let record = self.module(index)?;
        if record.synthetic {
            return Ok(None);
        }
        match record.status {
            Status::EvaluatingAsync | Status::Evaluated => {
                return match record.error {
                    Some(error) => {
                        self.exception = error;
                        Err(Exn::THROWN)
                    }
                    None => Ok(None),
                };
            }
            Status::Evaluating => return Ok(None),
            Status::Linked => {}
            _ => return Err(Exn(&Failure::Internal("evaluating an unlinked module"))),
        }
        // A deferred request evaluates only the asynchronous dependencies of its module, and a
        // source request none of it.
        let mut evaluation_list = Vec::with_capacity(record.loaded.len());
        for (request, &required) in record.requests.iter().zip(&record.loaded) {
            match request.phase {
                ast::ImportPhase::Evaluation => evaluation_list.push(required),
                ast::ImportPhase::Defer => {
                    self.gather_async_dependencies(
                        required,
                        &mut Vec::new(),
                        &mut evaluation_list,
                    )?;
                }
                ast::ImportPhase::Source => {}
            }
        }
        let record = self.module_mut(index)?;
        record.status = Status::Evaluating;
        record.dfs_index = *dfs;
        record.dfs_ancestor_index = *dfs;
        record.pending_async = 0;
        *dfs += 1;
        stack.push(index);
        Ok(Some(GraphFrame {
            index,
            children: evaluation_list,
            next: 0,
        }))
    }

    /// The steps of InnerModuleEvaluation for `index` after evaluating its request `required`.
    fn after_evaluating(&mut self, index: u32, mut required: u32) -> VmResult<()> {
        let target = self.module(required)?;
        if target.synthetic {
            return Ok(());
        }
        if target.status == Status::Evaluating {
            let ancestor = target.dfs_ancestor_index;
            let record = self.module_mut(index)?;
            record.dfs_ancestor_index = record.dfs_ancestor_index.min(ancestor);
        } else {
            if target.cycle_root != u32::MAX {
                required = target.cycle_root;
            }
            let root = self.module(required)?;
            if let Some(error) = root.error {
                self.exception = error;
                return Err(Exn::THROWN);
            }
        }
        if let AsyncOrder::Order(_) = self.module(required)?.async_order {
            self.module_mut(index)?.pending_async += 1;
            let parents = &mut self.module_mut(required)?.async_parents;
            parents.push(index);
        }
        Ok(())
    }

    /// The last steps of InnerModuleEvaluation for `index`, once its requests are evaluated:
    /// runs it, or schedules it when it is asynchronous, then completes its strongly connected
    /// component when it is the component's root.
    fn finish_evaluation(&mut self, index: u32, stack: &mut Vec<u32>) -> VmResult<()> {
        let record = self.module(index)?;
        if record.pending_async > 0 || record.has_await {
            let order = self.async_evaluation_count;
            self.async_evaluation_count += 1;
            let record = self.module_mut(index)?;
            record.async_order = AsyncOrder::Order(order);
            if record.pending_async == 0 {
                self.execute_async_module(index)?;
            }
        } else {
            self.execute_module(index)?;
        }
        let record = self.module(index)?;
        if record.dfs_ancestor_index == record.dfs_index {
            while let Some(done) = stack.pop() {
                let record = self.module_mut(done)?;
                record.status = match record.async_order {
                    AsyncOrder::Order(_) => Status::EvaluatingAsync,
                    _ => Status::Evaluated,
                };
                record.cycle_root = index;
                if done == index {
                    break;
                }
            }
        }
        Ok(())
    }

    /// ExecuteModule for a module without top-level await: runs its body.
    fn execute_module(&mut self, index: u32) -> VmResult<()> {
        let body = self.module(index)?.body;
        self.call_value(body, Value::UNDEFINED, &[])?;
        Ok(())
    }

    /// ExecuteAsyncModule: runs the body of an async module, whose promise settles it.
    fn execute_async_module(&mut self, index: u32) -> VmResult<()> {
        let body = self.module(index)?.body;
        let promise = self.call_value(body, Value::UNDEFINED, &[])?;
        let promise = promise
            .as_object()
            .ok_or(Exn(&Failure::Internal("async module promise")))?;
        self.native_roots.push(Value::object(promise));
        let id = Value::number(f64::from(index));
        let fulfilled = self.bound_native(Native::ModuleAsyncFulfilled, id, &[]);
        let fulfilled = match fulfilled {
            Ok(value) => value,
            Err(error) => {
                self.native_roots.pop();
                return Err(error);
            }
        };
        self.native_roots.push(fulfilled);
        let rejected = self.bound_native(Native::ModuleAsyncRejected, id, &[]);
        let fulfilled = self.native_roots.pop().unwrap_or(Value::UNDEFINED);
        let promise = self
            .native_roots
            .pop()
            .and_then(Value::as_object)
            .ok_or(Exn(&Failure::Internal("async module promise")))?;
        self.perform_then(promise, fulfilled, rejected?, Value::UNDEFINED)
    }

    /// GatherAvailableAncestors.
    fn gather_available_ancestors(&mut self, index: u32, list: &mut Vec<u32>) -> VmResult<()> {
        // A stack instead of recursion, as the graph can be as deep as it likes. The parents of a
        // module come before the parents that are left of the module above it.
        let mut pending = self.module(index)?.async_parents.clone();
        pending.reverse();
        while let Some(parent) = pending.pop() {
            if list.contains(&parent) {
                continue;
            }
            let root = self.module(parent)?.cycle_root;
            if self.module(root)?.error.is_some() {
                continue;
            }
            let record = self.module_mut(parent)?;
            record.pending_async = record.pending_async.saturating_sub(1);
            if record.pending_async == 0 {
                list.push(parent);
                if !record.has_await {
                    pending.extend(record.async_parents.iter().rev());
                }
            }
        }
        Ok(())
    }

    /// AsyncModuleExecutionFulfilled.
    pub(crate) fn async_module_fulfilled(&mut self, index: u32) -> VmResult<()> {
        let record = self.module(index)?;
        if record.status == Status::Evaluated {
            return Ok(());
        }
        let record = self.module_mut(index)?;
        record.async_order = AsyncOrder::Done;
        record.status = Status::Evaluated;
        let capability = record.capability;
        if let Some(promise) = capability.as_object() {
            self.settle_promise(promise, FULFILLED, Value::UNDEFINED)?;
        }
        let mut list = Vec::new();
        self.gather_available_ancestors(index, &mut list)?;
        let mut ordered = Vec::with_capacity(list.len());
        for module in list {
            let order = match self.module(module)?.async_order {
                AsyncOrder::Order(order) => order,
                _ => u64::MAX,
            };
            ordered.push((order, module));
        }
        ordered.sort_unstable();
        for (_, module) in ordered {
            let record = self.module(module)?;
            if record.status == Status::Evaluated {
                continue;
            }
            if record.has_await {
                self.execute_async_module(module)?;
                continue;
            }
            match self.execute_module(module) {
                Ok(()) => {
                    let record = self.module_mut(module)?;
                    record.async_order = AsyncOrder::Done;
                    record.status = Status::Evaluated;
                    let capability = record.capability;
                    if let Some(promise) = capability.as_object() {
                        self.settle_promise(promise, FULFILLED, Value::UNDEFINED)?;
                    }
                }
                Err(Exn::THROWN) => {
                    let error = self.thrown_value(Exn::THROWN)?;
                    self.async_module_rejected(module, error)?;
                }
                Err(other) => return Err(other),
            }
        }
        Ok(())
    }

    /// AsyncModuleExecutionRejected.
    pub(crate) fn async_module_rejected(&mut self, index: u32, error: Value) -> VmResult<()> {
        let mut pending = vec![index];
        while let Some(index) = pending.pop() {
            let record = self.module_mut(index)?;
            if record.status == Status::Evaluated {
                continue;
            }
            record.error = Some(error);
            record.status = Status::Evaluated;
            record.async_order = AsyncOrder::Done;
            pending.extend(record.async_parents.iter().rev());
            let capability = record.capability;
            // The module's own promise rejects before its parents', so a rejection reaches the
            // importers of the module that failed first.
            if let Some(promise) = capability.as_object() {
                self.settle_promise(promise, REJECTED, error)?;
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------------ dynamic import

    /// EvaluateImportCall after the specifier and attributes are known (ContinueDynamicImport):
    /// loads, links and evaluates the module, then fulfils `promise` with its namespace.
    pub(crate) fn dynamic_import(
        &mut self,
        promise: ObjRef,
        referrer: Option<u32>,
        specifier: &str,
        attributes: &[(Rc<str>, Rc<str>)],
        phase: u8,
    ) -> VmResult<()> {
        self.native_roots.push(Value::object(promise));
        let result = self.dynamic_import_steps(promise, referrer, specifier, attributes, phase);
        self.native_roots.pop();
        match result {
            Ok(()) => Ok(()),
            Err(Exn::THROWN) => {
                let reason = self.thrown_value(Exn::THROWN)?;
                self.settle_promise(promise, REJECTED, reason)
            }
            Err(other) => Err(other),
        }
    }

    fn dynamic_import_steps(
        &mut self,
        promise: ObjRef,
        referrer: Option<u32>,
        specifier: &str,
        attributes: &[(Rc<str>, Rc<str>)],
        phase: u8,
    ) -> VmResult<()> {
        let module = self.load_imported_module(referrer, specifier, attributes)?;
        if phase == IMPORT_PHASE_SOURCE {
            let source = self.module_source(module)?;
            return self.settle_promise(promise, FULFILLED, source);
        }
        // LoadRequestedModules settles its promise now; linking and evaluation continue in a
        // job, as the spec's promise reactions run them.
        let load = self.new_promise(self.realm.promise_proto)?;
        match self.load_requested_modules(module) {
            Ok(()) => self.settle_promise(load, FULFILLED, Value::UNDEFINED)?,
            Err(Exn::THROWN) => {
                let reason = self.thrown_value(Exn::THROWN)?;
                self.settle_promise(load, REJECTED, reason)?;
            }
            Err(other) => return Err(other),
        }
        let bound = [Value::object(promise), Value::number(f64::from(phase))];
        self.then_natives(
            load,
            Native::DynamicImportLink,
            Native::DynamicImportRejected,
            module,
            &bound,
        )
    }

    /// PerformPromiseThen of `watched` with two natives bound to the module `module` and to
    /// `bound`. No script runs here, so the values stay where they are.
    fn then_natives(
        &mut self,
        watched: ObjRef,
        fulfilled: Native,
        rejected: Native,
        module: u32,
        bound: &[Value],
    ) -> VmResult<()> {
        let id = Value::number(f64::from(module));
        let fulfilled = self.bound_native(fulfilled, id, bound)?;
        let rejected = self.bound_native(rejected, id, bound)?;
        self.perform_then(watched, fulfilled, rejected, Value::UNDEFINED)
    }

    /// The continuation of `import()` once the graph has loaded: links and evaluates it, then
    /// settles the import's promise, which the native roots hold at `root`.
    fn import_link_steps(&mut self, module: u32, root: usize, phase: u8) -> VmResult<()> {
        self.link_module(module)?;
        if phase == IMPORT_PHASE_DEFER {
            return self.import_defer_steps(module, root);
        }
        let evaluation = self.evaluate_module(module)?;
        let evaluation = evaluation
            .as_object()
            .ok_or(Exn(&Failure::Internal("evaluation promise")))?;
        // Evaluation ran script, which may have moved the import's promise.
        let promise = self.native_roots[root];
        self.then_natives(
            evaluation,
            Native::DynamicImportFulfilled,
            Native::DynamicImportRejected,
            module,
            &[promise],
        )
    }

    /// `import.defer()` once the graph has linked: evaluates the module's asynchronous
    /// dependencies, then fulfils the import's promise, which the native roots hold at `root`,
    /// with the deferred namespace once every one of them has.
    fn import_defer_steps(&mut self, module: u32, root: usize) -> VmResult<()> {
        let mut pending = Vec::new();
        self.gather_async_dependencies(module, &mut Vec::new(), &mut pending)?;
        if pending.is_empty() {
            let namespace = self.deferred_namespace(module)?;
            let promise = self.native_roots[root]
                .as_object()
                .ok_or(Exn(&Failure::Internal("import promise")))?;
            return self.settle_promise(promise, FULFILLED, namespace);
        }
        // The count of evaluations still pending, shared by their reactions.
        let counter = crate::builtins::new_array(self)?;
        crate::builtins::store_element(self, counter, 0, Value::number(pending.len() as f64))?;
        self.native_roots.push(Value::object(counter));
        let result = (|| {
            for &dependency in &pending {
                let evaluation = self
                    .evaluate_module(dependency)?
                    .as_object()
                    .ok_or(Exn(&Failure::Internal("evaluation promise")))?;
                // Evaluation ran script, which may have moved the promise and the counter.
                let promise = self.native_roots[root];
                let counter = self.native_roots[root + 1];
                self.then_natives(
                    evaluation,
                    Native::DynamicImportDeferStep,
                    Native::DynamicImportRejected,
                    module,
                    &[promise, counter],
                )?;
            }
            Ok(())
        })();
        self.native_roots.truncate(root + 1);
        result
    }

    /// Runs the environment initialization of a module, returning its body function.
    fn run_module_init(&mut self, code: u32, index: u32, meta: Value) -> VmResult<Value> {
        // The property of a deferred namespace evaluates its module, which can read another.
        self.check_native_stack()?;
        self.run_code_with_args(
            code,
            &[Value::UNDEFINED, Value::number(f64::from(index)), meta],
        )
    }
}

/// The phases of `import.source()` and `import.defer()`; `import()` is phase 0.
pub(crate) const IMPORT_PHASE_SOURCE: u8 = 1;
pub(crate) const IMPORT_PHASE_DEFER: u8 = 2;

/// The module index that a module-bound native carries as its `this`.
fn bound_module(vm: &mut Vm, this: Value) -> VmResult<u32> {
    let _ = vm;
    this.as_number()
        .map(|number| number as u32)
        .ok_or(Exn(&Failure::Internal("module index")))
}

pub(crate) fn async_fulfilled(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let index = bound_module(vm, this)?;
    vm.async_module_fulfilled(index)?;
    Ok(Value::UNDEFINED)
}

pub(crate) fn async_rejected(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let index = bound_module(vm, this)?;
    let error = args.first().copied().unwrap_or(Value::UNDEFINED);
    vm.async_module_rejected(index, error)?;
    Ok(Value::UNDEFINED)
}

/// Fulfils a dynamic import's promise, its first bound value, with the module's namespace.
pub(crate) fn import_fulfilled(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let index = bound_module(vm, this)?;
    let promise = args
        .first()
        .and_then(|value| value.as_object())
        .ok_or(Exn(&Failure::Internal("import promise")))?;
    match vm.module_namespace(index) {
        Ok(namespace) => vm.settle_promise(promise, FULFILLED, namespace)?,
        Err(Exn::THROWN) => {
            let reason = vm.thrown_value(Exn::THROWN)?;
            vm.settle_promise(promise, REJECTED, reason)?;
        }
        Err(other) => return Err(other),
    }
    Ok(Value::UNDEFINED)
}

/// Links and evaluates the graph of a dynamic import once it has loaded. The bound values are the
/// import's promise and the phase.
pub(crate) fn import_link(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let index = bound_module(vm, this)?;
    let promise = args.first().copied().unwrap_or(Value::UNDEFINED);
    let phase = args
        .get(1)
        .and_then(|value| value.as_number())
        .map_or(0, |number| number as u8);
    let root = vm.native_roots.len();
    vm.native_roots.push(promise);
    let result = vm.import_link_steps(index, root, phase);
    let promise = vm.native_roots[root].as_object();
    vm.native_roots.truncate(root);
    let promise = promise.ok_or(Exn(&Failure::Internal("import promise")))?;
    match result {
        Ok(()) => {}
        Err(Exn::THROWN) => {
            let reason = vm.thrown_value(Exn::THROWN)?;
            vm.settle_promise(promise, REJECTED, reason)?;
        }
        Err(other) => return Err(other),
    }
    Ok(Value::UNDEFINED)
}

/// Counts down the asynchronous dependencies of an `import.defer()`, whose promise and counter
/// are the bound values, and fulfils the promise with the deferred namespace after the last.
pub(crate) fn import_defer_step(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let index = bound_module(vm, this)?;
    let (Some(promise), Some(counter)) = (
        args.first().and_then(|value| value.as_object()),
        args.get(1).and_then(|value| value.as_object()),
    ) else {
        return Err(Exn(&Failure::Internal("import.defer step")));
    };
    let left = vm
        .array_entry(counter, 0)?
        .as_number()
        .ok_or(Exn(&Failure::Internal("import.defer counter")))?
        - 1.0;
    crate::builtins::store_element(vm, counter, 0, Value::number(left))?;
    if left > 0.0 {
        return Ok(Value::UNDEFINED);
    }
    vm.native_roots.push(Value::object(promise));
    let namespace = vm.deferred_namespace(index);
    let promise = vm
        .native_roots
        .pop()
        .and_then(|value| value.as_object())
        .ok_or(Exn(&Failure::Internal("import promise")))?;
    match namespace {
        Ok(namespace) => vm.settle_promise(promise, FULFILLED, namespace)?,
        Err(Exn::THROWN) => {
            let reason = vm.thrown_value(Exn::THROWN)?;
            vm.settle_promise(promise, REJECTED, reason)?;
        }
        Err(other) => return Err(other),
    }
    Ok(Value::UNDEFINED)
}

/// get %AbstractModuleSource%.prototype[@@toStringTag]: the [[ModuleSourceClassName]] of a
/// module source object, and undefined for any other value.
pub(crate) fn module_source_class(vm: &mut Vm, this: Value) -> VmResult<Value> {
    vm.private_slot(this, crate::heap::names::MODULE_SOURCE_CLASS)
}

/// Rejects a dynamic import's promise, its first bound value, with the loading or evaluation
/// error.
pub(crate) fn import_rejected(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let promise = args
        .first()
        .and_then(|value| value.as_object())
        .ok_or(Exn(&Failure::Internal("import promise")))?;
    // The reason follows the bound values.
    let reason = args
        .get(1..)
        .and_then(<[Value]>::last)
        .copied()
        .unwrap_or(Value::UNDEFINED);
    vm.settle_promise(promise, REJECTED, reason)?;
    Ok(Value::UNDEFINED)
}

// ---------------------------------------------------------------------- namespace objects

/// The payload of a namespace object: its module's index, with `DEFERRED_NAMESPACE` set on a
/// deferred namespace.
pub(crate) fn namespace_module(vm: &Vm, object: ObjRef) -> Option<u32> {
    match vm.heap.object(object).map(|record| record.kind) {
        Ok(Kind::ModuleNamespace(index)) => Some(index),
        _ => None,
    }
}

/// The bit of a namespace object's payload that marks the deferred namespace of `import defer`;
/// the other bits are the module's index.
pub(crate) const DEFERRED_NAMESPACE: u32 = 1 << 31;

/// The module of a namespace payload, and whether the namespace is deferred.
fn split_namespace(payload: u32) -> (u32, bool) {
    (
        payload & !DEFERRED_NAMESPACE,
        payload & DEFERRED_NAMESPACE != 0,
    )
}

/// The export of a namespace named `key`, when the key is a string; `None` for a key that the
/// namespace treats as an ordinary property: a symbol, or `then` on a deferred namespace
/// (IsSymbolLikeNamespaceKey). Any other key of a deferred namespace evaluates its module.
fn namespace_export(vm: &mut Vm, payload: u32, key: Key) -> VmResult<Option<Option<Cell>>> {
    let (module, deferred) = split_namespace(payload);
    let name = match key {
        Key::Atom(atom) => {
            if vm.heap.atoms.is_symbol(atom) {
                return Ok(None);
            }
            vm.heap
                .atoms
                .name(atom)
                .ok_or(Exn(&Failure::Internal("atom text")))?
                .try_clone()
                .ok_or(Exn::OUT_OF_MEMORY)?
        }
        Key::Index(index) => JsStr::from_str_lossless(&index.to_string()),
        Key::Absent => return Ok(Some(None)),
    };
    if deferred {
        if name.cmp_units(&JsStr::from_str_lossless("then")) == std::cmp::Ordering::Equal {
            return Ok(None);
        }
        vm.ensure_deferred_evaluation(module)?;
    }
    let exports = &vm.module(module)?.namespace_exports;
    Ok(Some(
        exports
            .binary_search_by(|(export, _)| export.cmp_units(&name))
            .ok()
            .map(|position| exports[position].1),
    ))
}

/// [[Get]] of an export: a ReferenceError while its binding is uninitialized.
fn namespace_value(vm: &mut Vm, cell: Cell) -> VmResult<Value> {
    match vm.cell_value(cell)? {
        Some(value) => Ok(value),
        None => Err(vm.throw_error(
            ErrorKind::Reference,
            "Cannot access a module export before its initialization",
        )),
    }
}

/// [[Get]].
pub(crate) fn get(vm: &mut Vm, object: ObjRef, module: u32, key: Key) -> VmResult<Value> {
    match namespace_export(vm, module, key)? {
        None => {
            let Key::Atom(atom) = key else {
                return Ok(Value::UNDEFINED);
            };
            let record = *vm.heap.object(object).map_err(Exn::from)?;
            match vm.heap.own_property(&record, atom) {
                Some((slot, _)) => Ok(vm.heap.slot_value(&record, slot).map_err(Exn::from)?),
                None => Ok(Value::UNDEFINED),
            }
        }
        Some(None) => Ok(Value::UNDEFINED),
        Some(Some(cell)) => namespace_value(vm, cell),
    }
}

/// [[GetOwnProperty]].
pub(crate) fn get_own_property(
    vm: &mut Vm,
    object: ObjRef,
    module: u32,
    key: Key,
) -> VmResult<Option<PropertyDescriptor>> {
    match namespace_export(vm, module, key)? {
        None => {
            let Key::Atom(atom) = key else {
                return Ok(None);
            };
            let record = *vm.heap.object(object).map_err(Exn::from)?;
            let Some((slot, attrs)) = vm.heap.own_property(&record, atom) else {
                return Ok(None);
            };
            let value = vm.heap.slot_value(&record, slot).map_err(Exn::from)?;
            Ok(Some(crate::builtins::data_descriptor(value, attrs)))
        }
        Some(None) => Ok(None),
        Some(Some(cell)) => {
            let value = namespace_value(vm, cell)?;
            Ok(Some(crate::builtins::data_descriptor(
                value,
                ATTR_WRITABLE | ATTR_ENUMERABLE,
            )))
        }
    }
}

/// [[DefineOwnProperty]].
pub(crate) fn define_property(
    vm: &mut Vm,
    object: ObjRef,
    module: u32,
    key: Key,
    desc: &PropertyDescriptor,
) -> VmResult<bool> {
    if namespace_export(vm, module, key)?.is_none() {
        // A symbol key: OrdinaryDefineOwnProperty on a non-extensible object.
        let current = get_own_property(vm, object, module, key)?;
        let Some(current) = current else {
            return Ok(false);
        };
        return vm.is_compatible_descriptor(false, desc, Some(&current));
    }
    let Some(current) = get_own_property(vm, object, module, key)? else {
        return Ok(false);
    };
    if desc.configurable == Some(true)
        || desc.enumerable == Some(false)
        || desc.get.is_some()
        || desc.set.is_some()
        || desc.writable == Some(false)
    {
        return Ok(false);
    }
    match desc.value {
        Some(value) => vm.same_value(value, current.value.unwrap_or(Value::UNDEFINED)),
        None => Ok(true),
    }
}

/// [[HasProperty]].
pub(crate) fn has(vm: &mut Vm, object: ObjRef, module: u32, key: Key) -> VmResult<bool> {
    match namespace_export(vm, module, key)? {
        None => Ok(get_own_property(vm, object, module, key)?.is_some()),
        Some(found) => Ok(found.is_some()),
    }
}

/// [[Delete]].
pub(crate) fn delete(vm: &mut Vm, object: ObjRef, module: u32, key: Key) -> VmResult<bool> {
    match namespace_export(vm, module, key)? {
        None => Ok(get_own_property(vm, object, module, key)?.is_none()),
        Some(found) => Ok(found.is_none()),
    }
}

/// [[OwnPropertyKeys]]: the export names, then the symbol keys. A deferred namespace evaluates
/// its module first, and has no `then`.
pub(crate) fn own_keys(vm: &mut Vm, object: ObjRef, payload: u32) -> VmResult<Vec<Key>> {
    let (module, deferred) = split_namespace(payload);
    if deferred {
        vm.ensure_deferred_evaluation(module)?;
    }
    let then = JsStr::from_str_lossless("then");
    let exports = &vm.module(module)?.namespace_exports;
    let names = exports
        .iter()
        .map(|(name, _)| name)
        .filter(|name| !deferred || name.cmp_units(&then) != std::cmp::Ordering::Equal)
        .map(JsStr::try_clone)
        .collect::<Option<Vec<_>>>()
        .ok_or(Exn::OUT_OF_MEMORY)?;
    let mut keys = Vec::with_capacity(names.len() + 1);
    for name in names {
        let value = vm.alloc_string_value(name)?;
        keys.push(vm.property_key(value, true)?);
    }
    let record = *vm.heap.object(object).map_err(Exn::from)?;
    for (atom, _) in vm.heap.own_named(&record).map_err(Exn::from)? {
        if vm.heap.atoms.is_public_symbol(atom) {
            keys.push(Key::Atom(atom));
        }
    }
    Ok(keys)
}
