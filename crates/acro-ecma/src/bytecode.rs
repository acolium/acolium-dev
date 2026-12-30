//! Accumulator/register bytecode.
//!
//! Binary operators compute `acc = reg <op> acc`. Call argument windows hold `this` followed by
//! the arguments, so the callee frame starts at the window without copying.

use core::cell::Cell;

use crate::heap::Atom;
use crate::value::Value;
use crate::vm::Ic;

pub type Reg = u16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Compare {
    Lt,
    Gt,
    Le,
    Ge,
    StrictEq,
    StrictNe,
}

impl Compare {
    /// Whether the comparison of two numbers holds.
    #[inline(always)]
    pub(crate) fn holds(self, left: f64, right: f64) -> bool {
        match self {
            Self::Lt => left < right,
            Self::Gt => left > right,
            Self::Le => left <= right,
            Self::Ge => left >= right,
            Self::StrictEq => left == right,
            Self::StrictNe => left != right,
        }
    }
}

/// The arithmetic operators eligible for a register-load arithmetic superinstruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Arith {
    Add,
    Sub,
    Mul,
    Div,
}

/// An operator of [`Instr::LdarArithSmi`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SmiArith {
    Add,
    Sub,
    Mul,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Instr {
    LdaUndefined,
    LdaNull,
    LdaTrue,
    LdaFalse,
    LdaHole,
    LdaConst(u16),
    /// `LdaConst` of a constant past index `u16::MAX`, which only a function with more than
    /// 65536 distinct literals has.
    LdaConstWide(u32),
    /// Makes a RegExp object from the pattern and flags constants.
    NewRegExp {
        pattern: u16,
        flags: u16,
    },
    LdaSmi(i32),
    Ldar(Reg),
    Star(Reg),
    /// Fused load/store: the following Star remains a valid direct jump target.
    LdarStar {
        src: Reg,
        dst: Reg,
    },
    /// Executes `acc = left <op> register(src)` and skips the following ordinary opcode.
    /// The following opcode remains executable when it is a direct branch target.
    LdarArith {
        src: Reg,
        left: Reg,
        op: Arith,
    },
    LdaSmiStar {
        value: i16,
        dst: Reg,
    },
    /// A constant load followed by a register store, with the second PC preserved.
    LdaConstStar {
        index: u16,
        dst: Reg,
    },
    LdaUndefinedStar(Reg),
    LdaEnv {
        depth: u16,
        slot: u16,
    },
    StaEnv {
        depth: u16,
        slot: u16,
    },
    ThrowIfHole(u16),
    /// The template object of the tagged template site with this index in the code's templates.
    TemplateObject(u16),
    /// Throws unless the accumulator is the hole, which `super(...)` requires of `this`.
    ThrowIfInitialized,
    ThrowConstAssign(u16),
    /// Throws a ReferenceError for the name at this index, when a strict write finds that the name
    /// it read no longer exists.
    ThrowUnresolved(u16),
    /// Whether the global name at this index is resolvable now, as a binding of the script scope
    /// or a property of the global object, leaving the answer in the accumulator. A strict
    /// assignment to an undeclared global resolves the name before it evaluates the value.
    HasGlobal(u16),
    /// `LdaGlobal` followed by `Star`, as a call needs its callee in a register.
    LdaGlobalStar {
        name: u16,
        ic: u16,
        dst: u16,
    },
    LdaGlobal {
        name: u16,
        ic: u16,
    },
    TypeofGlobal {
        name: u16,
        ic: u16,
    },
    /// `delete target[key]`: the target is in the register and the key in the accumulator, which
    /// receives the result.
    DeleteKeyed(Reg),
    /// `delete name` for a global name. The result is left in the accumulator.
    DeleteGlobal {
        name: u16,
    },
    /// Turns the object in the accumulator into a `for`-`in` state, which the accumulator receives.
    ForInStart,
    /// Stores the next key of the state in the register into the accumulator. When no key
    /// remains, jumps to `exit`.
    ForInNext {
        state: Reg,
        exit: u32,
    },
    /// Turns the iterable in the accumulator into its iterator record: the iterator goes to
    /// `record` and the accumulator, and its `next` method, read once, to `record + 1`
    /// (ECMA-262 7.4.2).
    GetIterator {
        record: Reg,
    },
    /// One step of a `for`-`of` loop over the record at `iterator`: the next value goes to the
    /// accumulator, or the loop exits once the iterator is done.
    IteratorNext {
        iterator: Reg,
        exit: u32,
    },
    /// The async iterator of the accumulator's iterable, which a `for await` loop steps.
    AsyncIterator,
    /// Checks the accumulator as the result of an async iterator step, as `IteratorNext` checks
    /// a sync one: a done result jumps to `exit`, and any other leaves its value in the
    /// accumulator.
    AsyncIteratorResult {
        exit: u32,
    },
    StaGlobal {
        name: u16,
        ic: u16,
    },
    /// Puts a new `using` record (a DisposeCapability) in the register, for a block, function
    /// body or loop that declares `using` bindings.
    UsingScope(Reg),
    /// AddDisposableResource for the accumulator, the value of a `using` binding, or of an
    /// `await using` one when `is_async`. The accumulator is preserved.
    AddDisposable {
        scope: Reg,
        is_async: bool,
    },
    /// Disposes the `using` record in `scope` until an await is needed, whose operand the
    /// accumulator receives, or jumps to `done` once every resource has been disposed.
    DisposeStep {
        scope: Reg,
        done: u32,
    },
    /// Keeps the accumulator as the error of the disposal of the `using` record in the register.
    DisposeError(Reg),
    /// Ends the disposal of the `using` record in the register, throwing the error it kept.
    DisposeEnd(Reg),
    /// Loads the binding that the import entry with this index of the module whose index is in
    /// the accumulator resolves to, throwing a ReferenceError while it is uninitialized.
    LdaImport(u16),
    /// Loads a script-scope binding (a top-level `let`, `const` or `class` of some script)
    /// from its slot in the realm's script scope, without a dead zone check.
    LdaScript {
        slot: u32,
    },
    /// Stores the accumulator into a script-scope binding's slot.
    StaScript {
        slot: u32,
    },
    Add(Reg),
    Sub(Reg),
    Mul(Reg),
    Div(Reg),
    Mod(Reg),
    Exp(Reg),
    Shl(Reg),
    Shr(Reg),
    UShr(Reg),
    BitAnd(Reg),
    BitOr(Reg),
    BitXor(Reg),
    Lt(Reg),
    Gt(Reg),
    Le(Reg),
    Ge(Reg),
    Eq(Reg),
    Ne(Reg),
    StrictEq(Reg),
    StrictNe(Reg),
    In(Reg),
    InstanceOf(Reg),
    Neg,
    ToNumber,
    /// ToNumeric: a BigInt stays a BigInt, which the update expressions need.
    ToNumeric,
    /// The BigInt of a literal. The constant holds a string of its limbs or digits until this first
    /// runs, and then the value.
    BigIntLiteral(u32),
    Not,
    BitNot,
    TypeOf,
    Inc,
    Dec,
    Jump(u32),
    /// Jumps to the case that is strictly equal to the accumulator in this table of the code, or
    /// goes on if there is none.
    Switch(u32),
    JumpIfTrue(u32),
    JumpIfFalse(u32),
    JumpIfNotNullish(u32),
    JumpIfNotUndefined(u32),
    /// Jumps to `target` unless the generator was resumed by `return()`, which clears the flag.
    /// The check follows each `yield`, so a `return()` runs the finally blocks around it.
    JumpUnlessReturning(u32),
    /// Jumps to `target` unless `reg <op> acc`; the accumulator is left unspecified. Used for
    /// branch conditions, where the comparison result itself is never observed.
    JumpUnlessCompare {
        op: Compare,
        reg: Reg,
        target: u32,
    },
    /// Jumps to `target` unless `acc <op> value`; the accumulator is left unspecified.
    JumpUnlessCompareSmi {
        op: Compare,
        value: i16,
        target: u32,
    },
    /// `acc = acc <op> value`: an operator with a small whole number on its right, which needs
    /// neither a register for the left operand nor a load for the right one.
    AddSmi(i32),
    SubSmi(i32),
    MulSmi(i32),
    ModSmi(i32),
    BitAndSmi(i32),
    BitOrSmi(i32),
    ShlSmi(i32),
    ShrSmi(i32),
    UShrSmi(i32),
    /// `acc = register(src) <op> value`: a load and the `AddSmi`, `SubSmi` or `MulSmi` after it,
    /// which stays in place as a jump target.
    LdarArithSmi {
        src: Reg,
        value: i16,
        op: SmiArith,
    },
    /// `IncReg` and the `Loop` that follows it, which stays in place as a jump target.
    IncRegLoop {
        reg: Reg,
        target: u32,
    },
    /// Increments or decrements a numeric local in place (`i++` whose old value is unused).
    IncReg(Reg),
    DecReg(Reg),
    /// Backward jump; the interpreter's budget, interrupt and collection safepoint.
    Loop(u32),
    /// An empty object with room for this many properties.
    CreateObject(u16),
    /// Puts a new object without a prototype in the accumulator: the object that holds the
    /// `var`s which direct evals add to a function's variable environment.
    CreateVarObject,
    /// Declares the name at `name` on the eval `var` object in the register, as undefined,
    /// unless it has the name already (ECMA-262 19.2.1.3 step 18.b).
    DeclareEvalVar {
        object: Reg,
        name: u16,
    },
    CreateArray {
        start: Reg,
        count: u16,
    },
    GetNamed {
        obj: Reg,
        name: u16,
        ic: u16,
    },
    SetNamed {
        obj: Reg,
        name: u16,
        ic: u16,
    },
    GetKeyed(Reg),
    /// Converts the accumulator to a property key once, after the nullish check on the base register,
    /// so that a compound assignment reads and writes with the same key.
    ToKey(Reg),
    SetKeyed {
        obj: Reg,
        key: Reg,
    },
    Call {
        callee: Reg,
        args: Reg,
        argc: u16,
    },
    /// A direct `eval(...)` call in strict code: `CallUndefined`, except that a callee that is
    /// %eval% runs its argument as strict eval code.
    CallEval {
        callee: Reg,
        args: Reg,
        argc: u16,
    },
    /// `Call` whose `this` is `undefined`; the interpreter writes it into the window.
    CallUndefined {
        callee: Reg,
        args: Reg,
        argc: u16,
    },
    New {
        callee: Reg,
        args: Reg,
        argc: u16,
    },
    /// `Call` in tail position, always followed by `Return`: when the callee is an ordinary
    /// closure and the running frame is a plain call, the callee's frame replaces the running
    /// one (ECMA-262 15.10.3 PrepareForTailCall). Otherwise it is a `Call`.
    TailCall {
        callee: Reg,
        args: Reg,
        argc: u16,
    },
    /// `CallEval` in tail position: a callee other than %eval% is tail-called as `TailCall` does.
    TailCallEval {
        callee: Reg,
        args: Reg,
        argc: u16,
    },
    /// `CallUndefined` in tail position, as `TailCall` is for `Call`.
    TailCallUndefined {
        callee: Reg,
        args: Reg,
        argc: u16,
    },
    Closure(u16),
    Return,
    Throw,
    /// Creates the generator for this call, which the call returns, and stops here. The body
    /// runs only when the generator is resumed.
    GeneratorStart,
    /// The `GeneratorStart` of an async generator, whose requests queue until the body can run.
    AsyncGeneratorStart,
    /// Suspends the generator with the accumulator as the yielded value.
    Yield,
    /// Suspends a sync generator in `yield*` with the accumulator, the inner iterator's result
    /// object, as the generator's own result (ECMA-262 14.4.14, GeneratorYield(innerResult)).
    YieldRaw,
    /// Converts the accumulator to a string, as a template substitution does. A number stays, for
    /// [`Instr::JoinTemplate`] to write.
    ToStringValue,
    /// Joins the `count` strings and numbers from `parts` on.
    JoinTemplate {
        parts: Reg,
        count: u16,
    },
    /// Converts the accumulator to a property key: a symbol stays, and anything else becomes a
    /// string. A computed class field's key is converted once, when the class is defined.
    ToPropertyKey,
    /// `__proto__: value` in an object literal: sets the prototype of the literal in `obj` to
    /// the accumulator when it is an object or null, with [[SetPrototypeOf]] rather than the
    /// inherited accessor (ECMA-262 13.2.5.5).
    SetLiteralPrototype {
        obj: Reg,
    },
    /// SetFunctionName (ECMA-262 10.2.9) for a function defined under a computed key: names the
    /// accumulator's function after the property key in `key`, a symbol as `[description]`,
    /// with `get ` or `set ` before it for an accessor (`prefix` 1 or 2). The accumulator is kept.
    SetFunctionName {
        key: Reg,
        prefix: u8,
    },
    /// Closes the iterator in the register after a destructuring pattern ends before the iterator
    /// is done: calls its `return` method, if it has one, and requires an object result.
    IteratorClose {
        iterator: Reg,
    },
    /// Closes the iterator in the register for a throw completion: a `return` method that throws
    /// is ignored, so the exception that began the close propagates.
    IteratorCloseQuietly {
        iterator: Reg,
    },
    /// The `return` method of the async iterator in the register, called for an async close: its
    /// result goes to the accumulator, to be awaited. An iterator without the method jumps to `skip`.
    AsyncIteratorReturn {
        iterator: Reg,
        skip: u32,
    },
    /// Requires the accumulator to be an object, as the awaited result of a `return` call must be.
    IteratorResultCheck,
    /// One step of an array pattern: the next value of the iterator record at `iterator`, or
    /// undefined once it is done. `done` records that the iterator has finished.
    ArrayPatternStep {
        iterator: Reg,
        done: Reg,
    },
    /// The rest of an array pattern: the values the iterator has left, collected into an array.
    ArrayPatternRest {
        iterator: Reg,
        done: Reg,
    },
    /// Throws a TypeError when the accumulator is undefined or null, which an object pattern cannot read.
    CheckObjectCoercible,
    /// Appends the accumulator to the array in the register.
    ArrayAppend {
        array: Reg,
    },
    /// Appends every value of the iterable in the accumulator to the array in the register.
    ArraySpread {
        array: Reg,
    },
    /// Calls the callee with `this` from the register and the arguments held by the array.
    CallArray {
        callee: Reg,
        this: Reg,
        array: Reg,
    },
    /// `import(specifier, options)` from the module whose index is in the accumulator, or from a
    /// script when it is undefined. `phase` is 1 for `import.source` and 2 for `import.defer`.
    ImportCall {
        specifier: Reg,
        options: Reg,
        phase: u8,
    },
    /// `CallArray` for `eval(...)` with spread arguments: a direct eval when the callee is
    /// %eval%.
    CallEvalArray {
        callee: Reg,
        this: Reg,
        array: Reg,
    },
    /// Constructs the callee with the arguments held by the array.
    NewArray {
        callee: Reg,
        array: Reg,
    },
    /// GetSuperConstructor: replaces the active function in the accumulator with its prototype,
    /// which `super(...)` reads before it evaluates the arguments.
    SuperConstructor,
    /// `super(...args)`: constructs `callee`, the parent that `SuperConstructor` read. The window
    /// holds `new.target` in its first slot and the arguments after it.
    SuperNew {
        callee: Reg,
        args: Reg,
        argc: u16,
    },
    /// `super(...array)`: the same, with the arguments held by the array.
    SuperNewArray {
        callee: Reg,
        new_target: Reg,
        array: Reg,
    },
    /// `super[key]`: reads `key` from the prototype of the home object, with `this` as receiver.
    GetSuper {
        home: Reg,
        key: Reg,
        this: Reg,
    },
    /// GetSuperBase: reads the prototype of the home object, which a store to a super property
    /// does before its value is evaluated. The accumulator is unchanged.
    SuperBase {
        home: Reg,
        proto: Reg,
    },
    /// Stores the accumulator as the property `key` of `proto`, which `SuperBase` read, with
    /// `this` as the receiver. A refused store is a TypeError in strict code. The accumulator is
    /// unchanged.
    SetSuper {
        proto: Reg,
        key: Reg,
        this: Reg,
    },
    /// Throws the ReferenceError that `delete super.name` raises, since a super reference is never
    /// deletable.
    ThrowSuperReference,
    /// Throws the ReferenceError of assigning to a call, after the call (Annex B).
    ThrowCallAssignment,
    /// Makes `home` the home object of the method `func`.
    SetHome {
        func: Reg,
        home: Reg,
    },
    /// Links a derived class: the constructor inherits from `parent`, and the prototype from the
    /// parent's prototype.
    SetupDerived {
        constructor: Reg,
        prototype: Reg,
        parent: Reg,
    },
    /// Ends a derived constructor: an object result is returned as it is, undefined returns the
    /// accumulator (the `this` binding), and anything else is an error.
    CheckDerivedReturn {
        value: Reg,
    },
    /// Runs an async body until its first `await`, and returns the body's promise.
    AsyncStart,
    /// Suspends an async body until the accumulator's promise settles.
    Await,
    /// Defines the accumulator function as a getter or setter of the key in `key`, on `obj`.
    /// Class accessors are not enumerable, and object literal accessors are.
    DefineAccessor {
        obj: Reg,
        key: Reg,
        setter: bool,
        enumerable: bool,
    },
    /// Defines the accumulator function as a non-enumerable method of the key in `key`, on `obj`.
    DefineMethod {
        obj: Reg,
        key: Reg,
    },
    /// As `DefineMethod` for the name `name`, which is not an array index.
    DefineNamedMethod {
        obj: Reg,
        name: u16,
    },
    /// Defines the accumulator as an own enumerable data property of the key in `key`, on `obj`,
    /// whatever an inherited property of that key is: an object literal's property.
    DefineField {
        obj: Reg,
        key: Reg,
    },
    /// As `DefineField` for the name `name`, which is not an array index.
    DefineNamed {
        obj: Reg,
        name: u16,
        ic: u16,
    },
    PushEnv(u16),
    PopEnv,
    CloneEnv,
    GetEnv(Reg),
    /// Loads the running function, for a named function expression's own binding.
    LdaCallee,
    /// Copies the own enumerable properties of the accumulator onto the object in `target`, as an
    /// object literal's spread does.
    CopyDataProperties {
        target: Reg,
    },
    /// The object rest of an object pattern: a new object of the own enumerable properties of
    /// `source` whose keys are not in the array `excluded`.
    ObjectRest {
        source: Reg,
        excluded: Reg,
    },
    /// Converts the accumulator to an object, as a `with` statement's object is.
    ToObject,
    /// Makes a new private name, which the accumulator receives.
    NewPrivateName,
    /// Reads the private member keyed by the register `key` of the object in `obj`. It fails when
    /// the object has no such member.
    GetPrivate {
        obj: Reg,
        key: Reg,
    },
    /// Writes the accumulator to the private member keyed by `key` of `obj`, which must exist.
    SetPrivate {
        obj: Reg,
        key: Reg,
    },
    /// Defines the accumulator as the private member keyed by `key` of `obj`, which must be new.
    DefinePrivate {
        obj: Reg,
        key: Reg,
    },
    /// Defines the accumulator as the private method keyed by `key` of `obj`. A method is not
    /// writable.
    DefinePrivateMethod {
        obj: Reg,
        key: Reg,
    },
    /// Adds the accumulator as the getter or the setter of the private accessor keyed by `key`
    /// of `obj`, keeping the other half when it is already present.
    DefinePrivateAccessor {
        obj: Reg,
        key: Reg,
        setter: bool,
    },
    /// Whether the accumulator object has the private member keyed by `key`.
    PrivateIn {
        key: Reg,
    },
    /// Runs the class initializer in the accumulator with `this` from the register. An undefined
    /// initializer, for a class without fields, does nothing.
    RunInitializer {
        this: Reg,
    },
    /// Whether the object in the register provides the name at `name` to a lookup inside a
    /// `with` statement, leaving the answer in the accumulator.
    WithHas {
        object: Reg,
        name: u16,
    },
    /// Reads the name at `name` from the `with` object in the register that `WithHas` found it
    /// on. The object is asked again whether it has the name, since an `@@unscopables` getter
    /// may have removed it: then strict code throws a ReferenceError, and sloppy code reads
    /// undefined (ECMA-262 9.1.1.2.6 GetBindingValue).
    WithGet {
        object: Reg,
        name: u16,
    },
    /// Starts a `yield*` over the value in the accumulator. The four registers from `state` hold
    /// the iterator, its `next` method, the kind of the next call (0 next, 1 throw, 2 return) and
    /// the value to pass it. `is_async` takes the async iterator of an async generator.
    DelegateStart {
        state: Reg,
        is_async: bool,
    },
    /// Makes the call that the kind in `state + 2` names, with the value in `state + 3`. The
    /// result goes to the accumulator. A return with no `return` method leaves its value there,
    /// and kind 3, which the check turns into a return.
    DelegateCall {
        state: Reg,
    },
    /// Reads the result of a delegated call in the accumulator. Its value goes to `state + 3`,
    /// and when it is done the kind at `state + 2` becomes a return (4) or stays a normal
    /// completion, and the jump goes to `done`.
    /// With `raw` (a sync generator's `yield*`), a result that is not done is kept whole in
    /// `state + 3` and its `value` is not read, since the generator yields it as it is.
    DelegateCheck {
        state: Reg,
        done: u32,
        raw: bool,
    },
    /// Maps the argument at `index` of the arguments object in the register to the parameter in
    /// `slot` of the current environment.
    MapArgument {
        arguments: Reg,
        index: u16,
        slot: u16,
    },
    /// Loads the engine-internal function `ast::Intrinsic::ALL[index]`, which only the code of a
    /// decorated class calls.
    LdaIntrinsic(u8),
}

const _: () = assert!(core::mem::size_of::<Instr>() == 8);

/// Where an exception from the instructions `start..end` goes. An inner handler comes before the
/// ones around it.
///
/// Code that closes the loops which a jump leaves stands where the jump does, but its errors belong
/// outside the closed loop. An entry with the target [`Handler::CLOSE`] marks such code: the
/// handlers after it that are nested deeper than the loop do not apply.
#[derive(Clone, Copy, Debug)]
pub struct Handler {
    pub start: u32,
    pub end: u32,
    pub target: u32,
    /// Register holding the environment to restore before the catch block runs.
    pub env_reg: Reg,
    /// How many loops and other targets of jumps are around the handler, or around a closed loop.
    pub depth: u16,
}

const _: () = assert!(core::mem::size_of::<Handler>() == 16);

impl Handler {
    pub const CLOSE: u32 = u32::MAX;

    /// The handler for an exception from the instruction `at`.
    pub fn find(handlers: &[Self], at: u32) -> Option<Self> {
        let mut deepest = u16::MAX;
        for handler in handlers {
            if handler.start <= at && at < handler.end && handler.depth <= deepest {
                if handler.target != Self::CLOSE {
                    return Some(*handler);
                }
                deepest = handler.depth;
            }
        }
        None
    }
}

#[derive(Debug)]
pub enum Constant {
    Number(f64),
    BigInt(crate::value::SmallBigInt),
    String(crate::string::JsStr),
}

/// The strings of one tagged template site. `id` is unique to the site, so the template object it
/// yields is created once for every evaluation of the site.
#[derive(Clone, Debug)]
pub struct TemplateSite {
    pub id: u32,
    pub cooked: Vec<Option<std::rc::Rc<[u16]>>>,
    pub raw: Vec<std::rc::Rc<[u16]>>,
}

/// Fuses pure load/store pairs without shifting any PC, branch target or handler range.
/// The second Star stays in the stream and is skipped only on entry through the fused first opcode.
pub(crate) fn fuse_load_store(instrs: &mut [Instr]) {
    for pc in 0..instrs.len().saturating_sub(1) {
        if let Instr::Ldar(src) = instrs[pc] {
            let arithmetic = match instrs[pc + 1] {
                Instr::Add(left) => Some((left, Arith::Add)),
                Instr::Sub(left) => Some((left, Arith::Sub)),
                Instr::Mul(left) => Some((left, Arith::Mul)),
                Instr::Div(left) => Some((left, Arith::Div)),
                _ => None,
            };
            let with_constant = match instrs[pc + 1] {
                Instr::AddSmi(value) => Some((value, SmiArith::Add)),
                Instr::SubSmi(value) => Some((value, SmiArith::Sub)),
                Instr::MulSmi(value) => Some((value, SmiArith::Mul)),
                _ => None,
            };
            if let Some((value, op)) = with_constant {
                if let Ok(value) = i16::try_from(value) {
                    instrs[pc] = Instr::LdarArithSmi { src, value, op };
                    continue;
                }
            }
            if let Some((left, op)) = arithmetic {
                instrs[pc] = Instr::LdarArith { src, left, op };
                continue;
            }
        }
        if let (Instr::IncReg(reg), Instr::Loop(target)) = (instrs[pc], instrs[pc + 1]) {
            instrs[pc] = Instr::IncRegLoop { reg, target };
        }
        if let Instr::Star(dst) = instrs[pc + 1] {
            instrs[pc] = match instrs[pc] {
                Instr::Ldar(src) => Instr::LdarStar { src, dst },
                Instr::LdaSmi(value) => match i16::try_from(value) {
                    Ok(value) => Instr::LdaSmiStar { value, dst },
                    Err(_) => Instr::LdaSmi(value),
                },
                Instr::LdaUndefined => Instr::LdaUndefinedStar(dst),
                Instr::LdaConst(index) => Instr::LdaConstStar { index, dst },
                Instr::LdaGlobal { name, ic } => Instr::LdaGlobalStar { name, ic, dst },
                other => other,
            };
        }
    }
}

/// Cached call-frame setup category, computed once when the Code is installed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum FrameEntry {
    /// Frame must materialize implicit bindings or run complex setup.
    General,
    /// Strict or arrow function, or one that does not read `this`: the receiver is not converted.
    Plain,
    /// Sloppy function: object receivers pass through and nullish ones
    /// are replaced with the global object.
    Sloppy,
}

/// Compiled function, owned by the runtime for its lifetime. Its heap constants live in the
/// VM's constant table, where the collector can rewrite them while the code is running.
pub struct Code {
    /// Counts up with each code of a runtime, so that code made after some moment can be told.
    pub serial: u32,
    /// Immutable after compilation: dynamic arithmetic guards live in the dispatcher.
    pub instrs: Box<[Instr]>,
    pub names: Box<[Atom]>,
    /// The collector updates the constants, and the interpreter the inline caches.
    pub constants: Box<[Cell<Value>]>,
    pub ics: Box<[Cell<Ic>]>,
    /// Runtime code indices of nested functions, addressed by `Closure`.
    pub children: Box<[u32]>,
    pub handlers: Box<[Handler]>,
    pub frame_size: u16,
    pub param_count: u16,
    /// Cached frame-entry mode independent of a closure object's shared shape.
    pub frame_entry: FrameEntry,
    pub arguments_reg: Option<u16>,
    pub rest_reg: Option<u16>,
    /// The registers that the frame fills with the implicit `%home` and `%new.target`.
    pub home_reg: Option<u16>,
    pub new_target_reg: Option<u16>,
    pub templates: Box<[TemplateSite]>,
    pub is_arrow: bool,
    /// A method, getter or setter, which is not a constructor.
    pub is_method: bool,
    pub is_generator: bool,
    pub is_async: bool,
    /// Code under a "use strict" directive, in its own body or an enclosing one.
    pub is_strict: bool,
    /// The arguments object is unmapped: strict code, or a parameter list that is not simple.
    /// Its `callee` then throws (ECMA-262 10.4.4.6).
    pub unmapped_arguments: bool,
    /// The constructor of a class, which only `new` may call.
    pub is_class_constructor: bool,
    /// The constructor of a class with a heritage, whose `this` is bound by `super(...)`.
    pub is_derived: bool,
    /// This function, or a nested function created by it, reads a binding in an
    /// enclosing function. Only these closures need to retain their creator's
    /// environment; other closures must not pin unrelated sibling captures.
    pub needs_parent_env: bool,
    /// The function's `length`: its parameters before the first default value.
    pub length: u16,
    /// The function's `name`, which is empty for an anonymous function.
    pub name: std::rc::Rc<[u16]>,
    /// What only some functions have.
    pub extra: Option<Box<CodeExtra>>,
    /// The realm the code was compiled in, which its functions belong to and run in.
    pub realm: u16,
    /// The function's source text, which `Function.prototype.toString` returns.
    pub source: Option<FunctionSource>,
    /// The name of the script or module, and where the instructions are in it.
    pub file: std::rc::Rc<str>,
    pub positions: crate::positions::Positions,
}

/// The tables of code that few functions need.
#[derive(Clone, Default)]
pub struct CodeExtra {
    /// The scope of each direct eval call, by the pc of its `CallEval`, sorted by pc.
    pub eval_scopes: Box<[(u32, std::rc::Rc<crate::compiler::EvalScope>)]>,
    /// The pc ranges of strict code in a function that is not strict itself: its class
    /// definitions, whose heritage and computed keys run in the function's own frame.
    pub strict_ranges: Box<[(u32, u32)]>,
    /// The tables of the `Switch` instructions.
    pub switches: Box<[crate::switch_table::SwitchTable]>,
}

impl CodeExtra {
    /// The bytes that count towards the heap limit.
    #[must_use]
    pub fn bytes(&self) -> usize {
        let tables = self.switches.iter().map(|table| table.bytes());
        core::mem::size_of::<Self>() + tables.sum::<usize>()
    }
}

impl Code {
    /// Whether the instruction before `pc`, the one being executed, is strict code.
    #[must_use]
    #[inline]
    pub fn is_strict_at(&self, pc: usize) -> bool {
        self.is_strict
            || self.extra.as_ref().is_some_and(|extra| {
                extra
                    .strict_ranges
                    .iter()
                    .any(|&(start, end)| (start as usize) < pc && pc <= end as usize)
            })
    }
}

/// A function's source text: a range of the source it was compiled from, which every function
/// of that source shares.
#[derive(Clone, Debug)]
pub struct FunctionSource {
    pub text: std::rc::Rc<str>,
    pub start: u32,
    pub end: u32,
}

impl FunctionSource {
    /// The function's text, or `None` when the range does not fall on character boundaries of
    /// the source, which a well-formed span always does.
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        self.text.get(self.start as usize..self.end as usize)
    }
}

/// The global environment bindings that a script or eval code declares.
#[derive(Default)]
pub struct GlobalDeclarations {
    /// Function names first, then the other `var` names.
    pub globals: Vec<Atom>,
    /// How many of `globals` are function names.
    pub functions: usize,
    /// Script-scope bindings, in the order of the slots that the compiler gave them, each with
    /// whether it is `const`.
    pub lexicals: Vec<(Atom, bool)>,
}

/// Compiler output before constants are materialised in the heap.
/// There is one for each function of a script at the end of a compilation, so it is kept small.
pub struct CodeTemplate {
    pub instrs: Box<[Instr]>,
    pub constants: Box<[Constant]>,
    pub names: Box<[Atom]>,
    /// Indices into the same compilation unit's template list.
    pub children: Box<[usize]>,
    pub handlers: Box<[Handler]>,
    pub frame_size: u16,
    pub param_count: u16,
    /// The register that receives the implicit `arguments` object, when the body uses it.
    pub arguments_reg: Option<u16>,
    pub rest_reg: Option<u16>,
    pub home_reg: Option<u16>,
    pub new_target_reg: Option<u16>,
    pub templates: Box<[TemplateSite]>,
    pub ic_count: u16,
    pub is_arrow: bool,
    /// A method, getter or setter, which is not a constructor.
    pub is_method: bool,
    pub is_generator: bool,
    pub is_async: bool,
    pub is_strict: bool,
    pub unmapped_arguments: bool,
    pub is_class_constructor: bool,
    pub is_derived: bool,
    /// Whether the code needs `this`, which a sloppy function otherwise leaves as it was passed.
    pub reads_this: bool,
    pub needs_parent_env: bool,
    pub length: u16,
    pub name: std::rc::Rc<[u16]>,
    /// What the code of a script or an eval declares, if anything.
    pub declared: Option<Box<GlobalDeclarations>>,
    pub extra: Option<Box<CodeExtra>>,
    /// The byte range of the function's source text, when it has one.
    pub source: Option<(u32, u32)>,
    pub positions: crate::positions::Positions,
}

#[cfg(test)]
mod superinstruction_tests {
    use super::{Arith, Instr, fuse_load_store};

    #[test]
    fn instructions_remain_eight_bytes_after_fusion() {
        assert_eq!(core::mem::size_of::<Instr>(), 8);
    }

    #[test]
    fn fused_instructions_keep_the_second_instruction_and_every_pc() {
        let mut instrs = [
            Instr::Ldar(1),
            Instr::Star(2),
            Instr::Ldar(3),
            Instr::Add(4),
            Instr::Ldar(5),
            Instr::Mul(6),
            Instr::Jump(1),
            Instr::Return,
        ];
        fuse_load_store(&mut instrs);
        assert_eq!(instrs.len(), 8);
        assert_eq!(instrs[0], Instr::LdarStar { src: 1, dst: 2 });
        assert_eq!(instrs[1], Instr::Star(2));
        assert_eq!(
            instrs[2],
            Instr::LdarArith {
                src: 3,
                left: 4,
                op: Arith::Add
            }
        );
        assert_eq!(instrs[3], Instr::Add(4));
        assert_eq!(
            instrs[4],
            Instr::LdarArith {
                src: 5,
                left: 6,
                op: Arith::Mul
            }
        );
        assert_eq!(instrs[5], Instr::Mul(6));
        assert_eq!(instrs[6], Instr::Jump(1));
    }

    #[test]
    fn large_immediates_are_not_truncated_when_fusing() {
        let mut instrs = [
            Instr::LdaSmi(i32::MAX),
            Instr::Star(0),
            Instr::LdaSmi(i16::MAX as i32),
            Instr::Star(1),
            Instr::LdaUndefined,
            Instr::Star(2),
            Instr::LdaConst(11),
            Instr::Star(3),
        ];
        fuse_load_store(&mut instrs);
        assert_eq!(instrs[0], Instr::LdaSmi(i32::MAX));
        assert_eq!(instrs[1], Instr::Star(0));
        assert_eq!(
            instrs[2],
            Instr::LdaSmiStar {
                value: i16::MAX,
                dst: 1
            }
        );
        assert_eq!(instrs[3], Instr::Star(1));
        assert_eq!(instrs[4], Instr::LdaUndefinedStar(2));
        assert_eq!(instrs[5], Instr::Star(2));
        assert_eq!(instrs[6], Instr::LdaConstStar { index: 11, dst: 3 });
        assert_eq!(instrs[7], Instr::Star(3));
    }
}
