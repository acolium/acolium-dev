use std::hint::black_box;
use std::time::{Duration, Instant};

use acro_dom::Document;
use acro_foundation::NodeId;

const SIBLING_COUNT: usize = 4_096;
const WARMUP_WALKS: usize = 2;
const MEASURED_WALKS: usize = 7;

fn document_with_siblings(count: usize) -> (Document, NodeId) {
    let mut document = Document::new();
    let parent = document
        .create_element("main", Vec::new())
        .expect("sibling benchmark parent fits document limits");
    document
        .append_child(document.root(), parent)
        .expect("sibling benchmark parent is detached");

    let mut last = None;
    for _ in 0..count {
        let child = document
            .create_element("span", Vec::new())
            .expect("sibling benchmark child fits document limits");
        document
            .append_child(parent, child)
            .expect("sibling benchmark child is detached");
        last = Some(child);
    }

    (document, last.expect("benchmark has siblings"))
}

fn reverse_walk(document: &Document, last: NodeId) -> usize {
    let mut current = Some(last);
    let mut visited = 0;
    while let Some(node) = current {
        visited += 1;
        current = document.previous_sibling(node);
    }
    visited
}

fn median(mut samples: Vec<Duration>) -> Duration {
    samples.sort_unstable();
    samples[samples.len() / 2]
}

fn main() {
    let (document, last) = document_with_siblings(SIBLING_COUNT);
    for _ in 0..WARMUP_WALKS {
        assert_eq!(black_box(reverse_walk(&document, last)), SIBLING_COUNT);
    }

    let mut samples = Vec::with_capacity(MEASURED_WALKS);
    for _ in 0..MEASURED_WALKS {
        let started = Instant::now();
        assert_eq!(black_box(reverse_walk(&document, last)), SIBLING_COUNT);
        samples.push(started.elapsed());
    }

    println!(
        "siblings={SIBLING_COUNT} node_buffer_capacity_bytes={} walks={MEASURED_WALKS} median_ns_per_reverse_walk={}",
        document.memory_stats().node_buffer_capacity_bytes,
        median(samples).as_nanos(),
    );
}
