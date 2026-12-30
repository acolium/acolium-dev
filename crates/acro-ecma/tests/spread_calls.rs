//! Calls whose arguments are not in registers of the caller: they use no more of the stack the
//! more of them there are, and leave all registers of the callers in place.

use acro_ecma::{Completion, Limits, Runtime};

/// Runs `body` 20,000 times with room for 5,000 values on the stack.
fn repeat(setup: &str, body: &str) -> Completion {
    let limits = Limits {
        stack_values: 5_000,
        ..Limits::default()
    };
    let mut runtime = Runtime::new(limits).expect("runtime starts");
    let source = format!(
        "(() => {{ {setup}; let sum = 0; for (let i = 0; i < 20000; i++) {{ {body} }} return sum; }})()"
    );
    runtime
        .eval(&source)
        .unwrap_or_else(|error| panic!("{body}: {error}"))
}

#[test]
fn spread_arguments_do_not_pile_up() {
    let list = "const list = [1, 2, 3]";
    for (setup, body) in [
        ("const f = (a, b, c) => a + b + c", "sum += f(...list);"),
        (
            "function f() { return arguments.length * 2; }",
            "sum += f(...list);",
        ),
        (
            "const o = { f(...all) { return all[2] * 2; } }",
            "sum += o.f(...list);",
        ),
        (
            "class A { constructor(a, b, c) { this.v = a + b + c; } }",
            "sum += new A(...list).v;",
        ),
        (
            "class A { constructor(a, b, c) { this.v = a + b + c; } } class B extends A { constructor(...all) { super(...all); } }",
            "sum += new B(...list).v;",
        ),
        (
            "class A { constructor(a, b, c) { this.v = a + b + c; } } class B extends A {}",
            "sum += new B(...list).v;",
        ),
        ("const f = Math.max", "sum += f(...list) * 2;"),
        (
            "function* f(a, b, c) { yield a + b + c; }",
            "for (const x of f(...list)) sum += x;",
        ),
        ("const code = ['6']", "sum += eval(...code);"),
        (
            "const f = (a, b, c) => { if (a) throw a + b + c; }",
            "try { f(...list); } catch (error) { sum += error; }",
        ),
        (
            "const f = (n, ...rest) => n ? f(n - 1, ...rest) : rest.length * 2",
            "sum += f(5, ...list);",
        ),
    ] {
        assert_eq!(
            repeat(&format!("{list}; {setup}"), body),
            Completion::Number(120_000.0),
            "{setup}; {body}"
        );
    }
}

/// `f` calls a function with few registers, which makes such a call, and then needs its own many
/// registers.
#[test]
fn callers_with_more_registers_keep_them() {
    let many = (0..60)
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    for (setup, call) in [
        (
            "const o = { get v() { return 1; } }; const g = () => o.v;",
            "g()",
        ),
        (
            "const o = { set v(x) {} }; const g = () => { o.v = 1; return 1; };",
            "g()",
        ),
        (
            "const list = [1]; const h = (x) => x; const g = () => h(...list);",
            "g()",
        ),
        (
            "const list = [1]; const g = () => Math.max(...list);",
            "g()",
        ),
        (
            "const list = [1]; const h = function (x) { this.v = x; }; const g = () => new h(...list).v;",
            "g()",
        ),
        ("const g = () => [1].map((x) => x)[0];", "g()"),
        (
            "const h = function* () { yield 1; }; const g = () => h().next().value;",
            "g()",
        ),
        (
            "const list = [1]; const h = (x) => { throw x; }; const g = () => h(...list);",
            "(() => { try { g(); } catch (e) { return e; } })()",
        ),
    ] {
        let source = format!(
            "(() => {{ {setup} const count = (...all) => all.length;
            const f = (k) => {{ const a = {call}; return a + count({many}, k); }};
            let sum = 0; for (let i = 0; i < 20; i++) sum += f(i); return sum; }})()"
        );
        let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
        let result = runtime.eval(&source);
        assert_eq!(result, Ok(Completion::Number(20.0 * 62.0)), "{setup}");
    }
}
