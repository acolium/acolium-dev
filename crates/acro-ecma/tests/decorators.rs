//! Decorators (tc39/proposal-decorators, as specified in tc39/ecma262#2417, without metadata).
use acro_ecma::{Limits, ModuleSource, Runtime};

fn eval(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .eval(source)
        .unwrap_or_else(|error| panic!("{source}\n=> {error}"))
        .to_js_string()
}

fn error(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    match runtime.eval(source) {
        Ok(value) => format!("no error: {}", value.to_js_string()),
        Err(error) => error.to_string(),
    }
}

#[test]
fn decorators_apply_in_specification_order() {
    assert_eq!(
        eval(
            "var log = [];
             const tag = (name) => (value, context) => { log.push(name + ':' + context.kind); };
             @tag('class1') @tag('class2')
             class C {
               @tag('field') x = 1;
               @tag('method1') @tag('method2') m() {}
               @tag('static-field') static y = 2;
               @tag('static-method') static s() {}
               @tag('getter') get g() { return 1; }
               @tag('accessor') accessor a;
             }
             log.join()"
        ),
        "static-method:method,method2:method,method1:method,getter:getter,accessor:accessor,\
         static-field:field,field:field,class2:class,class1:class"
    );
}

#[test]
fn decorator_expressions_evaluate_in_source_order_with_their_receivers() {
    assert_eq!(
        eval(
            "var log = [];
             const o = { name: 'o', dec(value, context) { log.push('call:' + this.name); } };
             const make = (name) => { log.push('eval:' + name); return (v, c) => {}; };
             @(log.push('class'), make('c'))
             class C {
               @make('a') [(log.push('key'), 'k')]() {}
               @o.dec @make('b') static z = 1;
             }
             log.join()"
        ),
        "class,eval:c,eval:a,key,eval:b,call:o"
    );
}

#[test]
fn context_objects_describe_the_element() {
    assert_eq!(
        eval(
            "var seen;
             const capture = (value, context) => { seen = context; };
             class C { @capture static #p = 1; static read() { return seen.access.get(C); } }
             [Object.keys(seen).join('|'), seen.kind, seen.name, seen.static, seen.private,
              typeof seen.access.get, typeof seen.access.set, seen.access.has(C),
              seen.access.has({}), C.read(), seen.addInitializer.name,
              seen.access.has.name, seen.access.get.length, seen.access.set.length].join()"
        ),
        "kind|access|static|private|name|addInitializer,field,#p,true,true,function,function,\
         true,false,1,addInitializer,has,1,2"
    );
    assert_eq!(
        eval(
            "var contexts = [];
             const capture = (value, context) => { contexts.push(context); };
             const symbol = Symbol('sym');
             class C { @capture m() {} @capture get [symbol]() {} @capture set s(v) {} }
             contexts.map((c) => [c.kind, typeof c.name, 'get' in c.access, 'set' in c.access]
               .join('/')).join()"
        ),
        "method/string/true/false,getter/symbol/true/false,setter/string/false/true"
    );
}

#[test]
fn decorators_replace_methods_accessors_and_field_values() {
    assert_eq!(
        eval(
            "const twice = (value, context) => {
               if (context.kind === 'field') return (v) => v * 2;
               if (context.kind === 'accessor') {
                 return { get() { return value.get.call(this) * 2; }, init: (v) => v + 1 };
               }
               return function () { return value.call(this) * 2; };
             };
             class C {
               @twice @twice x = 3;
               @twice accessor a = 4;
               @twice m() { return 5; }
               @twice static s() { return 6; }
               @twice get g() { return 7; }
               @twice #p() { return 8; }
               p() { return this.#p(); }
             }
             const c = new C();
             [c.x, c.a, c.m(), C.s(), c.g, c.p()].join()"
        ),
        "12,10,10,12,14,16"
    );
}

#[test]
fn a_class_decorator_may_replace_the_class_and_its_binding() {
    assert_eq!(
        eval(
            "const wrap = (value, context) => class extends value { static wrapped = true; };
             @wrap class C { static self() { return C; } }
             [C.wrapped, C.self() === C, Object.getPrototypeOf(C).name].join()"
        ),
        "true,true,C"
    );
}

#[test]
fn extra_initializers_run_at_their_points() {
    assert_eq!(
        eval(
            "var log = [];
             const add = (name) => (value, context) => {
               context.addInitializer(function () { log.push(name + ':' + typeof this); });
             };
             @add('class')
             class C {
               @add('method') m() {}
               @add('static-method') static s() {}
               @add('field') x = log.push('x');
               @add('static-field') static y = log.push('y');
             }
             log.push('new');
             new C();
             log.join()"
        ),
        "static-method:function,y,static-field:function,class:function,new,method:object,x,\
         field:object"
    );
}

#[test]
fn decorators_reject_wrong_results_and_late_initializers() {
    assert!(error("class C { @(() => 1) m() {} }").contains("TypeError"));
    assert!(error("class C { @(() => ({ get: 1 })) accessor a; }").contains("TypeError"));
    assert!(error("@(() => 1) class C {}").contains("TypeError"));
    assert!(
        error(
            "var add;
             class C { @((v, c) => { add = c.addInitializer; }) m() {} }
             add(() => {});"
        )
        .contains("TypeError")
    );
    assert!(
        error("class C { @((v, c) => { c.addInitializer(1); }) m() {} }").contains("TypeError")
    );
}

#[test]
fn decorators_are_only_allowed_before_a_class_or_its_elements() {
    for source in [
        "class C { @dec constructor() {} }",
        "class C { @dec static {} }",
        "@dec function f() {}",
        "if (true) @dec class C {}",
        "class C { @dec[0] m() {} }",
        "class C { @dec?.x m() {} }",
        "@dec @dec2 let x;",
    ] {
        assert!(error(source).contains("SyntaxError"), "{source}");
    }
}

#[test]
fn undecorated_classes_are_unchanged() {
    assert_eq!(
        eval(
            "class C { m() {} static s() {} x = 1; }
             [Object.getOwnPropertyNames(C.prototype).join('|'), new C().x].join()"
        ),
        "constructor|m,1"
    );
}

#[test]
fn decorated_classes_can_be_exported_from_modules() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let files = [
        ("a", "@((c) => { c.tag = 'a'; }) export class A {}"),
        ("b", "export @((c) => { c.tag = 'b'; }) class B {}"),
        ("c", "export default @((c) => { c.tag = 'c'; }) class {}"),
        ("d", "@((c) => { c.tag = 'd'; }) export default class D {}"),
    ];
    runtime.set_module_loader(Box::new(move |specifier, _| {
        files
            .iter()
            .find(|(name, _)| *name == specifier)
            .map(|(name, source)| ModuleSource {
                key: (*name).to_owned(),
                source: source.as_bytes().to_vec(),
            })
            .ok_or_else(|| format!("cannot find module '{specifier}'"))
    }));
    runtime.eval("var result;").expect("prelude");
    runtime
        .eval_module(
            "import { A } from 'a'; import { B } from 'b'; import C from 'c'; import D from 'd';
             result = [A.tag, B.tag, C.tag, D.tag, C.name, D.name].join();",
            "main",
        )
        .expect("evaluates");
    assert_eq!(
        runtime.eval("result").expect("reads").to_js_string(),
        "a,b,c,d,default,D"
    );
}
