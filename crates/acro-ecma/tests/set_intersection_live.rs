//! Set.prototype.intersection visits the receiver's entries live when it is the smaller set: an
//! element that `has` deletes and re-adds is visited again but kept once, and an element `has`
//! appends is visited too.
use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn intersection_visits_receiver_entries_live() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let source = "var seen = [];
         var set = new Set([1, 2, 3]);
         var other = {
           size: 100,
           has(v) {
             if (v === 2 && !seen.includes(v)) { set.delete(v); set.add(v); }
             if (v === 3 && !seen.includes(v)) { set.add(4); }
             seen.push(v);
             return v !== 4;
           },
           keys() { throw new Error('keys'); },
         };
         var result = set.intersection(other);
         [...result].join() + '|' + seen.join()";
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::String("1,2,3|1,2,3,2,4".into())
    );
}
