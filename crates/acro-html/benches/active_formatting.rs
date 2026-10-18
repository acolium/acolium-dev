use std::hint::black_box;
use std::time::{Duration, Instant};

use acro_html::parse;

fn adversarial_source(entries: usize) -> String {
    let mut source = String::with_capacity(entries.saturating_mul(32).saturating_add(16));
    source.push_str("<p>");
    for index in 0..entries {
        source.push_str("<b data-entry='");
        source.push_str(&index.to_string());
        source.push_str("'>");
    }
    source.push('x');
    source
}

fn median(mut values: Vec<Duration>) -> Duration {
    values.sort_unstable();
    values[values.len() / 2]
}

fn iterations(entries: usize) -> usize {
    match entries {
        0..=128 => 32,
        129..=256 => 16,
        257..=512 => 8,
        513..=1024 => 4,
        _ => 2,
    }
}

fn run_case(entries: usize) {
    let source = adversarial_source(entries);
    let repeat = iterations(entries);
    for _ in 0..2 {
        black_box(parse(&source).unwrap().len());
    }

    let mut samples = Vec::with_capacity(7);
    let mut nodes = 0;
    for _ in 0..7 {
        let started = Instant::now();
        for _ in 0..repeat {
            nodes = parse(&source).unwrap().len();
            black_box(nodes);
        }
        samples.push(started.elapsed() / repeat as u32);
    }
    println!(
        "{entries},{},{nodes},{:.3}",
        source.len(),
        median(samples).as_secs_f64() * 1_000_000.0,
    );
}

fn main() {
    println!("distinct_entries,source_bytes,dom_nodes,median_microseconds_per_parse");
    for entries in [64, 128, 256, 512, 1_024, 2_048] {
        run_case(entries);
    }
}
