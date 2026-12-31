//! Compiling a long pattern or source takes time in proportion to its length, and stack in
//! proportion to nothing.
use std::time::{Duration, Instant};

use acro_ecma::{Completion, Limits, Runtime};

fn runtime() -> Runtime {
    Runtime::new(Limits {
        heap_bytes: 256 * 1024 * 1024,
        ..Limits::default()
    })
    .expect("runtime starts")
}

/// Far more than any of these takes when it grows with the length, and far less than when it grows
/// with the square of it.
const LONG: Duration = Duration::from_secs(60);

fn eval(source: &str) -> Completion {
    let start = Instant::now();
    let result = runtime().eval(source);
    assert!(start.elapsed() < LONG, "{source}: {:?}", start.elapsed());
    result.unwrap_or_else(|error| panic!("{source}: {error:?}"))
}

fn holds(source: &str) {
    assert_eq!(eval(source), Completion::Bool(true), "{source}");
}

#[test]
fn a_class_of_very_many_parts_uses_no_stack_for_them() {
    for (class, flags) in [
        (r"'\\q{abc|d}'.repeat(200000)", "v"),
        (r"'a--b' + '--c'.repeat(200000)", "v"),
        (r"'a&&a' + '&&a'.repeat(200000)", "iv"),
        (r"'[a--b]'.repeat(20000)", "v"),
        (r"'a-c\\d'.repeat(200000)", "i"),
    ] {
        holds(&format!(
            "const r = new RegExp('^[' + {class} + ']$', '{flags}');
             r.test('a') === !({class}).includes('q') && !r.test('é') && !r.test('ĉ')"
        ));
    }
    holds(r"/^[[\q{abc|d}x]--x--\q{d}]$/v.test('abc') && !/^[[\q{abc|d}x]--x--\q{d}]$/v.test('d')");
    holds(r"'abcab'.match(/[\q{ab|abc|ab}]/v)[0] === 'abc'");
}

#[test]
fn a_class_of_ranges_in_any_order_has_what_each_of_them_has() {
    holds(
        r"const ranges = [[0x3000, 0x3005], [0x100, 0x110], [0x111, 0x120], [0x105, 0x107],
           [0x2000, 0x2000], [0x61, 0x7a], [0x1f600, 0x1f610], [0xd900, 0xd900]];
         const text = ranges.map(r => r.map(c => '\\u{' + c.toString(16) + '}').join('-')).join('');
         const has = new RegExp('^[' + text + ']$', 'u'), not = new RegExp('^[^' + text + ']$', 'u');
         let same = true;
         for (let c = 0; c < 0x20000; c++) {
           const inside = ranges.some(([low, high]) => c >= low && c <= high);
           const one = String.fromCodePoint(c);
           same &&= has.test(one) === inside && not.test(one) === !inside;
         }
         same",
    );
}

#[test]
fn very_many_group_names_are_compiled_in_time() {
    holds(
        "const names = Array.from({ length: 20000 }, (_, i) => '(?<a' + i + '>x)?').join('');
         new RegExp(names).exec('xx').groups.a1 === 'x'",
    );
    holds(
        r"new RegExp('(?:' + '(?<a>x)|'.repeat(20000) + '(?<a>y))' + '\\k<a>'.repeat(20000))
           .test('y'.repeat(50001))",
    );
    holds(r"new RegExp('\\k'.repeat(200000)).test('k'.repeat(200000))");
    for pattern in [
        "(?<a>x)(?<a>y)",
        "(?<a>(?<a>x))",
        "(?:(?<a>x)|y)(?<a>z)",
        "(?:(?<a>x)|(?<a>y)|(?:z|(?<a>u)(?<a>v)))",
    ] {
        holds(&format!(
            "try {{ new RegExp('{pattern}'); false }} catch (e) {{ e instanceof SyntaxError }}"
        ));
    }
    holds("/(?:(?<a>x)|(?:(?<a>y)|z(?<a>u)))\\k<a>/.exec('zuu').groups.a === 'u'");
}

#[test]
fn very_many_names_in_one_scope_are_compiled_in_time() {
    for part in [
        "'let b' + i + ';'",
        "'function b' + i + '() {}'",
        "'const b' + i + ' = 1; b' + i + ';'",
    ] {
        eval(&format!(
            "new Function('{{' + Array.from({{ length: 20000 }}, (_, i) => {part}).join('') + '}}')"
        ));
    }
    eval(
        "new Function('class A {' + Array.from({ length: 20000 }, (_, i) =>
           '#a' + i + '() { this.#a' + i + ' }').join('') + '}'); 1",
    );
    for block in [
        "let a; let b; let c; let d; let e; let f; let g; let h; let i; let j; let b;",
        "let a; let b; let c; let d; let e; let f; let g; let h; let i; let j; let j;",
        "let a; let b; let c; let d; let e; let f; let g; let h; let i; let j; var a;",
    ] {
        holds(&format!(
            "try {{ new Function('{{ {block} }}'); false }} catch (e) {{ e instanceof SyntaxError }}"
        ));
    }
}

#[test]
fn very_many_exports_are_linked_in_time() {
    let count = 40000;
    let part = |make: &dyn Fn(usize) -> String| (0..count).map(make).collect::<String>();
    let source =
        part(&|i| format!("let b{i} = {i};")) + "export {" + &part(&|i| format!("b{i},")) + "};";
    let start = Instant::now();
    let result = runtime().eval_module(&source, "many");
    assert!(start.elapsed() < LONG, "{:?}", start.elapsed());
    result.expect("the module runs");
}
