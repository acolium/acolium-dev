//! Closures of the same function borrow their `length` and `name` from one another until one of
//! them changes. Nothing a script can observe may show it.

use acro_ecma::{Limits, Runtime};

/// The result of `script` as a string, with `collect()` as a forced collection between
/// statements: the script is split there.
fn run(script: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let mut last = String::new();
    for part in script.split("collect();") {
        last = runtime.eval(part).expect("no exception").to_js_string();
        runtime.collect_garbage();
    }
    last
}

const MAKE: &str = "function make() { return function named(a, b) {}; }
    var first = make(), second = make(), third = make();
    var show = () => [first, second, third].map((f) => f && f.name + f.length).join();";

#[test]
fn a_changed_property_stays_with_its_function() {
    let changes = [
        ("", "named2,named2,named2"),
        (
            "Object.defineProperty(second, 'name', { value: 'other' });",
            "named2,other2,named2",
        ),
        (
            "Object.defineProperty(second, 'length', { value: 7 });",
            "named2,named7,named2",
        ),
        (
            "Object.defineProperty(second, 'name', { writable: true }); second.name = 'x';",
            "named2,x2,named2",
        ),
        ("delete second.name;", "named2,2,named2"),
        (
            "delete second.length; second.length = 1; delete second.name;",
            "named2,0,named2",
        ),
        ("second.extra = 1; second.more = 2;", "named2,named2,named2"),
        ("Object.freeze(second);", "named2,named2,named2"),
        ("second.prototype.x = 1;", "named2,named2,named2"),
        ("first = null;", ",named2,named2"),
    ];
    for (change, expected) in changes {
        assert_eq!(run(&format!("{MAKE}{change} show()")), expected, "{change}");
        assert_eq!(
            run(&format!(
                "{MAKE} collect(); {change} collect(); var fourth = make(); show()"
            )),
            expected,
            "{change} with collections"
        );
    }
}

#[test]
fn a_function_made_after_its_siblings_died_has_its_properties() {
    let script = format!(
        "{MAKE} first = second = third = null; collect(); collect();
         first = make(); collect(); second = make();
         [first.name, first.length, second.name, second.length].join()"
    );
    assert_eq!(run(&script), "named,2,named,2");
}

#[test]
fn many_functions_of_many_codes_keep_their_own_names() {
    let script = "var made = [];
        for (let i = 0; i < 300; i++) {
            made.push(eval(`() => function f${i}(${'abc'.slice(0, i % 4).split('').join()}) {}`));
        }
        var kept = made.map((m) => [m(), m(), m()]);
        kept.forEach((k, i) => { if (i % 3 == 0) k[1].tag = i; if (i % 5 == 0) delete k[2].name; });
        collect(); collect();
        kept.every((k, i) => k[0].name === 'f' + i && k[1].name === 'f' + i && k[0].length === i % 4
            && k[1].tag === (i % 3 ? undefined : i) && k[2].name === (i % 5 ? 'f' + i : '')
            && k[2].length === i % 4)";
    assert_eq!(run(script), "true");
}
