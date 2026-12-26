//! Modules: import and export declarations, linking, evaluation order, namespace objects,
//! top-level await and `import()` (ECMA-262 16.2).
use std::collections::HashMap;

use acro_ecma::{
    Completion, Limits, ModuleEvaluation, ModulePhase, ModuleSource, ModuleState, Runtime,
};

/// A runtime whose loader serves `files` by specifier, and a script global `log` array.
fn runtime_with(files: &[(&str, &str)]) -> Runtime {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let files: HashMap<String, String> = files
        .iter()
        .map(|(name, source)| ((*name).to_owned(), (*source).to_owned()))
        .collect();
    runtime.set_module_loader(Box::new(move |specifier, _referrer| {
        files
            .get(specifier)
            .map(|source| ModuleSource {
                key: specifier.to_owned(),
                source: source.clone().into_bytes(),
            })
            .ok_or_else(|| format!("cannot find module '{specifier}'"))
    }));
    runtime.eval("var log = [];").expect("prelude");
    runtime
}

/// Evaluates `main` as a module, then returns the script value of `log.join()`.
fn log_after(files: &[(&str, &str)], main: &str) -> String {
    let mut runtime = runtime_with(files);
    runtime
        .eval_module(main, "main")
        .unwrap_or_else(|error| panic!("{main}\n=> {error}"));
    runtime.eval("log.join()").expect("log").to_js_string()
}

fn module_error(files: &[(&str, &str)], main: &str) -> String {
    let mut runtime = runtime_with(files);
    match runtime.eval_module(main, "main") {
        Ok(_) => "none".to_owned(),
        Err(error) => error.to_string(),
    }
}

#[test]
fn imports_are_live_bindings_of_the_exporting_module() {
    let counter = "export let count = 0; export function bump() { count++; }";
    assert_eq!(
        log_after(
            &[("counter", counter)],
            "import { count, bump } from 'counter'; log.push(count); bump(); bump(); log.push(count);"
        ),
        "0,2"
    );
}

#[test]
fn default_and_renamed_exports_and_their_names() {
    let lib = "export default function () {} export const a = 1; export { a as b, a as 'c d' };";
    assert_eq!(
        log_after(
            &[("lib", lib)],
            "import f, { b, 'c d' as cd } from 'lib'; log.push(f.name, b, cd);"
        ),
        "default,1,1"
    );
    assert_eq!(
        log_after(
            &[("lib", "export default class {}")],
            "import C from 'lib'; log.push(C.name);"
        ),
        "default"
    );
    assert_eq!(
        log_after(
            &[("lib", "export default (function () {});")],
            "import f from 'lib'; log.push(f.name);"
        ),
        "default"
    );
}

#[test]
fn dependencies_evaluate_first_and_once() {
    let a = "log.push('a'); export const a = 1;";
    let b = "import 'a'; log.push('b');";
    assert_eq!(
        log_after(
            &[("a", a), ("b", b)],
            "import 'b'; import 'a'; log.push('main');"
        ),
        "a,b,main"
    );
}

#[test]
fn cycles_see_hoisted_functions_and_dead_zones() {
    let a = "import { b } from 'b'; export function a() { return 'a'; } log.push(b());";
    let b = "import { a } from 'a'; export function b() { return a(); } \
             try { later; } catch (e) { log.push(e.name); } export let later = 1;";
    assert_eq!(
        log_after(&[("a", a), ("b", b)], "import 'a';"),
        "ReferenceError,a"
    );
}

#[test]
fn namespace_objects_are_exotic() {
    let lib = "export var z = 1, a = 2; export function m() {}";
    let main = "import * as ns from 'lib';
        log.push(Object.keys(ns).join('|'));
        log.push(Object.getPrototypeOf(ns) === null, Object.isExtensible(ns));
        log.push(ns[Symbol.toStringTag], Reflect.set(ns, 'z', 5), ns.z);
        log.push(delete ns.missing, Reflect.deleteProperty(ns, 'z'));
        var d = Object.getOwnPropertyDescriptor(ns, 'a');
        log.push(d.writable, d.enumerable, d.configurable);
        log.push('z' in ns, 'nope' in ns, typeof ns.m);";
    assert_eq!(
        log_after(&[("lib", lib)], main),
        "a|m|z,true,false,Module,false,1,true,false,true,true,false,true,false,function"
    );
}

#[test]
fn star_exports_skip_default_and_ambiguous_names() {
    let x = "export const shared = 'x', onlyX = 1; export default 0;";
    let y = "export const shared = 'y';";
    let both = "export * from 'x'; export * from 'y';";
    assert_eq!(
        log_after(
            &[("x", x), ("y", y), ("both", both)],
            "import * as ns from 'both'; log.push(Object.keys(ns).join('|'));"
        ),
        "onlyX"
    );
    assert!(
        module_error(
            &[("x", x), ("y", y), ("both", both)],
            "import { shared } from 'both';"
        )
        .contains("SyntaxError")
    );
}

#[test]
fn unresolvable_imports_and_early_errors_are_syntax_errors() {
    assert!(
        module_error(
            &[("lib", "export const a = 1;")],
            "import { b } from 'lib';"
        )
        .contains("SyntaxError")
    );
    assert!(module_error(&[], "export { missing };").contains("SyntaxError"));
    assert!(module_error(&[], "var f; function f() {}").contains("SyntaxError"));
    assert!(module_error(&[], "export const a = 1; export { a };").contains("SyntaxError"));
    assert!(module_error(&[], "var await;").contains("SyntaxError"));
    assert!(module_error(&[], "new.target").contains("SyntaxError"));
    assert!(
        module_error(
            &[("lib", "export const a = 1;")],
            "import { a } from 'lib'; a = 2;"
        )
        .contains("TypeError")
    );
}

#[test]
fn top_level_await_orders_async_dependencies() {
    let slow = "log.push('slow start'); await 0; log.push('slow end'); export const v = 1;";
    let fast = "log.push('fast');";
    let main = "import 'slow'; import 'fast'; log.push('main');";
    assert_eq!(
        log_after(&[("slow", slow), ("fast", fast)], main),
        "slow start,fast,slow end,main"
    );
}

#[test]
fn rejected_evaluation_is_reported() {
    assert!(
        module_error(&[], "await Promise.reject(new RangeError('no'));").contains("RangeError")
    );
    assert!(
        module_error(&[("bad", "throw new TypeError('t');")], "import 'bad';")
            .contains("TypeError")
    );
}

#[test]
fn dynamic_import_from_scripts_and_modules() {
    let mut runtime = runtime_with(&[("lib", "export const v = 7; log.push('lib');")]);
    runtime
        .eval("import('lib').then(ns => log.push(ns.v, ns === ns)); import('nope').catch(e => log.push(e.name));")
        .expect("script");
    assert_eq!(
        runtime.eval("log.join()").expect("log").to_js_string(),
        "lib,TypeError,7,true"
    );
    assert_eq!(
        log_after(
            &[("lib", "export const v = 7;")],
            "const ns = await import('lib'); const again = await import('lib'); log.push(ns.v, ns === again);"
        ),
        "7,true"
    );
}

#[test]
fn import_meta_is_an_object_per_module() {
    assert_eq!(
        log_after(
            &[("lib", "export const meta = import.meta;")],
            "import { meta } from 'lib'; log.push(typeof import.meta, Object.getPrototypeOf(import.meta), import.meta === meta, import.meta === import.meta);"
        ),
        "object,,false,true"
    );
    let mut runtime = runtime_with(&[]);
    assert!(runtime.eval("import.meta").is_err());
}

#[test]
fn module_code_is_strict_with_undefined_this() {
    assert_eq!(
        log_after(
            &[],
            "log.push(this === undefined); try { undeclared = 1; } catch (e) { log.push(e.name); }"
        ),
        "true,ReferenceError"
    );
}

#[test]
fn json_modules_export_their_value_as_default() {
    assert_eq!(
        log_after(
            &[("data", "{\"a\": [1, 2]}")],
            "import data from 'data' with { type: 'json' }; log.push(data.a.length);"
        ),
        "2"
    );
}

#[test]
fn text_and_bytes_modules_export_their_contents_by_default() {
    let mut runtime = runtime_with(&[("./t.txt", "h\u{e9}"), ("./b.bin", "AB")]);
    runtime
        .eval_module(
            "import text from './t.txt' with { type: 'text' };
             import bytes from './b.bin' with { type: 'bytes' };
             import * as ns from './t.txt' with { type: 'text' };
             log.push(text, ns.default === text, bytes instanceof Uint8Array,
                      Array.from(bytes).join(' '), bytes.buffer.immutable);",
            "main",
        )
        .expect("evaluates");
    assert_eq!(
        runtime.eval("log.join()").expect("reads"),
        acro_ecma::Completion::String("hé,true,true,65 66,true".into())
    );
}

#[test]
fn re_exported_namespace_imports_of_one_module_are_not_ambiguous() {
    let mut runtime = runtime_with(&[
        ("./empty.js", ""),
        (
            "./a.js",
            "import * as foo from './empty.js'; export { foo };",
        ),
        ("./b.js", "export * as foo from './empty.js';"),
        ("./other.js", "export const x = 1;"),
        (
            "./c.js",
            "import * as foo from './other.js'; export { foo };",
        ),
        ("./ab.js", "export * from './a.js'; export * from './b.js';"),
        ("./ac.js", "export * from './a.js'; export * from './c.js';"),
    ]);
    runtime
        .eval_module(
            "import { foo } from './ab.js'; import * as empty from './empty.js';
             import * as ac from './ac.js';
             log.push(foo === empty, 'foo' in ac);",
            "main",
        )
        .expect("evaluates");
    assert_eq!(
        runtime.eval("log.join()").expect("reads"),
        acro_ecma::Completion::String("true,false".into())
    );
}

#[test]
fn a_rejected_async_module_rejects_its_own_promise_before_its_parents() {
    let mut runtime = runtime_with(&[
        (
            "./setup.js",
            "export const gate = Promise.withResolvers();
             export const started = Promise.withResolvers();",
        ),
        (
            "./b.js",
            "import { gate, started } from './setup.js'; started.resolve(); await gate.promise;",
        ),
        ("./a.js", "import './b.js';"),
    ]);
    runtime
        .eval_module(
            "import { gate, started } from './setup.js';
             const b = import('./b.js').catch(() => log.push('B'));
             const a = started.promise.then(() => import('./a.js').catch(() => log.push('A')));
             started.promise.then(() => gate.reject(1));
             await Promise.all([a, b]);",
            "main",
        )
        .expect("evaluates");
    assert_eq!(
        runtime.eval("log.join()").expect("reads"),
        acro_ecma::Completion::String("B,A".into())
    );
}

#[test]
fn a_deferred_module_evaluates_on_its_first_property_access() {
    let lib = "log.push('lib'); export const x = 1;";
    assert_eq!(
        log_after(
            &[("lib", lib)],
            "import defer * as ns from 'lib';
             log.push('main', Object.prototype.toString.call(ns));
             log.push(ns.x, ns.then, 'then' in ns, Object.keys(ns));"
        ),
        "main,[object Deferred Module],lib,1,,false,x"
    );
}

#[test]
fn an_eager_import_still_evaluates_a_deferred_module_in_order() {
    let lib = "log.push('lib'); export const x = 1;";
    let other = "log.push('other');";
    assert_eq!(
        log_after(
            &[("lib", lib), ("other", other)],
            "import defer * as ns from 'lib'; import 'other'; import { x } from 'lib';
             log.push('main');"
        ),
        "other,lib,main"
    );
}

#[test]
fn a_deferred_module_evaluates_its_async_dependencies_ahead() {
    let slow = "log.push('slow'); await 0; log.push('slow done');";
    let lib = "import 'slow'; log.push('lib'); export const x = 1;";
    assert_eq!(
        log_after(
            &[("slow", slow), ("lib", lib)],
            "import defer * as ns from 'lib'; log.push('main'); log.push(ns.x);"
        ),
        "slow,slow done,main,lib,1"
    );
}

#[test]
fn namespace_objects_take_no_private_members() {
    assert_eq!(
        log_after(
            &[("lib", "export const x = 1;")],
            "import * as ns from 'lib'; import defer * as deferred from 'lib';
             class Base { constructor(o) { return o; } }
             class Marked extends Base { #p = 1; }
             for (const o of [ns, deferred]) {
               try { new Marked(o); log.push('added'); } catch (e) { log.push(e.name); }
             }"
        ),
        "TypeError,TypeError"
    );
}

#[test]
fn dynamic_import_defer_resolves_to_an_unevaluated_namespace() {
    let mut runtime = runtime_with(&[("lib", "log.push('lib'); export const x = 1;")]);
    runtime
        .eval_module(
            "const ns = await import.defer('lib');
             log.push('loaded'); log.push(ns.x);",
            "main",
        )
        .expect("evaluates");
    assert_eq!(
        runtime.eval("log.join()").expect("reads"),
        acro_ecma::Completion::String("loaded,lib,1".into())
    );
}

/// A runtime with the host module source `wasm` of the class `Module`, which the loader's
/// empty file `wasm` resolves to, and the global
/// `AbstractModuleSource`.
fn runtime_with_module_source(files: &[(&str, &str)]) -> Runtime {
    // The loader resolves `wasm` to the key the module source is registered under.
    let mut files = files.to_vec();
    files.push(("wasm", ""));
    let mut runtime = runtime_with(&files);
    runtime
        .define_module_source("wasm", "Module")
        .expect("module source");
    runtime
        .define_abstract_module_source("AbstractModuleSource")
        .expect("intrinsic");
    runtime
}

fn log_with_module_source(files: &[(&str, &str)], main: &str) -> String {
    let mut runtime = runtime_with_module_source(files);
    runtime
        .eval_module(main, "main")
        .unwrap_or_else(|error| panic!("{main}\n=> {error}"));
    runtime.eval("log.join()").expect("log").to_js_string()
}

#[test]
fn import_source_binds_the_host_module_source_object() {
    assert_eq!(
        log_with_module_source(
            &[],
            "import source s from 'wasm';
             const proto = Object.getPrototypeOf(s);
             log.push(s instanceof AbstractModuleSource,
                      Object.getPrototypeOf(proto) === AbstractModuleSource.prototype,
                      Object.prototype.toString.call(s));
             const s2 = await import.source('wasm');
             log.push(s2 === s);"
        ),
        "true,true,[object Module],true"
    );
}

#[test]
fn abstract_module_source_is_abstract_and_tags_only_module_sources() {
    assert_eq!(
        log_with_module_source(
            &[],
            "try { new AbstractModuleSource(); } catch (e) { log.push(e.name); }
             const tag = Object.getOwnPropertyDescriptor(
               AbstractModuleSource.prototype, Symbol.toStringTag).get;
             log.push(tag.call(1), tag.call(AbstractModuleSource.prototype), tag.call({}));"
        ),
        "TypeError,,,"
    );
}

#[test]
fn a_javascript_module_has_no_module_source() {
    let files = [("lib", "log.push('lib');")];
    let error = module_error(&files, "import source s from 'lib';");
    assert!(error.contains("SyntaxError"), "{error}");
    assert_eq!(
        log_with_module_source(
            &files,
            "await import.source('lib').catch((e) => log.push(e.name));"
        ),
        "SyntaxError"
    );
}

#[test]
fn re_exported_source_imports_of_one_module_are_not_ambiguous() {
    let one = "import source mod from 'wasm'; export { mod };";
    assert_eq!(
        log_with_module_source(
            &[
                ("one", one),
                ("two", one),
                ("both", "export * from 'one'; export * from 'two';"),
            ],
            "import { mod } from 'both'; import source s from 'wasm'; log.push(mod === s);"
        ),
        "true"
    );
}

#[test]
fn a_failed_transitive_load_can_be_retried() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let mut attempts = 0;
    runtime.set_module_loader(Box::new(move |specifier, _referrer| {
        let source = match specifier {
            "a" => "import { x } from 'b'; export const y = x + 1;",
            "b" => "export { x } from 'c';",
            _ => {
                attempts += 1;
                if attempts == 1 {
                    return Err("not ready".to_owned());
                }
                "globalThis.runs = (globalThis.runs || 0) + 1; export const x = 41;"
            }
        };
        Ok(ModuleSource {
            key: specifier.to_owned(),
            source: source.as_bytes().to_vec(),
        })
    }));
    runtime.eval("var out = []").expect("evaluates");
    for _ in 0..3 {
        runtime
            .eval("import('a').then((ns) => out.push(ns.y), (e) => out.push(e.name)); 0")
            .expect("starts the import");
    }
    assert_eq!(
        runtime.eval("out.join() + ';' + runs").expect("evaluates"),
        Completion::String("TypeError,42,42;1".into())
    );
}

#[test]
fn unsupported_import_attributes_fail_while_loading() {
    let mut runtime = runtime_with(&[("dep", "export const a = 1;")]);
    let result = runtime.eval_module_phased(
        "import { a } from 'dep' with { test262: '' }; globalThis.ran = true;",
        "root",
    );
    match result {
        Err((ModulePhase::Link, error)) => assert!(
            matches!(&error, acro_ecma::EvalError::Thrown { name, .. } if name == "SyntaxError"),
            "{error}"
        ),
        Err((phase, error)) => panic!("{phase:?}: {error}"),
        Ok(state) => panic!("{state:?}"),
    }
    assert_eq!(
        runtime.eval("typeof ran").expect("evaluates"),
        Completion::String("undefined".into())
    );
}

#[test]
fn phased_module_evaluation_reports_the_failing_step_and_pending_state() {
    let mut runtime = runtime_with(&[
        ("missing-export", "export const a = 1;"),
        ("throws", "throw new RangeError('boom');"),
    ]);
    let phase = |result: Result<ModuleState, (ModulePhase, acro_ecma::EvalError)>| {
        result.map_err(|(phase, _)| phase)
    };
    assert_eq!(
        phase(runtime.eval_module_phased("export const = 1;", "parse")),
        Err(ModulePhase::Parse)
    );
    assert_eq!(
        phase(runtime.eval_module_phased("import { b } from 'missing-export';", "link")),
        Err(ModulePhase::Link)
    );
    assert_eq!(
        phase(runtime.eval_module_phased("import 'nowhere';", "load")),
        Err(ModulePhase::Link)
    );
    assert_eq!(
        phase(runtime.eval_module_phased("import 'throws';", "evaluate")),
        Err(ModulePhase::Evaluate)
    );
    assert_eq!(runtime.last_thrown_constructor(), "RangeError");
    assert!(matches!(
        phase(runtime.eval_module_phased("await new Promise(() => {});", "pending")),
        Ok(ModuleState::Pending(_))
    ));
    assert_eq!(
        phase(runtime.eval_module_phased("await 1;", "fulfilled")),
        Ok(ModuleState::Fulfilled)
    );
}

#[test]
fn the_thrown_constructor_is_reported_apart_from_the_error_name() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let error = runtime
        .eval("var e = new Error('x'); e.name = 'TypeError'; throw e;")
        .expect_err("throws");
    assert!(matches!(error, acro_ecma::EvalError::Thrown { ref name, .. } if name == "TypeError"));
    assert_eq!(runtime.last_thrown_constructor(), "Error");
    runtime.eval("throw 1").expect_err("throws");
    assert_eq!(runtime.last_thrown_constructor(), "");
}

#[test]
fn many_modules_keep_their_initialization_code_until_linked() {
    // Enough modules for code collection to run between creating a module and linking it.
    const COUNT: usize = 600;
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime.set_module_loader(Box::new(|specifier, _referrer| {
        Ok(ModuleSource {
            key: specifier.to_owned(),
            source: format!("export const value = '{specifier}';").into_bytes(),
        })
    }));
    let root: String = (0..COUNT)
        .map(|index| format!("import {{ value as v{index} }} from 'm{index}';"))
        .chain(["globalThis.last = v599;".to_owned()])
        .collect();
    runtime.eval_module(&root, "root").expect("evaluates");
    assert_eq!(
        runtime.eval("last").expect("evaluates"),
        Completion::String("m599".into())
    );
}

#[test]
fn a_long_import_chain_links_and_evaluates_without_native_recursion() {
    // Linking and evaluation once recursed per module; an unoptimised build overflowed a
    // 2 MiB thread at well under a thousand modules.
    const COUNT: usize = 3000;
    let thread = std::thread::Builder::new().stack_size(2 << 20).spawn(|| {
        let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
        runtime.set_module_loader(Box::new(|specifier, _referrer| {
            let index: usize = specifier[1..].parse().expect("module index");
            let source = if index + 1 < COUNT {
                format!("import 'm{}'; globalThis.order.push({index});", index + 1)
            } else {
                format!("globalThis.order = [{index}];")
            };
            Ok(ModuleSource {
                key: specifier.to_owned(),
                source: source.into_bytes(),
            })
        }));
        runtime
            .eval_module("import 'm0';", "root")
            .expect("evaluates");
        runtime
            .eval("order.length + ':' + order[0] + ':' + order[order.length - 1]")
            .expect("evaluates")
    });
    assert_eq!(
        thread.expect("spawns").join().expect("does not overflow"),
        Completion::String(format!("{COUNT}:{}:0", COUNT - 1))
    );
}

fn pending(runtime: &mut Runtime, source: &str, key: &str) -> ModuleEvaluation {
    match runtime.eval_module_phased(source, key) {
        Ok(ModuleState::Pending(evaluation)) => evaluation,
        state => panic!("{key} is pending, not {state:?}"),
    }
}

#[test]
fn a_pending_evaluation_is_observed_until_it_settles() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let wait = "await new Promise((resolve) => { globalThis.settle = resolve; });";
    let kept = pending(&mut runtime, wait, "kept");
    runtime.collect_garbage();
    assert_eq!(runtime.module_state(kept), Ok(ModuleState::Pending(kept)));
    runtime.eval("settle()").expect("no exception");
    assert_eq!(runtime.module_state(kept), Ok(ModuleState::Fulfilled));
    // It is released once it has settled, also when another evaluation takes its place.
    assert!(runtime.module_state(kept).is_err());
    let given_up = pending(&mut runtime, wait, "given up");
    assert!(runtime.module_state(kept).is_err());
    runtime.release_module_evaluation(given_up);
    assert!(runtime.module_state(given_up).is_err());
    let mut other = Runtime::new(Limits::default()).expect("runtime starts");
    let foreign = pending(&mut other, wait, "foreign");
    assert!(runtime.module_state(foreign).is_err());
    assert_eq!(
        other.module_state(foreign),
        Ok(ModuleState::Pending(foreign))
    );

    let source = format!("{wait} throw new RangeError('late');");
    let Ok(ModuleState::Pending(rejects)) = runtime.eval_module_phased(&source, "rejects") else {
        panic!("the module is pending");
    };
    runtime.eval("settle()").expect("no exception");
    let error = runtime.module_state(rejects).expect_err("it rejected");
    assert_eq!(error.to_string(), "uncaught RangeError: late");
    assert_eq!(runtime.last_thrown_constructor(), "RangeError");
}
