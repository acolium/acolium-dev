//! Functions with more distinct literals than a 16-bit constant index reaches, and array
//! literals with more elements than registers.
use acro_ecma::{Completion, Limits, Runtime};

fn run(source: &str) -> Completion {
    let mut runtime = Runtime::new(Limits {
        source_bytes: 8 * 1024 * 1024,
        heap_bytes: 64 * 1024 * 1024,
        ..Limits::default()
    })
    .expect("runtime starts");
    runtime.eval(source).expect("evaluates")
}

#[test]
fn more_than_65536_string_literals_load_their_own_values() {
    let mut source = String::from("var values = [");
    for index in 0..70_000 {
        source.push_str(&format!("'s{index}',"));
    }
    source.push_str("];");
    source.push_str("values.length === 70000 && values[0] === 's0' && values[65535] === 's65535' && values[65536] === 's65536' && values[69999] === 's69999' && 's69999' === values[69999]");
    assert_eq!(run(&source), Completion::Bool(true));
}

#[test]
fn more_than_65536_number_literals_load_their_own_values() {
    let mut source = String::from("var sum = 0;");
    for index in 0..70_000 {
        source.push_str(&format!("sum += {index}.5;"));
    }
    source.push_str("sum === 70000 * 69999 / 2 + 35000");
    assert_eq!(run(&source), Completion::Bool(true));
}

#[test]
fn long_array_literals_keep_holes_and_order() {
    let mut source = String::from("var array = [");
    for index in 0..5_000 {
        if index % 7 == 0 {
            source.push(',');
        } else {
            source.push_str(&format!("{index},"));
        }
    }
    source.push_str("];");
    source.push_str("array.length === 5000 && !(0 in array) && !(4998 in array) && array[1] === 1 && array[4999] === 4999 && Object.keys(array).length === 5000 - 715");
    assert_eq!(run(&source), Completion::Bool(true));
}
