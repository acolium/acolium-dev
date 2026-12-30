//! A class field is defined on whatever the constructor of the base class returns, which need not
//! be an ordinary object (ECMA-262 7.3.33 DefineField, 7.3.7 CreateDataPropertyOrThrow).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

/// Every target comes after ordinary ones, so that the site has a cached shape.
const RETURNS: &str = "class Base { constructor(o) { return o; } } \
    class Field extends Base { x = 1; } \
    for (let i = 0; i < 3; i++) new Field({}); \
    function attempt(o) { try { new Field(o); return 'ok'; } catch (e) { return e.name; } } ";

#[test]
fn a_proxy_sees_the_definition() {
    evaluates_to(
        &format!(
            "{RETURNS} const log = []; const target = {{}}; \
             new Field(new Proxy(target, {{ defineProperty(t, k, d) {{ \
             log.push(k, d.value, d.writable, d.enumerable, d.configurable); \
             return Reflect.defineProperty(t, k, d); }} }})); log.join() + target.x"
        ),
        "x,1,true,true,true1",
    );
    evaluates_to(
        &format!("{RETURNS} attempt(new Proxy({{}}, {{ defineProperty() {{ return false; }} }}))"),
        "TypeError",
    );
}

#[test]
fn an_object_can_refuse_the_field() {
    evaluates_to(
        &format!(
            "{RETURNS} [attempt(Object.preventExtensions({{}})), attempt(Object.freeze({{x: 2}})), \
             attempt(Object.freeze([])), attempt({{x: 2}}), attempt([]), attempt(() => 1), \
             attempt(new Map), attempt(new Uint8Array(2))].join()"
        ),
        "TypeError,TypeError,TypeError,ok,ok,ok,ok,ok",
    );
}

#[test]
fn special_names_keep_their_meaning() {
    evaluates_to(
        "class A extends Array { length = 5; } try { new A(); 'no' } catch (e) { e.name }",
        "TypeError",
    );
    evaluates_to(
        "class A { 1 = 'one'; '02' = 'two'; __proto__ = 'own'; ''= 'empty'; f = () => 0; y; } \
         const a = new A(); \
         [a[1], a['02'], Object.hasOwn(a, '__proto__'), a[''], a.f.name, 'y' in a, \
         Object.keys(a).join('|')].join()",
        "one,two,true,empty,f,true,1|02|__proto__||f|y",
    );
}

#[test]
fn an_inherited_setter_is_not_called() {
    evaluates_to(
        "let called = 0; class A { set x(v) { called++; } } class B extends A { x = 1; } \
         new B(); new B(); called + ',' + new B().x",
        "0,1",
    );
}

#[test]
fn initializers_run_in_order_and_can_throw() {
    evaluates_to(
        "const log = []; const note = v => (log.push(v), v); \
         class A { a = note('a'); #b = note('b'); [note('key')] = note('c'); \
         constructor() { note('body'); } get b() { return this.#b; } } \
         class B extends A { d = note(this.b + 'd'); constructor() { note('before'); super(); \
         note('after'); } } new B(); log.join()",
        "key,before,a,b,c,body,bd,after",
    );
    evaluates_to(
        "class A { x = (() => { throw new RangeError('no'); })(); } \
         let caught = 0; for (let i = 0; i < 3; i++) try { new A(); } catch (e) { \
         caught += e instanceof RangeError; } caught",
        "3",
    );
    // An initializer that constructs its own class ends at the limit of the stack.
    evaluates_to(
        "class A { x = new A(); } try { new A(); 'no' } catch (e) { e.name }",
        "RangeError",
    );
}

#[test]
fn a_collection_can_run_in_an_initializer() {
    evaluates_to(
        "class A { list = Array.from({ length: 50 }, (_, i) => ({ i })); \
         sum = this.list.reduce((s, o) => s + o.i, 0); #own = [this.sum]; own() { return this.#own[0]; } } \
         let total = 0; for (let i = 0; i < 4000; i++) { const a = new A(); total += a.sum - a.own(); } total",
        "0",
    );
}
