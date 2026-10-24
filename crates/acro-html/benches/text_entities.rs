use std::hint::black_box;
use std::time::{Duration, Instant};

use acro_html::parse;

fn source(payload_bytes: usize) -> String {
    let entity = "&copy;";
    let text_bytes = payload_bytes - entity.len();
    let mut source = String::with_capacity(payload_bytes + "<div></div>".len());
    source.push_str("<div>");
    source.push_str(&"x".repeat(text_bytes));
    source.push_str(entity);
    source.push_str("</div>");
    source
}

fn median(mut samples: Vec<Duration>) -> Duration {
    samples.sort_unstable();
    samples[samples.len() / 2]
}

fn run_case(payload_bytes: usize, repeat: usize) {
    let source = source(payload_bytes);
    for _ in 0..2 {
        black_box(parse(black_box(&source)).unwrap());
    }

    let mut samples = Vec::with_capacity(7);
    let mut nodes = 0;
    for _ in 0..7 {
        let started = Instant::now();
        for _ in 0..repeat {
            let parsed = parse(black_box(&source)).unwrap();
            nodes = parsed.len();
            black_box(parsed);
        }
        samples.push(started.elapsed() / repeat as u32);
    }
    println!(
        "{payload_bytes},{},{nodes},{:.3}",
        source.len(),
        median(samples).as_secs_f64() * 1_000_000.0,
    );
}

fn main() {
    println!("text_payload_bytes,source_bytes,dom_nodes,median_microseconds_per_parse");
    for (payload_bytes, repeat) in [(16_384, 64), (262_144, 8), (524_288, 4)] {
        run_case(payload_bytes, repeat);
    }
}
