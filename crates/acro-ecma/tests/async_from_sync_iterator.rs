//! %AsyncFromSyncIteratorPrototype%: arguments are forwarded only when present, and a rejected
//! value closes the sync iterator for `next` and `throw` (ECMA-262 27.1.6).

use acro_ecma::{Limits, Runtime};

#[test]
fn for_await_over_a_sync_iterator_closes_it_when_a_value_rejects() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .eval(
            "var log = [];
             const iterable = {
               [Symbol.iterator]() {
                 let n = 0;
                 return {
                   next() {
                     log.push('next:' + arguments.length);
                     return n++ ? { value: Promise.reject('no'), done: false } : { value: 1, done: false };
                   },
                   return() { log.push('return:' + arguments.length); return {}; },
                 };
               },
             };
             (async () => {
               try { for await (const v of iterable) log.push('v:' + v); }
               catch (e) { log.push('caught:' + e); }
             })();",
        )
        .expect("script runs");
    let log = runtime.eval("log.join()").expect("log").to_js_string();
    assert_eq!(log, "next:0,v:1,next:0,return:0,caught:no");
}
