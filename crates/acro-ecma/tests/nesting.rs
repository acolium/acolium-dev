//! Every line of `data/nesting.txt` is a script that nests calls, constructors, data or source
//! text without end. None may overflow the native stack of a thread with 2 MiB, which would end
//! the process, nor go on after its deadline.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use acro_ecma::{Limits, Runtime};

const CASES: &str = include_str!("data/nesting.txt");
const DEADLINE: Duration = Duration::from_secs(1);

#[test]
fn nothing_that_nests_overflows_the_stack() {
    let cases: Vec<&str> = CASES.lines().collect();
    assert!(cases.len() > 300);
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            std::thread::Builder::new()
                .stack_size(2 << 20)
                .spawn_scoped(scope, || {
                    while let Some(source) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
                        // The process ends in an overflow, so the output says which case it was.
                        eprintln!("{source}");
                        let started = Instant::now();
                        let mut runtime = Runtime::new(Limits::default()).unwrap();
                        runtime.set_deadline(Some(started + DEADLINE));
                        // A value and an error are both right, as frames differ in size.
                        let _ = runtime.eval(source);
                        let time = started.elapsed();
                        assert!(time < DEADLINE * 20, "{source}: {time:?}");
                    }
                })
                .unwrap();
        }
    });
}
