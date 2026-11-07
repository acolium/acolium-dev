use std::hint::black_box;
use std::time::Instant;

use acro_dom::{Attribute, Document};
use acro_script::{ScriptLimits, ScriptRuntime};

const WARMUP_ITERATIONS: usize = 1_000;
const MEASURED_ITERATIONS: usize = 50_000;

fn main() {
    let mut document = Document::new();
    let page = document
        .create_element("body", vec![Attribute::new("id", "fixture-page")])
        .expect("page fits the bounded document");
    let target = document
        .create_element("button", vec![Attribute::new("id", "fixture-button")])
        .expect("button fits the bounded document");
    document
        .append_child(document.root(), page)
        .expect("page attaches to the document");
    document
        .append_child(page, target)
        .expect("button attaches to the page");

    let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
    runtime.bind_document(document).expect("document binds");
    runtime
        .evaluate(
            "globalThis.lastPointerX = 0; document.getElementById('fixture-page').addEventListener('pointermove', event => { globalThis.lastPointerX = event.clientX; });",
        )
        .expect("fixed page delegate registers");

    for index in 0..WARMUP_ITERATIONS {
        let client_x = if index % 2 == 0 { 12.5 } else { 13.5 };
        black_box(
            runtime
                .dispatch_pointer_move(target, client_x, 10.0, false)
                .expect("warmup event dispatches"),
        );
    }

    let start = Instant::now();
    for index in 0..MEASURED_ITERATIONS {
        let client_x = if index % 2 == 0 { 12.5 } else { 13.5 };
        black_box(
            runtime
                .dispatch_pointer_move(target, black_box(client_x), 10.0, false)
                .expect("measured event dispatches"),
        );
    }
    let elapsed = start.elapsed();
    let nanos_per_event = elapsed.as_nanos() / MEASURED_ITERATIONS as u128;

    println!(
        "pointermove_events={MEASURED_ITERATIONS} elapsed_ns={} ns_per_event={nanos_per_event}",
        elapsed.as_nanos()
    );
}
