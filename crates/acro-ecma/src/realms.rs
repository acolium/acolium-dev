//! Several realms in one agent (ECMA-262 9.3): each has its own intrinsics, global object and
//! global declarations, while the heap, the job queue and the code table are shared.
//!
//! The current realm's records live in `Vm::realm` and `Vm::global_names`; the others wait in
//! `Vm::realms`. Code records the realm it was compiled in and a built-in function the realm
//! that made it. The interpreter enters a function's realm when it runs it: on a change of code
//! in a frame, at the start of a dispatch, and around a built-in call. Each check sits behind a
//! comparison that is false while a single realm runs.

use std::rc::Rc;

use crate::builtins::Native;
use crate::compiler::GlobalNames;
use crate::heap::{Kind, NO_OBJECT};
use crate::ops::{Key, PropertyDescriptor};
use crate::string::JsStr;
use crate::value::{ObjRef, Value};
use crate::vm::{ErrorKind, Exn, Realm, Vm, VmResult};

/// A realm other than the current one.
pub(crate) struct InactiveRealm {
    pub(crate) realm: Realm,
    pub(crate) global_names: GlobalNames,
}

/// The method that Temporal adds to `Date.prototype`.
#[cfg(feature = "temporal")]
const TO_TEMPORAL_INSTANT: &str = "toTemporalInstant";

/// A global that the host defined, which every realm the host creates later also gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HostGlobal {
    /// A function that runs a string as a script of its realm.
    ScriptEvaluator,
    /// %AbstractModuleSource%.
    AbstractModuleSource,
    /// A function that creates a realm and runs the host's setup script in it.
    RealmCreator,
    /// A callable object with an [[IsHTMLDDA]] slot, like `document.all`.
    HtmlDda,
    /// The Temporal namespace object, which is incomplete and so is not a global by default.
    #[cfg(feature = "temporal")]
    Temporal,
    /// The Intl object (ECMA-402), which a host opts in to because of its data and start-up cost.
    #[cfg(feature = "intl")]
    Intl,
}

impl Vm {
    /// Makes realm `id` the current realm, keeping the current one in `Vm::realms`.
    #[cold]
    #[inline(never)]
    pub(crate) fn enter_realm(&mut self, id: u16) {
        if id == self.realm_id {
            return;
        }
        let Some(next) = self.realms.get_mut(usize::from(id)).and_then(Option::take) else {
            debug_assert!(false, "unknown realm {id}");
            return;
        };
        let previous = InactiveRealm {
            realm: core::mem::replace(&mut self.realm, next.realm),
            global_names: core::mem::replace(&mut self.global_names, next.global_names),
        };
        if let Some(slot) = self.realms.get_mut(usize::from(self.realm_id)) {
            *slot = Some(previous);
        }
        self.realm_id = id;
    }

    /// Runs `run` in realm `id`, then goes back to the current realm, which stays alive meanwhile
    /// even when nothing else refers to it.
    pub(crate) fn in_realm<T>(&mut self, id: u16, run: impl FnOnce(&mut Self) -> T) -> T {
        let caller = self.realm_id;
        self.realm_callers.push(caller);
        self.enter_realm(id);
        let result = run(self);
        self.enter_realm(caller);
        self.realm_callers.pop();
        result
    }

    /// Throws an error of `kind` made by realm `realm`, such as one that ECMA-262 creates in the
    /// callee's or the caller's execution context rather than the running one.
    #[cold]
    #[inline(never)]
    pub(crate) fn throw_error_in_realm(
        &mut self,
        realm: u16,
        kind: ErrorKind,
        message: &str,
    ) -> Exn {
        if realm == self.realm_id {
            return self.throw_error(kind, message);
        }
        let current = self.realm_id;
        self.enter_realm(realm);
        let error = self.throw_error(kind, message);
        self.enter_realm(current);
        error
    }

    /// The realm of code `code`.
    pub(crate) fn code_realm(&self, code: u32) -> u16 {
        self.codes
            .get(code as usize)
            .map_or(self.realm_id, |code| code.realm)
    }

    /// The global object of realm `realm`.
    pub(crate) fn realm_global(&self, realm: u16) -> ObjRef {
        self.realm_record(realm)
            .map_or(self.realm.global, |record| record.global)
    }

    /// %Function.prototype% of realm `realm`.
    pub(crate) fn realm_function_proto(&self, realm: u16) -> ObjRef {
        self.realm_record(realm)
            .map_or(self.realm.function_proto, |record| record.function_proto)
    }

    /// %ThrowTypeError% of realm `realm`.
    pub(crate) fn realm_throw_type_error(&self, realm: u16) -> ObjRef {
        self.realm_record(realm)
            .map_or(self.realm.throw_type_error, |record| {
                record.throw_type_error
            })
    }

    /// The realm of the frame below the running one: the caller of the running function.
    pub(crate) fn caller_frame_realm(&self) -> u16 {
        match self
            .frames
            .len()
            .checked_sub(2)
            .and_then(|at| self.frames.get(at))
        {
            Some(frame) => self.code_realm(frame.code),
            None => self.realm_id,
        }
    }

    fn realm_record(&self, id: u16) -> Option<&Realm> {
        if id == self.realm_id {
            return Some(&self.realm);
        }
        self.realms
            .get(usize::from(id))?
            .as_ref()
            .map(|inactive| &inactive.realm)
    }

    /// GetFunctionRealm: the realm of a function, of a bound function's target or of a proxy's
    /// target. A revoked proxy throws a TypeError, and any other object is of the current realm.
    pub(crate) fn function_realm(&mut self, value: Value) -> VmResult<u16> {
        let mut current = value.as_object();
        while let Some(object) = current {
            match self.heap.object(object)?.kind {
                Kind::Closure { code, .. } => {
                    return Ok(self
                        .codes
                        .get(code as usize)
                        .map_or(self.realm_id, |code| code.realm));
                }
                Kind::Native(_, realm) | Kind::Wrapped { realm, .. } => return Ok(realm),
                Kind::Bound { data } => {
                    current = self.array_entry(ObjRef(data), 0)?.as_object();
                }
                Kind::Proxy { target, handler } => {
                    if handler == NO_OBJECT {
                        return Err(self.throw_error(
                            ErrorKind::Type,
                            "Cannot perform operation on a revoked proxy",
                        ));
                    }
                    current = Some(ObjRef(target));
                }
                _ => break,
            }
        }
        Ok(self.realm_id)
    }

    /// The fallback prototype of GetPrototypeFromConstructor: the intrinsic of `constructor`'s
    /// realm that corresponds to `intrinsic` of the current realm.
    pub(crate) fn intrinsic_in_realm_of(
        &mut self,
        constructor: Value,
        intrinsic: ObjRef,
    ) -> VmResult<ObjRef> {
        let realm = self.function_realm(constructor)?;
        Ok(self.translate_intrinsic(intrinsic, self.realm_id, realm))
    }

    /// The intrinsic of realm `to` that corresponds to `intrinsic` of realm `from`, or
    /// `intrinsic` itself when it is not one of `from`'s.
    pub(crate) fn translate_intrinsic(&self, intrinsic: ObjRef, from: u16, to: u16) -> ObjRef {
        if from == to {
            return intrinsic;
        }
        let (Some(&(mut from)), Some(&(mut to))) = (self.realm_record(from), self.realm_record(to))
        else {
            return intrinsic;
        };
        let position = from
            .handles_mut()
            .iter()
            .position(|handle| **handle == intrinsic);
        position
            .and_then(|index| to.handles_mut().get(index).map(|handle| **handle))
            .unwrap_or(intrinsic)
    }

    /// CreateRealm with SetDefaultGlobalBindings: a new realm, which stays inactive. The
    /// collector frees it once nothing alive belongs to it.
    pub(crate) fn create_realm(&mut self) -> VmResult<u16> {
        // `u16::MAX` is reserved for module map entries every realm shares.
        let id = match self.free_realms.last() {
            Some(&id) => id,
            None => u16::try_from(self.realms.len())
                .ok()
                .filter(|&id| id != crate::module::ANY_REALM)
                .ok_or(Exn::OUT_OF_MEMORY)?,
        };
        self.realms.try_reserve(1).map_err(|_| Exn::OUT_OF_MEMORY)?;
        // The collector allocates nothing when it frees realms.
        let room = self.realms.len() + 1 - self.free_realms.len();
        self.free_realms
            .try_reserve(room)
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        let mut realm = crate::builtins::create_realm(&mut self.heap, id)?;
        // An agent has one job queue, whichever realm queues a job.
        realm.job_queue = self.realm.job_queue;
        let entry = Some(InactiveRealm {
            realm,
            global_names: GlobalNames::default(),
        });
        match self.realms.get_mut(usize::from(id)) {
            Some(slot) => {
                *slot = entry;
                self.free_realms.pop();
            }
            None => self.realms.push(entry),
        }
        Ok(id)
    }

    /// Defines the global `name` of the current realm as `kind`, and of every realm the host
    /// creates later.
    pub(crate) fn define_host_global(&mut self, name: &str, kind: HostGlobal) -> VmResult<()> {
        self.host_globals
            .try_reserve(1)
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        self.install_host_global(name, kind)?;
        self.host_globals.push((Rc::from(name), kind));
        Ok(())
    }

    /// Defines the global `name` as `kind`. When any property it needs is refused, it throws a
    /// TypeError before it changes the realm.
    fn install_host_global(&mut self, name: &str, kind: HostGlobal) -> VmResult<()> {
        self.check_host_property(self.realm.global, name)?;
        #[cfg(feature = "temporal")]
        if kind == HostGlobal::Temporal && !self.realm.temporal_defined {
            self.check_host_property(self.realm.date_proto, TO_TEMPORAL_INSTANT)?;
        }
        let value = match kind {
            HostGlobal::ScriptEvaluator => {
                self.bound_native(Native::HostEvalScript, Value::UNDEFINED, &[])?
            }
            HostGlobal::AbstractModuleSource => {
                Value::object(self.realm.abstract_module_source_ctor)
            }
            HostGlobal::RealmCreator => {
                self.bound_native(Native::HostCreateRealm, Value::UNDEFINED, &[])?
            }
            HostGlobal::HtmlDda => {
                let object = self.heap.alloc_object(
                    Value::object(self.realm.object_proto),
                    Kind::Native(Native::HostHtmlDda as u16, self.realm_id),
                )?;
                self.heap.object_mut(object)?.set_html_dda();
                self.html_dda_exists = true;
                Value::object(object)
            }
            #[cfg(feature = "temporal")]
            HostGlobal::Temporal => {
                // Most realms never use these objects, so they are made only when asked for.
                if !self.realm.temporal_defined {
                    let (namespace, protos) = crate::builtins::temporal_namespace(self)?;
                    let method = crate::builtins::date_to_temporal_instant(self)?;
                    let proto = self.realm.date_proto;
                    self.define_host_property(
                        proto,
                        TO_TEMPORAL_INSTANT,
                        Value::object(method),
                        false,
                    )?;
                    self.realm.temporal = namespace;
                    self.realm.temporal_protos = protos;
                    self.realm.temporal_defined = true;
                    self.realm.handles_end = self.heap.objects_end();
                }
                Value::object(self.realm.temporal)
            }
            #[cfg(feature = "intl")]
            HostGlobal::Intl => {
                // A realm has one Intl object, whatever names it.
                if !self.realm.intl_defined {
                    let (namespace, protos) = crate::builtins::intl_namespace(self)?;
                    self.realm.intl_fallback = crate::intl::fallback_holder(&mut self.heap)?;
                    self.realm.intl = namespace;
                    self.realm.intl_protos = protos;
                    self.realm.intl_defined = true;
                    self.realm.handles_end = self.heap.objects_end();
                }
                Value::object(self.realm.intl)
            }
        };
        self.define_host_property(self.realm.global, name, value, false)
    }

    /// Throws a TypeError when [`Self::define_host_property`] would be refused: the object has a
    /// property `name` that is not configurable, or has none and takes no new ones.
    fn check_host_property(&mut self, object: ObjRef, name: &str) -> VmResult<()> {
        let key = self.heap.intern_str(name)?;
        let record = *self.heap.object(object)?;
        let refused = match self.heap.own_property(&record, key) {
            Some((_, attributes)) => attributes & crate::heap::ATTR_CONFIGURABLE == 0,
            None => record.non_extensible(),
        };
        if refused {
            let message = format!("Cannot define the host property {name}");
            return Err(self.throw_error(ErrorKind::Type, &message));
        }
        Ok(())
    }

    /// Defines a writable and configurable property, or defines it again.
    pub(crate) fn define_host_property(
        &mut self,
        object: ObjRef,
        name: &str,
        value: Value,
        enumerable: bool,
    ) -> VmResult<()> {
        let key = self.heap.intern_str(name)?;
        let descriptor = PropertyDescriptor {
            value: Some(value),
            writable: Some(true),
            enumerable: Some(enumerable),
            configurable: Some(true),
            ..PropertyDescriptor::default()
        };
        if !self.define_property(object, Key::Atom(key), descriptor)? {
            let message = format!("Cannot define the host property {name}");
            return Err(self.throw_error(ErrorKind::Type, &message));
        }
        Ok(())
    }

    /// The host's realm creator: a new realm with the host's globals, in which the host's setup
    /// script runs. Returns the script's completion value, or the new global object when the
    /// host gave no script.
    pub(crate) fn host_create_realm(&mut self) -> VmResult<Value> {
        let id = self.create_realm()?;
        self.in_realm(id, Self::set_up_host_realm)
    }

    fn set_up_host_realm(&mut self) -> VmResult<Value> {
        for index in 0..self.host_globals.len() {
            let (name, kind) = self.host_globals[index].clone();
            self.install_host_global(&name, kind)?;
        }
        match self.realm_setup_script.clone() {
            Some(script) => crate::eval_script(self, &JsStr::from_str_lossless(&script)),
            None => Ok(Value::object(self.realm.global)),
        }
    }
}
