//! Semantic tests for the staged ECMAScript subset.

use acro_ecma::{Completion, EvalError, InterruptReason, Limits, Runtime, SourceErrorKind};

fn runtime() -> Runtime {
    Runtime::new(Limits::default()).expect("runtime starts")
}

fn eval(source: &str) -> Completion {
    runtime()
        .eval(source)
        .unwrap_or_else(|error| panic!("{source}\n=> {error}"))
}

fn text(source: &str) -> String {
    eval(source).to_js_string()
}

fn thrown(source: &str) -> (String, String) {
    match runtime().eval(source) {
        Err(EvalError::Thrown { name, message }) => (name, message),
        other => panic!("{source}\n=> expected a throw, got {other:?}"),
    }
}

#[test]
fn arithmetic_and_number_formatting() {
    assert_eq!(eval("1 + 2 * 3"), Completion::Number(7.0));
    assert_eq!(text("0.1 + 0.2"), "0.30000000000000004");
    assert_eq!(text("2 ** 10"), "1024");
    assert_eq!(text("-7 % 3"), "-1");
    assert_eq!(
        text("(5 >>> 1) + (1 << 31) + (-8 >> 1) + (6 & 3) + (6 | 1) + (6 ^ 3)"),
        "-2147483636"
    );
    assert_eq!(text("1 / 0"), "Infinity");
    assert_eq!(text("typeof (0 / 0)"), "number");
    assert_eq!(text("~5"), "-6");
}

#[test]
fn switch_matches_strictly_and_falls_through() {
    assert_eq!(
        text(
            "let out = ''; switch (2) { case 1: out += 'a'; case 2: out += 'b'; case 3: out += 'c'; break; case 4: out += 'd'; } out"
        ),
        "bc"
    );
    assert_eq!(
        text(
            "let out = ''; switch (9) { case 1: out += 'a'; default: out += 'd'; case 2: out += 'b'; } out"
        ),
        "db"
    );
    assert_eq!(
        text("let out = 'x'; switch ('1') { case 1: out = 'n'; } out"),
        "x"
    );
    assert_eq!(
        text("let out = 'x'; switch (NaN) { case NaN: out = 'n'; } out"),
        "x"
    );
    assert_eq!(
        text(
            "let log = ''; switch (1) { case (log += 'a', 0): break; case (log += 'b', 1): break; case (log += 'c', 2): break; } log"
        ),
        "ab"
    );
    assert_eq!(text("switch (1) { case 1: 'value' }"), "value");
}

#[test]
fn switch_completion_value_starts_undefined() {
    assert_eq!(text("1; switch (null) {}"), "undefined");
    assert_eq!(text("2; switch ('a') { case null: 3; }"), "undefined");
    assert_eq!(text("1; switch ('a') { default: case 'a': }"), "undefined");
    assert_eq!(text("2; switch ('a') { default: case 'a': 3; }"), "3");
    assert_eq!(
        text("7; switch ('b') { default: case 'a': 8; case 'b': }"),
        "undefined"
    );
    assert_eq!(
        text("9; switch ('b') { default: case 'a': 10; case 'b': 11; }"),
        "11"
    );
    assert_eq!(
        text("1; switch ('a') { case 'a': break; default: }"),
        "undefined"
    );
    assert_eq!(
        text("2; switch ('a') { case 'a': { 3; break; } default: }"),
        "3"
    );
}

#[test]
fn switch_scopes_its_bindings_and_routes_jumps() {
    assert_eq!(
        text("var out; let x = 'outer'; switch (1) { case 1: let x = 'inner'; out = x; } out + x"),
        "innerouter"
    );
    assert_eq!(
        thrown("switch (1) { case 0: let y; case 1: y; }").0,
        "ReferenceError"
    );
    assert_eq!(
        text(
            "let n = 0; for (let i = 0; i < 3; i++) { switch (i) { case 1: continue; } n += 10; } n"
        ),
        "20"
    );
    assert_eq!(
        text("let n = 0; for (let i = 0; i < 3; i++) { switch (i) { case 1: break; } n += 10; } n"),
        "30"
    );
    assert_eq!(
        text("function f(x) { switch (x) { case 1: return 'one'; } return 'other'; } f(1) + f(2)"),
        "oneother"
    );
    assert_eq!(
        text("out: switch (1) { case 1: break out; } 'after'"),
        "after"
    );
}

#[test]
fn math_functions_follow_ieee_and_int32_rules() {
    assert_eq!(
        text(
            "[Math.hypot(3, 4), Math.hypot(), Math.hypot(NaN, Infinity), Math.hypot(-0, 0)].join()"
        ),
        "5,0,Infinity,0"
    );
    assert_eq!(
        text(
            "[Math.clz32(0), Math.clz32(1), Math.clz32(-1), Math.imul(0xffffffff, 5), Math.imul(3, 4)].join()"
        ),
        "32,31,0,-5,12"
    );
    assert_eq!(
        text("[Math.fround(5.5), Math.fround(5.05) === 5.05, Math.fround(NaN)].join()"),
        "5.5,false,NaN"
    );
    assert_eq!(
        text("[Math.atan2(0, -0), Math.cbrt(27), Math.log2(8), Math.log10(1000)].join()"),
        "3.141592653589793,3,3,3"
    );
}

#[test]
fn string_prototype_methods_clamp_positions_and_trim_and_pad() {
    assert_eq!(
        text("'abc'.charAt(1) + ':' + ('abc'.charAt(9) === '')"),
        "b:true"
    );
    assert_eq!(text("'a'.concat('b', 1, null)"), "ab1null");
    assert_eq!(
        text(
            "[('abcabc').lastIndexOf('bc'), ('abcabc').lastIndexOf('bc', 3), ('ab').lastIndexOf('')].join()"
        ),
        "4,1,2"
    );
    assert_eq!(
        text("[('abcdef').substring(4, 1), ('abc').substring(-1)].join()"),
        "bcd,abc"
    );
    assert_eq!(
        text("[('abcdef').substr(-3, 2), ('abc').substr(1)].join()"),
        "de,bc"
    );
    assert_eq!(
        text("[('  x \\n').trim(), (' x ').trimStart(), (' x ').trimEnd()].join('|')"),
        "x|x | x"
    );
    assert_eq!(
        text("[('5').padStart(3, '0'), ('ab').padEnd(5, 'xy')].join()"),
        "005,abxyx"
    );
    assert_eq!(
        text("[('ÀB').toLowerCase(), ('àb').toUpperCase()].join()"),
        "àb,ÀB"
    );
    assert_eq!(
        text(
            "[('a').localeCompare('b'), ('b').localeCompare('a'), ('a').localeCompare('a')].join()"
        ),
        "-1,1,0"
    );
    assert_eq!(
        text("[('ab\\uD800').isWellFormed(), ('ab\\uD800').toWellFormed() === 'ab\\uFFFD'].join()"),
        "false,true"
    );
    assert_eq!(thrown("String.prototype.toString.call({})").0, "TypeError");
}

#[test]
fn read_only_array_length_refuses_growth_and_redefinition() {
    assert_eq!(
        text(
            "var a = []; Object.defineProperty(a, 'length', {writable: false}); a.length = 5; a.length"
        ),
        "0"
    );
    assert_eq!(
        text(
            "var b = [1]; Object.defineProperty(b, 'length', {writable: false}); b[3] = 1; b.length + ':' + Object.keys(b).length"
        ),
        "1:1"
    );
    assert_eq!(
        text(
            "var c = []; Object.defineProperty(c, 'length', {writable: false}); [Object.getOwnPropertyDescriptor(c, 'length').writable, [].length].join()"
        ),
        "false,0"
    );
    assert_eq!(
        thrown("var c = []; Object.defineProperty(c, 'length', {writable: false}); Object.defineProperty(c, 'length', {writable: true})").0,
        "TypeError"
    );
    assert_eq!(
        thrown("var c = []; Object.defineProperty(c, 'length', {writable: false}); c.push(1)").0,
        "TypeError"
    );
}

#[test]
fn array_length_stops_at_a_non_configurable_index_and_assign_refuses_read_only() {
    assert_eq!(
        text(
            "var a = [0, 1, 2]; Object.defineProperty(a, '2', {configurable: false}); try { Object.defineProperty(a, 'length', {value: 1}); } catch (e) {} a.length"
        ),
        "3"
    );
    assert_eq!(
        thrown("var a = [0, 1, 2]; Object.defineProperty(a, '2', {configurable: false}); Object.defineProperty(a, 'length', {value: 1})").0,
        "TypeError"
    );
    assert_eq!(
        thrown("Object.assign(Object.defineProperty({}, 'x', {value: 1}), {x: 2})").0,
        "TypeError"
    );
    assert_eq!(thrown("Object.assign('a', [1])").0, "TypeError");
    assert_eq!(thrown("Object.create({}, 'ab')").0, "TypeError");
}

#[test]
fn error_subtypes_and_number_boolean_prototypes_exist() {
    assert_eq!(text("new EvalError('m').message"), "m");
    assert_eq!(
        text("EvalError.prototype.name + URIError.prototype.name"),
        "EvalErrorURIError"
    );
    assert_eq!(text("new URIError() instanceof Error"), "true");
    assert_eq!(text("typeof EvalError"), "function");
    assert_eq!(
        text(
            "[typeof Number.prototype, Number.prototype.constructor === Number, Object.getPrototypeOf(Number.prototype) === Object.prototype, Boolean.prototype.constructor === Boolean].join()"
        ),
        "object,true,true,true"
    );
}

#[test]
fn object_statics_create_prototypes_values_and_assign() {
    assert_eq!(
        text("Object.getPrototypeOf(Object.create(null)) === null"),
        "true"
    );
    assert_eq!(
        text(
            "var p = {x: 1}; var c = Object.create(p); [c.x, Object.getPrototypeOf(c) === p].join()"
        ),
        "1,true"
    );
    assert_eq!(
        text("Object.create({}, {a: {value: 2, enumerable: true}}).a"),
        "2"
    );
    assert_eq!(text("Object.values({a: 1, b: 2}).join()"), "1,2");
    assert_eq!(text("Object.entries({a: 1}).join()"), "a,1");
    assert_eq!(
        text("var t = Object.assign({}, {a: 1}, null, {b: 2}); t.a + t.b"),
        "3"
    );
    assert_eq!(
        text("var o = Object.setPrototypeOf({}, null); Object.getPrototypeOf(o) === null"),
        "true"
    );
    assert_eq!(
        text("var d = Object.getOwnPropertyDescriptors({a: 1}).a; [d.writable, d.value].join()"),
        "true,1"
    );
    assert_eq!(thrown("Object.create(1)").0, "TypeError");
    assert_eq!(thrown("Object.setPrototypeOf({}, 1)").0, "TypeError");
    assert_eq!(
        thrown("var a = {}; var b = Object.create(a); Object.setPrototypeOf(a, b)").0,
        "TypeError"
    );
    assert_eq!(thrown("Object.values(null)").0, "TypeError");
}

#[test]
fn bound_functions_prepend_arguments_and_fix_this() {
    assert_eq!(
        text("function f(a, b) { return this.x + a + b; } f.bind({x: 1}, 2)(3)"),
        "6"
    );
    assert_eq!(
        text("var g = Function.prototype.call.bind(Array.prototype.join); g([1, 2], '-')"),
        "1-2"
    );
    assert_eq!(
        text("function h() { return typeof this; } typeof h.bind(1)"),
        "function"
    );
    assert_eq!(
        text("var b = (function () { return 1; }).bind(); typeof Function + ':' + b()"),
        "function:1"
    );
    assert_eq!(
        text("var B = (function () {}).bind(null); typeof new B()"),
        "object"
    );
    assert_eq!(thrown("Function.prototype.bind.call({})").0, "TypeError");
}

#[test]
fn arguments_object_holds_the_call_arguments() {
    assert_eq!(
        text("function f() { return arguments.length; } f(1, 2, 3)"),
        "3"
    );
    assert_eq!(
        text("function f(a) { return arguments[1] + a; } f(1, 2)"),
        "3"
    );
    assert_eq!(
        text("function f() { return Object.prototype.toString.call(arguments); } f()"),
        "[object Arguments]"
    );
    assert_eq!(
        text("function f() { return [].slice.call(arguments).join('|'); } f(4, 5)"),
        "4|5"
    );
    assert_eq!(
        text("function f(a) { var arguments = 7; return arguments; } f(1)"),
        "7"
    );
    assert_eq!(
        text("function f() { return (() => arguments[0])(); } f(9)"),
        "9"
    );
    assert_eq!(
        text(
            "function f() { function g() { return arguments.length; } return g(1, 2) + arguments.length; } f(1)"
        ),
        "3"
    );
    assert_eq!(
        text(
            "function f() { Object.defineProperty(arguments, '0', {value: 8}); return arguments[0]; } f(1)"
        ),
        "8"
    );
    assert_eq!(
        text("function f() { return typeof arguments.callee; } f()"),
        "function"
    );
}

#[test]
fn for_in_visits_enumerable_keys_once_and_skips_deleted_ones() {
    assert_eq!(
        text("var out = ''; for (var k in {a: 1, b: 2}) { out += k; } out"),
        "ab"
    );
    assert_eq!(
        text("var out = ''; var o = {x: 1, y: 2}; for (let k in o) { out += k + o[k]; } out"),
        "x1y2"
    );
    assert_eq!(
        text(
            "var out = ''; var p = {}; Object.defineProperty(p, 'h', {value: 1}); p.v = 2; for (var k in p) { out += k; } out"
        ),
        "v"
    );
    assert_eq!(
        text(
            "function F() {} F.prototype.inh = 1; var f = new F(); f.own = 2; var out = ''; for (var k in f) { out += k; } out"
        ),
        "owninh"
    );
    assert_eq!(
        text(
            "var out = ''; var o = {a: 1, b: 2, c: 3}; for (var k in o) { if (k === 'a') { delete o.b; } out += k; } out"
        ),
        "ac"
    );
    assert_eq!(
        text("var out = ''; for (var i in [7, 8]) { out += i; } out"),
        "01"
    );
    assert_eq!(
        text("var n = 0; for (var k in null) { n++; } for (var k in undefined) { n++; } n"),
        "0"
    );
    assert_eq!(text("var last; for (last in {p: 1, q: 2}) {} last"), "q");
    assert_eq!(text("var o = {}; for (o.k in {m: 1}) {} o.k"), "m");
    assert_eq!(text("var a = []; for (a[0] in {z: 1}) {} a[0]"), "z");
    assert_eq!(
        text("var out = ''; for (var k in {a: 1}) { for (var j in {b: 1}) { out += k + j; } } out"),
        "ab"
    );
    assert_eq!(
        text(
            "var out = ''; for (var k in {a: 1, b: 2, c: 3}) { if (k === 'b') { continue; } if (k === 'c') { break; } out += k; } out"
        ),
        "a"
    );
    assert_eq!(
        text("var out = ''; for (let k in {a: 1}) { out += k; } out"),
        "a"
    );
}

#[test]
fn property_attributes_control_delete_and_reflection() {
    assert_eq!(
        text("var o = {a: 1, b: 2}; delete o.a; Object.keys(o).join()"),
        "b"
    );
    assert_eq!(
        text("var o = {a: 1}; [delete o.a, delete o.a, delete o.zz].join()"),
        "true,true,true"
    );
    assert_eq!(
        text(
            "var o = {}; Object.defineProperty(o, 'x', {value: 7}); [o.x, Object.keys(o).length, delete o.x, o.x].join()"
        ),
        "7,0,false,7"
    );
    assert_eq!(
        text(
            "var o = {}; Object.defineProperty(o, 'g', {get: function () { return 4; }, enumerable: true}); [o.g, Object.keys(o).join()].join('|')"
        ),
        "4|g"
    );
    assert_eq!(
        text(
            "var o = {}; var log = ''; Object.defineProperty(o, 'v', {set: function (x) { log = 'set' + x; }}); o.v = 3; log"
        ),
        "set3"
    );
    assert_eq!(
        text("var o = {}; Object.defineProperty(o, 'w', {value: 1, writable: true}); o.w = 2; o.w"),
        "2"
    );
    assert_eq!(
        text("var o = {}; Object.defineProperty(o, 'r', {value: 1}); o.r = 5; o.r"),
        "1"
    );
    assert_eq!(
        text(
            "var d = Object.getOwnPropertyDescriptor({x: 1}, 'x'); [d.value, d.writable, d.enumerable, d.configurable].join()"
        ),
        "1,true,true,true"
    );
    assert_eq!(
        text(
            "var d = Object.getOwnPropertyDescriptor(Math, 'PI'); [d.writable, d.enumerable, d.configurable].join()"
        ),
        "false,false,false"
    );
    assert_eq!(
        text("Object.getOwnPropertyDescriptor({}, 'nope') === undefined"),
        "true"
    );
    assert_eq!(
        text(
            "[Object.prototype.propertyIsEnumerable.call({a: 1}, 'a'), ({}).propertyIsEnumerable('toString')].join()"
        ),
        "true,false"
    );
    assert_eq!(
        text("Object.getOwnPropertyNames([1, 2]).join()"),
        "0,1,length"
    );
    assert_eq!(
        text(
            "var o = {}; Object.defineProperty(o, 'k', {value: 1}); Object.getOwnPropertyNames(o).join()"
        ),
        "k"
    );
    assert_eq!(
        text(
            "var o = {a: 1}; Object.defineProperty(o, 'a', {enumerable: false}); Object.keys(o).length"
        ),
        "0"
    );
    assert_eq!(
        text(
            "var o = {}; for (var i = 0; i < 70; i++) { o['p' + i] = i; } delete o.p5; delete o.p0; Object.keys(o).length + ':' + o.p69"
        ),
        "68:69"
    );
    assert_eq!(
        text(
            "var o = {}; for (var i = 0; i < 70; i++) { o['p' + i] = i; } delete o.p5; Object.keys(o)[4]"
        ),
        "p4"
    );
    assert_eq!(
        text("var o = {a: 1, b: 2, c: 3}; delete o.b; o.b = 9; Object.keys(o).join()"),
        "a,c,b"
    );
    assert_eq!(
        text("var a = [1, 2, 3]; delete a[1]; [a.length, Object.keys(a).join()].join('|')"),
        "3|0,2"
    );
    assert_eq!(text("var z = 1; [delete z, z].join()"), "false,1");
    assert_eq!(text("[delete notDeclared123].join()"), "true");
    assert_eq!(
        text("[delete NaN, delete Math.PI, delete [].length].join()"),
        "false,false,false"
    );
    assert_eq!(thrown("Object.defineProperty(1, 'x', {})").0, "TypeError");
    assert_eq!(
        thrown("Object.defineProperty({}, 'x', {get: 1})").0,
        "TypeError"
    );
    assert_eq!(
        thrown("var o = {}; Object.defineProperty(o, 'x', {value: 1}); Object.defineProperty(o, 'x', {value: 2})").0,
        "TypeError"
    );
}

#[test]
fn array_literal_elisions_create_holes() {
    assert_eq!(text("[1, , 3].length"), "3");
    assert_eq!(text("[, ].length"), "1");
    assert_eq!(text("[1, , ].length"), "2");
    assert_eq!(text("[, , ].length"), "2");
    assert_eq!(text("[, 1].join('|')"), "|1");
    assert_eq!(text("[1, , 3].indexOf(undefined)"), "-1");
    assert_eq!(text("[1, , 3].includes(undefined)"), "true");
    assert_eq!(text("[1, , 3].join('-')"), "1--3");
}

#[test]
fn array_search_callback_copy_and_fill_methods() {
    assert_eq!(text("[1, 2, 3, 2].lastIndexOf(2)"), "3");
    assert_eq!(text("[1, 2, 3].lastIndexOf(3, -2)"), "-1");
    assert_eq!(text("[1, 2, 3].lastIndexOf(1, -3)"), "0");
    assert_eq!(text("[NaN].lastIndexOf(NaN)"), "-1");
    assert_eq!(text("[1, 2, 3, 4].find(x => x > 2)"), "3");
    assert_eq!(text("[1, 2, 3, 4].findIndex(x => x > 2)"), "2");
    assert_eq!(text("[1, 2, 3, 4].findLast(x => x < 3)"), "2");
    assert_eq!(text("[1, 2, 3, 4].findLastIndex(x => x < 3)"), "1");
    assert_eq!(text("[1].findIndex(() => false)"), "-1");
    assert_eq!(text("[1, 2].concat(3, [4, [5]]).length"), "5");
    assert_eq!(text("[1, 2].concat(3, [4, [5]]).join('|')"), "1|2|3|4|5");
    assert_eq!(text("[1, 2, 3, 4].slice(1, -1).join()"), "2,3");
    assert_eq!(text("[1, 2, 3].slice(-2).join()"), "2,3");
    assert_eq!(text("[1, 2, 3].fill(7, 1).join()"), "1,7,7");
    assert_eq!(text("Array.of(4, 5).join()"), "4,5");
    assert_eq!(text("Array.of().length"), "0");
    assert_eq!(
        text("Object.prototype.isPrototypeOf.call(Array.prototype, [])"),
        "true"
    );
    assert_eq!(text("Object.prototype.isPrototypeOf(1)"), "false");
    assert_eq!(text("({}).toLocaleString()"), "[object Object]");
}

#[test]
fn switch_rejects_continue_outside_a_loop() {
    for source in [
        "switch (1) { case 1: continue; }",
        "switch (1) { default: default: }",
    ] {
        match runtime().eval(source) {
            Err(EvalError::Source(error)) => {
                assert_eq!(error.kind, SourceErrorKind::Syntax, "{source}")
            }
            other => panic!("{source}\n=> expected a syntax error, got {other:?}"),
        }
    }
}

#[test]
fn strings_coercion_and_comparison() {
    assert_eq!(text("'a' + 1 + 2"), "a12");
    assert_eq!(text("1 + 2 + 'a'"), "3a");
    assert_eq!(text("'abc'.length"), "3");
    assert_eq!(text("'abc'[1]"), "b");
    assert_eq!(
        eval("'a' < 'b' && 'B' < 'a' && '10' < '9' && 10 > 9"),
        Completion::Bool(true)
    );
    assert_eq!(text("'€'.length + '€'.charCodeAt(0)"), "8365");
    assert_eq!(
        text("'hello world'.slice(-5) + 'hello'.indexOf('l')"),
        "world2"
    );
    assert_eq!(
        text("String(null) + String(undefined) + String(true) + String(1e21)"),
        "nullundefinedtrue1e+21"
    );
    assert_eq!(text("Number('  0x10 ') + Number('') + +'3'"), "19");
}

#[test]
fn equality_semantics() {
    assert_eq!(eval("NaN === NaN"), Completion::Bool(false));
    assert_eq!(eval("0 === -0"), Completion::Bool(true));
    assert_eq!(
        eval("null == undefined && null !== undefined"),
        Completion::Bool(true)
    );
    assert_eq!(
        eval("'1' == 1 && true == 1 && !(null == 0)"),
        Completion::Bool(true)
    );
    assert_eq!(eval("'ab' === 'a' + 'b'"), Completion::Bool(true));
    assert_eq!(eval("({}) == '[object Object]'"), Completion::Bool(true));
    assert_eq!(
        eval("const o = {}; o === o && o !== {}"),
        Completion::Bool(true)
    );
}

#[test]
fn closures_capture_and_share_bindings() {
    assert_eq!(
        text(
            "function counter() { let n = 0; return () => ++n; } const c = counter(); c(); c(); c()"
        ),
        "3"
    );
    assert_eq!(
        text(
            "function make() { var x = 1; function get() { return x; } x = 5; return get; } make()()"
        ),
        "5"
    );
    assert_eq!(
        text(
            "function outer(a) { return function (b) { return function (c) { return a + b + c; }; }; } outer(1)(2)(3)"
        ),
        "6"
    );
}

#[test]
fn let_bindings_are_fresh_per_loop_iteration() {
    assert_eq!(
        text(
            "const fs = []; for (let i = 0; i < 3; i++) { fs.push(() => i); } fs[0]() + fs[1]() + fs[2]()"
        ),
        "3"
    );
    assert_eq!(
        text(
            "var fs = []; for (var i = 0; i < 3; i++) { fs.push(function () { return i; }); } fs[0]() + fs[1]()"
        ),
        "6"
    );
    assert_eq!(
        text(
            "const out = []; for (let i = 0; i < 3; i++) { let j = i * 2; out.push(() => j); } out[2]()"
        ),
        "4"
    );
}

#[test]
fn hoisting_and_temporal_dead_zone() {
    assert_eq!(
        text("typeof hoisted; function hoisted() {} typeof hoisted"),
        "function"
    );
    assert_eq!(
        text("function f() { return v; var v = 1; } String(f())"),
        "undefined"
    );
    let (name, message) = thrown("function f() { return x; } f(); let x = 1;");
    assert_eq!(name, "ReferenceError");
    assert!(message.contains("before initialization"), "{message}");
    let (name, _) = thrown("{ x = 2; let x; }");
    assert_eq!(name, "ReferenceError");
    let (name, message) = thrown("const k = 1; k = 2;");
    assert_eq!(name, "TypeError");
    assert_eq!(message, "Assignment to constant variable.");
    let (name, message) = thrown("missingName");
    assert_eq!(name, "ReferenceError");
    assert_eq!(message, "missingName is not defined");
    assert_eq!(text("typeof missingName"), "undefined");
}

#[test]
fn objects_prototypes_and_constructors() {
    assert_eq!(
        text("const o = { a: 1, 'b': 2, ['c'.length]: 3 }; o.a + o.b + o[1]"),
        "6"
    );
    assert_eq!(
        text(
            "function P(x) { this.x = x; } P.prototype.twice = function () { return this.x * 2; }; new P(21).twice()"
        ),
        "42"
    );
    assert_eq!(
        eval(
            "function A() {} const a = new A(); a instanceof A && a instanceof Object && !(a instanceof Array)"
        ),
        Completion::Bool(true)
    );
    assert_eq!(
        text(
            "const proto = { greet() { return 'hi ' + this.name; } }; const o = Object(); o.name = 'x'; proto.greet.call(o)"
        ),
        "hi x"
    );
    assert_eq!(
        eval("'x' in { x: 1 } && !('y' in { x: 1 }) && 'toString' in {}"),
        Completion::Bool(true)
    );
    assert_eq!(
        eval("({ a: 1 }).hasOwnProperty('a') && !({}).hasOwnProperty('toString')"),
        Completion::Bool(true)
    );
    assert_eq!(
        text("function C() { return { replaced: true }; } String(new C().replaced)"),
        "true"
    );
    assert_eq!(
        text("const o = {}; for (let i = 0; i < 200; i++) { o['k' + i] = i; } o.k150 + o['k7']"),
        "157"
    );
}

#[test]
fn arrays() {
    assert_eq!(
        text("const a = [1, 2, 3]; a.push(4, 5); a.length + a[4]"),
        "10"
    );
    assert_eq!(text("const a = [1, 2, 3]; a.pop() + a.length"), "5");
    assert_eq!(
        text("[1, 'x', null, undefined, [2, 3]].join('-')"),
        "1-x---2,3"
    );
    assert_eq!(text("String([1, 2])"), "1,2");
    assert_eq!(
        text("const a = []; a[3] = 'd'; a.length + String(a[1])"),
        "4undefined"
    );
    assert_eq!(
        text("const a = [1, 2, 3, 4]; a.length = 2; a.join()"),
        "1,2"
    );
    assert_eq!(text("new Array(3).length + Array(1, 2).length"), "5");
    assert_eq!(text("[5, 6, 7].indexOf(7)"), "2");
}

#[test]
fn array_to_string_looks_up_join_and_falls_back_to_object_tag() {
    assert_eq!(
        text("const a = [1]; a.join = () => 'custom'; a.toString()"),
        "custom"
    );
    assert_eq!(
        text("const a = [1]; a.join = 0; a.toString()"),
        "[object Array]"
    );
    assert_eq!(
        text("Array.prototype.toString.call({join() { return 'borrowed'; }})"),
        "borrowed"
    );
    assert_eq!(
        text("Array.prototype.toString.call({join: 3})"),
        "[object Object]"
    );
    assert_eq!(
        text("Array.prototype.toString.call('abc')"),
        "[object String]"
    );
}

#[test]
fn array_index_of_and_join_see_inherited_elements() {
    assert_eq!(
        text("Array.prototype[1] = 42; const a = new Array(2); a[0] = 3; a.indexOf(42)"),
        "1"
    );
    assert_eq!(
        text("Array.prototype[1] = 42; const a = new Array(2); a[0] = 3; a.join('|')"),
        "3|42"
    );
    assert_eq!(text("const a = new Array(2); a.indexOf(undefined)"), "-1");
}

#[test]
fn array_join_handles_cycles_and_coercion_order() {
    assert_eq!(text("const a = []; a.push(a); a.join()"), "");
    assert_eq!(
        text("const a = [1]; a.push(a); a.push(3); a.join('|')"),
        "1||3"
    );
    assert_eq!(text("const a = []; const b = [a]; a.push(b); a.join()"), "");
    assert_eq!(
        text("const a = [1]; a.join({toString() { a.push(2); return '|'; }})"),
        "1"
    );
}

#[test]
fn array_join_bounds_temporary_output_to_the_heap_limit() {
    let limit = 256 * 1024;
    let mut runtime = Runtime::new(Limits {
        heap_bytes: limit,
        ..Limits::default()
    })
    .expect("runtime starts");
    let separator = "x".repeat(240);
    let source = format!("new Array(1000).join('{separator}')");
    assert_eq!(runtime.eval(&source), Err(EvalError::OutOfMemory));
    assert!(runtime.heap_stats().used_bytes <= limit);
    // An uncatchable OOM in a native builtin must not leave the join guard active.
    assert_eq!(
        runtime.eval("[1, 2].join()"),
        Ok(Completion::String("1,2".into()))
    );
}

#[test]
fn cached_array_length_tracks_mutations_without_becoming_a_slot() {
    assert_eq!(
        text(
            "const a = []; let sum = 0; for (let i = 0; i < 60; i++) { a.push(i); sum += a.length; } sum"
        ),
        "1830"
    );
    assert_eq!(
        text(
            "const a = [1, 2, 3]; function length(o) { return o.length; } const before = length(a); a.length = 1; before + ':' + length(a)"
        ),
        "3:1"
    );
    assert_eq!(
        text(
            "function length(o) { return o.length; } const a = [1]; const b = {length: 9}; length(a) + length(b) + length(a)"
        ),
        "11"
    );
    assert_eq!(
        text(
            "function length(o) { return o.length; } const b = {length: 9}; const a = [1, 2]; length(b) + length(a)"
        ),
        "11"
    );
    let mut runtime = runtime();
    assert_eq!(
        runtime.eval("var a = [1]; function arrayLength() { return a.length; } arrayLength()"),
        Ok(Completion::Number(1.0))
    );
    runtime.collect_garbage();
    assert_eq!(
        runtime.eval("a.push(2); arrayLength()"),
        Ok(Completion::Number(2.0))
    );
}

#[test]
fn standard_array_inspection_and_search_helpers() {
    assert_eq!(
        text(
            "[Array.isArray([]), Array.isArray(Array.prototype), Array.isArray({length: 0}), Array.isArray('a')].join()"
        ),
        "true,true,false,false"
    );
    assert_eq!(
        text(
            "const a = new Array(3); [a.includes(undefined), a.indexOf(undefined), a.at(0), a.at(-1)].join('|')"
        ),
        "true|-1||"
    );
    assert_eq!(
        text(
            "[NaN, -0, 2].includes(NaN) + ':' + [NaN, -0, 2].includes(0) + ':' + [1, 2, 3].includes(2, 2)"
        ),
        "true:true:false"
    );
    assert_eq!(text("[5, 6, 7].at(-1) + [5, 6, 7].at(-3)"), "12");
    assert_eq!(text("[5, 6, 7].at(-4)"), "undefined");
    assert_eq!(
        text("Array.prototype[1] = 42; const a = new Array(2); a.includes(42) && a.at(1) === 42"),
        "true"
    );
}

#[test]
fn standard_string_search_and_repeat_helpers() {
    assert_eq!(
        text(
            "['abcdef'.includes('cd'), 'abcdef'.includes('cd', 3), 'abcdef'.startsWith('bc', 1), 'abcdef'.endsWith('cd', 4)].join()"
        ),
        "true,false,true,true"
    );
    assert_eq!(
        text(
            "['abc'.includes('', Infinity), 'abc'.startsWith('', Infinity), 'abc'.endsWith('', -1)].join()"
        ),
        "true,true,true"
    );
    assert_eq!(
        text("'ab'.repeat(3) + ':' + ''.repeat(100000000)"),
        "ababab:"
    );
    assert_eq!(text("'\\uD800'.repeat(2).length"), "2");
    assert_eq!(thrown("'abc'.repeat(-1)").0, "RangeError");
    assert_eq!(thrown("'abc'.repeat(Infinity)").0, "RangeError");
}

#[test]
fn standard_number_predicates_and_math_helpers() {
    assert_eq!(
        text(
            "[Number.isFinite(2), Number.isFinite('2'), Number.isNaN(NaN), Number.isNaN('x'), Number.isInteger(-0), Number.isInteger(3.5)].join()"
        ),
        "true,false,true,false,true,false"
    );
    assert_eq!(
        text(
            "[Number.isSafeInteger(9007199254740991), Number.isSafeInteger(9007199254740992), Number.MAX_SAFE_INTEGER, Number.MIN_SAFE_INTEGER].join()"
        ),
        "true,false,9007199254740991,-9007199254740991"
    );
    assert_eq!(text("Math.trunc(-1.8) + Math.sign(-3)"), "-2");
    assert_eq!(text("1 / Math.trunc(-0.5)"), "-Infinity");
    assert_eq!(text("1 / Math.sign(-0)"), "-Infinity");
    assert_eq!(text("Math.exp(0) + Math.log(1)"), "1");
}

#[test]
fn boolean_global_is_finite_and_unicode_string_helpers() {
    assert_eq!(
        text(
            "[Boolean(0), Boolean('0'), Boolean({}), Boolean(null), isFinite('7'), isFinite(Infinity)].join()"
        ),
        "false,true,true,false,true,false"
    );
    assert_eq!(
        text("String.fromCharCode(65, 66, 67) + String.fromCodePoint(68)"),
        "ABCD"
    );
    assert_eq!(text("String.fromCharCode(-1).charCodeAt(0)"), "65535");
    assert_eq!(text("String.fromCharCode(0xD800).length"), "1");
    assert_eq!(text("String.fromCodePoint(0x1F600).length"), "2");
    assert_eq!(
        text("String.fromCodePoint(0x1F600).codePointAt(0)"),
        "128512"
    );
    assert_eq!(
        text("String.fromCodePoint(0x1F600).codePointAt(1)"),
        "56832"
    );
    assert_eq!(text("'ABC'.at(-1) + 'ABC'.at(-3)"), "CA");
    assert_eq!(text("'ABC'.at(-4)"), "undefined");
    assert_eq!(thrown("String.fromCodePoint(-1)").0, "RangeError");
    assert_eq!(text("String.fromCodePoint(0xD800).charCodeAt(0)"), "55296");
    assert_eq!(text("String.fromCharCode(NaN).charCodeAt(0)"), "0");
    assert_eq!(thrown("String.fromCodePoint(0x110000)").0, "RangeError");
    assert_eq!(thrown("String.fromCodePoint(NaN)").0, "RangeError");
}

#[test]
fn generic_array_search_and_function_apply() {
    assert_eq!(
        text("Array.prototype.includes.call({0: 'a', length: 1}, 'a')"),
        "true"
    );
    assert_eq!(text("Array.prototype.includes.call('abc', 'b')"), "true");
    assert_eq!(
        text("Array.prototype.at.call({2: 'z', length: 3}, -1)"),
        "z"
    );
    assert_eq!(
        text("function add(a, b) { return a + b; } add.apply(null, [2, 3])"),
        "5"
    );
    assert_eq!(text("Math.max.apply(null, [3, 7, 4])"), "7");
    assert_eq!(
        text(
            "function f(x, y) { return this.z + x + y; } f.apply({z: 2}, {0: 10, 1: 20, length: 2})"
        ),
        "32"
    );
    assert_eq!(
        text("function f(x) { return x; } String(f.apply(null, null))"),
        "undefined"
    );
    assert_eq!(
        thrown("(function () {}).apply.call({}, null, [])").0,
        "TypeError"
    );
    assert_eq!(
        thrown("function f() {} f.apply(null, 'abc')").0,
        "TypeError"
    );
    assert_eq!(
        text("const a = [1]; const x = {valueOf() {a.push(2); return 0;}}; a.includes(2, x)"),
        "false"
    );
    assert_eq!(
        text("Array.prototype.includes.call({length: 2}, undefined)"),
        "true"
    );
}

#[test]
fn object_has_own_and_same_value() {
    assert_eq!(
        text(
            "[Object.hasOwn({x: 1}, 'x'), Object.hasOwn({}, 'toString'), Object.hasOwn('abc', 1), Object.hasOwn('abc', 'length')].join()"
        ),
        "true,false,true,true"
    );
    assert_eq!(
        text(
            "[Object.is(NaN, NaN), Object.is(0, -0), Object.is(-0, -0), Object.is('ab', 'a' + 'b'), Object.is({}, {})].join()"
        ),
        "true,false,true,true,false"
    );
    assert_eq!(thrown("Object.hasOwn(null, 'x')").0, "TypeError");
}

#[test]
fn this_binding_rules() {
    assert_eq!(
        eval("function f() { return this; } f() === globalThis"),
        Completion::Bool(true)
    );
    assert_eq!(
        text("const o = { v: 7, m() { return [1].indexOf(1) + this.v; } }; o.m()"),
        "7"
    );
    assert_eq!(
        text("const o = { v: 3, m() { const g = () => this.v; return g(); } }; o.m()"),
        "3"
    );
    assert_eq!(text("this === globalThis"), "true");
}

#[test]
fn named_function_expressions_bind_themselves() {
    assert_eq!(
        text("const fact = function f(n) { return n <= 1 ? 1 : n * f(n - 1); }; fact(10)"),
        "3628800"
    );
    assert_eq!(
        text("const g = function h() { return typeof h; }; g() + typeof h"),
        "functionundefined"
    );
}

#[test]
fn control_flow_labels_and_exceptions() {
    assert_eq!(
        text(
            "let s = 0; outer: for (let i = 0; i < 5; i++) { for (let j = 0; j < 5; j++) { if (j === 3) continue outer; if (i === 3) break outer; s += j; } } s"
        ),
        "9"
    );
    assert_eq!(text("let n = 0; do { n++; } while (n < 10); n"), "10");
    assert_eq!(
        text("let i = 0; while (true) { if (++i > 4) break; } i"),
        "5"
    );
    assert_eq!(
        text(
            "function f() { try { throw new Error('boom'); } catch (e) { return e.message + ':' + e.name; } } f()"
        ),
        "boom:Error"
    );
    assert_eq!(
        text(
            "let log = ''; try { try { null.x; } catch (e) { log += e.name; throw 'again'; } } catch (e) { log += ':' + e; } log"
        ),
        "TypeError:again"
    );
    assert_eq!(
        text("function thrower() { throw 7; } try { thrower(); } catch (e) { e * 6 }"),
        "42"
    );
    assert_eq!(
        text(
            "const fs = []; for (let i = 0; i < 3; i++) { try { if (i === 1) throw i; fs.push(() => i); } catch (e) { fs.push(() => 10); } } fs[0]() + fs[1]() + fs[2]()"
        ),
        "12"
    );
    let (name, message) = thrown("throw new TypeError('bad')");
    assert_eq!((name.as_str(), message.as_str()), ("TypeError", "bad"));
    assert_eq!(text("String(new RangeError('r'))"), "RangeError: r");
    let (name, message) = thrown("undefined.x");
    assert_eq!(name, "TypeError");
    assert!(message.contains("reading 'x'"), "{message}");
    let (name, _) = thrown("(1)()");
    assert_eq!(name, "TypeError");
}

#[test]
fn to_primitive_calls_script_methods() {
    assert_eq!(text("const o = { valueOf() { return 40; } }; o + 2"), "42");
    assert_eq!(
        text("const o = { toString() { return 'S'; } }; 'x' + o"),
        "xS"
    );
    assert_eq!(text("const o = { valueOf() { return 1; } }; o < 2"), "true");
    let (name, _) =
        thrown("const o = { valueOf() { return {}; }, toString() { return {}; } }; o + 1");
    assert_eq!(name, "TypeError");
}

#[test]
fn math_builtins() {
    assert_eq!(
        text("Math.floor(-1.5) + Math.ceil(1.2) + Math.abs(-3) + Math.sqrt(16)"),
        "7"
    );
    assert_eq!(text("Math.max(1, 5, 3) - Math.min(4, -2)"), "7");
    assert_eq!(
        text("Math.round(2.5) + Math.round(-2.5) + Math.pow(2, 8)"),
        "257"
    );
    assert_eq!(text("1 / Math.round(-0.4)"), "-Infinity");
    assert_eq!(text("1 / Math.round(-0.5)"), "-Infinity");
    assert_eq!(text("String(Math.max())"), "-Infinity");
}

#[test]
fn globals_persist_across_evaluations() {
    let mut runtime = runtime();
    runtime
        .eval("var counter = 1; function bump() { counter++; return counter; }")
        .expect("define");
    assert_eq!(
        runtime.eval("bump(); bump()").expect("call"),
        Completion::Number(3.0)
    );
    assert_eq!(
        runtime.eval("counter").expect("read"),
        Completion::Number(3.0)
    );
    runtime
        .eval("implicitGlobal = 'yes'")
        .expect("sloppy assignment");
    assert_eq!(
        runtime.eval("globalThis.implicitGlobal").expect("read"),
        Completion::String("yes".into())
    );
}

#[test]
fn source_errors_are_deterministic() {
    let mut runtime = runtime();
    for (source, kind) in [
        ("let = ;", SourceErrorKind::Syntax),
        ("let a; let a;", SourceErrorKind::Syntax),
        ("break;", SourceErrorKind::Syntax),
        (
            "function f() { for await (x of y) {} }",
            SourceErrorKind::Syntax,
        ),
        ("x => { yield 1 }", SourceErrorKind::Syntax),
    ] {
        match runtime.eval(source) {
            Err(EvalError::Source(error)) => assert_eq!(error.kind, kind, "{source}"),
            other => panic!("{source} => {other:?}"),
        }
    }
    assert_eq!(
        runtime.eval("1 + 1").expect("still usable"),
        Completion::Number(2.0)
    );
}

#[test]
fn nullish_coalescing_requires_parentheses_when_mixed_with_boolean_logic() {
    for source in [
        "1 ?? 2 || 3",
        "1 || 2 ?? 3",
        "1 && 2 ?? 3",
        "1 ?? 2 && 3",
        "null ?? false || true",
        "false || null ?? true",
    ] {
        assert!(
            matches!(
                runtime().eval(source),
                Err(EvalError::Source(error)) if error.kind == SourceErrorKind::Syntax
            ),
            "{source}"
        );
    }
    for (source, expected) in [
        ("(null ?? false) || true", "true"),
        ("null ?? (false || true)", "true"),
        ("false && (null ?? true)", "false"),
        ("false || (null ?? true)", "true"),
        ("null ?? (false && true)", "false"),
        ("(null ?? false) && true", "false"),
        ("null ?? undefined ?? 7", "7"),
    ] {
        assert_eq!(text(source), expected, "{source}");
    }
}

#[test]
fn string_literal_object_keys_keep_lone_utf16_surrogates() {
    assert_eq!(text("const o = {'\\uD800': 42}; o['\\uD800']"), "42");
    assert_eq!(
        text("const o = {'\\uD800': 42}; o.hasOwnProperty('\\uD800')"),
        "true"
    );
    assert_eq!(
        text("const o = {'\\uD800': 42}; o['\\uFFFD'] === undefined"),
        "true"
    );
    assert_eq!(
        text("const o = {'\\uD800': 42}; o['\\uDC00'] === undefined"),
        "true"
    );
}

#[test]
fn object_shorthand_requires_an_identifier_reference() {
    assert_eq!(text("const x = 7; ({x}).x"), "7");
    for source in [
        "const o = {'x'};",
        "const o = {42};",
        "const o = {true};",
        "const o = {['x']};",
    ] {
        assert!(
            matches!(
                runtime().eval(source),
                Err(EvalError::Source(error)) if error.kind == SourceErrorKind::Syntax
            ),
            "{source}"
        );
    }
}

#[test]
fn object_to_string_tags_primitive_receivers() {
    assert_eq!(
        text("Object.prototype.toString.call('hi')"),
        "[object String]"
    );
    assert_eq!(
        text("Object.prototype.toString.call(42)"),
        "[object Number]"
    );
    assert_eq!(
        text("Object.prototype.toString.call(true)"),
        "[object Boolean]"
    );
    assert_eq!(
        text("Object.prototype.toString.call(null)"),
        "[object Null]"
    );
    assert_eq!(
        text("Object.prototype.toString.call(undefined)"),
        "[object Undefined]"
    );
}

#[test]
fn instruction_budget_interrupts_and_runtime_recovers() {
    let mut runtime = Runtime::new(Limits {
        tick_budget: 100_000,
        ..Limits::default()
    })
    .expect("runtime");
    assert_eq!(
        runtime.eval("while (true) {}"),
        Err(EvalError::Interrupted(InterruptReason::Budget))
    );
    assert_eq!(
        runtime.eval("try { for (;;) {} } catch (e) { 'caught' }"),
        Err(EvalError::Interrupted(InterruptReason::Budget))
    );
    assert_eq!(
        runtime.eval("6 * 7").expect("recovers"),
        Completion::Number(42.0)
    );
}

#[test]
fn boxed_primitives_wrap_and_unwrap() {
    assert_eq!(text("typeof new Number(1)"), "object");
    assert_eq!(text("new Number(1) + 1"), "2");
    assert_eq!(text("new Number(1).valueOf()"), "1");
    assert_eq!(text("Number(new Number(7))"), "7");
    assert_eq!(text("new String('ab').length"), "2");
    assert_eq!(text("new String('ab').toUpperCase()"), "AB");
    assert_eq!(text("new String('ab').charAt(1)"), "b");
    assert_eq!(text("new Number(1.5).toFixed(1)"), "1.5");
    assert_eq!(text("new String('ab')[1]"), "b");
    assert_eq!(text("String(new String('ab')[5])"), "undefined");
    assert_eq!(text("Object.keys(new String('ab')).join()"), "0,1");
    assert_eq!(
        text("Object.getOwnPropertyNames(new String('ab')).join()"),
        "0,1,length"
    );
    assert_eq!(text("'1' in new String('ab')"), "true");
    assert_eq!(text("new String('ab').hasOwnProperty(1)"), "true");
    assert_eq!(
        text("Object.getOwnPropertyDescriptor(new String('ab'), 0).value"),
        "a"
    );
    assert_eq!(text("String(new String('x'))"), "x");
    assert_eq!(text("new String('x') + 'y'"), "xy");
    assert_eq!(text("Object('a') == 'a'"), "true");
    assert_eq!(text("new String().length"), "0");
    assert_eq!(text("new String(5).valueOf()"), "5");
    assert_eq!(text("new Boolean(false) ? 1 : 2"), "1");
    assert_eq!(text("new Boolean(false).valueOf()"), "false");
    assert_eq!(text("Boolean(new Boolean(false))"), "true");
    assert_eq!(
        text("Object.prototype.toString.call(new String(''))"),
        "[object String]"
    );
    assert_eq!(
        text("Object.prototype.toString.call(new Boolean(true))"),
        "[object Boolean]"
    );
    assert_eq!(
        text("Object.prototype.toString.call(Object(1))"),
        "[object Number]"
    );
    assert_eq!(text("Object(1) instanceof Number"), "true");
    assert_eq!(text("Object(null) === null"), "false");
    assert_eq!(text("Boolean.prototype.valueOf()"), "false");
    assert_eq!(text("Boolean.prototype.toString()"), "false");
    assert_eq!(text("Number.prototype.toString()"), "0");
    assert_eq!(text("String.prototype.length"), "0");
    assert_eq!(text("String.prototype.toString()"), "");
    assert_eq!(
        text("Object.prototype.toString.call(Number.prototype)"),
        "[object Number]"
    );
}

#[test]
fn number_prototype_to_string_and_to_fixed() {
    assert_eq!(text("(255).toString(16)"), "ff");
    assert_eq!(text("(-255).toString(2)"), "-11111111");
    assert_eq!(text("(0.5).toString(2)"), "0.1");
    assert_eq!(text("(12345).toString(36)"), "9ix");
    assert_eq!(text("(-7).toString()"), "-7");
    assert_eq!(text("(0/0).toString(2)"), "NaN");
    assert_eq!(text("(1).toString(2)"), "1");
    assert_eq!(text("Number.prototype.toString.call(new Number(1))"), "1");
    assert_eq!(text("(3.14159).toFixed(2)"), "3.14");
    assert_eq!(text("(1.005).toFixed(2)"), "1.00");
    assert_eq!(text("(2.5).toFixed(0)"), "3");
    assert_eq!(text("(-1.5).toFixed(0)"), "-2");
    assert_eq!(text("(0.5).toFixed(0)"), "1");
    assert_eq!(text("(0).toFixed(2)"), "0.00");
    assert_eq!(text("(-0).toFixed(2)"), "0.00");
    assert_eq!(text("(-0.0000001).toFixed(2)"), "-0.00");
    assert_eq!(text("(99.995).toFixed(2)"), "100.00");
    assert_eq!(text("(123.456).toFixed(10)"), "123.4560000000");
    assert_eq!(text("(1e20).toFixed(2)"), "100000000000000000000.00");
    assert_eq!(text("(1e21).toFixed(2)"), "1e+21");
    assert_eq!(text("(0/0).toFixed(2)"), "NaN");
    for (source, name) in [
        ("Number.prototype.toFixed.call('1', 2)", "TypeError"),
        ("Number.prototype.toString.call('1')", "TypeError"),
        ("Number.prototype.valueOf.call(true)", "TypeError"),
        ("Boolean.prototype.valueOf.call(new Number(1))", "TypeError"),
        ("String.prototype.toString.call(new Number(1))", "TypeError"),
        ("(1).toString(1)", "RangeError"),
        ("(1).toFixed(101)", "RangeError"),
    ] {
        assert_eq!(thrown(source).0, name, "{source}");
    }
}

#[test]
fn array_callback_methods() {
    assert_eq!(text("[1, 2, 3].map(x => x * 2).join()"), "2,4,6");
    assert_eq!(text("[1, 2, 3, 4].filter(x => x % 2).join()"), "1,3");
    assert_eq!(text("[1, 2, 3].reduce((a, b) => a + b)"), "6");
    assert_eq!(text("[1, 2, 3].reduce((a, b) => a + b, 10)"), "16");
    assert_eq!(
        text("[1, 2, 3].reduceRight((a, b) => a + ',' + b)"),
        "3,2,1"
    );
    assert_eq!(text("[1, , 3].map(x => x * 2).length"), "3");
    assert_eq!(text("String(2 in [1, , 3].map(x => x * 2))"), "true");
    assert_eq!(
        text(
            "var out = []; [5, 6].forEach((v, i, arr) => out.push(v + i + arr.length)); out.join()"
        ),
        "7,9"
    );
    assert_eq!(text("[1, 2, 3].some(x => x > 2)"), "true");
    assert_eq!(text("[1, 2, 3].every(x => x > 0)"), "true");
    assert_eq!(text("[1, 2, 3].every(x => x < 2)"), "false");
    assert_eq!(text("[].every(x => false)"), "true");
    assert_eq!(text("[].some(x => true)"), "false");
    assert_eq!(
        text("[1].map(function () { return this.v; }, { v: 9 }).join()"),
        "9"
    );
    assert_eq!(text("[1, , 3].reduce((a, b) => a + b)"), "4");
    assert_eq!(text("[, , 5].reduce((a, b) => a + b)"), "5");
    assert_eq!(
        text("[, 2, , 4].reduceRight((a, b) => a * 10 + b, 0)"),
        "42"
    );
    assert_eq!(
        text("[1, 2, 3].reduce((a, b, i, arr) => a + i + arr.length, 0)"),
        "12"
    );
    assert_eq!(text("[3, 4].filter(() => true).length"), "2");
    for source in [
        "[].reduce((a, b) => a)",
        "[, ].reduce((a, b) => a)",
        "[1].forEach(1)",
        "[1].map()",
        "[1].some({})",
        "var a = [1]; a.constructor = null; a.map(x => x)",
        "var a = [1]; a.constructor = 'string'; a.filter(x => x)",
    ] {
        assert_eq!(thrown(source).0, "TypeError", "{source}");
    }
}

#[test]
fn number_constants() {
    assert_eq!(
        text("String(Number.POSITIVE_INFINITY) + ' ' + Number.NEGATIVE_INFINITY"),
        "Infinity -Infinity"
    );
    assert_eq!(
        text("String(Number.MAX_VALUE) + ' ' + Number.MIN_VALUE + ' ' + Number.EPSILON"),
        "1.7976931348623157e+308 5e-324 2.220446049250313e-16"
    );
    assert_eq!(text("Number.NaN !== Number.NaN"), "true");
    assert_eq!(text("Boolean(Number.POSITIVE_INFINITY)"), "true");
}

#[test]
fn array_generic_receivers_and_mutators() {
    assert_eq!(
        text("Array.prototype.indexOf.call({0: 'a', 1: 'b', length: 2}, 'b')"),
        "1"
    );
    assert_eq!(
        text("var o = {length: 1, 0: 'x'}; Array.prototype.push.call(o, 'y'); o.length + o[1]"),
        "2y"
    );
    assert_eq!(
        text("var o = {length: 2, 0: 'x', 1: 'y'}; Array.prototype.pop.call(o) + ' ' + o.length"),
        "y 1"
    );
    assert_eq!(
        text("Array.prototype.join.call({length: 3, 0: 'a', 2: 'c'}, '-')"),
        "a--c"
    );
    assert_eq!(text("Array.prototype.join.call('abc', '+')"), "a+b+c");
    assert_eq!(
        text(
            "var a = [1, 2, 3, 4, 5]; var r = a.splice(1, 2, 'x', 'y', 'z'); a.join() + ' | ' + r.join()"
        ),
        "1,x,y,z,4,5 | 2,3"
    );
    assert_eq!(
        text("var a = [1, 2, 3, 4]; var r = a.splice(1); a.join() + ' | ' + r.join()"),
        "1 | 2,3,4"
    );
    assert_eq!(
        text("var a = [1, 2, 3]; var r = a.splice(-2, 1); a.join() + ' | ' + r.join()"),
        "1,3 | 2"
    );
    assert_eq!(
        text("var a = [1, 2, 3]; a.splice(1, 0, 'q'); a.join()"),
        "1,q,2,3"
    );
    assert_eq!(text("var a = [5, 1, 10]; a.sort(); a.join()"), "1,10,5");
    assert_eq!(
        text("var a = [5, 1, 10]; a.sort((x, y) => x - y); a.join()"),
        "1,5,10"
    );
    assert_eq!(
        text(
            "var a = ['b', undefined, 'a', , 'c']; a.sort(); a.length + ':' + a.join() + ':' + (3 in a) + (4 in a)"
        ),
        "5:a,b,c,,:truefalse"
    );
    assert_eq!(text("[10, 9, 1].sort().join()"), "1,10,9");
    assert_eq!(text("var a = [3, 1, 2]; a.reverse().join()"), "2,1,3");
    assert_eq!(
        text("var a = [1, , 3]; a.reverse(); (0 in a) + ' ' + (1 in a) + ' ' + a[0] + a[2]"),
        "true false 31"
    );
    assert_eq!(
        text("var a = [1, 2, 3]; a.shift() + ' ' + a.join()"),
        "1 2,3"
    );
    assert_eq!(
        text("var a = [1, 2, 3]; a.unshift(0, 0.5) + ' ' + a.join()"),
        "5 0,0.5,1,2,3"
    );
    assert_eq!(
        text("var a = [1, 2, 3, 4, 5]; a.copyWithin(0, 3).join()"),
        "4,5,3,4,5"
    );
    assert_eq!(
        text("var a = [1, 2, 3, 4, 5]; a.copyWithin(1, 0, 3).join()"),
        "1,1,2,3,5"
    );
    assert_eq!(
        text("var a = [1, 2, 3]; a.copyWithin(-2, -1, 0).join()"),
        "1,2,3"
    );
    assert_eq!(
        text("Array.prototype.reverse.call({length: 2, 0: 'a', 1: 'b'})[0]"),
        "b"
    );
    assert_eq!(
        text(
            "var o = {length: 3, 0: 'a', 1: 'b', 2: 'c'}; Array.prototype.shift.call(o) + ' ' + o.length + ' ' + o[0]"
        ),
        "a 2 b"
    );
    assert_eq!(
        text("Array.prototype.sort.call({length: 2, 0: 'b', 1: 'a'})[0]"),
        "a"
    );
    assert_eq!(
        text(
            "var s = []; for (var i = 0; i < 20; i++) s.push({k: i % 3, i: i}); s.sort((a, b) => a.k - b.k); s.map(x => x.i).join()"
        ),
        "0,3,6,9,12,15,18,1,4,7,10,13,16,19,2,5,8,11,14,17"
    );
    for source in [
        "Array.prototype.sort.call([], 1)",
        "Array.prototype.shift.call(null)",
    ] {
        assert_eq!(thrown(source).0, "TypeError", "{source}");
    }
}

#[test]
fn function_prototype_array_species_and_number_formats() {
    assert_eq!(
        text(
            "var d = Object.getOwnPropertyDescriptor(Array, Symbol.species); [typeof d.get, d.get.name, String(Array[Symbol.species] === Array), String(d.enumerable), String(d.configurable)].join('|')"
        ),
        "function|get [Symbol.species]|true|false|true"
    );
    assert_eq!(
        text(
            "Function.prototype.toString.call(Math.max) + '|' + String(Function.prototype.name === '') + '|' + Function.prototype.length"
        ),
        "function max() { [native code] }|true|0"
    );
    assert_eq!(
        text(
            "[(123.456).toExponential(2), (2.5).toExponential(0), (0.00015).toExponential(), (-1.25).toExponential(1), (123456).toExponential(3)].join(' ')"
        ),
        "1.23e+2 3e+0 1.5e-4 -1.3e+0 1.235e+5"
    );
    assert_eq!(
        text(
            "[(123.456).toPrecision(4), (0.000123).toPrecision(2), (99.99).toPrecision(3), (1e21).toPrecision(3), (1.45).toPrecision(2), (0).toPrecision(3), (1e-7).toPrecision(1)].join(' ')"
        ),
        "123.5 0.00012 100 1.00e+21 1.4 0.00 1e-7"
    );
    assert_eq!(thrown("(1).toPrecision(0)").0, "RangeError");
}

#[test]
fn key_order_prototype_walks_and_function_kind_tags() {
    assert_eq!(
        text(
            "var o = {}; o[5000] = 1; o.b = 2; o[2000] = 3; o[1] = 4; Object.keys(o).join(',') + '|' + Object.getOwnPropertyNames(o).join(',')"
        ),
        "1,2000,5000,b|1,2000,5000,b"
    );
    assert_eq!(
        text(
            "var pp = []; var p = new Proxy({}, { getPrototypeOf() { return pp; } }); String(pp.isPrototypeOf(p))"
        ),
        "true"
    );
    assert_eq!(
        text(
            "var t = Object.prototype.toString; [t.call(''[Symbol.iterator]()), t.call(function* () {}), t.call(Object.getPrototypeOf(async function () {}))].join('|')"
        ),
        "[object String Iterator]|[object GeneratorFunction]|[object AsyncFunction]"
    );
    assert_eq!(
        text(
            "var G = Object.getPrototypeOf(function* () {}).constructor; var g = new G('a', 'yield a; yield a + 1'); var it = g(5); String(it.next().value) + ':' + String(it.next().value) + ':' + Object.prototype.toString.call(g)"
        ),
        "5:6:[object GeneratorFunction]"
    );
}

#[test]
fn arrow_parameters_take_rest_defaults_and_patterns() {
    assert_eq!(
        text(
            "var f = (...r) => r.length; var g = ([a, b] = [1, 2], {c} = {c: 3}) => a + b + c; var h = (x, y = 5) => x + y; [f(1, 2, 3), g(), g([10, 20], {c: 0}), h(1)].join('|')"
        ),
        "3|6|30|6"
    );
    assert_eq!(
        text("var k = async (...xs) => xs.length; typeof k"),
        "function"
    );
    assert_eq!(
        thrown("var target = {}; Object.defineProperty(target, 'p', { value: 2, writable: true, enumerable: false, configurable: true }); Object.preventExtensions(target); Object.keys(new Proxy(target, { ownKeys() { return []; } }))").0,
        "TypeError"
    );
}

#[test]
fn generic_array_methods_take_lengths_past_u32() {
    assert_eq!(
        text(
            "var accessed = false; var obj = { 0: 9, length: Infinity }; var r = Array.prototype.every.call(obj, function (v) { accessed = true; return v > 10; }); String(r) + '|' + String(accessed)"
        ),
        "false|true"
    );
    assert_eq!(
        text(
            "var al = { '9007199254740989': 'a', '9007199254740991': 'c', length: 2 ** 53 - 2 }; Array.prototype.push.call(al, 'new'); String(al.length) + '|' + al['9007199254740990']"
        ),
        "9007199254740991|new"
    );
    assert_eq!(
        text(
            "var e = ''; try { Array.prototype.toReversed.call({ length: 2 ** 32 }); } catch (x) { e = x.name; } e"
        ),
        "RangeError"
    );
    assert_eq!(
        text("String(Array.prototype.indexOf.call({ 0: true, length: Infinity }, true))"),
        "0"
    );
}

#[test]
fn map_and_set_key_by_value_and_keep_their_order() {
    assert_eq!(
        text(
            "var m = new Map([[1, 'a'], ['1', 'b'], [NaN, 'n']]); m.set(-0, 'z'); [m.size, m.get(1), m.get('1'), m.get(NaN), m.get(0), m.has(-0)].join(',')"
        ),
        "4,a,b,n,z,true"
    );
    assert_eq!(
        text(
            "var m = new Map([[1, 'a'], [2, 'b'], [3, 'c']]); m.delete(1); [...m.keys()].join(',')"
        ),
        "2,3"
    );
    assert_eq!(
        text(
            "var s = new Set([1, 2, 2, 3]); var it = s[Symbol.iterator](); [it.next().value, Object.prototype.toString.call(it), s.delete(2), s.has(2), s.size].join('|')"
        ),
        "1|[object Set Iterator]|true|false|2"
    );
    assert_eq!(
        text(
            "var seen = []; var m = new Map([[1, 1], [2, 2]]); m.forEach(function (v, k) { seen.push(k); if (k === 1) { m.delete(2); m.set(3, 3); } }); seen.join(',')"
        ),
        "1,3"
    );
    assert_eq!(
        text(
            "var o = {}; var wm = new WeakMap(); wm.set(o, 7); [wm.get(o), wm.has({}), Object.prototype.toString.call(wm)].join(',')"
        ),
        "7,false,[object WeakMap]"
    );
    assert_eq!(thrown("Map()").0, "TypeError");
    assert_eq!(thrown("new WeakSet().add(1)").0, "TypeError");
    assert_eq!(
        text(
            "Object.prototype.toString.call(new Map()) + ' ' + Object.prototype.toString.call(new Set().values())"
        ),
        "[object Map] [object Set Iterator]"
    );
}

#[test]
fn bigint_arithmetic_bitwise_conversions_and_comparisons() {
    assert_eq!(
        text(
            "var a = 123456789012345678901234567890n, b = -987654321n; [String(a + b), String(a * b), String(a / b), String(a % b), String(b % a)].join('|')"
        ),
        "123456789012345678900246913569|-121932631124828532112482853211126352690|-124999998873437499901|574845669|-987654321"
    );
    assert_eq!(
        text(
            "var a = 123456789012345678901234567890n, b = -987654321n; [String(a >> 7n), String(b >> 3n), String(a << 70n), String(b << -2n), String(~b)].join('|')"
        ),
        "964506164158950616415895061|-123456791|145752050628652680975897013633443949312730317455360|-246913581|987654320"
    );
    assert_eq!(
        text(
            "var a = 123456789012345678901234567890n, b = -987654321n; [String(a & b), String(a ^ b), a.toString(16), b.toString(2)].join('|')"
        ),
        "123456789012345678901064827458|-123456789012345678901882741347|18ee90ff6c373e0ee4e3f0ad2|-111010110111100110100010110001"
    );
    assert_eq!(
        text(
            "[String(BigInt.asIntN(8, 255n)), String(BigInt.asUintN(8, -1n)), String(Object(5n) == 5n), String(1n == 1), String(2n > 1.5), String(10n == '10'), String(BigInt('  0x1F  '))].join('|')"
        ),
        "-1|255|true|true|true|true|31"
    );
    assert_eq!(
        text("[String(-0n === 0n), String(Number(2n ** 64n)), typeof 1n].join('|')"),
        "true|18446744073709552000|bigint"
    );
    assert_eq!(
        text("var x = 5n; var y = x++; String(x) + ':' + String(y) + ':' + String(--x)"),
        "6:5:5"
    );
    assert_eq!(
        text("var o = {}; o[10n] = 'ten'; o['10'] + ':' + JSON.stringify({ n: 1 })"),
        "ten:{\"n\":1}"
    );
    assert_eq!(thrown("+1n").0, "TypeError");
    assert_eq!(thrown("1n + 1").0, "TypeError");
    assert_eq!(thrown("1n / 0n").0, "RangeError");
    assert_eq!(thrown("JSON.stringify(1n)").0, "TypeError");
    assert_eq!(thrown("new BigInt(1)").0, "TypeError");
    assert_eq!(thrown("BigInt(1.5)").0, "RangeError");
    assert_eq!(thrown("BigInt('1.5')").0, "SyntaxError");
}

#[test]
fn for_in_and_for_of_bind_destructuring_patterns() {
    assert_eq!(
        text(
            "var out = []; for (const [a, b] of [[1, 2], [3, 4]]) out.push(a + b); for (var [k] in { xy: 1 }) out.push(k); for (let { x, y: z } of [{ x: 5, y: 6 }]) out.push(x * z); for (var [p = 9] of [[undefined]]) out.push(p); out.join(',') + '|' + typeof p"
        ),
        "3,7,x,30,9|number"
    );
}

#[test]
fn typed_arrays_convert_elements_and_share_buffers() {
    assert_eq!(
        text(
            "var a = new Uint8Array(4); a[0] = 257; a[1] = -1; a[2] = 3.9; a[9] = 5; [a.length, a[0], a[1], a[2], a[3], a[9], Object.keys(a).join(',')].join('|')"
        ),
        "4|1|255|3|0||0,1,2,3"
    );
    assert_eq!(
        text(
            "Array.prototype.join.call(new Uint8ClampedArray([300, -5, 1.5, 2.5, NaN]), ',') + '|' + Array.prototype.join.call(new Int16Array(new ArrayBuffer(8)).fill(40000), ',')"
        ),
        "255,0,2,2,0|-25536,-25536,-25536,-25536"
    );
    assert_eq!(
        text(
            "var buf = new ArrayBuffer(8); var v32 = new Uint32Array(buf); var v8 = new Uint8Array(buf, 4, 4); v32[1] = 0x01020304; [v8[0], v8[1], v8[2], v8[3], v8.byteOffset].join(',')"
        ),
        "4,3,2,1,4"
    );
    assert_eq!(
        text(
            "var b64 = new BigInt64Array(2); b64[0] = -5n; b64[1] = 2n ** 63n; String(b64[0]) + ',' + String(b64[1]) + ',' + String(new BigUint64Array([-1n])[0])"
        ),
        "-5,-9223372036854775808,18446744073709551615"
    );
    assert_eq!(
        text(
            "var s = new Float64Array([3, NaN, -0, 0, -1, Infinity]); s.sort(); Object.is(s[1], -0) + ',' + Object.is(s[2], 0) + ',' + s.join(',')"
        ),
        "true,true,-1,0,0,3,Infinity,NaN"
    );
    assert_eq!(
        text(
            "var t = new Uint8Array(6); t.set([1, 2, 3], 2); t.set(new Uint8Array([9]), 0); t.join(',')"
        ),
        "9,0,1,2,3,0"
    );
    assert_eq!(
        text(
            "var sub = new Uint8Array([1, 2, 3, 4]).subarray(1, 3); sub[0] = 77; [sub.join(','), sub.byteOffset, sub.length].join('|')"
        ),
        "77,3|1|2"
    );
    assert_eq!(
        text(
            "var rb = new ArrayBuffer(4, { maxByteLength: 16 }); var ta = new Uint8Array(rb); rb.resize(8); [ta.length, rb.resizable, rb.maxByteLength].join(',')"
        ),
        "8,true,16"
    );
    assert_eq!(
        text(
            "var ab = new ArrayBuffer(4); var tr = ab.transfer(8); [String(ab.detached), ab.byteLength, tr.byteLength].join(',')"
        ),
        "true,0,8"
    );
    assert_eq!(
        thrown("new Uint8Array(new ArrayBuffer(3), 1, 5)").0,
        "RangeError"
    );
    assert_eq!(thrown("new BigInt64Array([1])").0, "TypeError");
    assert_eq!(thrown("new Uint8Array(1).fill(1n)").0, "TypeError");
}

#[test]
fn array_flat_from_and_copy_methods() {
    assert_eq!(text("[1, [2, [3, [4]]]].flat().join('|')"), "1|2|3,4");
    assert_eq!(text("[1, [2, [3, [4]]]].flat(Infinity).join()"), "1,2,3,4");
    assert_eq!(text("[1, [2, [3]]].flat(0).length"), "2");
    assert_eq!(text("[1, , [2]].flat().length"), "2");
    assert_eq!(text("[1, 2].flatMap(x => [x, x * 10]).join()"), "1,10,2,20");
    assert_eq!(text("[1, 2].flatMap(x => x * 3).join()"), "3,6");
    assert_eq!(
        text("[1, 2, 3].flatMap((x, i, arr) => [i + arr.length]).join()"),
        "3,4,5"
    );
    assert_eq!(text("Array.from('a\u{1F600}b').length"), "3");
    assert_eq!(
        text("Array.from({length: 3, 0: 'x', 2: 'z'}).join('-')"),
        "x--z"
    );
    assert_eq!(
        text("Array.from({length: 2}, (v, i) => i * 5).join()"),
        "0,5"
    );
    assert_eq!(text("Array.from('ab', (c, i) => c + i).join()"), "a0,b1");
    assert_eq!(
        text("Array.from([7, 8], function (v) { return this.k + v; }, {k: 1}).join()"),
        "8,9"
    );
    assert_eq!(text("Array.from(5).length"), "0");
    assert_eq!(text("[3, 1, 2].toSorted().join()"), "1,2,3");
    assert_eq!(
        text("[, 2, 1].toSorted().join() + ' ' + (1 in [, 2, 1].toSorted())"),
        "1,2, true"
    );
    assert_eq!(text("[1, 2, 3].toReversed().join()"), "3,2,1");
    assert_eq!(text("[1, , 3].toReversed().length"), "3");
    assert_eq!(text("[1, 2, 3].with(1, 'x').join()"), "1,x,3");
    assert_eq!(text("[1, 2, 3].with(-1, 'y').join()"), "1,2,y");
    assert_eq!(
        text("[1, 2, 3, 4, 5].toSpliced(1, 2, 'a').join()"),
        "1,a,4,5"
    );
    assert_eq!(text("[1, 2, 3].toSpliced(1).join()"), "1");
    assert_eq!(text("[1, 2, 3].toSpliced().join()"), "1,2,3");
    assert_eq!(
        text("[1, 2, 3].toSpliced(0, 0, 'q', 'r').join()"),
        "q,r,1,2,3"
    );
    assert_eq!(
        text("var a = [1, 2]; a.toSorted(); a.toReversed(); a.with(0, 9); a.join()"),
        "1,2"
    );
    assert_eq!(text("[1, 2, 3].toSorted((x, y) => y - x).join()"), "3,2,1");
    // An array has an iterator, so the constructor takes no length; an array-like does not.
    assert_eq!(
        text(
            "var r = Array.from.call(function C(n) { this.n = n; }, [1, 2]); r.length + ' ' + r.n"
        ),
        "2 undefined"
    );
    assert_eq!(
        text(
            "var r = Array.from.call(function C(n) { this.n = n; }, { length: 2, 0: 1, 1: 2 }); r.length + ' ' + r.n"
        ),
        "2 2"
    );
    for source in [
        "[1].with(1, 0)",
        "[1].with(-2, 0)",
        "Array.from([], 1)",
        "[1].flatMap()",
        "[1].toSorted(1)",
    ] {
        assert_eq!(
            thrown(source).0,
            if source.starts_with("[1].with") {
                "RangeError"
            } else {
                "TypeError"
            },
            "{source}"
        );
    }
}

#[test]
fn builtin_function_name_and_length() {
    assert_eq!(
        text("Math.abs.length + ' ' + Math.max.length + ' ' + Math.abs.name"),
        "1 2 abs"
    );
    assert_eq!(
        text("Array.prototype.push.name + ' ' + Array.prototype.forEach.length"),
        "push 1"
    );
    assert_eq!(
        text("Object.defineProperty.length + ' ' + Number.name"),
        "3 Number"
    );
    assert_eq!(
        text("Object.getOwnPropertyNames(Math.abs).join()"),
        "length,name"
    );
    assert_eq!(
        text(
            "var d = Object.getOwnPropertyDescriptor(Math.abs, 'name'); d.writable + ' ' + d.enumerable + ' ' + d.configurable"
        ),
        "false false true"
    );
    assert_eq!(
        text("Object.keys(Math.abs).length + ' ' + Object.keys(Math).length"),
        "0 0"
    );
}

#[test]
fn index_attributes_follow_their_named_property() {
    assert_eq!(
        text(
            "var a = []; Object.defineProperty(a, '0', {value: 1}); a[0] = 2; a[0] + ' ' + Object.getOwnPropertyDescriptor(a, '0').writable"
        ),
        "1 false"
    );
    assert_eq!(
        text(
            "var arr = []; Object.defineProperties(arr, {'0': {enumerable: true}}); Object.getOwnPropertyDescriptor(arr, '0').configurable"
        ),
        "false"
    );
}

#[test]
fn math_random_f16round_and_from_entries() {
    assert_eq!(text("Math.f16round(1.337) === 1.3369140625"), "true");
    assert_eq!(
        text("String(Math.f16round(65519)) + ' ' + Math.f16round(65520)"),
        "65504 Infinity"
    );
    assert_eq!(text("Math.f16round(-0.1) === -0.0999755859375"), "true");
    assert_eq!(
        text("Math.f16round(2 ** -25) + ' ' + Math.f16round(1 + 2 ** -11)"),
        "0 1"
    );
    assert_eq!(text("Math.f16round(1.5 * 2 ** -24) === 2 ** -23"), "true");
    assert_eq!(
        text("String(Math.f16round(NaN) !== Math.f16round(NaN))"),
        "true"
    );
    assert_eq!(
        text("var r = Math.random(); typeof r + ' ' + (r >= 0 && r < 1)"),
        "number true"
    );
    assert_eq!(text("Object.fromEntries([['a', 1], ['b', 2]]).b"), "2");
    assert_eq!(
        text("Object.keys(Object.fromEntries([['x', 1]])).join()"),
        "x"
    );
    assert_eq!(
        text("Math.random.length + ' ' + Math.f16round.length + ' ' + Object.fromEntries.length"),
        "0 1 1"
    );
    assert_eq!(thrown("Object.fromEntries([1])").0, "TypeError");
}

#[test]
fn reflect_methods() {
    assert_eq!(text("Reflect.apply(Math.max, null, [1, 5, 3])"), "5");
    assert_eq!(text("Reflect.construct(Array, [3]).length"), "3");
    assert_eq!(text("Reflect.defineProperty({}, 'x', {value: 1})"), "true");
    assert_eq!(text("Reflect.deleteProperty({a: 1}, 'a')"), "true");
    assert_eq!(text("Reflect.get({x: 7}, 'x')"), "7");
    assert_eq!(
        text("Reflect.getOwnPropertyDescriptor({x: 1}, 'x').value"),
        "1"
    );
    assert_eq!(
        text("Reflect.getPrototypeOf([]) === Array.prototype"),
        "true"
    );
    assert_eq!(
        text("Reflect.has({x: 1}, 'x') + ' ' + Reflect.has({}, 'toString')"),
        "true true"
    );
    assert_eq!(text("Reflect.ownKeys({a: 1, b: 2}).join()"), "a,b");
    assert_eq!(
        text("var o = {}; Reflect.set(o, 'k', 3) + ' ' + o.k"),
        "true 3"
    );
    assert_eq!(text("Reflect.setPrototypeOf({}, null)"), "true");
    assert_eq!(text("var o = {}; Reflect.setPrototypeOf(o, o)"), "false");
    assert_eq!(
        text("Reflect.apply.length + ' ' + Reflect.set.length"),
        "3 3"
    );
    for source in [
        "Reflect.get(1, 'x')",
        "Reflect.apply(1)",
        "Reflect.construct(Math.max, [])",
    ] {
        assert_eq!(thrown(source).0, "TypeError", "{source}");
    }
}

#[test]
fn json_parse_and_stringify() {
    assert_eq!(
        text("JSON.stringify({a: 1, b: [true, null, 'x']})"),
        "{\"a\":1,\"b\":[true,null,\"x\"]}"
    );
    assert_eq!(
        text("JSON.stringify([undefined, function () {}, NaN, Infinity])"),
        "[null,null,null,null]"
    );
    assert_eq!(
        text("JSON.stringify({u: undefined, f: function () {}, n: -0})"),
        "{\"n\":0}"
    );
    assert_eq!(
        text("JSON.stringify('a\"b\\\\c\\n\\u0001\\ud800')"),
        "\"a\\\"b\\\\c\\n\\u0001\\ud800\""
    );
    assert_eq!(
        text("JSON.stringify({a: [1, {b: 2}]}, null, 2)"),
        "{\n  \"a\": [\n    1,\n    {\n      \"b\": 2\n    }\n  ]\n}"
    );
    assert_eq!(
        text("JSON.stringify([1, [2]], null, '--')"),
        "[\n--1,\n--[\n----2\n--]\n]"
    );
    assert_eq!(
        text("JSON.stringify({a: 1, b: 2, c: 3}, ['c', 'a'])"),
        "{\"c\":3,\"a\":1}"
    );
    assert_eq!(
        text("JSON.stringify({a: 1, b: 'x'}, (k, v) => typeof v === 'number' ? v * 10 : v)"),
        "{\"a\":10,\"b\":\"x\"}"
    );
    assert_eq!(
        text("JSON.stringify({toJSON(k) { return 'key:' + k; }})"),
        "\"key:\""
    );
    assert_eq!(
        text(
            "JSON.stringify(new Number(3)) + JSON.stringify(new String('s')) + JSON.stringify(new Boolean(false))"
        ),
        "3\"s\"false"
    );
    assert_eq!(text("String(JSON.stringify(undefined))"), "undefined");
    assert_eq!(text("JSON.stringify([], null, 2)"), "[]");
    assert_eq!(
        text(
            "JSON.parse('{\"a\": [1, 2.5e1, -0.5, true, false, null], \"b\": \"x\\\\u0041\\\\n\"}').a.join()"
        ),
        "1,25,-0.5,true,false,"
    );
    assert_eq!(text("JSON.parse('\"\\\\u00e9\"')"), "é");
    assert_eq!(text("JSON.parse(' [1 , 2 ] ').length"), "2");
    assert_eq!(
        text("JSON.parse('{\"a\":{\"b\":1}}', (k, v) => k === 'b' ? v + 1 : v).a.b"),
        "2"
    );
    assert_eq!(
        text("JSON.parse('[1,2,3]', (k, v) => k === '1' ? undefined : v).length"),
        "3"
    );
    assert_eq!(
        text("Object.keys(JSON.parse('{\"x\":1,\"y\":2}')).join()"),
        "x,y"
    );
    assert_eq!(text("JSON.parse('1e400')"), "Infinity");
    for source in [
        "JSON.parse('{')",
        "JSON.parse('[1,]')",
        "JSON.parse('01')",
        "JSON.parse('\"\\t\"')",
        "JSON.parse('tru')",
    ] {
        assert_eq!(thrown(source).0, "SyntaxError", "{source}");
    }
    assert_eq!(
        thrown("var o = {}; o.o = o; JSON.stringify(o)").0,
        "TypeError"
    );
}

#[test]
fn symbols_and_their_keys() {
    assert_eq!(
        text("typeof Symbol() + ' ' + typeof Symbol.iterator"),
        "symbol symbol"
    );
    assert_eq!(
        text("Symbol('a').toString() + ' ' + Symbol().toString()"),
        "Symbol(a) Symbol()"
    );
    assert_eq!(
        text("Symbol('x').description + ' ' + (Symbol().description === undefined)"),
        "x true"
    );
    assert_eq!(text("String(Symbol('q'))"), "Symbol(q)");
    assert_eq!(text("Symbol.for('k') === Symbol.for('k')"), "true");
    assert_eq!(text("Symbol.keyFor(Symbol.for('k'))"), "k");
    assert_eq!(text("String(Symbol.keyFor(Symbol('k')))"), "undefined");
    assert_eq!(text("Symbol('a') === Symbol('a')"), "false");
    assert_eq!(text("Symbol.iterator.description"), "Symbol.iterator");
    assert_eq!(
        text("Object.prototype.toString.call(Symbol())"),
        "[object Symbol]"
    );
    assert_eq!(
        text("typeof Object(Symbol('w')) + ' ' + Object(Symbol('w')).description"),
        "object w"
    );
    assert_eq!(text("JSON.stringify({a: Symbol()})"), "{}");
    assert_eq!(
        text(
            "var s = Symbol('k'); var o = {}; o[s] = 1; o[s] + ' ' + Object.keys(o).length + ' ' + (s in o)"
        ),
        "1 0 true"
    );
    assert_eq!(
        text(
            "var s = Symbol('k'); var o = {}; o[s] = 1; (Object.getOwnPropertySymbols(o)[0] === s) + ' ' + (Reflect.ownKeys(o)[0] === s)"
        ),
        "true true"
    );
    assert_eq!(
        text("Symbol.prototype.toString.call(Object(Symbol('z')))"),
        "Symbol(z)"
    );
    for source in [
        "Symbol() + ''",
        "Number(Symbol())",
        "new Symbol()",
        "Symbol.prototype.toString.call(1)",
        "Symbol.keyFor('x')",
    ] {
        assert_eq!(thrown(source).0, "TypeError", "{source}");
    }
}

#[test]
fn object_integrity_levels() {
    assert_eq!(
        text("Object.isExtensible({}) + ' ' + Object.isExtensible(1)"),
        "true false"
    );
    assert_eq!(
        text(
            "var o = {}; Object.preventExtensions(o); o.x = 1; Object.isExtensible(o) + ' ' + o.x"
        ),
        "false undefined"
    );
    assert_eq!(
        text(
            "var o = {a: 1}; Object.freeze(o); o.a = 2; o.b = 3; o.a + ' ' + o.b + ' ' + Object.isFrozen(o) + ' ' + Object.isSealed(o)"
        ),
        "1 undefined true true"
    );
    assert_eq!(
        text(
            "var o = {a: 1}; Object.seal(o); o.a = 5; delete o.a; o.b = 1; o.a + ' ' + Object.isSealed(o) + ' ' + Object.isFrozen(o)"
        ),
        "5 true false"
    );
    assert_eq!(
        text("Object.freeze([1, 2])[0] + ' ' + Object.isFrozen(Object.freeze([1]))"),
        "1 true"
    );
    assert_eq!(
        text("Object.isFrozen(1) + ' ' + Object.isSealed(Object.preventExtensions({}))"),
        "true true"
    );
    assert_eq!(
        text("Reflect.isExtensible({}) + ' ' + Reflect.preventExtensions({})"),
        "true true"
    );
    assert_eq!(
        thrown("var a = Object.freeze([1]); a.push(2)").0,
        "TypeError"
    );
}

#[test]
fn annex_b_object_accessors_and_tags() {
    assert_eq!(text("var o = {}; o.__proto__ === Object.prototype"), "true");
    assert_eq!(
        text("var p = {x: 1}; var o = {}; o.__proto__ = p; o.x"),
        "1"
    );
    assert_eq!(
        text("var o = {}; o.__proto__ = 5; o.__proto__ === Object.prototype"),
        "true"
    );
    assert_eq!(
        text(
            "var o = {}; o.__defineGetter__('g', function () { return 7; }); o.g + ' ' + typeof o.__lookupGetter__('g') + ' ' + typeof o.__lookupSetter__('g')"
        ),
        "7 function undefined"
    );
    assert_eq!(
        text("Math[Symbol.toStringTag] + ' ' + Object.prototype.toString.call(JSON)"),
        "Math [object JSON]"
    );
    assert_eq!(text("Reflect[Symbol.toStringTag]"), "Reflect");
    assert_eq!(
        thrown("var o = {}; var p = Object.create(o); o.__proto__ = p").0,
        "TypeError"
    );
}

#[test]
fn regexp_exec_test_and_string_methods() {
    assert_eq!(
        text(
            "new RegExp('a(b)c').exec('xabcx')[1] + ' ' + new RegExp('a(b)c').exec('xabcx').index"
        ),
        "b 1"
    );
    assert_eq!(
        text("var r = new RegExp('a', 'g'); r.test('aa') + ' ' + r.lastIndex"),
        "true 1"
    );
    assert_eq!(text("'a-b-c'.split('-').join()"), "a,b,c");
    assert_eq!(text("'a1b2'.split(new RegExp('\\\\d')).join()"), "a,b,");
    assert_eq!(text("'aXbX'.replace(new RegExp('X', 'g'), '-')"), "a-b-");
    assert_eq!(text("'abc'.replace('b', '[$&]')"), "a[b]c");
    assert_eq!(
        text("'2020-01'.replace(new RegExp('(\\\\d+)-(\\\\d+)'), '$2/$1')"),
        "01/2020"
    );
    assert_eq!(text("String('x'.match(new RegExp('y')))"), "null");
    assert_eq!(text("'abc'.search(new RegExp('c'))"), "2");
    assert_eq!(
        text("new RegExp('(?<y>\\\\d{4})').exec('in 1999').groups.y"),
        "1999"
    );
    assert_eq!(text("new RegExp('ABC', 'i').test('abc')"), "true");
    assert_eq!(
        text(
            "new RegExp('^b', 'm').test('a\\nb') + ' ' + new RegExp('a.c', 's').test('a\\nc') + ' ' + new RegExp('a.c').test('a\\nc')"
        ),
        "true true false"
    );
    assert_eq!(
        text("String(new RegExp('(a)|b').exec('b')[1])"),
        "undefined"
    );
    assert_eq!(
        text("new RegExp('a(?=b)').exec('ab')[0] + ' ' + new RegExp('(?<!x)y').test('zy')"),
        "a true"
    );
    assert_eq!(
        text("new RegExp('(a)\\\\1').test('aa') + ' ' + new RegExp('(a)\\\\1').test('ab')"),
        "true false"
    );
    assert_eq!(text("String(new RegExp('a/b', 'gi'))"), "/a\\/b/gi");
    assert_eq!(
        text(
            "new RegExp('a').source + '|' + new RegExp('', '').flags + '|' + new RegExp('a', 'dgimsuy').flags"
        ),
        "a||dgimsuy"
    );
    assert_eq!(
        text("'aaa'.replace(new RegExp('a*?', 'g'), '-')"),
        "-a-a-a-"
    );
    assert_eq!(text("'a,b'.split(new RegExp(','), 1).length"), "1");
    assert_eq!(
        text("''.split(new RegExp('x')).length + ' ' + ''.split(new RegExp('')).length"),
        "1 0"
    );
    assert_eq!(text("'a'.split(new RegExp('')).length"), "1");
    assert_eq!(
        text("'abcabc'.replace(new RegExp('b', 'g'), (m, off) => m.toUpperCase() + off)"),
        "aB1caB4c"
    );
    assert_eq!(
        text("'x1y22'.match(new RegExp('\\\\d+', 'g')).join()"),
        "1,22"
    );
    assert_eq!(text("new RegExp('[a-c]+').exec('xxbcay')[0]"), "bca");
    assert_eq!(
        text(
            "new RegExp('\\\\bfoo\\\\b').test('a foo b') + ' ' + new RegExp('\\\\bfoo\\\\b').test('afoob')"
        ),
        "true false"
    );
    assert_eq!(
        text("new RegExp('a{2,3}').exec('aaaa')[0] + ' ' + new RegExp('a{2}').exec('aaaa')[0]"),
        "aaa aa"
    );
    assert_eq!(text("new RegExp('a+?').exec('aaa')[0]"), "a");
    assert_eq!(
        text("String(new RegExp('(?:ab)+').exec('ababx')[0])"),
        "abab"
    );
    assert_eq!(
        text("Object.prototype.toString.call(new RegExp('a'))"),
        "[object RegExp]"
    );
    for source in [
        "new RegExp('a', 'gg')",
        "new RegExp('(')",
        "new RegExp('a)')",
        "'a'.replaceAll(new RegExp('a'), 'b')",
    ] {
        assert_eq!(
            thrown(source).0,
            if source.contains("replaceAll") {
                "TypeError"
            } else {
                "SyntaxError"
            },
            "{source}"
        );
    }
}

#[test]
fn regexp_literals_and_division() {
    assert_eq!(text("/a(b)c/.exec('xabcx')[1]"), "b");
    assert_eq!(text("'a1b2'.split(/\\d/).join()"), "a,b,");
    assert_eq!(text("'aXbX'.replace(/X/g, '-')"), "a-b-");
    assert_eq!(text("/ABC/i.test('abc')"), "true");
    assert_eq!(text("var x = 10; x / 2 / 5"), "1");
    assert_eq!(text("[4 / 2, 8 /2].join()"), "2,4");
    assert_eq!(text("typeof /a/"), "object");
    assert_eq!(text("String(/a\\/b/gi)"), "/a\\/b/gi");
    assert_eq!(text("/[/]/.test('/')"), "true");
    assert_eq!(text("(/x/).source + ' ' + /a/g.flags"), "x g");
    assert_eq!(text("var r = /a/; r.lastIndex"), "0");
    assert_eq!(
        text("var r = /a/g; r.test('ba') + ' ' + r.lastIndex"),
        "true 2"
    );
    assert_eq!(text("var z = 6; z /= 2; z"), "3");
    match runtime().eval("/(/") {
        Err(EvalError::Source(error)) => assert_eq!(error.kind, SourceErrorKind::Syntax),
        other => panic!("expected a syntax error, got {other:?}"),
    }
}

#[test]
fn for_of_and_array_iterators() {
    assert_eq!(text("var s = 0; for (var x of [1, 2, 3]) s += x; s"), "6");
    assert_eq!(
        text("var o = [7, 8]; var r = ''; for (var i of o.keys()) r += i; r"),
        "01"
    );
    assert_eq!(text("var e; for (e of ['x']) ; e"), "x");
    assert_eq!(text("var a = []; for (a[0] of [5]) ; a[0]"), "5");
    assert_eq!(
        text("Array.prototype[Symbol.iterator] === Array.prototype.values"),
        "true"
    );
    assert_eq!(
        text(
            "var it = [1][Symbol.iterator](); var r = it.next(); r.value + ' ' + r.done + ' ' + it.next().done"
        ),
        "1 false true"
    );
    assert_eq!(
        text("Object.prototype.toString.call([1].values())"),
        "[object Array Iterator]"
    );
    assert_eq!(text("var s = ''; for (let k of ['a']) { s += k; } s"), "a");
    assert_eq!(
        text("var out = ''; for (var p of ['a'].entries()) out += p[0] + p[1]; out"),
        "0a"
    );
    assert_eq!(
        text("var n = 0; for (var q of [1, 2, 3]) { if (q == 2) break; n += q; } n"),
        "1"
    );
    assert_eq!(
        text("var c = 0; for (var h of [1, 2, 3]) { if (h == 1) continue; c += h; } c"),
        "5"
    );
    assert_eq!(
        text("var z = []; for (var v of [, 1]) z.push(v); z.length"),
        "2"
    );
    assert_eq!(thrown("for (var x of 5) ;").0, "TypeError");
    assert_eq!(thrown("for (var x of {}) ;").0, "TypeError");
    assert_eq!(
        text("Object.getOwnPropertySymbols(Array.prototype).length"),
        "2"
    );
}

#[test]
fn non_constructor_native_functions_throw() {
    for source in [
        "new Math.abs(1)",
        "new isNaN(1)",
        "new Object.prototype.toString()",
        "new [].push()",
    ] {
        let (name, _) = thrown(source);
        assert_eq!(name, "TypeError", "{source}");
    }
    assert_eq!(text("typeof new Object() + new Array(2).length"), "object2");
    assert_eq!(text("new TypeError('t').message"), "t");
}

#[test]
fn has_own_property_on_primitive_receivers() {
    assert_eq!(
        text("Object.prototype.hasOwnProperty.call('abc', '1')"),
        "true"
    );
    assert_eq!(
        text("Object.prototype.hasOwnProperty.call('abc', 'length')"),
        "true"
    );
    assert_eq!(
        text("Object.prototype.hasOwnProperty.call('abc', '3')"),
        "false"
    );
    assert_eq!(
        text("Object.prototype.hasOwnProperty.call(5, 'x')"),
        "false"
    );
    let (name, _) = thrown("Object.prototype.hasOwnProperty.call(null, 'x')");
    assert_eq!(name, "TypeError");
    let (name, _) = thrown("Object.prototype.hasOwnProperty.call(undefined, 'x')");
    assert_eq!(name, "TypeError");
    // The key is converted before the receiver is checked.
    let (name, message) = thrown(
        "Object.prototype.hasOwnProperty.call(null, { toString() { throw new RangeError('key'); } })",
    );
    assert_eq!((name.as_str(), message.as_str()), ("RangeError", "key"));
}

#[test]
fn array_index_of_honors_from_index() {
    assert_eq!(text("[1, 2, 1].indexOf(1, 1)"), "2");
    assert_eq!(text("[1, 2, 1].indexOf(1, -1)"), "2");
    assert_eq!(text("[1, 2, 1].indexOf(1, Infinity)"), "-1");
    assert_eq!(text("[1, 2, 1].indexOf(1, -Infinity)"), "0");
    assert_eq!(text("[1, 2, 1].indexOf(1, 1.9)"), "2");
    assert_eq!(
        text("let c = 0; [].indexOf(1, { valueOf() { c++; return 0; } }); c"),
        "0"
    );
    assert_eq!(
        text("const a = [1, 2, 3]; a.indexOf(3, { valueOf() { a.length = 1; return 0; } })"),
        "-1"
    );
}

#[test]
fn array_prototype_is_an_empty_array() {
    assert_eq!(text("Array.prototype.length"), "0");
    assert_eq!(
        text("Object.prototype.toString.call(Array.prototype)"),
        "[object Array]"
    );
    // instanceof checks the prototype chain, which does not include the object itself.
    assert_eq!(text("Array.prototype instanceof Array"), "false");
}

#[test]
fn lexical_declarations_require_statement_lists() {
    for source in [
        "if (true) let x = 1;",
        "if (false) {} else const y = 2;",
        "while (false) let x = 1;",
        "do const x = 1; while (false);",
        "for (;;) let x = 1;",
        "label: let x = 1;",
    ] {
        assert!(
            matches!(
                runtime().eval(source),
                Err(EvalError::Source(error)) if error.kind == SourceErrorKind::Syntax
            ),
            "{source}"
        );
    }
    assert_eq!(text("if (true) { let x = 1; x; }"), "1");
    assert_eq!(text("let n = 0; if (true) var v = 2; label: n = v; n"), "2");
}

#[test]
fn carriage_returns_in_block_comments_update_error_line() {
    for source in [
        "let a = 1; /*\r*/ let a = 2;",
        "let a = 1; /*\r\n*/ let a = 2;",
    ] {
        assert!(matches!(
            runtime().eval(source),
            Err(EvalError::Source(error))
                if error.kind == SourceErrorKind::Syntax && error.line == 2
        ));
    }
    // A comment containing a line terminator also enables automatic semicolon insertion.
    assert_eq!(text("let x = 0 /*\r*/ x++; x"), "1");
}

#[test]
fn duplicate_sloppy_parameters_resolve_to_last_argument() {
    assert_eq!(text("function f(a, a) { return a; } f(1, 2)"), "2");
    assert_eq!(text("function f(a, a) { return () => a; } f(1, 2)()"), "2");
    assert_eq!(
        text("function f(a, b, a) { return b + a; } f(1, 3, 4)"),
        "7"
    );
    assert!(matches!(
        runtime().eval("const f = (a, a) => a;"),
        Err(EvalError::Source(error)) if error.kind == SourceErrorKind::Syntax
    ));
}

#[test]
fn caught_exception_does_not_remain_a_gc_root() {
    let mut runtime = runtime();
    runtime.collect_garbage();
    let before = runtime.heap_stats().objects;
    runtime
        .eval("try { throw { unique: 1 }; } catch (e) { e.unique; }")
        .expect("catch succeeds");
    runtime.collect_garbage();
    assert_eq!(runtime.heap_stats().objects, before);
}

#[test]
fn instruction_budget_counts_each_call_only_once() {
    let mut runtime = Runtime::new(Limits {
        tick_budget: 1,
        ..Limits::default()
    })
    .expect("runtime");
    assert_eq!(
        runtime.eval("function f() {} f(); f();"),
        Err(EvalError::Interrupted(InterruptReason::Budget))
    );
    assert_eq!(runtime.eval("1 + 1"), Ok(Completion::Number(2.0)));
}

#[test]
fn interruption_preflight_covers_straight_line_scripts() {
    let mut empty_budget = Runtime::new(Limits {
        tick_budget: 0,
        ..Limits::default()
    })
    .expect("runtime");
    assert_eq!(
        empty_budget.eval("1 + 1"),
        Err(EvalError::Interrupted(InterruptReason::Budget))
    );

    let mut stopped = runtime();
    stopped.terminate_handle().terminate();
    assert_eq!(
        stopped.eval("1 + 1"),
        Err(EvalError::Interrupted(InterruptReason::Terminated))
    );
    assert_eq!(stopped.eval("2 + 2"), Ok(Completion::Number(4.0)));

    let mut deadline = runtime();
    deadline.set_deadline(Some(std::time::Instant::now()));
    assert_eq!(
        deadline.eval("1 + 1"),
        Err(EvalError::Interrupted(InterruptReason::Deadline))
    );
}

#[test]
fn maximum_formal_parameter_count_is_rejected_without_overflow() {
    let source = format!("function f({}) {{}}", vec!["a"; 65_535].join(","));
    assert!(matches!(
        runtime().eval(&source),
        Err(EvalError::Source(error)) if error.kind == SourceErrorKind::Unsupported
    ));
}

#[test]
fn maximum_call_argument_count_is_rejected_without_overflow() {
    let source = format!("function f() {{}} f({});", vec!["0"; 65_535].join(","));
    assert!(matches!(
        runtime().eval(&source),
        Err(EvalError::Source(error)) if error.kind == SourceErrorKind::Unsupported
    ));
}

#[test]
fn terminate_handle_stops_a_running_script_from_another_thread() {
    let mut runtime = runtime();
    let handle = runtime.terminate_handle();
    let stopper = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(50));
        handle.terminate();
    });
    let result = runtime.eval("let n = 0; while (true) { n++; }");
    stopper.join().expect("stopper thread");
    assert_eq!(
        result,
        Err(EvalError::Interrupted(InterruptReason::Terminated))
    );
}

#[test]
fn deadline_interrupts() {
    let mut runtime = runtime();
    runtime.set_deadline(Some(
        std::time::Instant::now() + std::time::Duration::from_millis(20),
    ));
    assert_eq!(
        runtime.eval("for (;;) {}"),
        Err(EvalError::Interrupted(InterruptReason::Deadline))
    );
}

#[test]
fn date_objects_and_their_methods() {
    assert_eq!(
        text("new Date(0).toISOString()"),
        "1970-01-01T00:00:00.000Z"
    );
    assert_eq!(
        text("Date.UTC(2020, 0, 31, 12, 30, 15, 250)"),
        "1580473815250"
    );
    assert_eq!(
        text("new Date(Date.UTC(2020, 1, 29)).toISOString()"),
        "2020-02-29T00:00:00.000Z"
    );
    assert_eq!(
        text("new Date('2020-03-01T10:20:30.5Z').getTime()"),
        "1583058030500"
    );
    assert_eq!(text("new Date('2020-03-01').getUTCDay()"), "0");
    assert_eq!(text("String(new Date(NaN).getTime())"), "NaN");
    assert_eq!(text("String(new Date(NaN))"), "Invalid Date");
    assert_eq!(
        text("new Date(0).toUTCString()"),
        "Thu, 01 Jan 1970 00:00:00 GMT"
    );
    assert_eq!(text("Date.parse(new Date(0).toUTCString())"), "0");
    assert_eq!(
        text("Date.parse(new Date(1e12).toString())"),
        "1000000000000"
    );
    assert_eq!(
        text("var d = new Date(0); d.setUTCMonth(1); d.getUTCMonth()"),
        "1"
    );
    assert_eq!(
        text("var d = new Date(0); d.setMilliseconds(5); d.getMilliseconds()"),
        "5"
    );
    assert_eq!(
        text("new Date(2019, 11, 31, 23, 59, 59, 999).getFullYear()"),
        "2019"
    );
    assert_eq!(text("String(new Date(8.64e15 + 1).getTime())"), "NaN");
    assert_eq!(text("typeof Date()"), "string");
    assert_eq!(text("Date.prototype.constructor === Date"), "true");
    assert_eq!(
        text("String(new Date(0) + 0 === new Date(0).toString() + '0')"),
        "true"
    );
    assert_eq!(
        text("JSON.stringify(new Date(0))"),
        "\"1970-01-01T00:00:00.000Z\""
    );
    assert_eq!(
        text("Object.prototype.toString.call(new Date(0))"),
        "[object Date]"
    );
    assert_eq!(text("String(new Date(0).getTimezoneOffset())"), "0");
    assert_eq!(text("String(new Date(0).getYear())"), "70");
    assert_eq!(
        text("new Date(Date.UTC(1900, 1, 28)).toISOString()"),
        "1900-02-28T00:00:00.000Z"
    );
    assert_eq!(
        text("new Date(Date.UTC(2000, 1, 29, 23, 59, 59)).toString()"),
        "Tue Feb 29 2000 23:59:59 GMT+0000 (Coordinated Universal Time)"
    );
    assert_eq!(
        text("new Date('2000-01-01T00:00:00+01:00').toISOString()"),
        "1999-12-31T23:00:00.000Z"
    );
    assert_eq!(
        text(
            "[8.64e15, -8.64e15, Date.UTC(-1, 0), Date.UTC(10000, 11, 31), -62167219200000].map((time) => new Date(time).toISOString()).join()"
        ),
        "+275760-09-13T00:00:00.000Z,-271821-04-20T00:00:00.000Z,-000001-01-01T00:00:00.000Z,+010000-12-31T00:00:00.000Z,0000-01-01T00:00:00.000Z"
    );
    assert_eq!(
        text("new Date(-1).toISOString()"),
        "1969-12-31T23:59:59.999Z"
    );
    assert_eq!(
        text("new Date(Date.UTC(275760, 8, 13)).getTime()"),
        "8640000000000000"
    );
    assert_eq!(thrown("Date.prototype.getTime.call({})").0, "TypeError");
    assert_eq!(thrown("new Date(NaN).toISOString()").0, "RangeError");
    assert_eq!(
        text(
            "var dt = new Date(NaN); var n = 0; var r = dt.setMonth({ valueOf() { n++; dt.setTime(0); return 1; } }); n + ' ' + r + ' ' + dt.getTime()"
        ),
        "1 NaN 0"
    );
    assert_eq!(
        text("var d = new Date(NaN); d.setFullYear(2000); d.getTime()"),
        "946684800000"
    );
    assert_eq!(
        text("Object.getOwnPropertyDescriptor(Date.prototype, Symbol.toPrimitive).writable"),
        "false"
    );
}

#[test]
fn string_raw_object_group_by_and_locale_case() {
    assert_eq!(text("String.raw({raw: 'test'}, 0, 1, 2)"), "t0e1s2t");
    assert_eq!(text("String.raw({raw: ['a', 'b']})"), "ab");
    assert_eq!(text("String.raw({raw: []})"), "");
    assert_eq!(
        text("String.raw.length + ' ' + Object.groupBy.length"),
        "1 2"
    );
    assert_eq!(
        text(
            "var g = Object.groupBy([1, 2, 3, 4], (x) => (x % 2 ? 'odd' : 'even')); JSON.stringify(g) + ' ' + (Object.getPrototypeOf(g) === null)"
        ),
        "{\"odd\":[1,3],\"even\":[2,4]} true"
    );
    assert_eq!(
        text("'ABC'.toLocaleLowerCase() + ' ' + 'abc'.toLocaleUpperCase()"),
        "abc ABC"
    );
    assert_eq!(
        text(
            "String.prototype.toLocaleUpperCase.name + ' ' + String.prototype.toLocaleLowerCase.length"
        ),
        "toLocaleUpperCase 0"
    );
    assert_eq!(thrown("Object.groupBy(null, () => 1)").0, "TypeError");
    assert_eq!(thrown("String.raw()").0, "TypeError");
}

#[test]
fn array_callback_methods_convert_primitive_receivers() {
    assert_eq!(
        text(
            "Boolean.prototype[0] = true; Boolean.prototype.length = 1; var r = false; Array.prototype.forEach.call(false, function (v, i, o) { r = o instanceof Boolean; }); String(r)"
        ),
        "true"
    );
    assert_eq!(
        text(
            "Boolean.prototype[1] = true; Boolean.prototype.length = 2; String(Array.prototype.lastIndexOf.call(true, true))"
        ),
        "1"
    );
    assert_eq!(
        text(
            "Array.prototype.map.call('ab', function (c) { return c + c; }).join('|') + ' ' + Array.prototype.filter.call('abc', function (c) { return c !== 'b'; }).join('')"
        ),
        "aa|bb ac"
    );
    assert_eq!(
        text(
            "String(Array.prototype.some.call('ab', function (c) { return c === 'b'; })) + ' ' + Array.prototype.reduce.call('abc', function (a, c) { return a + c; }, '>')"
        ),
        "true >abc"
    );
}

#[test]
fn array_unscopables_lists_the_array_methods() {
    assert_eq!(
        text(
            "var u = Array.prototype[Symbol.unscopables]; Object.getPrototypeOf(u) === null && u.flat === true && u.toSorted === true && u.values === true && Object.keys(u).length === 16 ? 'ok' : 'bad'"
        ),
        "ok"
    );
    assert_eq!(
        text(
            "var d = Object.getOwnPropertyDescriptor(Array.prototype, Symbol.unscopables); String(d.writable) + ' ' + String(d.enumerable) + ' ' + String(d.configurable)"
        ),
        "false false true"
    );
}

#[test]
fn array_species_and_concat_spreadable() {
    assert_eq!(
        text(
            "function C(n) { this.len = n; } var a = [1, 2, 3]; a.constructor = {}; a.constructor[Symbol.species] = C; var m = a.map(function (x) { return x * 2; }); (m instanceof C) + ' ' + m.len + ' ' + m[2] + ' ' + Object.keys(m).join(',')"
        ),
        "true 3 6 0,1,2,len"
    );
    assert_eq!(
        text(
            "function C(n) { this.len = n; } var a = [1, 2, 3]; a.constructor = {}; a.constructor[Symbol.species] = C; var s = a.slice(1); s.len + ' ' + s[0]"
        ),
        "2 2"
    );
    assert_eq!(
        text(
            "var o = {length: 2, 0: 'x', 1: 'y'}; o[Symbol.isConcatSpreadable] = true; [1].concat(o).join(',')"
        ),
        "1,x,y"
    );
    assert_eq!(
        text("var p = [2, 3]; p[Symbol.isConcatSpreadable] = false; String([1].concat(p).length)"),
        "2"
    );
    assert_eq!(
        thrown(
            "var q = {length: Math.pow(2, 53)}; q[Symbol.isConcatSpreadable] = true; [1].concat(q)"
        )
        .0,
        "TypeError"
    );
    assert_eq!(
        thrown("var b = [1]; b.constructor = {}; b.constructor[Symbol.species] = 5; b.slice()").0,
        "TypeError"
    );
    assert_eq!(
        thrown("var c = [1]; c.constructor = 1; c.map(function (x) { return x; })").0,
        "TypeError"
    );
}

#[test]
fn array_flat_and_flat_map_use_species() {
    assert_eq!(
        text(
            "function C(n) { this.len = n; } var a = [1, [2, 3]]; a.constructor = {}; a.constructor[Symbol.species] = C; var f = a.flat(); (f instanceof C) + ' ' + f.len + ' ' + f[2] + ' ' + Object.keys(f).join(',')"
        ),
        "true 0 3 0,1,2,len"
    );
    assert_eq!(
        text(
            "function C(n) { this.len = n; } var a = [1, [2, 3]]; a.constructor = {}; a.constructor[Symbol.species] = C; var g = a.flatMap(function (x) { return [x]; }); g.len + ' ' + g[1] + ' ' + Object.keys(g).join(',')"
        ),
        "0 2,3 0,1,len"
    );
    assert_eq!(
        thrown("function D(n) { this.len = n; Object.preventExtensions(this); } var b = [1]; b.constructor = {}; b.constructor[Symbol.species] = D; b.flat()").0,
        "TypeError"
    );
    assert_eq!(
        thrown("var c = [1]; c.constructor = 1; c.flatMap(function (x) { return x; })").0,
        "TypeError"
    );
}

#[test]
fn generator_return_runs_the_finally_blocks_around_the_yield() {
    assert_eq!(
        text(
            "var c = 0; function* g() { try { yield 1; } finally { c++; } } var it = g(); it.next(); var r = it.return(5); String(c) + ':' + r.value + ':' + r.done"
        ),
        "1:5:true"
    );
    assert_eq!(
        text(
            "function* a() { try { yield 1; } finally { yield 2; } } var it = a(); it.next(); var r1 = it.return(9); var r2 = it.next(); r1.value + ':' + r1.done + '/' + r2.value + ':' + r2.done"
        ),
        "2:false/9:true"
    );
    assert_eq!(
        text(
            "function* b() { try { yield 1; } finally { return 7; } } var it = b(); it.next(); var r = it.return(9); r.value + ':' + r.done"
        ),
        "7:true"
    );
    assert_eq!(
        text(
            "var log = ''; function* c() { try { try { yield 1; } finally { log += 'a'; } } finally { log += 'b'; } } var it = c(); it.next(); it.return(0); log"
        ),
        "ab"
    );
    assert_eq!(
        text(
            "var cnt = 0; function* d() { for (var i = 0; ; i++) { try { yield i; } finally { cnt++; } } } var it = d(); it.next(); it.next(); var r = it.return(4); cnt + ':' + r.value + ':' + r.done"
        ),
        "2:4:true"
    );
    assert_eq!(
        text(
            "var log = ''; function* e() { try { yield 1; } catch (x) { yield 'caught ' + x; } finally { log += 'e'; } } var it = e(); it.next(); var r = it.throw('boom'); var out = r.value; it.return(3); out + '|' + log"
        ),
        "caught boom|e"
    );
    assert_eq!(
        text(
            "function* f() { yield 1; yield 2; } var it = f(); it.next(); var r = it.return(5); r.value + ':' + r.done + ':' + it.next().done"
        ),
        "5:true:true"
    );
}

#[test]
fn generator_functions_suspend_and_resume() {
    assert_eq!(
        text(
            "function* g() { yield 1; yield 2; return 3; } var it = g(); var parts = [it.next(), it.next(), it.next(), it.next()]; parts.map(function (p) { return p.value + ':' + p.done; }).join(' ')"
        ),
        "1:false 2:false 3:true undefined:true"
    );
    assert_eq!(
        text(
            "function* h() { var x = yield 'a'; yield x + 1; } var i = h(); i.next(); String(i.next(5).value)"
        ),
        "6"
    );
    assert_eq!(
        text(
            "function* r() { yield 1; yield 2; yield 3; } var s = 0; for (var v of r()) s += v; String(s)"
        ),
        "6"
    );
    assert_eq!(
        text(
            "function* t() { try { yield 1; } catch (e) { yield 'caught ' + e; } } var j = t(); j.next(); j.throw('boom').value"
        ),
        "caught boom"
    );
    assert_eq!(
        text(
            "function* q() { yield 1; yield 2; } var k = q(); k.next(); var rr = k.return(9); rr.value + ' ' + rr.done + ' ' + k.next().done"
        ),
        "9 true true"
    );
    assert_eq!(
        text(
            "function* g() { yield 1; } var it = g(); (Object.getPrototypeOf(it) === g.prototype) + ' ' + Object.prototype.toString.call(it)"
        ),
        "true [object Generator]"
    );
    assert_eq!(thrown("function* g() {} new g()").0, "TypeError");
    assert_eq!(
        thrown("function* re() { re2.next(); } var re2 = re(); re2.next()").0,
        "TypeError"
    );
    assert_eq!(
        text("var o = { *m() { yield 7; } }; String(o.m().next().value)"),
        "7"
    );
    assert_eq!(
        text("function* u() { yield; } String(u().next().value)"),
        "undefined"
    );
}

#[test]
fn promise_reactions_run_in_order_after_the_script() {
    let mut runtime = runtime();
    runtime
        .eval(
            "var log = []; \
             Promise.resolve(2).then(function (v) { log.push('then ' + v); return v + 1; }).then(function (w) { log.push('again ' + w); }); \
             new Promise(function () { throw 'boom'; }).catch(function (e) { log.push('caught ' + e); }); \
             Promise.reject(new Error('x')).catch(function (e) { log.push(e.message); }); \
             Promise.resolve(5).finally(function () { log.push('f'); }).then(function (v) { log.push('fin ' + v); }); \
             Promise.resolve({ then: function (res) { res('adopted'); } }).then(function (v) { log.push(v); }); \
             Promise.resolve(1).then(function (v) { return Promise.resolve(v + 10); }).then(function (v) { log.push('chain ' + v); }); \
             try { new Promise(); } catch (e) { log.push(e.name); } \
             try { Promise(function () {}); } catch (e) { log.push(e.name); }",
        )
        .expect("schedule");
    assert_eq!(
        runtime.eval("log.join(' | ')").expect("read"),
        Completion::String("TypeError | TypeError | then 2 | caught boom | x | f | again 3 | adopted | fin 5 | chain 11".into())
    );
}

#[test]
fn async_functions_await_and_settle_their_promises() {
    let mut runtime = runtime();
    runtime
        .eval(
            "var log = []; \
             async function a1() { log.push('a1 start'); await null; log.push('a1 after'); return 'r'; } \
             a1().then(function (v) { log.push('then ' + v); }); \
             log.push('sync'); \
             async function t1() { throw 'bad'; } \
             t1().catch(function (e) { log.push('caught ' + e); }); \
             async function c1() { try { await Promise.reject('no'); } catch (e) { return 'got ' + e; } } \
             c1().then(function (v) { log.push(v); }); \
             async function two() { var x = await 1; var y = await (x + 1); return x + y; } \
             two().then(function (v) { log.push('two ' + v); });",
        )
        .expect("schedule");
    assert_eq!(
        runtime.eval("log.join(' | ')").expect("read"),
        Completion::String(
            "a1 start | sync | a1 after | caught bad | then r | got no | two 3".into()
        )
    );
}

#[test]
fn object_literal_accessors_define_getters_and_setters() {
    assert_eq!(
        text(
            "var o = { get x() { return 1; }, set x(v) { this.y = v * 2; } }; o.x = 5; var d = Object.getOwnPropertyDescriptor(o, 'x'); [o.x, o.y, typeof d.get, typeof d.set, d.enumerable, d.configurable].join(' ')"
        ),
        "1 10 function function true true"
    );
    assert_eq!(
        text("var p = { get a() { return 'a'; } }; p.a + ' ' + Object.keys(p).join(',')"),
        "a a"
    );
    assert_eq!(
        text(
            "var q = { ['k' + 1]: 0, get ['k' + 2]() { return 'two'; } }; q.k2 + ' ' + Object.keys(q).join(',')"
        ),
        "two k1,k2"
    );
    assert_eq!(
        text(
            "var r = { set z(v) { this.w = v; }, get z() { return 9; } }; r.z = 4; r.z + ' ' + r.w"
        ),
        "9 4"
    );
}

#[test]
fn global_parse_functions_and_symbol_keys() {
    assert_eq!(
        text(
            "[parseInt('  -0x1F'), parseInt('0x1F'), parseInt('12px'), parseInt('abc'), parseInt('10', 2), parseInt('z', 36), parseInt(''), parseInt('9007199254740993'), String(parseInt('-0'))].join(' ')"
        ),
        "-31 31 12 NaN 2 35 NaN 9007199254740992 0"
    );
    assert_eq!(
        text(
            "[parseFloat('3.14abc'), parseFloat('  -.5e2x'), parseFloat('Infinityx'), parseFloat('e5'), parseFloat('1e'), parseFloat('1.'), parseFloat('.')].join(' ')"
        ),
        "3.14 -50 Infinity NaN 1 1 NaN"
    );
    assert_eq!(
        text(
            "[isNaN('abc'), isNaN('12'), Number.parseInt === parseInt, Number.parseFloat === parseFloat].join(' ')"
        ),
        "true false true true"
    );
    assert_eq!(
        text(
            "var s = Symbol('q'); var o = {}; o[s] = 1; var k = {}; k[Symbol.toPrimitive] = function () { return s; }; String(o.hasOwnProperty(k))"
        ),
        "true"
    );
}

#[test]
fn array_index_accessors_grow_length_and_primitives_observe_symbols() {
    assert_eq!(
        text(
            "var arr = [0, 1]; Object.defineProperty(arr, '2', { get: function () { return '20'; }, configurable: true }); String(arr.length)"
        ),
        "3"
    );
    assert_eq!(text("'atruebtruec'.split(true).join(',')"), "a,b,c");
    // A primitive separator is never asked for @@split (ECMA-262 22.1.3.23 step 2), so an
    // inherited symbol getter is not observed.
    assert_eq!(
        text(
            "Object.defineProperty(Boolean.prototype, Symbol.split, { get: function () { throw 'should not be called'; } }); 'atruebtruec'.split(true).join()"
        ),
        "a,b,c"
    );
    assert_eq!(
        text(
            "var d = Object.getOwnPropertyDescriptor('abc', '0'); [d.value, d.writable, d.enumerable, d.configurable].join(' ')"
        ),
        "a false true false"
    );
    assert!(matches!(
        runtime().eval("switch (0) { case 1: let f = 0; default: var f }"),
        Err(EvalError::Source(_))
    ));
    assert!(matches!(
        runtime().eval("switch (0) { case 1: var f; default: const f = 0 }"),
        Err(EvalError::Source(_))
    ));
    assert!(matches!(
        runtime().eval("switch (0) { case 1: let g; case 2: let g; }"),
        Err(EvalError::Source(_))
    ));
}

#[test]
fn promise_combinators_settle_in_node_order() {
    let mut runtime = runtime();
    runtime
        .eval(
            "var log = []; \
             Promise.all([1, Promise.resolve(2), 3]).then(function (v) { log.push('all ' + v.join(',')); }); \
             Promise.race([new Promise(function () {}), Promise.resolve('first')]).then(function (v) { log.push('race ' + v); }); \
             Promise.allSettled([Promise.resolve(1), Promise.reject('no')]).then(function (v) { log.push('settled ' + v.map(function (x) { return x.status + ':' + (x.value !== undefined ? x.value : x.reason); }).join(',')); }); \
             Promise.all([]).then(function (v) { log.push('empty ' + v.length); }); \
             Promise.all([Promise.reject('bad'), 1]).catch(function (e) { log.push('rej ' + e); });",
        )
        .expect("schedule");
    assert_eq!(
        runtime.eval("log.join(' | ')").expect("read"),
        Completion::String(
            "empty 0 | all 1,2,3 | race first | settled fulfilled:1,rejected:no | rej bad".into()
        )
    );
}

#[test]
fn template_literals_join_their_substitutions() {
    assert_eq!(text("`a${1 + 1}b`"), "a2b");
    assert_eq!(text("`x${'y'}`"), "xy");
    assert_eq!(text("`${{ toString() { return 'T'; } }}`"), "T");
    assert_eq!(
        text("`${{ valueOf() { return 5; }, toString() { return 'S'; } }}`"),
        "S"
    );
    assert_eq!(
        text("String(`a${`b${1}c`}d`.length) + ' ' + `a${`b${1}c`}d`"),
        "5 ab1cd"
    );
    assert_eq!(
        text(
            "`line1
line2`"
        ),
        "line1
line2"
    );
    assert_eq!(text("`it's \\ \\u0041`"), "it's  A");
    assert_eq!(text("`` + ''"), "");
    assert_eq!(thrown("`${Symbol()}`").0, "TypeError");
}

#[test]
fn default_and_rest_parameters() {
    assert_eq!(
        text(
            "function f(a, b = a + 1, c = 10) { return [a, b, c].join(','); } [f(1), f(1, undefined, undefined), f(1, 5, null)].join(' ')"
        ),
        "1,2,10 1,2,10 1,5,"
    );
    assert_eq!(
        text(
            "function g(a, ...rest) { return rest.length + ':' + rest.join('|'); } g(1, 2, 3) + ' ' + g()"
        ),
        "2:2|3 0:"
    );
    assert_eq!(
        text("function h(...all) { return all.length; } h() + ' ' + h(1, 2)"),
        "0 2"
    );
    assert_eq!(
        text(
            "var o = { m(x = 'd') { return x; } }; o.m() + ' ' + (function (a = 1) { return a; })(undefined)"
        ),
        "d 1"
    );
    assert_eq!(
        text("function p(a = () => q, q = 2) { return a(); } String(p())"),
        "2"
    );
    assert_eq!(
        text(
            "function w(x, y = x * 2, ...z) { return x + y + z.length; } w(1) + ' ' + w(1, 1, 7, 8)"
        ),
        "3 4"
    );
    assert!(matches!(
        runtime().eval("function bad(...a, b) {}"),
        Err(EvalError::Source(_))
    ));
}

#[test]
fn indirect_eval_runs_scripts_in_the_global_scope() {
    assert_eq!(
        text(
            "var x = 5; [eval('x * 2'), eval(5), typeof eval, (0, eval)('1 + 2'), eval('var zz = 3') === undefined, zz].join(' ')"
        ),
        "10 5 function 3 true 3"
    );
    assert_eq!(
        text("String([11].every(function () { return this === eval; }, eval))"),
        "true"
    );
    assert_eq!(thrown("eval('+')").0, "SyntaxError");
}

#[test]
fn destructuring_declarations_and_parameters() {
    assert_eq!(text("let [a, b] = [1, 2]; String(a + b)"), "3");
    assert_eq!(
        text(
            "var [x, , y = 5, ...rest] = [1, 2, undefined, 4, 5]; [x, y, rest.join('|')].join(' ')"
        ),
        "1 5 4|5"
    );
    assert_eq!(
        text("const {p, q: r = 9, ['k' + 1]: s} = {p: 'P', k1: 'S'}; [p, r, s].join(' ')"),
        "P 9 S"
    );
    assert_eq!(
        text("let {m: {n: [deep]}} = {m: {n: [7]}}; String(deep)"),
        "7"
    );
    assert_eq!(
        text(
            "function f([a, b], {c} = {c: 3}) { return a + b + c; } String(f([1, 2])) + ' ' + f([1, 1], {c: 1})"
        ),
        "6 3"
    );
    assert_eq!(
        text("function* g() { yield 1; yield 2; } let [g1, g2, g3] = g(); [g1, g2, g3].join(',')"),
        "1,2,"
    );
    assert_eq!(thrown("let {z} = null;").0, "TypeError");
    assert_eq!(thrown("let [z] = 5;").0, "TypeError");
    assert!(matches!(
        runtime().eval("let [z];"),
        Err(EvalError::Source(_))
    ));
}

#[test]
fn array_from_async_collects_each_kind_of_source() {
    let mut runtime = runtime();
    runtime
        .eval(
            "var log = []; \
             Array.fromAsync([1, Promise.resolve(2), 3]).then(function (a) { log.push('a:' + a.join(',')); }); \
             var it = { [Symbol.asyncIterator]() { var i = 0; return { next() { i++; return Promise.resolve({ value: i, done: i > 2 }); } }; } }; \
             Array.fromAsync(it).then(function (a) { log.push('gen:' + a.join(',')); }); \
             Array.fromAsync({ length: 2, 0: 'a', 1: 'b' }, function (x) { return x + '!'; }).then(function (a) { log.push('al:' + a.join(',')); }); \
             Array.fromAsync([1, 2], function (x) { return Promise.resolve(x * 10); }).then(function (a) { log.push('map:' + a.join(',')); }); \
             Array.fromAsync([], 5).catch(function (e) { log.push('bad:' + e.name); }); \
             Array.fromAsync(5).then(function (a) { log.push('num:' + a.length); });",
        )
        .expect("schedule");
    assert_eq!(
        runtime.eval("log.sort().join(' | ')").expect("read"),
        Completion::String(
            "a:1,2,3 | al:a!,b! | bad:TypeError | gen:1,2 | map:10,20 | num:0".into()
        )
    );
    assert_eq!(
        runtime
            .eval("Array.fromAsync.length + ' ' + Array.fromAsync.name")
            .expect("shape"),
        Completion::String("1 fromAsync".into())
    );
}

#[test]
fn spread_in_array_literals_and_calls() {
    assert_eq!(text("var a = [1, 2]; [...a, 3].join(',')"), "1,2,3");
    assert_eq!(
        text("function f(x, y, z) { return [x, y, z].join(':'); } f(...[1, 2], 3)"),
        "1:2:3"
    );
    assert_eq!(
        text("var o = { m(...r) { return this.k + r.length; }, k: 10 }; String(o.m(...[1, 2, 3]))"),
        "13"
    );
    assert_eq!(
        text(
            "[String(new Date(...[0]).getTime()), String(Math.max(...[1, 5, 3])), String([...[, 2]].length), [1, ...[2, 3], 4].join(',')].join(' ')"
        ),
        "0 5 2 1,2,3,4"
    );
}

#[test]
fn string_iterator_steps_by_code_point() {
    assert_eq!(text("[...'hi'].join('|')"), "h|i");
    assert_eq!(text("String([...'a\u{1F600}b'].length)"), "3");
    assert_eq!(
        text("var s = ''; for (var c of 'h\\u00e9llo') s += c; s"),
        "h\u{e9}llo"
    );
    assert_eq!(
        text(
            "var it = 'ab'[Symbol.iterator](); it.next().value + it[Symbol.iterator]().next().value"
        ),
        "ab"
    );
    assert_eq!(text("String('ab'[Symbol.iterator]().next().done)"), "false");
}

#[test]
fn string_match_all_and_regexp_iterator() {
    assert_eq!(
        text("[...'a1b2c3'.matchAll(/\\d/g)].map(m => m[0] + '@' + m.index).join(',')"),
        "1@1,2@3,3@5"
    );
    assert_eq!(
        text("[...'xaxbx'.matchAll('x')].map(m => m.index).join(',')"),
        "0,2,4"
    );
    assert_eq!(
        text("[...'ab'.matchAll(/(?:)/g)].map(m => m.index).join(',')"),
        "0,1,2"
    );
    assert_eq!(
        text("[...'ab'.matchAll()].map(m => m.index).join(',')"),
        "0,1,2"
    );
    assert_eq!(thrown("'a'.matchAll(/a/)").0, "TypeError");
    assert_eq!(
        text(
            "var r = /a/g; r.lastIndex = 2; [...'aaaa'.matchAll(r)].map(m => m.index).join(',') + ':' + r.lastIndex"
        ),
        "2,3:2"
    );
    assert_eq!(
        text(
            "var it = 'a'.matchAll(/a/g); it.next(); String(it.next().done) + String(it.next().done)"
        ),
        "truetrue"
    );
    assert_eq!(
        text("var it = 'a'.matchAll(/a/g); String(it[Symbol.iterator]() === it)"),
        "true"
    );
    assert_eq!(
        text("[...'a1'.matchAll(/([a-z])(\\d)/g)][0].slice(1).join('|')"),
        "a|1"
    );
    assert_eq!(
        text("String([...RegExp.prototype[Symbol.matchAll].call(/a/, 'aa')].length)"),
        "1"
    );
    assert_eq!(text("String('abc'.matchAll(/z/g).next().done)"), "true");
}

#[test]
fn async_arrow_functions_await_and_keep_this() {
    let mut runtime = runtime();
    runtime
        .eval(
            "var log = []; \
             var double = async (x) => x * 2; \
             double(3).then(function (v) { log.push('double ' + v); }); \
             var inc = async x => await x + 1; \
             inc(4).then(function (v) { log.push('inc ' + v); }); \
             var o = { v: 7, m() { return (async () => this.v)(); } }; \
             o.m().then(function (v) { log.push('this ' + v); }); \
             var async = function (x) { return x + 1; }; \
             log.push('call ' + async(1)); \
             log.push((async () => 1)() instanceof Promise ? 'promise' : 'other');",
        )
        .expect("schedule");
    assert_eq!(
        runtime.eval("log.join(' | ')").expect("read"),
        Completion::String("call 2 | promise | double 6 | this 7 | inc 5".into())
    );
}

#[test]
fn function_constructor_builds_functions_in_the_global_scope() {
    assert_eq!(text("Function('a', 'b', 'return a + b')(2, 3)"), "5");
    assert_eq!(text("new Function('return 42;')()"), "42");
    assert_eq!(text("typeof Function()()"), "undefined");
    assert_eq!(text("Function('return typeof anonymous')()"), "undefined");
    assert_eq!(
        text("String(Function('return this;')() === globalThis)"),
        "true"
    );
    assert_eq!(
        thrown("Function('}); evil(); (function(){')").0,
        "SyntaxError"
    );
}

#[test]
fn strict_code_keeps_this_and_throws_on_refused_writes() {
    assert_eq!(
        text("String((function () { 'use strict'; return this; })())"),
        "undefined"
    );
    assert_eq!(
        text("String((function () { return typeof this; })())"),
        "object"
    );
    assert_eq!(
        text("String((function () { 'a'; 'use strict'; return this; })())"),
        "undefined"
    );
    assert_eq!(
        text("String((function () { 1; 'use strict'; return typeof this; })())"),
        "object"
    );
    assert_eq!(
        text("String((function () { 'use strict'; return (function () { return this; })(); })())"),
        "undefined"
    );
    assert_eq!(
        text(
            "(function () { 'use strict'; var o = Object.freeze({ a: 1 }); try { o.a = 2; return 'no'; } catch (e) { return e.name; } })()"
        ),
        "TypeError"
    );
    assert_eq!(
        text("String((function () { var o = Object.freeze({ a: 1 }); o.a = 2; return o.a; })())"),
        "1"
    );
    assert_eq!(
        text(
            "(function () { 'use strict'; var o = Object.preventExtensions({}); try { o.x = 1; return 'no'; } catch (e) { return e.name; } })()"
        ),
        "TypeError"
    );
    assert_eq!(
        text(
            "(function () { 'use strict'; var o = { get g() { return 1; } }; try { o.g = 2; return 'no'; } catch (e) { return e.name; } })()"
        ),
        "TypeError"
    );
    assert_eq!(
        text(
            "(function () { 'use strict'; var a = Object.freeze([1]); try { a[0] = 2; return 'no'; } catch (e) { return e.name; } })()"
        ),
        "TypeError"
    );
    assert_eq!(
        thrown("'use strict'; undeclaredTop = 1").0,
        "ReferenceError"
    );

    let mut runtime = runtime();
    runtime
        .eval("(function () { 'use strict'; try { notDeclaredHere = 1; } catch (e) {} })()")
        .expect("strict assignment");
    assert_eq!(
        runtime.eval("typeof notDeclaredHere").expect("read"),
        Completion::String("undefined".into())
    );
}

#[test]
fn finally_blocks_run_on_every_exit() {
    assert_eq!(
        text("var log = []; try { log.push('t'); } finally { log.push('f'); } log.join(',')"),
        "t,f"
    );
    assert_eq!(
        text(
            "(function () { var log = []; try { try { throw 'x'; } finally { log.push('f'); } } catch (e) { log.push('c' + e); } return log.join(','); })()"
        ),
        "f,cx"
    );
    assert_eq!(
        text(
            "var o = []; function h() { try { return 'r'; } finally { o.push('f'); } } h() + ':' + o.join(',')"
        ),
        "r:f"
    );
    assert_eq!(
        text("String((function () { try { return 1; } finally { return 2; } })())"),
        "2"
    );
    assert_eq!(
        text(
            "var o = []; for (var i = 0; i < 3; i++) { try { if (i == 1) break; o.push('b' + i); } finally { o.push('f' + i); } } o.join(',')"
        ),
        "b0,f0,f1"
    );
    assert_eq!(
        text(
            "var o = []; for (var j = 0; j < 3; j++) { try { if (j == 1) continue; o.push('c' + j); } finally { o.push('g' + j); } } o.join(',')"
        ),
        "c0,g0,g1,c2,g2"
    );
    assert_eq!(
        text(
            "var L = []; function n() { try { try { return 'x'; } finally { L.push('i'); } } finally { L.push('o'); } } n() + ':' + L.join(',')"
        ),
        "x:i,o"
    );
    assert_eq!(
        text(
            "String((function () { try { try { throw 'a'; } finally { throw 'b'; } } catch (e) { return e; } })())"
        ),
        "b"
    );
    assert_eq!(
        text(
            "var o = []; outer: for (var p = 0; p < 2; p++) { for (var q = 0; q < 2; q++) { try { if (q == 1) break outer; o.push('' + p + q); } finally { o.push('f' + p + q); } } } o.join(',')"
        ),
        "00,f00,f01"
    );
    assert_eq!(
        text(
            "var r = []; try { throw 1; } catch (e) { r.push('c'); } finally { r.push('f'); } r.join(',')"
        ),
        "c,f"
    );
    assert_eq!(
        text(
            "var r = []; (function () { try { throw 1; } catch (e) { return 'c'; } finally { r.push('f'); } })(); r.join(',')"
        ),
        "f"
    );
}

#[test]
fn array_from_reads_iterables_and_array_likes() {
    assert_eq!(
        text(
            "var items = {}; var n = 0; items[Symbol.iterator] = function () { return { next: function () { return n++ < 2 ? { done: false, value: {} } : { done: true }; } }; }; String(Array.from(items).length)"
        ),
        "2"
    );
    assert_eq!(
        text(
            "var items = {}; var n = 0; items[Symbol.iterator] = function () { return { next: function () { return n++ < 2 ? { done: false, value: 7 } : { done: true }; } }; }; Array.from(items, function (v, i) { return v + i; }).join(',')"
        ),
        "7,8"
    );
    assert_eq!(text("Array.from([, 1]).join('|')"), "|1");
    assert_eq!(text("String(Array.from([, 1])[0] === undefined)"), "true");
    assert_eq!(
        thrown("Array.from({ [Symbol.iterator]: 1 })").0,
        "TypeError"
    );
    assert_eq!(text("String(Array.from('a\\u{1F600}b').length)"), "3");
    assert_eq!(
        text("String(Array.from({ length: 2, 0: 'a', 1: 'b' }).join(''))"),
        "ab"
    );
}

#[test]
fn accessors_capture_the_outer_bindings_they_use() {
    assert_eq!(
        text(
            "(function () { let x = 5; var o = { get g() { return x; } }; return String(o.g); })()"
        ),
        "5"
    );
    assert_eq!(
        text(
            "(function () { var x = 6; var o = { set s(v) { x = v; } }; o.s = 9; return String(x); })()"
        ),
        "9"
    );
}

#[test]
fn classes_without_heritage_define_their_members() {
    assert_eq!(
        text("class A { m() { return 1; } } String(new A().m())"),
        "1"
    );
    assert_eq!(text("class A { m() { return 1; } } typeof A"), "function");
    assert_eq!(
        text("class A { m() { return 1; } } String(Object.keys(A.prototype).length)"),
        "0"
    );
    assert_eq!(thrown("class B {} B()").0, "TypeError");
    assert_eq!(text("class C { static s() { return 'st'; } } C.s()"), "st");
    assert_eq!(text("class D { get g() { return 'gg'; } } new D().g"), "gg");
    assert_eq!(
        text("class D { get g() { return 'gg'; } } String(Object.keys(D.prototype).length)"),
        "0"
    );
    assert_eq!(
        text("class E { constructor(x) { this.x = x; } } String(new E(4).x)"),
        "4"
    );
    assert_eq!(
        text("(function () { try { G; } catch (e) { return e.name; } class G {} })()"),
        "ReferenceError"
    );
    assert_eq!(text("String(new (class { m() { return 5; } })().m())"), "5");
    assert_eq!(
        text("class I { m() { return this; } } String(new I().m.call(undefined))"),
        "undefined"
    );
    assert_eq!(
        text("class K { ['c' + 'k']() { return 'ck'; } } new K().ck()"),
        "ck"
    );
    assert_eq!(text("class L {} String(new L() instanceof L)"), "true");
    assert!(matches!(
        runtime().eval("switch (0) { case 1: class f {} default: var f }"),
        Err(EvalError::Source(error)) if error.kind == SourceErrorKind::Syntax
    ));
}

#[test]
fn functions_have_a_length_that_stops_at_the_first_default() {
    assert_eq!(text("String((function (a, b) {}).length)"), "2");
    assert_eq!(text("String((function (a, b = 1, c) {}).length)"), "1");
    assert_eq!(text("String((function (...r) {}).length)"), "0");
    assert_eq!(text("String(((a, b) => 0).length)"), "2");
    assert_eq!(text("String((function ({ x }, y) {}).length)"), "2");
    assert_eq!(
        text("var f = function (a) {}; String(delete f.length) + ':' + String(f.length)"),
        "true:0"
    );
    assert_eq!(
        text("String(Object.getOwnPropertyDescriptor(function (a) {}, 'length').writable)"),
        "false"
    );
    assert_eq!(
        text(
            "var obj = function (a, b) { return a + b; }; obj[1] = true; String(Array.prototype.indexOf.call(obj, true))"
        ),
        "1"
    );
}

#[test]
fn async_generator_functions_parse_and_redeclare_like_generators() {
    assert_eq!(text("typeof (async function* g() {})"), "function");
    assert_eq!(text("var o = { async *m() {} }; typeof o.m"), "function");
    assert_eq!(
        text("switch (0) { default: async function* h() {} } 'ok'"),
        "ok"
    );
    assert!(matches!(
        runtime().eval("switch (0) { case 1: async function* f() {} default: var f }"),
        Err(EvalError::Source(error)) if error.kind == SourceErrorKind::Syntax
    ));
    // Calling one makes an async generator object, which is tagged as such.
    assert_eq!(
        text("Object.prototype.toString.call((async function* k() {})())"),
        "[object AsyncGenerator]"
    );
}

#[test]
fn array_mutators_throw_when_a_write_is_refused() {
    assert_eq!(thrown("Object.freeze([1]).push(2)").0, "TypeError");
    assert_eq!(
        thrown("Array.prototype.unshift.call(Object.freeze([1]), 0)").0,
        "TypeError"
    );
    assert_eq!(
        thrown("var o = { length: 1, 0: 'a' }; Object.defineProperty(o, 'length', { writable: false }); Array.prototype.push.call(o, 'b')").0,
        "TypeError"
    );
    assert_eq!(text("var b = [1]; b.push(2); String(b.length)"), "2");
}

#[test]
fn refused_prototype_changes_and_assigns_throw() {
    assert_eq!(
        thrown("Object.setPrototypeOf(Object.preventExtensions({}), {})").0,
        "TypeError"
    );
    assert_eq!(
        thrown("var p = Object.preventExtensions({}); p.__proto__ = {};").0,
        "TypeError"
    );
    assert_eq!(
        thrown("Object.assign(Object.freeze({ a: 1 }), { a: 2 })").0,
        "TypeError"
    );
    assert_eq!(
        thrown("Object.assign(Object.preventExtensions({}), { a: 1 })").0,
        "TypeError"
    );
    assert_eq!(
        thrown("Object.assign(Object.freeze([1]), { 0: 2 })").0,
        "TypeError"
    );
    assert_eq!(
        text("var t = {}; Object.assign(t, { a: 1 }); String(t.a)"),
        "1"
    );
}

#[test]
fn object_from_entries_and_array_from_close_the_iterator_on_entry_errors() {
    assert_eq!(text("Object.fromEntries([['a', 1], ['b', 2]]).b"), "2");
    assert_eq!(
        text(
            "var i = 0; var it = { [Symbol.iterator]() { return { next() { return i++ < 2 ? { done: false, value: ['k' + i, i] } : { done: true }; } }; } }; String(Object.fromEntries(it).k1)"
        ),
        "1"
    );
    // A null entry closes the iterator. Test262 requires that a non-object result does not, so
    // that case is checked against the spec rather than node.
    assert_eq!(
        text(
            "(function () { var c = 0; var it = { [Symbol.iterator]() { return { next() { return { done: false, value: null }; }, return() { c++; return {}; } }; } }; try { Object.fromEntries(it); return 'no'; } catch (e) { return e.name + c; } })()"
        ),
        "TypeError1"
    );
    assert_eq!(
        text(
            "(function () { var c = 0; var it = { [Symbol.iterator]() { return { next() { return null; }, return() { c++; return {}; } }; } }; try { Object.fromEntries(it); return 'no'; } catch (e) { return e.name + c; } })()"
        ),
        "TypeError0"
    );
    assert_eq!(
        text(
            "(function () { var c = 0; var it = { [Symbol.iterator]() { return { next() { return { done: false, value: 1 }; }, return() { c++; return {}; } }; } }; try { Array.from(it, function () { throw new RangeError('x'); }); return 'no'; } catch (e) { return e.name + c; } })()"
        ),
        "RangeError1"
    );
}

#[test]
fn object_assign_wraps_primitives_and_copies_string_indices() {
    assert_eq!(text("typeof Object.assign(1)"), "object");
    assert_eq!(
        text("var r = Object.assign({}, 'ab'); r[0] + r[1] + String(r.length)"),
        "abundefined"
    );
    assert_eq!(text("String(Object.assign({}, null, { x: 1 }).x)"), "1");
}

#[test]
fn array_fill_boxes_its_receiver_and_throws_on_a_frozen_array() {
    assert_eq!(
        text("String(Array.prototype.fill.call(true) instanceof Boolean)"),
        "true"
    );
    assert_eq!(thrown("Object.freeze([1, 2]).fill(0)").0, "TypeError");
    assert_eq!(text("[1, 2, 3].fill(9, 1).join()"), "1,9,9");
}

#[test]
fn match_results_name_the_string_they_matched() {
    assert_eq!(
        text("String.prototype.match.call(1020, /0/).input === '1020' ? 'yes' : 'no'"),
        "yes"
    );
    assert_eq!(
        text(
            "(function () { var m = RegExp.prototype[Symbol.matchAll]; delete RegExp.prototype[Symbol.matchAll]; try { 'a'.matchAll(/a/g); return 'no'; } catch (e) { return e.name; } finally { RegExp.prototype[Symbol.matchAll] = m; } })()"
        ),
        "TypeError"
    );
}

#[test]
fn is_regexp_reads_symbol_match_before_the_brand() {
    assert_eq!(
        thrown("var o = {}; Object.defineProperty(o, Symbol.match, { get() { throw new RangeError('x'); } }); ''.endsWith(o)").0,
        "RangeError"
    );
    assert_eq!(
        text("var re = /a/; re[Symbol.match] = false; String('/a/'.startsWith(re))"),
        "true"
    );
}

#[test]
fn array_of_constructs_its_result_from_this() {
    assert_eq!(
        text(
            "function C(n) { this.n = n; } var r = Array.of.call(C, 1, 2); String(r.n) + ':' + String(r.length) + ':' + String(r[1])"
        ),
        "2:2:2"
    );
    assert_eq!(text("String(Array.of(7).length)"), "1");
}

#[test]
fn object_assign_copies_enumerable_symbol_keys() {
    assert_eq!(
        text(
            "var sym = Symbol(); var t = { [sym]: 1 }; Object.seal(t); Object.assign(t, { [sym]: 2 }); String(t[sym])"
        ),
        "2"
    );
    assert_eq!(
        text(
            "var s = Symbol('hidden'); var src = {}; Object.defineProperty(src, s, { value: 5, enumerable: false }); String(s in Object.assign({}, src))"
        ),
        "false"
    );
}

#[test]
fn define_properties_stores_array_index_names_as_elements() {
    assert_eq!(
        text("var a = [0]; Object.defineProperties(a, { '0': { value: 12 } }); String(a[0])"),
        "12"
    );
    assert_eq!(
        text(
            "var b = []; b.length = 3; Object.defineProperties(b, { '3': { value: 26 } }); String(b.length)"
        ),
        "4"
    );
}

#[test]
fn uri_functions_encode_and_decode_utf8_escapes() {
    assert_eq!(text("encodeURIComponent('a b/\\u00e9')"), "a%20b%2F%C3%A9");
    assert_eq!(
        text("encodeURI('http://x/a b?c=d#f')"),
        "http://x/a%20b?c=d#f"
    );
    assert_eq!(text("decodeURI('%23%20')"), "%23 ");
    assert_eq!(text("decodeURIComponent('%23%C3%A9')"), "#\u{e9}");
    assert_eq!(text("encodeURIComponent('\\uD83D\\uDE00')"), "%F0%9F%98%80");
    assert_eq!(thrown("decodeURIComponent('%')").0, "URIError");
    assert_eq!(thrown("encodeURIComponent('\\uD800')").0, "URIError");
    assert_eq!(thrown("decodeURIComponent('%C3')").0, "URIError");
}

#[test]
fn math_sum_precise_rounds_the_exact_sum_once() {
    // node has no Math.sumPrecise, so these follow the specified exact sum.
    assert_eq!(
        text("String(Math.sumPrecise([1e308, 1e308, -1e308]) === 1e308)"),
        "true"
    );
    assert_eq!(text("String(Math.sumPrecise([0.1, 0.1]) === 0.2)"), "true");
    assert_eq!(text("String(Math.sumPrecise([1, 2, 3]) === 6)"), "true");
    assert_eq!(
        text(
            "String(Math.sumPrecise([1e308, 1e308, 0.1, 0.1, 1e30, 0.1, -1e30, -1e308, -1e308]) === 0.30000000000000004)"
        ),
        "true"
    );
    assert_eq!(text("String(Object.is(Math.sumPrecise([]), -0))"), "true");
    assert_eq!(
        text("String(isNaN(Math.sumPrecise([Infinity, -Infinity])))"),
        "true"
    );
    assert_eq!(thrown("Math.sumPrecise(['1'])").0, "TypeError");
}

#[test]
fn array_to_locale_string_calls_each_element_method() {
    assert_eq!(
        text(
            "Boolean.prototype.toLocaleString = function () { return 'b'; }; [true, undefined, true].toLocaleString()"
        ),
        "b,,b"
    );
    assert_eq!(text("[1, 'x', null].toLocaleString()"), "1,x,");
}

#[test]
fn strict_deletes_throw_and_index_stores_reach_inherited_setters() {
    assert_eq!(
        text(
            "(function () { 'use strict'; var o = Object.seal({ a: 1 }); try { delete o.a; return 'no'; } catch (e) { return e.name; } })()"
        ),
        "TypeError"
    );
    assert_eq!(
        text("String((function () { var o = Object.seal({ a: 1 }); return delete o.a; })())"),
        "false"
    );
    assert_eq!(
        text(
            "var calls = 0; Object.defineProperty(Array.prototype, '0', { set(v) { calls++; }, configurable: true }); var a = []; a[0] = 5; var r = a.hasOwnProperty(0) + ':' + calls; delete Array.prototype[0]; r"
        ),
        "false:1"
    );
}

#[test]
fn proxies_forward_to_their_handler_traps() {
    assert_eq!(
        text("new Proxy({ a: 1 }, { get(t, k) { return k === 'a' ? 42 : t[k]; } }).a"),
        "42"
    );
    assert_eq!(
        text("String('zzq' in new Proxy({}, { has(t, k) { return k === 'zzq'; } }))"),
        "true"
    );
    assert_eq!(
        text(
            "String(Reflect.deleteProperty(new Proxy({}, { deleteProperty() { return false; } }), 'qqx'))"
        ),
        "false"
    );
    assert_eq!(
        text(
            "var log = []; var q = new Proxy({}, { set(t, k, v) { log.push(k); t[k] = v; return true; } }); q.z = 3; log.join(',') + ':' + q.z"
        ),
        "z:3"
    );
    assert_eq!(
        text("Object.keys(new Proxy({ x: 1, y: 2 }, {})).join(',')"),
        "x,y"
    );
    assert_eq!(text("String(Array.isArray(new Proxy([], {})))"), "true");
    assert_eq!(
        text(
            "String(new Proxy(function () { return 7; }, { apply(t, th, args) { return 9; } })())"
        ),
        "9"
    );
    assert_eq!(
        text(
            "var seen; var p = new Proxy({}, { get(t, k) { seen = k; return 1; } }); var key = 'ab' + 'cd'; String(p[key]) + ':' + seen"
        ),
        "1:abcd"
    );
    assert_eq!(
        text(
            "var r = Proxy.revocable({}, {}); r.revoke(); try { r.proxy.x; 'no' } catch (e) { e.name }"
        ),
        "TypeError"
    );
}

#[test]
fn own_key_listings_and_proxy_invariants_follow_the_spec() {
    assert_eq!(text("Object.values('ab').join(',')"), "a,b");
    assert_eq!(text("String(Object.entries('ab').length)"), "2");
    assert_eq!(
        text(
            "String(Reflect.ownKeys(Object.getOwnPropertyDescriptors({ [Symbol('a')]: 1 })).length)"
        ),
        "1"
    );
    assert_eq!(
        text("Reflect.ownKeys(Object.getOwnPropertyDescriptors([1])).join(',')"),
        "0,length"
    );
    assert_eq!(
        text("Object.keys(Object.getOwnPropertyDescriptors('ab')).join(',')"),
        "0,1,length"
    );
    assert_eq!(
        text("const a = []; a[5] = 1; a.foo = 2; Object.getOwnPropertyNames(a).join(',')"),
        "5,length,foo"
    );
    assert_eq!(
        thrown("Object.getOwnPropertyNames(new Proxy({}, { ownKeys() { return ['a', 'a']; } }))").0,
        "TypeError"
    );
    assert_eq!(
        text(
            "Object.keys(new Proxy({}, { ownKeys() { return [Symbol('s'), 'x']; }, getOwnPropertyDescriptor() { return { value: 1, enumerable: true, configurable: true }; } })).join(',')"
        ),
        "x"
    );
    assert_eq!(
        text(
            "let n = 0; Object.getOwnPropertyNames(new Proxy({ a: 1 }, { getOwnPropertyDescriptor() { n++; return undefined; } })); String(n)"
        ),
        "0"
    );
    assert_eq!(
        text(
            "let n = 0; Object.assign({}, new Proxy({ a: 1 }, { getOwnPropertyDescriptor(t, k) { n++; return Reflect.getOwnPropertyDescriptor(t, k); } })); String(n)"
        ),
        "1"
    );
    assert_eq!(
        text("const o = new String('abc'); Object.freeze(o); String(Object.isFrozen(o))"),
        "true"
    );
    assert_eq!(
        text("const a = [1, 2]; Object.freeze(a); String(Object.isFrozen(a)) + ':' + a.length"),
        "true:2"
    );
    assert_eq!(
        thrown("Object.freeze(new Proxy({ a: 1 }, { defineProperty() { return false; } }))").0,
        "TypeError"
    );
    assert_eq!(
        thrown("Object.freeze(new Proxy({ a: 1 }, { preventExtensions() { return false; } }))").0,
        "TypeError"
    );
    assert_eq!(
        text(
            "String(Reflect.preventExtensions(new Proxy({}, { preventExtensions() { return false; } })))"
        ),
        "false"
    );
    assert_eq!(
        text(
            "const o = { get a() { Object.defineProperty(this, 'b', { enumerable: false }); return 1; }, b: 2, c: 3 }; Object.values(o).join(',')"
        ),
        "1,3"
    );
    assert_eq!(
        thrown("Object.getOwnPropertyDescriptor(new Proxy(Object.freeze({ a: 1 }), { getOwnPropertyDescriptor() { return undefined; } }), 'a')").0,
        "TypeError"
    );
    assert_eq!(
        thrown("Object.defineProperty(new Proxy({}, { defineProperty() { return true; } }), 'a', { value: 1, configurable: false })").0,
        "TypeError"
    );
    assert_eq!(
        text(
            "const s = Symbol('k'); Object.getOwnPropertyDescriptor(Object.defineProperties({}, { [s]: { value: 4, enumerable: true } }), s).value"
        ),
        "4"
    );
    assert_eq!(
        text(
            "const keys = []; for (const k in new Proxy({ a: 1 }, { ownKeys() { return ['a', Symbol('s')]; } })) keys.push(k); keys.join(',')"
        ),
        "a"
    );
    assert_eq!(
        text("JSON.stringify(new Proxy({ a: 1 }, { ownKeys() { return ['a', Symbol('s')]; } }))"),
        "{\"a\":1}"
    );
}

#[test]
fn native_errors_inherit_error_and_tags_follow_the_proxy_target() {
    assert_eq!(
        text(
            "String(Object.getPrototypeOf(EvalError) === Error && Object.getPrototypeOf(URIError) === Error)"
        ),
        "true"
    );
    assert_eq!(
        text(
            "Object.prototype.toString.call(Error()) + ' ' + Object.prototype.toString.call(Object.create(Error.prototype))"
        ),
        "[object Error] [object Object]"
    );
    assert_eq!(
        text(
            "Object.prototype.toString.call(new Proxy([], {})) + ' ' + Object.prototype.toString.call(new Proxy(function () {}, {}))"
        ),
        "[object Array] [object Function]"
    );
    assert_eq!(
        text("Object.prototype.toString.call(new Proxy(new Proxy([], {}), {}))"),
        "[object Array]"
    );
    assert_eq!(
        thrown("var s = new Proxy({}, { getPrototypeOf() { throw new RangeError('boom'); } }); Object.create(s).__lookupGetter__('x')").0,
        "RangeError"
    );
    assert_eq!(
        thrown("var p = new Proxy({}, { setPrototypeOf() { throw new RangeError('boom'); } }); p.__proto__ = {};").0,
        "RangeError"
    );
    assert_eq!(
        thrown("var g = Object.getOwnPropertyDescriptor(Object.prototype, '__proto__').get; g.call(new Proxy({}, { getPrototypeOf() { throw new RangeError('boom'); } }))").0,
        "RangeError"
    );
}

#[test]
fn array_length_stays_logical_beyond_the_element_store() {
    assert_eq!(
        text("var x = []; x.length = 4294967295; String(x.length)"),
        "4294967295"
    );
    assert_eq!(
        text("var y = []; y[4294967294] = 1; String(y.length)"),
        "4294967295"
    );
    assert_eq!(text("var z = []; z.length = 5; String(z.length)"), "5");
    assert_eq!(
        text("var w = [1, 2, 3]; w.length = 1; String(w.length) + ':' + String(w[1])"),
        "1:undefined"
    );
    assert_eq!(
        text("var q = []; try { q.length = 4294967296; 'no' } catch (e) { e.name }"),
        "RangeError"
    );
    assert_eq!(text("var s = []; s[10] = 'a'; String(s.length)"), "11");
    assert_eq!(text("String(new Array(1000000).length)"), "1000000");
    assert_eq!(
        text("var c = [0, 1]; c[999999] = 2; String(c.map(function (x) { return x; }).length)"),
        "1000000"
    );
    assert_eq!(
        text(
            "var x = []; var k = 1; for (var i = 0; i < 32; i++) { k = k * 2; x[k - 2] = k; } \
             k = 1; var ok = true; for (i = 0; i < 32; i++) { k = k * 2; if (x[k - 2] !== k) ok = false; } \
             String(ok) + ':' + String(x.length)"
        ),
        "true:4294967295"
    );
    assert_eq!(
        text("var y = []; y[1048576] = 1; y[1048577] = 2; String(y.length) + ':' + y[1048577]"),
        "1048578:2"
    );
}

#[test]
fn object_value_of_and_regexp_search_arguments() {
    assert_eq!(
        thrown("Object.prototype.valueOf.call(undefined)").0,
        "TypeError"
    );
    assert_eq!(text("typeof Object.prototype.valueOf.call(1)"), "object");
    assert_eq!(thrown("'a'.startsWith(/a/)").0, "TypeError");
    assert_eq!(thrown("'a'.includes(/a/)").0, "TypeError");
}

#[test]
fn global_value_properties_are_fixed() {
    assert_eq!(
        text(
            "var d = Object.getOwnPropertyDescriptor(this, 'NaN'); [d.writable, d.enumerable, d.configurable, 'Infinity' in this, 'undefined' in this].join(' ')"
        ),
        "false false false true true"
    );
}

#[test]
fn deep_recursion_is_a_catchable_range_error() {
    let (name, message) = thrown("function f(n) { return f(n + 1) + 1; } f(0)");
    assert_eq!(name, "RangeError");
    assert_eq!(message, "Maximum call stack size exceeded");
    assert_eq!(
        text("function f(n) { return f(n + 1); } let r; try { f(0); } catch (e) { r = e.name; } r"),
        "RangeError"
    );
    let source = "const o = { valueOf() { return o + 1; } }; o + 1";
    let (name, _) = thrown(source);
    assert_eq!(name, "RangeError");
    // Each level re-enters through a native frame too, which an unoptimised build makes large.
    let (name, _) = thrown("function f() { [1].forEach(f); } f()");
    assert_eq!(name, "RangeError");
}

#[test]
fn runtime_property_keys_are_charged_against_the_heap_limit() {
    let mut runtime = Runtime::new(Limits {
        heap_bytes: 3 * 1024 * 1024,
        ..Limits::default()
    })
    .expect("runtime");
    // A 2 MiB key fits once in the heap, but interning it needs a second copy.
    let result = runtime.eval(
        "let s = 'a'; for (let i = 0; i < 21; i++) { s = s + s; } const o = {}; o[s] = 1; s.length",
    );
    let stats = runtime.heap_stats();
    assert!(stats.used_bytes <= stats.limit_bytes, "{stats:?}");
    assert_eq!(result, Err(EvalError::OutOfMemory));
}

#[test]
fn compile_time_names_are_charged_against_the_heap_limit() {
    let mut runtime = Runtime::new(Limits {
        heap_bytes: 1024 * 1024,
        ..Limits::default()
    })
    .expect("runtime");
    // 8,000 distinct 100-character names: about 850 KB of source, more than 1 MiB of atoms.
    let source: String = (0..8_000)
        .map(|i| format!("o.{}{i:05};", "p".repeat(100)))
        .collect();
    assert_eq!(runtime.eval(&source), Err(EvalError::OutOfMemory));
    let stats = runtime.heap_stats();
    assert!(stats.used_bytes <= stats.limit_bytes, "{stats:?}");
    // The rejected program keeps none of its names, so their memory is free for the next one.
    let again: String = source.split_inclusive(';').take(1000).collect();
    assert_eq!(
        runtime.eval(&format!("var o = {{}}; {again} o = 1")),
        Ok(Completion::Number(1.0))
    );
    assert_eq!(runtime.eval("6 * 7"), Ok(Completion::Number(42.0)));
}

#[test]
fn heap_limit_is_enforced_and_garbage_is_reclaimed() {
    let mut runtime = Runtime::new(Limits {
        heap_bytes: 2 * 1024 * 1024,
        ..Limits::default()
    })
    .expect("runtime");
    // Allocates far more than the limit in total, but keeps little alive.
    assert_eq!(
        runtime
            .eval("let keep = 0; for (let i = 0; i < 200000; i++) { const o = { a: i, b: [i, i + 1] }; keep = o.b[1]; } keep")
            .expect("garbage is collected"),
        Completion::Number(200_000.0)
    );
    let stats = runtime.heap_stats();
    assert!(stats.collections > 0);
    assert!(stats.used_bytes <= stats.limit_bytes);
    assert_eq!(
        runtime.eval("const all = []; for (;;) { all.push({ x: all.length }); }"),
        Err(EvalError::OutOfMemory)
    );
    runtime.collect_garbage();
    assert_eq!(
        runtime.eval("'ok'").expect("usable after OOM"),
        Completion::String("ok".into())
    );
}

#[test]
fn growing_arrays_and_dictionaries_collect_logarithmically() {
    // Compaction keeps growth headroom; shrinking runs to their exact length made every append
    // after a collection copy the whole run and trigger another collection.
    let mut runtime = Runtime::new(Limits {
        heap_bytes: 64 * 1024 * 1024,
        ..Limits::default()
    })
    .expect("runtime");
    assert_eq!(
        runtime
            .eval("const a = []; for (let i = 0; i < 100000; i++) { a.push(i); } a.length")
            .expect("push"),
        Completion::Number(100_000.0)
    );
    let after_push = runtime.heap_stats().collections;
    assert!(
        after_push < 64,
        "{after_push} collections for 100000 pushes"
    );
    assert_eq!(
        runtime
            .eval("const d = {}; for (let i = 0; i < 20000; i++) { d['k' + i] = i; } d.k19999")
            .expect("dictionary"),
        Completion::Number(19_999.0)
    );
    let after_dict = runtime.heap_stats().collections - after_push;
    assert!(
        after_dict < 64,
        "{after_dict} collections for 20000 dictionary adds"
    );
}

#[test]
fn repeated_evaluations_do_not_retain_their_code_or_constants() {
    let mut runtime = Runtime::new(Limits {
        heap_bytes: 1024 * 1024,
        ..Limits::default()
    })
    .expect("runtime");
    let baseline = runtime.compiled_functions();
    // Each script has a unique 200-unit string constant and a nested function. About 4 MB of
    // constants in total; a 1 MiB heap fits only if finished scripts are reclaimed.
    let padding = "p".repeat(190);
    for i in 0..20_000 {
        let source = format!("(function () {{ return '{padding}{i:010}'; }})().length");
        assert_eq!(
            runtime.eval(&source),
            Ok(Completion::Number(200.0)),
            "evaluation {i}"
        );
    }
    runtime.collect_garbage();
    assert!(
        runtime.compiled_functions() <= baseline + 4,
        "{} compiled functions retained",
        runtime.compiled_functions()
    );
}

#[test]
fn retained_code_is_charged_against_the_heap_limit() {
    let limit = 1024 * 1024;
    let mut runtime = Runtime::new(Limits {
        heap_bytes: limit,
        ..Limits::default()
    })
    .expect("runtime");
    runtime.eval("var keep = [];").expect("setup");
    // Each function has about 10 KB of instructions and constants and stays reachable, so the
    // runtime must stop with OutOfMemory instead of retaining code beyond the limit.
    let body: String = (0..200).map(|line| format!("x = x + {line};")).collect();
    let mut stopped = false;
    for i in 0..400 {
        let source = format!("keep.push(function () {{ var x = {i}; {body} return x; }});");
        match runtime.eval(&source) {
            Ok(_) => {}
            Err(EvalError::OutOfMemory) => {
                stopped = true;
                break;
            }
            Err(error) => panic!("evaluation {i}: {error}"),
        }
        let stats = runtime.heap_stats();
        assert!(stats.used_bytes <= limit, "evaluation {i}: {stats:?}");
    }
    assert!(stopped, "400 retained functions fit in 1 MiB");
    let charged = runtime.heap_stats().external_bytes;
    assert!(charged > limit / 2, "only {charged} bytes of code charged");
    // Dropping the functions releases their charge, and the runtime is usable again.
    runtime.eval("keep = null").expect("drop references");
    runtime.collect_garbage();
    let released = runtime.heap_stats().external_bytes;
    assert!(
        released < charged / 4,
        "{released} of {charged} bytes still charged"
    );
    assert_eq!(runtime.eval("1 + 1"), Ok(Completion::Number(2.0)));
}

#[test]
fn code_growth_triggers_collection_without_heap_pressure() {
    let mut runtime = runtime();
    // These scripts allocate nothing on the heap, so only code growth can trigger collection.
    for i in 0..10_000 {
        assert_eq!(
            runtime.eval(&format!("{i} + 1")),
            Ok(Completion::Number(f64::from(i + 1)))
        );
    }
    assert!(
        runtime.compiled_functions() <= 2 * 1024 + 8,
        "{} compiled functions retained",
        runtime.compiled_functions()
    );
    assert!(runtime.heap_stats().collections > 0);
}

#[test]
fn code_reachable_from_live_closures_is_kept() {
    let mut runtime = runtime();
    runtime
        .eval("var keep = (function () { const k = 'kept'; return function inner() { return k + '!'; }; })();")
        .expect("define closure");
    for i in 0..3000 {
        runtime
            .eval(&format!(
                "var junk = function () {{ return {i}; }}; junk();"
            ))
            .expect("churn");
    }
    runtime.collect_garbage();
    assert_eq!(
        runtime.eval("keep()"),
        Ok(Completion::String("kept!".into()))
    );
    let with_closure = runtime.compiled_functions();
    runtime
        .eval("keep = null; junk = null")
        .expect("drop references");
    runtime.collect_garbage();
    assert!(runtime.compiled_functions() < with_closure);
    // Freed slots are reused and still run correctly.
    assert_eq!(
        runtime.eval("(function f(n) { return n < 2 ? n : f(n - 1) + f(n - 2); })(15)"),
        Ok(Completion::Number(610.0))
    );
}

#[test]
fn collection_preserves_reachable_graphs() {
    let mut runtime = Runtime::new(Limits {
        heap_bytes: 4 * 1024 * 1024,
        ..Limits::default()
    })
    .expect("runtime");
    runtime
        .eval("var head = null; for (let i = 0; i < 2000; i++) { head = { value: 'v' + i, next: head }; }")
        .expect("build list");
    runtime
        .eval("for (let i = 0; i < 100000; i++) { const junk = { a: [i], s: 'x' + i }; }")
        .expect("churn");
    runtime.collect_garbage();
    assert_eq!(
        runtime
            .eval("let n = 0, s = ''; for (let c = head; c !== null; c = c.next) { n++; if (n === 2000) s = c.value; } n + ':' + s")
            .expect("walk"),
        Completion::String("2000:v0".into())
    );
    let before = runtime.heap_stats();
    runtime.eval("head = null").expect("drop");
    runtime.collect_garbage();
    assert!(runtime.heap_stats().objects < before.objects);
}

#[test]
fn derived_classes_bind_this_through_super() {
    assert_eq!(
        runtime()
            .eval("class A { constructor(x) { this.x = x; } m() { return 'A' + this.x; } } class B extends A { constructor(x) { super(x * 2); this.y = 1; } m() { return 'B' + super.m(); } } var b = new B(3); b.x + ':' + b.y + ':' + b.m() + ':' + (b instanceof A)")
            .expect("derived"),
        Completion::String("6:1:BA6:true".into())
    );
    assert_eq!(
        runtime()
            .eval("class A { constructor(a, b) { this.s = a + b; } } class B extends A {} class C extends A { constructor(...a) { super(...a); } } new B(1, 2).s + ',' + new C(3, 4).s")
            .expect("default and spread constructors"),
        Completion::String("3,7".into())
    );
    assert_eq!(
        runtime()
            .eval("class A { constructor() { this.a = 1; } } class B extends A { constructor() { var f = () => super(); f(); this.b = this.a + 1; } } new B().b")
            .expect("super in an arrow"),
        Completion::Number(2.0)
    );
    assert_eq!(
        runtime()
            .eval("class A { static s() { return 'S'; } get v() { return 7; } } class B extends A { static s() { return super.s() + '!'; } get v() { return super.v + 1; } } B.s() + ':' + new B().v")
            .expect("super members"),
        Completion::String("S!:8".into())
    );
    assert_eq!(
        runtime()
            .eval("class MyArr extends Array {} var a = new MyArr(); a.push(1); (a instanceof MyArr) + ':' + a.length")
            .expect("built-in parent"),
        Completion::String("true:1".into())
    );
}

#[test]
fn derived_constructors_check_this_and_their_result() {
    for source in [
        "class A {} class B extends A { constructor() { this.x = 1; super(); } } try { new B(); 'no' } catch (e) { e.name }",
        "class A {} class B extends A { constructor() { super(); super(); } } try { new B(); 'no' } catch (e) { e.name }",
        "class A {} class B extends A { constructor() {} } try { new B(); 'no' } catch (e) { e.name }",
    ] {
        assert_eq!(
            runtime().eval(source).expect(source),
            Completion::String("ReferenceError".into()),
            "{source}"
        );
    }
    assert_eq!(
        runtime()
            .eval("class A {} class B extends A { constructor() { super(); return 1; } } try { new B(); 'no' } catch (e) { e.name }")
            .expect("primitive result"),
        Completion::String("TypeError".into())
    );
    assert_eq!(
        runtime()
            .eval("class N extends null {} try { new N(); 'no' } catch (e) { e.name }")
            .expect("extends null"),
        Completion::String("TypeError".into())
    );
}

#[test]
fn new_target_and_super_members_follow_their_function() {
    assert_eq!(
        runtime()
            .eval("function F() { this.t = new.target === F; } function G() { return new.target === undefined; } new F().t + ':' + G()")
            .expect("new.target"),
        Completion::String("true:true".into())
    );
    assert_eq!(
        runtime()
            .eval("class A { constructor() { this.nt = new.target; } } class B extends A {} new B().nt === B")
            .expect("new.target through super"),
        Completion::Bool(true)
    );
    assert_eq!(
        runtime()
            .eval("class A { m() { return 'a'; } } class B extends A { m() { return (() => super.m())() + 'b'; } } new B().m()")
            .expect("super in an arrow"),
        Completion::String("ab".into())
    );
}

#[test]
fn built_in_constructors_follow_new_target_and_iterator_tags_fall_back() {
    let mut runtime = runtime();
    assert_eq!(
        runtime
            .eval("class O extends Object {} var o1 = new O({ a: 1 }); var o2 = Reflect.construct(Object, [{ b: 2 }], O); [o1.a, o2.b, Object.getPrototypeOf(o1) === O.prototype, Object.getPrototypeOf(o2) === O.prototype, Object({ c: 3 }).c].join(',')")
            .expect("Object subclass"),
        Completion::String(",,true,true,3".into())
    );
    assert_eq!(
        runtime
            .eval("class A { constructor() { this.nt = new.target; } } class B {} Reflect.construct(A, [], B).nt === B")
            .expect("Reflect.construct newTarget"),
        Completion::Bool(true)
    );
    assert_eq!(
        runtime
            .eval("var t = Object.prototype.toString; var it = [][Symbol.iterator](); var p = Object.getPrototypeOf(it); var a = t.call(it); Object.defineProperty(p, Symbol.toStringTag, { configurable: true, value: null }); var b = t.call(it); delete p[Symbol.toStringTag]; [a, b, t.call(it)].join(' | ')")
            .expect("iterator tags"),
        Completion::String("[object Array Iterator] | [object Object] | [object Iterator]".into())
    );
}

#[test]
fn weak_references_and_aggregate_errors_are_built_in() {
    let mut runtime = runtime();
    assert_eq!(
        runtime
            .eval("var o = {}; var r = new WeakRef(o); var f = new FinalizationRegistry(function () {}); f.register(o, 1, o); [r.deref() === o, f.unregister(o), f.unregister(o), Object.prototype.toString.call(r)].join(',')")
            .expect("WeakRef and FinalizationRegistry"),
        Completion::String("true,true,false,[object WeakRef]".into())
    );
    assert_eq!(
        runtime
            .eval("var e = new AggregateError([1, 2], 'm'); [e.name, e.message, e.errors.length, e.errors[1], e instanceof Error].join(',')")
            .expect("AggregateError"),
        Completion::String("AggregateError,m,2,2,true".into())
    );
    assert_eq!(
        runtime
            .eval("try { new WeakRef(1); 'no' } catch (e) { e.name }")
            .expect("WeakRef target check"),
        Completion::String("TypeError".into())
    );
}

#[test]
fn aggregate_error_collects_large_iterables_in_order() {
    let mut runtime = runtime();
    assert_eq!(
        runtime
            .eval("var items = []; for (let i = 0; i < 256; i++) items.push(i); var error = new AggregateError(items); [error.errors.length, error.errors[0], error.errors[255]].join(',')"),
        Ok(Completion::String("256,0,255".into()))
    );
}

#[test]
fn finalization_registry_many_registrations_preserve_unregister_semantics() {
    let mut runtime = runtime();
    assert_eq!(
        runtime
            .eval("var token = {}; var registry = new FinalizationRegistry(function () {}); for (let i = 0; i < 400; i++) { registry.register({i}, i, token); } [registry.unregister(token), registry.unregister(token)].join(',')")
            .expect("many FinalizationRegistry registrations"),
        Completion::String("true,false".into())
    );
}

#[test]
fn data_views_read_both_byte_orders_and_shared_buffers_grow() {
    let mut runtime = runtime();
    assert_eq!(
        runtime
            .eval("var dv = new DataView(new ArrayBuffer(8)); dv.setUint16(0, 0x1234); dv.setUint16(2, 0x1234, true); [dv.getUint8(0), dv.getUint8(1), dv.getUint8(2), dv.getUint8(3), dv.getUint16(2, true), dv.byteLength, dv.byteOffset].join(',')")
            .expect("byte orders"),
        Completion::String("18,52,52,18,4660,8,0".into())
    );
    assert_eq!(
        runtime
            .eval("var f = new DataView(new ArrayBuffer(4)); f.setFloat32(0, 1.5); var b = new DataView(new ArrayBuffer(16), 2); b.setBigInt64(0, -2n); [f.getFloat32(0), f.getInt8(0), b.getBigInt64(0), b.getBigUint64(0) === 2n ** 64n - 2n].join(',')")
            .expect("floats and BigInts"),
        Completion::String("1.5,63,-2,true".into())
    );
    assert_eq!(
        runtime
            .eval("try { new DataView(new ArrayBuffer(4)).getInt32(1); 'no' } catch (e) { e.name }")
            .expect("bounds"),
        Completion::String("RangeError".into())
    );
    assert_eq!(
        runtime
            .eval("var s = new SharedArrayBuffer(2, { maxByteLength: 6 }); s.grow(4); [s.byteLength, s.growable, s.maxByteLength, s.slice(1).byteLength, Object.prototype.toString.call(s)].join(',')")
            .expect("shared buffers"),
        Completion::String("4,true,6,3,[object SharedArrayBuffer]".into())
    );
    assert_eq!(
        runtime
            .eval("try { ArrayBuffer.prototype.slice.call(new SharedArrayBuffer(2)); 'no' } catch (e) { e.name }")
            .expect("ArrayBuffer methods refuse shared buffers"),
        Completion::String("TypeError".into())
    );
}

#[test]
fn string_replace_follows_the_regexp_protocol_and_symbol_wrappers() {
    let mut runtime = runtime();
    assert_eq!(
        runtime
            .eval("var poison = { toString() { throw new Error('early'); } }; var calls = 0; var search = { [Symbol.match]: true, get flags() { calls++; return null; } }; var names = []; try { ''.replaceAll.call(poison, search, poison); } catch (e) { names.push(e.name); } names.push(calls); names.join(',')")
            .expect("replaceAll checks flags first"),
        Completion::String("TypeError,1".into())
    );
    assert_eq!(
        runtime
            .eval("var seen = []; var obj = new String(''); var result = obj.replaceAll(new String(''), function () { seen.push(arguments[2]); return 'abc'; }); [result, seen.length, seen[0] === obj.toString(), typeof seen[0]].join('|')")
            .expect("functional replacer gets the string"),
        Completion::String("abc|1|true|string".into())
    );
    assert_eq!(
        runtime
            .eval("try { ''.indexOf(Object(Symbol('1'))); 'no' } catch (e) { e.name }")
            .expect("Symbol wrapper converts to a symbol"),
        Completion::String("TypeError".into())
    );
}

#[test]
fn array_length_assignments_truncate_sparse_elements_and_call_accessors() {
    let mut runtime = runtime();
    assert_eq!(
        runtime
            .eval("var x = [0, 1, 2]; x[4294967294] = 1; x.length = 2; var y = [0, 1, 2]; y[100000] = 1; y.length = 3; [x.length, x[4294967294], Object.keys(x).join(' '), y.length, Object.keys(y).join(',')].join('|')")
            .expect("sparse truncation"),
        Completion::String("2||0 1|3|0,1,2".into())
    );
    assert_eq!(
        runtime
            .eval("var x = []; x.length = 4294967295; var p; try { x.push('x'); p = 'no' } catch (e) { p = e.name } [p, x[4294967295], x.length].join('|')")
            .expect("push past the array limit"),
        Completion::String("RangeError|x|4294967295".into())
    );
    assert_eq!(
        runtime
            .eval("var hits = 0; function P() { Object.defineProperty(this, 'length', { set: function (v) { hits++; } }); } Array.of.call(P, 1, 2); var a = [1, 2]; Object.defineProperty(a, 'length', { writable: false }); a.length = 0; hits + ' ' + a.length")
            .expect("accessor length and read-only length"),
        Completion::String("1 2".into())
    );
}

#[test]
fn literals_define_their_properties_and_array_methods_read_in_spec_order() {
    let mut runtime = runtime();
    assert_eq!(
        runtime
            .eval("Object.defineProperty(Object.prototype, '0', { get() { return false; }, configurable: true }); var o = { 0: true, 1: 1, length: 2 }; var r = [Array.prototype.indexOf.call(o, true), Object.keys(o).join(',')].join('|'); delete Object.prototype[0]; r")
            .expect("literal defines over an inherited accessor"),
        Completion::String("0|0,1,length".into())
    );
    assert_eq!(
        runtime
            .eval("var log = []; var o = { length: 3 }; Object.defineProperty(o, '0', { get() { log.push(0); return 'a'; } }); Object.defineProperty(o, '2', { get() { log.push(2); return 'c'; } }); var r = Array.prototype.toReversed.call(o); log.join(',') + ' ' + r.join(',')")
            .expect("toReversed reads from the end"),
        Completion::String("2,0 c,,a".into())
    );
    assert_eq!(
        runtime
            .eval("var o = {}; [Reflect.set(o, 'a', 1), o.a, Reflect.set(Object.freeze({ x: 1 }), 'x', 2)].join(',')")
            .expect("Reflect.set reports refusal"),
        Completion::String("true,1,false".into())
    );
    assert_eq!(
        runtime
            .eval("var arrayLike = { '9007199254740989': 2 ** 53 - 3, '9007199254740990': 2 ** 53 - 2, length: 2 ** 53 + 20 }; var r = Array.prototype.toSpliced.call(arrayLike, 0, 2 ** 53 - 3); [r.length, r[0] === 2 ** 53 - 3, r[1] === 2 ** 53 - 2].join(',')")
            .expect("toSpliced reads indices past 2^32"),
        Completion::String("2,true,true".into())
    );
}

#[test]
fn array_iterators_and_freeze_follow_resizable_typed_arrays() {
    let mut runtime = runtime();
    assert_eq!(
        runtime
            .eval("var rab = new ArrayBuffer(4, { maxByteLength: 8 }); var fixed = new Uint8Array(rab, 0, 4); var tracking = new Uint8Array(rab, 0); var a = Array.from(Array.prototype.keys.call(tracking)).join(','); rab.resize(2); var b = Array.from(Array.prototype.keys.call(tracking)).join(','); var c; try { Array.from(Array.prototype.keys.call(fixed)); c = 'no'; } catch (e) { c = e.name; } [a, b, c].join('|')")
            .expect("array iterators over typed arrays"),
        Completion::String("0,1,2,3|0,1|TypeError".into())
    );
    assert_eq!(
        runtime
            .eval("var rab = new ArrayBuffer(4, { maxByteLength: 8 }); var names = []; [new Uint8Array(rab, 0, 0), new Uint8Array(rab, 0)].forEach(function (t) { try { Object.freeze(t); names.push('no'); } catch (e) { names.push(e.name); } }); names.join(',')")
            .expect("freeze over a resizable buffer"),
        Completion::String("TypeError,TypeError".into())
    );
}

#[test]
fn tagged_templates_pass_cooked_and_raw_strings_and_cache_their_object() {
    let mut runtime = runtime();
    assert_eq!(
        runtime
            .eval("function tag(s, ...v) { return s.join('|') + ':' + s.raw.join('|') + ':' + v.join(','); } tag`a${1}b${2}c`")
            .expect("cooked, raw and substitutions"),
        Completion::String("a|b|c:a|b|c:1,2".into())
    );
    assert_eq!(
        runtime
            .eval("function f(s) { return s; } var a = []; for (var i = 0; i < 2; i++) a.push(f`x`); [a[0] === a[1], Object.isFrozen(a[0]), Object.isFrozen(a[0].raw)].join(',')")
            .expect("one template object per site"),
        Completion::String("true,true,true".into())
    );
    assert_eq!(
        runtime
            .eval("function f(s) { return s[0] === undefined && s.raw[0] === '\\\\unicode'; } f`\\unicode`")
            .expect("invalid escapes have an undefined cooked string"),
        Completion::Bool(true)
    );
    assert_eq!(
        runtime
            .eval("String.raw`\\\\\r\n\\\n${1 + 1}`")
            .expect("raw line terminators"),
        Completion::String("\\\\\n\\\n2".into())
    );
}

#[test]
fn array_length_converts_its_value_twice_and_respects_a_read_only_length() {
    let mut runtime = runtime();
    assert_eq!(
        runtime
            .eval("var calls = 0; var a = [1, 2]; var len = { valueOf() { calls++; if (calls !== 1) Object.defineProperty(a, 'length', { writable: false }); return a.length; } }; var threw = false; try { Object.defineProperty(a, 'length', { value: len, writable: true }); } catch (e) { threw = e.name === 'TypeError'; } [calls, threw].join(',')")
            .expect("length conversion runs valueOf twice"),
        Completion::String("2,true".into())
    );
}

#[test]
fn string_methods_hand_regexp_protocols_the_converted_string() {
    let mut runtime = runtime();
    assert_eq!(
        runtime
            .eval("var log = []; var sep = { toString() { log.push('sep'); throw new Error('x'); } }; try { 'foo'.split(sep, 0); } catch (e) { log.push(e.message); } var seen; var target = new String('target'); var original = RegExp.prototype[Symbol.search]; RegExp.prototype[Symbol.search] = function (s) { seen = s; return 0; }; target.search('x'); RegExp.prototype[Symbol.search] = original; [log.join(','), typeof seen, seen === 'target'].join('|')")
            .expect("split converts its separator and search converts its receiver"),
        Completion::String("sep,x|string|true".into())
    );
    assert_eq!(
        runtime
            .eval("var seen = []; var o = new String('aa /./giy /./gyi'); 'aa /./iyg'.replaceAll(/./iyg, 'z'); var r = o.replaceAll(new RegExp('.', 'g'), function (m, p, s) { seen.push(typeof s); return 'z'; }); [r, seen[0], RegExp.prototype.toString.call(/a/iyg)].join('|')")
            .expect("replace calls functions with the string and toString uses canonical flags"),
        Completion::String("zzzzzzzzzzzzzzzz|string|/a/giy".into())
    );
}

#[test]
fn string_normalize_composes_decomposes_and_checks_its_form() {
    let mut runtime = runtime();
    assert_eq!(
        runtime
            .eval("var s = '\\u1E9B\\u0323'; [s.normalize('NFC') === '\\u1E9B\\u0323', s.normalize('NFD').length, s.normalize('NFKC') === '\\u1E69', s.normalize('NFKD').length, 'e\\u0301'.normalize() === '\\u00e9', '\\u1100\\u1161\\u11A8'.normalize() === '\\uAC01', '\\uAC01'.normalize('NFD').length, '\\ud800'.normalize() === '\\ud800'].join(',')")
            .expect("the four forms"),
        Completion::String("true,3,true,3,true,true,3,true".into())
    );
    assert_eq!(
        runtime
            .eval("try { 'a'.normalize('nfc'); 'no' } catch (e) { e.name }")
            .expect("unknown form"),
        Completion::String("RangeError".into())
    );
    assert_eq!(
        runtime
            .eval("'o\\u0308'.localeCompare('\\u00f6')")
            .expect("canonically equivalent strings"),
        Completion::Number(0.0)
    );
}

#[test]
fn anonymous_functions_take_the_name_of_their_binding_before_their_own_properties() {
    let mut runtime = runtime();
    assert_eq!(
        runtime
            .eval("var fn = () => {}; var g = function () {}; var h = function k() {}; var o = { m: function () {}, n() {} }; var x; x = function () {}; [fn.name, g.name, h.name, o.m.name, o.n.name, x.name, Reflect.ownKeys(fn).join(',')].join('|')")
            .expect("inferred names"),
        Completion::String("fn|g|k|m|n|x|length,name".into())
    );
    assert_eq!(
        runtime
            .eval("var fn = () => {}; fn.a = 1; Object.defineProperty(fn, 'name', { enumerable: true }); Object.entries(fn).map(function (e) { return e[0]; }).join(',')")
            .expect("name keeps its position"),
        Completion::String("name,a".into())
    );
}

#[test]
fn sloppy_arguments_are_mapped_to_their_parameters() {
    let mut runtime = runtime();
    assert_eq!(
        runtime
            .eval("function f(a, b) { arguments[0] = 2; a = 3; return [a, arguments[0], b, arguments[1]].join(); } f(1, 9)")
            .expect("mapped read and write"),
        Completion::String("3,3,9,9".into())
    );
    assert_eq!(
        runtime
            .eval("function f(a, b) { arguments[1] = 5; return [b, arguments.length, arguments[2]].join(); } f(1)")
            .expect("unpassed parameter is not mapped"),
        Completion::String(",1,".into())
    );
    assert_eq!(
        runtime
            .eval("function f(a, a) { a = 5; return [arguments[0], arguments[1]].join(); } f(1, 2)")
            .expect("the last duplicate is mapped"),
        Completion::String("1,5".into())
    );
    assert_eq!(
        runtime
            .eval("function f(a) { 'use strict'; a = 3; return arguments[0]; } f(1)")
            .expect("strict arguments are unmapped"),
        Completion::Number(1.0)
    );
    assert_eq!(
        runtime
            .eval("function f(a = 0) { a = 4; return arguments[0]; } f(1)")
            .expect("non-simple parameters are unmapped"),
        Completion::Number(1.0)
    );
    assert_eq!(
        runtime
            .eval("function f(a) { delete arguments[0]; a = 9; return arguments[0]; } f(1)")
            .expect("delete breaks the mapping"),
        Completion::Undefined
    );
}

#[test]
fn defining_a_mapped_argument_as_read_only_breaks_its_mapping() {
    let mut runtime = runtime();
    assert_eq!(
        runtime
            .eval("function f(a) { Object.defineProperty(arguments, '0', { value: 20, writable: false }); var seen = a; a = 9; return [seen, arguments[0]].join(); } f(1)")
            .expect("value reaches the parameter and the mapping ends"),
        Completion::String("20,20".into())
    );
    assert_eq!(
        runtime
            .eval("function f(a) { Object.defineProperty(arguments, '0', { writable: false }); a = 9; return arguments[0]; } f(1)")
            .expect("a read-only redefinition keeps the parameter's value"),
        Completion::Number(1.0)
    );
    assert_eq!(
        runtime
            .eval("function f(a) { Object.defineProperty(arguments, '0', { value: 7 }); return a; } f(1)")
            .expect("a plain redefinition keeps the mapping"),
        Completion::Number(7.0)
    );
}

#[test]
fn mapped_arguments_keep_their_parameters_across_collections() {
    let mut runtime = runtime();
    assert_eq!(
        runtime
            .eval("function f(a) { var args = arguments; for (var i = 0; i < 300000; i++) { ({ x: i }); } a = 7; return args[0]; } f(1)")
            .expect("the mapping survives collections"),
        Completion::Number(7.0)
    );
}

#[test]
fn sloppy_functions_box_a_primitive_this_and_strict_ones_do_not() {
    let mut runtime = runtime();
    assert_eq!(
        runtime
            .eval("function f() { return typeof this; } f.call(1)")
            .expect("sloppy number this"),
        Completion::String("object".into())
    );
    assert_eq!(
        runtime
            .eval("function f() { return this instanceof String; } f.call('x')")
            .expect("sloppy string this"),
        Completion::Bool(true)
    );
    assert_eq!(
        runtime
            .eval("function f() { 'use strict'; return typeof this; } f.call(1)")
            .expect("strict number this"),
        Completion::String("number".into())
    );
    assert_eq!(
        runtime
            .eval("function f() { return this === globalThis; } f.call(undefined)")
            .expect("sloppy nullish this"),
        Completion::Bool(true)
    );
}

#[test]
fn duplicate_named_groups_share_a_name_across_alternatives() {
    let mut runtime = runtime();
    assert_eq!(
        runtime
            .eval("var m = /(?:(?<x>a)|(?<y>a)(?<x>b))(?:(?<z>c)|(?<z>d))/; var r1 = 'abc'.match(m), r2 = 'ad'.match(m); [r1.groups.x, r1.groups.y, r1.groups.z, Object.keys(r1.groups).join(), r2.groups.x, r2.groups.y, r2.groups.z, Object.keys(r2.groups).join()].join('|')")
            .expect("groups of duplicate names"),
        Completion::String("b|a|c|x,y,z|a||d|x,y,z".into())
    );
    assert_eq!(
        runtime
            .eval("var r = 'abc'.match(/(?:(?<x>a)|(?<y>a)(?<x>b))(?:(?<z>c)|(?<z>d))/d); [r.indices.groups.x.join(), r.indices.groups.y.join(), r.indices.groups.z.join()].join('|')")
            .expect("indices of duplicate names"),
        Completion::String("1,2|0,1|2,3".into())
    );
    assert_eq!(
        runtime
            .eval("typeof 'aac'.match(/(?:(?:(?<x>a)|(?<x>b)|c)\\k<x>){2}/).groups.x")
            .expect("the group of an earlier iteration is undefined"),
        Completion::String("undefined".into())
    );
    assert_eq!(
        runtime
            .eval("try { new RegExp('(?<x>a)(?<x>b)'); 'no' } catch (e) { e.name }")
            .expect("a repeated name in one alternative"),
        Completion::String("SyntaxError".into())
    );
}

#[test]
fn unicode_property_escapes_match_the_named_code_points() {
    let mut runtime = runtime();
    assert_eq!(
        runtime
            .eval(r#"const t = "a1Ω𠮷ع٣ÄΩ_-́ \u{1F468}‍\u{1F469}Ⅻ";
                const hex = (re) => [...t.matchAll(re)].map((m) => m[0].codePointAt(0).toString(16)).join(",");
                [hex(/\p{Script=Han}/gu), hex(/\P{L}/gu), hex(/[\p{Lu}\d]/gu), hex(/\p{Alphabetic}/gu), /\p{Lu}/.test("p{Lu}"), /\p{Lu}/u.test("A")].join("|")"#)
            .expect("property escapes"),
        Completion::String(
            "20bb7|31,663,5f,2d,301,20,1f468,200d,1f469,216b|31,3a9,c4,3a9|61,3a9,20bb7,639,c4,3a9,216b|true|true"
                .into()
        )
    );
    assert_eq!(
        runtime
            .eval(r#"try { new RegExp("\\p{Foo}", "u"); "no" } catch (e) { e.name }"#)
            .expect("an unknown property name"),
        Completion::String("SyntaxError".into())
    );
}

#[test]
fn v_flag_sets_and_strings_follow_the_specification() {
    let mut runtime = runtime();
    assert_eq!(
        runtime
            .eval(r#"[
                JSON.stringify("AaÄbcdxabc".match(/[\q{abc|d}x]/vg)),
                JSON.stringify("AaÄbcdxabc".match(/[\p{L}&&\p{Lu}]/vg)),
                JSON.stringify("abcdxab".match(/[\q{ab|abc}--\q{abc}]/vg)),
                JSON.stringify("a1b2".match(/[\q{}a]/vg)),
                (() => { try { new RegExp("[a&&&b]", "v"); return "no"; } catch (e) { return e.name; } })(),
                (() => { try { new RegExp("a", "uv"); return "no"; } catch (e) { return e.name; } })(),
                [/a/v.unicodeSets, /a/u.unicodeSets, /a/v.flags, /a/gv.flags, /a/u.unicode, /a/v.unicode].join(" "),
                JSON.stringify("x𠮷y".match(/./gv)),
            ].join("|")"#)
            .expect("set notation and strings"),
        Completion::String(
            r#"["d","x","abc"]|["A","Ä"]|["ab","ab"]|["a","","","",""]|SyntaxError|SyntaxError|true false v gv true false|["x","𠮷","y"]"#
                .into()
        )
    );
}

#[test]
fn async_generators_queue_their_requests_in_order() {
    let mut runtime = runtime();
    runtime
        .eval(
            r#"var out = [];
            async function* g() { yield 1; var x = yield await Promise.resolve(2); out.push('x=' + x); return 3; }
            var it = g();
            it.next().then((r) => out.push(r.value + ':' + r.done));
            it.next('A').then((r) => out.push(r.value + ':' + r.done));
            it.next('B').then((r) => out.push(r.value + ':' + r.done));
            it.next().then((r) => out.push(r.value + ':' + r.done));
            it.next().then((r) => out.push(r.value + ':' + r.done));
            var log = [];
            async function* h() { try { yield 1; yield 2; } finally { log.push('f'); } }
            var i = h();
            i.next().then((r) => log.push('n1:' + r.value));
            i.return(9).then((r) => log.push('r:' + r.value + r.done));
            i.next().then((r) => log.push('n2:' + r.value + r.done));
            async function* k() { try { yield 1; } catch (e) { yield 'caught ' + e; } }
            var j = k();
            j.next().then((r) => log.push('k1:' + r.value));
            j.throw('E').then((r) => log.push('k2:' + r.value + r.done));
            async function* q() { for (let n = 0; n < 3; n++) yield n; }
            var a = q();
            Promise.all([a.next(), a.next(), a.next(), a.next()]).then((rs) => log.push('q:' + rs.map((r) => r.value + '' + r.done).join(',')));
            async function* e() { yield 1; }
            var ee = e();
            ee.return(5).then((r) => log.push('e:' + r.value + r.done));
            ee.next().then((r) => log.push('e2:' + r.value + r.done));
            ee.throw(new Error('z')).then(null, (x) => log.push('e3:' + x.message));"#,
        )
        .expect("async generators run their requests");
    assert_eq!(
        runtime
            .eval("out.join('|') + ' ## ' + log.join('|')")
            .expect("the requests complete"),
        Completion::String(
            "1:false|x=B|2:false|3:true|undefined:true|undefined:true ## n1:1|f|k1:1|e:5true|e2:undefinedtrue|e3:z|r:9true|n2:undefinedtrue|k2:caught Efalse|q:0false,1false,2false,undefinedtrue"
                .into()
        )
    );
}

#[test]
fn yield_star_delegates_to_sync_and_async_iterators() {
    let mut runtime = runtime();
    runtime
        .eval(
            r#"var out = [];
            function* inner() { var r = yield 1; out.push('r=' + r); return 'done'; }
            function* outer() { var v = yield* inner(); out.push('v=' + v); yield* [7, 8]; }
            var g = outer();
            out.push(JSON.stringify(g.next()));
            out.push(JSON.stringify(g.next('X')));
            out.push(JSON.stringify(g.next()));
            out.push(JSON.stringify(g.next()));
            out.push(JSON.stringify(g.next()));
            var log = [];
            async function* a() { yield* [1, 2]; var w = yield* b(); log.push('w=' + w); }
            async function* b() { var x = yield 'b1'; return 'bret' + x; }
            var it = a();
            it.next().then((r) => log.push(JSON.stringify(r)));
            it.next().then((r) => log.push(JSON.stringify(r)));
            it.next().then((r) => log.push(JSON.stringify(r)));
            it.next('Z').then((r) => log.push(JSON.stringify(r)));
            it.next().then((r) => log.push(JSON.stringify(r)));
            async function* c() { try { yield* d(); } finally { log.push('cf'); } }
            async function* d() { try { yield 1; } finally { log.push('df'); } }
            var ci = c();
            ci.next().then((r) => log.push('c1:' + JSON.stringify(r)));
            ci.return(42).then((r) => log.push('c2:' + JSON.stringify(r)));"#,
        )
        .expect("yield* runs");
    assert_eq!(
        runtime
            .eval("out.join('|') + ' ## ' + log.join('|')")
            .expect("the delegations complete"),
        Completion::String(
            r#"{"value":1,"done":false}|r=X|v=done|{"value":7,"done":false}|{"value":8,"done":false}|{"done":true}|{"done":true} ## {"value":1,"done":false}|c1:{"value":1,"done":false}|df|{"value":2,"done":false}|cf|c2:{"value":42,"done":true}|{"value":"b1","done":false}|w=bretZ|{"done":true}|{"done":true}"#
                .into()
        )
    );
}

#[test]
fn with_statements_check_their_object_before_the_bindings_they_shadow() {
    let mut runtime = runtime();
    assert_eq!(
        runtime
            .eval(
                r#"var x = 'global-x';
var o1 = { x: 1 };
with (o1) { x = 3; }
var r1 = [o1.x, x].join(',');
var o2 = { a: 1 };
with (o2) { var b = a + 1; }
var r2 = [b, o2.b, typeof o2.b].join(',');
var r3 = (function () { var o3 = { y: 5 }; with (o3) { return (function () { return y; })(); } })();
var o4 = { z: 1 }; var f;
with (o4) { f = function () { z = 9; }; }
f();
var r4 = o4.z;
var o5 = { x: 1, [Symbol.unscopables]: { x: true } };
var x5 = 'outer';
var r5 = (function () { with (o5) { return x5; } })();
var o6 = { v: 1 }; var r6;
with (o6) { let v = 2; r6 = v; }
var r7;
with (1) { r7 = typeof toFixed; }
var r8;
try { with (null) {} r8 = 'no'; } catch (e) { r8 = e.name; }
var r9;
try { eval("(function(){ 'use strict'; with ({}) {} })"); r9 = 'no'; } catch (e) { r9 = e.name; }
[r1, r2, r3, r4, r5, r6, r7, r8, r9].join('|');"#
            )
            .expect("with statements run"),
        Completion::String(
            "3,global-x|2,,undefined|5|9|outer|2|function|TypeError|SyntaxError".into()
        )
    );
}

#[test]
fn logical_assignment_escapes_legacy_octal_and_optional_chains() {
    let mut runtime = runtime();
    assert_eq!(
        runtime
            .eval(
                r#"var o = { a: 0, b: 1 }; var r = [];
var x = 0; x ||= 5; r.push(x);
var y = 1; y &&= 7; r.push(y);
var z = null; z ??= function () {}; r.push(z.name);
var w = 0; w ??= 3; r.push(w);
o.a ||= 9; o.b &&= 8; o.c ??= 4; r.push(o.a, o.b, o.c);
var k = 'a'; var q = { a: 0 }; q[k] ||= 2; q[k] &&= q[k] + 1; r.push(q.a);
var calls = 0; var g = { get p() { calls++; return 1; }, set p(v) { calls += 10; } };
g.p ||= 5; r.push(calls);
r.join(',');"#
            )
            .expect("logical assignment"),
        Completion::String("5,7,z,0,9,8,4,3,1".into())
    );
    assert_eq!(
        runtime.eval(r#"var abc = 1; var \u{62}c = 2; var abc2 = 3; var ℮x = 4; var ünï = 5; var $ＡＢ = 6; var a‌b = 7; var \u{1d4d1}z = 8;
[abc, bc, abc2, ℮x, ünï, $ＡＢ, typeof a‌b, 𝓑z].join(',');"#).expect("identifiers with escapes"),
        Completion::String("1,2,3,4,5,6,number,8".into())
    );
    assert_eq!(
        runtime.eval(r#"var r = [010, 08, 09.5, 0, 00, 017, 0.5, 08.5, '\101\0\08\1x', '\7\377\400', '\8\9', 0o17, 0x1f].map(function (v) { return String(v); });
r.join('|') + '|' + typeof 010;"#).expect("legacy octal literals"),
        Completion::String("8|8|9.5|0|0|15|0.5|8.5|A\u{0}\u{0}8\u{1}x|\u{7}ÿ 0|89|15|31|number".into())
    );
    assert_eq!(
        runtime.eval(r#"var o = { a: { b: function (x) { return this === o.a ? 'this-ok' : 'bad'; }, n: 0, arr: [5] }, f: null };
var nul = null; var r = [];
r.push(nul?.x, nul?.x.y.z, nul?.[0], nul?.(1), o.f?.(), o.a?.b(1), o.a?.arr?.[0], o.zz?.q.r, o.a.n?.toFixed(1));
r.push(o?.a?.b(0), o.a.arr?.[0] + 1, (o.a?.b)(2));
var calls = 0; var side = { get p() { calls++; return null; } };
r.push(side.p?.x.y, calls);
var t = { m: function () { return 'm'; } };
r.push(t.m?.(), t.nope?.(), t?.m());
r.map(function (v) { return String(v); }).join('|');"#).expect("optional chains"),
        Completion::String("undefined|undefined|undefined|undefined|undefined|this-ok|5|undefined|0.0|this-ok|6|this-ok|undefined|1|m|undefined|m".into())
    );
}

#[test]
fn object_spread_rest_destructuring_assignment_and_catch_patterns() {
    let mut runtime = runtime();
    assert_eq!(
        runtime.eval(r#"var src = { a: 1, b: 2, [Symbol('s')]: 3 };
Object.defineProperty(src, 'hidden', { value: 4, enumerable: false });
var calls = [];
var withGetter = { get g() { calls.push('g'); return 'G'; } };
var o1 = { ...src, c: 5, ...null, ...undefined, ...'xy', ...withGetter };
var r = [];
r.push(JSON.stringify(o1), Object.getOwnPropertySymbols(o1).length, calls.join(''));
var { a, ...rest } = src;
r.push(a, JSON.stringify(rest), Object.getPrototypeOf(rest) === Object.prototype);
var { 'b': bb, ...rest2 } = { b: 1, c: 2, [1]: 'one' };
r.push(bb, JSON.stringify(rest2));
var k = 'c'; var { [k]: cc, ...rest3 } = { c: 9, d: 8 };
r.push(cc, JSON.stringify(rest3));
var { ...all } = null === null ? { z: 1 } : {};
r.push(JSON.stringify(all));
r.join('|');"#).expect("object spread and rest"),
        Completion::String(r#"{"0":"x","1":"y","a":1,"b":2,"c":5,"g":"G"}|1|g|1|{"b":2}|true|1|{"1":"one","c":2}|9|{"d":8}|{"z":1}"#.into())
    );
    assert_eq!(
        runtime
            .eval(
                r#"var a, b, c, d = {}, arr = [];
var r = [];
[a, b] = [1, 2]; r.push(a, b);
[a = 5, b = 6] = [undefined, 7]; r.push(a, b);
({ a, b: c } = { a: 'x', b: 'y' }); r.push(a, c);
[d.p, d['q']] = [8, 9]; r.push(d.p, d.q);
var res = ([a, ...arr] = [1, 2, 3]); r.push(arr.join('-'), res.length);
var o = { x: 1 }; ({ x: arr[0], ...c } = { x: 4, y: 5, z: 6 }); r.push(arr[0], JSON.stringify(c));
({ a = 'def' } = {}); r.push(a);
var calls = []; var src = { get v() { calls.push('get'); return 'V'; } };
var t = {}; ({ v: t.w } = src); r.push(t.w, calls.join());
[, b] = [1, 2]; r.push(b);
var e = [[1, [2]], 3]; var p, q; [[p, [q]]] = e; r.push(p, q);
try { [a] = null; } catch (err) { r.push(err.name); }
r.join('|');"#
            )
            .expect("destructuring assignment"),
        Completion::String(
            r#"1|2|5|7|x|y|8|9|2-3|3|4|{"y":5,"z":6}|def|V|get|2|1|2|TypeError"#.into()
        )
    );
    assert_eq!(
        runtime
            .eval(
                r#"var r = [];
try { throw { a: 1, b: [2, 3] }; } catch ({ a, b: [x, y] }) { r.push(a, x, y); }
try { throw [7, 8]; } catch ([p, ...q]) { r.push(p, q.join('-')); }
try { throw null; } catch (e) { r.push(String(e)); }
try { try { throw 1; } catch ({ z }) { r.push('no'); } } catch (err) { r.push(err.name); }
r.join('|');"#
            )
            .expect("catch patterns"),
        Completion::String(r#"1|2|3|7|8|null|no"#.into())
    );
}

#[test]
fn large_class_private_names_and_captured_fields_remain_correct() {
    let fields = (0..48)
        .map(|index| format!("#value{index} = {index};"))
        .collect::<Vec<_>>()
        .join(" ");
    let script = format!(
        "class Large {{ {fields} sum() {{ return this.#value0 + this.#value47; }} }} new Large().sum()"
    );
    assert_eq!(text(&script), "47");
    let duplicate = format!("class Duplicate {{ {fields} #value30 = 123; }}");
    // Runtime::eval preflights early errors and reports them as Source errors,
    // before a script frame exists to throw a catchable JavaScript exception.
    assert!(matches!(
        runtime().eval(&duplicate),
        Err(EvalError::Source(error)) if error.kind == SourceErrorKind::Syntax
    ));

    let public_fields = (0..24)
        .map(|index| format!("field{index} = seed + {index};"))
        .collect::<Vec<_>>()
        .join(" ");
    let source = format!(
        "function build(seed) {{ return class Model {{ {public_fields} sum() {{ return this.field0 + this.field23; }} }} }} const Model = build(3); let sum = 0; for (let i = 0; i < 100; i++) sum += new Model().sum(); sum"
    );
    assert_eq!(text(&source), "2900");
}

#[test]
fn shared_non_default_function_and_method_descriptors_remain_independent() {
    assert_eq!(
        text(
            "function maker() { return function named(a, b) {}; } const a = maker(), b = maker(); Object.defineProperty(a, 'name', { writable: true }); a.name = 'override'; [a.name, b.name, Object.getOwnPropertyDescriptor(a, 'length').configurable, Object.getOwnPropertyDescriptor(b, 'name').writable].join(':')"
        ),
        "override:named:true:false"
    );
    assert_eq!(
        text(
            "class Example { method() {} } const d = Object.getOwnPropertyDescriptor(Example.prototype, 'method'); [d.enumerable, d.writable, d.configurable].join(':')"
        ),
        "false:true:true"
    );
}

#[test]
fn many_nested_closures_and_class_instances_preserve_private_state() {
    assert_eq!(
        text(
            "function make(seed) { return class Box { #value = seed; read = () => this.#value; get() { return this.read(); } }; } const Box = make(7); let total = 0; for (let i = 0; i < 300; i++) total += new Box().get(); total"
        ),
        "2100"
    );
    assert_eq!(
        text(
            "function outer(x) { return function (y) { return class C { #value = x + y; value() { return this.#value; } }; }; } const C = outer(2)(3); const a = new C(), b = new C(); a.value() + b.value()"
        ),
        "10"
    );
}

#[test]
fn array_literals_rest_parameters_and_arguments_preserve_dense_values() {
    assert_eq!(
        text(
            "function f(...xs) { return xs.length + ':' + xs[0] + ':' + xs[19]; } f(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19)"
        ),
        "20:0:19"
    );
    assert_eq!(
        text(
            "function f() { return arguments.length + ':' + arguments[0] + ':' + arguments[19]; } f(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19)"
        ),
        "20:0:19"
    );
    assert_eq!(
        text(
            "const a = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19]; a.push(20); a.length + ':' + a[0] + ':' + a[20]"
        ),
        "21:0:20"
    );
    assert_eq!(
        text("const a = [1, , 3]; a.length + ':' + (1 in a) + ':' + a[2]"),
        "3:false:3"
    );
}

#[test]
fn class_fields_and_private_names_follow_the_specification() {
    assert_eq!(
        text("class A { x = 1; y = this.x + 1 }; const a = new A(); [a.x, a.y].join()"),
        "1,2"
    );
    assert_eq!(
        text("class A { #x = 5; get() { return this.#x } }; new A().get()"),
        "5"
    );
    assert_eq!(
        text(
            "class A { #x = 1; static has(o) { return #x in o } }; [A.has(new A()), A.has({})].join()"
        ),
        "true,false"
    );
    assert_eq!(text("class A { static { this.q = 7 } }; A.q"), "7");
    assert_eq!(
        text(
            "class A { #x = 1; inc() { this.#x += 2; this.#x++; return this.#x } }; new A().inc()"
        ),
        "4"
    );
    assert_eq!(
        text("class Q { static #n = 0; static bump() { return ++Q.#n } }; Q.bump(); Q.bump()"),
        "2"
    );
    assert_eq!(text("const k = 'hi'; class A { [k] = 5 }; new A().hi"), "5");
    assert_eq!(
        text("class A { f = () => this }; const a = new A(); a.f() === a"),
        "true"
    );
    assert_eq!(
        text("class C { static x = 1; static y = C.x + 1 }; C.y"),
        "2"
    );
    assert_eq!(
        text(
            "class A { constructor() { this.a = 1 } }; class B extends A { f = this.a + 1 }; new B().f"
        ),
        "2"
    );
    assert_eq!(
        text("class A { x = 1; constructor() { this.y = this.x + 1 } }; new A().y"),
        "2"
    );
    assert_eq!(
        text(
            "class A { get = 1; set = 2; static = 3; async = 4 }; const a = new A(); [a.get, a.set, a.static, a.async].join()"
        ),
        "1,2,3,4"
    );
    assert_eq!(
        text("class A { t = new.target }; String(new A().t)"),
        "undefined"
    );
    assert_eq!(
        text(
            "class A { #p = 4; m() { return this.#p * 2 } }; class B extends A { w = this.m() }; new B().w"
        ),
        "8"
    );
    assert_eq!(text("class A { #x = 1 }; Object.keys(new A()).length"), "0");
    assert_eq!(
        thrown("class A { #x = 3; static read(o) { return o.#x } }; A.read({})").0,
        "TypeError"
    );
    assert_eq!(
        thrown("class C { static f() { C = 1 } }; C.f()").0,
        "TypeError"
    );
}

#[test]
fn private_methods_and_accessors_follow_the_specification() {
    assert_eq!(
        text("class A { #m() { return 7 } call() { return this.#m() } }; new A().call()"),
        "7"
    );
    assert_eq!(
        text("class A { #m() {} static t(o) { return #m in o } }; [A.t(new A()), A.t({})].join()"),
        "true,false"
    );
    assert_eq!(
        text(
            "class A { #m() { return this } call() { return this.#m() === this } }; new A().call()"
        ),
        "true"
    );
    assert_eq!(
        text("class A { static #s() { return 'sm' } static read() { return A.#s() } }; A.read()"),
        "sm"
    );
    assert_eq!(
        text("class A { get #x() { return 4 } read() { return this.#x } }; new A().read()"),
        "4"
    );
    assert_eq!(
        text(
            "class A { #v = 1; get #x() { return this.#v } set #x(v) { this.#v = v * 2 } go() { this.#x = 5; return this.#x } }; new A().go()"
        ),
        "10"
    );
    assert_eq!(
        text("class A { static get #s() { return 'sg' } static read() { return A.#s } }; A.read()"),
        "sg"
    );
    assert_eq!(
        text(
            "class A { #n = 0; get #c() { return ++this.#n } bump() { this.#c; return this.#c } }; new A().bump()"
        ),
        "2"
    );
    assert_eq!(
        text("class A { #a() { return 'a' } b = this.#a(); }; new A().b"),
        "a"
    );
    assert_eq!(
        text(
            "class A { get #x() { return 1 } go() { try { this.#x = 2; return 'no' } catch (e) { return e.name } } }; new A().go()"
        ),
        "TypeError"
    );
    assert_eq!(
        text(
            "class A { #m() {} static w(o) { try { o.#m = 1; return 'no' } catch (e) { return e.name } } }; A.w(new A())"
        ),
        "TypeError"
    );
    assert_eq!(
        text(
            "class A { set #x(v) {} go() { try { return this.#x } catch (e) { return e.name } } }; new A().go()"
        ),
        "TypeError"
    );
}

#[test]
fn for_await_steps_async_and_sync_iterables() {
    let mut runtime = runtime();
    runtime
        .eval(
            "var log = []; \
             async function f() { for await (const x of [Promise.resolve(1), 2]) log.push(x); log.push('end'); } \
             f(); \
             const it = { [Symbol.asyncIterator]() { let i = 0; return { next() { i++; return Promise.resolve({ value: i, done: i > 3 }); } }; } }; \
             async function g() { for await (const { a } of [{ a: 'p' }]) log.push(a); for await (const x of it) log.push(x * 10); } \
             g(); \
             async function* gen() { yield 'y1'; yield 'y2'; } \
             async function h() { for await (const x of gen()) log.push(x); } \
             h();",
        )
        .expect("schedule");
    assert_eq!(
        runtime.eval("log.join(' ')").expect("read"),
        Completion::String("1 p y1 2 y2 10 end 20 30".into())
    );
    assert!(matches!(
        crate::runtime().eval("function f() { for await (const x of []) {} }"),
        Err(EvalError::Source(error)) if error.kind == SourceErrorKind::Syntax
    ));
}

#[test]
fn for_loops_assign_through_destructuring_targets() {
    assert_eq!(
        text(
            "var log = []; var a, b; for ([a, b] of [[1, 2], [3, 4]]) log.push(a + b); log.join()"
        ),
        "3,7"
    );
    assert_eq!(
        text("var log = []; var x; for ({ x } of [{ x: 5 }]) log.push(x); log.join()"),
        "5"
    );
    assert_eq!(
        text("var o = {}; for ([o.p, o['q']] of [[1, 2]]) ; o.p + o.q"),
        "3"
    );
    assert_eq!(
        text("var k; var out = []; for ([k] in { ab: 1 }) out.push(k); out.join()"),
        "a"
    );
}

#[test]
fn for_of_and_destructuring_close_their_iterators() {
    let mk = "var log = []; function mk(n) { var i = 0; return { [Symbol.iterator]() { return { next() { i++; return { value: i, done: i > n }; }, return(v) { log.push('ret' + i); return {}; } }; } }; } ";
    assert_eq!(
        text(&format!(
            "{mk} for (const x of mk(5)) {{ if (x == 2) break; log.push(x); }} log.join()"
        )),
        "1,ret2"
    );
    assert_eq!(
        text(&format!(
            "{mk} var a = []; outer: for (const q of [1]) {{ for (const x of mk(5)) {{ if (x == 2) break outer; a.push(x); }} }} log.join() + '|' + a.join()"
        )),
        "ret2|1"
    );
    assert_eq!(
        text(
            "var log = []; var it = { [Symbol.iterator]() { return { next() { return { value: 1, done: false }; }, return() { throw 'rr'; } }; } }; var r; try { for (const x of it) { throw 'body'; } } catch (e) { r = e; } r"
        ),
        "body"
    );
    assert_eq!(
        text(
            "var log = []; var k = { [Symbol.iterator]() { var i = 0; return { next() { i++; return { value: i, done: false }; }, return() { log.push('c'); return {}; } }; } }; function g() { try { for (const x of k) { if (x == 2) return 'ret' + log.join(); } } finally { log.push('fin'); } } g() + '|' + log.join()"
        ),
        "ret|c,fin"
    );
    assert_eq!(
        text(
            "var log = []; var it = { [Symbol.iterator]() { return { next() { return { value: 1, done: false }; }, return() { log.push('closed'); return {}; } }; } }; var [a] = it; log.join()"
        ),
        "closed"
    );
    assert_eq!(
        text(
            "var log = []; var it = { [Symbol.iterator]() { return { next() { throw 'nx'; }, return() { log.push('closed'); return {}; } }; } }; var r; try { var [a] = it; } catch (e) { r = e; } log.length + ':' + r"
        ),
        "0:nx"
    );
}

#[test]
fn for_await_closes_its_async_iterator_on_early_exit() {
    let mut runtime = runtime();
    runtime
        .eval(
            "var log = []; \
             function mk(n) { var i = 0; return { [Symbol.asyncIterator]() { return { next() { i++; return Promise.resolve({ value: i, done: i > n }); }, return(v) { log.push('ret' + i); return Promise.resolve({}); } }; } }; } \
             async function brk() { for await (const x of mk(5)) { if (x == 2) break; log.push(x); } log.push('end'); } \
             brk(); \
             async function thrown() { try { for await (const x of mk(5)) { throw 'boom' + x; } } catch (e) { log.push(e); } } \
             thrown(); \
             var rejecting = { [Symbol.asyncIterator]() { return { next() { return Promise.resolve({ value: 1, done: false }); }, return() { return Promise.reject('rr'); } }; } }; \
             async function swallowed() { try { for await (const x of rejecting) { throw 'body'; } } catch (e) { log.push(e); } } \
             swallowed();",
        )
        .expect("schedule");
    assert_eq!(
        runtime.eval("log.join()").expect("read"),
        Completion::String("1,ret1,ret2,boom1,body,end".into())
    );
}

#[test]
fn anonymous_functions_and_classes_take_their_binding_names() {
    assert_eq!(
        text(
            "var f; [f = function () {}] = []; var g; ({ g = () => 1 } = {}); var h = class {}; var k; k = class {}; var m; [m = class { static s() {} }] = []; [f.name, g.name, h.name, k.name, m.name, m.s.name].join()"
        ),
        "f,g,h,k,m,s"
    );
}

#[test]
fn generator_parameter_patterns_bind_during_the_call() {
    assert_eq!(
        text(
            "var log = []; function* g([x]) { log.push('body'); } try { g({ [Symbol.iterator]() { throw 'it'; } }); log.push('no-throw'); } catch (e) { log.push('threw ' + e); } log.join()"
        ),
        "threw it"
    );
}

#[test]
fn static_blocks_read_super_properties() {
    assert_eq!(
        text(
            "class A { static x = 7 }; class B extends A { static y = (() => 1)(); static { this.z = super.x + 1 } }; [B.z, B.y].join()"
        ),
        "8,1"
    );
}

#[test]
fn for_loops_assign_to_private_member_targets() {
    assert_eq!(
        text(
            "class A { static #x = 1; static t() { var r = []; for (this.#x of [5, 6]) r.push(this.#x); for (this.#x in { a: 1 }) r.push(this.#x); return r.join() } }; A.t()"
        ),
        "5,6,a"
    );
}

#[test]
fn class_early_errors_reject_arguments_and_undeclared_private_names() {
    for source in [
        "class A { x = arguments }",
        "class A { static { arguments } }",
        "class A { x = () => arguments }",
        "class A { #x; m(o) { return o.#y } }",
        "var o = {}; o.#x",
    ] {
        match runtime().eval(source) {
            Err(EvalError::Source(error)) => {
                assert_eq!(error.kind, SourceErrorKind::Syntax, "{source}")
            }
            other => panic!("{source} => {other:?}"),
        }
    }
    for source in [
        "class A { x = function () { return arguments }; }; 1",
        "class A { static { function f() { return arguments } } }; 1",
        "class A { static { (function ({ t = arguments }) {})({}); } }; 1",
        "class A { m(o) { return o.#x } #x; }; 1",
        "class A { #x; m() { class B { m(o) { return o.#x } } } }; 1",
        "class A { #y; n() { return class { #x; m() { return this.#y } } } }; 1",
    ] {
        assert!(runtime().eval(source).is_ok(), "{source}");
    }
}

#[test]
fn escaped_keywords_yield_identifiers_and_arrow_defaults_follow_the_specification() {
    assert_eq!(text("var obj = ({ bre\\u0061k: 42 }); obj['break']"), "42");
    assert_eq!(text("var yield = 'y'; var o = { [yield]: 1 }; o.y"), "1");
    assert_eq!(text("var f = (_ = (3)) => 1; f()"), "1");
    assert_eq!(thrown("const c = null; 0, [c] = [1]").0, "TypeError");
    assert!(matches!(
        runtime().eval("var \\u0062reak = 1"),
        Err(EvalError::Source(error)) if error.kind == SourceErrorKind::Syntax
    ));
}

#[test]
fn numeric_separators_sit_between_digits() {
    assert_eq!(text("1_000 + 0b1_0 + 1_0.5 + 1e1_0"), "10000001012.5");
    for source in ["0_0", "08_1", "0_1n", "1__0", "1_", "1._5"] {
        match runtime().eval(source) {
            Err(EvalError::Source(error)) => {
                assert_eq!(error.kind, SourceErrorKind::Syntax, "{source}")
            }
            other => panic!("{source} => {other:?}"),
        }
    }
}

#[test]
fn block_scopes_repeat_only_sloppy_plain_functions() {
    for source in [
        "\"use strict\"; { function f() {} function f() {} }",
        "{ async function f() {} async function f() {} }",
        "{ function f() {} async function f() {} }",
        "{ function *g() {} function *g() {} }",
        "{ var f; function f() {} }",
        "{ function f() {} { var f; } }",
    ] {
        match runtime().eval(source) {
            Err(EvalError::Source(error)) => {
                assert_eq!(error.kind, SourceErrorKind::Syntax, "{source}")
            }
            other => panic!("{source} => {other:?}"),
        }
    }
    for source in [
        "{ function f() {} function f() {} }; 1",
        "switch (1) { case 1: function f() {} case 2: function f() {} }; 1",
        "{ function f() {} let g; } { function f() {} }; 1",
    ] {
        assert!(runtime().eval(source).is_ok(), "{source}");
    }
}

#[test]
fn class_field_names_and_computed_keys_follow_the_specification() {
    for source in [
        "class A { static prototype = 1 }",
        "class A { constructor = 1 }",
        "class A { static 'prototype'() {} }",
        "async function f() { await: 1; }",
    ] {
        match runtime().eval(source) {
            Err(EvalError::Source(error)) => {
                assert_eq!(error.kind, SourceErrorKind::Syntax, "{source}")
            }
            other => panic!("{source} => {other:?}"),
        }
    }
    assert_eq!(
        text("try { class A { static ['prototype'] = 1 } } catch (e) { e.name }"),
        "TypeError"
    );
    assert_eq!(
        text(
            "var log = []; var k = { toString() { log.push('s'); return 'q'; } }; class A { [k] = (log.push('i'), 1) }; new A(); new A(); log.join()"
        ),
        "s,i,i"
    );
}

#[test]
fn strict_code_may_not_bind_or_assign_eval_or_arguments() {
    for source in [
        "\"use strict\"; eval = 42",
        "\"use strict\"; var arguments",
        "\"use strict\"; arguments++",
        "\"use strict\"; function f(arguments) {}",
        "\"use strict\"; (eval => 1)",
        "\"use strict\"; ({ eval } = {})",
    ] {
        match runtime().eval(source) {
            Err(EvalError::Source(error)) => {
                assert_eq!(error.kind, SourceErrorKind::Syntax, "{source}")
            }
            other => panic!("{source} => {other:?}"),
        }
    }
    assert_eq!(text("var eval; ({ eval } = { eval: 3 }); eval"), "3");
    assert_eq!(text("\"use strict\"; var x = eval; typeof x"), "function");
}

#[test]
fn delete_inside_with_removes_the_object_property_first() {
    assert_eq!(
        text("var o = { p3: 3 }; var r; with (o) { r = delete p3 } [r, o.p3, typeof o.p3].join()"),
        "true,,undefined"
    );
    assert_eq!(
        text(
            "this.p3 = 3; var o = { p3: 3 }; var r; with (o) { r = delete p3 } [r, o.p3, p3].join()"
        ),
        "true,,3"
    );
    assert_eq!(
        text("var q = 1; var o = {}; var r; with (o) { r = delete q } [r, q].join()"),
        "false,1"
    );
}

#[test]
fn regexp_writes_of_a_read_only_last_index_throw() {
    assert_eq!(
        text(
            "var r = /./g; r[Symbol.replace]('x', 'x'); Object.defineProperty(r, 'lastIndex', { writable: false }); try { r[Symbol.replace]('x', 'x'); 'no' } catch (e) { e.name }"
        ),
        "TypeError"
    );
    assert_eq!(
        text(
            "var r = /a/g; Object.defineProperty(r, 'lastIndex', { writable: false }); try { r.exec('a'); 'no' } catch (e) { e.name }"
        ),
        "TypeError"
    );
    assert_eq!(
        text(
            "var r = /a/; Object.defineProperty(r, 'lastIndex', { writable: false }); r.test('a')"
        ),
        "true"
    );
}

#[test]
fn iterator_helpers_produce_lazy_and_eager_results() {
    assert_eq!(
        text("[1, 2, 3, 4].values().map(x => x * 2).toArray().join()"),
        "2,4,6,8"
    );
    assert_eq!(
        text("[1, 2, 3, 4, 5].values().filter(x => x % 2).toArray().join()"),
        "1,3,5"
    );
    assert_eq!(
        text("[1, 2, 3, 4, 5].values().take(2).toArray().join()"),
        "1,2"
    );
    assert_eq!(
        text("[1, 2, 3, 4, 5].values().drop(3).toArray().join()"),
        "4,5"
    );
    assert_eq!(
        text("[[1, 2], [3]].values().flatMap(x => x).toArray().join()"),
        "1,2,3"
    );
    assert_eq!(text("[1, 2, 3].values().reduce((a, b) => a + b, 10)"), "16");
    assert_eq!(text("[1, 2, 3].values().find(x => x > 1)"), "2");
    assert_eq!(
        text("[1, 2, 3].values().some(x => x > 2) + ',' + [1, 2, 3].values().every(x => x > 2)"),
        "true,false"
    );
    assert_eq!(
        text(
            "Iterator.from({ next() { return { value: 7, done: false }; } }).take(2).toArray().join()"
        ),
        "7,7"
    );
    assert_eq!(
        text("Object.prototype.toString.call([].values().map(x => x))"),
        "[object Iterator Helper]"
    );
    assert_eq!(thrown("[1, 2, 3].values().take(NaN)").0, "RangeError");
    assert_eq!(
        text(
            "var closed = 0; var c = { __proto__: Iterator.prototype, get next() { throw 'next'; }, return() { closed++; return {}; } }; try { c.map(); } catch (e) {} closed"
        ),
        "1"
    );
    assert_eq!(
        text(
            "var log = []; var it = { __proto__: Iterator.prototype, next() { return { value: 1, done: false }; }, return() { log.push('r'); return {}; } }; var h = it.map(x => x); h.return(); h.next().done + ',' + log.join()"
        ),
        "true,r"
    );
}

#[test]
fn iterator_proposal_methods_join_include_chunk_and_window() {
    assert_eq!(
        text("['one', null, 'two', undefined].values().join()"),
        "one,,two,"
    );
    assert_eq!(text("[1, 2, 3].values().join('&&')"), "1&&2&&3");
    assert_eq!(
        text("[4, 5, 6, 7].values().includes(6) + ',' + [4, 5, 6, 7].values().includes(4, 1)"),
        "true,false"
    );
    assert_eq!(
        text("[1, 2, 3, 4, 5].values().chunks(2).toArray().map(c => c.join('+')).join('|')"),
        "1+2|3+4|5"
    );
    assert_eq!(
        text("[0, 1, 2, 3, 4].values().windows(2).toArray().map(c => c.join('')).join('|')"),
        "01|12|23|34"
    );
    assert_eq!(
        text(
            "[0, 1, 2, 3, 4, 5].values().windows(100, 'allow-partial').toArray().map(c => c.join('')).join('|')"
        ),
        "012345"
    );
    assert_eq!(
        text("[0, 1, 2, 3, 4, 5].values().windows(100).toArray().length"),
        "0"
    );
    assert_eq!(
        text("Symbol.dispose.toString() + ',' + Symbol.asyncDispose.toString()"),
        "Symbol(Symbol.dispose),Symbol(Symbol.asyncDispose)"
    );
    assert_eq!(thrown("[1, 2].values().windows(0)").0, "RangeError");
    assert_eq!(thrown("[1, 2].values().windows('1')").0, "TypeError");
}

#[test]
fn error_cause_map_group_by_and_species_follow_the_specification() {
    assert_eq!(
        text(
            "var m = Map.groupBy([1, 2, 3, 4], x => x % 2 ? 'odd' : 'even'); [new Error('x', { cause: 1 }).cause, Object.keys(new Error('x', { cause: 2 })).length, m.get('odd').join() + '|' + m.get('even').join(), Map[Symbol.species] === Map, Object.getOwnPropertyNames(TypeError.prototype).join(), Map.groupBy.length].join(';')"
        ),
        "1;0;1,3|2,4;true;constructor,name,message;2"
    );
    assert_eq!(text("Object.keys(new Error('x')).length"), "0");
}

#[test]
fn set_methods_combine_sets_and_set_like_arguments() {
    assert_eq!(
        text(
            "[...new Set([1, 2, 3]).union(new Set([3, 4]))].join() + '|' + [...new Set([1, 2, 3]).intersection(new Set([3, 2, 9]))].join() + '|' + [...new Set([1, 2, 3]).difference(new Set([2]))].join() + '|' + [...new Set([1, 2, 3]).symmetricDifference(new Set([3, 4]))].join()"
        ),
        "1,2,3,4|2,3|1,3|1,2,4"
    );
    assert_eq!(
        text(
            "[new Set([1, 2]).isSubsetOf(new Set([1, 2, 3])), new Set([1, 2, 3]).isSupersetOf(new Set([1])), new Set([1, 2]).isDisjointFrom(new Set([3])), new Set([1, 2]).isDisjointFrom(new Set([2, 3]))].join()"
        ),
        "true,true,true,false"
    );
    assert_eq!(
        text(
            "[...new Set([1, 2, 3]).intersection({ size: 2, has(x) { return x > 1; }, keys() { return [2, 3][Symbol.iterator](); } })].join()"
        ),
        "2,3"
    );
    assert_eq!(
        text("Set.prototype.union.length + ',' + Set.prototype.isSubsetOf.length"),
        "1,1"
    );
    assert_eq!(
        thrown("new Set([1]).union({ size: NaN, has() {}, keys() {} })").0,
        "TypeError"
    );
}

#[test]
fn atomics_operations_wrap_to_the_element_and_wait_throws_on_this_thread() {
    assert_eq!(
        text(
            "(() => { const t = (f) => { try { return String(f()); } catch (e) { return e.constructor.name; } }; const a = new Int32Array(new SharedArrayBuffer(16)); const b = new Int8Array(new SharedArrayBuffer(4)); const c = new BigInt64Array(new SharedArrayBuffer(16)); return [t(() => Atomics.store(b, 0, 200)), t(() => b[0]), t(() => Atomics.compareExchange(b, 0, 200, 1)), t(() => b[0]), t(() => Atomics.add(b, 1, Infinity)), t(() => Atomics.add(c, 0, 5n)), t(() => Atomics.compareExchange(c, 0, 5n, 9n)), t(() => c[0]), t(() => Atomics.load(new Float64Array(4), 0)), t(() => Atomics.wait(new Int32Array(4), 0, 0, 0)), t(() => Atomics.wait(a, 0, 1, 0)), t(() => Atomics.wait(a, 0, 0, 0)), t(() => Atomics.isLockFree(3)), t(() => Atomics.pause(1.5))].join(','); })()"
        ),
        "200,-56,-56,1,0,0,5,9,TypeError,TypeError,TypeError,TypeError,false,TypeError"
    );
    assert_eq!(
        text(
            "Object.prototype.toString.call(Atomics) + ',' + Atomics.add.length + ',' + Atomics.compareExchange.length"
        ),
        "[object Atomics],3,4"
    );
}

#[test]
fn promise_statics_and_combinators_use_the_receiver_as_the_capability_constructor() {
    let mut runtime = runtime();
    runtime
        .eval(
            r#"var log = [];
Promise.any([Promise.reject('a'), Promise.resolve('b'), 'c']).then(function (v) { log.push('any ' + v); });
Promise.any([Promise.reject('x'), Promise.reject('y')]).catch(function (e) {
  log.push('agg ' + (e instanceof AggregateError) + ' ' + e.errors.join(',') + ' ' + Object.prototype.hasOwnProperty.call(e, 'message') + ' ' + Object.keys(e).length);
});
Promise.any([]).catch(function (e) { log.push('empty ' + e.errors.length); });
class Sub extends Promise {}
Sub.all([1]).then(function (v) { log.push('sub-all ' + v.join(',')); });
log.push('sub-resolve ' + (Sub.resolve(3) instanceof Sub) + ' ' + (Sub.resolve(3) instanceof Promise));
var sp = Sub.resolve(4);
log.push('same ' + (Promise.resolve.call(Sub, sp) === sp) + ' ' + (Promise.resolve.call(Promise, sp) === sp));
log.push('all-species ' + (Sub.all([]) instanceof Sub) + ' ' + (new Sub(function (r) { r(1); }) instanceof Sub));
try { Promise.all.call(1, []); } catch (e) { log.push('non-ctor ' + e.constructor.name); }
try { Promise.resolve.call(1, 2); } catch (e) { log.push('resolve-nonobj ' + e.constructor.name); }
function Twice(executor) { executor(function () {}, function () {}); executor(function () {}, function () {}); }
try { Promise.resolve.call(Twice, 1); } catch (e) { log.push('twice ' + e.constructor.name); }
var closed = 0;
var iterable = { [Symbol.iterator]() { return { next() { return { value: 1, done: false }; }, return() { closed++; return {}; } }; } };
function C(executor) { return new Promise(executor); }
C.resolve = function () { throw 'boom'; };
C.all = Promise.all;
C.all(iterable).catch(function (e) { log.push('closed ' + closed + ' ' + e); });
Promise.reject.call(Promise, 'r').catch(function (e) { log.push('rej ' + e); });
Promise.resolve.call(Sub, 5).then(function (v) { log.push('res ' + v); });"#,
        )
        .expect("schedule");
    assert_eq!(
        runtime.eval("log.join(' | ')").expect("read"),
        Completion::String(
            "sub-resolve true true | same true false | all-species true true | non-ctor TypeError | resolve-nonobj TypeError | twice TypeError | empty 0 | closed 1 boom | rej r | res 5 | any b | agg true x,y false 0 | sub-all 1".into()
        )
    );
}

#[test]
fn internal_promise_functions_have_length_and_name_own_properties() {
    assert_eq!(
        text(
            "var out = []; new Promise(function (r, j) { out.push([r.length, r.name === '', Object.getOwnPropertyNames(r).join(), j.length, j.name === ''].join(',')); }); var w = Promise.withResolvers(); out.push([w.resolve.length, w.reject.length, Object.getOwnPropertyNames(w.resolve).join()].join(',')); out.join(' | ')"
        ),
        "1,true,length,name,1,true | 1,1,length,name"
    );
}

#[test]
fn promise_then_and_finally_derive_their_promise_from_the_species() {
    let mut runtime = runtime();
    runtime
        .eval(
            r#"var log = [];
class Sub extends Promise {}
var s = new Sub(function (r) { r(1); });
var t = s.then(function (v) { return v + 1; });
log.push('then-sub ' + (t instanceof Sub));
s.then(function (v) { log.push('then-val ' + v); });
t.then(function (v) { log.push('t ' + v); });
var f = s.finally(function () { return 9; });
log.push('finally-sub ' + (f instanceof Sub));
f.then(function (v) { log.push('finally ' + v); });
Sub.reject(2).then(null, function (e) { log.push('rej ' + e); });
var q = new Promise(function (r) { r(3); });
q.constructor = { [Symbol.species]: null };
log.push('null-species ' + (q.then() instanceof Promise));
var bad = new Promise(function (r) { r(3); });
bad.constructor = { [Symbol.species]: 1 };
try { bad.then(); } catch (e) { log.push('bad-species ' + e.constructor.name); }
var c2 = new Promise(function (r) { r(3); });
c2.constructor = 1;
try { c2.then(); } catch (e) { log.push('bad-ctor ' + e.constructor.name); }
try { Promise.prototype.finally.call(1, function () {}); } catch (e) { log.push('fin-nonobj ' + e.constructor.name); }
new Sub(function (r) { r(5); }).finally(function () { throw 'x'; }).catch(function (e) { log.push('fin-throw ' + e); });"#,
        )
        .expect("schedule");
    assert_eq!(
        runtime.eval("log.join(' | ')").expect("read"),
        Completion::String(
            "then-sub true | finally-sub true | null-species true | bad-species TypeError | bad-ctor TypeError | fin-nonobj TypeError | then-val 1 | rej 2 | t 2 | fin-throw x | finally 1".into()
        )
    );
}

#[test]
fn promise_with_resolvers_and_try_use_the_receiver_and_keep_the_reason_when_closing() {
    let mut runtime = runtime();
    runtime
        .eval(
            r#"var out = [];
class Sub extends Promise {}
var w = Sub.withResolvers();
out.push('wr ' + (w.promise instanceof Sub));
w.resolve(3);
w.promise.then(function (v) { out.push('wr-val ' + v); });
try { Promise.withResolvers.call(1); } catch (e) { out.push('wr-nonctor ' + e.constructor.name); }
Promise.try.call(Sub, function (a) { return a + 1; }, 4).then(function (v) { out.push('try ' + v); });
Promise.try.call(Sub, function () { throw 'e'; }).catch(function (e) { out.push('try-rej ' + e); });
try { Promise.try.call(1, function () { return 1; }); } catch (e) { out.push('try-nonobj ' + e.constructor.name); }
var bad = { [Symbol.iterator]() { return { next() { return { value: 1, done: false }; }, return: 5 }; } };
function C2(ex) { return new Promise(ex); }
C2.resolve = function () { throw 'bad promise resolve'; };
C2.all = Promise.all;
C2.all(bad).catch(function (e) { out.push('close-keep ' + e); });"#,
        )
        .expect("schedule");
    assert_eq!(
        runtime.eval("out.join(' | ')").expect("read"),
        Completion::String(
            "wr true | wr-nonctor TypeError | try-nonobj TypeError | wr-val 3 | try 5 | try-rej e | close-keep bad promise resolve".into()
        )
    );
}

#[test]
fn bound_functions_are_constructors_when_their_target_is() {
    assert_eq!(
        text(
            "var bound = (function () {}).bind(); Object.defineProperty(bound, 'prototype', { get: function () { throw new Error('getter'); } }); var r = []; try { Reflect.construct(Promise, [function () {}], bound); } catch (e) { r.push(e.constructor.name + ':' + e.message); } var F = function (a) { this.a = a; }; var B = F.bind(null, 7); r.push((new B()).a); try { Reflect.construct(function () {}, [], (() => 1).bind(null)); } catch (e) { r.push(e.constructor.name); } r.join(' ');"
        ),
        "Error:getter 7 TypeError"
    );
}

#[test]
fn bound_functions_take_their_length_and_name_from_the_target() {
    assert_eq!(
        text(
            "var out = []; function fn() {} Object.defineProperty(fn, 'length', { value: NaN }); out.push(fn.bind().length); Object.defineProperty(fn, 'length', { value: Infinity }); out.push(fn.bind(0, 0).length); Object.defineProperty(fn, 'length', { value: 3.66 }); out.push(fn.bind(1).length); Object.defineProperty(fn, 'length', { value: -Infinity }); out.push(fn.bind().length); function t() {} Object.defineProperty(t, 'name', { value: 5 }); out.push('[' + t.bind().name + ']'); function u() {} out.push(u.bind(null).name); var g = Object.defineProperty(function () {}, 'name', { get: function () { throw 'x'; } }); try { g.bind(); } catch (e) { out.push('name-throws ' + e); } var bf = (function () {}).bind(); try { bf.caller; } catch (e) { out.push('caller ' + e.constructor.name); } try { bf.arguments = {}; } catch (e) { out.push('arguments-set ' + e.constructor.name); } out.push(Object.getOwnPropertyNames(bf).join()); out.join(' | ');"
        ),
        "0 | Infinity | 3 | 0 | [bound ] | bound u | name-throws x | caller TypeError | arguments-set TypeError | length,name"
    );
}

#[test]
fn instanceof_consults_symbol_has_instance_and_the_intrinsic_is_ordinary() {
    assert_eq!(
        text(
            "var out = []; function F() {} out.push(new F() instanceof F); out.push(({}) instanceof F); var B = F.bind(null); out.push(new F() instanceof B); var custom = { [Symbol.hasInstance](v) { return v === 1; } }; out.push(1 instanceof custom, 2 instanceof custom); out.push(typeof Function.prototype[Symbol.hasInstance]); var d = Object.getOwnPropertyDescriptor(Function.prototype, Symbol.hasInstance); out.push(d.writable, d.enumerable, d.configurable, Function.prototype[Symbol.hasInstance].name, Function.prototype[Symbol.hasInstance].length); out.push(Function.prototype[Symbol.hasInstance].call({}, 1)); try { ({}) instanceof {}; } catch (e) { out.push(e.constructor.name); } try { 1 instanceof { [Symbol.hasInstance]: 3 }; } catch (e) { out.push(e.constructor.name); } out.join(' ');"
        ),
        "true false true true false function false false false [Symbol.hasInstance] 1 false TypeError TypeError"
    );
}

#[test]
fn iterator_concat_yields_each_iterable_in_turn() {
    assert_eq!(
        text(
            "var out = []; out.push(Iterator.concat([1, 2], new Set([3])).toArray().join()); out.push(Iterator.concat.length + ',' + Iterator.concat.name); try { Iterator.concat('ab'); } catch (e) { out.push(e.constructor.name); } out.join(' | ');"
        ),
        "1,2,3 | 0,concat | TypeError"
    );
}

#[test]
fn iterator_zip_and_zip_keyed_take_values_in_step() {
    assert_eq!(
        text(
            "var out = []; out.push(Iterator.zip([[1, 2], [3, 4, 5]]).toArray().map(function (x) { return x.join(','); }).join(';')); out.push(Iterator.zip([[1], [2, 3]], { mode: 'longest' }).toArray().map(function (x) { return String(x); }).join(';')); out.push(Iterator.zipKeyed({ a: [1], b: [2, 3] }).toArray().map(function (o) { return o.a + ':' + o.b; }).join()); try { Iterator.zip([[1], [2, 3]], { mode: 'strict' }).toArray(); } catch (e) { out.push(e.constructor.name); } out.join(' | ');"
        ),
        "1,3;2,4 | 1,2;,3 | 1:2 | TypeError"
    );
}

#[test]
fn iterator_helpers_keep_their_reason_when_the_close_throws() {
    assert_eq!(
        text(
            "var it = Object.create(Iterator.prototype, { next: { value: function () { return { done: false, value: 1 }; } }, return: { value: function () { throw 'b'; } } }); var caught; try { it.map(function () { throw 'a'; }).next(); } catch (e) { caught = e; } var ctor; try { new Iterator(); } catch (e) { ctor = e.constructor.name; } var limit; try { it.take(Number.MAX_SAFE_INTEGER + 1); } catch (e) { limit = e.constructor.name; } [caught, Iterator.length, Iterator.prototype.toArray.length, ctor, limit].join(',');"
        ),
        "a,0,0,TypeError,RangeError"
    );
}

#[test]
fn disposable_stack_disposes_in_reverse_and_combines_errors_in_suppressed_error() {
    assert_eq!(
        text(
            "var log = []; var s = new DisposableStack(); s.defer(function () { log.push('d1'); }); s.defer(function () { log.push('d2'); }); s.dispose(); log.push(s.disposed); var t = new DisposableStack(); t.defer(function () { throw 'first'; }); t.defer(function () { throw 'second'; }); var caught; try { t.dispose(); } catch (e) { caught = e; } log.push([caught.constructor.name, caught.error, caught.suppressed].join(',')); log.join(' ');"
        ),
        "d2 d1 true SuppressedError,first,second"
    );
}

#[test]
fn async_disposable_stack_awaits_each_entry_in_reverse() {
    let mut runtime = runtime();
    runtime
        .eval(
            "var out = []; var a = new AsyncDisposableStack(); a.defer(function () { out.push('x'); }); a.use(null); a.disposeAsync().then(function () { out.push('done'); });",
        )
        .expect("schedule");
    assert_eq!(
        runtime.eval("out.join()").expect("read"),
        Completion::String("x,done".into())
    );
}

#[test]
fn function_and_method_parameter_lists_follow_their_early_errors() {
    for source in [
        "function f(a, a) { 'use strict'; }",
        "function f(a, a = 1) {}",
        "function f(a, ...a) {}",
        "({ m(a, a) {} })",
        "({ m(a = 1) { 'use strict'; } })",
        "({ get x(a) {} })",
        "({ set x() {} })",
        "({ set x(...a) {} })",
        "class C { set x(a, b) {} }",
    ] {
        assert!(
            matches!(
                runtime().eval(source),
                Err(EvalError::Source(error)) if error.kind == SourceErrorKind::Syntax
            ),
            "{source}"
        );
    }
    assert_eq!(
        text("function f(a, a) { return a; } f(1, 2) + ({ set x(a = 1) {} }, 0)"),
        "2"
    );
}

#[test]
fn private_names_are_rejected_where_the_grammar_forbids_them() {
    for source in [
        "class C { #x; m() { delete this.#x; } }",
        "class C { #x; m() { delete (this.#x); } }",
        "class C { #x; m() { delete this.f().#x } }",
        "class C { #constructor }",
        "class C { static #constructor() {} }",
        "class C { #x; m() { super.#x } }",
        "class C { #x; m() { ({ #x: a } = {}) } }",
        "class C { # x; }",
        "class C { #x; m() { this.# x } }",
    ] {
        assert!(
            matches!(
                runtime().eval(source),
                Err(EvalError::Source(error)) if error.kind == SourceErrorKind::Syntax
            ),
            "{source}"
        );
    }
    assert_eq!(
        text("class C { #x = 1; m() { return this.#x } } new C().m()"),
        "1"
    );
}

#[test]
fn strict_reserved_words_are_neither_bound_nor_referenced() {
    for source in [
        "'use strict'; implements",
        "'use strict'; ({implements})",
        "'use strict'; var o = {implements}",
        "'use strict'; var private;",
        "'use strict'; function f(static) {}",
    ] {
        assert!(
            matches!(
                runtime().eval(source),
                Err(EvalError::Source(error)) if error.kind == SourceErrorKind::Syntax
            ),
            "{source}"
        );
    }
    assert_eq!(
        text("var implements = 3; var o = { implements: implements }; o.implements"),
        "3"
    );
}

#[test]
fn function_declarations_in_statement_positions_follow_annex_b() {
    for source in [
        "if (true) async function f() {}",
        "if (true) function* g() {}",
        "'use strict'; if (true) function f() {}",
        "while (false) function f() {}",
        "while (false) async function f() {}",
        "'use strict'; lbl: function f() {}",
    ] {
        assert!(
            matches!(
                runtime().eval(source),
                Err(EvalError::Source(error)) if error.kind == SourceErrorKind::Syntax
            ),
            "{source}"
        );
    }
    assert_eq!(
        text("if (true) function f() { return 1; } lbl: function g() { return 2; } 'accepted'"),
        "accepted"
    );
}

#[test]
fn unregistered_symbols_can_be_held_weakly() {
    assert_eq!(
        text(
            "var s = Symbol('k'); var wm = new WeakMap(); wm.set(s, 1); [wm.get(s), wm.has(s), wm.delete(s), wm.has(s)].join(',')"
        ),
        "1,true,true,false"
    );
    assert_eq!(
        text("var s = Symbol(); var ws = new WeakSet(); ws.add(s); ws.has(s)"),
        "true"
    );
    assert_eq!(
        text("var s = Symbol(); new WeakRef(s).deref() === s"),
        "true"
    );
    assert_eq!(
        thrown("new WeakMap().set(Symbol.for('registered'), 1)").0,
        "TypeError"
    );
    assert_eq!(thrown("new WeakMap().set(1, 1)").0, "TypeError");
    assert_eq!(
        thrown("new WeakSet().add(Symbol.for('registered'))").0,
        "TypeError"
    );
    assert_eq!(
        thrown("new WeakRef(Symbol.for('registered'))").0,
        "TypeError"
    );
}

#[test]
fn weak_map_upsert_checks_the_key_before_the_callback() {
    assert_eq!(
        text("var s = Symbol(); var wm = new WeakMap(); wm.getOrInsert(s, 5) + ',' + wm.get(s)"),
        "5,5"
    );
    assert_eq!(
        text(
            "var k = {}; var wm = new WeakMap(); [wm.getOrInsert(k, 1), wm.getOrInsert(k, 2), wm.getOrInsertComputed({}, function (x) { return typeof x; }), WeakMap.prototype.getOrInsert.length, WeakMap.prototype.getOrInsertComputed.length].join(',')"
        ),
        "1,1,object,2,2"
    );
    assert_eq!(
        text(
            "var calls = 0; try { new WeakMap().getOrInsertComputed(1, function () { calls++; }); } catch (e) { } calls"
        ),
        "0"
    );
    assert_eq!(
        thrown("new WeakMap().getOrInsertComputed({}, 1)").0,
        "TypeError"
    );
    assert_eq!(
        thrown("new WeakMap().getOrInsert(Symbol.for('registered'), 1)").0,
        "TypeError"
    );
}

#[test]
fn json_stringify_calls_bigint_to_json_and_sees_array_proxies() {
    assert_eq!(
        text("BigInt.prototype.toJSON = function () { return 'big'; }; JSON.stringify(1n)"),
        "\"big\""
    );
    assert_eq!(thrown("JSON.stringify(1n)").0, "TypeError");
    assert_eq!(text("JSON.stringify(new Proxy([1, 2], {}))"), "[1,2]");
    assert_eq!(
        text("JSON.stringify({ a: 1, b: 2 }, new Proxy(['b'], {}))"),
        "{\"b\":2}"
    );
    assert_eq!(
        text(
            "var r = Proxy.revocable([], {}); r.revoke(); try { JSON.stringify(r.proxy); 'no' } catch (e) { e.name }"
        ),
        "TypeError"
    );
}

#[test]
fn json_raw_json_is_frozen_and_stringifies_verbatim() {
    assert_eq!(
        text("JSON.stringify({ n: JSON.rawJSON('1e1000') })"),
        "{\"n\":1e1000}"
    );
    assert_eq!(
        text(
            "var r = JSON.rawJSON('\"x\"'); [JSON.isRawJSON(r), JSON.isRawJSON({}), Object.isFrozen(r), Object.getPrototypeOf(r) === null, r.rawJSON].join(',')"
        ),
        "true,false,true,true,\"x\""
    );
    assert_eq!(thrown("JSON.rawJSON('{}')").0, "SyntaxError");
    assert_eq!(thrown("JSON.rawJSON(' 1')").0, "SyntaxError");
    assert_eq!(thrown("JSON.rawJSON('')").0, "SyntaxError");
}

#[test]
fn json_parse_reviver_context_carries_source_of_unmodified_primitives() {
    assert_eq!(
        text(
            r#"var seen = []; JSON.parse('[1, "a", {"b": true}]', function (k, v, c) { seen.push(k + ':' + (c.source === undefined ? '-' : c.source)); return v; }); seen.join(' ')"#
        ),
        r#"0:1 1:"a" b:true 2:- :-"#
    );
    assert_eq!(
        text(
            r#"JSON.parse('[1, 2]', function (k, v, c) { if (k === '0') { this[1] = 3; } return k === '1' ? (c.source === undefined ? 'none' : c.source) : v; })[1]"#
        ),
        "none"
    );
}

#[test]
fn json_parse_reviver_walks_array_proxies_by_length_and_propagates_errors() {
    assert_eq!(
        text(
            r#"var keys = []; var p = new Proxy([7], {}); p.other = 0; JSON.parse('[null, null]', function (k, v) { keys.push(k); if (k === '0') { this[1] = p; } return v; }); keys.join(',')"#
        ),
        "0,0,1,"
    );
    assert_eq!(
        text(
            r#"try { JSON.parse('[0, 0]', function (k) { if (k === '0') { this[1] = new Proxy([], { get: function (_, name) { if (name === 'length') { throw new RangeError('x'); } } }); } return 0; }); 'no' } catch (e) { e.name }"#
        ),
        "RangeError"
    );
}

#[test]
fn proxy_traps_receive_names_that_no_property_has() {
    assert_eq!(
        text(
            r#"var p = new Proxy({}, { getOwnPropertyDescriptor: function (t, k) { return k === 'neverInterned_zz9' ? { value: 1, writable: true, enumerable: true, configurable: true } : undefined; } }); Object.prototype.hasOwnProperty.call(p, 'neverInterned_zz9') ? 'yes' : 'no'"#
        ),
        "yes"
    );
    assert_eq!(
        text(
            r#"var p = new Proxy({}, { getOwnPropertyDescriptor: function (t, k) { return k === 'neverInterned_zz8' ? { value: 2, writable: true, enumerable: true, configurable: true } : undefined; } }); Reflect.getOwnPropertyDescriptor(p, 'neverInterned_zz8').value"#
        ),
        "2"
    );
    assert_eq!(
        text(
            r#"var k = ['neverInterned', 'zz7'].join('_'); 'neverInterned_zz7' === k && (k in Object.create(new Proxy({}, { has: function () { return true; } })))"#
        ),
        "true"
    );
    assert_eq!(
        text(
            r#"var k = ['neverInterned', 'zz5'].join('_'); Object.create(new Proxy({}, { get: function (t, key) { return key; } }))[k]"#
        ),
        "neverInterned_zz5"
    );
}

#[test]
fn proxy_prototype_and_extensibility_traps_check_their_target() {
    assert_eq!(
        thrown("var t = Object.preventExtensions({}); Object.getPrototypeOf(new Proxy(t, { getPrototypeOf: function () { return Array.prototype; } }))").0,
        "TypeError"
    );
    assert_eq!(
        text(
            "Reflect.setPrototypeOf(new Proxy({}, { setPrototypeOf: function () { return false; } }), null)"
        ),
        "false"
    );
    assert_eq!(
        thrown("Object.setPrototypeOf(new Proxy({}, { setPrototypeOf: function () { return false; } }), null)").0,
        "TypeError"
    );
    assert_eq!(
        thrown(
            "Object.isExtensible(new Proxy({}, { isExtensible: function () { return false; } }))"
        )
        .0,
        "TypeError"
    );
    assert_eq!(
        thrown("Object.preventExtensions(new Proxy({}, { preventExtensions: function () { return true; } }))").0,
        "TypeError"
    );
    assert_eq!(
        text(
            "var F = function () { this.nt = new.target; }; var G = function () {}; Reflect.construct(new Proxy(F, {}), [], G).nt === G"
        ),
        "true"
    );
}

#[test]
fn typed_array_set_streams_array_like_getters_but_snapshots_overlapping_views() {
    assert_eq!(
        text(
            "const target = new Uint8Array([0, 0]); const source = { length: 2, get 0() { return 5; }, get 1() { return target[0] + 1; } }; target.set(source); target.join(',')"
        ),
        "5,6"
    );
    assert_eq!(
        text(
            "const bytes = new Uint8Array([1, 2, 3]); bytes.set(bytes.subarray(0, 2), 1); bytes.join(',')"
        ),
        "1,1,2"
    );
    assert_eq!(
        text(
            "const target = new Int16Array(3); let log = ''; const src = { length: 2, get 0() { log += 'a'; return 4; }, get 1() { log += target[1]; return 6; } }; target.set(src, 1); log + '|' + target.join(',')"
        ),
        "a4|0,4,6"
    );
}

#[test]
fn typed_array_constructor_reads_iterator_once_and_checks_buffer_arithmetic() {
    assert_eq!(
        text(
            "const src = { get [Symbol.iterator]() { this.reads = (this.reads || 0) + 1; return function() { let index = 0; return { next() { return index < 3 ? { value: ++index, done: false } : { done: true }; } }; }; } }; const out = new Uint8Array(src); src.reads + ':' + out.join(',')"
        ),
        "1:1,2,3"
    );
    assert_eq!(
        thrown("new Uint8Array({ [Symbol.iterator]: 5, length: 1, 0: 7 })").0,
        "TypeError"
    );
    assert_eq!(
        text("new Uint8Array({ [Symbol.iterator]: null, length: 2, 0: 5, 1: 6 }).join(',')"),
        "5,6"
    );
    assert_eq!(
        thrown("new Float64Array(new ArrayBuffer(8), 0, Number.MAX_SAFE_INTEGER)").0,
        "RangeError"
    );
}

#[test]
fn typed_array_from_and_of_validate_iterators_and_constructed_length() {
    assert_eq!(
        text(
            "const src = { get [Symbol.iterator]() { this.reads = (this.reads || 0) + 1; return function() { let index = 0; return { next() { return index < 2 ? { value: ++index, done: false } : { done: true }; } }; }; } }; const result = Uint8Array.from(src); src.reads + ':' + Array.from(result).join(',')"
        ),
        "1:1,2"
    );
    assert_eq!(
        thrown("Uint8Array.from({ 0: 5, length: 1, [Symbol.iterator]: 7 })").0,
        "TypeError"
    );
    assert_eq!(
        text(
            "Array.from(Uint8Array.from({ 0: 8, 1: 9, length: 2, [Symbol.iterator]: null })).join(',')"
        ),
        "8,9"
    );
    assert_eq!(
        thrown(
            "function Short(count) { return new Uint8Array(Math.max(0, count - 1)); } Uint8Array.from.call(Short, [1, 2])"
        )
        .0,
        "TypeError"
    );
    assert_eq!(
        thrown(
            "function Short(count) { return new Uint8Array(Math.max(0, count - 1)); } Uint8Array.of.call(Short, 1, 2)"
        )
        .0,
        "TypeError"
    );
}

#[test]
fn typed_array_from_a_huge_array_like_throws_before_reading_it() {
    assert_eq!(
        thrown("new Uint8Array({ length: Math.pow(2, 53) })").0,
        "RangeError"
    );
    assert_eq!(
        thrown("var reads = 0; new Int32Array({ get length() { return 2 ** 40; }, get 0() { reads++; return 1; } })").0,
        "RangeError"
    );
    assert_eq!(
        text(
            "var reads = []; var ta = new Int8Array({ length: 2, get 0() { reads.push('a'); return 1; }, get 1() { reads.push('b'); return 2; } }); [ta.join(','), reads.join('')].join('|')"
        ),
        "1,2|ab"
    );
}

#[test]
fn reflect_get_uses_its_receiver_and_bigint_is_a_constructor_that_refuses_new() {
    assert_eq!(
        text("var target = { get x() { return this.v; } }; Reflect.get(target, 'x', { v: 42 })"),
        "42"
    );
    assert_eq!(
        text(
            "Reflect.getPrototypeOf(new Proxy({}, { getPrototypeOf: function () { return Array.prototype; } })) === Array.prototype"
        ),
        "true"
    );
    assert_eq!(
        text("Object.getPrototypeOf(Reflect.construct(Object, [], BigInt)) === BigInt.prototype"),
        "true"
    );
    assert_eq!(thrown("new BigInt(1)").0, "TypeError");
    assert_eq!(
        text(
            "var m = new Map(); m.getOrInsertComputed(-0, function (k) { return Object.is(k, 0) ? 'zero' : 'other'; }); m.get(0)"
        ),
        "zero"
    );
}

#[test]
fn proxy_set_get_has_delete_check_the_fixed_target_property() {
    assert_eq!(
        text(
            "var handler = {}; var recv; var seen = false; handler.set = function (t, k, v, r) { seen = this === handler && r === recv && k === 'prop' && v === 'value'; return true; }; var p = new Proxy({}, handler); recv = Object.create(p); recv.prop = 'value'; seen + ',' + Object.prototype.hasOwnProperty.call(recv, 'prop')"
        ),
        "true,false"
    );
    assert_eq!(
        text(
            "var pParent = Object.create(new Proxy({ get attr() { return this; } }, {})); pParent.attr === pParent"
        ),
        "true"
    );
    assert_eq!(
        text(
            "var log = []; var recv = Object.create(new Proxy({}, { set: function (t, k, v, r) { log.push(k); return true; } })); recv[3] = 'v'; log.join(',')"
        ),
        "3"
    );
    assert_eq!(
        thrown("var t = {}; Object.defineProperty(t, 'x', { value: 1, writable: false, configurable: false }); new Proxy(t, { get: function () { return 2; } }).x").0,
        "TypeError"
    );
    assert_eq!(
        thrown("var t = {}; Object.defineProperty(t, 'x', { value: 1, configurable: false }); 'x' in new Proxy(t, { has: function () { return false; } })").0,
        "TypeError"
    );
    assert_eq!(
        thrown("var t = {}; Object.defineProperty(t, 'x', { value: 1, configurable: false }); delete new Proxy(t, { deleteProperty: function () { return true; } }).x").0,
        "TypeError"
    );
    assert_eq!(
        thrown("var t = {}; Object.defineProperty(t, 'x', { value: 1, writable: false, configurable: false }); new Proxy(t, { set: function () { return true; } }).x = 2").0,
        "TypeError"
    );
}

#[test]
fn lazy_function_prototype_and_proxy_chains_follow_the_spec() {
    assert_eq!(
        text(
            "var d = Object.getOwnPropertyDescriptor(function () {}, 'prototype'); [d.writable, d.enumerable, d.configurable].join(',')"
        ),
        "true,false,false"
    );
    assert_eq!(
        text(
            "var f = function () {}; Object.getOwnPropertyDescriptor(new Proxy(new Proxy(f, {}), {}), 'prototype') !== undefined ? 'yes' : 'no'"
        ),
        "yes"
    );
    assert_eq!(
        thrown("Object.defineProperty(function () {}, 'prototype', { set: function () {} })").0,
        "TypeError"
    );
    assert_eq!(
        text(
            "var proto = new Proxy({}, { get: function (t, k) { return k === '0' ? 'T' : undefined; } }); Object.create(proto)[0]"
        ),
        "T"
    );
    assert_eq!(
        text(
            "function Custom() {} var p = new Proxy({}, { getPrototypeOf: function () { return Custom.prototype; } }); p instanceof Custom"
        ),
        "true"
    );
    assert_eq!(
        text(
            "var arr = [1]; var p = new Proxy(new Proxy(arr, {}), { deleteProperty: undefined }); Reflect.deleteProperty(p, 'length') + ',' + delete p[0]"
        ),
        "false,true"
    );
}

#[test]
fn restricted_caller_and_arguments_callee_follow_strictness() {
    assert_eq!(
        text("function g() { return g.caller; } g() === null ? 'null' : 'other'"),
        "null"
    );
    assert_eq!(
        thrown("function h() { 'use strict'; return h.caller; } h()").0,
        "TypeError"
    );
    assert_eq!(
        text(
            "var d = Object.getOwnPropertyDescriptor(function () { 'use strict'; return arguments; }(), 'callee'); [typeof d.get, typeof d.set, d.get === d.set, d.enumerable, d.configurable].join(',')"
        ),
        "function,function,true,false,false"
    );
    assert_eq!(
        text(
            "var d = Object.getOwnPropertyDescriptor(function () { return arguments; }(), 'callee'); [typeof d.value, d.writable, d.enumerable, d.configurable].join(',')"
        ),
        "function,true,false,true"
    );
    assert_eq!(text("Function().name"), "anonymous");
    assert_eq!(
        text(
            "var T = Object.getOwnPropertyDescriptor(function () { 'use strict'; return arguments; }(), 'callee').get; [T.length, T.name, Object.isExtensible(T), Object.getOwnPropertyDescriptor(T, 'length').configurable].join(',')"
        ),
        "0,,false,false"
    );
}

#[test]
fn constructing_through_a_proxy_revoked_during_its_prototype_read_throws() {
    assert_eq!(
        thrown("var handle = Proxy.revocable(function () {}, { get: function () { handle.revoke(); } }); var f = handle.proxy; new f()").0,
        "TypeError"
    );
    assert_eq!(
        text("var f = new Proxy(function () {}, {}); typeof new f()"),
        "object"
    );
}

#[test]
fn methods_and_accessors_have_no_prototype_and_are_not_constructors() {
    assert_eq!(
        text(
            "var o = { m() {}, get g() { return 1; } }; [o.m.hasOwnProperty('prototype'), Object.getOwnPropertyDescriptor(o, 'g').get.hasOwnProperty('prototype')].join(',')"
        ),
        "false,false"
    );
    assert_eq!(thrown("var o = { m() {} }; new o.m()").0, "TypeError");
    assert_eq!(
        text("var o = { *g() {} }; o.g.hasOwnProperty('prototype') ? 'yes' : 'no'"),
        "yes"
    );
    assert_eq!(
        text("class C { m() {} }; C.prototype.m.hasOwnProperty('prototype') ? 'yes' : 'no'"),
        "no"
    );
    assert_eq!(
        text("class C { constructor() { this.x = 1; } }; new C().x"),
        "1"
    );
    assert_eq!(
        text("var o = { f: function () {} }; o.f.hasOwnProperty('prototype') ? 'yes' : 'no'"),
        "yes"
    );
}

#[test]
fn compound_assignment_converts_the_key_once_after_the_nullish_check() {
    assert_eq!(
        thrown("var base = null; var prop = { toString: function () { throw new RangeError('key'); } }; base[prop] *= 1").0,
        "TypeError"
    );
    assert_eq!(
        text(
            "var calls = 0; var base = {}; var prop = { toString: function () { calls++; return 'k'; } }; base[prop] = 1; base[prop] += 2; base[prop]++; [calls, base.k].join(',')"
        ),
        "3,4"
    );
    assert_eq!(
        text(
            "var calls = 0; var base = { k: 1 }; var prop = { toString: function () { calls++; return 'k'; } }; var variable = prop; base[variable] *= 3; [calls, base.k, variable === prop].join(',')"
        ),
        "1,3,true"
    );
}

#[test]
fn compound_and_update_inside_with_write_to_the_object_that_the_read_chose() {
    assert_eq!(
        text(
            "function f() { var x = 0; var scope = { get x() { delete this.x; return 2; } }; with (scope) { x *= 3; } return [scope.x, x].join(','); } f()"
        ),
        "6,0"
    );
    assert_eq!(
        text(
            "function f() { var x = 0; var scope = { get x() { delete this.x; return 2; } }; with (scope) { x++; } return [scope.x, x].join(','); } f()"
        ),
        "3,0"
    );
    assert_eq!(
        text(
            "function f() { var x = 1; var scope = { x: 5 }; with (scope) { x += 2; } return [scope.x, x].join(','); } f()"
        ),
        "7,1"
    );
}

#[test]
fn strict_write_inside_with_throws_when_its_name_was_removed_by_the_read() {
    assert_eq!(
        text(
            "var count = 0; var scope = { get x() { delete this.x; return 2; } }; with (scope) { (function () { 'use strict'; try { count++; x |= 4; count++; } catch (e) { count += 10; } })(); } [count, 'x' in scope].join(',')"
        ),
        "11,false"
    );
    assert_eq!(
        text(
            "var scope = { get x() { delete this.x; return 2; } }; with (scope) { x |= 4; } ('x' in scope) + ',' + scope.x"
        ),
        "true,6"
    );
}

#[test]
fn hashbang_comments_and_private_logical_assignment() {
    assert_eq!(text("#!/usr/bin/env node\n'after'"), "after");
    assert_eq!(text("eval('#!x\\n1 + 1')"), "2");
    assert_eq!(
        text(
            "class C { #x = 0; run() { this.#x ||= 5; this.#x &&= this.#x + 1; this.#x ??= 9; return this.#x; } } new C().run()"
        ),
        "6"
    );
    assert_eq!(
        text("class C { #x = null; run() { this.#x ??= 3; return this.#x; } } new C().run()"),
        "3"
    );
}

#[test]
fn super_in_object_literal_methods_searches_from_the_literal_prototype() {
    assert_eq!(
        text(
            "var base = { greet() { return 'base'; } }; var o = { __proto__: base, greet() { return 'own+' + super.greet(); } }; o.greet()"
        ),
        "own+base"
    );
    assert_eq!(
        text(
            "var base = { v: 4 }; var o = { __proto__: base, get v2() { return super.v * 2; } }; o.v2"
        ),
        "8"
    );
    assert_eq!(
        text("var base = { m: 1 }; var o = { __proto__: base, m() { return super.m; } }; o.m()"),
        "1"
    );
}

#[test]
fn super_property_assignment_update_and_delete() {
    assert_eq!(
        text(
            "var base = {}; var o = { __proto__: base, m() { super.x = 5; return this.x + ',' + base.x; } }; o.m()"
        ),
        "5,undefined"
    );
    assert_eq!(
        text(
            "var base = { v: 1 }; var o = { __proto__: base, m() { super.v += 2; super.v++; return [this.v, base.v].join(','); } }; o.m()"
        ),
        "2,1"
    );
    assert_eq!(
        thrown("var o = { m() { delete super.x; } }; Object.setPrototypeOf(o, { x: 1 }); o.m()").0,
        "ReferenceError"
    );
    assert_eq!(
        text(
            "var base = Object.freeze({ v: 1 }); var o = { __proto__: base, m() { super.v = 2; return 'sloppy ok'; } }; o.m()"
        ),
        "sloppy ok"
    );
    assert_eq!(
        text(
            "var base = Object.freeze({ v: 1 }); var o = { __proto__: base, m() { 'use strict'; try { super.v = 2; return 'no'; } catch (e) { return e.name; } } }; o.m()"
        ),
        "TypeError"
    );
}

#[test]
fn completion_values_of_loops_try_and_finally() {
    assert_eq!(text("eval('1; for (var a in { x: 0 }) { }')"), "undefined");
    assert_eq!(text("eval('2; for (var b in { x: 0 }) { 3; }')"), "3");
    assert_eq!(text("eval('4; try { } finally { 5; }')"), "undefined");
    assert_eq!(text("eval('6; try { 7; } finally { 8; }')"), "7");
    assert_eq!(text("eval('1; if (true) { }')"), "undefined");
    assert_eq!(text("eval('1; do { } while (false)')"), "undefined");
}

#[test]
fn repeats_of_one_character_match_long_inputs_and_backtrack() {
    for source in [
        "/^a+$/.test('a'.repeat(20000))",
        "/^a+?$/.test('a'.repeat(20000))",
        "/^a+a$/.test('a'.repeat(20000))",
        "/^\\u{1F600}+\\u{1F600}$/u.test('\\u{1F600}'.repeat(5000))",
        "/^a*b$/.test('a'.repeat(20000) + 'b')",
    ] {
        assert_eq!(text(&format!("String({source})")), "true", "{source}");
    }
    assert_eq!(
        text("String(/^a+b$/.test('a'.repeat(20000) + 'c'))"),
        "false"
    );
}

#[test]
fn regexp_modifiers_change_flags_for_their_group_only() {
    assert_eq!(text("String(/(?i:a)b/.test('AB'))"), "false");
    assert_eq!(text("String(/(?i:a)b/.test('Ab'))"), "true");
    assert_eq!(text("String(/a(?-i:b)/i.test('AB'))"), "false");
    assert_eq!(text("String(/a(?-i:b)/i.test('Ab'))"), "true");
    assert_eq!(text("String(/(?s:.)/.test('\\n'))"), "true");
    assert_eq!(text("String(/(?-s:.)/s.test('\\n'))"), "false");
    assert_eq!(text("String(/(?m:^b)/.test('a\\nb'))"), "true");
    assert_eq!(text("String(/(?i:a)|B/.test('B'))"), "true");
    assert_eq!(thrown("new RegExp('(?ii:)')").0, "SyntaxError");
    assert_eq!(thrown("new RegExp('(?i-i:)')").0, "SyntaxError");
    assert_eq!(thrown("new RegExp('(?-:a)')").0, "SyntaxError");
    assert_eq!(text("String(/(?-ims:a)/.test('a'))"), "true");
}

#[test]
fn word_characters_fold_long_s_and_kelvin_under_iu() {
    assert_eq!(text("String(/\\w/iu.test('\\u017f'))"), "true");
    assert_eq!(text("String(/\\W/iu.test('\\u212a'))"), "false");
    assert_eq!(text("String(/\\bs\\b/iu.test('\\u017f'))"), "true");
}

#[test]
fn group_repeats_use_no_native_stack() {
    assert_eq!(text("String(/^(?:ab)+$/.test('ab'.repeat(100)))"), "true");
    assert_eq!(text("String(/^(?:ab)+$/.test('ab'.repeat(20000)))"), "true");
    assert_eq!(text("String(/^(?:ab)+ab$/.test('abab'))"), "true");
    assert_eq!(text("String(/^(?:ab)+?c$/.test('ababc'))"), "true");
    assert_eq!(text("String(/^(?:ab)+$/i.test('ABab'))"), "true");
    assert_eq!(text("String(/^(?:a💡)+$/u.test('a💡a💡'))"), "true");
    assert_eq!(text("String(/(?<=(?:ab)+)c/.test('ababc'))"), "true");
    assert_eq!(
        text("String(/^(?:(?:ab)|(?:cd))+$/.test('ab'.repeat(20000)))"),
        "true"
    );
}

#[test]
fn regexp_constructor_reads_regexp_like_objects_and_braced_quantifiers() {
    assert_eq!(
        text(
            "var o = { [Symbol.match]: true, source: 'a+', flags: 'g' }; var r = new RegExp(o); String(r.source + '|' + r.flags)"
        ),
        "a+|g"
    );
    assert_eq!(text("String(/x{/.test('x{'))"), "true");
    assert_eq!(thrown("new RegExp('x{1}{1,}')").0, "SyntaxError");
}

#[test]
fn lookbehind_bodies_match_right_to_left() {
    assert_eq!(
        text("String(/(?<=(\\d+)(\\d+))$/.exec('1053').slice(1))"),
        "1,053"
    );
    assert_eq!(text("String(/(?<=(a+))b/.exec('aab').slice(1))"), "aa");
    assert_eq!(text("String(/(?<!a)b/.test('ab'))"), "false");
    assert_eq!(text("String(/(?<=a(?=b)b)/.test('ab'))"), "true");
}

#[test]
fn named_groups_take_identifier_characters_and_escapes() {
    assert_eq!(text("String(/(?<π>a)/u.exec('bab').groups.π)"), "a");
    assert_eq!(text("String(/(?<\\u{03C0}>a)/u.exec('bab').groups.π)"), "a");
    assert_eq!(text("String(/(?<𝑓𝑜𝑥>fox)/.exec('fox').groups.𝑓𝑜𝑥)"), "fox");
    assert_eq!(text("String(/(?<a\\uD801\\uDCA4>.)/u.test('a'))"), "true");
    assert_eq!(thrown("new RegExp('(?<1a>x)')").0, "SyntaxError");
}

#[test]
fn string_regexp_protocol_ignores_symbol_methods_of_primitive_patterns() {
    // The symbol methods are looked up only on an object pattern (ECMA-262 22.1.3), so these
    // run the built-in string algorithms.
    assert_eq!(
        text(
            "String.prototype[Symbol.match] = function() { return 'custom'; }; 'abc'.match('b').index"
        ),
        "1"
    );
    assert_eq!(
        text("Number.prototype[Symbol.search] = function() { return -9; }; 'a2c'.search(2)"),
        "1"
    );
    assert_eq!(
        text(
            "String.prototype[Symbol.replace] = function() { return 'custom'; }; 'abc'.replace('b', 'r')"
        ),
        "arc"
    );
    assert_eq!(
        text(
            "Boolean.prototype[Symbol.split] = function() { return 'custom'; }; 'atrueb'.split(true, 2).join()"
        ),
        "a,b"
    );
    assert_eq!(
        text(
            "String.prototype[Symbol.matchAll] = function() { return 'custom'; }; [...'abcb'.matchAll('b')].length"
        ),
        "2"
    );
    // An object pattern still dispatches through its symbol method.
    assert_eq!(
        text("'abc'.search({ [Symbol.search](input) { return input.length; } })"),
        "3"
    );
}

#[test]
fn regexp_escape_follows_the_syntax_and_whitespace_rules() {
    assert_eq!(text("RegExp.escape('.a1 \\t-_')"), "\\.a1\\x20\\t\\x2d_");
    assert_eq!(text("RegExp.escape('1a')"), "\\x31a");
    assert_eq!(text("RegExp.escape('\\u2028\\ud800')"), "\\u2028\\ud800");
    assert_eq!(text("RegExp.escape('')"), "");
    assert_eq!(thrown("RegExp.escape(1)").0, "TypeError");
}

#[test]
fn regexp_escape_handles_long_inputs_without_per_character_temporary_strings() {
    assert_eq!(text("RegExp.escape('-'.repeat(4096)).length"), "16384");
    assert_eq!(text("RegExp.escape('a'.repeat(10000)).length"), "10003");
    assert_eq!(
        text("RegExp.escape('😀') === '😀' && RegExp.escape('a😀').length === 6"),
        "true"
    );
}

#[test]
fn long_appends_keep_the_heap_proportional_to_the_string() {
    assert_eq!(
        text(
            "let r = ''; for (let i = 0; i < 1200000; i++) { r += 'a'; } String(r.length === 1200000 && r.charAt(1199999) === 'a')"
        ),
        "true"
    );
}

#[test]
fn bigint_primitive_completion_preserves_type_and_decimal_value() {
    let mut runtime = runtime();
    assert_eq!(runtime.eval("12n"), Ok(Completion::BigInt("12".into())));
    assert_eq!(
        runtime.eval("-123456789012345678901234567890n"),
        Ok(Completion::BigInt("-123456789012345678901234567890".into()))
    );
    assert_eq!(runtime.eval("0n").expect("zero BigInt").to_js_string(), "0");
}

#[test]
fn finalization_registry_unregister_compacts_interleaved_tokens() {
    let mut runtime = runtime();
    assert_eq!(
        runtime
            .eval("var a = {}, b = {}, f = new FinalizationRegistry(function () {}); f.register({}, 1, a); f.register({}, 2, b); f.register({}, 3, a); [f.unregister(a), f.unregister(a), f.unregister(b), f.unregister(b)].join(',')")
            .expect("unregister with interleaved tokens"),
        Completion::String("true,false,true,false".into())
    );
}

#[test]
fn transparent_proxy_chains_keep_inner_get_invariants_and_revocation() {
    assert_eq!(
        text(
            "var log = []; var inner = new Proxy({ x: 21 }, { get(target, key, receiver) { log.push(key); return Reflect.get(target, key, receiver); } }); var p = inner; for (let i = 0; i < 64; i++) p = new Proxy(p, {}); [p.x, log.join('|')].join(',')"
        ),
        "21,x"
    );
    assert_eq!(
        text(
            "var target = {}; Object.defineProperty(target, 'x', { value: 5, configurable: false, writable: false }); var p = new Proxy(target, { get() { return 6; } }); for (let i = 0; i < 64; i++) p = new Proxy(p, {}); try { p.x; 'no' } catch (e) { e.name }"
        ),
        "TypeError"
    );
    assert_eq!(
        text(
            "var rev = Proxy.revocable(function () { return 2; }, {}); var p = rev.proxy; for (let i = 0; i < 64; i++) p = new Proxy(p, {}); rev.revoke(); try { p(); 'no' } catch (e) { e.name }"
        ),
        "TypeError"
    );
}

#[test]
fn new_through_deep_transparent_proxies_resolves_prototype_without_recursion() {
    assert_eq!(
        text(
            "function C(x) { this.x = x; this.ownTarget = new.target; } var p = C; for (let i = 0; i < 512; i++) p = new Proxy(p, {}); var o = new p(19); [o.x, o.ownTarget === p, o instanceof C].join(',')"
        ),
        "19,true,true"
    );
}

#[test]
fn deep_transparent_proxy_calls_and_constructs_keep_traps_and_new_target() {
    assert_eq!(
        text(
            "var f = function (x) { return x + 1; }; for (let i = 0; i < 512; i++) f = new Proxy(f, {}); f(41)"
        ),
        "42"
    );
    assert_eq!(
        text(
            "function C(x) { this.x = x; } var p = C; for (let i = 0; i < 512; i++) p = new Proxy(p, {}); Reflect.construct(p, [7], C).x"
        ),
        "7"
    );
    assert_eq!(
        text(
            "var inner = new Proxy(function () {}, { apply(target, thisArg, args) { return thisArg.k + args[0]; } }); var outer = inner; for (let i = 0; i < 64; i++) outer = new Proxy(outer, {}); Reflect.apply(outer, { k: 5 }, [9])"
        ),
        "14"
    );
}

#[test]
fn repeated_anonymous_closures_keep_name_semantics() {
    assert_eq!(
        text(
            "function factory() { return () => 1; } var callbacks = []; for (let i = 0; i < 64; i++) callbacks.push(factory()); [callbacks[0].name, callbacks[63].name, callbacks[63](), Object.getOwnPropertyDescriptor(callbacks[0], 'name').writable].join(',')"
        ),
        ",,1,false"
    );
    assert_eq!(text("var named = () => 1; named.name"), "named");
}

#[test]
fn deeply_bound_constructors_preserve_new_target_and_argument_order() {
    assert_eq!(
        text(
            "function C(...xs) { this.first = xs[0]; this.last = xs[xs.length - 1]; this.count = xs.length; this.original = new.target === C; } var B = C; for (let i = 0; i < 128; i++) B = B.bind(null, i); var o = new B(999); [o.first, o.last, o.count, o.original].join(',')"
        ),
        "0,999,129,true"
    );
    assert_eq!(
        text(
            "function C(...xs) { this.first = xs[0]; this.last = xs[xs.length - 1]; this.count = xs.length; } function Other() {} var B = C.bind(null, 1).bind(null, 2); var o = Reflect.construct(B, [3], Other); [o instanceof Other, o.first, o.last, o.count].join(',')"
        ),
        "true,1,3,3"
    );
}

#[test]
fn deeply_bound_calls_preserve_this_and_argument_order() {
    assert_eq!(
        text(
            "function f(...a) { return [this.id, a.length, a[0], a[127], a[128]].join(','); } var b = f; for (let i = 0; i < 128; i++) b = b.bind({ id: i }, i); b(999)"
        ),
        "0,129,0,127,999"
    );
    assert_eq!(
        text(
            "var p = new Proxy(function () {}, { apply(target, thisArg, args) { return [thisArg.id, args[0], args[1], args[2]].join(','); } }); var b = p.bind({ id: 7 }, 1).bind({ id: 8 }, 2); b(3)"
        ),
        "7,1,2,3"
    );
    assert_eq!(
        text(
            "var seen = 0; var target = function () {}; var p = new Proxy(target, { getPrototypeOf() { seen++; return Function.prototype; } }); var b = p.bind(null); [seen, Object.getPrototypeOf(b) === Function.prototype].join(',')"
        ),
        "1,true"
    );
}

#[test]
fn native_bound_and_proxy_call_windows_accept_more_than_eight_arguments() {
    assert_eq!(text("Math.max(1, 2, 3, 4, 5, 6, 7, 8, 9)"), "9");
    assert_eq!(text("new Array(1, 2, 3, 4, 5, 6, 7, 8, 9).length"), "9");
    assert_eq!(
        text(
            "function C(...xs) { this.count = xs.length; this.first = xs[0]; this.last = xs[xs.length - 1]; } var Bound = C.bind(null, 1, 2); var instance = new Bound(3, 4, 5, 6, 7, 8, 9, 10, 11); [instance.count, instance.first, instance.last].join(',')"
        ),
        "11,1,11"
    );
    assert_eq!(
        text(
            "var P = new Proxy(function () {}, { construct(target, args) { return { count: args.length, last: args[args.length - 1] }; } }); var p = new P(1, 2, 3, 4, 5, 6, 7, 8, 9); [p.count, p.last].join(',')"
        ),
        "9,9"
    );
}

#[test]
fn for_in_of_closures_capture_fresh_per_iteration_bindings() {
    assert_eq!(
        text(
            "var f = []; for (let x of [1, 2, 3]) { f.push(() => x); if (x === 2) continue; } [f[0](), f[1](), f[2]()].join(',')"
        ),
        "1,2,3"
    );
    assert_eq!(
        text(
            "var f = []; for (const k in { a: 1, b: 1, c: 1 }) f.push(() => k); [f[0](), f[1](), f[2]()].join(',')"
        ),
        "a,b,c"
    );
    assert_eq!(
        text(
            "var f = []; for (const [x] of [[1], [2], [3]]) f.push(() => x); [f[0](), f[1](), f[2]()].join(',')"
        ),
        "1,2,3"
    );
    assert_eq!(
        text(
            "var result; try { for (let [a = b, b] of [[1, 2], [undefined, 3]]) {} } catch (e) { result = e.name; } result"
        ),
        "ReferenceError"
    );
}

#[test]
fn rest_parameters_from_nested_calls_preserve_arguments_and_captures() {
    assert_eq!(
        text(
            "function make(seed) { let captured = seed; return (...xs) => () => captured + xs[0] + xs[xs.length - 1]; } const get = make(5)(1, 2, 3, 4); get()"
        ),
        "10"
    );
    assert_eq!(
        text(
            "function use(first, ...rest) { return [first, rest.length, rest[0], rest[2], arguments.length, arguments[3]].join(','); } use(7, 8, 9, 10)"
        ),
        "7,3,8,10,4,10"
    );
}

#[test]
fn recursive_calls_and_nested_lexical_frames_preserve_results() {
    assert_eq!(
        text(
            "function fib(n) { return n < 2 ? n : fib(n - 1) + fib(n - 2); } function outer(seed) { let captured = seed; function inner(n) { if (n === 0) return captured; return inner(n - 1) + 1; } return inner; } const f = outer(4); [fib(12), f(8), f(0)].join(',')"
        ),
        "144,12,4"
    );
    assert_eq!(
        text(
            "function even(n) { return n === 0 ? true : odd(n - 1); } function odd(n) { return n === 0 ? false : even(n - 1); } [even(10), odd(9)].join(',')"
        ),
        "true,true"
    );
}

#[test]
fn spread_calls_and_constructor_windows_keep_order_and_holes() {
    let mut runtime = runtime();
    assert_eq!(
        runtime.eval("function f(...xs) { return xs.join(','); } f(...[1, , 3])"),
        Ok(Completion::String("1,,3".into()))
    );
    assert_eq!(
        runtime.eval("function P(a, b) { this.n = a + b; } new P(...[4, 5]).n"),
        Ok(Completion::Number(9.0))
    );
    assert_eq!(
        runtime.eval("class A { constructor(a, b) { this.n = a + b; } } class B extends A { constructor(...a) { super(...a); } } new B(3, 7).n"),
        Ok(Completion::Number(10.0))
    );
}

#[test]
fn labeled_for_in_and_for_of_loops_take_continue() {
    assert_eq!(
        text(
            "var log = [];\
             L: for (const x of [1, 2]) { log.push(x); continue L; }\
             M: for (const k in { a: 1, b: 2 }) { log.push(k); continue M; }\
             log.join()"
        ),
        "1,2,a,b"
    );
}

#[test]
fn strict_assignment_resolves_an_undeclared_global_before_its_value() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let completion = runtime
        .eval(
            r#""use strict";
            var seen;
            try { undeclared = (globalThis.undeclared = 5); seen = "no throw"; }
            catch (error) { seen = error.constructor.name + ":" + globalThis.undeclared; }
            var declared = 1;
            declared = (function () { return 2; })();
            seen + ":" + declared;"#,
        )
        .expect("script runs");
    assert_eq!(completion.to_js_string(), "ReferenceError:5:2");
}

#[test]
fn accessors_are_never_generators_and_a_line_break_ends_a_get_field() {
    for source in [
        "class A { get *a() {} }",
        "class A { static set async a(v) {} }",
        "({ get *a() {} })",
        "({ set async a(v) {} })",
    ] {
        match runtime().eval(source) {
            Err(EvalError::Source(error)) => {
                assert_eq!(error.kind, SourceErrorKind::Syntax, "{source}")
            }
            other => panic!("{source}\n=> expected a syntax error, got {other:?}"),
        }
    }
    assert_eq!(
        text(
            "class A { get\n *a() {} static set\n *b() {} }
             [Object.getOwnPropertyNames(new A()), Object.keys(A),
              typeof A.prototype.a, typeof A.prototype.b].join('|')"
        ),
        "get|set|function|function"
    );
}

#[test]
fn destructuring_converts_keys_and_resolves_with_names_before_reading() {
    assert_eq!(
        text(
            r#"var log = [];
            var key = { toString() { log.push("key"); return "p"; } };
            var source = { get p() { log.push("get"); } };
            var target = { set q(v) { log.push("set"); } };
            ({ [key]: (log.push("target"), target).q } = source);
            var env = new Proxy({}, { has(t, name) { log.push("has:" + String(name)); return false; } });
            var bound;
            with (env) { var { [key]: bound = 1 } = source; }
            log.join()"#
        ),
        "key,target,get,set,has:source,has:key,key,has:bound,get"
    );
}

#[test]
fn with_writes_recheck_the_object_without_unscopables() {
    assert_eq!(
        text(
            r#"var log = [];
            var proxy = new Proxy({ p: 0 }, {
                has(t, k) { log.push("has:" + String(k)); return Reflect.has(t, k); },
                get(t, k, r) { log.push("get:" + String(k)); return Reflect.get(t, k, r); },
            });
            with (proxy) { p = 1; }
            log.join()"#
        ),
        "has:p,get:Symbol(Symbol.unscopables),has:p"
    );
}

#[test]
fn slice_truncates_relative_positions_before_counting_from_the_end() {
    assert_eq!(
        text(
            "[[1, 2, 3].slice(0, -0.9).length, [1, 2, 3].slice(-0.9).length,
              'abc'.slice(0, -0.5), 'abc'.slice(-1.5)].join()"
        ),
        "0,3,,c"
    );
}

#[test]
fn eval_and_function_keep_lone_surrogates_in_literals() {
    assert_eq!(
        text(
            r#"var lone = String.fromCharCode(0xD800);
            [eval("/" + lone + "/").source === lone, eval("'" + lone + "'") === lone,
             eval("`" + lone + "`") === lone, eval("String.raw`" + lone + "`") === lone,
             Function("return '" + lone + "'")() === lone,
             eval("'" + lone + "�'").charCodeAt(1)].join()"#
        ),
        "true,true,true,true,true,65533"
    );
}
