//! `%AsyncIteratorPrototype%[Symbol.asyncDispose]` calls `return()` and settles once its result
//! does (ECMA-262 27.1.3.1).

use acro_ecma::{Limits, Runtime};

#[test]
fn async_dispose_awaits_return_and_rejects_on_abrupt_steps() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .eval(
            "var log = [];
             const proto = Object.getPrototypeOf(Object.getPrototypeOf((async function* () {}).prototype));
             const iter = Object.create(proto);
             iter.return = function () { log.push('return:' + arguments.length); return Promise.resolve(5); };
             iter[Symbol.asyncDispose]().then(v => log.push('done:' + v));
             proto[Symbol.asyncDispose].call({}).then(v => log.push('none:' + v));
             proto[Symbol.asyncDispose].call({ return: 1 }).catch(e => log.push(e.name));
             proto[Symbol.asyncDispose].call({ get return() { throw 'boom'; } }).catch(e => log.push(e));
             log.push(proto[Symbol.asyncDispose].name, proto[Symbol.asyncDispose].length);",
        )
        .expect("script runs");
    let log = runtime.eval("log.join()").expect("log").to_js_string();
    assert_eq!(
        log,
        "return:0,[Symbol.asyncDispose],0,none:undefined,TypeError,boom,done:undefined"
    );
}
