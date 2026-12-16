//! Several realms in one runtime: `Runtime::define_realm_creator`, functions that run in their
//! own realm, and GetFunctionRealm.
use acro_ecma::{Completion, Limits, Runtime};

fn runtime() -> Runtime {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .define_script_evaluator("evalScript")
        .expect("defines the evaluator");
    runtime
        .define_realm_creator("createRealm", "var setUp = 1; globalThis")
        .expect("defines the realm creator");
    runtime
}

fn check(runtime: &mut Runtime, source: &str) {
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::Bool(true),
        "{source}"
    );
}

#[test]
fn a_new_realm_has_its_own_globals_and_intrinsics() {
    let mut runtime = runtime();
    check(
        &mut runtime,
        "var other = createRealm();
         other !== globalThis && other.Array !== Array
           && other.eval('this') === other && other.setUp === 1
           && typeof setUp === 'undefined'
           && Object.getPrototypeOf(other.Array.prototype) === other.Object.prototype
           && typeof other.createRealm === 'function' && typeof other.evalScript === 'function'
           && other.evalScript('let lexical = 2; lexical') === 2
           && typeof lexical === 'undefined'
           && createRealm().Array !== other.Array && other.createRealm().Array !== other.Array",
    );
}

#[test]
fn functions_run_in_the_realm_that_made_them() {
    let mut runtime = runtime();
    check(
        &mut runtime,
        "var other = createRealm();
         var thrown;
         try { other.Array.prototype.map.call([], 1); } catch (e) { thrown = e; }
         var otherError = thrown instanceof other.TypeError && !(thrown instanceof TypeError);
         var makeArray = other.eval('(function () { return []; })');
         var local = (function () { return []; })();
         otherError && Object.getPrototypeOf(makeArray()) === other.Array.prototype
           && Object.getPrototypeOf(local) === Array.prototype
           && Array.isArray(makeArray()) && other.Array.isArray(local)",
    );
    // A callback of the first realm, called by a built-in of the second, runs in the first.
    check(
        &mut runtime,
        "var other = createRealm();
         var made = other.Array.prototype.map.call([1], function () { return {}; });
         Object.getPrototypeOf(made) === other.Array.prototype
           && Object.getPrototypeOf(made[0]) === Object.prototype",
    );
}

#[test]
fn constructors_fall_back_to_the_intrinsics_of_new_targets_realm() {
    let mut runtime = runtime();
    check(
        &mut runtime,
        "var other = createRealm();
         var C = new other.Function();
         C.prototype = null;
         class B extends function () {} { constructor() { super(); } }
         Object.getPrototypeOf(Reflect.construct(B, [], C)) === other.Object.prototype
           && Object.getPrototypeOf(Reflect.construct(Array, [], C)) === other.Array.prototype
           && Object.getPrototypeOf(Reflect.construct(Error, [], C)) === other.Error.prototype
           && Object.getPrototypeOf(Reflect.construct(Promise, [function () {}], C))
                === other.Promise.prototype
           && Object.getPrototypeOf(Reflect.construct(Map, [], C)) === other.Map.prototype",
    );
    // A generator function's objects and a function's `prototype` belong to its realm.
    check(
        &mut runtime,
        "var other = createRealm();
         var g = other.eval('(0, function* () {})');
         var f = other.eval('(0, function () {})');
         var generatorPrototype = Object.getPrototypeOf(other.eval('(function* () {})').prototype);
         var proto = Object.getPrototypeOf(g.prototype);
         g.prototype = null;
         proto === generatorPrototype
           && Object.getPrototypeOf(g()) === generatorPrototype
           && Object.getPrototypeOf(f.prototype) === other.Object.prototype",
    );
}

#[test]
fn errors_of_the_caller_stay_in_the_callers_realm() {
    let mut runtime = runtime();
    // `new` of a non-constructor throws before the callee runs.
    check(
        &mut runtime,
        "var other = createRealm();
         var thrown;
         try { new other.parseInt(0); } catch (e) { thrown = e; }
         thrown instanceof TypeError",
    );
    // A revoked proxy of another realm still makes GetFunctionRealm throw.
    check(
        &mut runtime,
        "var other = createRealm();
         var revocable = other.Proxy.revocable(function () {}, {});
         revocable.revoke();
         var thrown;
         try { Reflect.construct(Array, [], revocable.proxy); } catch (e) { thrown = e; }
         thrown instanceof TypeError",
    );
}

#[test]
fn another_realms_eval_is_an_indirect_eval() {
    let mut runtime = runtime();
    check(
        &mut runtime,
        "var x = 'outside';
         var result = (function () {
           var eval = createRealm().eval;
           eval('var x = \"inside\";');
           return x;
         })();
         result === 'outside'",
    );
}

#[test]
fn jobs_of_every_realm_share_the_agents_queue() {
    let mut runtime = runtime();
    runtime
        .eval(
            "var other = createRealm();
             var log = [];
             other.Promise.resolve(1).then(function (v) { log.push(v); });
             Promise.resolve(2).then(function (v) { log.push(v); });
             other.eval('Promise.resolve(3)').then(function (v) { log.push(v); });",
        )
        .expect("queues jobs");
    check(&mut runtime, "log.join() === '1,2,3'");
}

#[test]
fn realms_survive_collection() {
    let mut runtime = runtime();
    runtime
        .eval(
            "var first = createRealm();
             var second = createRealm();
             var keep = first.eval('[{ tag: 1 }]');
             for (var i = 0; i < 2000; i++) { second.eval('[' + i + ']'); }",
        )
        .expect("allocates");
    runtime.collect_garbage();
    check(
        &mut runtime,
        "keep[0].tag === 1 && Object.getPrototypeOf(keep) === first.Array.prototype
           && first.eval('Array') === first.Array && second.eval('[1]').length === 1
           && Object.getPrototypeOf(second.eval('[]')) === second.Array.prototype",
    );
}

#[test]
fn calls_bind_this_and_throw_in_the_spec_realms() {
    let mut runtime = runtime();
    // A sloppy function called with an undefined `this` sees its own realm's global.
    check(
        &mut runtime,
        "var other = createRealm();
         var f = other.evalScript('(function () { return this; })');
         f() === other && f.call(undefined) === other",
    );
    // Calling a class constructor without `new` throws a TypeError of the class's realm.
    check(
        &mut runtime,
        "var other = createRealm();
         var C = other.evalScript('(class {})');
         var thrown;
         try { C(); } catch (e) { thrown = e; }
         thrown instanceof other.TypeError && !(thrown instanceof TypeError)",
    );
    // A derived constructor returning a primitive throws in the caller's realm.
    check(
        &mut runtime,
        "var other = createRealm();
         var C = other.evalScript('(class extends Object { constructor() { return 1; } })');
         var thrown;
         try { new C(); } catch (e) { thrown = e; }
         thrown instanceof TypeError",
    );
    // Each realm's %ThrowTypeError% is its own and throws its own TypeError.
    check(
        &mut runtime,
        "var other = createRealm();
         var args = other.evalScript('(function () { \"use strict\"; return arguments; })()');
         var thrower = Object.getOwnPropertyDescriptor(args, 'callee').get;
         var ownThrower = Object.getOwnPropertyDescriptor(
           (function () { 'use strict'; return arguments; })(), 'callee').get;
         var thrown;
         try { thrower(); } catch (e) { thrown = e; }
         thrower !== ownThrower && thrown instanceof other.TypeError",
    );
}
