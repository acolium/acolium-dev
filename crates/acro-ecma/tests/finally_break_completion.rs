//! A finally block that completes normally keeps the try or catch block's completion value,
//! and one that leaves by `break` or `continue` completes with its own value, undefined when
//! it has none (ECMA-262 14.15.3).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn abrupt_finally_completes_with_its_own_value() {
    evaluates_to(
        "99; do { -99; try { 39 } catch (e) { -1 } finally { 42; break; -2 } } while (false);",
        "42",
    );
    evaluates_to(
        "99; do { -99; try { [].x.x } catch (e) { -1 } finally { break; -3 } } while (false);",
        "undefined",
    );
    evaluates_to(
        "99; do { -99; try { 39 } finally { 42; continue; -3 } } while (false);",
        "42",
    );
    evaluates_to("l: try { 5 } finally { 6; break l; }", "6");
}

#[test]
fn normal_finally_keeps_the_block_value() {
    evaluates_to("try { 1 } finally { 2 }", "1");
    evaluates_to("try { throw 0 } catch (e) { 3 } finally { 4 }", "3");
}

/// UpdateEmpty(C, undefined): a catch block without a value completes the try statement with
/// undefined, not with the value the try block reached before it threw.
#[test]
fn an_empty_catch_drops_the_try_blocks_value() {
    evaluates_to("1; try { 2; throw 'x'; } catch (e) {}", "undefined");
    evaluates_to("1; try { 2; throw 'x'; } catch {}", "undefined");
    evaluates_to("1; try { 2; throw [3]; } catch ([e]) {}", "undefined");
    evaluates_to("1; try { 2; throw 'x'; } catch (e) { 3 }", "3");
    evaluates_to(
        "1; try { 2; throw 'x'; } catch {} finally { 4 }",
        "undefined",
    );
    evaluates_to("1; try { 2 } catch (e) {}", "2");
}
