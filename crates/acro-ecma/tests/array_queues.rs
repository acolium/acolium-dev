//! Long arrays as queues: `shift` moves the start of the elements in place of the elements.

use acro_ecma::{Completion, Limits, Runtime};

fn eval(source: &str, heap_bytes: usize) -> String {
    let limits = Limits {
        heap_bytes,
        ..Limits::default()
    };
    let mut runtime = Runtime::new(limits).unwrap();
    match runtime.eval(source) {
        Ok(Completion::String(text)) => text,
        other => format!("{other:?}"),
    }
}

/// Every queue holds consecutive numbers, whatever is done to it. Objects in between make the
/// collector move the arrays.
const MIXED: &str = "
    let seed = 7; const random = n => (seed = seed * 16807 % 2147483647) % n;
    const queues = Array.from({ length: 11 }, (_, i) => ({
        first: 0, next: i * 150, items: Array.from({ length: i * 150 }, (_, k) => ({ k })) }));
    const check = q => {
        if (q.items.length !== q.next - q.first) throw new Error('length');
        for (let i = 0; i < q.items.length; i++)
            if (q.items[i].k !== q.first + i) throw new Error('element ' + i);
    };
    const garbage = [];
    for (let round = 0; round < 3000; round++) {
        const q = queues[random(queues.length)];
        const count = random(40);
        switch (random(9)) {
            case 0: case 1: case 2:
                for (let i = 0; i < count && q.items.length; i++)
                    if (q.items.shift().k !== q.first++) throw new Error('shift');
                break;
            case 3: case 4: case 5:
                for (let i = 0; i < count; i++) q.items.push({ k: q.next++ });
                break;
            case 6: for (let i = 0; i < count; i++) { q.items.push({ k: q.next++ });
                if (q.items.shift().k !== q.first++) throw new Error('turn'); }
                break;
            case 7: if (q.first > 0) q.items.unshift({ k: --q.first });
                if (q.items.length) { q.items.pop(); q.next--; }
                break;
            case 8: {
                const cut = Math.min(count, q.items.length);
                q.items.splice(0, cut); q.first += cut;
                q.items = random(2) ? q.items.slice() : q.items.concat();
                garbage[round % 50] = new Array(300).fill(round);
            }
        }
        if (round % 10 === 0) queues.forEach(check);
    }
    queues.forEach(check); 'done'";

#[test]
fn queues_keep_their_elements_through_other_changes_and_collections() {
    assert_eq!(eval(MIXED, Limits::default().heap_bytes), "done");
    assert_eq!(eval(MIXED, 6 << 20), "done");
}

#[test]
fn a_queue_uses_the_room_in_front_of_it_again() {
    // Without that, a queue of this size would run out of memory.
    assert_eq!(
        eval(
            "const q = Array.from({ length: 100000 }, (_, i) => i); let sum = 0;
             for (let i = 0; i < 1000000; i++) { const x = q.shift(); sum += x; q.push(x); }
             String(sum) + ' ' + q[0] + ' ' + q.length",
            6 << 20
        ),
        "49999500000 0 100000"
    );
}

#[test]
fn a_long_queue_is_emptied_in_linear_time() {
    assert_eq!(
        eval(
            "const q = []; for (let i = 0; i < 500000; i++) q.push(i);
             let last; while (q.length) last = q.shift(); String(last) + q.shift()",
            Limits::default().heap_bytes
        ),
        "499999undefined"
    );
}
