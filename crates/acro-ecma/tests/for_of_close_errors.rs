//! ECMA-262 14.7.5.7: a jump out of a `for`-`of` loop closes the iterator, and an error of that
//! close is the result of the loop. A `try` inside the loop does not catch it.

use acro_ecma::{Completion, Limits, Runtime};

/// `it(name)` is an iterator over 1, 2, 3 whose `return` logs the name and throws it.
const PRELUDE: &str = r"
    const log = [];
    const it = (name, quiet) => { let i = 0; return {
        [Symbol.iterator]() { return this; },
        [Symbol.asyncIterator]() { return this; },
        next() { return { value: ++i, done: i > 3 }; },
        return() { log.push(name); if (quiet) return {}; throw name; },
    }; };
    const run = f => { log.length = 0; let r; try { r = 'gives ' + f(); } catch (e) { r = 'throws ' + e; } return r + ' [' + log + ']'; };
    const drain = g => { let r = g.next(); for (let n = 0; !r.done && n < 9; n++) r = g.next(); return r.value; };
";

fn eval(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    match runtime.eval(&format!("{PRELUDE}{source}")) {
        Ok(Completion::String(text)) => text.to_string(),
        other => panic!("{source}\n=> {other:?}"),
    }
}

#[test]
fn a_try_inside_the_loop_does_not_catch_the_error_of_its_close() {
    for (body, expected) in [
        (
            "for (const x of it('a')) { try { return x; } catch {} } return 'end';",
            "throws a [a]",
        ),
        (
            "for (const x of it('a')) { try { break; } catch (e) {} } return 'end';",
            "throws a [a]",
        ),
        (
            "l: { for (const x of it('a')) { try { break l; } catch {} } } return 'end';",
            "throws a [a]",
        ),
        (
            "l: for (const i of [1, 2]) for (const x of it('a')) { try { continue l; } catch {} } return 'end';",
            "throws a [a]",
        ),
        (
            "for (const x of it('a')) { try { return x; } catch { return 'caught'; } }",
            "throws a [a]",
        ),
        (
            "for (const x of it('a')) { try { try { return x; } catch {} } catch {} } return 'end';",
            "throws a [a]",
        ),
        (
            "for (const x of it('a')) { try { return x; } catch {} finally { log.push('f'); } } return 'end';",
            "throws a [f,a]",
        ),
        (
            "for (const x of it('a')) { try { return x; } finally { try { log.push('f'); } catch {} } }",
            "throws a [f,a]",
        ),
        (
            "for (const x of it('a')) { try { throw 1; } catch { try { return x; } catch {} } } return 'end';",
            "throws a [a]",
        ),
        (
            "for (const x of it('a')) { try { for (const y of [1]) { return y; } } catch {} } return 'end';",
            "throws a [a]",
        ),
        (
            "for (const x of it('a')) { try { using y = null; return 1; } catch {} } return 'end';",
            "throws a [a]",
        ),
        (
            "for (const [x] of [it('a')]) { try { return x; } catch {} } return 'end';",
            "throws a [a]",
        ),
        // A loop around both catches it.
        (
            "try { for (const x of it('a')) { try { return x; } catch {} } } catch (e) { return 'caught ' + e; }",
            "gives caught a [a]",
        ),
    ] {
        for call in [
            format!("(() => {{ {body} }})()"),
            format!("drain((function* () {{ {body} }})())"),
        ] {
            assert_eq!(eval(&format!("run(() => {call})")), expected, "{call}");
        }
    }
}

#[test]
fn errors_of_inner_loops_are_caught_between_the_loops() {
    for (body, expected) in [
        // The inner loop ends with its own error, inside the `try`, so that the outer one goes on.
        (
            "l: for (const x of it('a')) { try { for (const y of it('b')) break l; } catch {} } return 'end';",
            "gives end [b,b,b]",
        ),
        (
            "for (const x of it('a', true)) { try { for (const y of it('b')) return y; } catch (e) { return 'caught ' + e; } }",
            "gives caught b [b,a]",
        ),
        // Both loops are left, and only the outer close fails.
        (
            "l: for (const x of it('a')) { try { for (const y of it('b', true)) break l; } catch {} } return 'end';",
            "throws a [b,a]",
        ),
        (
            "for (const x of it('a')) { try { for (const y of it('b', true)) { try { return y; } catch {} } } catch {} } return 'end';",
            "throws a [b,a]",
        ),
        (
            "for (const x of it('a', true)) for (const y of it('b')) { try { return y; } catch {} } return 'end';",
            "throws b [b,a]",
        ),
    ] {
        assert_eq!(
            eval(&format!("run(() => {{ {body} }})")),
            expected,
            "{body}"
        );
    }
}

#[test]
fn a_generator_that_is_ended_at_a_yield_leaves_its_loops() {
    for (body, expected) in [
        (
            "for (const x of it('a')) { try { yield x; } catch {} }",
            "throws a [a]",
        ),
        (
            "for (const x of it('a')) { try { const [y = yield x] = []; } catch {} }",
            "throws a [a]",
        ),
        ("for (const x of it('a')) yield x;", "throws a [a]"),
    ] {
        let source = format!(
            "run(() => {{ const g = (function* () {{ {body} }})(); const first = g.next(); return first.done ? first.value : g.return('r').value; }})"
        );
        assert_eq!(eval(&source), expected, "{body}");
    }
}

#[test]
fn async_closes_leave_the_loop_too() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let source = r"
        const out = [];
        const show = (n, p) => p.then(v => out.push(n + ' gives ' + v), e => out.push(n + ' throws ' + e));
        show(1, (async () => { for await (const x of it('a')) { try { return x; } catch {} } return 'end'; })());
        show(2, (async () => { for await (const x of it('b')) { try { break; } catch {} } return 'end'; })());
        show(3, (async () => { l: for await (const x of it('c')) { try { for (const y of [1]) break l; } catch {} } return 'end'; })());
        const g = (async function* () { for await (const x of it('d')) { try { yield x; } catch {} } })();
        show(4, g.next().then(() => g.return('r')));
        0;
    ";
    runtime.eval(&format!("{PRELUDE}{source}")).expect("source");
    assert_eq!(
        runtime.eval("out.sort().join()"),
        Ok(Completion::String(
            "1 throws a,2 throws b,3 throws c,4 throws d".into()
        ))
    );
}
