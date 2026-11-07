use std::hint::black_box;
use std::time::{Duration, Instant};

use acro_dom::Document;

const SNAPSHOTS_PER_SAMPLE: usize = 100;
const SAMPLE_COUNT: usize = 7;
const MAX_NODE_TEXT_BYTES: usize = 1_000_000;

fn median(mut samples: Vec<Duration>) -> Duration {
    samples.sort_unstable();
    samples[samples.len() / 2]
}

fn document_with_text(payload_bytes: usize) -> Document {
    let mut document = Document::new();
    let mut remaining = payload_bytes;
    while remaining > 0 {
        let chunk_bytes = remaining.min(MAX_NODE_TEXT_BYTES);
        let text = "x".repeat(chunk_bytes);
        let node = document.create_text(text).unwrap();
        document.append_child(document.root(), node).unwrap();
        remaining -= chunk_bytes;
    }
    document
}

fn run_case(name: &str, payload_bytes: usize) {
    let document = document_with_text(payload_bytes);
    for _ in 0..2 {
        black_box(document.clone());
    }

    let mut samples = Vec::with_capacity(SAMPLE_COUNT);
    for _ in 0..SAMPLE_COUNT {
        let started = Instant::now();
        for _ in 0..SNAPSHOTS_PER_SAMPLE {
            black_box(document.clone());
        }
        samples.push(started.elapsed() / SNAPSHOTS_PER_SAMPLE as u32);
    }

    println!(
        "{name},{payload_bytes},{:.3}",
        median(samples).as_secs_f64() * 1_000_000.0,
    );
}

fn main() {
    run_case("text-snapshot-12k", 12 * 1024);
    run_case("text-snapshot-8m", 8_000_000);
}
